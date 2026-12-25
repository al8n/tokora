//! Going back.

use core::{
  marker::PhantomData,
  ops::{Deref, DerefMut},
};

use super::*;
use crate::parse::ParseAttempt;

mod level;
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

pub(super) use level::Level;
#[cfg(any(feature = "std", feature = "alloc"))]
pub(super) use points::Points;

/// A place to come back to: a value, with the head in it.
///
/// It is settled with [`Input::restore`] or [`Input::commit`]. To go back to one settles those that
/// were made after it, and the end of an attempt those that were made in it. One that nobody settles
/// costs time and memory: the input goes on keeping what it lexes.
///
/// For the input a checkpoint is harmless in any order: a place is always a place. What an emitter
/// makes of a mark that comes back late is the emitter's to say.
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
  /// What was open with this one.
  open: Level,
  mark: Mark<'inp, C>,
}

impl<'inp, C: Context<'inp>> Checkpoint<'inp, C> {
  /// The input's [`offset`](Input::offset) when the checkpoint was made: the end of the last token
  /// taken.
  #[inline]
  pub const fn offset(&self) -> &Offset<'inp, C> {
    &self.taken
  }

  /// The input's [`state`](Input::state) when the checkpoint was made.
  #[inline]
  pub const fn state(&self) -> &State<'inp, C> {
    match self.head {
      Head::Token(_) | Head::End => &self.before.1,
      Head::Unread | Head::Broken => &self.state,
    }
  }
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

