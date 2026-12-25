#![cfg(all(feature = "std", feature = "combinators"))]

//! A type of one's own where a function would do: a recovery, the folds of an expression, a parser
//! that fills a container.

use crate::support::*;
use tokora::next::{
  Parser,
  combinator::{
    InplaceRecoverInput, RecoverInput,
    repetition::{Accumulate, Collect, Repetition},
  },
  input::{Offset, Sp},
};

/// The one thing that is wrong with these texts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Wrong;

impl From<()> for Wrong {
  fn from((): ()) -> Self {
    Self
  }
}

impl<'a> From<UnexpectedTokenOf<'a, Cx<'a>>> for Wrong {
  fn from(_: UnexpectedTokenOf<'a, Cx<'a>>) -> Self {
    Self
  }
}

impl<Hint, Set: Clone + 'static> From<UnexpectedEnd<Hint, usize, (), Set>> for Wrong {
  fn from(_: UnexpectedEnd<Hint, usize, (), Set>) -> Self {
    Self
  }
}

type Cx<'inp> = ParserContext<'inp, TestLexer<'inp>, Wrong, Verbose<Wrong>>;
type In<'inp> = Input<'inp, Cx<'inp>>;

fn number<'inp>(inp: &mut In<'inp>) -> PResult<'inp, i64, Cx<'inp>> {
  match inp.next()? {
    Some(Spanned {
      data: Token::Num(n),
      ..
    }) => Ok(n),
    _ => Err(Wrong.into()),
  }
}

fn try_number<'inp>(inp: &mut In<'inp>) -> PResult<'inp, ParseAttempt<i64>, Cx<'inp>> {
  Ok(
    match inp.try_expect(|token| matches!(token.data, Token::Num(_)))? {
      Some(token) => match token.data {
        Token::Num(n) => ParseAttempt::Accept(n),
        _ => ParseAttempt::Decline,
      },
      None => ParseAttempt::Decline,
    },
  )
}

// ── a recovery ──

/// Passes over tokens up to one of a kind, and puts a value in their place. It has a name, and a
/// grammar hands it to many of its parsers.
#[derive(Debug, Clone, Copy)]
struct SkipTo {
  kind: TokenKind,
  value: i64,
}

impl<'inp> RecoverInput<'inp, Cx<'inp>, i64> for SkipTo {
  fn recover_input(&mut self, inp: &mut In<'inp>, error: Wrong) -> PResult<'inp, i64, Cx<'inp>> {
    let start = inp.here()?;
    inp.skip_while(|token| token.data.kind() != self.kind)?;
    inp.emit(inp.since(start), error)?;
    Ok(self.value)
  }
}

impl<'inp> InplaceRecoverInput<'inp, Cx<'inp>, i64> for SkipTo {
  fn inplace_recover_input(
    &mut self,
    inp: &mut In<'inp>,
    start: Offset<'inp, Cx<'inp>>,
    error: Wrong,
  ) -> PResult<'inp, i64, Cx<'inp>> {
    inp.emit(inp.since(start), error)?;
    Ok(self.value)
  }
}

#[test]
fn a_recovery_is_a_type_with_a_name() {
  let recovery = SkipTo {
    kind: TokenKind::Semi,
    value: -1,
  };
  let pair = |inp: &mut In<'_>| {
    let first = number.recover_with(recovery).parse_input(inp)?;
    inp.expect(TokenKind::Semi)?;
    let second = number.inplace_recover_with(recovery).parse_input(inp)?;
    Ok((first, second))
  };
  let (out, told) = Parser::new(pair)
    .with_emitter(Verbose::new())
    .run("a b ; +");
  assert_eq!(out, Ok((-1, -1)));
  let spans: Vec<_> = told.errors().keys().copied().collect();
  assert_eq!(spans, [SimpleSpan::new(0, 3), SimpleSpan::new(6, 7)]);
}

// ── the folds of an expression ──

#[cfg(feature = "pratt")]
mod folds {
  use super::*;
  use tokora::next::pratt::{PrattFoldTokens, Spelled, SpelledSides};

  impl From<NonAssociativeChain> for Wrong {
    fn from(_: NonAssociativeChain) -> Self {
      Self
    }
  }

  struct Sums;

  impl PrattToken<'_, Sums, u8> for Token {
    fn try_pratt_lhs(&self) -> Option<PrattLHS<(), (), u8>> {
      match self {
        Token::Num(_) => Some(PrattLHS::Operand(())),
        Token::Minus => Some(PrattLHS::Prefix(Precedenced::new((), 9))),
        _ => None,
      }
    }

