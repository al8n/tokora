//! Where lexed items stay while something may ask for them again.

#[cfg(any(feature = "std", feature = "alloc"))]
use super::alloc::Alloc;
use super::{
  alloc::{DefaultAlloc, NewIn},
  lexer::{Aside, KindOf, LexErrorOf, Lexer},
};

/// What an item of the window is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum What<K> {
  Token(K),
  Error,
  End,
}

/// One lexed item, with the state behind it.
///
/// The input makes and reads them. A [`Memory`] only holds them.
pub struct Slot<'inp, L: Lexer<'inp>> {
  pub(super) what: What<KindOf<'inp, L>>,
  pub(super) start: L::Offset,
  pub(super) end: L::Offset,
  pub(super) state: L::State,
  /// The scan left something aside. It is here, unless it was given away.
  pub(super) had_aside: bool,
  pub(super) aside: Aside<L::Token, LexErrorOf<'inp, L>>,
}

impl<'inp, L: Lexer<'inp>> core::fmt::Debug for Slot<'inp, L> {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    f.debug_struct("Slot")
      .field("what", &self.what)
      .field("start", &self.start)
      .field("end", &self.end)
      .field("had_aside", &self.had_aside)
      .finish_non_exhaustive()
  }
}

/// The memory of the window: a queue.
///
/// The input keeps lexed items while a checkpoint is open, and when a parser looks further than the
/// next one, so that nothing is lexed twice. Which memory that is, is the user's choice:
///
/// | memory | holds |
/// |---|---|
/// | `()` | nothing |
/// | [`Ring<T, N>`](Ring) | `N` items in place, with no heap |
/// | [`Lent<T>`](Lent) | as many items as a buffer of the caller's has places for |
#[cfg_attr(
  any(feature = "std", feature = "alloc"),
  doc = " | [`Heap<T, CAP, A>`](Heap) | `CAP` items at most, from the allocator `A` |"
)]
#[cfg_attr(
  not(any(feature = "std", feature = "alloc")),
  doc = " | `Heap<T, CAP, A>` | `CAP` items at most, from the allocator `A` (`std` or `alloc`) |"
)]
/// | [`UpTo<W>`](UpTo) | what `W` holds, but no more items than a number says |
///
/// A context names the type, and the input makes one with the [context's
/// allocator](super::Context::Alloc): so a memory is [`NewIn`] too. One that has to be made otherwise,
/// such as `Lent`, is handed over by [`Input::from_parts`](super::Input::from_parts).
///
/// A memory may refuse an item. The input then lexes it again when it is wanted, so a small memory
/// costs time, and the answer is no other. Where there is a [budget of items](super::Limits::items) the
/// item is paid for again, too: there a small memory can cost the answer, since the parse is stopped
/// sooner. [`refused_items`](super::Input::refused_items) says how often it was so.
///
/// # Contract
///
/// - It is a queue: first in, first out, and [`len`](Self::len) counts what is in it.
/// - [`len`](Self::len) and [`get_mut`](Self::get_mut) cost next to nothing, wherever the item stands:
///   both are asked at each read under a checkpoint.
/// - When the `Drop` of an item panics, the queue is right all the same: an item leaves it before it is
///   dropped.
/// - [`push`](Self::push) does not panic. If it does, it has refused the item, and an error of the
///   lexer's at that place may stay untold.
pub trait Memory<T> {
  /// Keeps the item that `make` gives, behind all others. `false` is a refusal, and `make` was not
  /// asked.
  fn push(&mut self, make: impl FnOnce() -> T) -> bool;

  /// Lets the first item go.
  fn pop_front(&mut self) -> Option<T>;

  /// Lets all items go but the first `len`. Any number may come: where there are no more items
  /// than that, nothing changes.
  fn truncate(&mut self, len: usize);

  /// How many items there are.
  fn len(&self) -> usize;

  /// Is there none?
  #[inline(always)]
  fn is_empty(&self) -> bool {
    self.len() == 0
  }

  /// The item at `i`, counted from the first. Any number may come: from [`len`](Self::len) on, there
  /// is `None`.
  fn get_mut(&mut self, i: usize) -> Option<&mut T>;
}

/// No memory: every item is lexed again when it is wanted again.
impl<T> Memory<T> for () {
  #[inline(always)]
  fn push(&mut self, _: impl FnOnce() -> T) -> bool {
    false
  }

  #[inline(always)]
  fn pop_front(&mut self) -> Option<T> {
    None
  }

  #[inline(always)]
  fn truncate(&mut self, _: usize) {}

  #[inline(always)]
  fn len(&self) -> usize {
    0
  }

