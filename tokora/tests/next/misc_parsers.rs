use crate::support::*;
// Additional tests targeting uncovered code paths in:
//   - pratt/expr.rs (prefix/infix/postfix/min_precedence config, Neither assoc, Right assoc)
//   - combinator/punct.rs (Comma/Semicolon/OpenParen/CloseParen ::parse and ::try_parse)
//   - combinator/fold/ (try_fold_with, try_fold_while_with)
//   - input/input_ref/try_expect.rs (try_expect_map / try_expect_and_then with cached tokens)
//   - input/input_ref/sync_through.rs (sync_through with cached tokens)

// ── Error types ─────────────────────────────────────────────────────────────

#[derive(Debug)]
struct TestError;

impl From<()> for TestError {
  fn from(_: ()) -> Self {
    TestError
  }
}

impl<'a, T, Kind: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, Kind, S, Lang>>
  for TestError
{
  fn from(_: UnexpectedToken<'a, T, Kind, S, Lang>) -> Self {
    TestError
  }
}

impl<S, Lang: ?Sized, Set: Clone + 'static> From<UnexpectedEot<S, Lang, Set>> for TestError {
  fn from(_: UnexpectedEot<S, Lang, Set>) -> Self {
    TestError
  }
}

// ── Ignored context helper ──────────────────────────────────────────────────

// ── Pratt helpers ───────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy)]
enum BinOp {
  Add,
  Sub,
  Mul,
  Div,
  Assign,
}

// ── Pratt tests: Right-associative ──────────────────────────────────────────

// ── Pratt tests: Neither-associative ────────────────────────────────────────

// ── Pratt tests: prefix/infix/postfix/min_precedence config methods ─────────

// ── Punct parser tests ──────────────────────────────────────────────────────

#[test]
fn punct_comma_parse_success() {
  fn parse<'inp, Ctx: TestCx<'inp, TestError>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, bool, Ctx> {
    let _comma = punct::<Comma, _>().parse_input(inp)?;
    Ok(true)
  }

  let r: Result<bool, TestError> = run(parse, ",");
  assert!(r.unwrap());
}

#[test]
fn punct_comma_parse_failure() {
  fn parse<'inp, Ctx: TestCx<'inp, TestError>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, bool, Ctx> {
    let _comma = punct::<Comma, _>().parse_input(inp)?;
    Ok(true)
  }

  let r: Result<bool, TestError> = run(parse, "+");
  assert!(r.is_err());
}

#[test]
fn punct_comma_parse_eot() {
  fn parse<'inp, Ctx: TestCx<'inp, TestError>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, bool, Ctx> {
    let _comma = punct::<Comma, _>().parse_input(inp)?;
    Ok(true)
  }

  let r: Result<bool, TestError> = run(parse, "");
  assert!(r.is_err());
}

#[test]
fn punct_comma_try_parse_accept() {
  fn parse<'inp, Ctx: TestCx<'inp, TestError>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, bool, Ctx> {
    let result = punct::<Comma, _>().try_parse_input(inp)?;
    Ok(matches!(result, ParseAttempt::Accept(_)))
  }

  let r: Result<bool, TestError> = run(parse, ",");
  assert!(r.unwrap());
}

#[test]
fn punct_comma_try_parse_decline() {
  fn parse<'inp, Ctx: TestCx<'inp, TestError>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, bool, Ctx> {
    let result = punct::<Comma, _>().try_parse_input(inp)?;
    Ok(matches!(result, ParseAttempt::Decline))
  }

  let r: Result<bool, TestError> = run(parse, "+");
  assert!(r.unwrap());
}

#[test]
fn punct_semicolon_parse_success() {
  fn parse<'inp, Ctx: TestCx<'inp, TestError>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, bool, Ctx> {
    let _semi = punct::<Semicolon, _>().parse_input(inp)?;
    Ok(true)
  }

  let r: Result<bool, TestError> = run(parse, ";");
  assert!(r.unwrap());
}

#[test]
fn punct_semicolon_parse_failure() {
  fn parse<'inp, Ctx: TestCx<'inp, TestError>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, bool, Ctx> {
    let _semi = punct::<Semicolon, _>().parse_input(inp)?;
    Ok(true)
  }

  let r: Result<bool, TestError> = run(parse, "+");
  assert!(r.is_err());
}

