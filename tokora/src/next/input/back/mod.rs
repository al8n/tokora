//! Going back.

use core::{
  marker::PhantomData,
  ops::{Deref, DerefMut},
};

use super::*;
use crate::parse::ParseAttempt;

#[cfg(any(feature = "std", feature = "alloc"))]
mod points;
mod policy;
#[cfg(any(feature = "std", feature = "alloc"))]
mod stacked;

pub use policy::{Commit, DropPolicy, Rollback};

#[cfg(any(feature = "std", feature = "alloc"))]
pub use {
  points::SessionPointId,
  stacked::{SavepointId, StackedTransaction},
};

#[cfg(any(feature = "std", feature = "alloc"))]
pub(super) use points::Points;

/// A place to come back to: a value, with the head in it.
///
/// It is settled with [`Input::restore`] or [`Input::commit`]. To settle one settles those that were
/// made after it. For the input a checkpoint is harmless in any order: a place is always a place.
/// What an emitter makes of a mark that comes back late is the emitter's to say.
#[must_use = "a checkpoint is settled with `restore` or `commit`"]
pub struct Checkpoint<'inp, C: Context<'inp>> {
  head: Head<Kind<'inp, C>>,
  start: Offset<'inp, C>,
  end: Offset<'inp, C>,
  taken: Offset<'inp, C>,
  state: State<'inp, C>,
  before: (Offset<'inp, C>, State<'inp, C>),
  /// The head's scan left something aside.
  had_aside: bool,
  /// The parse was stopped already, and the emitter had heard of it.
  halt: Option<Halt<Offset<'inp, C>>>,
  /// The number of the next item, and the course of states that it belongs to.
  number: u64,
  branch: u64,
  empties: Empties,
  /// How many checkpoints were open with this one: its level.
  open: usize,
  mark: Mark<'inp, C>,
}

impl<'inp, C: Context<'inp>> fmt::Debug for Checkpoint<'inp, C> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Checkpoint")
      .field("head", &self.head)
      .field("taken", &self.taken)
      .field("level", &self.open)
      .finish_non_exhaustive()
  }
}