  #[inline(always)]
  fn get_mut(&mut self, _: usize) -> Option<&mut T> {
    None
  }
}

/// `N` items in place, with no heap.
#[derive(Debug)]
pub struct Ring<T, const N: usize> {
  slots: [Option<T>; N],
  first: usize,
  len: usize,
}

impl<T, const N: usize> Default for Ring<T, N> {
  #[inline]
  fn default() -> Self {
    Self {
      slots: [const { None }; N],
      first: 0,
      len: 0,
    }
  }
}

/// The queue in a row of places that begins again behind the last one.
macro_rules! in_places {
  ([$($generics:tt)*] $ring:ty) => {
    impl<$($generics)*> $ring {
      /// The place of the item at `i`, for an `i` of at most as many as there are places.
      #[inline(always)]
      const fn place(&self, i: usize) -> usize {
        let place = self.first + i;
        let places = self.slots.len();
        if place < places {
          place
        } else {
          place - places
        }
      }
    }

    impl<$($generics)*> Memory<T> for $ring {
      #[inline]
      fn push(&mut self, make: impl FnOnce() -> T) -> bool {
        if self.len == self.slots.len() {
          return false;
        }
        let place = self.place(self.len);
        self.slots[place] = Some(make());
        self.len += 1;
        true
      }

      #[inline]
      fn pop_front(&mut self) -> Option<T> {
        if self.len == 0 {
          return None;
        }
        let front = self.slots[self.first].take();
        self.first = self.place(1);
        self.len -= 1;
        front
      }

      #[inline]
      fn truncate(&mut self, len: usize) {
        while self.len > len {
          self.len -= 1;
          let last = self.slots[self.place(self.len)].take();
          drop(last);
        }
      }

      #[inline(always)]
      fn len(&self) -> usize {
        self.len
      }

      #[inline]
      fn get_mut(&mut self, i: usize) -> Option<&mut T> {
        if i < self.len {
          self.slots[self.place(i)].as_mut()
        } else {
          None
        }
      }
    }
  };
}

in_places!([T, const N: usize] Ring<T, N>);
in_places!([T] Lent<'_, T>);

impl<T, A, const N: usize> NewIn<A> for Ring<T, N> {
  #[inline(always)]
  fn new_in(_: A) -> Self {
    Self::default()
  }
}

/// A memory in a buffer of the caller's, with no heap: as many items as it has places.
///
/// ```ignore
/// let mut places = [const { None }; 64];
/// let parts = Parts { memory: Lent::new(&mut places), ..Parts::new(emitter) };
/// ```
///
/// One that nobody handed over has no place, and refuses all.
#[derive(Debug)]
pub struct Lent<'a, T> {
  slots: &'a mut [Option<T>],
  first: usize,
  len: usize,
}

impl<'a, T> Lent<'a, T> {
  /// An empty memory with these places. What is in them goes when a place is wanted.
  #[inline]
  pub const fn new(slots: &'a mut [Option<T>]) -> Self {
    Self {
      slots,
      first: 0,
      len: 0,
    }
  }
}

impl<T, A> NewIn<A> for Lent<'_, T> {
  #[inline]
  fn new_in(_: A) -> Self {
    Self::new(&mut [])
  }
}

/// What `W` holds, but no more than so many items: for a bound that is known when the program runs.
#[derive(Debug, Clone, Copy)]
pub struct UpTo<W> {
  memory: W,
  most: usize,
}

impl<W> UpTo<W> {
  /// At most `most` items in `memory`.
  #[inline]
  pub const fn new(memory: W, most: usize) -> Self {
    Self { memory, most }
  }
}

/// Without a bound.
impl<A, W: NewIn<A>> NewIn<A> for UpTo<W> {
  #[inline]
  fn new_in(alloc: A) -> Self {
    Self::new(W::new_in(alloc), usize::MAX)
  }
}

impl<T, W: Memory<T>> Memory<T> for UpTo<W> {
  #[inline]
  fn push(&mut self, make: impl FnOnce() -> T) -> bool {
    self.memory.len() < self.most && self.memory.push(make)
  }

  #[inline(always)]
  fn pop_front(&mut self) -> Option<T> {
    self.memory.pop_front()
  }

  #[inline(always)]
  fn truncate(&mut self, len: usize) {
    self.memory.truncate(len);
  }

  #[inline(always)]
  fn len(&self) -> usize {
    self.memory.len()
  }

  #[inline(always)]
  fn get_mut(&mut self, i: usize) -> Option<&mut T> {
    self.memory.get_mut(i)
  }
}

