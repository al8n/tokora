//! The two parsers of an expression, out of what tokens say of themselves.

use core::{fmt, marker::PhantomData};

use super::{
  flat::{missing_operand, missing_operator},
  *,
};
#[cfg(doc)]
use crate::error::{UnexpectedEoLhs, UnexpectedEoRhs};
use crate::{
  Token as _,
  next::problem::{UnexpectedEndOfLhsOf, UnexpectedEndOfRhsOf},
};

/// Names a table of operators: what the tokens say of themselves by [`PrattToken`] for the marker
/// `Expr`, with precedences of type `Power`.
///
/// It holds neither, so it is `Copy`, and a grammar can write its two types once, in a constant. A
/// second marker over the same tokens is a second table.
pub struct PrattTable<Expr: ?Sized, Power = i64> {
  _table: PhantomData<fn() -> (*const Expr, Power)>,
}

impl<Expr: ?Sized, Power> PrattTable<Expr, Power> {
  /// The table.
  #[inline]
  pub const fn new() -> Self {
    Self {
      _table: PhantomData,
    }
  }

  /// The first parser for [`pratt()`]: `operand`, or a prefix operator of the table.
  ///
  /// Trivia in front of it is taken. If there is neither, that is the error [`UnexpectedEoRhs`] on
  /// the right of an infix operator, and [`UnexpectedEoLhs`] elsewhere.
  #[inline]
  pub fn lhs<Operand>(self, operand: Operand) -> PrattTableLHS<Expr, Power, Operand> {
    PrattTableLHS {
      operand,
      _table: PhantomData,
    }
  }

  /// The second parser for [`pratt()`]: an operator of the table behind an operand, or the end.
  ///
  /// Trivia in front of it is taken. A token that the table calls [`PrattRHS::Adjacent`] would be an
  /// operand behind an operand: that is the error [`UnexpectedEoRhs`].
  #[inline]
  pub fn rhs(self) -> PrattTableRHS<Expr, Power> {
    PrattTableRHS {
      _table: PhantomData,
    }
  }
}

/// See [`PrattTable::lhs`].
pub struct PrattTableLHS<Expr: ?Sized, Power, Operand> {
  operand: Operand,
  _table: PhantomData<fn() -> (*const Expr, Power)>,
}

/// See [`PrattTable::rhs`].
pub struct PrattTableRHS<Expr: ?Sized, Power> {
  _table: PhantomData<fn() -> (*const Expr, Power)>,
}

macro_rules! nothing_inside {
  ($($name:ident)+) => {$(
    impl<Expr: ?Sized, Power> Clone for $name<Expr, Power> {
      #[inline]
      fn clone(&self) -> Self {
        *self
      }
    }

    impl<Expr: ?Sized, Power> Copy for $name<Expr, Power> {}

    impl<Expr: ?Sized, Power> fmt::Debug for $name<Expr, Power> {
      fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(stringify!($name))
      }
    }
  )+};
}

nothing_inside!(PrattTable PrattTableRHS);

impl<Expr: ?Sized, Power> Default for PrattTable<Expr, Power> {
  #[inline]
  fn default() -> Self {
    Self::new()
  }
}

impl<Expr: ?Sized, Power, Operand: Clone> Clone for PrattTableLHS<Expr, Power, Operand> {
  #[inline]
  fn clone(&self) -> Self {
    Self {
      operand: self.operand.clone(),
      _table: PhantomData,
    }
  }
}

impl<Expr: ?Sized, Power, Operand: Copy> Copy for PrattTableLHS<Expr, Power, Operand> {}

impl<Expr: ?Sized, Power, Operand: fmt::Debug> fmt::Debug for PrattTableLHS<Expr, Power, Operand> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let mut out = f.debug_struct("PrattTableLHS");
    out.field("operand", &self.operand).finish()
  }
}

impl<'inp, C, Expr, Power, Operand> ParseInput<'inp, C> for PrattTableLHS<Expr, Power, Operand>
where
  C: Context<'inp>,
  C::Error: From<UnexpectedEndOfLhsOf<'inp, C>> + From<UnexpectedEndOfRhsOf<'inp, C>>,
  Expr: ?Sized,
  Tok<'inp, C>: PrattToken<'inp, Expr, Power>,
  Operand: TryParseInput<'inp, C>,
{
  type Output = PrattLHS<Operand::Output, Spelled<'inp, C>, Power>;

  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Self::Output, C> {
    let right = inp.is_right();
    loop {
      if let ParseAttempt::Accept(operand) = self.operand.try_parse_input(inp)? {
        return Ok(PrattLHS::Operand(operand));
      }
      // `None` is trivia.
      let head = inp.try_expect_map(|token| {
        if token.data.is_trivia() {
          return Some(None);
        }
        match token.data.try_pratt_lhs() {
          Some(PrattLHS::Prefix(prefix)) => Some(Some(prefix.into_precedence())),
          _ => None,
        }
      })?;
      match head {
        Some((None, _)) => {}
        Some((Some(power), operator)) => {
          return Ok(PrattLHS::Prefix(Precedenced::new(operator, power)));
        }
        None => {
          return Err(missing_operand(inp, right));
        }
      }
    }
  }
}

impl<'inp, C, Expr, Power> ParseInput<'inp, C> for PrattTableRHS<Expr, Power>
where
  C: Context<'inp>,
  C::Error: From<UnexpectedEndOfRhsOf<'inp, C>>,
  Expr: ?Sized,
  Tok<'inp, C>: PrattToken<'inp, Expr, Power>,
{
  type Output =
    PrattRHS<Spelled<'inp, C>, Spelled<'inp, C>, Spelled<'inp, C>, Spelled<'inp, C>, Power>;

  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Self::Output, C> {
    loop {
      let mut adjacent = false;
      // `None` is trivia.
      let head = inp.try_expect_map(|token| {
        if token.data.is_trivia() {
          return Some(None);
        }
        match token.data.try_pratt_rhs()? {
          PrattRHS::End => None,
          PrattRHS::Adjacent(_) => {
            adjacent = true;
            None
          }
          operator => Some(Some(operator)),
        }
      })?;
      let (what, token) = match head {
        Some((None, _)) => continue,
        Some((Some(what), token)) => (what, token),
        None if adjacent => {
          return Err(missing_operator(inp));
        }
        None => return Ok(PrattRHS::End),
      };
      return Ok(match what {
        PrattRHS::Infix(infix) => {
          let (associativity, power) = infix.into_components();
          PrattRHS::Infix(Precedenced::new(associated(associativity, token), power))
        }
        PrattRHS::Postfix(postfix) => {
          PrattRHS::Postfix(Precedenced::new(token, postfix.into_precedence()))
        }
        PrattRHS::Adjacent(_) | PrattRHS::End => unreachable!("these take no token"),
      });
    }
  }
}

/// The operator with how it associates.
#[inline(always)]
pub(super) fn associated<T>(how: PrattInfix<(), (), ()>, operator: T) -> PrattInfix<T, T, T> {
  match how {
    PrattInfix::Left(()) => PrattInfix::Left(operator),
    PrattInfix::Right(()) => PrattInfix::Right(operator),
    PrattInfix::Neither(()) => PrattInfix::Neither(operator),
  }
}
