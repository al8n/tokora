//! Tests for `ParseInput` impls on `With<Expect, PhantomSpan/PhantomSliced/PhantomLocated>`.
//! These cover lines 142-216 in combinator/expect.rs and parse_state.rs accessors.

use crate::support::*;

type E = ();

// ── With<Expect, PhantomSpan> — ParseInput ──────────────────────────────────

#[test]
fn expect_parse_input_with_spanned_ok() {
  fn parse<'inp, Ctx: TestCx<'inp, E>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, Spanned<Token, SimpleSpan>, Ctx> {
    let expect_parser = expect(|t: &Token| {
      if matches!(t, Token::Num(_)) {
        Ok(())
      } else {
        Err(Expected::one(TokenKind::Num))
      }
    });
    let mut with_spanned = expect_parser.spanned();
    with_spanned.parse_input(inp)
  }
  let r = run(parse, "42");
  let spanned = r.unwrap();
  assert!(matches!(spanned.data(), Token::Num(42)));
  assert_eq!(spanned.span(), SimpleSpan::new(0, 2));
}

#[test]
fn expect_parse_input_with_spanned_err() {
  fn parse<'inp, Ctx: TestCx<'inp, E>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, Spanned<Token, SimpleSpan>, Ctx> {
    let expect_parser = expect(|t: &Token| {
      if matches!(t, Token::Num(_)) {
        Ok(())
      } else {
        Err(Expected::one(TokenKind::Num))
      }
    });
    let mut with_spanned = expect_parser.spanned();
    with_spanned.parse_input(inp)
  }
  let r = run(parse, "+");
  assert!(r.is_err());
}

// ── With<Expect, PhantomSliced> — ParseInput ────────────────────────────────

#[test]
fn expect_parse_input_with_sliced_ok() {
  fn parse<'inp, Ctx: TestCx<'inp, E>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, Sliced<Token, &'inp str>, Ctx> {
    let expect_parser = expect(|t: &Token| {
      if matches!(t, Token::Num(_)) {
        Ok(())
      } else {
        Err(Expected::one(TokenKind::Num))
      }
    });
    let mut with_sliced = expect_parser.sliced();
    with_sliced.parse_input(inp)
  }
  let r = run(parse, "42");
  let sliced = r.unwrap();
  assert!(matches!(sliced.data(), Token::Num(42)));
}

#[test]
fn expect_parse_input_with_sliced_err() {
  fn parse<'inp, Ctx: TestCx<'inp, E>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, Sliced<Token, &'inp str>, Ctx> {
    let expect_parser = expect(|t: &Token| {
      if matches!(t, Token::Num(_)) {
        Ok(())
      } else {
        Err(Expected::one(TokenKind::Num))
      }
    });
    let mut with_sliced = expect_parser.sliced();
    with_sliced.parse_input(inp)
  }
  let r = run(parse, "+");
  assert!(r.is_err());
}

// `With<Expect, PhantomSliced>` captures the current token via `slice()`, so the
// second token in a row must slice to its own text, not the whole consumed prefix.
#[test]
fn expect_with_sliced_slices_each_current_token() {
  fn parse<'inp, Ctx: TestCx<'inp, E>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, (&'inp str, &'inp str), Ctx> {
    let mut first = expect(|t: &Token| {
      if matches!(t, Token::Num(_)) {
        Ok(())
      } else {
        Err(Expected::one(TokenKind::Num))
      }
    })
    .sliced();
    let a = first.parse_input(inp)?;
    let mut second = expect(|t: &Token| {
      if matches!(t, Token::Num(_)) {
        Ok(())
      } else {
        Err(Expected::one(TokenKind::Num))
      }
    })
    .sliced();
    let b = second.parse_input(inp)?;
    Ok((a.slice(), b.slice()))
  }
  let r = run(parse, "12 34");
  assert_eq!(r.unwrap(), ("12", "34"));
}

