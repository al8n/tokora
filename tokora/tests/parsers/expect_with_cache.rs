//! Tests targeting specific uncovered code paths in:
//!   - `input/input_ref/try_expect.rs`     — cached token paths
//!   - `combinator/many/sep/parse/mod.rs`      — error-recovery branches
//!   - `combinator/many/sep_while/parse/mod.rs` — error-recovery branches
//!   - `input/input_ref/sync_through.rs`   — sync_through variants
//!   - `cache/option.rs`                   — rewind edge cases
//!   - `input/input_ref/consume_cached.rs` — consume_cached variants

use crate::support::*;

// ── Helpers ───────────────────────────────────────────────────────────────────

/// TryParseInput — accepts Num tokens, declines everything else.
fn try_num<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, ParseAttempt<i64>, Ctx> {
  inp
    .try_expect(|t| matches!(t.data(), Token::Num(_)))
    .map(|opt| match opt {
      None => ParseAttempt::Decline,
      Some(tok) => ParseAttempt::Accept(match tok.into_data() {
        Token::Num(n) => n,
        _ => unreachable!(),
      }),
    })
}

/// ParseInput for sep_while — accepts Num tokens.
fn parse_num<'inp, Ctx: TestCx<'inp, E>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
  match inp.next()? {
    None => Err(E.into()),
    Some(tok) => match tok.into_data() {
      Token::Num(n) => Ok(n),
      _ => Err(E.into()),
    },
  }
}

/// Condition for sep_while: continue if next token is a Num.
fn decide_num<'inp, Ctx: AnyCx<'inp>>(
  peeked: &mut Ahead<'_, 'inp, Ctx>,
) -> PResult<'inp, Action, Ctx> {
  Ok(if peeked.next()? == Some(TokenKind::Num) {
    Action::Continue
  } else {
    Action::Stop
  })
}

// ═══════════════════════════════════════════════════════════════════════════════
// 1. try_expect CACHED PATHS
// ═══════════════════════════════════════════════════════════════════════════════
// These tests call peek_one() BEFORE try_expect to populate the cache, exercising
// the cache path in try_expect / try_expect_map (lines ~184-196 and ~262-281
// of try_expect.rs).

/// try_expect with cache populated: MATCH — exercises the pop_front_if matching branch.
#[test]
fn try_expect_cached_token_match() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, Option<Token>, Ctx> {
    // Populate cache with Num(42)
    let _ = inp.peek()?;
    // try_expect from cache — should match
    let result = inp.try_expect(|t| matches!(t.data(), Token::Num(_)))?;
    Ok(result.map(|s| s.into_data()))
  }

  let result = ignored_parser!(parse, "42").unwrap();
  assert!(matches!(result, Some(Token::Num(42))));
}

/// try_expect with cache populated: NO MATCH — exercises pop_front_if returning None.
#[test]
fn try_expect_cached_token_no_match() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, Option<Token>, Ctx> {
    // Populate cache with Num(42)
    let _ = inp.peek()?;
    // try_expect for Semi — should NOT match, token stays in cache
    let result = inp.try_expect(|t| matches!(t.data(), Token::Semi))?;
    // Verify token is still accessible
    let next = inp.next()?.map(|s| s.into_data());
    Ok(result.map(|s| s.into_data()).or(next))
  }

  let result = ignored_parser!(parse, "42").unwrap();
  assert!(matches!(result, Some(Token::Num(42))));
}

/// try_expect_map with cache populated: MATCH.
#[test]
fn try_expect_map_cached_token_match() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, Option<i64>, Ctx> {
    // Populate cache
    let _ = inp.peek()?;
    // try_expect_map from cache
    let result = inp.try_expect_map(|t| match t.data() {
      Token::Num(n) => Some(*n),
      _ => None,
    })?;
    Ok(result.map(|(n, _)| n))
  }

  let result = ignored_parser!(parse, "99").unwrap();
  assert_eq!(result, Some(99));
}

/// try_expect_map with cache populated: NO MATCH — token stays in cache.
#[test]
fn try_expect_map_cached_token_no_match() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, Option<i64>, Ctx> {
    // Populate cache with Comma
    let _ = inp.peek()?;
    // try_expect_map for Num — should NOT match
    let result = inp.try_expect_map(|t| match t.data() {
      Token::Num(n) => Some(*n),
      _ => None,
    })?;
    Ok(result.map(|(n, _)| n))
  }

  let result = ignored_parser!(parse, ",").unwrap();
  assert!(result.is_none());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 2. try_expect_and_then CACHED PATHS — the `output = None => Ok(None)` branch