#[test]
fn punct_open_paren_parse_success() {
  fn parse<'inp, Ctx: TestCx<'inp, TestError>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, bool, Ctx> {
    let _lp = punct::<OpenParen, _>().parse_input(inp)?;
    Ok(true)
  }

  let r: Result<bool, TestError> = run(parse, "(");
  assert!(r.unwrap());
}

#[test]
fn punct_close_paren_parse_success() {
  fn parse<'inp, Ctx: TestCx<'inp, TestError>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, bool, Ctx> {
    let _rp = punct::<CloseParen, _>().parse_input(inp)?;
    Ok(true)
  }

  let r: Result<bool, TestError> = run(parse, ")");
  assert!(r.unwrap());
}

#[test]
fn punct_open_paren_try_parse_decline() {
  fn parse<'inp, Ctx: TestCx<'inp, TestError>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, bool, Ctx> {
    let result = punct::<OpenParen, _>().try_parse_input(inp)?;
    Ok(matches!(result, ParseAttempt::Decline))
  }

  let r: Result<bool, TestError> = run(parse, "+");
  assert!(r.unwrap());
}

#[test]
fn punct_semicolon_try_parse_accept() {
  fn parse<'inp, Ctx: TestCx<'inp, TestError>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, bool, Ctx> {
    let result = punct::<Semicolon, _>().try_parse_input(inp)?;
    Ok(matches!(result, ParseAttempt::Accept(_)))
  }

  let r: Result<bool, TestError> = run(parse, ";");
  assert!(r.unwrap());
}

// ── Fold: try_fold_with ─────────────────────────────────────────────────────

fn try_num<'inp, Ctx: TestCx<'inp>>(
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

fn parse_num<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
  expect(|t: &Token| {
    if matches!(t, Token::Num(_)) {
      Ok(())
    } else {
      Err(Expected::one(TokenKind::Num))
    }
  })
  .map(|t| match t {
    Token::Num(n) => n,
    _ => unreachable!(),
  })
  .parse_input(inp)
}

#[test]
fn try_fold_with_sum_with_state() {
  fn p<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    try_num
      .try_fold_with(|| 0i64, |acc, x, _state| Ok(acc + x))
      .parse_input(inp)
  }
  assert_eq!(run(p, "1 2 3").unwrap(), 6);
}

#[test]
fn try_fold_with_empty_returns_init() {
  fn p<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    try_num
      .try_fold_with(|| 99i64, |acc, x, _state| Ok(acc + x))
      .parse_input(inp)
  }
  assert_eq!(run(p, "").unwrap(), 99);
}

#[test]
fn try_fold_with_error_propagates() {
  fn p<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    try_num
      .try_fold_with(
        || 0i64,
        |_acc, x, _state| if x > 5 { Err(().into()) } else { Ok(x) },
      )
      .parse_input(inp)
  }
  assert!(run(p, "3 10").is_err());
}

#[test]
fn try_fold_with_zero_width_element_stops_after_one_accumulation() {
  fn p<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, usize, Ctx> {
    // Accepts without ever touching `inp`, up to a budget: a driver missing the no-progress
    // guard loops until the budget runs out instead of the input running out.
    let mut budget = 5usize;
    let elem = move |_inp: &mut Input<'inp, Ctx>| -> PResult<'inp, ParseAttempt<usize>, Ctx> {
      Ok(if budget > 0 {
        budget -= 1;
        ParseAttempt::Accept(1)
      } else {
        ParseAttempt::Decline
      })
    };
    elem
      .try_fold_with(|| 0usize, |acc, x, _state| Ok(acc + x))
      .parse_input(inp)
  }
  let result = run(p, "").unwrap();
  assert_eq!(result, 1);
}

#[test]
fn try_fold_with_zero_width_peeking_element_stops_after_one_accumulation() {
  // Trivia-gap twin of the above for the `advanced` (`!=`-form) guard: the element peeks the
  // frontier (moving the cache-front cursor across the leading trivia in `" 1"`) but consumes
  // nothing. A cursor-keyed `advanced` reads that jump as progress and runs one extra cycle; the
  // committed-consumption metric stops after the first accumulation.
  fn p<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, usize, Ctx> {
    let elem = |inp: &mut Input<'inp, Ctx>| -> PResult<'inp, ParseAttempt<usize>, Ctx> {
      let _ = inp.peek()?;
      Ok(ParseAttempt::Accept(1))
    };
    elem
      .try_fold_with(|| 0usize, |acc, x, _state| Ok(acc + x))
      .parse_input(inp)
  }
  let result = run(p, " 1").unwrap();
  assert_eq!(result, 1);
}

