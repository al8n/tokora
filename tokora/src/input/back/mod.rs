//! Going back.

use core::{
  marker::PhantomData,
  ops::{Deref, DerefMut},
};

use super::*;
use crate::parse::ParseAttempt;

mod hand;
#[cfg(any(feature = "std", feature = "alloc", feature = "unstable-raw", test))]
mod identity;
mod level;
#[cfg(any(feature = "std", feature = "alloc"))]
mod points;
mod policy;
#[cfg(any(feature = "unstable-raw", test))]
#[cfg_attr(docsrs, doc(cfg(feature = "unstable-raw")))]
mod raw;
#[cfg(any(feature = "std", feature = "alloc"))]
mod stacked;

pub use policy::{Commit, DropPolicy, Rollback};
#[cfg(any(feature = "unstable-raw", test))]
pub use raw::Checkpoint;

#[cfg(any(feature = "std", feature = "alloc"))]
pub use {
  points::SessionPointId,
  stacked::{SavepointId, StackedTransaction},
};

#[cfg(any(feature = "std", feature = "alloc"))]
pub(super) use points::Points;
pub(super) use {hand::Hand, level::Level};

/// What the input needs to stand again where it stood: a value, with the head in it.
struct Stand<'inp, C: Context<'inp>> {
  head: Head<Kind<'inp, C>>,
  start: Offset<'inp, C>,
  end: Offset<'inp, C>,
  last: Offset<'inp, C>,
  taken: Offset<'inp, C>,
  state: State<'inp, C>,
  before: (Offset<'inp, C>, State<'inp, C>),
  beside: Beside<'inp, C>,
  /// The number of the next item, and what it belongs to.
  number: u64,
  branch: u64,
  course: u64,
  empties: Empties,
  empties_before: Empties,
  empties_taken: u32,
  /// What was open with this one.
  open: Level,
  /// The newest checkpoint by hand that was open then.
  hand: Hand,
  mark: Mark<'inp, C>,
}

/// A stop, and which limit of the lexer's it is.
type Met<'inp, C> = (Halt<Offset<'inp, C>>, Option<Limit<'inp, C>>);

/// Is it the same stop, and at the same limit?
fn is_that<'inp, C: Context<'inp>>(
  stop: &Option<Halt<Offset<'inp, C>>>,
  limit: &Option<Limit<'inp, C>>,
  other: &Option<Halt<Offset<'inp, C>>>,
  met: &Option<Limit<'inp, C>>,
) -> bool {
  let course = |limit: &Option<Limit<'inp, C>>| limit.as_ref().map(|limit| limit.course);
  stop == other && (!matches!(stop, Some(Halt::Lexer { .. })) || course(limit) == course(met))
}

/// What goes with the head that a checkpoint has.
enum Beside<'inp, C: Context<'inp>> {
  Nothing,
  /// Its scan left something aside.
  Aside,
  /// It is broken by an error that nobody was handed. No checkpoint is made there.
  Error,
  /// It is broken: the parse was stopped already, and the emitter had heard of it, or has raised it.
  Stop {
    halt: Halt<Offset<'inp, C>>,
    is_raised: bool,
  },
  /// The same at a limit of the lexer's.
  Limit(Limit<'inp, C>),
}

impl<'inp, C: Context<'inp>> Beside<'inp, C> {
  #[inline(always)]
  const fn is_a_stop(&self) -> bool {
    matches!(self, Self::Stop { .. } | Self::Limit(_))
  }

  /// The stop, which limit it was at, and whether the emitter has raised it.
  #[allow(clippy::type_complexity)]
  fn into_stop(self) -> (Option<Halt<Offset<'inp, C>>>, Option<Limit<'inp, C>>, bool) {
    match self {
      Self::Stop { halt, is_raised } => (Some(halt), None, is_raised),
      Self::Limit(limit) => {
        let at = limit.start.clone();
        (Some(Halt::Lexer { at }), Some(limit), false)
      }
      Self::Nothing | Self::Aside | Self::Error => (None, None, false),
    }
  }
}

impl<'inp, C: Context<'inp>> fmt::Debug for Stand<'inp, C> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Stand")
      .field("head", &self.head)
      .field("taken", &self.taken)
      .field("level", &self.open)
      .finish_non_exhaustive()
  }
}

