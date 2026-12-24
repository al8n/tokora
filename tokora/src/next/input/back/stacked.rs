//! A branch with several places to come back to.

use std::vec::Vec;

use super::*;

/// Names one savepoint of one [`StackedTransaction`].
///
/// It is a small copy, tied to the borrow of its transaction, so it cannot be used behind the
/// transaction's end:
///
/// ```compile_fail
/// use tokora::next::{Context, Input};
///
/// fn too_late<'inp, C: Context<'inp>>(inp: &mut Input<'inp, C>) {
///   let savepoint = {
///     let mut first = inp.begin_stacked();
///     let savepoint = first.savepoint();
///     first.commit();
///     savepoint
///   };
///   let mut second = inp.begin_stacked(); // the input is still borrowed by `savepoint`
///   second.rollback_to(savepoint);
/// }
/// ```
///
/// nor in a transaction inside of its own:
///
/// ```compile_fail
/// use tokora::next::{Context, Input};
///
/// fn too_deep<'inp, C: Context<'inp>>(inp: &mut Input<'inp, C>) {
///   let mut outer = inp.begin_stacked();
///   let savepoint = outer.savepoint();
///   let mut inner = outer.begin_stacked();
///   inner.rollback_to(savepoint);
/// }
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SavepointId<'t> {
  number: u64,
  input: usize,
  _guard: PhantomData<fn(&'t ()) -> &'t ()>,
}

/// A branch of the parse with savepoints in it, as in SQL.
///
/// | here | SQL | what it does |
/// |---|---|---|
/// | [`savepoint`](Self::savepoint) | `SAVEPOINT` | marks this place and names it |
/// | [`rollback_to`](Self::rollback_to) | `ROLLBACK TO` | goes back there; the savepoint stays, newer ones go |
/// | [`release`](Self::release) | `RELEASE SAVEPOINT` | stays here; the savepoint and newer ones go |
/// | [`commit`](Self::commit) | `COMMIT` | stays here; the branch ends |
/// | [`rollback`](Self::rollback) | `ROLLBACK` | goes back to where the branch began, and ends it |
///
/// It is for a parser that keeps several places alive at once, such as one that tries a few stages
/// and goes on behind the best. For one place there is [`Transaction`].
#[must_use = "a transaction that is dropped at once goes back at once"]
pub struct StackedTransaction<'t, 'inp, C: Context<'inp>, P: DropPolicy = Rollback> {
  // Dropped before the guard: the newest mark goes first.
  saves: Vec<(u64, Checkpoint<'inp, C>)>,
  guard: Transaction<'t, 'inp, C, P>,
}

/// # Going back: several places at once
impl<'inp, C: Context<'inp>> Input<'inp, C> {
  /// Begins a branch that can have savepoints. Dropped, it goes back to where it began.
  #[inline]
  pub fn begin_stacked(&mut self) -> StackedTransaction<'_, 'inp, C> {
    self.begin_stacked_with()
  }

  /// Begins a branch that can have savepoints. `P` says what a drop does: [`Rollback`] or
  /// [`Commit`].
  #[inline]
  pub fn begin_stacked_with<P: DropPolicy>(&mut self) -> StackedTransaction<'_, 'inp, C, P> {
    StackedTransaction {
      saves: Vec::new(),
      guard: self.begin_with(),
    }
  }
}

impl<'t, 'inp, C: Context<'inp>, P: DropPolicy> StackedTransaction<'t, 'inp, C, P> {
  /// Marks this place.
  #[inline]
  pub fn savepoint(&mut self) -> SavepointId<'t> {
    self.saves.reserve(1);
    let number = self.guard.cold.points.number();
    let to = self.guard.input.save();
    self.saves.push((number, to));
    SavepointId {
      number,
      input: self.input(),
      _guard: PhantomData,
    }
  }

  /// Goes back to `savepoint`, which stays. Newer ones go.
  ///
  /// # Panics
  ///
  /// When the savepoint is another input's, or is gone.
  pub fn rollback_to(&mut self, savepoint: SavepointId<'t>) {
    let (number, to) = self.pop_to(savepoint);
    self.guard.input.restore(to);
    let to = self.guard.input.save();
    self.saves.push((number, to));
  }

  /// Stays here. `savepoint` and newer ones go.
  ///
  /// # Panics
  ///
  /// As [`rollback_to`](Self::rollback_to).
  pub fn release(&mut self, savepoint: SavepointId<'t>) {
    let (_, to) = self.pop_to(savepoint);
    self.guard.input.commit(to);
  }

  fn pop_to(&mut self, savepoint: SavepointId<'t>) -> (u64, Checkpoint<'inp, C>) {
    assert!(
      savepoint.input == self.input(),
      "stacked transaction: savepoint belongs to a different transaction"
    );
    let place = self
      .saves
      .iter()
      .position(|(number, _)| *number == savepoint.number);
    let Some(place) = place else {
      panic!("stacked transaction: savepoint is stale: it was released, or an older one went back");
    };
    while self.saves.len() > place + 1 {
      drop(self.saves.pop());
    }
    self.saves.pop().expect("the savepoint was just found")
  }

  /// Two inputs that are alive at once stand at two addresses, and neither moves while it is
  /// borrowed.
  #[inline]
  fn input(&self) -> usize {
    core::ptr::from_ref(&*self.guard.input).cast::<u8>().addr()
  }

  /// Keeps the branch. All savepoints go.
  #[inline]
  pub fn commit(self) {
    let Self { saves, guard } = self;
    forget_newest_first(saves);
    guard.commit();
  }

  /// Goes back to where the branch began. All savepoints go, and points that were begun in the
  /// branch and are still open.
  #[inline]
  pub fn rollback(self) {
    let Self { saves, guard } = self;
    forget_newest_first(saves);
    guard.rollback();
  }
}

fn forget_newest_first<T>(mut saves: Vec<T>) {
  while let Some(save) = saves.pop() {
    drop(save);
  }
}

impl<'inp, C: Context<'inp>, P: DropPolicy> Deref for StackedTransaction<'_, 'inp, C, P> {
  type Target = Input<'inp, C>;

  #[inline(always)]
  fn deref(&self) -> &Self::Target {
    &self.guard
  }
}

impl<'inp, C: Context<'inp>, P: DropPolicy> DerefMut for StackedTransaction<'_, 'inp, C, P> {
  #[inline(always)]
  fn deref_mut(&mut self) -> &mut Self::Target {
    &mut self.guard
  }
}

impl<'inp, C: Context<'inp>, P: DropPolicy> fmt::Debug for StackedTransaction<'_, 'inp, C, P> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("StackedTransaction")
      .field("savepoints", &self.saves.len())
      .field("guard", &self.guard)
      .finish()
  }
}