// `With<Expect, PhantomLocated>` likewise must report the second token's own
// span and slice, not the whole consumed prefix.
#[test]
fn expect_with_located_reports_each_current_token() {
  fn parse<'inp, Ctx: TestCx<'inp, E>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, (SimpleSpan, &'inp str), Ctx> {
    let mut first = expect(|t: &Token| {
      if matches!(t, Token::Num(_)) {
        Ok(())
      } else {
        Err(Expected::one(TokenKind::Num))
      }
    })
    .located();
    let _ = first.parse_input(inp)?;
    let mut second = expect(|t: &Token| {
      if matches!(t, Token::Num(_)) {
        Ok(())
      } else {
        Err(Expected::one(TokenKind::Num))
      }
    })
    .located();
    let b = second.parse_input(inp)?;
    Ok((b.span(), b.slice()))
  }
  let r = run(parse, "12 34");
  assert_eq!(r.unwrap(), (SimpleSpan::new(3, 5), "34"));
}

// ── With<Expect, PhantomLocated> — ParseInput ───────────────────────────────

#[test]
fn expect_parse_input_with_located_ok() {
  fn parse<'inp, Ctx: TestCx<'inp, E>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, Located<Token, SimpleSpan, &'inp str>, Ctx> {
    let expect_parser = expect(|t: &Token| {
      if matches!(t, Token::Num(_)) {
        Ok(())
      } else {
        Err(Expected::one(TokenKind::Num))
      }
    });
    let mut with_located = expect_parser.located();
    with_located.parse_input(inp)
  }
  let r = run(parse, "42");
  let located = r.unwrap();
  assert!(matches!(located.data(), Token::Num(42)));
  assert_eq!(located.span(), SimpleSpan::new(0, 2));
}

#[test]
fn expect_parse_input_with_located_err() {
  fn parse<'inp, Ctx: TestCx<'inp, E>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, Located<Token, SimpleSpan, &'inp str>, Ctx> {
    let expect_parser = expect(|t: &Token| {
      if matches!(t, Token::Num(_)) {
        Ok(())
      } else {
        Err(Expected::one(TokenKind::Num))
      }
    });
    let mut with_located = expect_parser.located();
    with_located.parse_input(inp)
  }
  let r = run(parse, "+");
  assert!(r.is_err());
}

// ── ParseState accessor coverage ────────────────────────────────────────────
// parse_state.rs: span(), emitter(), state(), state_mut(), slice()

#[test]
fn parse_state_accessors_via_map() {
  fn parse<'inp, Ctx: TestCx<'inp, E>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, Token, Ctx> {
    expect(|t: &Token| {
      if matches!(t, Token::Num(_)) {
        Ok(())
      } else {
        Err(Expected::one(TokenKind::Num))
      }
    })
    .map_with(|tok: Token, mut ps: ParseState<'_, 'inp, Ctx>| {
      // Exercise all parse_state accessors
      let _span = ps.span();
      let _emitter = ps.emitter();
      // An owned clone now, and this lexer's state is `()`; the call is the subject here.
      ps.state();
      let _state_mut = ps.state_mut();
      let _slice = ps.text();
      tok
    })
    .parse_input(inp)
  }
  let r = run(parse, "42");
  assert!(matches!(r.unwrap(), Token::Num(42)));
}

// ── try_expect coverage ──────────────────────────────────────────────────────

#[derive(Debug)]
struct TryExpectE;
impl From<()> for TryExpectE {
  fn from(_: ()) -> Self {
    TryExpectE
  }
}
impl<'a, T, Kind: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, Kind, S, Lang>>
  for TryExpectE
{
  fn from(_: UnexpectedToken<'a, T, Kind, S, Lang>) -> Self {
    TryExpectE
  }
}
impl From<UnexpectedEot> for TryExpectE {
  fn from(_: UnexpectedEot) -> Self {
    TryExpectE
  }
}

// ── try_expect_<punct> methods ──────────────────────────────────────────────

#[test]
fn try_expect_comma_success() {
  fn parse<'inp>(
    inp: &mut Input<'inp, Cx<'inp, TryExpectE>>,
  ) -> PResult<'inp, bool, Cx<'inp, TryExpectE>> {
    Ok(inp.eat(TokenKind::Comma)?.is_some())
  }
  let r: Result<bool, _> = run(parse, ",");
  assert!(r.unwrap());
}

