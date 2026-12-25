//! What the input itself keeps to come back to: session points, for a driver whose steps are
//! separate calls, and the savepoints of a stacked transaction.

use std::vec::Vec;

use super::*;

/// Names one open point of one input: see [`Input::begin_point`].
///
/// It is a small copy and borrows nothing, so a driver can keep it beside its input. It names the
/// point and no place in a stack: once the point is settled or went with an outer rollback, the name
/// is refused.
///
/// If there was no memory for the point, the parse is stopped with [`Halt::Memory`], and this names
/// none: to settle it does nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SessionPointId<'inp> {
  number: u64,
  input: Identity,
  _source: PhantomData<fn(&'inp ()) -> &'inp ()>,
}

/// Tells an input from every other one, wherever it is moved.
///
/// Two that are alive when they get theirs have two blocks of memory, whatever becomes of the numbers.
/// An input that is gone had another number: its block may be given to the next one, and an arena that
/// is set back for each parse gives the same block each time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Identity {
  /// The address of the list of points when the first one was begun. The list may move later.
  block: usize,
  /// How many inputs got one before, which begins again after as many as a `usize` can count.
  number: usize,
}

impl Identity {
  /// Of an input that has not begun a point. No block is at zero.
  const NONE: Self = Self {
    block: 0,
    number: 0,
  };

  /// For an input whose list of points is at `block`.
  fn new(block: usize) -> Self {
    use core::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    #[cfg(target_has_atomic = "ptr")]
    let number = NEXT.fetch_add(1, Relaxed);
    // Such a target has one core. If it begins another parse just between the two, both get one
    // number, and both have their block by now.
    #[cfg(not(target_has_atomic = "ptr"))]
    let number = {
      let number = NEXT.load(Relaxed);
      NEXT.store(number.wrapping_add(1), Relaxed);
      number
    };
    Self { block, number }
  }
}

/// What an input keeps to come back to, oldest first.
pub(in crate::next::input) struct Points<'inp, C: Context<'inp>> {
  kept: Vec<Kept<'inp, C>, C::Alloc>,
  /// The last number given. None comes twice.
  numbers: u64,
  /// Numbers up to this are older than something that has to end whole, and is not over.
  pub(super) older: u64,
  identity: Identity,
}

/// What a point is called that there was no memory for. The numbers begin behind it.
pub(super) const NO_POINT: u64 = 0;

pub(super) struct Kept<'inp, C: Context<'inp>> {
  number: u64,
  level: Level,
  by: Holder<'inp, C>,
}

