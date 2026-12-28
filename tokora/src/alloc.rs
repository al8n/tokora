//! Where a parse takes its memory from.
//!
//! All that tokora keeps on the heap comes from the [context's](super::Context::Alloc) allocator: the
//! window, points and savepoints, the operators of a long expression, collected lists, what an emitter
//! keeps, and the log of a tree. For most that is `Global`, which has no size and
//! costs nothing. A server that takes its memory when it starts names an arena, and nothing comes from
//! the heap while it parses.
//!
//! ```ignore
//! let mut arena = Arena::with_capacity(1 << 20);
//! let mut inp = Input::<FatalContext<'_, MyLexer, MyError, (), &Arena>>::new_in(src, Fatal, &arena);
//! let document = document(&mut inp)?; // its lists lie in the arena, too
//! ```
//!
//! Memory that runs out stops the parse with [`Halt::Memory`](super::Halt::Memory). It does not end
//! the program. The window alone does without: see
//! [`refused_items`](super::Input::refused_items).
//!
//! What tokora does not take it cannot refuse. So two things still end the program when there is no
//! memory: a token or an error of the grammar's that owns some, and a list in a container that knows
//! the heap of the program alone, as `VecDeque` does.

#[cfg(all(test, feature = "std"))]
pub(crate) mod few;
#[cfg(all(test, any(feature = "std", feature = "alloc")))]
mod tests;

/// Where a parse takes its memory from: every
/// [`Allocator`](core::alloc::Allocator) that can be cloned.
///
/// A clone hands out memory from the same place: `&Arena`, `Rc<Arena>`, `Global`.
///
/// In a build with neither `std` nor `alloc` there is no heap, and this asks for a clone alone. So a
/// context that is written by hand names [`DefaultAlloc`], which fits both.
#[cfg(any(feature = "std", feature = "alloc"))]
pub trait Alloc: core::alloc::Allocator + Clone {}

#[cfg(any(feature = "std", feature = "alloc"))]
impl<A: core::alloc::Allocator + Clone> Alloc for A {}

/// Where a parse takes its memory from. This build has no heap: with `std` or `alloc` it is every
/// allocator that can be cloned.
///
/// A context that is written by hand names [`DefaultAlloc`], which fits both.
#[cfg(not(any(feature = "std", feature = "alloc")))]
pub trait Alloc: Clone {}

#[cfg(not(any(feature = "std", feature = "alloc")))]
impl<A: Clone> Alloc for A {}

/// The heap of the program where there is one, else [`NoHeap`].
#[cfg(any(feature = "std", feature = "alloc"))]
pub type DefaultAlloc = std::alloc::Global;

/// The heap of the program where there is one, else [`NoHeap`].
#[cfg(not(any(feature = "std", feature = "alloc")))]
pub type DefaultAlloc = NoHeap;

/// A memory that has nothing: every request is refused. It is the [`DefaultAlloc`] of a build without a
/// heap, and an allocator in every build.
///
/// A parse over it takes no memory: the first thing that needs some stops it, with
/// [`Halt::Memory`](super::Halt::Memory).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NoHeap;

// SAFETY: it hands out no block, so there is none that could be wrong. All of its clones do the same.
unsafe impl core::alloc::Allocator for NoHeap {
  #[inline]
  fn allocate(
    &self,
    _: core::alloc::Layout,
  ) -> Result<core::ptr::NonNull<[u8]>, core::alloc::AllocError> {
    Err(core::alloc::AllocError)
  }

  /// Nobody has a block to give back.
  #[inline]
  unsafe fn deallocate(&self, _: core::ptr::NonNull<u8>, _: core::alloc::Layout) {}
}

/// A box of `value` in the memory of `alloc`, or an error if there is none. `value` is dropped then.
///
/// It is for what is built outside of a parse, as a tree that is made by hand or copied. A parser has
/// [`Input::boxed`](super::Input::boxed), which stops the parse.
///
/// `Box::new_in` ends the program instead. This is `Box::try_new_in`, which is not stable yet; it goes
/// when that one is.
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
#[inline]
pub fn try_box_in<T, A>(
  value: T,
  alloc: A,
) -> Result<std::boxed::Box<T, A>, core::alloc::AllocError>
where
  A: core::alloc::Allocator,
{
  let layout = core::alloc::Layout::new::<T>();
  let place = if layout.size() == 0 {
    core::ptr::NonNull::<T>::dangling()
  } else {
    alloc.allocate(layout)?.cast()
  };
  // SAFETY: `place` is a block of `alloc` for the layout of a `T`, or an aligned address for a `T`
  // that has no size. So it may be written to, and nobody else has it. The box takes it over with the
  // allocator that it is from, and gives it back with the same layout.
  unsafe {
    place.write(value);
    Ok(std::boxed::Box::from_raw_in(place.as_ptr(), alloc))
  }
}

