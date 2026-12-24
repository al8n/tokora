#![cfg(all(feature = "std", feature = "logos_0_16"))]
//! tokora's own tests of `try_expect`, `expect` and its spans, moved to the new input by a script.
//! The bodies are what they were; the signatures name one context.
mod common;

use common::{TestLexer as OldLexer, Token, TokenKind};
use tokora::{
  SimpleSpan,
  next::{Context, Emitter, FatalContext, Input, Limits, PResult, ParseInput, ParserContext, Problem, logos::LogosLexer, parse as parse_door, parse::expect, parse_with},
  punct::*,
  slice::Sliced,
  span::{Located, Spanned},
  utils::Expected,
};

type E = ();
type TestLexer<'inp> = LogosLexer<'inp, Token>;
#[allow(unused)]
type Unused<'inp> = OldLexer<'inp>;

#[derive(Debug)]
struct TryExpectE;
impl<'inp> From<Problem<'inp, TestLexer<'inp>>> for TryExpectE {
  fn from(_: Problem<'inp, TestLexer<'inp>>) -> Self {
    TryExpectE
  }
}
struct TestEm;
impl<'inp> Emitter<'inp, TestLexer<'inp>, TryExpectE> for TestEm {
  type Mark = ();
  fn mark(&mut self) {}
  fn rewind(&mut self, _: ()) {}
  fn error(&mut self, _: SimpleSpan, error: TryExpectE) -> Result<(), TryExpectE> {
    Err(error)
  }
}
type TestCtx<'inp> = ParserContext<'inp, TestLexer<'inp>, TryExpectE, TestEm>;
fn run<'a, P: ParseInput<'a, TestCtx<'a>>>(parser: P, src: &'a str) -> PResult<'a, P::Output, TestCtx<'a>> {
  parse_with::<TestCtx<'a>, _>(parser, src, Default::default(), TestEm, Limits::DEFAULT).0
}

#[test]
fn expect_parse_input_with_spanned_ok() {
  fn parse<'inp, C: Context<'inp, Lexer = TestLexer<'inp>, Error = E>>(inp: &mut Input<'inp, C>) -> PResult<'inp, Spanned<Token, SimpleSpan>, C> {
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
  let r = parse_door::<FatalContext<'_, TestLexer<'_>, E>, _>(parse, "42");
  let spanned = r.unwrap();
  assert!(matches!(spanned.data(), Token::Num(42)));
  assert_eq!(spanned.span(), SimpleSpan::new(0, 2));
}

#[test]
fn expect_parse_input_with_spanned_err() {
  fn parse<'inp, C: Context<'inp, Lexer = TestLexer<'inp>, Error = E>>(inp: &mut Input<'inp, C>) -> PResult<'inp, Spanned<Token, SimpleSpan>, C> {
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
  let r = parse_door::<FatalContext<'_, TestLexer<'_>, E>, _>(parse, "+");
  assert!(r.is_err());
}

#[test]
fn expect_parse_input_with_sliced_ok() {
  fn parse<'inp, C: Context<'inp, Lexer = TestLexer<'inp>, Error = E>>(inp: &mut Input<'inp, C>) -> PResult<'inp, Sliced<Token, &'inp str>, C> {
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
  let r = parse_door::<FatalContext<'_, TestLexer<'_>, E>, _>(parse, "42");
  let sliced = r.unwrap();
  assert!(matches!(sliced.data(), Token::Num(42)));
}

#[test]
fn expect_parse_input_with_sliced_err() {
  fn parse<'inp, C: Context<'inp, Lexer = TestLexer<'inp>, Error = E>>(inp: &mut Input<'inp, C>) -> PResult<'inp, Sliced<Token, &'inp str>, C> {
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
  let r = parse_door::<FatalContext<'_, TestLexer<'_>, E>, _>(parse, "+");
  assert!(r.is_err());
}

#[test]
fn expect_with_sliced_slices_each_current_token() {
  fn parse<'inp, C: Context<'inp, Lexer = TestLexer<'inp>, Error = E>>(inp: &mut Input<'inp, C>) -> PResult<'inp, (&'inp str, &'inp str), C> {
    let mut first = expect(|t: &Token| {
        if matches!(t, Token::Num(_)) {
          Ok(())
        } else {
          Err(Expected::one(TokenKind::Num))
        }
      }).sliced();
    let a = first.parse_input(inp)?;
    let mut second = expect(|t: &Token| {
        if matches!(t, Token::Num(_)) {
          Ok(())
        } else {
          Err(Expected::one(TokenKind::Num))
        }
      }).sliced();
    let b = second.parse_input(inp)?;
    Ok((a.slice(), b.slice()))
  }
  let r = parse_door::<FatalContext<'_, TestLexer<'_>, E>, _>(parse, "12 34");
  assert_eq!(r.unwrap(), ("12", "34"));
}

