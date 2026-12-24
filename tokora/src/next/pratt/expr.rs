//! Expressions over two parsers, on the call stack.

use super::*;
use crate::{
  error::NonAssociativeChain,
  next::{
    input::{Commit, Step},
    problem::NonAssociativeChainOf,
  },
  pratt::PrattFloor,
};

/// See [`pratt()`].
#[derive(Debug, Clone, Copy)]
pub struct Pratt<Lhs, Rhs, Prefix, Infix, Postfix, Power> {
  parts: Parts<Lhs, Rhs, Prefix, Infix, Postfix>,
  floor: Power,
}

#[derive(Debug, Clone, Copy)]
struct Parts<Lhs, Rhs, Prefix, Infix, Postfix> {
  lhs: Lhs,
  rhs: Rhs,
  prefix: Prefix,
  infix: Infix,
  postfix: Postfix,
}

/// An expression: `lhs` reads an operand or a prefix operator, `rhs` what comes behind an operand,
/// and the folds make one expression of an operator and its operands.
///
/// - `lhs` gives a [`PrattLHS`]. With [`PrattLHS::Prefix`] it says that it took an operator.
/// - `rhs` gives a [`PrattRHS`]. An operator that binds too weakly for the place is given back, with
///   everything that `rhs` read; so is what it read before [`PrattRHS::End`].
/// - [`PrattRHS::Adjacent`] is an operator that is not written: `rhs` takes nothing for it, and the
///   operand behind it has to take something.
///
/// Each operand is one level of [`Input::descend`], so a text cannot use up the call stack.
///
/// Two operators that do not associate, side by side and of one precedence, are the error
/// [`NonAssociativeChain`].
#[inline]
pub fn pratt<'inp, C, O, Pre, Left, Right, Neither, Post, Power, Lhs, Rhs, Prefix, Infix, Postfix>(
  lhs: Lhs,
  rhs: Rhs,
  prefix: Prefix,
  infix: Infix,
  postfix: Postfix,
) -> Pratt<Lhs, Rhs, Prefix, Infix, Postfix, Power>
where
  C: Context<'inp>,
  Power: PrattPower,
  Lhs: ParseInput<'inp, C, Output = PrattLHS<O, Pre, Power>>,
  Rhs: ParseInput<'inp, C, Output = PrattRHS<Left, Right, Neither, Post, Power>>,
{
  Pratt {
    parts: Parts {
      lhs,
      rhs,
      prefix,
      infix,
      postfix,
    },
    floor: Power::default(),
  }
}

impl<Lhs, Rhs, Prefix, Infix, Postfix, Power> Pratt<Lhs, Rhs, Prefix, Infix, Postfix, Power> {
  /// Another fold for prefix operators.
  #[inline]
  pub fn prefix<F>(self, prefix: F) -> Pratt<Lhs, Rhs, F, Infix, Postfix, Power> {
    let Parts {
      lhs,
      rhs,
      infix,
      postfix,
      ..
    } = self.parts;
    Pratt {
      parts: Parts {
        lhs,
        rhs,
        prefix,
        infix,
        postfix,
      },
      floor: self.floor,
    }
  }

  /// Another fold for operators between two operands.
  #[inline]
  pub fn infix<F>(self, infix: F) -> Pratt<Lhs, Rhs, Prefix, F, Postfix, Power> {
    let Parts {
      lhs,
      rhs,
      prefix,
      postfix,
      ..
    } = self.parts;
    Pratt {
      parts: Parts {
        lhs,
        rhs,
        prefix,
        infix,
        postfix,
      },
      floor: self.floor,
    }
  }

  /// Another fold for postfix operators.
  #[inline]
  pub fn postfix<F>(self, postfix: F) -> Pratt<Lhs, Rhs, Prefix, Infix, F, Power> {
    let Parts {
      lhs,
      rhs,
      prefix,
      infix,
      ..
    } = self.parts;
    Pratt {
      parts: Parts {
        lhs,
        rhs,
        prefix,
        infix,
        postfix,
      },
      floor: self.floor,
    }
  }

  /// An operator that binds more weakly ends the expression, and stays.
  #[inline]
  pub fn min_precedence(mut self, min_precedence: Power) -> Self {
    self.floor = min_precedence;
    self
  }
}

impl<'inp, C, O, Pre, Left, Right, Neither, Post, Power, Lhs, Rhs, Prefix, Infix, Postfix>
  ParseInput<'inp, C> for Pratt<Lhs, Rhs, Prefix, Infix, Postfix, Power>
where
  C: Context<'inp>,
  C::Error: From<NonAssociativeChainOf<'inp, C>>,
  Power: PrattPower,
  Lhs: ParseInput<'inp, C, Output = PrattLHS<O, Pre, Power>>,
  Rhs: ParseInput<'inp, C, Output = PrattRHS<Left, Right, Neither, Post, Power>>,
  Prefix: PrattFoldPrefix<'inp, Power, Pre, O, C>,
  Infix: PrattFoldInfix<'inp, Power, Left, Right, Neither, O, C>,
  Postfix: PrattFoldPostfix<'inp, Power, Post, O, C>,
{
  type Output = O;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, O, C> {
    let floor = PrattFloor::Inclusive(self.floor.clone());
    self.parts.expression(inp, floor, None)
  }
}