impl<'inp, C: Context<'inp>> Cold<'inp, C> {
  /// What was begun as `one` at `level` is over, and all that was begun after it. `false`: it was over
  /// before, since something older was settled meanwhile.
  #[inline(always)]
  fn settle(&mut self, level: Level, one: Level) -> bool {
    let is_open = self.open >= level;
    if is_open {
      self.open = level.without(one);
    }
    is_open
  }
}

impl<'inp, C: Context<'inp>> Input<'inp, C> {
  /// Marks this place. While one is marked the input keeps what it lexes, as far as its memory goes,
  /// so that nothing is lexed twice.
  #[inline(always)]
  fn save_as(&mut self, one: Level) -> Stand<'inp, C> {
    trace!(self, "begin at {:?}", self.taken);
    let mark = self.emitter.mark();
    self.cool();
    let open = self.cold.open.and(one);
    let beside = if self.head == Head::Broken {
      self.broken()
    } else if !self.aside.is_empty() || self.cold.lost {
      Beside::Aside
    } else {
      Beside::Nothing
    };
    let stand = Stand {
      head: self.head,
      start: self.start.clone(),
      end: self.end.clone(),
      last: self.last.clone(),
      taken: self.taken.clone(),
      state: self.state.clone(),
      before: self.before.clone(),
      beside,
      number: self.cold.next,
      branch: self.cold.branch,
      course: self.cold.course,
      empties: self.cold.empties,
      empties_before: self.cold.empties_before,
      empties_taken: self.empties_taken(),
      open,
      hand: self.cold.hand,
      mark,
    };
    // Last: if the emitter or a clone panics, nothing has begun.
    self.cold.open = open;
    stand
  }

  /// The stop that was met, if there was one.
  #[cold]
  pub(super) fn stopped(&self) -> Option<Halt<Offset<'inp, C>>> {
    let told = self.cold.failure.as_ref().and_then(Failure::halt);
    told.or(self.cold.stop.as_ref()).cloned()
  }

  /// Is the parse stopped, and was it the emitter that raised the stop?
  #[inline]
  pub(crate) fn is_stopped_by_the_emitter(&self) -> bool {
    self.head == Head::Broken && self.cold.raised
  }

  /// The number of the limit of the lexer's that the parse is stopped at, if it is. One that is only met
  /// again has the same.
  #[inline(always)]
  pub(crate) fn which_limit(&self) -> Option<u64> {
    if self.head == Head::Broken {
      self.limit_of_a_stop()
    } else {
      None
    }
  }

  #[cold]
  fn limit_of_a_stop(&self) -> Option<u64> {
    let is_limit = matches!(self.stopped(), Some(Halt::Lexer { .. }));
    let c = &self.cold;
    is_limit.then(|| c.limit.as_ref().map_or(c.course, |limit| limit.course))
  }

  /// If the parse is stopped at a limit of the lexer's: what that says, as the first read there gave it. It
  /// is the error that the emitter makes of it, or the stop. The emitter does not get it again.
  #[cold]
  pub(crate) fn limit_met(&mut self) -> Option<FailureOf<'inp, C>> {
    self.which_limit()?;
    if let Some(Failure::Halt(_)) = &self.cold.failure
      && let Some(limit) = &mut self.cold.limit
      && limit.owed == Owed::Nothing
    {
      limit.owed = Owed::Answer;
    }
    Some(self.fail())
  }

  /// What goes with a broken head.
  #[cold]
  fn broken(&self) -> Beside<'inp, C> {
    let c = &self.cold;
    match (self.stopped(), &c.limit) {
      (Some(Halt::Lexer { .. }), Some(limit)) => {
        let mut limit = limit.clone();
        if let Some(Failure::Error(_)) = c.failure {
          // The error waits in front of the stop, and is wanted there again when it was handed out.
          limit.owed = Owed::Answer;
        }
        Beside::Limit(limit)
      }
      (Some(halt), _) => Beside::Stop {
        halt,
        is_raised: c.raised,
      },
      (None, _) => Beside::Error,
    }
  }

  /// The stop that a branch leaves when it goes back: whatever was met in it. One that the emitter
  /// raised goes back with what was told.
  fn stop_that_stays(&self) -> Option<Halt<Offset<'inp, C>>> {
    if self.cold.raised {
      None
    } else {
      self.stopped()
    }
  }

  /// The checkpoint is over, with all that was begun after it, and the input stays here.
  #[inline(always)]
  fn stay(&mut self, to: Stand<'inp, C>, one: Level) {
    trace!(self, "keep {:?}..{:?}", to.taken, self.taken);
    self.cold.settle(to.open, one);
    self.cold.hand = to.hand;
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
        c.unmet = NOBODY;
        c.window.truncate(0);
      } else {
        // What lies ahead stays, and has the room for itself.
        self.forget_behind();
      }
      self.heat();
    }
  }

  /// The checkpoint is over, with all that was begun after it, and the input goes back to it. A stop
  /// that was met since then is still one: the next read gives it.
  #[inline]
  fn leave(&mut self, to: Stand<'inp, C>, one: Level) {
    trace!(self, "back to {:?}", to.taken);
    if !self.cold.settle(to.open, one) {
      // Reads may be hot since then, and the place may have something that is rare.
      self.cool();
    }
    self.cold.hand = to.hand;
    #[cfg(any(feature = "std", feature = "alloc"))]
    if self.cold.points.are_met(self.cold.open) {
      return self.leave_with_points(to);
    }
    self.go_back(to);
  }

  /// The input is whole again before any code of the user's runs: the place is installed from the
  /// checkpoint, then the emitter goes back, and what the input let go of is dropped last.
  #[inline]
  fn go_back(&mut self, to: Stand<'inp, C>) {
    debug_assert!(
      !matches!(to.beside, Beside::Error),
      "an error waited at the head and nobody was handed it: it would be lost"
    );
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
    if c.branch == to.branch
      && c.first <= to.number
      && c.failure.is_none()
      && !to.beside.is_a_stop()
    {
      let last = mem::replace(&mut c.next, to.number);
      c.gone_back = c.gone_back.wrapping_add(last.wrapping_sub(to.number));
      // If nothing was read since, what lies aside is the head's.
      let gone = if last == to.number || self.aside.is_empty() {
        Aside::Empty
      } else {
        let aside = self.aside.take();
        self.cold.give_to(last, aside)
      };
      self.install(to, gone);
    } else {
      self.go_back_far(to);
    }
  }

  #[inline(always)]
  fn install<G>(&mut self, to: Stand<'inp, C>, gone: G) {
    self.cold.lost = matches!(to.beside, Beside::Aside) && self.aside.is_empty();
    self.cold.empties = to.empties;
    self.cold.empties_before = to.empties_before;
    // The last item that was read is the head, if that is there.
    self.cold.is_head_empty = matches!(to.head, Head::Token(_)) && to.empties != Empties::NONE;
    self.cold.empties_taken = to.empties_taken;
    self.head = to.head;
    self.start = to.start;
    self.end = to.end;
    self.last = to.last;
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
  fn go_back_far(&mut self, mut to: Stand<'inp, C>) {
    let stop = self.stop_that_stays();
    let c = &mut self.cold;
    let (mut halt, limit, is_raised) = if to.beside.is_a_stop() {
      mem::replace(&mut to.beside, Beside::Nothing).into_stop()
    } else {
      (None, None, false)
    };
    if c.is_final && halt.as_ref().is_some_and(Halt::is_incomplete) {
      // The rest of the source came in the meantime.
      (halt, to.head) = (None, Head::Unread);
    }
    let is_new = stop.is_some() && !is_that(&stop, &c.limit, &halt, &limit);
    let met = mem::replace(&mut c.limit, limit);
    let same = c.branch == to.branch;
    // The state that comes back may be another one, and gives another head at the same place.
    c.changes += u64::from(!same);
    match c.away {
      // Back before the change of the state: the window is as it was.
      Some(first) if to.branch == c.home && first <= to.number => {
        (c.first, c.away) = (first, None);
      }
      // Not yet.
      Some(_) if to.branch != c.home => {}
      _ if !same || c.first > to.number => {
        // Lexed again from the place. The items go before the numbers change: the `Drop` of a token may
        // panic, and what is left has to be in its place then.
        c.window.truncate(0);
        (c.first, c.away) = (to.number, None);
        c.unmet = if c.looking == 0 { NOBODY } else { to.number };
      }
      _ => {}
    }
    let last = mem::replace(&mut c.next, to.number);
    c.gone_back = c.gone_back.wrapping_add(last.wrapping_sub(to.number));
    (c.branch, c.course) = (to.branch, to.course);
    let mut aside = self.aside.take();
    let failure = mem::replace(&mut c.failure, halt.map(Failure::Halt));
    c.raised = is_raised;
    let untold = c.stop.take();
    if same && last == to.number {
      self.aside = aside.take();
    } else if same && !aside.is_empty() {
      aside = c.give_to(last, aside);
    }
    let stop = stop.filter(|_| is_new).map(|stop| (stop, met));
    self.stopped_as_before(stop, |input| {
      input.install(to, (aside, failure, untold));
    });
  }

  /// `f` goes back, and what stopped the input since then stops it there, too, also when the emitter
  /// panics on the way. Then the emitter is asked what it has still to be asked about the limit, or the
  /// next read does it: always while a panic unwinds, since a second one would end the program.
  fn stopped_as_before(&mut self, stop: Option<Met<'inp, C>>, f: impl FnOnce(&mut Self)) {
    struct Stopped<'a, 'inp, C: Context<'inp>>(&'a mut Input<'inp, C>, Option<Met<'inp, C>>);
    impl<'inp, C: Context<'inp>> Drop for Stopped<'_, 'inp, C> {
      fn drop(&mut self) {
        if let Some(stop) = self.1.take() {
          self.0.stop_again(stop);
        }
      }
    }
    let mut stopped = Stopped(self, stop);
    f(stopped.0);
    let stop = stopped.1.take();
    drop(stopped);
    if let Some(stop) = stop {
      self.stop_again(stop);
    }
    if !policy::unwinding() {
      self.ask_about_the_limit();
    }
  }

  /// The input went back, and stands at this stop again. The emitter has forgotten which limit it was. If
  /// it is that stop which the input has there, all is as it was.
  fn stop_again(&mut self, (stop, limit): Met<'inp, C>) {
    let stop = Some(stop);
    if !is_that(&stop, &limit, &self.stopped(), &self.cold.limit)
      && let Some(stop) = stop
    {
      self.stop_with(stop);
      self.cold.limit = limit;
      self.owe(Owed::Report);
    }
  }
}

