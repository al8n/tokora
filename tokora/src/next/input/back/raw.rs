//! Places that are kept by hand.

use super::*;

/// # Going back: checkpoints by hand
///
/// They are for the rare shape that no guard fits. Nothing ends them but the hand that made them, and
/// no order of settling them is refused.
///
/// While one is open the input keeps what it lexes, as far as its memory goes, so that nothing is
/// lexed twice.
impl<'inp, C: Context<'inp>> Input<'inp, C> {
  /// Marks this place, to come back to it with [`restore`](Self::restore), or to stay with
  /// [`commit`](Self::commit).
  ///
  /// [`attempt`](Self::attempt) and [`begin`](Self::begin) settle by themselves on every way out.
  #[inline]
  pub fn save(&mut self) -> Checkpoint<'inp, C> {
    self.save_as(Level::BY_HAND)
  }

  /// Stays here. The checkpoint is spent.
  #[inline]
  pub fn commit(&mut self, checkpoint: Checkpoint<'inp, C>) {
    #[cfg(any(feature = "std", feature = "alloc"))]
    if checkpoint.open < self.cold.open {
      return self.settle_below(checkpoint.open);
    }
    self.stay(checkpoint, Level::BY_HAND);
  }

  /// Goes back to `to`.
  ///
  /// Items that were read since then come again, and are not paid for twice, unless the memory did
  /// not hold them. The emitter forgets what it was told since then. A [stop](Halt) that was met since
  /// then stays, unless [`lift_stop`](Self::lift_stop) comes first.
  #[inline]
  pub fn restore(&mut self, to: Checkpoint<'inp, C>) {
    self.leave(to, Level::BY_HAND);
  }
}
