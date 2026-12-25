//! Checkpoints that are settled by hand, in a build that has no memory for a list of them.

/// The newest checkpoint by hand that is open.
///
/// Where there is a heap the input keeps a list of them beside its points, and this is nothing. Without
/// one it knows the newest alone. So they are settled there from the newest on, and end with the guard
/// in which they were made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::next::input) struct Hand {
  #[cfg(all(
    any(feature = "unstable-raw", test),
    not(any(feature = "std", feature = "alloc"))
  ))]
  number: usize,
}

impl Hand {
  /// There is none.
  pub(in crate::next::input) const NONE: Self = Self {
    #[cfg(all(
      any(feature = "unstable-raw", test),
      not(any(feature = "std", feature = "alloc"))
    ))]
    number: 0,
  };

  /// Another one, unlike each that any input has made before.
  #[cfg(all(
    any(feature = "unstable-raw", test),
    not(any(feature = "std", feature = "alloc"))
  ))]
  pub(super) fn new() -> Self {
    Self {
      number: super::identity::next_number().wrapping_add(1),
    }
  }
}
