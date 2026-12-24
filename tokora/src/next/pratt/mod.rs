//! Expressions with operators, by precedence.
//!
//! | | reads | gives |
//! |---|---|---|
//! | [`Input::pratt`](super::Input::pratt) | tokens that say themselves what they are, by [`PrattToken`] | one token |
//! | [`pratt()`] | two parsers: one for operands and prefix operators, one for the others | what the folds make, on the call stack |
//! | [`flat()`] | a parser for operands, and tokens that say what an operator is | the same on a stack of its own, or the items one by one for a [`PrattHandler`] |
//!
//! [`PrattTable`] makes the two parsers for [`pratt()`] out of [`PrattToken`].
//!
//! What an expression can find wrong is an operator without its operand, and two operators side by
//! side that do not associate. A parser that names an operator and takes none has
//! [`Halt::Stuck`](super::Halt::Stuck) as its answer: it would do so for ever.

use super::{
  context::Context,
  failure::{Failure, FailureOf, Halt, PResult},
  input::{Input, Offset, Sp, Tok},
  parse::{ParseAttempt, ParseInput, TryParseInput},
};
use crate::span::Spanned;

mod expr;
mod flat;
mod fold;
mod table;
mod token;

pub use crate::{
  pratt::{
    DefaultPrattStack, PrattFrame, PrattInfix, PrattInfixReduction, PrattLHS, PrattOffer,
    PrattPending, PrattPoll, PrattPostfixReduction, PrattPower, PrattPrefixReduction, PrattRHS,
    PrattReduction, PrattRefusal, PrattRefused, PrattResolver, PrattStack, Precedenced,
  },
  token::PrattToken,
};
pub use expr::{Pratt, pratt};
pub use flat::{Bare, Bounded, Checked, Flat, FlatMode, Open, PrattHandler, SpelledInfix, flat};
pub use fold::{FlatFold, Frame};
pub use table::{PrattTable, PrattTableLHS, PrattTableRHS};

/// A token with its span.
pub type Spelled<'inp, C> = Spanned<Tok<'inp, C>, Sp<'inp, C>>;

/// Makes an expression of a prefix operator and its operand.
///
/// A function `(&mut Input, operand, operator)` is one.
pub trait PrattFoldPrefix<'inp, Power, Operator, O, C: Context<'inp>> {
  /// Folds.
  fn fold_prefix(
    &mut self,
    inp: &mut Input<'inp, C>,
    operand: O,
    operator: Precedenced<Operator, Power>,
  ) -> PResult<'inp, O, C>;
}

/// Makes an expression of an operator between two operands.
///
/// A function `(&mut Input, left, right, operator)` is one.
pub trait PrattFoldInfix<'inp, Power, Left, Right, Neither, O, C: Context<'inp>> {
  /// Folds.
  fn fold_infix(
    &mut self,
    inp: &mut Input<'inp, C>,
    left: O,
    right: O,
    operator: Precedenced<PrattInfix<Left, Right, Neither>, Power>,
  ) -> PResult<'inp, O, C>;
}

/// Makes an expression of an operand and a postfix operator.
///
/// A function `(&mut Input, operand, operator)` is one.
pub trait PrattFoldPostfix<'inp, Power, Operator, O, C: Context<'inp>> {
  /// Folds.
  fn fold_postfix(
    &mut self,
    inp: &mut Input<'inp, C>,
    operand: O,
    operator: Precedenced<Operator, Power>,
  ) -> PResult<'inp, O, C>;
}

impl<'inp, F, Power, Operator, O, C> PrattFoldPrefix<'inp, Power, Operator, O, C> for F
where
  C: Context<'inp>,
  F: FnMut(&mut Input<'inp, C>, O, Precedenced<Operator, Power>) -> PResult<'inp, O, C>,
{
  #[inline(always)]
  fn fold_prefix(
    &mut self,
    inp: &mut Input<'inp, C>,
    operand: O,
    operator: Precedenced<Operator, Power>,
  ) -> PResult<'inp, O, C> {
    self(inp, operand, operator)
  }
}

impl<'inp, F, Power, Left, Right, Neither, O, C>
  PrattFoldInfix<'inp, Power, Left, Right, Neither, O, C> for F
where
  C: Context<'inp>,
  F: FnMut(
    &mut Input<'inp, C>,
    O,
    O,
    Precedenced<PrattInfix<Left, Right, Neither>, Power>,
  ) -> PResult<'inp, O, C>,
{
  #[inline(always)]
  fn fold_infix(
    &mut self,
    inp: &mut Input<'inp, C>,
    left: O,
    right: O,
    operator: Precedenced<PrattInfix<Left, Right, Neither>, Power>,
  ) -> PResult<'inp, O, C> {
    self(inp, left, right, operator)
  }
}

