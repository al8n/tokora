#![cfg(all(feature = "std", feature = "logos_0_16"))]
//! tokora's own tests of `attempt` and of three combinators, moved to the new input by a script.
mod common;

use common::Token;
use tokora::{
  ParseAttempt,
  next::{Context, FatalContext, Input, PResult, ParseInput, TryParseInput, logos::LogosLexer, parse as parse_door, parse::try_expect},
};

type E = ();
type TestLexer<'inp> = LogosLexer<'inp, Token>;

fn try_num<'inp, C: Context<'inp, Lexer = TestLexer<'inp>, Error = E>>(inp: &mut Input<'inp, C>) -> PResult<'inp, ParseAttempt<i64>, C> {
  Ok(inp.try_expect_map(|t| if let Token::Num(n) = t.data { Some(*n) } else { None })?.map(|(n, _)| n).into())
}

#[test]
fn attempt_success_preserves_state() {
  fn parse<'inp, C: Context<'inp, Lexer = TestLexer<'inp>, Error = ()>>(inp: &mut Input<'inp, C>) -> PResult<'inp, i64, C> {
    let result = inp.attempt(|inp| {
      let tok = inp.next().ok()??;
      match tok.into_data() {
        Token::Num(n) => Some(n),
        _ => None,
      }
    });
    Ok(result.unwrap_or(-1))
  }
  let result = parse_door::<FatalContext<'_, TestLexer<'_>, E>, _>(parse, "42").unwrap();
  assert_eq!(result, 42);
}

#[test]
fn attempt_failure_rolls_back() {
  fn parse<'inp, C: Context<'inp, Lexer = TestLexer<'inp>, Error = ()>>(inp: &mut Input<'inp, C>) -> PResult<'inp, (Option<i64>, Option<Token>), C> {
    let attempt_result = inp.attempt(|inp| {
      let tok = inp.next().ok()??;
      match tok.data() {
        Token::Plus => Some(0i64),
        _ => None,
      }
    });
    let next = inp.next()?.map(|s| s.into_data());
    Ok((attempt_result, next))
  }
  let (attempt_result, next) = parse_door::<FatalContext<'_, TestLexer<'_>, E>, _>(parse, "42").unwrap();
  assert!(attempt_result.is_none());
  assert!(matches!(next, Some(Token::Num(42))));
}

#[test]
fn inputref_attempt_failure_restores_state() {
  // Covers input_ref/mod.rs line 194: attempt() returning None -> restore
  fn parse<'inp, C: Context<'inp, Lexer = TestLexer<'inp>, Error = ()>>(inp: &mut Input<'inp, C>) -> PResult<'inp, i64, C> {
    // Attempt to consume a Plus — will fail since input starts with "42"
    let failed = inp.attempt(|i| {
      let tok = i.next().ok()??;
      if matches!(tok.data(), Token::Plus) {
        Some(99i64)
      } else {
        None
      }
    });
    assert!(failed.is_none());

    // After failed attempt, cursor is restored, so we can still read "42"
    match inp.next()? {
      Some(tok) => match tok.into_data() {
        Token::Num(n) => Ok(n),
        _ => Err(().into()),
      },
      None => Err(().into()),
    }
  }

  let r = parse_door::<FatalContext<'_, TestLexer<'_>, E>, _>(parse, "42");
  assert_eq!(r.unwrap(), 42);
}

#[test]
fn inputref_attempt_success() {
  // Covers attempt() success branch
  fn parse<'inp, C: Context<'inp, Lexer = TestLexer<'inp>, Error = ()>>(inp: &mut Input<'inp, C>) -> PResult<'inp, i64, C> {
    let result = inp.attempt(|i| {
      let tok = i.next().ok()??;
      match tok.into_data() {
        Token::Num(n) => Some(n),
        _ => None,
      }
    });
    Ok(result.unwrap_or(0))
  }

  let r = parse_door::<FatalContext<'_, TestLexer<'_>, E>, _>(parse, "42");
  assert_eq!(r.unwrap(), 42);
}

