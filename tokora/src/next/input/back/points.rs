//! What the input itself keeps to come back to: session points, for a driver whose steps are
//! separate calls, and the savepoints of a stacked transaction.

use std::{boxed::Box, vec::Vec};

use super::*;

/// Names one open point of one input: see [`Input::begin_point`].
///
/// It is a small copy and borrows nothing, so a driver can keep it beside its input. It names the
/// point and no place in a stack: once the point is settled or went with an outer rollback, the name
/// is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SessionPointId<'inp> {
  number: u64,
  input: usize,
  _source: PhantomData<fn(&'inp ()) -> &'inp ()>,
}

/// What an input keeps to come back to, oldest first.
pub(in crate::next::input) struct Points<'inp, C: Context<'inp>> {
  kept: Vec<Kept<'inp, C>>,
  /// The last number given. None comes twice.
  numbers: u64,
  /// Numbers up to this are older than something that has to end whole, and is not over.
  pub(super) older: u64,
  /// Its address tells this input from any other, wherever the input is moved.
  identity: Option<Box<u8>>,
}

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

impl<'inp, C: Context<'inp>> Default for Points<'inp, C> {
  #[inline(always)]
  fn default() -> Self {
    Self {
      kept: Vec::new(),
      numbers: 0,
      older: 0,
      identity: None,
    }
  }
}

impl<'inp, C: Context<'inp>> Points<'inp, C> {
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

/// What is dropped once the input is whole, newest first.
type Gone<'inp, C> = Vec<Kept<'inp, C>>;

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
    let identity = &mut self.cold.points.identity;
    let input = core::ptr::from_ref::<u8>(identity.get_or_insert_with(|| Box::new(0))).addr();
    SessionPointId {
      number: self.keep_place(None, Holder::Point),
      input,
      _source: PhantomData,
    }
  }

  /// Stays here. The point is gone, whatever becomes of a branch that was begun after it.
  ///
  /// # Panics
  ///
  /// When `point` is not the newest open point of this input. The point is then as open as before.
  pub fn commit_point(&mut self, point: SessionPointId<'inp>) {
    let place = self.place_of(point);
    let gone = mem::replace(&mut self.cold.points.kept[place].by, Holder::Nobody);
    self.forget_the_settled();
    self.close();
    drop(gone);
  }

  /// Goes back to the point, which is gone then.
  ///
  /// # Panics
  ///
  /// When `point` is not the newest open point of this input, or when a guard or an expression that
  /// was begun after it is not over. The point is then as open as before.
  pub fn rollback_point(&mut self, point: SessionPointId<'inp>) {
    let place = self.place_of(point);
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

  fn place_of(&self, point: SessionPointId<'inp>) -> usize {
    let points = &self.cold.points;
    let identity = points.identity.as_deref();
    assert!(
      identity.is_some_and(|identity| core::ptr::from_ref(identity).addr() == point.input),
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
        return place;
      }
      is_newest = false;
    }
    panic!("stale session point: it was settled, or went with an outer rollback");
  }

  // ── what is kept, whatever its kind ──

  /// Keeps this place, under a number of its own or under `number`.
  pub(super) fn keep_place(
    &mut self,
    number: Option<u64>,
    by: fn(Checkpoint<'inp, C>) -> Holder<'inp, C>,
  ) -> u64 {
    self.cold.points.kept.reserve(1);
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
      self.leave(to, Level::BY_HAND, false);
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
    let mut gone = Vec::new();
    for kept in self.cold.points.kept[place..].iter_mut().rev() {
      if matches!(kept.by, Holder::Save(_)) {
        gone.push(mem::replace(&mut kept.by, Holder::Nobody));
      }
    }
    self.forget_the_settled();
    self.close();
    drop(gone);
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
    kept.insert(place, over);
  }

  /// The levels of what was settled go, as far as nothing younger is open.
  fn forget_the_settled(&mut self) {
    let c = &mut self.cold;
    while let Some(last) = c.points.kept.last()
      && matches!(last.by, Holder::Nobody)
      && last.level == c.open
    {
      c.open = last.level.without(Level::BY_HAND);
      c.points.kept.pop();
    }
  }

  /// A guard is over, and the input stays: the points that were begun inside of it stay open, and
  /// close ranks.
  #[cold]
  #[inline(never)]
  pub(super) fn stay_with_points(&mut self, to: Checkpoint<'inp, C>) {
    let c = &mut self.cold;
    let inside = c.points.kept.partition_point(|kept| kept.level <= c.open);
    let inside = c.points.kept.split_off(inside);
    let (points, mut gone): (Vec<_>, Gone<'inp, C>) = inside
      .into_iter()
      .partition(|kept| matches!(kept.by, Holder::Point(_)));
    gone.reverse();
    for mut point in points {
      c.open = c.open.and(Level::BY_HAND);
      point.level = c.open;
      c.points.kept.push(point);
    }
    self.forget_the_settled();
    self.close();
    drop((gone, to));
  }

  /// A checkpoint is over, and the input goes back to it: what was begun after it goes.
  #[cold]
  #[inline(never)]
  pub(super) fn leave_with_points(&mut self, to: Checkpoint<'inp, C>, stays: bool) {
    let gone = self.take_younger(u64::MAX);
    self.go_back(to, stays);
    drop(gone);
  }

  /// Takes out what is younger than all that is open, and what has a number above `older`.
  pub(super) fn take_younger(&mut self, older: u64) -> Gone<'inp, C> {
    let c = &mut self.cold;
    let place = c
      .points
      .kept
      .partition_point(|kept| kept.level <= c.open && kept.number <= older);
    let mut gone = c.points.kept.split_off(place);
    if let Some(oldest) = gone.first()
      && c.open >= oldest.level
    {
      c.open = oldest.level.without(Level::BY_HAND);
    }
    gone.reverse();
    self.forget_the_settled();
    gone
  }
}