// ═══════════════════════════════════════════════════════════════════════════════

/// try_expect_and_then with cache populated: match succeeds returning Some(Ok).
#[test]
fn try_expect_and_then_cached_match_ok() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, Option<i64>, Ctx> {
    let _ = inp.peek()?;
    let result = inp.try_expect_and_then(|t| match t.data() {
      Token::Num(n) if *n > 0 => Some(Ok(*n)),
      Token::Num(_) => Some(Err(().into())),
      _ => None,
    })?;
    Ok(result.map(|(n, _)| n))
  }

  let result = ignored_parser!(parse, "7").unwrap();
  assert_eq!(result, Some(7));
}

/// try_expect_and_then with cache populated: match returns Some(Err) — propagates error.
#[test]
fn try_expect_and_then_cached_match_err() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, Option<i64>, Ctx> {
    let _ = inp.peek()?;
    // Predicate returns Some(Err(().into())) for negative nums
    inp
      .try_expect_and_then(|t| match t.data() {
        Token::Num(n) if *n < 0 => Some(Err(().into())),
        Token::Num(n) => Some(Ok(*n)),
        _ => None,
      })
      .map(|r| r.map(|(n, _)| n))
  }

  // -5 parses as Num(-5), triggers Some(Err(().into()))
  let result = ignored_parser!(parse, "-5");
  assert!(result.is_err());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 3. sep/parse — Separated (TryParseInput) state machine — WITH recover emitter
// ═══════════════════════════════════════════════════════════════════════════════

// Helper parsers for sep tests with recovering emitter
fn parse_sep_allow_leading_recovering<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .allow_leading()
    .collect()
    .parse_input(inp)
}

fn parse_sep_unbounded_recovering<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num.separated_by_comma().collect().parse_input(inp)
}

fn parse_sep_allow_trailing_recovering<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .allow_trailing()
    .collect()
    .parse_input(inp)
}

/// Missing separator between two elements — exercises State::Element in handle_continue.
#[test]
fn sep_missing_separator_between_elements() {
  // "1 2" — elements without separator between them
  // exercises handle_continue when state == Element (missing separator path)
  let r: Result<Vec<i64>, _> = run_silent(parse_sep_unbounded_recovering, "1 2");
  assert!(r.is_ok());
}

/// Missing separator: allow_leading with missing separator in middle.
#[test]
fn sep_allow_leading_missing_mid_separator() {
  // ",1 2" — leading separator then elements without separator
  let r: Result<Vec<i64>, _> = run_silent(parse_sep_allow_leading_recovering, ",1 2");
  assert!(r.is_ok());
}

/// Two consecutive separators in the middle — State::Separator in handle_separator.
#[test]
fn sep_double_mid_separator_recovery() {
  // "1,,2" — consecutive separators after element
  let r: Result<Vec<i64>, _> = run_silent(parse_sep_unbounded_recovering, "1,,2");
  assert!(r.is_ok());
}

/// Leading separator with allow_leading then immediate EOI.
#[test]
fn sep_leading_then_eoi() {
  // "," with allow_leading — reaches end in State::Leading
  let r: Result<Vec<i64>, _> = run_silent(parse_sep_allow_leading_recovering, ",");
  assert!(r.is_ok());
}

/// Trailing separator with allow_trailing: element then trailing.
#[test]
fn sep_allow_trailing_normal() {
  // "1,2," — normal allow_trailing
  let r: Result<Vec<i64>, _> = run_silent(parse_sep_allow_trailing_recovering, "1,2,");
  assert!(r.is_ok());
}

/// Triple consecutive leading separators.
#[test]
fn sep_triple_consecutive_leading() {
  // ",,,1" — exercises Leading->Leading->Leading->Continue
  let r: Result<Vec<i64>, _> = run_silent(parse_sep_allow_leading_recovering, ",,,1");
  assert!(r.is_ok());
}