impl<'inp, F, Power, Operator, O, C> PrattFoldPostfix<'inp, Power, Operator, O, C> for F
where
  C: Context<'inp>,
  F: FnMut(&mut Input<'inp, C>, O, Precedenced<Operator, Power>) -> PResult<'inp, O, C>,
{
  #[inline(always)]
  fn fold_postfix(
    &mut self,
    inp: &mut Input<'inp, C>,
    operand: O,
    operator: Precedenced<Operator, Power>,
  ) -> PResult<'inp, O, C> {
    self(inp, operand, operator)
  }
}

/// What a token is where an operand has to stand.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Term {
  Operand,
  Prefix,
  Trivia,
  Other,
}

/// What a token is behind an operand.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sign {
  /// No operator, or no token at all.
  End,
  Trivia,
  Left,
  Right,
  Neither,
  Postfix,
  Adjacent,
}

// A sign and its precedence stay apart: in one enum there is a gap between them, and a loop that
// carries it copies the gap in pieces that the next copy has to wait for.

/// What the table says of a token where an operand has to stand.
#[inline(always)]
fn term<'inp, T, Expr, Power>(token: &T) -> (Term, Power)
where
  T: PrattToken<'inp, Expr, Power>,
  Expr: ?Sized,
  Power: PrattPower,
{
  match token.try_pratt_lhs() {
    Some(PrattLHS::Operand(())) => (Term::Operand, Power::default()),
    Some(PrattLHS::Prefix(prefix)) => (Term::Prefix, prefix.into_precedence()),
    None => (Term::Other, Power::default()),
  }
}

/// [`term`], and trivia by itself.
#[inline(always)]
fn term_or_trivia<'inp, T, Expr, Power>(token: &T) -> (Term, Power)
where
  T: PrattToken<'inp, Expr, Power>,
  Expr: ?Sized,
  Power: PrattPower,
{
  if token.is_trivia() {
    return (Term::Trivia, Power::default());
  }
  term(token)
}

/// What the table says of a token behind an operand.
#[inline(always)]
fn sign<'inp, T, Expr, Power>(token: &T) -> (Sign, Power)
where
  T: PrattToken<'inp, Expr, Power>,
  Expr: ?Sized,
  Power: PrattPower,
{
  match token.try_pratt_rhs() {
    None | Some(PrattRHS::End) => (Sign::End, Power::default()),
    Some(PrattRHS::Adjacent(adjacent)) => (Sign::Adjacent, adjacent.into_precedence()),
    Some(PrattRHS::Postfix(postfix)) => (Sign::Postfix, postfix.into_precedence()),
    Some(PrattRHS::Infix(infix)) => {
      let (how, power) = infix.into_components();
      let sign = match how {
        PrattInfix::Left(()) => Sign::Left,
        PrattInfix::Right(()) => Sign::Right,
        PrattInfix::Neither(()) => Sign::Neither,
      };
      (sign, power)
    }
  }
}

/// [`sign`], and trivia by itself.
#[inline(always)]
fn sign_or_trivia<'inp, T, Expr, Power>(token: &T) -> (Sign, Power)
where
  T: PrattToken<'inp, Expr, Power>,
  Expr: ?Sized,
  Power: PrattPower,
{
  if token.is_trivia() {
    return (Sign::Trivia, Power::default());
  }
  sign(token)
}

impl Sign {
  /// The operator that this is, with no token.
  #[inline(always)]
  fn rhs<Power>(self, power: Power) -> PrattRHS<(), (), (), (), Power> {
    match self {
      Self::End | Self::Trivia => PrattRHS::End,
      Self::Adjacent => PrattRHS::Adjacent(Precedenced::new((), power)),
      Self::Postfix => PrattRHS::Postfix(Precedenced::new((), power)),
      sign => PrattRHS::Infix(Precedenced::new(sign.infix(()), power)),
    }
  }

  /// The infix operator that this is.
  #[inline(always)]
  fn infix<T>(self, token: T) -> PrattInfix<T, T, T> {
    match self {
      Self::Right => PrattInfix::Right(token),
      Self::Neither => PrattInfix::Neither(token),
      _ => PrattInfix::Left(token),
    }
  }
}

/// A parser named an operator and took no token for it. That is a mistake in the grammar, and it
/// would be made again for ever.
#[cold]
#[inline(never)]
fn stuck<'inp, C: Context<'inp>>(inp: &Input<'inp, C>, what: &str) -> FailureOf<'inp, C> {
  debug_assert!(false, "pratt: {what}");
  Failure::Halt(Halt::Stuck { at: inp.offset() })
}