    fn try_pratt_rhs(&self) -> Option<PrattRHS<(), (), (), (), u8>> {
      match self {
        Token::Plus => Some(PrattRHS::Infix(Precedenced::new(PrattInfix::Left(()), 1))),
        Token::Star => Some(PrattRHS::Infix(Precedenced::new(PrattInfix::Left(()), 2))),
        Token::Semi => Some(PrattRHS::Postfix(Precedenced::new((), 3))),
        _ => None,
      }
    }
  }

  /// Works an expression out, and counts its folds.
  #[derive(Debug, Default)]
  struct Sum {
    folds: usize,
  }

  fn value(token: &Token) -> i64 {
    match token {
      Token::Num(n) => *n,
      _ => unreachable!("an operand is a number"),
    }
  }

  type Out<'inp> = PResult<'inp, Spelled<'inp, Cx<'inp>>, Cx<'inp>>;

  impl<'inp> PrattFoldTokens<'inp, Cx<'inp>> for Sum {
    fn fold_prefix(
      &mut self,
      operator: Spelled<'inp, Cx<'inp>>,
      operand: Spelled<'inp, Cx<'inp>>,
      inp: &mut In<'inp>,
    ) -> Out<'inp> {
      self.folds += 1;
      let value = Token::Num(-value(&operand.data));
      Ok(Spanned::new(inp.since(operator.span.start()), value))
    }

    fn fold_infix(
      &mut self,
      left: Spelled<'inp, Cx<'inp>>,
      right: Spelled<'inp, Cx<'inp>>,
      operator: SpelledSides<'inp, Cx<'inp>>,
      inp: &mut In<'inp>,
    ) -> Out<'inp> {
      self.folds += 1;
      let (a, b) = (value(&left.data), value(&right.data));
      let value = match operator.data {
        PrattInfix::Left(Token::Plus) => a + b,
        _ => a * b,
      };
      Ok(Spanned::new(
        inp.since(left.span.start()),
        Token::Num(value),
      ))
    }

    fn fold_postfix(
      &mut self,
      operand: Spelled<'inp, Cx<'inp>>,
      _: Spelled<'inp, Cx<'inp>>,
      _: &mut In<'inp>,
    ) -> Out<'inp> {
      self.folds += 1;
      Ok(operand)
    }
  }

  const SUMS: PrattTable<Sums, u8> = PrattTable::new();

  #[test]
  fn the_folds_of_an_expression_are_a_type_with_fields() {
    let mut sum = Sum::default();
    let mut inp = In::new("1 + 2 * - 3; ]", Verbose::new());
    let out = inp.pratt_by(SUMS, &mut sum, 0);
    let out = out.expect("no error").expect("an expression");
    assert_eq!(
      (out.data, out.span),
      (Token::Num(-5), SimpleSpan::new(0, 12))
    );
    assert_eq!(sum.folds, 4);
    assert_eq!(inp.pratt_by(SUMS, &mut sum, 0), Ok(None));
    assert_eq!(sum.folds, 4);
  }
}

// ── a parser that fills a container ──

/// `3 7`: three times seven. No repetition of the crate reads this.
struct Times;

impl<'inp, K> Accumulate<'inp, Cx<'inp>, K> for Times
where
  K: Container<i64>,
{
  fn accumulate(
    &mut self,
    into: &mut K,
    inp: &mut In<'inp>,
  ) -> PResult<'inp, Sp<'inp, Cx<'inp>>, Cx<'inp>> {
    let start = inp.here()?;
    let (times, value) = number.then(number).parse_input(inp)?;
    for _ in 0..times {
      let _ = into.push(value);
    }
    Ok(inp.since(start))
  }
}

/// Collects whatever accumulates numbers.
fn numbers<'inp, R>(rows: R) -> impl ParseInput<'inp, Cx<'inp>, Output = Vec<i64>>
where
  R: Accumulate<'inp, Cx<'inp>, Vec<i64>>,
{
  Collect::new(rows, Vec::new())
}

#[test]
fn a_parser_of_ones_own_fills_the_container_that_is_named() {
  let run = |src| In::new(src, Verbose::new());
  assert_eq!(numbers(Times).parse_input(&mut run("3 7")), Ok(vec![7; 3]));
  let list: Repetition<_> = try_number.repeated();
  assert_eq!(
    numbers(list).parse_input(&mut run("1 2 3")),
    Ok(vec![1, 2, 3])
  );
  let mut kept = vec![0];
  let span = Times.accumulate(&mut kept, &mut run("2 5"));
  assert_eq!((span, kept), (Ok(SimpleSpan::new(0, 3)), vec![0, 5, 5]));
}
