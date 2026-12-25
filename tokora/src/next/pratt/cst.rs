//! Nodes of a tree around the folds of an expression.

use super::*;
use crate::{Token as _, next::emitter::CstEmitter};

pub use crate::{cst::EventMark, next::pratt::types::PrattFoldOp};

mod sealed {
  pub trait Sealed {}
}
use sealed::Sealed;

/// No node of an expression's own.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct NoCst;

/// See [`Pratt::with_cst_kinds`].
#[derive(Debug, Clone, Copy)]
pub struct WithCstKinds<F>(pub(super) F);

/// See [`Flat::with_cst_kind`].
#[derive(Debug, Clone, Copy)]
pub struct WithCstKind(pub(super) u16);

impl Sealed for NoCst {}
impl<F> Sealed for WithCstKinds<F> {}
impl Sealed for WithCstKind {}

/// Which folds of [`pratt()`] are nodes: none with [`NoCst`], or what a function says of each
/// operator.
pub trait PrattCst<'inp, C: Context<'inp>, Pre, Left, Right, Neither, Post>: Sealed {
  /// Where an expression begins.
  #[doc(hidden)]
  fn mark(inp: &mut Input<'inp, C>) -> Option<EventMark>;

  /// The kind of the node that this fold makes.
  #[doc(hidden)]
  fn kind(&self, op: PrattFoldOp<'_, Pre, Left, Right, Neither, Post>) -> Option<u16>;

  /// All since `mark` is a node.
  #[doc(hidden)]
  fn wrap(inp: &mut Input<'inp, C>, mark: Option<EventMark>, kind: Option<u16>);
}

impl<'inp, C: Context<'inp>, Pre, Left, Right, Neither, Post>
  PrattCst<'inp, C, Pre, Left, Right, Neither, Post> for NoCst
{
  #[inline(always)]
  fn mark(_: &mut Input<'inp, C>) -> Option<EventMark> {
    None
  }

  #[inline(always)]
  fn kind(&self, _: PrattFoldOp<'_, Pre, Left, Right, Neither, Post>) -> Option<u16> {
    None
  }

  #[inline(always)]
  fn wrap(_: &mut Input<'inp, C>, _: Option<EventMark>, _: Option<u16>) {}
}

impl<'inp, C, Pre, Left, Right, Neither, Post, F> PrattCst<'inp, C, Pre, Left, Right, Neither, Post>
  for WithCstKinds<F>
where
  C: Context<'inp>,
  C::Emitter: CstEmitter<'inp, C::Lexer, C::Error>,
  F: Fn(PrattFoldOp<'_, Pre, Left, Right, Neither, Post>) -> Option<u16>,
{
  #[inline(always)]
  fn mark(inp: &mut Input<'inp, C>) -> Option<EventMark> {
    Some(inp.cst_mark())
  }

  #[inline(always)]
  fn kind(&self, op: PrattFoldOp<'_, Pre, Left, Right, Neither, Post>) -> Option<u16> {
    self.0(op)
  }

  #[inline(always)]
  fn wrap(inp: &mut Input<'inp, C>, mark: Option<EventMark>, kind: Option<u16>) {
    if let (Some(mark), Some(kind)) = (mark, kind) {
      inp.cst_start_at(mark, kind);
      inp.cst_finish(kind);
    }
  }
}

/// Whether an expression of [`flat()`] is one node: not with [`NoCst`], and with [`WithCstKind`] it is.
pub trait FlatCst<'inp, C: Context<'inp>>: Sealed + Copy {
  /// Runs the parser of the whole expression.
  #[doc(hidden)]
  fn around<T>(
    &self,
    inp: &mut Input<'inp, C>,
    expression: impl FnOnce(&mut Input<'inp, C>) -> PResult<'inp, T, C>,
  ) -> PResult<'inp, T, C>;
}

impl<'inp, C: Context<'inp>> FlatCst<'inp, C> for NoCst {
  #[inline(always)]
  fn around<T>(
    &self,
    inp: &mut Input<'inp, C>,
    expression: impl FnOnce(&mut Input<'inp, C>) -> PResult<'inp, T, C>,
  ) -> PResult<'inp, T, C> {
    expression(inp)
  }
}

impl<'inp, C> FlatCst<'inp, C> for WithCstKind
where
  C: Context<'inp>,
  C::Emitter: CstEmitter<'inp, C::Lexer, C::Error>,
{
  /// As [`node()`](crate::next::combinator::node) does it: if the expression panics, the input goes back
  /// to where it began.
  #[inline]
  fn around<T>(
    &self,
    inp: &mut Input<'inp, C>,
    expression: impl FnOnce(&mut Input<'inp, C>) -> PResult<'inp, T, C>,
  ) -> PResult<'inp, T, C> {
    inp.skip_while(|token| token.data.is_trivia())?;
    inp.whole(|inp| {
      let mark = inp.cst_start(self.0);
      let out = expression(inp);
      if out.is_ok() {
        inp.cst_finish(self.0);
      } else {
        inp.cst_demote(mark, self.0);
      }
      out
    })
  }
}
