//! Expressions over two parsers, on the call stack.

use super::{flat::chain, *};
#[cfg(doc)]
use crate::error::NonAssociativeChain;
use crate::{
  next::pratt::PrattFloor,
  next::{
    input::{Commit, Step},
    problem::NonAssociativeChainOf,
  },
};

/// See [`pratt()`].
#[derive(Debug, Clone, Copy)]
pub struct Pratt<Lhs, Rhs, Prefix, Infix, Postfix, Power, Cst = NoCst> {
  parts: Parts<Lhs, Rhs, Prefix, Infix, Postfix, Cst>,
  floor: Power,
}

#[derive(Debug, Clone, Copy)]
struct Parts<Lhs, Rhs, Prefix, Infix, Postfix, Cst> {
  lhs: Lhs,
  rhs: Rhs,
  prefix: Prefix,
  infix: Infix,
  postfix: Postfix,
  cst: Cst,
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
/// Each operand is one level of [`Input::descend`], so a text cannot use up the call stack. If a
/// parser or a fold panics, the input goes back to where the expression began. After an error or a
/// [stop](crate::next::Halt) it stays where that was met, and so does what was told until then: nobody
/// else reports it.
///
/// Two operators that do not associate, side by side and of one precedence, are the error
/// [`NonAssociativeChain`].
#[inline]
pub fn pratt<Lhs, Rhs, Prefix, Infix, Postfix, Power>(
  lhs: Lhs,
  rhs: Rhs,
  prefix: Prefix,
  infix: Infix,
  postfix: Postfix,
) -> Pratt<Lhs, Rhs, Prefix, Infix, Postfix, Power>
where
  Power: PrattPower,
{
  Pratt {
    parts: Parts {
      lhs,
      rhs,
      prefix,
      infix,
      postfix,
      cst: NoCst,
    },
    floor: Power::default(),
  }
}

impl<Lhs, Rhs, Prefix, Infix, Postfix, Power, Cst>
  Pratt<Lhs, Rhs, Prefix, Infix, Postfix, Power, Cst>
{
  /// Another fold for prefix operators.
  #[inline]
  pub fn prefix<F>(self, prefix: F) -> Pratt<Lhs, Rhs, F, Infix, Postfix, Power, Cst> {
    let Parts {
      lhs,
      rhs,
      infix,
      postfix,
      cst,
      ..
    } = self.parts;
    Pratt {
      parts: Parts {
        lhs,
        rhs,
        prefix,
        infix,
        postfix,
        cst,
      },
      floor: self.floor,
    }
  }

  /// Another fold for operators between two operands.
  #[inline]
  pub fn infix<F>(self, infix: F) -> Pratt<Lhs, Rhs, Prefix, F, Postfix, Power, Cst> {
    let Parts {
      lhs,
      rhs,
      prefix,
      postfix,
      cst,
      ..
    } = self.parts;
    Pratt {
      parts: Parts {
        lhs,
        rhs,
        prefix,
        infix,
        postfix,
        cst,
      },
      floor: self.floor,
    }
  }

  /// Another fold for postfix operators.
  ///
  /// A fold does not part the operators at its sides: where `<` does not associate and `!` binds more
  /// weakly, `a < b ! < c` is refused as `a < b < c` is.
  #[inline]
  pub fn postfix<F>(self, postfix: F) -> Pratt<Lhs, Rhs, Prefix, Infix, F, Power, Cst> {
    let Parts {
      lhs,
      rhs,
      prefix,
      infix,
      cst,
      ..
    } = self.parts;
    Pratt {
      parts: Parts {
        lhs,
        rhs,
        prefix,
        infix,
        postfix,
        cst,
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

  /// Makes a node of each fold that `kinds` gives a kind for: around the operator and its operands.
  ///
  /// The folds hear nothing of it. `1 + 2 * 3` becomes `[1 + [2 * 3]]`. `kinds` is a function
  /// `(PrattFoldOp) -> Option<u16>`, and the grammar needs an emitter that is a
  /// [`CstEmitter`](crate::next::emitter::CstEmitter).
  ///
  /// **A long chain is a deep tree.** `1 + 1 + 1 ..` has a node for each operator, one within the other,
  /// so a chain of a thousand is refused when the tree is made, with
  /// [`FinishError::TooDeep`](crate::next::cst::FinishError::TooDeep), though the parse needed two levels.
  /// [`Cst::with_max_tree_depth`](crate::next::cst::Cst::with_max_tree_depth) allows a deeper one and
  /// says what that costs. An expression that is one node, however long it is, is the flat form's:
  /// [`Flat::with_cst_kind`](crate::next::pratt::Flat::with_cst_kind).
  #[inline]
  pub fn with_cst_kinds<F>(
    self,
    kinds: F,
  ) -> Pratt<Lhs, Rhs, Prefix, Infix, Postfix, Power, WithCstKinds<F>> {
    let Parts {
      lhs,
      rhs,
      prefix,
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
        cst: WithCstKinds(kinds),
      },
      floor: self.floor,
    }
  }
}

impl<'inp, C, O, Pre, Left, Right, Neither, Post, Power, Lhs, Rhs, Prefix, Infix, Postfix, Cst>
  ParseInput<'inp, C> for Pratt<Lhs, Rhs, Prefix, Infix, Postfix, Power, Cst>
where
  C: Context<'inp>,
  C::Error: From<NonAssociativeChainOf<'inp, C>>,
  Power: PrattPower,
  Lhs: ParseInput<'inp, C, Output = PrattLHS<O, Pre, Power>>,
  Rhs: ParseInput<'inp, C, Output = PrattRHS<Left, Right, Neither, Post, Power>>,
  Prefix: PrattFoldPrefix<'inp, Power, Pre, O, C>,
  Infix: PrattFoldInfix<'inp, Power, Left, Right, Neither, O, C>,
  Postfix: PrattFoldPostfix<'inp, Power, Post, O, C>,
  Cst: PrattCst<'inp, C, Pre, Left, Right, Neither, Post>,
{
  type Output = O;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, O, C> {
    let floor = PrattFloor::Inclusive(self.floor.clone());
    let out = inp.whole(|inp| self.parts.expression(inp, floor, false, None));
    inp.not_stuck(out)
  }
}

impl<Lhs, Rhs, Prefix, Infix, Postfix, Cst> Parts<Lhs, Rhs, Prefix, Infix, Postfix, Cst> {
  /// One operand, and the operators behind it that `floor` admits. The operand stands on the `right`
  /// of an infix operator, or in front. `owed` is the place behind the last operator that is not
  /// written and has no operand yet.
  fn expression<'inp, C, O, Pre, Left, Right, Neither, Post, Power>(
    &mut self,
    inp: &mut Input<'inp, C>,
    floor: PrattFloor<Power>,
    right: bool,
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
    Cst: PrattCst<'inp, C, Pre, Left, Right, Neither, Post>,
  {
    inp.descend(|inp| {
      crate::native_stack::maybe_grow(|| {
        let node = Cst::mark(inp);
        let before = inp.step()?;
        inp.set_right(right);
        let mut expression = match self.lhs.parse_input(inp)? {
          PrattLHS::Operand(operand) => operand,
          PrattLHS::Prefix(prefix) => {
            if !inp.moved(&before) {
              return Err(inp.stuck("`lhs` named a prefix operator and took nothing"));
            }
            let (operator, power) = prefix.into_components();
            let operand =
              self.expression(inp, PrattFloor::Inclusive(power.clone()), false, owed)?;
            let kind = self.cst.kind(PrattFoldOp::Prefix(&operator));
            let operator = Precedenced::new(operator, power);
            let folded = self.prefix.fold_prefix(inp, operand, operator)?;
            Cst::wrap(inp, node, kind);
            folded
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
                return Err(inp.stuck("`rhs` named a postfix operator and took nothing"));
              }
              branch.commit();
              let kind = self.cst.kind(PrattFoldOp::Postfix(postfix.token_ref()));
              expression = self.postfix.fold_postfix(inp, expression, postfix)?;
              Cst::wrap(inp, node, kind);
            }
            PrattRHS::Infix(infix) => {
              let power = infix.precedence();
              if !floor.admits(power) {
                branch.rollback();
                return Ok(expression);
              }
              if !taken {
                branch.rollback();
                return Err(inp.stuck("`rhs` named an infix operator and took nothing"));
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
              let right = self.expression(inp, below, true, owed)?;
              let kind = self.cst.kind(PrattFoldOp::Infix(infix.token_ref()));
              expression = self.infix.fold_infix(inp, expression, right, infix)?;
              Cst::wrap(inp, node, kind);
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
                return Err(inp.stuck(what));
              }
              if neither.as_ref() == Some(&power) {
                branch.rollback();
                return Err(chain(inp));
              }
              branch.commit();
              let behind = inp.step()?;
              let below = PrattFloor::Exclusive(power.clone());
              let right = self.expression(inp, below, true, Some(&behind))?;
              if !inp.moved(&behind) {
                return Err(
                  inp.stuck("the operand of an operator that is not written took nothing"),
                );
              }
              let infix = Precedenced::new(PrattInfix::Left(operator), power);
              let kind = self.cst.kind(PrattFoldOp::Infix(infix.token_ref()));
              expression = self.infix.fold_infix(inp, expression, right, infix)?;
              Cst::wrap(inp, node, kind);
              neither = None;
            }
          }
          if inp.is_behind(&before) {
            return Err(inp.stuck("a fold went back behind the operator that it was handed"));
          }
        }
      })
    })
  }
}
