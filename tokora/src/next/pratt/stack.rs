//! Where the operators of a flat expression wait for their operands.

use hybrid_arraydeque::ArraySize;

use super::*;
use crate::{
  container::Stack,
  next::{
    alloc::Alloc,
    combinator::repetition::{FromAlloc, FromContext},
  },
};

/// Where the pending operators of an expression wait: on a [`Fresh`] stack, or on one that is
/// [`Kept`].
///
/// `A` is the allocator of the [context](Context::Alloc), and `N` how many operators find room without
/// it.
pub trait PrattStorage<T, A, N>: Sealed<T> {
  /// The stack of one parse.
  #[doc(hidden)]
  type Held<'a>: Stack<T>
  where
    Self: 'a;

  /// Do operators without room in it go onto the call stack, where there is no heap?
  #[doc(hidden)]
  const GROWS: bool;

  /// The stack for the parse that begins.
  #[doc(hidden)]
  fn hold(&mut self, alloc: A) -> Self::Held<'_>;
}

mod sealed {
  pub trait Sealed<T> {}
}
use sealed::Sealed;

/// A new stack for each parse. The first operators of it lie in the parser's own frame, and only a
/// text that keeps more of them pending allocates: from the context, or from the allocator that
/// [`stack_in`](Flat::stack_in) was given.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Fresh<M = FromContext>(pub(super) M);

impl<T, M> Sealed<T> for Fresh<M> {}

impl<T, A: Alloc, N: ArraySize> PrattStorage<T, A, N> for Fresh {
  type Held<'a> = PrattStack<T, N, A>;

  const GROWS: bool = true;

  #[inline(always)]
  fn hold(&mut self, alloc: A) -> PrattStack<T, N, A> {
    PrattStack::new_in(alloc)
  }
}

impl<T, A, B: Alloc, N: ArraySize> PrattStorage<T, A, N> for Fresh<FromAlloc<B>> {
  type Held<'a>
    = PrattStack<T, N, B>
  where
    B: 'a;

  const GROWS: bool = true;

  #[inline]
  fn hold(&mut self, _: A) -> PrattStack<T, N, B> {
    PrattStack::new_in(self.0.0.clone())
  }
}

/// A [`Stack`] of the caller's, which is kept from parse to parse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Kept<S>(pub(super) S);

impl<T, S: Stack<T>> Sealed<T> for Kept<S> {}

impl<T, A, N, S: Stack<T>> PrattStorage<T, A, N> for Kept<S> {
  type Held<'a>
    = &'a mut S
  where
    S: 'a;

  const GROWS: bool = false;

  #[inline(always)]
  fn hold(&mut self, _: A) -> &mut S {
    &mut self.0
  }
}

/// A stack that is given, and grows over the call stack as if there were no heap.
#[cfg(test)]
#[derive(Debug)]
pub(super) struct Grown<S>(pub(super) S);

#[cfg(test)]
impl<T, S: Stack<T>> Sealed<T> for Grown<S> {}

#[cfg(test)]
impl<T, A, N, S: Stack<T>> PrattStorage<T, A, N> for Grown<S> {
  type Held<'a>
    = &'a mut S
  where
    S: 'a;

  const GROWS: bool = true;

  fn hold(&mut self, _: A) -> &mut S {
    &mut self.0
  }
}

/// Why a stack took no more operators.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoRoom {
  /// There are as many as may be.
  Full(usize),
  /// The stack may be larger, and there was no memory for it.
  Memory,
}

impl NoRoom {
  /// Asks a stack that has just refused an operator. `depth` are pending, and `cap` may be.
  #[cold]
  pub(super) fn of<T>(stack: &impl Stack<T>, depth: usize, cap: usize) -> Self {
    if depth < cap && stack.len() < stack.max_capacity() {
      Self::Memory
    } else {
      Self::Full(depth)
    }
  }

  /// Stops the parse.
  #[cold]
  pub(super) fn stop<'inp, C: Context<'inp>>(self, inp: &mut Input<'inp, C>) -> FailureOf<'inp, C> {
    match self {
      Self::Full(limit) => inp.too_many_operators(limit),
      Self::Memory => inp.out_of_memory(),
    }
  }
}