/// Where something began that has to end whole, or not to have been.
struct Began<'inp, C: Context<'inp>> {
  at: Offset<'inp, C>,
  state: State<'inp, C>,
  last: Offset<'inp, C>,
  taken: Offset<'inp, C>,
  course: u64,
  empties: Empties,
  empties_taken: u32,
  beside: Beside<'inp, C>,
  open: Level,
  #[cfg(any(feature = "std", feature = "alloc"))]
  older: u64,
  hand: Hand,
  mark: Mark<'inp, C>,
}

/// # Going back: out of a panic
impl<'inp, C: Context<'inp>> Input<'inp, C> {
  /// Runs `f`. If a panic ends it, the input goes back to where `f` began.
  ///
  /// No checkpoint is open meanwhile, so nothing is kept of what is read: it is lexed again then, and
  /// paid for again. In `f`, nobody goes back to a point that was begun before it.
  #[inline]
  pub(crate) fn whole<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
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
        (at.clone(), state.clone(), self.cold.empties_before)
      }
      Head::Unread | Head::Broken => (self.end.clone(), self.state.clone(), empties),
    };
    let beside = if self.head == Head::Broken {
      self.broken()
    } else {
      Beside::Nothing
    };
    let began = Began {
      at,
      state,
      last: self.last.clone(),
      taken: self.taken.clone(),
      course: self.cold.course,
      empties,
      empties_taken: self.empties_taken(),
      beside,
      open: self.cold.open,
      mark: self.emitter.mark(),
      #[cfg(any(feature = "std", feature = "alloc"))]
      older: self.cold.points.close_older(),
      hand: mem::replace(&mut self.cold.hand, Hand::NONE),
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
      whole.input.cold.hand = began.hand;
      drop(began);
    }
    out
  }

  /// Goes back out of a panic. The input is whole again before any code of the user's runs. What the
  /// emitter has still to be asked about a limit is left to the next read.
  #[cold]
  #[inline(never)]
  fn abandon(&mut self, began: Began<'inp, C>) {
    let is_final = self.cold.is_final;
    let met = self.stop_that_stays();
    let (halt, limit, is_raised) = began.beside.into_stop();
    let is_new = met.is_some() && !is_that(&met, &self.cold.limit, &halt, &limit);
    let mut limits = (self.cold.limit.take(), limit);
    if !is_new {
      mem::swap(&mut limits.0, &mut limits.1);
    }
    let raised = met.is_none() && is_raised;
    let stop = met.or(halt);
    let stop = stop.filter(|stop| !(is_final && stop.is_incomplete()));
    self.cool();
    self.cold.open = self.cold.open.min(began.open);
    self.cold.hand = began.hand;
    #[cfg(any(feature = "std", feature = "alloc"))]
    let left = {
      let older = mem::replace(&mut self.cold.points.older, began.older);
      self.leave_younger(older)
    };
    let aside = self.aside.take();
    let c = &mut self.cold;
    // A panic is on its way, and a second one in the `Drop` of a token would end the program here as it
    // would later.
    c.window.truncate(0);
    // What was read has no numbers that a place could be found by, and the head may be another.
    c.changes += 1;
    c.branches += 1;
    c.branch = c.branches;
    c.course = began.course;
    c.first = c.next;
    c.unmet = if c.looking == 0 { NOBODY } else { c.next };
    (c.empties, c.empties_before) = (began.empties, began.empties);
    (c.empties_taken, c.is_head_empty) = (began.empties_taken, false);
    c.lost = false;
    let gone = (
      c.failure.take(),
      c.stop.take(),
      mem::replace(&mut self.state, began.state),
      aside,
    );
    self.head = Head::Unread;
    (self.end, self.last, self.taken) = (began.at, began.last, began.taken);
    if let Some(stop) = stop {
      self.halt(stop);
      self.cold.raised = raised;
      self.cold.limit = limits.0.take();
      if is_new {
        self.owe(Owed::Report);
      }
    }
    self.heat();
    self.emitter.rewind(&self.taken, began.mark);
    drop(gone);
    #[cfg(any(feature = "std", feature = "alloc"))]
    self.let_go(left);
  }
}