/// # Going back: checkpoints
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
    self.cool();
    self.cold.open += 1;
    Checkpoint {
      head: self.head,
      start: self.start.clone(),
      end: self.end.clone(),
      taken: self.taken.clone(),
      state: self.state.clone(),
      before: self.before.clone(),
      had_aside: !self.aside.is_empty() || self.cold.lost,
      halt: if self.head == Head::Broken {
        self.stopped()
      } else {
        None
      },
      number: self.cold.next,
      branch: self.cold.branch,
      empties: self.cold.empties,
      open: self.cold.open,
      mark: self.emitter.mark(),
    }
  }

  #[cold]
  fn stopped(&self) -> Option<Halt<Offset<'inp, C>>> {
    self.cold.failure.as_ref().and_then(Failure::halt).cloned()
  }

  /// Stays here. The checkpoint is spent.
  #[inline]
  pub fn commit(&mut self, checkpoint: Checkpoint<'inp, C>) {
    self.cold.open = self.cold.open.min(checkpoint.open).saturating_sub(1);
    #[cfg(any(feature = "std", feature = "alloc"))]
    self.points_stay();
    self.close();
    drop(checkpoint);
  }

  /// The last checkpoint is gone: what lies behind the head goes, and with nothing before it the
  /// next read is hot.
  #[inline]
  fn close(&mut self) {
    let c = &mut self.cold;
    if c.open == 0 {
      // The hot path does not count its items. So a checkpoint that outlived the others must not
      // find its number again.
      c.branches += 1;
      c.branch = c.branches;
      if c.next.saturating_sub(c.first) >= c.window.len() as u64 {
        c.window.truncate(0);
      }
      self.heat();
    }
  }

  /// Goes back to `to`.
  ///
  /// Items that were read since then come again, and are not paid for twice, unless the memory did
  /// not hold them. The emitter forgets what it was told since then.
  #[inline]
  pub fn restore(&mut self, to: Checkpoint<'inp, C>) {
    self.cold.open = self.cold.open.min(to.open).saturating_sub(1);
    #[cfg(any(feature = "std", feature = "alloc"))]
    let points = self.points_go();
    self.go_back(to);
    #[cfg(any(feature = "std", feature = "alloc"))]
    drop(points);
  }

  /// The input is whole again before any code of the user's runs: the place is installed from the
  /// checkpoint, then the emitter goes back, and what the input let go of is dropped last.
  #[inline]
  fn go_back(&mut self, to: Checkpoint<'inp, C>) {
    let c = &mut self.cold;
    if c.branch == to.branch && self.taken == to.taken {
      let read = matches!(self.head, Head::Token(_) | Head::End);
      let looked = read && to.head == Head::Unread && c.next == to.number + 1;
      if looked || c.next == to.number && self.head == to.head && self.head != Head::Broken {
        // Nothing was taken: at most the head was read, and it is the one.
        self.close();
        return self.emitter.rewind(&self.taken, to.mark);
      }
    }
    if c.branch == to.branch && c.first <= to.number && c.failure.is_none() && to.halt.is_none() {
      let last = mem::replace(&mut c.next, to.number);
      let aside = if last == to.number {
        // Nothing was read since: what lies aside, if anything, is the head's.
        None
      } else {
        let aside = self.aside.take();
        let place = last.checked_sub(1 + c.first);
        match place.and_then(|i| c.window.get_mut(i as usize)) {
          Some(slot) if !aside.is_empty() => Some(mem::replace(&mut slot.aside, aside)),
          _ => Some(aside),
        }
      };
      self.install(to, aside);
    } else {
      self.go_back_far(to);
    }
  }

  #[inline(always)]
  fn install<G>(&mut self, to: Checkpoint<'inp, C>, gone: G) {
    self.cold.lost = to.had_aside && self.aside.is_empty();
    self.cold.empties = to.empties;
    self.head = to.head;
    self.start = to.start;
    self.end = to.end;
    self.taken = to.taken;
    let state = mem::replace(&mut self.state, to.state);
    let before = mem::replace(&mut self.before, to.before);
    self.close();
    self.emitter.rewind(&self.taken, to.mark);
    drop((state, before, gone));
  }

  /// Back over a change of the state, over the edge of the memory, or out of a failure.
  #[cold]
  #[inline(never)]
  fn go_back_far(&mut self, mut to: Checkpoint<'inp, C>) {
    let c = &mut self.cold;
    if c.is_final && to.halt.as_ref().is_some_and(Halt::is_incomplete) {
      // The rest of the source came in the meantime.
      (to.halt, to.head) = (None, Head::Unread);
    }
    let last = mem::replace(&mut c.next, to.number);
    let same = mem::replace(&mut c.branch, to.branch) == to.branch;
    let mut aside = self.aside.take();
    let failure = mem::replace(&mut c.failure, to.halt.take().map(Failure::Halt));
    let stop = c.stop.take();
    let mut window = None;
    if same && last == to.number {
      self.aside = aside.take();
    } else if same && !aside.is_empty() {
      let place = last.checked_sub(1 + c.first);
      if let Some(slot) = place.and_then(|i| c.window.get_mut(i as usize)) {
        aside = mem::replace(&mut slot.aside, aside);
      }
    }
    if !same || c.first > to.number {
      // Lexed again from the place.
      c.first = to.number;
      window = Some(mem::take(&mut c.window));
    }
    self.install(to, (aside, failure, stop, window));
  }
}