#[test]
fn inputref_set_span_after_consume_within_bounds() {
  // Covers input_ref/mod.rs lines 161-163 (no cache, new.end < input.len())
  // by consuming tokens from a multi-token input
  fn parse<'inp, C: Context<'inp, Lexer = TestLexer<'inp>, Error = ()>>(inp: &mut Input<'inp, C>) -> PResult<'inp, Vec<i64>, C> {
    let mut nums = Vec::new();
    while let Some(tok) = inp.next()? {
      if let Token::Num(n) = tok.into_data() {
        nums.push(n);
      }
    }
    Ok(nums)
  }

  let r = parse_door::<FatalContext<'_, TestLexer<'_>, E>, _>(parse, "1 2 3");
  assert_eq!(r.unwrap(), vec![1, 2, 3]);
}

#[test]
fn expect_try_parse_input_accept() {
  fn parse<'inp, C: Context<'inp, Lexer = TestLexer<'inp>, Error = ()>>(inp: &mut Input<'inp, C>) -> PResult<'inp, ParseAttempt<Token>, C> {
    try_expect(|t: &Token| matches!(t, Token::Plus)).try_parse_input(inp)
  }

  let result = parse_door::<FatalContext<'_, TestLexer<'_>, E>, _>(parse, "+").unwrap();
  assert!(matches!(result, ParseAttempt::Accept(Token::Plus)));
}

#[test]
fn expect_try_parse_input_decline_mismatch() {
  fn parse<'inp, C: Context<'inp, Lexer = TestLexer<'inp>, Error = ()>>(inp: &mut Input<'inp, C>) -> PResult<'inp, ParseAttempt<Token>, C> {
    try_expect(|t: &Token| matches!(t, Token::Plus)).try_parse_input(inp)
  }

  let result = parse_door::<FatalContext<'_, TestLexer<'_>, E>, _>(parse, "42").unwrap();
  assert_eq!(result, ParseAttempt::Decline);
}

#[test]
fn expect_try_parse_input_decline_empty() {
  fn parse<'inp, C: Context<'inp, Lexer = TestLexer<'inp>, Error = ()>>(inp: &mut Input<'inp, C>) -> PResult<'inp, ParseAttempt<Token>, C> {
    try_expect(|t: &Token| matches!(t, Token::Plus)).try_parse_input(inp)
  }

  let result = parse_door::<FatalContext<'_, TestLexer<'_>, E>, _>(parse, "").unwrap();
  assert_eq!(result, ParseAttempt::Decline);
}

#[test]
fn map_try_parse_input_accept() {
  fn parse<'inp, C: Context<'inp, Lexer = TestLexer<'inp>, Error = ()>>(inp: &mut Input<'inp, C>) -> PResult<'inp, ParseAttempt<i64>, C> {
    TryParseInput::try_parse_input(&mut tokora::next::parse::try_map(try_num, |n| n * 10), inp)
  }

  let result = parse_door::<FatalContext<'_, TestLexer<'_>, E>, _>(parse, "42").unwrap();
  assert_eq!(result, ParseAttempt::Accept(420));
}

#[test]
fn map_try_parse_input_decline() {
  fn parse<'inp, C: Context<'inp, Lexer = TestLexer<'inp>, Error = ()>>(inp: &mut Input<'inp, C>) -> PResult<'inp, ParseAttempt<i64>, C> {
    TryParseInput::try_parse_input(&mut tokora::next::parse::try_map(try_num, |n| n * 10), inp)
  }

  let result = parse_door::<FatalContext<'_, TestLexer<'_>, E>, _>(parse, "+").unwrap();
  assert_eq!(result, ParseAttempt::Decline);
}

#[test]
fn map_try_parse_input_empty() {
  fn parse<'inp, C: Context<'inp, Lexer = TestLexer<'inp>, Error = ()>>(inp: &mut Input<'inp, C>) -> PResult<'inp, ParseAttempt<i64>, C> {
    TryParseInput::try_parse_input(&mut tokora::next::parse::try_map(try_num, |n| n * 10), inp)
  }

  let result = parse_door::<FatalContext<'_, TestLexer<'_>, E>, _>(parse, "").unwrap();
  assert_eq!(result, ParseAttempt::Decline);
}