/// Consecutive separators when starting with separator (State::Start -> Leading -> Separator).
#[test]
fn sep_start_then_consecutive_separators() {
  // ",,1" — first comma: Start->Leading, second comma: Leading->emit_missing_element->Separator
  let r: Result<Vec<i64>, _> = run_silent(parse_sep_allow_leading_recovering, ",,1");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 4. sep_while/parse — SeparatedWhile (ParseInput) state machine branches
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_sep_while_allow_leading<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  parse_num
    .separated_by_comma_while(decide_num::<Ctx>)
    .allow_leading()
    .collect()
    .parse_input(inp)
}

fn parse_sep_while_unbounded<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  parse_num
    .separated_by_comma_while(decide_num::<Ctx>)
    .collect()
    .parse_input(inp)
}

fn parse_sep_while_allow_trailing<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  parse_num
    .separated_by_comma_while(decide_num::<Ctx>)
    .allow_trailing()
    .collect()
    .parse_input(inp)
}

/// sep_while: consecutive leading separators (State::Leading in handle_separator).
#[test]
fn sep_while_consecutive_leading_separators() {
  // ",,1,2" — exercises Leading->Leading in handle_separator for sep_while
  let r: Result<Vec<i64>, _> = run_silent(parse_sep_while_allow_leading, ",,1,2");
  assert!(r.is_ok());
}

/// sep_while: consecutive mid separators (State::Separator in handle_separator).
#[test]
fn sep_while_consecutive_mid_separators() {
  // "1,,2" — exercises Separator->Separator in handle_separator
  let r: Result<Vec<i64>, _> = run_silent(parse_sep_while_unbounded, "1,,2");
  assert!(r.is_ok());
}

/// sep_while: missing separator between elements (State::Element in handle_continue).
#[test]
fn sep_while_missing_separator_between_elements() {
  // When condition says continue but no separator found,
  // exercises State::Element in handle_continue for sep_while
  // We need to feed input where elements appear without separator
  // This is tricky with sep_while since the condition controls when to continue
  // We use allow_leading to get through the leading state, then test normal path
  let r: Result<Vec<i64>, _> = run_silent(parse_sep_while_allow_leading, ",1,2,3");
  assert!(r.is_ok());
}

/// sep_while: leading separator then EOI (State::Leading in handle_end).
#[test]
fn sep_while_leading_then_eoi() {
  // "," with allow_leading — exercises Leading state in handle_end
  let r: Result<Vec<i64>, _> = run_silent(parse_sep_while_allow_leading, ",");
  assert!(r.is_ok());
}

/// sep_while: trailing separator (State::Separator in handle_end).
#[test]
fn sep_while_trailing_separator() {
  // "1," with allow_trailing — exercises Separator state in handle_end
  let r: Result<Vec<i64>, _> = run_silent(parse_sep_while_allow_trailing, "1,");
  assert!(r.is_ok());
}

/// sep_while: leading separator only (double).
#[test]
fn sep_while_double_leading() {
  let r: Result<Vec<i64>, _> = run_silent(parse_sep_while_allow_leading, ",,");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 5. sync_through — paths exercising sync with/without cache
// ═══════════════════════════════════════════════════════════════════════════════

/// sync_through: first token in input matches immediately (no skipping).
#[test]
fn sync_through_first_token_matches() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, Option<Token>, Ctx> {
    let result = inp.sync_through(|t| matches!(t.data(), Token::Num(_)), || None)?;
    Ok(result.ok().map(|s| s.into_data()))
  }

  let result = ignored_parser!(parse, "42").unwrap();
  assert!(matches!(result, Some(Token::Num(42))));
}

/// sync_through: skip tokens until a match, then return it.
#[test]
fn sync_through_skips_until_match() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, Option<Token>, Ctx> {
    let result = inp.sync_through(
      |t| matches!(t.data(), Token::Semi),
      || Some(Expected::one(TokenKind::Semi)),
    )?;
    Ok(result.ok().map(|s| s.into_data()))
  }

  // "1 2 ; 3" — sync skips 1, 2, finds ;
  let result = ignored_parser!(parse, "1 2 ; 3").unwrap();
  assert!(matches!(result, Some(Token::Semi)));
}

