//! What a guard does when it is dropped without a word.

mod sealed {
  pub trait Sealed {}
}

/// What a guard does that is dropped before it was settled: [`Rollback`] or [`Commit`].
///
/// It is a type, so the choice is made where the guard is made, and costs nothing at run time.
pub trait DropPolicy: sealed::Sealed {
  #[doc(hidden)]
  const GOES_BACK: bool;
}

/// A guard that is dropped goes back: the usual one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rollback {}

/// A guard that is dropped stays, also when an error leaves its scope through `?`.
///
/// When a panic drops it, it goes back all the same: what the branch did was not finished. Without
/// the `std` feature nothing tells a panic from another end, and the branch stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Commit {}

impl sealed::Sealed for Rollback {}
impl sealed::Sealed for Commit {}

impl DropPolicy for Rollback {
  const GOES_BACK: bool = true;
}

impl DropPolicy for Commit {
  const GOES_BACK: bool = false;
}

#[cfg(feature = "std")]
#[inline]
pub(super) fn unwinding() -> bool {
  std::thread::panicking()
}

#[cfg(not(feature = "std"))]
#[inline(always)]
pub(super) const fn unwinding() -> bool {
  false
}
