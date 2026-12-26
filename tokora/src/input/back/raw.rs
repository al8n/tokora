//! Places that are kept by hand.

use super::*;

/// A place that is kept by hand: a value, with the head in it. See [`Input::save`].
///
/// It is settled with [`restore`](Input::restore) or [`commit`](Input::commit), by the input that gave
/// it. One that nobody settles costs time and memory: the input goes on keeping what it lexes.
#[must_use = "a checkpoint is settled with `restore` or `commit`"]
pub struct Checkpoint<'inp, C: Context<'inp>> {
  to: Stand<'inp, C>,
  #[cfg(any(feature = "std", feature = "alloc"))]
  name: SessionPointId<'inp>,
  #[cfg(not(any(feature = "std", feature = "alloc")))]
  name: Hand,
}

impl<'inp, C: Context<'inp>> Checkpoint<'inp, C> {
  /// The input's [`offset`](Input::offset) when the checkpoint was made: the end of the last token
  /// taken.
  #[inline]
  pub const fn offset(&self) -> &Offset<'inp, C> {
    &self.to.taken
  }

  /// The input's [`state`](Input::state) when the checkpoint was made.
  #[inline]
  pub const fn state(&self) -> &State<'inp, C> {
    match self.to.head {
      Head::Token(_) | Head::End => &self.to.before.1,
      Head::Unread | Head::Broken => &self.to.state,
    }
  }
}

impl<'inp, C: Context<'inp>> fmt::Debug for Checkpoint<'inp, C> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_tuple("Checkpoint").field(&self.to).finish()
  }
}

/// # Going back: checkpoints by hand
///
/// They are for the rare shape that no guard fits. Nothing ends them but the hand that made them, or a
/// way back to an older place.
///
/// While one is open the input keeps what it lexes, as far as its memory goes, so that nothing is
/// lexed twice.
///
/// In a build with neither `std` nor `alloc` the input has no list of them. There they are settled from
/// the newest on, and end with the guard in which they were made.
impl<'inp, C: Context<'inp>> Input<'inp, C> {
  /// Marks this place, to come back to it with [`restore`](Self::restore), or to stay with
  /// [`commit`](Self::commit).
  ///
  /// [`attempt`](Self::attempt) and [`begin`](Self::begin) settle by themselves on every way out.
  ///
  /// If there is no memory to write it down, the parse stops with [`Halt::Memory`], and to settle the
  /// checkpoint does nothing.
  #[cfg(any(feature = "std", feature = "alloc"))]
  pub fn save(&mut self) -> Checkpoint<'inp, C> {
    let mut mine = None;
    let number = self.keep_place(None, |to| {
      mine = Some(to);
      points::Holder::Hand
    });
    let to = mine.unwrap_or_else(|| {
      let to = self.save_as(Level::BY_HAND);
      self.cold.settle(to.open, Level::BY_HAND);
      to
    });
    let name = self.name(number);
    Checkpoint { to, name }
  }

  /// Marks this place, to come back to it with [`restore`](Self::restore), or to stay with
  /// [`commit`](Self::commit).
  #[cfg(not(any(feature = "std", feature = "alloc")))]
  pub fn save(&mut self) -> Checkpoint<'inp, C> {
    let to = self.save_as(Level::BY_HAND);
    let name = Hand::new();
    self.cold.hand = name;
    Checkpoint { to, name }
  }

  /// Stays here. The checkpoint is spent, and those that were made after it are as open as before. One
  /// that is over already, since the input went back behind it, changes nothing.
  ///
  /// # Panics
  ///
  /// When the checkpoint is another input's.
  #[cfg(any(feature = "std", feature = "alloc"))]
  pub fn commit(&mut self, checkpoint: Checkpoint<'inp, C>) {
    let name = checkpoint.name;
    if name.is_none() {
      return;
    }
    self.assert_mine(name);
    if let Some(place) = self.place_by_hand(name) {
      self.stay_by_hand(place);
    }
  }

  /// Stays here. The checkpoint is spent.
  ///
  /// # Panics
  ///
  /// When it is not the newest open one of this input, or when a guard that was begun after it is open.
  #[cfg(not(any(feature = "std", feature = "alloc")))]
  pub fn commit(&mut self, checkpoint: Checkpoint<'inp, C>) {
    self.assert_newest(&checkpoint);
    self.stay(checkpoint.to, Level::BY_HAND);
  }

  /// Goes back to `to`, and settles those that were made after it.
  ///
  /// Items that were read since then come again, and are not paid for twice, unless the memory did
  /// not hold them. The emitter forgets what it was told since then. A [stop](Halt) that was met since
  /// then stays, unless [`lift_stop`](Self::lift_stop) comes first.
  ///
  /// # Panics
  ///
  /// When `to` is another input's; when it is over, since the input went back behind the place where it
  /// was made; and when a guard, an expression or a node that was begun after it is not over.
  #[cfg(any(feature = "std", feature = "alloc"))]
  pub fn restore(&mut self, to: Checkpoint<'inp, C>) {
    let name = to.name;
    if name.is_none() {
      return;
    }
    self.assert_mine(name);
    let place = self.place_by_hand(name);
    let place = place.expect(
      "stale checkpoint: the input went back behind the place where it was made, so nothing says what \
       stood there",
    );
    let (is_under_a_guard, is_older) = self.is_held(place);
    assert!(
      !is_under_a_guard,
      "checkpoint restored out of order: a guard that was begun after it is open"
    );
    assert!(
      !is_older,
      "checkpoint restored out of order: an expression or a node that was begun after it is not over"
    );
    self.go_back_by_hand(place, to.to);
  }

  /// Goes back to `to`.
  ///
  /// Items that were read since then come again, and are not paid for twice, unless the memory did
  /// not hold them. The emitter forgets what it was told since then. A [stop](Halt) that was met since
  /// then stays, unless [`lift_stop`](Self::lift_stop) comes first.
  ///
  /// # Panics
  ///
  /// When it is not the newest open one of this input, or when a guard, an expression or a node that
  /// was begun after it is not over.
  #[cfg(not(any(feature = "std", feature = "alloc")))]
  pub fn restore(&mut self, to: Checkpoint<'inp, C>) {
    self.assert_newest(&to);
    self.leave(to.to, Level::BY_HAND);
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  fn assert_mine(&self, name: SessionPointId<'inp>) {
    assert!(
      self.is_mine(name),
      "foreign checkpoint: it belongs to another input"
    );
  }

  #[cfg(not(any(feature = "std", feature = "alloc")))]
  fn assert_newest(&self, checkpoint: &Checkpoint<'inp, C>) {
    assert!(
      checkpoint.name == self.cold.hand && checkpoint.to.open == self.cold.open,
      "checkpoint settled out of order: it is another input's or over, or something that was begun \
       after it is not over"
    );
  }
}