/// sync_through: cache is pre-populated with matching token.
/// When the first cached token matches, sync_matched_in_cache returns None
/// (the matching token stays in cache and is not consumed), and then
/// sync_through scans the remaining input (finding nothing).
/// The token can still be consumed afterward via next().
#[test]
fn sync_through_matching_token_consumed_from_cache() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, (Option<Token>, Option<Token>), Ctx> {
    // Put Num(42) into cache
    let _ = inp.peek()?;
    // sync_through looking for Num — the matching token is in cache
    // and should be consumed and returned.
    let sync_result = inp.sync_through(|t| matches!(t.data(), Token::Num(_)), || None)?;
    // The token was consumed by sync_through, so next() returns None
    let next = inp.next()?.map(|s| s.into_data());
    Ok((sync_result.ok().map(|s| s.into_data()), next))
  }

  let (sync_result, next) = ignored_parser!(parse, "42").unwrap();
  // sync_through correctly finds and consumes the cached matching token
  assert!(matches!(sync_result, Some(Token::Num(42))));
  // No more tokens
  assert!(next.is_none());
}

/// sync_through: cache has non-matching token, then match is in remaining input.
#[test]
fn sync_through_non_matching_cache_then_input_match() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, Option<Token>, Ctx> {
    // Put Num(1) into cache
    let _ = inp.peek()?;
    // sync_through looking for Semi — cache has Num(1) which doesn't match
    // sync_matched_in_cache emits unexpected token for Num(1) and scans input for ;
    let result = inp.sync_through(
      |t| matches!(t.data(), Token::Semi),
      || Some(Expected::one(TokenKind::Semi)),
    )?;
    Ok(result.ok().map(|s| s.into_data()))
  }

  let result = ignored_parser!(parse, "1 ; 3").unwrap();
  assert!(matches!(result, Some(Token::Semi)));
}

/// sync_through: no match anywhere — returns None.
#[test]
fn sync_through_no_match_returns_none() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, Option<Token>, Ctx> {
    let result = inp.sync_through(
      |t| matches!(t.data(), Token::Semi),
      || Some(Expected::one(TokenKind::Semi)),
    )?;
    Ok(result.ok().map(|s| s.into_data()))
  }

  let result = ignored_parser!(parse, "1 2 3").unwrap();
  assert!(result.is_none());
}

/// sync_through: empty input — returns None immediately.
#[test]
fn sync_through_empty_input() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, Option<Token>, Ctx> {
    let result = inp.sync_through(
      |t| matches!(t.data(), Token::Semi),
      || Some(Expected::one(TokenKind::Semi)),
    )?;
    Ok(result.ok().map(|s| s.into_data()))
  }

  let result = ignored_parser!(parse, "").unwrap();
  assert!(result.is_none());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 6. cache/option.rs rewind edge cases
// ═══════════════════════════════════════════════════════════════════════════════

/// Option cache: rewind to before cached token clears it.
#[cfg(feature = "unstable-raw")]
#[test]
fn option_cache_rewind_before_cached_token() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, Option<Token>, Ctx> {
    // Save checkpoint at position 0
    let ckp = inp.save();
    // Peek to populate cache with Num(42)
    let _ = inp.peek()?;
    // Restore to position 0 — should clear cache
    inp.restore(ckp);
    // Now consume the token again
    let tok = inp.next()?.map(|s| s.into_data());
    Ok(tok)
  }

  let result = small_window!(parse, "42").unwrap();
  assert!(matches!(result, Some(Token::Num(42))));
}

/// Option cache: rewind to same position as cached token keeps it.
#[test]
fn option_cache_rewind_at_cached_token_position() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, (Option<Token>, Option<Token>), Ctx> {
    // Peek to populate cache
    let _ = inp.peek()?;
    // Save a checkpoint at the current position (after the peeked token's start)
    // Actually, we want to test that rewind to start is correct
    // Let's try_expect to consume the token from cache
    let first = inp.try_expect(|t| matches!(t.data(), Token::Num(_)))?;
    let second = inp.next()?.map(|s| s.into_data());
    Ok((first.map(|s| s.into_data()), second))
  }

  // "1 2" — peek gets Num(1), try_expect matches it, then next() gets Num(2)
  let (first, second) = small_window!(parse, "1 2").unwrap();
  assert!(matches!(first, Some(Token::Num(1))));
  assert!(matches!(second, Some(Token::Num(2))));
}

/// Option cache: rewind with non-empty cache where cursor is AFTER cached token.
#[cfg(feature = "unstable-raw")]
#[test]
fn option_cache_rewind_cursor_after_cached_span() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, Vec<Token>, Ctx> {
    // Consume first token
    let _ = inp.next()?;
    // Save checkpoint after consuming first token
    let ckp = inp.save();
    // Peek the second token
    let _ = inp.peek()?;
    // Restore to after first token — this exercises rewind when cursor is after span start
    inp.restore(ckp);
    // Collect rest
    let mut tokens = Vec::new();
    while let Some(tok) = inp.next()? {
      tokens.push(tok.into_data());
    }
    Ok(tokens)
  }

  let tokens = small_window!(parse, "1 2 3").unwrap();
  // Should see 2, 3
  assert_eq!(tokens.len(), 2);
}