/// # Going back: attempts and guards
impl<'inp, C: Context<'inp>> Input<'inp, C> {
  /// Keeps what `f` did if it gives `Some`, and goes back if not.
  #[inline]
  pub fn attempt<F, R>(&mut self, f: F) -> Option<R>
  where
    F: FnOnce(&mut Self) -> Option<R>,
  {
    let mut attempt = self.begin();
    let out = f(&mut attempt);
    if out.is_some() {
      attempt.commit();
    }
    out
  }

  /// Keeps what `f` did if it gives `Ok`, and goes back if not.
  #[inline]
  pub fn try_attempt<F, T, E>(&mut self, f: F) -> Result<T, E>
  where
    F: FnOnce(&mut Self) -> Result<T, E>,
  {
    let mut attempt = self.begin();
    let out = f(&mut attempt);
    if out.is_ok() {
      attempt.commit();
    }
    out
  }

  /// Keeps what `f` did if it accepts, and goes back if it declines or fails.
  ///
  /// It tells "not this one" from a failure: `?` in `f` lets an error and a stop through, where
  /// [`attempt`](Self::attempt) would make another alternative of them.
  #[inline]
  pub fn attempt_parse<F, T>(&mut self, f: F) -> PResult<'inp, ParseAttempt<T>, C>
  where
    F: FnOnce(&mut Self) -> PResult<'inp, ParseAttempt<T>, C>,
  {
    let mut attempt = self.begin();
    let out = f(&mut attempt);
    if matches!(out, Ok(ParseAttempt::Accept(_))) {
      attempt.commit();
    }
    out
  }

  /// Runs `f` and goes back, whatever it gives.
  #[inline]
  pub fn look_ahead<F, R>(&mut self, f: F) -> R
  where
    F: FnOnce(&mut Self) -> R,
  {
    f(&mut self.begin())
  }

  /// Begins a branch that is settled later. Dropped, it goes back.
  #[inline]
  pub fn begin(&mut self) -> Transaction<'_, 'inp, C> {
    self.begin_with()
  }

  /// Begins a branch that is settled later. `P` says what a drop does: [`Rollback`] or [`Commit`].
  #[inline]
  pub fn begin_with<P: DropPolicy>(&mut self) -> Transaction<'_, 'inp, C, P> {
    let to = self.save();
    Transaction {
      input: self,
      to: Some(to),
      policy: PhantomData,
    }
  }
}

/// A branch of the parse, and the input while it lasts.
///
/// It is settled with [`commit`](Self::commit) or [`rollback`](Self::rollback). What a drop does is
/// `P`'s to say; without a word it goes back. A panic that passes through goes back with either.
///
/// A branch inside of another one borrows it, so they settle from the inside out:
///
/// ```compile_fail
/// use tokora::next::{Context, Input};
///
/// fn wrong_order<'inp, C: Context<'inp>>(inp: &mut Input<'inp, C>) {
///   let mut outer = inp.begin();
///   let inner = outer.begin();
///   outer.rollback(); // `outer` is borrowed
///   inner.commit();
/// }
/// ```
#[must_use = "a transaction that is dropped at once goes back at once"]
pub struct Transaction<'t, 'inp, C: Context<'inp>, P: DropPolicy = Rollback> {
  input: &'t mut Input<'inp, C>,
  to: Option<Checkpoint<'inp, C>>,
  policy: PhantomData<P>,
}

impl<'inp, C: Context<'inp>, P: DropPolicy> Transaction<'_, 'inp, C, P> {
  /// Keeps the branch.
  #[inline]
  pub fn commit(mut self) {
    if let Some(to) = self.to.take() {
      self.input.commit(to);
    }
  }

  /// Goes back to where the branch began. Points that were begun in it and are still open go with
  /// it.
  #[inline]
  pub fn rollback(mut self) {
    if let Some(to) = self.to.take() {
      self.input.restore(to);
    }
  }
}

impl<'inp, C: Context<'inp>, P: DropPolicy> Drop for Transaction<'_, 'inp, C, P> {
  #[inline]
  fn drop(&mut self) {
    if let Some(to) = self.to.take() {
      if P::GOES_BACK || policy::unwinding() {
        self.input.restore(to);
      } else {
        self.input.commit(to);
      }
    }
  }
}

impl<'inp, C: Context<'inp>, P: DropPolicy> Deref for Transaction<'_, 'inp, C, P> {
  type Target = Input<'inp, C>;

  #[inline(always)]
  fn deref(&self) -> &Self::Target {
    self.input
  }
}

impl<'inp, C: Context<'inp>, P: DropPolicy> DerefMut for Transaction<'_, 'inp, C, P> {
  #[inline(always)]
  fn deref_mut(&mut self) -> &mut Self::Target {
    self.input
  }
}

impl<'inp, C: Context<'inp>, P: DropPolicy> fmt::Debug for Transaction<'_, 'inp, C, P> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Transaction")
      .field("input", &self.input)
      .field("to", &self.to)
      .finish()
  }
}