impl<'inp, C: Context<'inp>> Cold<'inp, C> {
  /// What was begun as `one` at `level` is over, and all that was begun after it. It was over before
  /// if something older was settled meanwhile.
  #[inline(always)]
  fn settle(&mut self, level: Level, one: Level) {
    if self.open >= level {
      self.open = level.without(one);
    }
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
    self.save_as(Level::BY_HAND)
  }

  #[inline(always)]
  fn save_as(&mut self, one: Level) -> Checkpoint<'inp, C> {
    self.cool();
    self.cold.open = self.cold.open.and(one);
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

  /// The stop that was met, if there was one.
  #[cold]
  pub(super) fn stopped(&self) -> Option<Halt<Offset<'inp, C>>> {
    let told = self.cold.failure.as_ref().and_then(Failure::halt);
    told.or(self.cold.stop.as_ref()).cloned()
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

  /// The checkpoint is over, with all that was begun after it, and the input stays here.
  #[inline(always)]
  fn stay(&mut self, to: Checkpoint<'inp, C>, one: Level) {
    self.cold.settle(to.open, one);
    #[cfg(any(feature = "std", feature = "alloc"))]
    if self.cold.points.are_met(self.cold.open) {
      return self.stay_with_points(to);
    }
    self.close();
    drop(to);
  }

  /// The last checkpoint is gone: what lies behind the head goes, and with nothing before it the
  /// next read is hot.
  #[inline]
  fn close(&mut self) {
    let c = &mut self.cold;
    if c.open == Level::NONE {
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
  /// not hold them. The emitter forgets what it was told since then. A stop that was met since then
  /// is taken back too.
  #[inline]
  pub fn restore(&mut self, to: Checkpoint<'inp, C>) {
    self.leave(to, Level::BY_HAND, false);
  }

  /// The checkpoint is over, with all that was begun after it, and the input goes back to it. With
  /// `stays`, a stop that was met since then is still one: the next read gives it.
  #[inline]
  fn leave(&mut self, to: Checkpoint<'inp, C>, one: Level, stays: bool) {
    self.cold.settle(to.open, one);
    #[cfg(any(feature = "std", feature = "alloc"))]
    if self.cold.points.are_met(self.cold.open) {
      return self.leave_with_points(to, stays);
    }
    self.go_back(to, stays);
  }

  /// The input is whole again before any code of the user's runs: the place is installed from the
  /// checkpoint, then the emitter goes back, and what the input let go of is dropped last.
  #[inline]
  fn go_back(&mut self, to: Checkpoint<'inp, C>, stays: bool) {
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
      self.go_back_far(to, stays);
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
  fn go_back_far(&mut self, mut to: Checkpoint<'inp, C>, stays: bool) {
    let stop = if stays { self.stopped() } else { None };
    let c = &mut self.cold;
    if c.is_final && to.halt.as_ref().is_some_and(Halt::is_incomplete) {
      // The rest of the source came in the meantime.
      (to.halt, to.head) = (None, Head::Unread);
    }
    let last = mem::replace(&mut c.next, to.number);
    let same = mem::replace(&mut c.branch, to.branch) == to.branch;
    let mut aside = self.aside.take();
    let failure = mem::replace(&mut c.failure, to.halt.take().map(Failure::Halt));
    let untold = c.stop.take();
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
    self.install(to, (aside, failure, untold, window));
    if let Some(stop) = stop {
      self.stop_with(stop);
    }
  }
}

/// Where something began that has to end whole, or not to have been.
#[cfg(feature = "pratt")]
struct Began<'inp, C: Context<'inp>> {
  at: Offset<'inp, C>,
  state: State<'inp, C>,
  taken: Offset<'inp, C>,
  empties: Empties,
  halt: Option<Halt<Offset<'inp, C>>>,
  open: Level,
  #[cfg(any(feature = "std", feature = "alloc"))]
  older: u64,
  mark: Mark<'inp, C>,
}

/// # Going back: out of a panic
#[cfg(feature = "pratt")]
impl<'inp, C: Context<'inp>> Input<'inp, C> {
  /// Runs `f`. If a panic ends it, the input goes back to where `f` began.
  ///
  /// No checkpoint is open meanwhile, so nothing is kept of what is read: it is lexed again then, and
  /// paid for again. In `f`, nobody goes back to a point that was begun before it.
  #[inline]
  pub(in crate::next) fn whole<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
    struct Whole<'a, 'inp, C: Context<'inp>> {
      input: &'a mut Input<'inp, C>,
      began: Option<Began<'inp, C>>,
    }
    impl<'inp, C: Context<'inp>> Drop for Whole<'_, 'inp, C> {
      #[inline]
      fn drop(&mut self) {
        if let Some(began) = self.began.take() {
          self.input.abandon(began);
        }
      }
    }
    let empties = self.cold.empties;
    let (at, state, empties) = match self.head {
      Head::Token(_) | Head::End => {
        let (at, state) = &self.before;
        (at.clone(), state.clone(), empties.without_one())
      }
      Head::Unread | Head::Broken => (self.end.clone(), self.state.clone(), empties),
    };
    let halt = if self.head == Head::Broken {
      self.stopped()
    } else {
      None
    };
    let began = Began {
      at,
      state,
      taken: self.taken.clone(),
      empties,
      halt,
      open: self.cold.open,
      mark: self.emitter.mark(),
      #[cfg(any(feature = "std", feature = "alloc"))]
      older: self.cold.points.close_older(),
    };
    let mut whole = Whole {
      input: self,
      began: Some(began),
    };
    let out = f(whole.input);
    if let Some(began) = whole.began.take() {
      #[cfg(any(feature = "std", feature = "alloc"))]
      {
        whole.input.cold.points.older = began.older;
      }
      drop(began);
    }
    out
  }

  /// Goes back out of a panic. The input is whole again before any code of the user's runs.
  #[cold]
  #[inline(never)]
  fn abandon(&mut self, began: Began<'inp, C>) {
    let is_final = self.cold.is_final;
    let stop = self.stopped().or(began.halt);
    let stop = stop.filter(|stop| !(is_final && stop.is_incomplete()));
    self.cool();
    self.cold.open = self.cold.open.min(began.open);
    #[cfg(any(feature = "std", feature = "alloc"))]
    let points = {
      let older = mem::replace(&mut self.cold.points.older, began.older);
      self.take_younger(older)
    };
    let aside = self.aside.take();
    let c = &mut self.cold;
    // What was read has no numbers that a place could be found by.
    c.branches += 1;
    c.branch = c.branches;
    c.first = c.next;
    c.empties = began.empties;
    c.lost = false;
    let gone = (
      mem::take(&mut c.window),
      c.failure.take(),
      c.stop.take(),
      mem::replace(&mut self.state, began.state),
      aside,
    );
    self.head = Head::Unread;
    (self.end, self.taken) = (began.at, began.taken);
    if let Some(stop) = stop {
      self.halt(stop);
    }
    self.heat();
    self.emitter.rewind(&self.taken, began.mark);
    drop(gone);
    #[cfg(any(feature = "std", feature = "alloc"))]
    drop(points);
  }
}

