//! How deep the checkpoints lie that are open.

/// So many checkpoints are open: the guards, and those that are settled by hand.
///
/// A guard, such as an attempt, is over before anything around it is. What is settled by hand, such
/// as a session point, may be settled while a younger guard is open, or never. So the two are told
/// apart: guards are counted in the lower half, and the others in the upper one. An older checkpoint
/// has the smaller number.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::next::input) struct Level(u64);

impl Level {
  pub(in crate::next::input) const NONE: Self = Self(0);
  /// One guard.
  pub(super) const GUARD: Self = Self(1);
  /// One checkpoint that is settled by hand.
  #[cfg(any(feature = "std", feature = "alloc", feature = "unstable-raw", test))]
  pub(super) const BY_HAND: Self = Self(1 << 32);

  #[inline(always)]
  pub(super) const fn and(self, one: Self) -> Self {
    Self(self.0 + one.0)
  }

  #[inline(always)]
  pub(super) const fn without(self, one: Self) -> Self {
    Self(self.0 - one.0)
  }

  /// Is a guard open that was begun after this one? `open` is what is open now.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[inline(always)]
  pub(super) const fn is_under_a_guard(self, open: Self) -> bool {
    (self.0 as u32) < (open.0 as u32)
  }
}

/// How many are open.
impl core::fmt::Debug for Level {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    ((self.0 >> 32) + (self.0 & 0xFFFF_FFFF)).fmt(f)
  }
}
