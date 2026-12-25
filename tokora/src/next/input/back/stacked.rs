//! A branch with several places to come back to.

use super::{
  points::{Holder, NO_POINT},
  *,
};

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
      guard: self.begin_with(),
    }
  }
}

impl<'t, 'inp, C: Context<'inp>, P: DropPolicy> StackedTransaction<'t, 'inp, C, P> {
  /// Marks this place.
  ///
  /// If there is no memory for it, the parse stops with [`Halt::Memory`]. The savepoint names nothing
  /// then, and to go back to it or to release it does nothing.
  #[inline]
  pub fn savepoint(&mut self) -> SavepointId<'t> {
    SavepointId {
      number: self.guard.input.keep_place(None, Holder::Save),
      input: self.input(),
      _guard: PhantomData,
    }
  }

  /// Goes back to `savepoint`, which stays. Newer ones go, and points that were begun after it. A
  /// [stop](Halt) that was met since stays, unless [`lift_stop`](Input::lift_stop) comes first.
  ///
  /// # Panics
  ///
  /// When the savepoint is another input's, or is gone.
  pub fn rollback_to(&mut self, savepoint: SavepointId<'t>) {
    let Some(place) = self.place_of(savepoint) else {
      return;
    };
    let input = &mut *self.guard.input;
    // The stop is no part of the place, which may be gone back to again.
    let stop = input.stop_that_stays();
    input.lift_stop();
    input.go_back_to(place);
    // Its place is free again, so there is room.
    input.keep_place(Some(savepoint.number), Holder::Save);
    if let Some(stop) = stop
      && input.stopped().as_ref() != Some(&stop)
    {
      input.stop_again(stop);
    }
  }

  /// Stays here. `savepoint` and newer ones go.
  ///
  /// # Panics
  ///
  /// As [`rollback_to`](Self::rollback_to).
  pub fn release(&mut self, savepoint: SavepointId<'t>) {
    if let Some(place) = self.place_of(savepoint) {
      self.guard.input.release_from(place);
    }
  }

  /// Where the savepoint is kept. `None` if there was no memory for it.
  fn place_of(&self, savepoint: SavepointId<'t>) -> Option<usize> {
    assert!(
      savepoint.input == self.input(),
      "stacked transaction: savepoint belongs to a different transaction"
    );
    if savepoint.number == NO_POINT {
      return None;
    }
    let place = self.guard.input.place_of_save(savepoint.number);
    assert!(
      place.is_some(),
      "stacked transaction: savepoint is stale: it was released, or an older one went back"
    );
    place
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
    self.guard.commit();
  }

  /// Goes back to where the branch began. All savepoints go, and points that were begun in the
  /// branch and are still open. A stop stays: see [`Transaction::rollback`].
  #[inline]
  pub fn rollback(self) {
    self.guard.rollback();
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
      .field("guard", &self.guard)
      .finish()
  }
}