// ── Fold: try_fold_while_with ───────────────────────────────────────────────

fn while_num<'inp, Ctx: TestCx<'inp>>(
  peeked: &mut Ahead<'_, 'inp, Ctx>,
) -> PResult<'inp, Action, Ctx> {
  Ok(if peeked.next()? == Some(TokenKind::Num) {
    Action::Continue
  } else {
    Action::Stop
  })
}

#[test]
fn try_fold_while_with_sum() {
  fn p<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    parse_num
      .try_fold_while_with(while_num, || 0i64, |acc, x, _state| Ok(acc + x))
      .parse_input(inp)
  }
  assert_eq!(run(p, "1 2 3 +").unwrap(), 6);
}

#[test]
fn try_fold_while_with_empty() {
  fn p<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    parse_num
      .try_fold_while_with(while_num, || 77i64, |acc, x, _state| Ok(acc + x))
      .parse_input(inp)
  }
  assert_eq!(run(p, "+").unwrap(), 77);
}

#[test]
fn try_fold_while_with_error() {
  fn p<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    parse_num
      .try_fold_while_with(
        while_num,
        || 0i64,
        |_acc, x, _state| if x > 5 { Err(().into()) } else { Ok(x) },
      )
      .parse_input(inp)
  }
  assert!(run(p, "3 10 +").is_err());
}

#[test]
fn try_fold_while_with_zero_width_element_stops_after_one_accumulation() {
  fn p<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, usize, Ctx> {
    // Continues unconditionally, up to a budget, ignoring the peeked window entirely.
    let mut budget = 5usize;
    let cond = move |_peeked: &mut Ahead<'_, 'inp, Ctx>| -> PResult<'inp, Action, Ctx> {
      Ok(if budget > 0 {
        budget -= 1;
        Action::Continue
      } else {
        Action::Stop
      })
    };
    let elem = |_inp: &mut Input<'inp, Ctx>| -> PResult<'inp, usize, Ctx> { Ok(1) };
    elem
      .try_fold_while_with(cond, || 0usize, |acc, x, _state| Ok(acc + x))
      .parse_input(inp)
  }
  let result = run(p, "").unwrap();
  assert_eq!(result, 1);
}

// ── try_expect_map with cached tokens ───────────────────────────────────────
// When we peek first, the token goes into cache. Then try_expect_map uses the cache path.

#[test]
fn try_expect_map_from_cache_match() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, Option<i64>, Ctx> {
    // Peek to populate cache, then drop the borrow
    inp.peek()?;
    // Now try_expect_map should use the cache path
    let result = inp.try_expect_map(|t| match t.data() {
      Token::Num(n) => Some(*n),
      _ => None,
    })?;
    Ok(result.map(|(n, _tok)| n))
  }

  let result = run(parse, "42").unwrap();
  assert_eq!(result, Some(42));
}

#[test]
fn try_expect_map_from_cache_no_match() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, Option<i64>, Ctx> {
    // Peek to populate cache, then drop the borrow
    inp.peek()?;
    let result = inp.try_expect_map(|t| match t.data() {
      Token::Num(n) => Some(*n),
      _ => None,
    })?;
    Ok(result.map(|(n, _tok)| n))
  }

  let result = run(parse, "+").unwrap();
  assert_eq!(result, None);
}

// ── try_expect_and_then with cached tokens ──────────────────────────────────

#[test]
fn try_expect_and_then_from_cache_ok() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, Option<i64>, Ctx> {
    // Peek to populate cache, then drop the borrow
    inp.peek()?;
    let result = inp.try_expect_and_then(|t| match t.data() {
      Token::Num(n) if *n > 0 => Some(Ok(*n)),
      Token::Num(_) => Some(Err(())),
      _ => None,
    })?;
    Ok(result.map(|(n, _tok)| n))
  }

  let result = run(parse, "5").unwrap();
  assert_eq!(result, Some(5));
}