#[test]
fn try_expect_comma_decline() {
  fn parse<'inp>(
    inp: &mut Input<'inp, Cx<'inp, TryExpectE>>,
  ) -> PResult<'inp, bool, Cx<'inp, TryExpectE>> {
    Ok(inp.eat(TokenKind::Comma)?.is_none())
  }
  let r: Result<bool, _> = run(parse, "42");
  assert!(r.unwrap());
}

#[test]
fn try_expect_semicolon() {
  fn parse<'inp>(
    inp: &mut Input<'inp, Cx<'inp, TryExpectE>>,
  ) -> PResult<'inp, bool, Cx<'inp, TryExpectE>> {
    Ok(inp.eat(TokenKind::Semi)?.is_some())
  }
  let r: Result<bool, _> = run(parse, ";");
  assert!(r.unwrap());
}

#[test]
fn try_expect_open_paren() {
  fn parse<'inp>(
    inp: &mut Input<'inp, Cx<'inp, TryExpectE>>,
  ) -> PResult<'inp, bool, Cx<'inp, TryExpectE>> {
    Ok(inp.eat(TokenKind::LParen)?.is_some())
  }
  let r: Result<bool, _> = run(parse, "(");
  assert!(r.unwrap());
}

#[test]
fn try_expect_close_paren() {
  fn parse<'inp>(
    inp: &mut Input<'inp, Cx<'inp, TryExpectE>>,
  ) -> PResult<'inp, bool, Cx<'inp, TryExpectE>> {
    Ok(inp.eat(TokenKind::RParen)?.is_some())
  }
  let r: Result<bool, _> = run(parse, ")");
  assert!(r.unwrap());
}

#[test]
fn try_expect_open_bracket() {
  fn parse<'inp>(
    inp: &mut Input<'inp, Cx<'inp, TryExpectE>>,
  ) -> PResult<'inp, bool, Cx<'inp, TryExpectE>> {
    Ok(inp.eat(TokenKind::LBracket)?.is_some())
  }
  let r: Result<bool, _> = run(parse, "[");
  assert!(r.unwrap());
}

#[test]
fn try_expect_close_bracket() {
  fn parse<'inp>(
    inp: &mut Input<'inp, Cx<'inp, TryExpectE>>,
  ) -> PResult<'inp, bool, Cx<'inp, TryExpectE>> {
    Ok(inp.eat(TokenKind::RBracket)?.is_some())
  }
  let r: Result<bool, _> = run(parse, "]");
  assert!(r.unwrap());
}

#[test]
fn try_expect_open_brace() {
  fn parse<'inp>(
    inp: &mut Input<'inp, Cx<'inp, TryExpectE>>,
  ) -> PResult<'inp, bool, Cx<'inp, TryExpectE>> {
    Ok(inp.eat(TokenKind::LBrace)?.is_some())
  }
  let r: Result<bool, _> = run(parse, "{");
  assert!(r.unwrap());
}

#[test]
fn try_expect_close_brace() {
  fn parse<'inp>(
    inp: &mut Input<'inp, Cx<'inp, TryExpectE>>,
  ) -> PResult<'inp, bool, Cx<'inp, TryExpectE>> {
    Ok(inp.eat(TokenKind::RBrace)?.is_some())
  }
  let r: Result<bool, _> = run(parse, "}");
  assert!(r.unwrap());
}

// ── try_expect with empty cache ─────────────────────────────────────────────

#[test]
fn try_expect_empty_cache_match() {
  fn parse<'inp>(
    inp: &mut Input<'inp, Cx<'inp, TryExpectE>>,
  ) -> PResult<'inp, bool, Cx<'inp, TryExpectE>> {
    let tok = inp.try_expect(|t| matches!(t.data(), Token::Num(_)))?;
    Ok(tok.is_some())
  }
  let r: Result<bool, _> = run(parse, "42");
  assert!(r.unwrap());
}