/// Who comes back.
pub(super) enum Holder<'inp, C: Context<'inp>> {
  Point(Checkpoint<'inp, C>),
  Save(Checkpoint<'inp, C>),
  /// It was settled while something younger was open. Its level goes when that does.
  Nobody,
}

impl<'inp, C: Context<'inp>> Points<'inp, C> {
  #[inline(always)]
  pub(in crate::next::input) fn new_in(alloc: C::Alloc) -> Self {
    Self {
      kept: Vec::new_in(alloc),
      numbers: NO_POINT,
      older: 0,
      identity: Identity::NONE,
    }
  }

  /// Something begins that has to end whole: nobody goes back to a point that is open now before
  /// that. Gives what is to be set again then.
  #[cfg(feature = "pratt")]
  #[inline(always)]
  pub(super) const fn close_older(&mut self) -> u64 {
    core::mem::replace(&mut self.older, self.numbers)
  }

  /// Something was settled, and `open` is left. Does that say anything to what is kept here?
  #[inline(always)]
  pub(super) fn are_met(&self, open: Level) -> bool {
    match self.kept.last() {
      Some(last) if last.level == open => matches!(last.by, Holder::Nobody),
      Some(last) => last.level > open,
      None => false,
    }
  }
}

/// # Going back: session points
impl<'inp, C: Context<'inp>> Input<'inp, C> {
  /// Marks this place as a point that the input itself keeps.
  ///
  /// Nothing is borrowed, so the parse goes on by separate calls, and one of them settles the point
  /// with [`commit_point`](Self::commit_point) or [`rollback_point`](Self::rollback_point). Points
  /// nest, and settle from the inside out.
  ///
  /// A guard that goes back takes the points with it that were begun inside of it. A guard that
  /// stays leaves them open.
  #[must_use = "a point is settled by its name"]
  pub fn begin_point(&mut self) -> SessionPointId<'inp> {
    let number = self.keep_place(None, Holder::Point);
    let points = &mut self.cold.points;
    if points.identity == Identity::NONE && number != NO_POINT {
      points.identity = Identity::new(points.kept.as_ptr().addr());
    }
    SessionPointId {
      number,
      input: points.identity,
      _source: PhantomData,
    }
  }

  /// Stays here. The point is gone, whatever becomes of a branch that was begun after it.
  ///
  /// # Panics
  ///
  /// When `point` is not the newest open point of this input. The point is then as open as before.
  pub fn commit_point(&mut self, point: SessionPointId<'inp>) {
    let Some(place) = self.place_of(point) else {
      return;
    };
    let gone = mem::replace(&mut self.cold.points.kept[place].by, Holder::Nobody);
    self.forget_the_settled();
    self.close();
    drop(gone);
  }

  /// Goes back to the point, which is gone then. A [stop](Halt) that was met since stays, unless
  /// [`lift_stop`](Self::lift_stop) comes first.
  ///
  /// # Panics
  ///
  /// When `point` is not the newest open point of this input, or when a guard or an expression that
  /// was begun after it is not over. The point is then as open as before.
  pub fn rollback_point(&mut self, point: SessionPointId<'inp>) {
    let Some(place) = self.place_of(point) else {
      return;
    };
    let points = &self.cold.points;
    let kept = &points.kept[place];
    assert!(
      !kept.level.is_under_a_guard(self.cold.open),
      "session point settled out of order: a guard that was begun after it is open"
    );
    assert!(
      kept.number > points.older,
      "session point settled out of order: an expression that was begun after it is not over"
    );
    self.go_back_to(place);
  }

  /// How many points are open.
  pub fn points(&self) -> usize {
    let kept = self.cold.points.kept.iter();
    kept
      .filter(|kept| matches!(kept.by, Holder::Point(_)))
      .count()
  }

  /// Where the point is kept. `None` if there was no memory for it.
  fn place_of(&self, point: SessionPointId<'inp>) -> Option<usize> {
    if point.number == NO_POINT {
      return None;
    }
    let points = &self.cold.points;
    assert!(
      points.identity == point.input,
      "foreign session point: it belongs to another input"
    );
    let mut is_newest = true;
    for (place, kept) in points.kept.iter().enumerate().rev() {
      if !matches!(kept.by, Holder::Point(_)) {
        continue;
      }
      if kept.number == point.number {
        assert!(
          is_newest,
          "session point settled out of order: a newer one is open"
        );
        return Some(place);
      }
      is_newest = false;
    }
    panic!("stale session point: it was settled, or went with an outer rollback");
  }

  // ── what is kept, whatever its kind ──

  /// Keeps this place, under a number of its own or under `number`. If there is no memory for it, the
  /// parse stops.
  pub(super) fn keep_place(
    &mut self,
    number: Option<u64>,
    by: fn(Checkpoint<'inp, C>) -> Holder<'inp, C>,
  ) -> u64 {
    if self.cold.points.kept.try_reserve(1).is_err() {
      self.out_of_memory();
      return NO_POINT;
    }
    let to = self.save_as(Level::BY_HAND);
    let points = &mut self.cold.points;
    points.numbers += u64::from(number.is_none());
    let number = number.unwrap_or(points.numbers);
    points.kept.push(Kept {
      number,
      level: to.open,
      by: by(to),
    });
    number
  }

  /// Goes back to what is kept at `place`. It goes, and all that is younger.
  pub(super) fn go_back_to(&mut self, place: usize) {
    let kept = &mut self.cold.points.kept[place];
    if let Holder::Point(mut to) | Holder::Save(mut to) = mem::replace(&mut kept.by, Holder::Nobody)
    {
      to.open = kept.level;
      self.leave(to, Level::BY_HAND);
    }
  }

  /// Where the savepoint of this number is kept.
  pub(super) fn place_of_save(&self, number: u64) -> Option<usize> {
    let kept = &self.cold.points.kept;
    let is = |kept: &Kept<'inp, C>| matches!(kept.by, Holder::Save(_)) && kept.number == number;
    kept.iter().rposition(is)
  }

  /// Stays here. The savepoint at `place` is gone, and newer ones.
  pub(super) fn release_from(&mut self, place: usize) {
    // One by one, the newest first: each is let go of when all that is left is in order.
    while let Some(kept) = self.cold.points.kept.get_mut(place..)
      && let Some(save) = kept
        .iter_mut()
        .rfind(|kept| matches!(kept.by, Holder::Save(_)))
    {
      let gone = mem::replace(&mut save.by, Holder::Nobody);
      self.forget_the_settled();
      self.close();
      drop(gone);
    }
  }

  /// The checkpoint at `level` is over, and something younger is not.
  #[cfg(any(feature = "unstable-raw", test))]
  #[cold]
  #[inline(never)]
  pub(super) fn settle_below(&mut self, level: Level) {
    let kept = &mut self.cold.points.kept;
    let place = kept.partition_point(|kept| kept.level < level);
    if kept.get(place).is_some_and(|kept| kept.level == level) {
      // Another one stands there: this one was over before.
      return;
    }
    let below = place.checked_sub(1).and_then(|below| kept.get(below));
    let over = Kept {
      number: below.map_or(0, |below| below.number),
      level,
      by: Holder::Nobody,
    };
    if kept.try_reserve(1).is_err() {
      self.out_of_memory();
      return;
    }
    kept.insert(place, over);
  }

  /// The levels of what was settled go, as far as nothing younger is open.
  fn forget_the_settled(&mut self) {
    let left = self.cold.points.kept.len();
    let left = self.settled_from(left);
    // They hold nothing.
    self.cold.points.kept.truncate(left);
  }

  /// Of the first `kept` places the last ones may be settled already. Closes their levels, and says
  /// where they begin.
  fn settled_from(&mut self, mut kept: usize) -> usize {
    let c = &mut self.cold;
    while let Some(last) = kept.checked_sub(1)
      && let Some(place) = c.points.kept.get(last)
      && matches!(place.by, Holder::Nobody)
      && place.level == c.open
    {
      c.open = place.level.without(Level::BY_HAND);
      kept = last;
    }
    kept
  }

  /// A guard is over, and the input stays: the points that were begun inside of it stay open, and
  /// close ranks.
  #[cold]
  #[inline(never)]
  pub(super) fn stay_with_points(&mut self, to: Checkpoint<'inp, C>) {
    let c = &mut self.cold;
    let kept = &mut c.points.kept;
    // The points come to the front, in their order.
    let first = kept.partition_point(|kept| kept.level <= c.open);
    let mut left = first;
    for i in first..kept.len() {
      if matches!(kept[i].by, Holder::Point(_)) {
        c.open = c.open.and(Level::BY_HAND);
        kept[i].level = c.open;
        kept.swap(left, i);
        left += 1;
      }
    }
    let left = self.settled_from(left);
    self.close();
    self.let_go(left);
    drop(to);
  }

  /// A checkpoint is over, and the input goes back to it: what was begun after it goes.
  #[cold]
  #[inline(never)]
  pub(super) fn leave_with_points(&mut self, to: Checkpoint<'inp, C>) {
    let left = self.leave_younger(u64::MAX);
    self.go_back(to);
    self.let_go(left);
  }

  /// What is younger than all that is open, or has a number above `older`, is open no more. It is kept
  /// until the input is whole and [`let_go`](Self::let_go) comes: from the place on that this gives.
  pub(super) fn leave_younger(&mut self, older: u64) -> usize {
    let c = &mut self.cold;
    let place = c
      .points
      .kept
      .partition_point(|kept| kept.level <= c.open && kept.number <= older);
    if let Some(oldest) = c.points.kept.get(place)
      && c.open >= oldest.level
    {
      c.open = oldest.level.without(Level::BY_HAND);
    }
    self.settled_from(place)
  }

  /// Drops what is kept from the place `left` on. Nobody can come back to it, and what the drops run is
  /// the user's: so the input is whole before.
  pub(super) fn let_go(&mut self, left: usize) {
    self.cold.points.kept.truncate(left);
  }
}