#[test]
fn try_expect_and_then_from_cache_err() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, Option<i64>, Ctx> {
    // Peek to populate cache, then drop the borrow
    inp.peek()?;
    inp
      .try_expect_and_then(|t| match t.data() {
        Token::Num(n) if *n > 0 => Some(Ok(*n)),
        Token::Num(_) => Some(Err(())),
        _ => None,
      })
      .map(|r| r.map(|(n, _)| n))
  }

  let result: Result<Option<i64>, ()> = run(parse, "-3");
  assert!(result.is_err());
}

#[test]
fn try_expect_and_then_from_cache_decline() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, Option<i64>, Ctx> {
    // Peek to populate cache, then drop the borrow
    inp.peek()?;
    let result = inp.try_expect_and_then(|t| match t.data() {
      Token::Num(n) => Some(Ok(*n)),
      _ => None,
    })?;
    Ok(result.map(|(n, _tok)| n))
  }

  let result = run(parse, "+").unwrap();
  assert_eq!(result, None);
}

// ── try_expect with cached tokens ───────────────────────────────────────────

#[test]
fn try_expect_from_cache_match() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, Option<Token>, Ctx> {
    // Peek to populate cache, then drop the borrow
    inp.peek()?;
    let result = inp.try_expect(|t| matches!(t.data(), Token::Num(_)))?;
    Ok(result.map(|s| s.into_data()))
  }

  let result = run(parse, "42").unwrap();
  assert!(matches!(result, Some(Token::Num(42))));
}

#[test]
fn try_expect_from_cache_no_match() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, Option<Token>, Ctx> {
    // Peek to populate cache, then drop the borrow
    inp.peek()?;
    let result = inp.try_expect(|t| matches!(t.data(), Token::Num(_)))?;
    Ok(result.map(|s| s.into_data()))
  }

  let result = run(parse, "+").unwrap();
  assert!(result.is_none());
}

// ── sync_through with cached tokens ─────────────────────────────────────────

#[test]
fn sync_through_with_cached_non_matching_token() {
  // When cache has a non-matching token, sync_through should pop it (emit unexpected)
  // and then continue scanning the remaining input.
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, Option<Token>, Ctx> {
    // Peek to populate cache with "1"
    inp.peek()?;
    // sync_through: cache has Num(1) which doesn't match Semi
    // It should pop it from cache (emit unexpected), then scan input for ;
    let result = inp.sync_through(
      |t| matches!(t.data(), Token::Semi),
      || Some(Expected::one(TokenKind::Semi)),
    )?;
    Ok(result.ok().map(|s| s.into_data()))
  }

  let result = ignored_parser!(parse, "1 ; 3").unwrap();
  assert!(matches!(result, Some(Token::Semi)));
}

#[test]
fn sync_through_cache_miss_then_scan() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, Option<Token>, Ctx> {
    // Peek to populate cache with "1"
    inp.peek()?;
    // sync_through will check cache (Num(1) != Semi), emit unexpected, then scan input
    let result = inp.sync_through(
      |t| matches!(t.data(), Token::Semi),
      || Some(Expected::one(TokenKind::Semi)),
    )?;
    Ok(result.ok().map(|s| s.into_data()))
  }

  let result = ignored_parser!(parse, "1 ; 3").unwrap();
  assert!(matches!(result, Some(Token::Semi)));
}

#[test]
fn sync_through_cache_no_match_eof() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, Option<Token>, Ctx> {
    // Peek to populate cache with "1"
    inp.peek()?;
    let result = inp.sync_through(
      |t| matches!(t.data(), Token::Semi),
      || Some(Expected::one(TokenKind::Semi)),
    )?;
    Ok(result.ok().map(|s| s.into_data()))
  }

  // No semicolon anywhere
  let result = ignored_parser!(parse, "1 2").unwrap();
  assert!(result.is_none());
}

// ── InputRef punct convenience methods ──────────────────────────────────────

#[test]
fn expect_comma_success() {
  fn parse<'inp, Ctx: TestCx<'inp, TestError>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, bool, Ctx> {
    inp.expect(TokenKind::Comma)?;
    Ok(true)
  }

  let r: Result<bool, TestError> = run(parse, ",");
  assert!(r.unwrap());
}