/// # Going back: attempts and guards
impl<'inp, C: Context<'inp>> Input<'inp, C> {
  /// Keeps what `f` did if it gives `Some`, and goes back if not.
  ///
  /// `None` says "not this one", and a [stop](Halt) says nothing of the kind: if `f` met one, the
  /// input goes back, and the next read gives the stop. One that the emitter raised goes back with what
  /// was told, and the parse goes on: see [`Transaction`].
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
  /// gives it, but for one that the emitter raised: see [`Transaction`].
  ///
  /// What `f` has lexed stays in the memory, and the parse finds it there: see
  /// [`look_ahead_spent`](Self::look_ahead_spent). A look that needs no more than kinds is
  /// [`ahead`](Self::ahead).
  #[inline]
  pub fn look_ahead<F, R>(&mut self, f: F) -> R
  where
    F: FnOnce(&mut Self) -> R,
  {
    let looking = Looking::begin(self);
    let mut branch = looking.input.begin();
    let out = f(&mut branch);
    branch.leave_the_head();
    drop(branch);
    drop(looking);
    out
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

/// A look-ahead that runs.
///
/// It reads copies: the window, and what lies aside in it, stay as the parse has left them, and what
/// the look-ahead scans itself is put behind. So what the parse finds and pays afterwards is what it
/// would have found and paid without. This is the judge: `oracle::tests::looks`.
struct Looking<'a, 'inp, C: Context<'inp>> {
  input: &'a mut Input<'inp, C>,
  /// What the parse had, if this is the outermost one.
  parse: Option<Had<'inp, C>>,
}

