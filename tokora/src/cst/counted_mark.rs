//! Test support: a mark that says when it dies.
//!
//! `Verbose` cannot show a mark that was taken and never settled, since its mark is a number. The
//! marks here count themselves, and tell a mark that was rewound to from one that was dropped
//! with a kept branch.

use core::cell::Cell;
use std::rc::Rc;

#[derive(Debug, Default)]
struct Counts {
  live: Cell<usize>,
  kept: Cell<usize>,
}

/// The emitter's half: how many of its marks are alive, and how many died without a rewind.
#[derive(Debug, Default)]
pub(crate) struct MarkCount(Rc<Counts>);

#[allow(dead_code)]
impl MarkCount {
  /// A mark that holds `at`.
  pub(crate) fn mark<T>(&self, at: T) -> CountedMark<T> {
    self.mark_with(at, || {})
  }

  /// A mark that also calls `on_kept` when it dies without a rewind.
  pub(crate) fn mark_with<T>(&self, at: T, on_kept: fn()) -> CountedMark<T> {
    self.0.live.set(self.0.live.get() + 1);
    CountedMark {
      at,
      spent: false,
      on_kept,
      counts: Rc::clone(&self.0),
    }
  }

  pub(crate) fn live(&self) -> usize {
    self.0.live.get()
  }

  pub(crate) fn kept(&self) -> usize {
    self.0.kept.get()
  }
}

/// The mark.
#[derive(Debug)]
pub(crate) struct CountedMark<T> {
  at: T,
  spent: bool,
  on_kept: fn(),
  counts: Rc<Counts>,
}

#[allow(dead_code)]
impl<T: Copy> CountedMark<T> {
  /// Spends the mark in a rewind.
  pub(crate) fn spend(mut self) -> T {
    self.spent = true;
    self.at
  }
}

impl<T> Drop for CountedMark<T> {
  fn drop(&mut self) {
    self.counts.live.set(self.counts.live.get() - 1);
    if !self.spent {
      self.counts.kept.set(self.counts.kept.get() + 1);
      (self.on_kept)();
    }
  }
}
