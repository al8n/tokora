//! Where lexed items stay while something may ask for them again.

use super::lexer::{Aside, KindOf, LexErrorOf, Lexer};

/// What an item of the window is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum What<K> {
  Token(K),
  Error,
  End,
}

/// What became of the thing that a scan left aside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Left {
  /// There was none.
  Nothing,
  /// It is in the slot, unless it was given away.
  Aside,
  /// It was given away, and a look-ahead has scanned it again. The parse takes that over when it
  /// wants it.
  ForALook,
}

/// One lexed item, with the state behind it.
///
/// The input makes and reads them. A [`Memory`] only holds them.
pub struct Slot<'inp, L: Lexer<'inp>> {
  pub(super) what: What<KindOf<'inp, L>>,
  pub(super) start: L::Offset,
  pub(super) end: L::Offset,
  pub(super) state: L::State,
  pub(super) left: Left,
  pub(super) aside: Aside<L::Token, LexErrorOf<'inp, L>>,
}

impl<'inp, L: Lexer<'inp>> core::fmt::Debug for Slot<'inp, L> {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    f.debug_struct("Slot")
      .field("what", &self.what)
      .field("start", &self.start)
      .field("end", &self.end)
      .field("left", &self.left)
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
#[cfg_attr(
  any(feature = "std", feature = "alloc"),
  doc = " | [`Heap<T, CAP>`](Heap) | `CAP` items at most, on the heap |"
)]
#[cfg_attr(
  not(any(feature = "std", feature = "alloc")),
  doc = " | `Heap<T, CAP>` | `CAP` items at most, on the heap (`std` or `alloc`) |"
)]
///
/// A memory may refuse an item. The input then lexes it again when it is wanted: a small memory costs
/// time, and never an answer.
///
/// # Contract
///
/// It is a queue: first in, first out, and [`len`](Self::len) counts what is in it. When the `Drop`
/// of an item panics, the queue has to be right all the same: an item leaves it before it is dropped.
pub trait Memory<T>: Default {
  /// Keeps the item that `make` gives, behind all others. `false` is a refusal, and `make` was not
  /// asked.
  fn push(&mut self, make: impl FnOnce() -> T) -> bool;

  /// Lets the first item go.
  fn pop_front(&mut self) -> Option<T>;

  /// Lets all items go but the first `len`.
  fn truncate(&mut self, len: usize);

  /// How many items there are.
  fn len(&self) -> usize;

  /// Is there none?
  #[inline(always)]
  fn is_empty(&self) -> bool {
    self.len() == 0
  }

  /// The item at `i`, counted from the first.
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

impl<T, const N: usize> Ring<T, N> {
  /// The place of the item at `i`, for an `i` of at most `N`.
  #[inline(always)]
  const fn place(&self, i: usize) -> usize {
    let place = self.first + i;
    if place < N { place } else { place - N }
  }
}

impl<T, const N: usize> Memory<T> for Ring<T, N> {
  #[inline]
  fn push(&mut self, make: impl FnOnce() -> T) -> bool {
    if self.len == N {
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

/// Items on the heap, `CAP` of them at most. Nothing is allocated before the first.
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
#[derive(Debug)]
pub struct Heap<T, const CAP: usize = { usize::MAX }> {
  /// The items before `first` are gone, and their places are empty.
  items: std::vec::Vec<Option<T>>,
  first: usize,
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl<T, const CAP: usize> Default for Heap<T, CAP> {
  #[inline]
  fn default() -> Self {
    Self {
      items: std::vec::Vec::new(),
      first: 0,
    }
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl<T, const CAP: usize> Heap<T, CAP> {
  /// Makes room for one more: the empty places first, if they are half of all.
  #[cold]
  #[inline(never)]
  fn make_room(&mut self) {
    if self.first * 2 > self.items.len() {
      self.items.drain(..core::mem::take(&mut self.first));
    } else {
      self.items.reserve(8);
    }
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl<T, const CAP: usize> Memory<T> for Heap<T, CAP> {
  #[inline(always)]
  fn push(&mut self, make: impl FnOnce() -> T) -> bool {
    if CAP != usize::MAX && Memory::len(self) >= CAP {
      return false;
    }
    if self.items.len() == self.items.capacity() {
      self.make_room();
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
      self.items.truncate(self.first + len);
    }
  }

  #[inline(always)]
  fn len(&self) -> usize {
    self.items.len() - self.first
  }

  #[inline]
  fn get_mut(&mut self, i: usize) -> Option<&mut T> {
    self.items.get_mut(self.first + i)?.as_mut()
  }
}

/// Up to 4096 items on the heap where there is one, else four in place.
///
/// The bound is for a checkpoint around a whole document. The items beyond it are lexed again after a
/// rollback, and no text makes the window grow without end.
#[cfg(any(feature = "std", feature = "alloc"))]
pub type DefaultMemory<'inp, L> = Heap<Slot<'inp, L>, 4096>;

/// Up to 4096 items on the heap where there is one, else four in place.
#[cfg(not(any(feature = "std", feature = "alloc")))]
pub type DefaultMemory<'inp, L> = Ring<Slot<'inp, L>, 4>;

#[cfg(all(test, any(feature = "std", feature = "alloc")))]
mod tests;