struct Had<'inp, C: Context<'inp>> {
  /// What it had spent.
  spent: usize,
  /// The number of the item behind its head: it has met all in front of that one.
  next: u64,
  /// The number of the first item that its window has, or will have.
  first: u64,
  /// Was the head read?
  read: bool,
  /// What the head left aside was given away.
  lost: bool,
  /// What the last item that was read left aside, unless its slot has it meanwhile.
  aside: AsideOf<'inp, C>,
  in_the_slot: bool,
}

impl<'a, 'inp, C: Context<'inp>> Looking<'a, 'inp, C> {
  fn begin(input: &'a mut Input<'inp, C>) -> Self {
    let parse = (input.cold.looking == 0).then(|| input.before_a_look());
    input.cold.looking += 1;
    Self { input, parse }
  }
}

impl<'inp, C: Context<'inp>> Drop for Looking<'_, 'inp, C> {
  fn drop(&mut self) {
    match self.parse.take() {
      Some(had) => self.input.after_the_looks(had),
      None => self.input.cold.looking -= 1,
    }
  }
}

impl<'inp, C: Context<'inp>> Input<'inp, C> {
  fn before_a_look(&mut self) -> Had<'inp, C> {
    let read = matches!(self.head, Head::Token(_) | Head::End);
    let mut had = Had {
      spent: self.spent() - self.cold.looked,
      next: self.cold.next,
      first: if self.cold.window.is_empty() {
        self.cold.next
      } else {
        self.cold.first
      },
      read,
      lost: self.cold.lost,
      aside: Aside::Empty,
      in_the_slot: false,
    };
    if !self.aside.is_empty() {
      // The look-ahead gets a copy of what the head left aside. If the head was taken, and nobody wanted
      // that, it is still there, and nothing for a look-ahead.
      let copy = if read {
        self.aside.clone()
      } else {
        Aside::Empty
      };
      let own = mem::replace(&mut self.aside, copy);
      match self.last_slot() {
        Some(slot) => {
          slot.aside = own;
          had.in_the_slot = true;
        }
        None => had.aside = own,
      }
    }
    let c = &mut self.cold;
    c.home = c.branch;
    if c.unmet == NOBODY {
      // What comes behind the window's last item.
      c.unmet = if c.window.is_empty() {
        c.next
      } else {
        c.first + c.window.len() as u64
      };
    }
    had
  }

  /// The head is given back, so that the parse comes to it in the window.
  fn leave_the_head(&mut self) {
    if matches!(self.head, Head::Token(_) | Head::End) {
      self.unread();
    }
  }

  /// The outermost look-ahead has ended, and the input has gone back.
  #[cold]
  #[inline(never)]
  fn after_the_looks(&mut self, had: Had<'inp, C>) {
    self.cool();
    if !had.read {
      // Out of a panic, what the look-ahead had read may still be there.
      self.leave_the_head();
    }
    self.cold.looking = 0;
    self.cold.looked = self.spent() - had.spent;
    if let Some(first) = self.cold.away.take() {
      self.cold.first = first;
    }
    let gone = if self.head == Head::Broken {
      // The parse is stopped, and its head was given back. What that left aside is in its slot, or it
      // is lexed again.
      had.aside
    } else {
      let own = match self.last_slot() {
        Some(slot) if had.in_the_slot => slot.aside.take(),
        _ => had.aside,
      };
      let had_aside = !own.is_empty() || had.in_the_slot;
      let gone = mem::replace(&mut self.aside, own);
      // Of a head that is not read nothing is lost: the next read may be hot.
      self.cold.lost = had.read && (had.lost || had_aside && self.aside.is_empty());
      gone
    };
    let c = &mut self.cold;
    c.unmet = c.unmet.max(had.next);
    c.unmet_goes_with_the_window();
    self.heat();
    drop(gone);
    // What the look-ahead lexed again in front of the parse's own window has no room there. If it stopped
    // the parse, the head was given back, and is to be found.
    self.forget_before(had.first.min(self.cold.next));
  }
}

