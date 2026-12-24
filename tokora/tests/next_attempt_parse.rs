#![cfg(all(feature = "std", feature = "logos_0_16"))]
//! tokora's own tests of `attempt_parse`, moved to the new input by a script.
mod common;

use common::{E, Token, TokenKind};
use tokora::{
  emitter::Silent,
  next::{Fail, Input, PResult, ParseInput, ParserContext, logos::LogosLexer, parse as parse_door, parse::expect},
  utils::Expected,
};

/// The error converts in one place.
type Ctx<'a> = ParserContext<'a, LogosLexer<'a, Token>, E, Silent<E>>;

fn run<'a, P: ParseInput<'a, Ctx<'a>>>(parser: P, src: &'a str) -> PResult<'a, P::Output, Ctx<'a>> {
  parse_door::<Ctx<'a>, _>(parser, src)
}

fn parse_num<'inp>(inp: &mut Input<'inp, Ctx<'inp>>) -> PResult<'inp, i64, Ctx<'inp>> {
  expect(|t: &Token| if matches!(t, Token::Num(_)) { Ok(()) } else { Err(Expected::one(TokenKind::Num)) })
    .map(|t| match t {
      Token::Num(n) => n,
      _ => unreachable!(),
    })
    .parse_input(inp)
}

#[test]
fn attempt_parse_rolls_a_decline_back_so_the_token_is_seen_again() {
  use tokora::ParseAttempt;

  fn parse<'inp>(inp: &mut Input<'inp, Ctx<'inp>>) -> PResult<'inp, (ParseAttempt<i64>, i64), Ctx<'inp>> {
    // The speculation consumes a token and THEN declines. If the decline committed
    // instead of rolling back, the follow-up parse would see the second number.
    let attempt = inp.attempt_parse(|inp| {
      let _eaten = parse_num(inp)?;
      Ok::<_, Fail<E>>(ParseAttempt::<i64>::Decline)
    })?;
    let after = parse_num(inp)?;
    Ok((attempt, after))
  }

  let (attempt, after) = run(parse, "1 2")
    .unwrap();
  assert_eq!(attempt, ParseAttempt::Decline);
  assert_eq!(
    after, 1,
    "a declined attempt rolled back, so the follow-up parse re-reads the FIRST number"
  );
}

#[test]
fn attempt_parse_keeps_an_accept_and_propagates_an_error_after_rolling_back() {
  use tokora::ParseAttempt;

  // Accept commits: the follow-up parse reads the second number.
  fn accept<'inp>(inp: &mut Input<'inp, Ctx<'inp>>) -> PResult<'inp, (i64, i64), Ctx<'inp>> {
    let taken = inp.attempt_parse(|inp| parse_num(inp).map(ParseAttempt::Accept))?;
    let after = parse_num(inp)?;
    Ok((taken.unwrap_accept(), after))
  }
  let (taken, after) = run(accept, "1 2")
    .unwrap();
  assert_eq!((taken, after), (1, 2));

  // `Err` rolls back too, and the error arrives untouched.
  fn err<'inp>(inp: &mut Input<'inp, Ctx<'inp>>) -> PResult<'inp, i64, Ctx<'inp>> {
    let outcome = inp.attempt_parse(|inp| {
      let _eaten = parse_num(inp)?;
      Err::<ParseAttempt<i64>, Fail<E>>(E.into())
    });
    assert!(outcome.is_err(), "the closure's error propagates");
    parse_num(inp)
  }
  let after = run(err, "1 2")
    .unwrap();
  assert_eq!(
    after, 1,
    "an errored attempt rolled back, so the follow-up parse re-reads the FIRST number"
  );
}

