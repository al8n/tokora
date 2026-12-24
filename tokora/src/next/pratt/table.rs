//! The two parsers of an expression, out of what tokens say of themselves.

use core::{fmt, marker::PhantomData};

use super::{
  flat::{missing_operand, missing_operator},
  *,
};
#[cfg(doc)]
use crate::error::{UnexpectedEoLhs, UnexpectedEoRhs};
use crate::next::problem::{UnexpectedEndOfLhsOf, UnexpectedEndOfRhsOf};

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
  Power: PrattPower,
  Tok<'inp, C>: PrattToken<'inp, Expr, Power>,
  Operand: TryParseInput<'inp, C>,
{
  type Output = PrattLHS<Operand::Output, Spelled<'inp, C>, Power>;

  #[inline(always)]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Self::Output, C> {
    let right = inp.is_right();
    loop {
      if let ParseAttempt::Accept(operand) = self.operand.try_parse_input(inp)? {
        return Ok(PrattLHS::Operand(operand));
      }
      let Some(kind) = inp.peek()? else {
        return Err(missing_operand(inp, right));
      };
      match inp.show(kind, |token| term_or_trivia::<_, Expr, Power>(token.data))? {
        (Term::Trivia, _) => drop(inp.take()),
        (Term::Prefix, power) => {
          let operator = inp.take_token(kind)?;
          return Ok(PrattLHS::Prefix(Precedenced::new(operator, power)));
        }
        (Term::Operand | Term::Other, _) => return Err(missing_operand(inp, right)),
      }
    }
  }
}

impl<'inp, C, Expr, Power> ParseInput<'inp, C> for PrattTableRHS<Expr, Power>
where
  C: Context<'inp>,
  C::Error: From<UnexpectedEndOfRhsOf<'inp, C>>,
  Expr: ?Sized,
  Power: PrattPower,
  Tok<'inp, C>: PrattToken<'inp, Expr, Power>,
{
  type Output =
    PrattRHS<Spelled<'inp, C>, Spelled<'inp, C>, Spelled<'inp, C>, Spelled<'inp, C>, Power>;

  #[inline(always)]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Self::Output, C> {
    loop {
      let Some(kind) = inp.peek()? else {
        return Ok(PrattRHS::End);
      };
      let (sign, power) = inp.show(kind, |token| sign_or_trivia::<_, Expr, Power>(token.data))?;
      match sign {
        Sign::End => return Ok(PrattRHS::End),
        Sign::Trivia => drop(inp.take()),
        Sign::Adjacent => return Err(missing_operator(inp)),
        Sign::Postfix => {
          let operator = inp.take_token(kind)?;
          return Ok(PrattRHS::Postfix(Precedenced::new(operator, power)));
        }
        Sign::Left | Sign::Right | Sign::Neither => {
          let operator = sign.infix(inp.take_token(kind)?);
          return Ok(PrattRHS::Infix(Precedenced::new(operator, power)));
        }
      }
    }
  }
}
