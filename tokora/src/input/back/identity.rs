//! Which input something belongs to.

/// A number that nobody has got before. They begin again after as many as a `usize` can count.
pub(super) fn next_number() -> usize {
  use core::sync::atomic::{AtomicUsize, Ordering::Relaxed};
  static NEXT: AtomicUsize = AtomicUsize::new(0);
  #[cfg(target_has_atomic = "ptr")]
  let number = NEXT.fetch_add(1, Relaxed);
  // Such a target has one core. If it begins another parse just between the two, both get one number.
  #[cfg(not(target_has_atomic = "ptr"))]
  let number = {
    let number = NEXT.load(Relaxed);
    NEXT.store(number.wrapping_add(1), Relaxed);
    number
  };
  number
}

/// Tells an input from every other one, wherever it is moved.
///
/// Two that are alive when they get theirs have two blocks of memory, whatever becomes of the numbers.
/// An input that is gone had another number: its block may be given to the next one, and an arena that
/// is set back for each parse gives the same block each time.
#[cfg(any(feature = "std", feature = "alloc"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Identity {
  /// The address of the list of points when the first one was begun. The list may move later.
  block: usize,
  number: usize,
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl Identity {
  /// Of an input that has not begun a point. No block is at zero.
  pub(super) const NONE: Self = Self {
    block: 0,
    number: 0,
  };

  /// For an input whose list of points is at `block`.
  pub(super) fn new(block: usize) -> Self {
    let number = next_number();
    Self { block, number }
  }
}