#[test]
fn expect_with_located_reports_each_current_token() {
  fn parse<'inp, C: Context<'inp, Lexer = TestLexer<'inp>, Error = E>>(inp: &mut Input<'inp, C>) -> PResult<'inp, (SimpleSpan, &'inp str), C> {
    let mut first = expect(|t: &Token| {
        if matches!(t, Token::Num(_)) {
          Ok(())
        } else {
          Err(Expected::one(TokenKind::Num))
        }
      }).located();
    let _ = first.parse_input(inp)?;
    let mut second = expect(|t: &Token| {
        if matches!(t, Token::Num(_)) {
          Ok(())
        } else {
          Err(Expected::one(TokenKind::Num))
        }
      }).located();
    let b = second.parse_input(inp)?;
    Ok((b.span(), b.slice()))
  }
  let r = parse_door::<FatalContext<'_, TestLexer<'_>, E>, _>(parse, "12 34");
  assert_eq!(r.unwrap(), (SimpleSpan::new(3, 5), "34"));
}

#[test]
fn expect_parse_input_with_located_ok() {
  fn parse<'inp, C: Context<'inp, Lexer = TestLexer<'inp>, Error = E>>(inp: &mut Input<'inp, C>) -> PResult<'inp, Located<Token, SimpleSpan, &'inp str>, C> {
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
  let r = parse_door::<FatalContext<'_, TestLexer<'_>, E>, _>(parse, "42");
  let located = r.unwrap();
  assert!(matches!(located.data(), Token::Num(42)));
  assert_eq!(located.span(), SimpleSpan::new(0, 2));
}

#[test]
fn expect_parse_input_with_located_err() {
  fn parse<'inp, C: Context<'inp, Lexer = TestLexer<'inp>, Error = E>>(inp: &mut Input<'inp, C>) -> PResult<'inp, Located<Token, SimpleSpan, &'inp str>, C> {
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
  let r = parse_door::<FatalContext<'_, TestLexer<'_>, E>, _>(parse, "+");
  assert!(r.is_err());
}

#[test]
fn try_expect_comma_success() {
  fn parse<'inp>(inp: &mut Input<'inp, TestCtx<'inp>>) -> PResult<'inp, bool, TestCtx<'inp>> {
    Ok(inp.try_expect_is(Comma::UNIT)?.is_some())
  }
  let r = run(parse, ",");
  assert!(r.unwrap());
}

#[test]
fn try_expect_comma_decline() {
  fn parse<'inp>(inp: &mut Input<'inp, TestCtx<'inp>>) -> PResult<'inp, bool, TestCtx<'inp>> {
    Ok(inp.try_expect_is(Comma::UNIT)?.is_none())
  }
  let r = run(parse, "42");
  assert!(r.unwrap());
}

#[test]
fn try_expect_semicolon() {
  fn parse<'inp>(inp: &mut Input<'inp, TestCtx<'inp>>) -> PResult<'inp, bool, TestCtx<'inp>> {
    Ok(inp.try_expect_is(Semicolon::UNIT)?.is_some())
  }
  let r = run(parse, ";");
  assert!(r.unwrap());
}

#[test]
fn try_expect_open_paren() {
  fn parse<'inp>(inp: &mut Input<'inp, TestCtx<'inp>>) -> PResult<'inp, bool, TestCtx<'inp>> {
    Ok(inp.try_expect_is(OpenParen::UNIT)?.is_some())
  }
  let r = run(parse, "(");
  assert!(r.unwrap());
}

#[test]
fn try_expect_close_paren() {
  fn parse<'inp>(inp: &mut Input<'inp, TestCtx<'inp>>) -> PResult<'inp, bool, TestCtx<'inp>> {
    Ok(inp.try_expect_is(CloseParen::UNIT)?.is_some())
  }
  let r = run(parse, ")");
  assert!(r.unwrap());
}