#[test]
fn try_expect_empty_cache_no_match() {
  fn parse<'inp>(
    inp: &mut Input<'inp, Cx<'inp, TryExpectE>>,
  ) -> PResult<'inp, bool, Cx<'inp, TryExpectE>> {
    let tok = inp.try_expect(|t| matches!(t.data(), Token::Comma))?;
    Ok(tok.is_none())
  }
  let r: Result<bool, _> = run(parse, "42");
  assert!(r.unwrap());
}

// ── try_expect_map with empty cache ─────────────────────────────────────────

#[test]
fn try_expect_map_success() {
  fn parse<'inp>(
    inp: &mut Input<'inp, Cx<'inp, TryExpectE>>,
  ) -> PResult<'inp, Option<i64>, Cx<'inp, TryExpectE>> {
    let result = inp.try_expect_map(|t| match t.data() {
      Token::Num(n) => Some(*n),
      _ => None,
    })?;
    Ok(result.map(|(n, _)| n))
  }
  let r: Result<Option<i64>, _> = run(parse, "42");
  assert_eq!(r.unwrap(), Some(42));
}

#[test]
fn try_expect_map_decline() {
  fn parse<'inp>(
    inp: &mut Input<'inp, Cx<'inp, TryExpectE>>,
  ) -> PResult<'inp, bool, Cx<'inp, TryExpectE>> {
    let result = inp.try_expect_map::<i64, _>(|t| match t.data() {
      Token::Num(n) => Some(*n),
      _ => None,
    })?;
    Ok(result.is_none())
  }
  let r: Result<bool, _> = run(parse, ",");
  assert!(r.unwrap());
}

// ── try_expect_and_then ─────────────────────────────────────────────────────

#[test]
fn try_expect_and_then_success() {
  fn parse<'inp>(
    inp: &mut Input<'inp, Cx<'inp, TryExpectE>>,
  ) -> PResult<'inp, Option<i64>, Cx<'inp, TryExpectE>> {
    let result = inp.try_expect_and_then(|t| match t.data() {
      Token::Num(n) => Some(Ok(*n)),
      _ => None,
    })?;
    Ok(result.map(|(n, _)| n))
  }
  let r: Result<Option<i64>, _> = run(parse, "42");
  assert_eq!(r.unwrap(), Some(42));
}

#[test]
fn try_expect_and_then_decline() {
  fn parse<'inp>(
    inp: &mut Input<'inp, Cx<'inp, TryExpectE>>,
  ) -> PResult<'inp, bool, Cx<'inp, TryExpectE>> {
    let result = inp.try_expect_and_then::<i64, _>(|t| match t.data() {
      Token::Num(n) => Some(Ok(*n)),
      _ => None,
    })?;
    Ok(result.is_none())
  }
  let r: Result<bool, _> = run(parse, ",");
  assert!(r.unwrap());
}

#[test]
fn try_expect_and_then_cached_decline() {
  fn parse<'inp>(
    inp: &mut Input<'inp, Cx<'inp, TryExpectE>>,
  ) -> PResult<'inp, bool, Cx<'inp, TryExpectE>> {
    let _ = inp.peek()?;
    let result = inp.try_expect_and_then::<i64, _>(|t| match t.data() {
      Token::Num(n) => Some(Ok(*n)),
      _ => None,
    })?;
    Ok(result.is_none())
  }
  let r: Result<bool, _> = run(parse, ",");
  assert!(r.unwrap());
}

#[test]
fn try_expect_and_then_cached_success() {
  fn parse<'inp>(
    inp: &mut Input<'inp, Cx<'inp, TryExpectE>>,
  ) -> PResult<'inp, Option<i64>, Cx<'inp, TryExpectE>> {
    let _ = inp.peek()?;
    let result = inp.try_expect_and_then(|t| match t.data() {
      Token::Num(n) => Some(Ok(*n)),
      _ => None,
    })?;
    Ok(result.map(|(n, _)| n))
  }
  let r: Result<Option<i64>, _> = run(parse, "42");
  assert_eq!(r.unwrap(), Some(42));
}
