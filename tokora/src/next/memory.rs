use super::lexer::{Aside, KindOf, LexErrorOf, Lexer};

/// What an item of the window is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum What<K> {
  Token(K),
  Error,
  End,
}

/// One lexed item in the window, with the state after it.
pub struct Slot<'inp, L: Lexer<'inp>> {
  pub(super) what: What<KindOf<'inp, L>>,
  pub(super) start: usize,
  pub(super) end: usize,
  pub(super) state: L::State,
  /// The scan left something aside. It is in `aside` unless it was given away.
  pub(super) had_aside: bool,
  pub(super) aside: Aside<L::Token, LexErrorOf<'inp, L>>,
}

/// The memory of the window: a queue.
///
/// Items are kept while a checkpoint is open, and when a parser looks further than the next one.
/// A push may be refused. Then the item is lexed again when it is wanted: a small memory costs
/// time and never an answer.
pub trait Memory<T>: Default {
  /// Keeps the item that `make` gives at the back. `false` is a refusal, and `make` is not asked.
  fn push(&mut self, make: impl FnOnce() -> T) -> bool;
  /// Lets the front go.
  fn pop_front(&mut self) -> Option<T>;
  /// Keeps the first `len` items.
  fn truncate(&mut self, len: usize);
  /// How many there are.
  fn len(&self) -> usize;
  /// The item at `i`, counted from the front.
  fn get_mut(&mut self, i: usize) -> Option<&mut T>;
}

/// No memory.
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
pub struct Ring<T, const N: usize> {
  slots: [Option<T>; N],
  first: usize,
  len: usize,
}

impl<T, const N: usize> Default for Ring<T, N> {
  fn default() -> Self {
    Self { slots: [const { None }; N], first: 0, len: 0 }
  }
}

impl<T, const N: usize> Memory<T> for Ring<T, N> {
  #[inline]
  fn push(&mut self, make: impl FnOnce() -> T) -> bool {
    if self.len == N {
      return false;
    }
    self.slots[(self.first + self.len) % N] = Some(make());
    self.len += 1;
    true
  }

  #[inline]
  fn pop_front(&mut self) -> Option<T> {
    if self.len == 0 {
      return None;
    }
    let front = self.slots[self.first].take();
    self.first = (self.first + 1) % N;
    self.len -= 1;
    front
  }

  #[inline]
  fn truncate(&mut self, len: usize) {
    // The length first: a token whose `Drop` panics leaves a queue that is right.
    let from = self.len;
    self.len = from.min(len);
    for i in self.len..from {
      drop(self.slots[(self.first + i) % N].take());
    }
  }

  #[inline(always)]
  fn len(&self) -> usize {
    self.len
  }

  #[inline]
  fn get_mut(&mut self, i: usize) -> Option<&mut T> {
    if i < self.len { self.slots[(self.first + i) % N].as_mut() } else { None }
  }
}

/// Items on the heap, `CAP` of them at most. Nothing is allocated before the first.
#[cfg(any(feature = "std", feature = "alloc"))]
pub struct Heap<T, const CAP: usize = { usize::MAX }> {
  /// The items before `first` are gone, and their places empty.
  items: std::vec::Vec<Option<T>>,
  first: usize,
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl<T, const CAP: usize> Default for Heap<T, CAP> {
  #[inline]
  fn default() -> Self {
    Self { items: std::vec::Vec::new(), first: 0 }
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
      self.room();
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

#[cfg(any(feature = "std", feature = "alloc"))]
impl<T, const CAP: usize> Heap<T, CAP> {
  /// Makes room for one more: the empty places first, if they are half of all.
  #[cold]
  #[inline(never)]
  fn room(&mut self) {
    if self.first * 2 > self.items.len() {
      self.items.drain(..core::mem::take(&mut self.first));
    } else {
      self.items.reserve(8);
    }
  }
}

/// Up to 4096 items on the heap where there is one, else four in place.
///
/// The bound is for a checkpoint around a whole document: the items beyond it are lexed again
/// after a rollback, and no text makes the window grow without end.
#[cfg(any(feature = "std", feature = "alloc"))]
pub type DefaultMemory<'inp, L> = Heap<Slot<'inp, L>, 4096>;
/// Up to 4096 items on the heap where there is one, else four in place.
#[cfg(not(any(feature = "std", feature = "alloc")))]
pub type DefaultMemory<'inp, L> = Ring<Slot<'inp, L>, 4>;
