//! Emitters that hear how a tree is built.

use super::{Emitter, Fatal, Lexer, Silent};
use crate::{cst::EventMark, utils::Ignored};

/// An emitter that hears where the nodes of a tree begin and end.
///
/// It is the bound of a grammar that says so. An emitter that builds no tree does nothing in each
/// method, and hands out marks that name nothing; the crate's own do that, so one grammar serves
/// with and without a tree. `Sink`, of [`cst`](crate::next::cst), builds one.
///
/// A wrapper forwards each of them. [`cst_demote`](Self::cst_demote) has no body for that reason: a
/// wrapper that forwards the others and leaves this one out would keep nodes in the tree that were
/// none.
pub trait CstEmitter<'inp, L: Lexer<'inp>, E>: Emitter<'inp, L, E> {
  /// A node of `kind` begins.
  #[inline(always)]
  fn cst_start(&mut self, kind: u16) -> EventMark {
    let _ = kind;
    EventMark::inert()
  }

  /// The innermost node ends, which has this kind.
  #[inline(always)]
  fn cst_finish(&mut self, kind: u16) {
    let _ = kind;
  }

  /// The node that began at `mark`, of this kind, was none: what it held is its parent's.
  fn cst_demote(&mut self, mark: EventMark, kind: u16);

  /// A node may begin here.
  #[inline(always)]
  fn cst_mark(&mut self) -> EventMark {
    EventMark::inert()
  }

  /// A node of `kind` began at `mark`, around all that came since.
  #[inline(always)]
  fn cst_start_at(&mut self, mark: EventMark, kind: u16) {
    let _ = (mark, kind);
  }
}

impl<'inp, L, E, U> CstEmitter<'inp, L, E> for &mut U
where
  L: Lexer<'inp>,
  U: CstEmitter<'inp, L, E>,
{
  #[inline(always)]
  fn cst_start(&mut self, kind: u16) -> EventMark {
    (**self).cst_start(kind)
  }

  #[inline(always)]
  fn cst_finish(&mut self, kind: u16) {
    (**self).cst_finish(kind);
  }

  #[inline(always)]
  fn cst_demote(&mut self, mark: EventMark, kind: u16) {
    (**self).cst_demote(mark, kind);
  }

  #[inline(always)]
  fn cst_mark(&mut self) -> EventMark {
    (**self).cst_mark()
  }

  #[inline(always)]
  fn cst_start_at(&mut self, mark: EventMark, kind: u16) {
    (**self).cst_start_at(mark, kind);
  }
}

macro_rules! builds_no_tree {
  ($($name:ty)+) => {$(
    impl<'inp, L, E> CstEmitter<'inp, L, E> for $name
    where
      L: Lexer<'inp>,
      Self: Emitter<'inp, L, E>,
    {
      #[inline(always)]
      fn cst_demote(&mut self, _: EventMark, _: u16) {}
    }
  )+};
}

builds_no_tree!(Fatal Silent Ignored<()>);

#[cfg(any(feature = "std", feature = "alloc"))]
impl<'inp, L, E, Error, S, A> CstEmitter<'inp, L, E> for super::Verbose<Error, S, A>
where
  L: Lexer<'inp>,
  A: crate::next::alloc::Alloc,
  Self: Emitter<'inp, L, E>,
{
  #[inline(always)]
  fn cst_demote(&mut self, _: EventMark, _: u16) {}
}