#[test]
fn expect_comma_failure() {
  fn parse<'inp, Ctx: TestCx<'inp, TestError>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, bool, Ctx> {
    inp.expect(TokenKind::Comma)?;
    Ok(true)
  }

  let r: Result<bool, TestError> = run(parse, "+");
  assert!(r.is_err());
}

#[test]
fn try_expect_comma_success() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, bool, Ctx> {
    let result = inp.eat(TokenKind::Comma)?;
    Ok(result.is_some())
  }

  assert!(run(parse, ",").unwrap());
}

#[test]
fn try_expect_comma_decline() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, bool, Ctx> {
    let result = inp.eat(TokenKind::Comma)?;
    Ok(result.is_some())
  }

  assert!(!run(parse, "+").unwrap());
}

#[test]
fn try_expect_semicolon_success() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, bool, Ctx> {
    let result = inp.eat(TokenKind::Semi)?;
    Ok(result.is_some())
  }

  assert!(run(parse, ";").unwrap());
}

#[test]
fn expect_open_paren_success() {
  fn parse<'inp, Ctx: TestCx<'inp, TestError>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, bool, Ctx> {
    inp.expect(TokenKind::LParen)?;
    Ok(true)
  }

  let r: Result<bool, TestError> = run(parse, "(");
  assert!(r.unwrap());
}

#[test]
fn expect_close_paren_success() {
  fn parse<'inp, Ctx: TestCx<'inp, TestError>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, bool, Ctx> {
    inp.expect(TokenKind::RParen)?;
    Ok(true)
  }

  let r: Result<bool, TestError> = run(parse, ")");
  assert!(r.unwrap());
}

#[test]
fn expect_open_bracket_success() {
  fn parse<'inp, Ctx: TestCx<'inp, TestError>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, bool, Ctx> {
    inp.expect(TokenKind::LBracket)?;
    Ok(true)
  }

  let r: Result<bool, TestError> = run(parse, "[");
  assert!(r.unwrap());
}

#[test]
fn expect_close_bracket_success() {
  fn parse<'inp, Ctx: TestCx<'inp, TestError>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, bool, Ctx> {
    inp.expect(TokenKind::RBracket)?;
    Ok(true)
  }

  let r: Result<bool, TestError> = run(parse, "]");
  assert!(r.unwrap());
}

#[test]
fn expect_open_brace_success() {
  fn parse<'inp, Ctx: TestCx<'inp, TestError>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, bool, Ctx> {
    inp.expect(TokenKind::LBrace)?;
    Ok(true)
  }

  let r: Result<bool, TestError> = run(parse, "{");
  assert!(r.unwrap());
}

#[test]
fn expect_close_brace_success() {
  fn parse<'inp, Ctx: TestCx<'inp, TestError>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, bool, Ctx> {
    inp.expect(TokenKind::RBrace)?;
    Ok(true)
  }

  let r: Result<bool, TestError> = run(parse, "}");
  assert!(r.unwrap());
}

#[test]
fn expect_semicolon_eot() {
  fn parse<'inp, Ctx: TestCx<'inp, TestError>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, bool, Ctx> {
    inp.expect(TokenKind::Semi)?;
    Ok(true)
  }

  let r: Result<bool, TestError> = run(parse, "");
  assert!(r.is_err());
}

// ── InputRef::fold and foldn with cached tokens ─────────────────────────────

fn extract_num<S>(tok: Spanned<Token, S>) -> i64 {
  match tok.into_data() {
    Token::Num(n) => n,
    _ => 0,
  }
}

#[test]
fn fold_with_cached_token() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    // Peek to populate cache, then drop the borrow
    inp.peek()?;
    // fold should consume from cache first
    inp.fold(
      |t| matches!(t.data(), Token::Num(_)),
      || 0i64,
      |acc, tok| acc + extract_num(tok),
    )
  }

  let result = run(parse, "1 2 3").unwrap();
  assert_eq!(result, 6);
}

#[test]
fn foldn_with_cached_token() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    // Peek to populate cache, then drop the borrow
    inp.peek()?;
    inp.foldn(|| 0i64, |acc, tok| acc + extract_num(tok), 2)
  }

  let result = run(parse, "10 20 30").unwrap();
  assert_eq!(result, 30);
}