/// # Going back: attempts and guards
impl<'inp, C: Context<'inp>> Input<'inp, C> {
  /// Keeps what `f` did if it gives `Some`, and goes back if not.
  ///
  /// `None` says "not this one", and a [stop](Halt) says nothing of the kind: if `f` met one, the
  /// input goes back, and the next read gives the stop.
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

  /// Runs `f` and goes back, whatever it gives. A [stop](Halt) that `f` met stays, and the next read
  /// gives it.
  ///
  /// The memory is set aside for it, so `f` scans for itself what lies ahead, and the parse finds
  /// the input as it left it: see [`look_ahead_spent`](Self::look_ahead_spent). A look that only
  /// needs kinds is [`ahead`](Self::ahead), which keeps what it scans.
  #[inline]
  pub fn look_ahead<F, R>(&mut self, f: F) -> R
  where
    F: FnOnce(&mut Self) -> R,
  {
    let kept = self.spent().saturating_sub(self.look_ahead_spent());
    let before = (self.cold.looking == 0).then(|| self.before_a_look());
    self.cold.looking += 1;
    let looking = Looking { input: self, kept };
    let out = f(&mut looking.input.begin());
    drop(looking);
    if let Some(before) = before {
      self.after_the_looks(before);
    }
    out
  }

  /// Sets aside, before the outermost look-ahead, what the parse has of the input ahead.
  fn before_a_look(&mut self) -> Before<'inp, C> {
    let c = &mut self.cold;
    let before = Before {
      window: mem::take(&mut c.window),
      first: c.first,
      next: c.next,
      empties: c.empties,
      hot: self.fuel != 0,
      read: matches!(self.head, Head::Token(_) | Head::End),
      aside: self.aside.clone(),
      lost: c.lost,
    };
    c.first = c.next;
    before
  }

  /// The outermost look-ahead has ended, and the input has gone back. What the look scanned goes,
  /// and the parse has what it had.
  #[cold]
  #[inline(never)]
  fn after_the_looks(&mut self, before: Before<'inp, C>) {
    // The way back may leave at the head what only the look has read.
    if !before.read && matches!(self.head, Head::Token(_) | Head::End) {
      self.aside.clear();
      self.unread();
    }
    let c = &mut self.cold;
    let looked = mem::replace(&mut c.window, before.window);
    c.first = before.first;
    if self.head == Head::Broken {
      // A stop that the look met stays. Then the head is given back, and is the next to be read.
      c.next = before.next - u64::from(before.read);
    } else {
      c.next = before.next;
      c.empties = before.empties;
      // What lay aside, and whether it was given away: a look takes nothing from the parse.
      self.aside = before.aside;
      c.lost = before.lost;
    }
    // The next read is as hot as it would have been.
    if before.hot {
      self.heat();
    } else {
      self.cool();
    }
    // Last: a token's `Drop` is the user's.
    drop(looked);
  }

  /// Begins a branch that is settled later. Dropped, it goes back.
  #[inline]
  pub fn begin(&mut self) -> Transaction<'_, 'inp, C> {
    self.begin_with()
  }

  /// Begins a branch that is settled later. `P` says what a drop does: [`Rollback`] or [`Commit`].
  #[inline]
  pub fn begin_with<P: DropPolicy>(&mut self) -> Transaction<'_, 'inp, C, P> {
    let to = self.save_as(Level::GUARD);
    Transaction {
      input: self,
      to: Some(to),
      policy: PhantomData,
    }
  }
}

/// What the parse has of the input ahead, while the outermost look-ahead runs: see
/// [`Input::after_the_looks`].
struct Before<'inp, C: Context<'inp>> {
  window: C::Memory,
  first: u64,
  next: u64,
  empties: Empties,
  /// Was the next read a hot one?
  hot: bool,
  /// Was the head read?
  read: bool,
  aside: Aside<Tok<'inp, C>, LexError<'inp, C>>,
  lost: bool,
}

/// A look-ahead that runs. Its end, also by a panic, counts what it spent as looked: see
/// [`Input::look_ahead_spent`].
struct Looking<'a, 'inp, C: Context<'inp>> {
  input: &'a mut Input<'inp, C>,
  /// What was spent outside every look-ahead when this one began.
  kept: usize,
}

impl<'inp, C: Context<'inp>> Drop for Looking<'_, 'inp, C> {
  #[inline]
  fn drop(&mut self) {
    self.input.cold.looking -= 1;
    // An assignment, so that a look-ahead inside this one is not counted twice.
    let looked = self.input.spent().saturating_sub(self.kept);
    self.input.cold.looked = self.input.cold.looked.max(looked);
  }
}

/// A branch of the parse, and the input while it lasts.
///
/// It is settled with [`commit`](Self::commit) or [`rollback`](Self::rollback). What a drop does is
/// `P`'s to say; without a word it goes back. A panic that passes through goes back with either.
///
/// A [stop](Halt) that was met in the branch outlives a drop: the next read gives it. Only
/// [`rollback`](Self::rollback) takes it back, for a parser that knows of it and goes on.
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
      self.input.stay(to, Level::GUARD);
    }
  }

  /// Goes back to where the branch began. Points that were begun in it and are still open go with
  /// it.
  #[inline]
  pub fn rollback(mut self) {
    if let Some(to) = self.to.take() {
      self.input.leave(to, Level::GUARD, false);
    }
  }

  /// [`rollback`](Self::rollback) for a combinator, which cannot know of a stop that somebody made
  /// nothing of: that stays.
  #[inline]
  pub(in crate::next) fn back_out(mut self) {
    if let Some(to) = self.to.take() {
      self.input.leave(to, Level::GUARD, true);
    }
  }
}

impl<'inp, C: Context<'inp>, P: DropPolicy> Drop for Transaction<'_, 'inp, C, P> {
  #[inline]
  fn drop(&mut self) {
    if let Some(to) = self.to.take() {
      if P::GOES_BACK || policy::unwinding() {
        self.input.leave(to, Level::GUARD, true);
      } else {
        self.input.stay(to, Level::GUARD);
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