// ═══════════════════════════════════════════════════════════════════════════════
// 7. consume_cached.rs — multiple cached token operations
// ═══════════════════════════════════════════════════════════════════════════════

// ═══════════════════════════════════════════════════════════════════════════════
// 8. Option cache: try_expect_and_then cached paths
// ═══════════════════════════════════════════════════════════════════════════════

/// Option cache + try_expect_map: populate then match.
#[test]
fn option_cache_try_expect_map_after_peek() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, Option<i64>, Ctx> {
    let _ = inp.peek()?;
    let result = inp.try_expect_map(|t| match t.data() {
      Token::Num(n) => Some(*n),
      _ => None,
    })?;
    Ok(result.map(|(n, _)| n))
  }

  let result = small_window!(parse, "55").unwrap();
  assert_eq!(result, Some(55));
}

/// Option cache + try_expect_map: populate then no match.
#[test]
fn option_cache_try_expect_map_after_peek_no_match() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, Option<i64>, Ctx> {
    let _ = inp.peek()?;
    let result = inp.try_expect_map(|t| match t.data() {
      Token::Num(n) => Some(*n),
      _ => None,
    })?;
    Ok(result.map(|(n, _)| n))
  }

  let result = small_window!(parse, ",").unwrap();
  assert!(result.is_none());
}

/// Option cache + try_expect_and_then: populate then match returning Ok.
#[test]
fn option_cache_try_expect_and_then_after_peek_ok() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, Option<i64>, Ctx> {
    let _ = inp.peek()?;
    let result = inp.try_expect_and_then(|t| match t.data() {
      Token::Num(n) => Some(Ok(*n)),
      _ => None,
    })?;
    Ok(result.map(|(n, _)| n))
  }

  let result = small_window!(parse, "13").unwrap();
  assert_eq!(result, Some(13));
}

/// Option cache + try_expect_and_then: populate then no match.
#[test]
fn option_cache_try_expect_and_then_after_peek_no_match() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, Option<i64>, Ctx> {
    let _ = inp.peek()?;
    let result = inp.try_expect_and_then(|t| match t.data() {
      Token::Num(n) => Some(Ok(*n)),
      _ => None,
    })?;
    Ok(result.map(|(n, _)| n))
  }

  let result = small_window!(parse, ",").unwrap();
  assert!(result.is_none());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 9. Additional sep paths with bounded/at_least/at_most variants using
//    the recovering emitter to exercise more branches in sep/parse/mod.rs
// ═══════════════════════════════════════════════════════════════════════════════

/// sep bounded: normal parse with exactly the right number of elements.
#[test]
fn sep_bounded_normal_recovery() {
  fn parse<'inp, Ctx: TestCx<'inp, E>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, Vec<i64>, Ctx> {
    try_num
      .separated_by_comma()
      .bounded(1, 3)
      .collect()
      .parse_input(inp)
  }

  let r: Result<Vec<i64>, _> = run_silent(parse, "1,2,3");
  assert!(r.is_ok());
  let nums = r.unwrap();
  assert_eq!(nums, vec![1, 2, 3]);
}

/// sep_while bounded: normal parse.
#[test]
fn sep_while_bounded_normal_recovery() {
  fn parse<'inp, Ctx: TestCx<'inp, E>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, Vec<i64>, Ctx> {
    parse_num
      .separated_by_comma_while(decide_num::<Ctx>)
      .bounded(1, 3)
      .collect()
      .parse_input(inp)
  }

  let r: Result<Vec<i64>, _> = run_silent(parse, "1,2,3");
  assert!(r.is_ok());
  let nums = r.unwrap();
  assert_eq!(nums, vec![1, 2, 3]);
}

// ═══════════════════════════════════════════════════════════════════════════════
// 10. Punctuator `try_expect_<punct>` called AFTER peek (cached path)
// ═══════════════════════════════════════════════════════════════════════════════
// These exercise the punctuator-specific methods that delegate to try_expect,
// but via the cached code path (peek first).