impl<Lhs, Rhs, Prefix, Infix, Postfix> Parts<Lhs, Rhs, Prefix, Infix, Postfix> {
  /// One operand with the operators that bind more tightly than `floor` lets go. `owed` is the place
  /// behind the last operator that was not written and has no operand yet.
  fn expression<'inp, C, O, Pre, Left, Right, Neither, Post, Power>(
    &mut self,
    inp: &mut Input<'inp, C>,
    floor: PrattFloor<Power>,
    owed: Option<&Step<Offset<'inp, C>>>,
  ) -> PResult<'inp, O, C>
  where
    C: Context<'inp>,
    C::Error: From<NonAssociativeChainOf<'inp, C>>,
    Power: PrattPower,
    Lhs: ParseInput<'inp, C, Output = PrattLHS<O, Pre, Power>>,
    Rhs: ParseInput<'inp, C, Output = PrattRHS<Left, Right, Neither, Post, Power>>,
    Prefix: PrattFoldPrefix<'inp, Power, Pre, O, C>,
    Infix: PrattFoldInfix<'inp, Power, Left, Right, Neither, O, C>,
    Postfix: PrattFoldPostfix<'inp, Power, Post, O, C>,
  {
    inp.descend(|inp| {
      crate::native_stack::maybe_grow(|| {
        let before = inp.step()?;
        let mut expression = match self.lhs.parse_input(inp)? {
          PrattLHS::Operand(operand) => operand,
          PrattLHS::Prefix(prefix) => {
            if !inp.moved(&before) {
              return Err(stuck(inp, "`lhs` named a prefix operator and took none"));
            }
            let (operator, power) = prefix.into_components();
            let operand = self.expression(inp, PrattFloor::Inclusive(power.clone()), owed)?;
            let operator = Precedenced::new(operator, power);
            self.prefix.fold_prefix(inp, operand, operator)?
          }
        };
        // The precedence of the last operator, if it does not associate.
        let mut neither: Option<Power> = None;
        loop {
          let before = inp.step()?;
          let mut branch = inp.begin_with::<Commit>();
          let report = self.rhs.parse_input(&mut branch)?;
          let taken = branch.moved(&before);
          match report {
            PrattRHS::End => {
              branch.rollback();
              return Ok(expression);
            }
            PrattRHS::Postfix(postfix) => {
              if !floor.admits(postfix.precedence()) {
                branch.rollback();
                return Ok(expression);
              }
              if !taken {
                branch.rollback();
                return Err(stuck(inp, "`rhs` named a postfix operator and took none"));
              }
              branch.commit();
              expression = self.postfix.fold_postfix(inp, expression, postfix)?;
            }
            PrattRHS::Infix(infix) => {
              let power = infix.precedence();
              if !floor.admits(power) {
                branch.rollback();
                return Ok(expression);
              }
              if !taken {
                branch.rollback();
                return Err(stuck(inp, "`rhs` named an infix operator and took none"));
              }
              if neither.as_ref() == Some(power) {
                branch.rollback();
                return Err(chain(inp));
              }
              branch.commit();
              let (below, next) = match infix.token_ref() {
                PrattInfix::Right(_) => (PrattFloor::Inclusive(power.clone()), None),
                PrattInfix::Left(_) => (PrattFloor::Exclusive(power.clone()), None),
                PrattInfix::Neither(_) => {
                  (PrattFloor::Exclusive(power.clone()), Some(power.clone()))
                }
              };
              let right = self.expression(inp, below, owed)?;
              expression = self.infix.fold_infix(inp, expression, right, infix)?;
              neither = next;
            }
            PrattRHS::Adjacent(adjacent) => {
              let (operator, power) = adjacent.into_components();
              if !floor.admits(&power) {
                branch.rollback();
                return Ok(expression);
              }
              if owed.is_some_and(|owed| !branch.moved(owed)) {
                branch.rollback();
                let what = "two operators that are not written, and no token between them";
                return Err(stuck(inp, what));
              }
              if neither.as_ref() == Some(&power) {
                branch.rollback();
                return Err(chain(inp));
              }
              branch.commit();
              let behind = inp.step()?;
              let below = PrattFloor::Exclusive(power.clone());
              let right = self.expression(inp, below, Some(&behind))?;
              if !inp.moved(&behind) {
                return Err(stuck(
                  inp,
                  "the operand of an operator that is not written took nothing",
                ));
              }
              let infix = Precedenced::new(PrattInfix::Left(operator), power);
              expression = self.infix.fold_infix(inp, expression, right, infix)?;
              neither = None;
            }
          }
        }
      })
    })
  }
}

/// Two operators side by side that do not associate.
#[cold]
#[inline(never)]
fn chain<'inp, C>(inp: &Input<'inp, C>) -> FailureOf<'inp, C>
where
  C: Context<'inp>,
  C::Error: From<NonAssociativeChainOf<'inp, C>>,
{
  Failure::new::<NonAssociativeChainOf<'inp, C>>(NonAssociativeChain::of(inp.offset()))
}