/// Items from the allocator `A`, `CAP` of them at most. Nothing is asked for before the first. If
/// there is no memory for another item, it is refused.
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
#[derive(Debug)]
pub struct Heap<T, const CAP: usize = { usize::MAX }, A: Alloc = DefaultAlloc> {
  /// The items before `first` are gone, and their places are empty.
  items: std::vec::Vec<Option<T>, A>,
  first: usize,
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl<T, const CAP: usize, A: Alloc + Default> Default for Heap<T, CAP, A> {
  #[inline]
  fn default() -> Self {
    Self::new_in(A::default())
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl<T, const CAP: usize, A: Alloc> NewIn<A> for Heap<T, CAP, A> {
  #[inline]
  fn new_in(alloc: A) -> Self {
    Self {
      items: std::vec::Vec::new_in(alloc),
      first: 0,
    }
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl<T, const CAP: usize, A: Alloc> Heap<T, CAP, A> {
  /// Makes room for one more: the empty places first, if they are half of all. `false` if there is no
  /// memory.
  #[cold]
  #[inline(never)]
  fn make_room(&mut self) -> bool {
    if self.first * 2 > self.items.len() {
      let gone = core::mem::take(&mut self.first);
      self.items.rotate_left(gone);
      self.items.truncate(self.items.len() - gone);
      return true;
    }
    self.items.try_reserve(8).is_ok()
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl<T, const CAP: usize, A: Alloc> Memory<T> for Heap<T, CAP, A> {
  #[inline(always)]
  fn push(&mut self, make: impl FnOnce() -> T) -> bool {
    if CAP != usize::MAX && Memory::len(self) >= CAP {
      return false;
    }
    if self.items.len() == self.items.capacity() && !self.make_room() {
      return false;
    }
    self.items.push(Some(make()));
    true
  }

  #[inline]
  fn pop_front(&mut self) -> Option<T> {
    let front = self.items.get_mut(self.first)?.take();
    self.first += 1;
    if self.first == self.items.len() {
      self.items.clear();
      self.first = 0;
    }
    front
  }

  #[inline]
  fn truncate(&mut self, len: usize) {
    if len == 0 {
      self.first = 0;
      self.items.clear();
    } else {
      self.items.truncate(self.first.saturating_add(len));
    }
  }

  #[inline(always)]
  fn len(&self) -> usize {
    self.items.len() - self.first
  }

  #[inline]
  fn get_mut(&mut self, i: usize) -> Option<&mut T> {
    self.items.get_mut(self.first.checked_add(i)?)?.as_mut()
  }
}

/// Up to 4096 items on the heap where there is one, else four in place.
///
/// The bound is for a checkpoint around a whole document. The items beyond it are lexed again after a
/// rollback, and no text makes the window grow without end.
#[cfg(any(feature = "std", feature = "alloc"))]
pub type DefaultMemory<'inp, L, A = DefaultAlloc> = Heap<Slot<'inp, L>, 4096, A>;

/// Up to 4096 items on the heap where there is one, else four in place.
#[cfg(not(any(feature = "std", feature = "alloc")))]
pub type DefaultMemory<'inp, L, A = DefaultAlloc> = NoHeapMemory<Slot<'inp, L>, A>;

/// Four items in place, in a build that has no heap. `A` stands for the allocator that it does not
/// ask.
#[cfg(not(any(feature = "std", feature = "alloc")))]
#[derive(Debug)]
pub struct NoHeapMemory<T, A = DefaultAlloc>(Ring<T, 4>, core::marker::PhantomData<fn(A)>);

#[cfg(not(any(feature = "std", feature = "alloc")))]
impl<T, A> NewIn<A> for NoHeapMemory<T, A> {
  #[inline]
  fn new_in(_: A) -> Self {
    Self(Ring::default(), core::marker::PhantomData)
  }
}

#[cfg(not(any(feature = "std", feature = "alloc")))]
impl<T, A> Memory<T> for NoHeapMemory<T, A> {
  #[inline(always)]
  fn push(&mut self, make: impl FnOnce() -> T) -> bool {
    self.0.push(make)
  }

  #[inline(always)]
  fn pop_front(&mut self) -> Option<T> {
    self.0.pop_front()
  }

  #[inline(always)]
  fn truncate(&mut self, len: usize) {
    self.0.truncate(len);
  }

  #[inline(always)]
  fn len(&self) -> usize {
    Memory::len(&self.0)
  }

  #[inline(always)]
  fn get_mut(&mut self, i: usize) -> Option<&mut T> {
    self.0.get_mut(i)
  }
}

#[cfg(all(test, any(feature = "std", feature = "alloc")))]
mod tests;
