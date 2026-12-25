//! Today's `cmpl_pins` tests over the next layer: each chain infers at a concrete context, with no
//! turbofish and no annotation. Today's completeness parameter is a fact at run time now, so there is
//! one parameter less to infer.

use tokora::next::combinator::{Any, Map};

use crate::support::*;

fn num_tok<'inp>(t: &Token) -> Result<(), Expected<'inp, TokenKind>> {
  if matches!(t, Token::Num(_)) {
    Ok(())
  } else {
    Err(Expected::one(TokenKind::Num))
  }
}

fn as_num(t: Token) -> i64 {
  match t {
    Token::Num(n) => n,
    _ => unreachable!(),
  }
}

/// A grammar that only says whether a text is one.
fn parsed<'inp, O>(
  parser: impl ParseInput<'inp, Cx<'inp>, Output = O>,
  src: &'inp str,
) -> Result<O, ()> {
  run(parser, src)
}

#[test]
fn t1_oracle_chain_annotation_free() {
  fn parse<'inp, C: TestCx<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, i64, C> {
    expect(num_tok).map(as_num).parse_input(inp)
  }
  assert_eq!(parsed(parse, "42"), Ok(42));
}

#[test]
fn t2_two_deep() {
  fn parse<'inp, C: TestCx<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, i64, C> {
    expect(num_tok).map(as_num).map(|n| n * 2).parse_input(inp)
  }
  assert_eq!(parsed(parse, "21"), Ok(42));
}

#[test]
fn t3_then_chain() {
  fn parse<'inp, C: TestCx<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, (i64, i64), C> {
    expect(num_tok)
      .map(as_num)
      .then(expect(num_tok).map(as_num))
      .parse_input(inp)
  }
  assert_eq!(parsed(parse, "1 2"), Ok((1, 2)));
}

#[test]
fn t4_split_statement() {
  fn parse<'inp, C: TestCx<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, i64, C> {
    let mut p = expect(num_tok).map(as_num);
    p.parse_input(inp)
  }
  assert_eq!(parsed(parse, "7"), Ok(7));
}

#[test]
fn t7_generic_wrap_single_bound() {
  fn wrap<'inp, C: TestCx<'inp>>(
    p: impl ParseInput<'inp, C, Output = i64>,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, i64, C> {
    p.map(|n| n + 1).parse_input(inp)
  }
  fn parse<'inp, C: TestCx<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, i64, C> {
    wrap(expect(num_tok).map(as_num), inp)
  }
  assert_eq!(parsed(parse, "41"), Ok(42));
}

#[test]
fn t8_closure_rooted() {
  fn parse<'inp, C: TestCx<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, i64, C> {
    (|inp: &mut Input<'inp, C>| expect(num_tok).map(as_num).parse_input(inp))
      .map(|n| n - 1)
      .parse_input(inp)
  }
  assert_eq!(parsed(parse, "43"), Ok(42));
}

/// The type that a chain is written as names its parsers and functions, and of the context only where the parser needs it.
#[test]
fn t9_written_type_default_position() {
  fn step(t: Token) -> i64 {
    as_num(t)
  }
  fn parse<'inp, C: TestCx<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, i64, C> {
    let mut m: Map<Any<C>, fn(Token) -> i64> = any().map(step as fn(Token) -> i64);
    m.parse_input(inp)
  }
  assert_eq!(parsed(parse, "5"), Ok(5));
}

#[test]
fn t10_s_class_atop_generic_subchain() {
  fn parse<'inp, C: TestCx<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, i64, C> {
    expect(num_tok)
      .map(as_num)
      .peek_then(|_: &mut Ahead<'_, 'inp, C>| Ok(()))
      .parse_input(inp)
  }
  assert_eq!(parsed(parse, "42"), Ok(42));
}

#[test]
fn t11_delimited_constructor_no_turbofish() {
  fn parse<'inp, C: TestCx<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, i64, C> {
    fn digit<'inp, C: TestCx<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, i64, C> {
      expect(num_tok).map(as_num).parse_input(inp)
    }
    parens(digit).parse_input(inp).map(|d| *d.data())
  }
  assert_eq!(parsed(parse, "(7)"), Ok(7));
}

#[test]
fn t12_by_ref_reuse() {
  fn parse<'inp, C: TestCx<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, (i64, i64), C> {
    let mut p = expect(num_tok).map(as_num);
    let a = ParseInput::<'inp, C>::by_ref(&mut p).parse_input(inp)?;
    let b = ParseInput::<'inp, C>::by_ref(&mut p).parse_input(inp)?;
    Ok((a, b))
  }
  assert_eq!(parsed(parse, "3 4"), Ok((3, 4)));
}