/// A branch of the parse, and the input while it lasts.
///
/// It is settled with [`commit`](Self::commit) or [`rollback`](Self::rollback). What a drop does is
/// `P`'s to say; without a word it goes back. A panic that passes through goes back with either.
///
/// A [stop](Halt) that was met in the branch outlives it, however the branch goes back: the next read
/// gives it. A parser that knows of the stop, and goes on, lifts it first:
///
/// ```ignore
/// branch.lift_stop();
/// branch.rollback();
/// ```
///
/// One that the emitter raised goes back with what was told: the emitter raises it again when it is so
/// again.
///
/// A branch inside of another one borrows it, so they settle from the inside out:
///
/// ```compile_fail
/// use tokora::{Context, Input};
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
  to: Option<Stand<'inp, C>>,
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
  /// it, and a stop stays: see [above](Self).
  #[inline]
  pub fn rollback(mut self) {
    if let Some(to) = self.to.take() {
      self.input.leave(to, Level::GUARD);
    }
  }
}

impl<'inp, C: Context<'inp>, P: DropPolicy> Drop for Transaction<'_, 'inp, C, P> {
  #[inline]
  fn drop(&mut self) {
    if let Some(to) = self.to.take() {
      if P::GOES_BACK || policy::unwinding() {
        self.input.leave(to, Level::GUARD);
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