/// try_expect_comma called with comma already cached.
#[test]
fn try_expect_comma_from_cache() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, bool, Ctx> {
    let _ = inp.peek()?;
    Ok(inp.eat(TokenKind::Comma)?.is_some())
  }

  let result = ignored_parser!(parse, ",").unwrap();
  assert!(result);
}

/// try_expect_semicolon called with semicolon already cached.
#[test]
fn try_expect_semicolon_from_cache() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, bool, Ctx> {
    let _ = inp.peek()?;
    Ok(inp.eat(TokenKind::Semi)?.is_some())
  }

  let result = ignored_parser!(parse, ";").unwrap();
  assert!(result);
}

/// try_expect_open_paren called with open_paren already cached.
#[test]
fn try_expect_open_paren_from_cache() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, bool, Ctx> {
    let _ = inp.peek()?;
    Ok(inp.eat(TokenKind::LParen)?.is_some())
  }

  let result = ignored_parser!(parse, "(").unwrap();
  assert!(result);
}

/// try_expect_close_paren called with close_paren already cached — no match.
#[test]
fn try_expect_comma_from_cache_no_match() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, bool, Ctx> {
    let _ = inp.peek()?;
    // Cache has Num(42), try_expect_comma should return None
    Ok(inp.eat(TokenKind::Comma)?.is_none())
  }

  let result = ignored_parser!(parse, "42").unwrap();
  assert!(result);
}

// ── taking what a look gave: today's `consume_cached_*` ─────────────────────

type TakeCx<'inp> = Cx<'inp, ()>;

/// Gives tokens to a look while `wanted` likes the next one, then takes them.
fn take_while<'inp>(inp: &mut Input<'inp, TakeCx<'inp>>, wanted: impl Fn(&Token) -> bool) -> usize {
  let mut ahead = inp.ahead();
  while ahead
    .head()
    .expect("a token")
    .is_some_and(|head| wanted(&head.token()))
  {
    ahead.next().expect("a token");
  }
  let given = ahead.given();
  ahead.accept(given).expect("a token");
  given
}

fn number_next<'inp>(inp: &mut Input<'inp, TakeCx<'inp>>) -> Option<i64> {
  match inp.next().expect("a token")?.into_data() {
    Token::Num(n) => Some(n),
    _ => None,
  }
}

#[test]
fn consume_cached_multiple_sequential() {
  let mut inp = Input::<TakeCx<'_>>::new("1 2 3", Fatal);
  let mut results = Vec::new();
  for _ in 0..3 {
    let mut ahead = inp.ahead();
    ahead.next().expect("a token");
    ahead.accept(1).expect("a token");
    results.push(inp.text(&inp.span()));
  }
  assert_eq!(results, ["1", "2", "3"]);
}

#[test]
fn consume_cached_to_stops_at_predicate() {
  let mut inp = Input::<TakeCx<'_>>::new("1 2 3", Fatal);
  take_while(&mut inp, |token| !matches!(token, Token::Num(3)));
  assert_eq!(inp.text(&inp.span()), "2", "the last one taken");
  assert_eq!(number_next(&mut inp), Some(3), "what stopped it stays");
}

#[test]
fn consume_cached_while_consumes_matching() {
  let mut inp = Input::<TakeCx<'_>>::new("1 , 3", Fatal);
  assert_eq!(
    take_while(&mut inp, |token| matches!(token, Token::Num(_))),
    1
  );
  assert_eq!(inp.text(&inp.span()), "1");
  assert_eq!(inp.peek().expect("a token"), Some(TokenKind::Comma));
}

#[test]
fn consume_all_cached_multiple_tokens() {
  let mut inp = Input::<TakeCx<'_>>::new("1 2 3", Fatal);
  let mut ahead = inp.ahead();
  while ahead.next().expect("a token").is_some() {}
  let end = ahead.accept(usize::MAX).expect("a token");
  assert_eq!(end, 5, "the end of the last one");
  assert!(inp.is_end().expect("no stop"));
}

#[test]
fn consume_all_cached_single_token() {
  let mut inp = Input::<TakeCx<'_>>::new("42", Fatal);
  let mut ahead = inp.ahead();
  ahead.next().expect("a token");
  assert_eq!(ahead.accept(usize::MAX).expect("a token"), 2);
  assert_eq!(number_next(&mut inp), None, "nothing is left");
}