/// Something that is made with an allocator at hand: the memory of a window, the container of a list.
///
/// What has a place of its own, as an array has, passes the allocator by. What takes from the heap of
/// the program and knows no other, as `VecDeque` does, is made with
/// `Global` alone: in a context with an arena the compiler refuses it, and
/// `collect_in(Global)` says that it is meant.
#[diagnostic::on_unimplemented(
  message = "`{Self}` is not made with the allocator `{A}`",
  label = "it takes its memory from elsewhere",
  note = "a list in the context's allocator is a `Vec<_, _>`; with `Vec<_>` it is one from the program's heap",
  note = "a grammar that keeps its lists there says so once, in its dialect: `trait MyLang<'inp>: Context<'inp, Alloc = DefaultAlloc>`",
  note = "`collect_in(allocator)` takes another allocator for one list, and `collect_with(|inp| ..)` makes any container"
)]
pub trait NewIn<A>: Sized {
  /// Makes an empty one.
  fn new_in(alloc: A) -> Self;
}

macro_rules! needs_none {
  ($([$($generics:tt)*] $ty:ty $(where [$($bound:tt)+])?;)+) => {$(
    impl<Alloc, $($generics)*> NewIn<Alloc> for $ty $(where $($bound)+)? {
      #[inline(always)]
      fn new_in(_: Alloc) -> Self {
        <$ty>::default()
      }
    }
  )+};
}

needs_none! {
  [] ();
  [O] core::marker::PhantomData<O>;
  [O] crate::utils::Ignored<O>;
  [O] Option<O>;
  [O, N: hybrid_arraydeque::ArraySize] crate::utils::ArrayDeque<O, N>;
}

#[cfg(feature = "heapless_0_9")]
needs_none! {
  [O, N: heapless_0_9::LenType, const LEN: usize] heapless_0_9::Vec<O, LEN, N>;
  [O, const LEN: usize] heapless_0_9::Deque<O, LEN>;
}

#[cfg(feature = "tinyvec_1")]
needs_none! {
  [A: tinyvec_1::Array] tinyvec_1::ArrayVec<A>;
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl<O, A: core::alloc::Allocator> NewIn<A> for std::vec::Vec<O, A> {
  #[inline(always)]
  fn new_in(alloc: A) -> Self {
    Self::new_in(alloc)
  }
}

#[cfg(any(feature = "packvec_0_2", feature = "packvec_0_3"))]
macro_rules! packvec_new_in {
  ($packvec:ident, $feature:literal) => {
    #[cfg_attr(docsrs, doc(cfg(feature = $feature)))]
    impl<O, S, A> NewIn<A> for $packvec::VecMut<O, S, A>
    where
      S: $packvec::WritableSize<O>,
      A: $packvec::Allocator,
    {
      #[inline(always)]
      fn new_in(alloc: A) -> Self {
        Self::new_in(alloc)
      }
    }
  };
}

#[cfg(feature = "packvec_0_2")]
packvec_new_in!(packvec_0_2, "packvec_0_2");

#[cfg(feature = "packvec_0_3")]
packvec_new_in!(packvec_0_3, "packvec_0_3");

#[cfg(any(feature = "std", feature = "alloc"))]
macro_rules! from_the_heap {
  ($([$($generics:tt)*] $ty:ty;)+) => {$(
    impl<$($generics)*> NewIn<std::alloc::Global> for $ty {
      #[inline(always)]
      fn new_in(_: std::alloc::Global) -> Self {
        <$ty>::default()
      }
    }
  )+};
}

#[cfg(any(feature = "std", feature = "alloc"))]
from_the_heap! {
  [O] std::collections::VecDeque<O>;
}

#[cfg(all(feature = "tinyvec_1", any(feature = "std", feature = "alloc")))]
from_the_heap! {
  [A: tinyvec_1::Array] tinyvec_1::TinyVec<A>;
}

#[cfg(all(feature = "smallvec_1", any(feature = "std", feature = "alloc")))]
from_the_heap! {
  [A: smallvec_1::Array] smallvec_1::SmallVec<A>;
}