#[test]
fn try_expect_open_bracket() {
  fn parse<'inp>(inp: &mut Input<'inp, TestCtx<'inp>>) -> PResult<'inp, bool, TestCtx<'inp>> {
    Ok(inp.try_expect_is(OpenBracket::UNIT)?.is_some())
  }
  let r = run(parse, "[");
  assert!(r.unwrap());
}

#[test]
fn try_expect_close_bracket() {
  fn parse<'inp>(inp: &mut Input<'inp, TestCtx<'inp>>) -> PResult<'inp, bool, TestCtx<'inp>> {
    Ok(inp.try_expect_is(CloseBracket::UNIT)?.is_some())
  }
  let r = run(parse, "]");
  assert!(r.unwrap());
}

#[test]
fn try_expect_open_brace() {
  fn parse<'inp>(inp: &mut Input<'inp, TestCtx<'inp>>) -> PResult<'inp, bool, TestCtx<'inp>> {
    Ok(inp.try_expect_is(OpenBrace::UNIT)?.is_some())
  }
  let r = run(parse, "{");
  assert!(r.unwrap());
}

#[test]
fn try_expect_close_brace() {
  fn parse<'inp>(inp: &mut Input<'inp, TestCtx<'inp>>) -> PResult<'inp, bool, TestCtx<'inp>> {
    Ok(inp.try_expect_is(CloseBrace::UNIT)?.is_some())
  }
  let r = run(parse, "}");
  assert!(r.unwrap());
}

#[test]
fn try_expect_empty_cache_match() {
  fn parse<'inp>(inp: &mut Input<'inp, TestCtx<'inp>>) -> PResult<'inp, bool, TestCtx<'inp>> {
    let tok = inp.try_expect(|t| matches!(t.data(), Token::Num(_)))?;
    Ok(tok.is_some())
  }
  let r = run(parse, "42");
  assert!(r.unwrap());
}

#[test]
fn try_expect_empty_cache_no_match() {
  fn parse<'inp>(inp: &mut Input<'inp, TestCtx<'inp>>) -> PResult<'inp, bool, TestCtx<'inp>> {
    let tok = inp.try_expect(|t| matches!(t.data(), Token::Comma))?;
    Ok(tok.is_none())
  }
  let r = run(parse, "42");
  assert!(r.unwrap());
}

#[test]
fn try_expect_map_success() {
  fn parse<'inp>(inp: &mut Input<'inp, TestCtx<'inp>>) -> PResult<'inp, Option<i64>, TestCtx<'inp>> {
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
  fn parse<'inp>(inp: &mut Input<'inp, TestCtx<'inp>>) -> PResult<'inp, bool, TestCtx<'inp>> {
    let result = inp.try_expect_map::<i64, _>(|t| match t.data() {
      Token::Num(n) => Some(*n),
      _ => None,
    })?;
    Ok(result.is_none())
  }
  let r = run(parse, ",");
  assert!(r.unwrap());
}

#[test]
fn try_expect_and_then_success() {
  fn parse<'inp>(inp: &mut Input<'inp, TestCtx<'inp>>) -> PResult<'inp, Option<i64>, TestCtx<'inp>> {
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
  fn parse<'inp>(inp: &mut Input<'inp, TestCtx<'inp>>) -> PResult<'inp, bool, TestCtx<'inp>> {
    let result = inp.try_expect_and_then::<i64, _>(|t| match t.data() {
      Token::Num(n) => Some(Ok(*n)),
      _ => None,
    })?;
    Ok(result.is_none())
  }
  let r = run(parse, ",");
  assert!(r.unwrap());
}

#[test]
fn try_expect_and_then_cached_decline() {
  fn parse<'inp>(inp: &mut Input<'inp, TestCtx<'inp>>) -> PResult<'inp, bool, TestCtx<'inp>> {
    let _ = inp.peek()?;
    let result = inp.try_expect_and_then::<i64, _>(|t| match t.data() {
      Token::Num(n) => Some(Ok(*n)),
      _ => None,
    })?;
    Ok(result.is_none())
  }
  let r = run(parse, ",");
  assert!(r.unwrap());
}

#[test]
fn try_expect_and_then_cached_success() {
  fn parse<'inp>(inp: &mut Input<'inp, TestCtx<'inp>>) -> PResult<'inp, Option<i64>, TestCtx<'inp>> {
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

