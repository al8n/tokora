//! Session points: places to come back to that are kept by the input, for a driver whose steps are
//! separate calls.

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

/// The open points of an input, oldest first.
pub(in crate::next::input) struct Points<'inp, C: Context<'inp>> {
  open: Vec<(u64, Checkpoint<'inp, C>)>,
  /// Numbers for points and savepoints. None comes twice.
  numbers: u64,
  /// So many of them are older than something that has to end whole, and is not over.
  pub(super) older: usize,
  /// Its address tells this input from any other, wherever the input is moved.
  identity: Option<Box<u8>>,
}

impl<'inp, C: Context<'inp>> Default for Points<'inp, C> {
  #[inline(always)]
  fn default() -> Self {
    Self {
      open: Vec::new(),
      numbers: 0,
      older: 0,
      identity: None,
    }
  }
}

impl<'inp, C: Context<'inp>> Points<'inp, C> {
  /// Something begins that has to end whole: no point that is open now is settled before that. Gives
  /// what is to be set again then.
  #[cfg(feature = "pratt")]
  #[inline(always)]
  pub(super) fn close_older(&mut self) -> usize {
    core::mem::replace(&mut self.older, self.open.len())
  }

  #[inline]
  pub(super) const fn number(&mut self) -> u64 {
    self.numbers += 1;
    self.numbers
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
    let points = &mut self.cold.points;
    points.open.reserve(1);
    let identity = points.identity.get_or_insert_with(|| Box::new(0));
    let input = core::ptr::from_ref::<u8>(identity).addr();
    let number = points.number();
    let to = self.save();
    self.cold.points.open.push((number, to));
    SessionPointId {
      number,
      input,
      _source: PhantomData,
    }
  }

  /// Stays here. The point is gone.
  ///
  /// # Panics
  ///
  /// When `point` is not the newest open point of this input, or something that was begun after it
  /// is still open. The point is then as open as before.
  pub fn commit_point(&mut self, point: SessionPointId<'inp>) {
    let to = self.take_point(point);
    self.commit(to);
  }

  /// Goes back to the point, which is gone then.
  ///
  /// # Panics
  ///
  /// As [`commit_point`](Self::commit_point).
  pub fn rollback_point(&mut self, point: SessionPointId<'inp>) {
    let to = self.take_point(point);
    self.restore(to);
  }

  /// How many points are open.
  #[inline]
  pub const fn points(&self) -> usize {
    self.cold.points.open.len()
  }

  fn take_point(&mut self, point: SessionPointId<'inp>) -> Checkpoint<'inp, C> {
    let level = self.cold.open;
    let points = &mut self.cold.points;
    let identity = points.identity.as_deref();
    assert!(
      identity.is_some_and(|identity| core::ptr::from_ref(identity).addr() == point.input),
      "foreign session point: it belongs to another input"
    );
    let is_open = points
      .open
      .iter()
      .any(|(number, _)| *number == point.number);
    assert!(
      is_open,
      "stale session point: it was settled, or went with an outer rollback"
    );
    let newest = points
      .open
      .last()
      .is_some_and(|(number, _)| *number == point.number);
    assert!(
      newest,
      "session point settled out of order: a newer one is open"
    );
    assert!(
      points.open.last().is_some_and(|(_, to)| to.open == level),
      "session point settled out of order: a guard or a checkpoint that was begun after it is open"
    );
    assert!(
      points.open.len() > points.older,
      "session point settled out of order: an expression that was begun after it is not over"
    );
    let (_, to) = points.open.pop().expect("the newest was just looked at");
    to
  }

  /// A checkpoint was committed: the points above it stay open, and close ranks.
  #[inline(always)]
  pub(super) fn points_stay(&mut self) {
    if !self.cold.points.open.is_empty() {
      self.points_close_ranks();
    }
  }

  #[cold]
  #[inline(never)]
  fn points_close_ranks(&mut self) {
    let c = &mut self.cold;
    let above = c.points.open.partition_point(|(_, to)| to.open <= c.open);
    for (_, to) in &mut c.points.open[above..] {
      c.open += 1;
      to.open = c.open;
    }
  }

  /// A checkpoint is restored: the points above it go. They are the caller's to drop, once the input
  /// is whole.
  #[inline(always)]
  pub(super) fn points_go(&mut self) -> Vec<(u64, Checkpoint<'inp, C>)> {
    if self.cold.points.open.is_empty() {
      return Vec::new();
    }
    self.points_above()
  }

  #[cold]
  #[inline(never)]
  fn points_above(&mut self) -> Vec<(u64, Checkpoint<'inp, C>)> {
    let c = &mut self.cold;
    let above = c.points.open.partition_point(|(_, to)| to.open <= c.open);
    c.points.open.split_off(above)
  }
}
