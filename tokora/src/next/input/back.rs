use core::ops::{Deref, DerefMut};

use super::*;
use crate::parse::ParseAttempt;

/// A place to come back to: a value, with the head in it. The input knows of it only that one more
/// is open.
#[must_use = "a checkpoint is settled with `restore` or `commit`"]
pub struct Checkpoint<'inp, C: Context<'inp>> {
  head: Head<Kind<'inp, C>>,
  start: usize,
  end: usize,
  taken: usize,
  state: State<'inp, C>,
  before: (usize, State<'inp, C>),
  /// The head's scan left something aside.
  had_aside: bool,
  /// The parse was stopped already, and the emitter had heard of it.
  halt: Option<Halt>,
  /// The number of the next item, and the course of states that it belongs to.
  number: u64,
  branch: u64,
  empties: usize,
  /// How many checkpoints were open with this one. To settle one settles those above it.
  open: usize,
  mark: Mark<'inp, C>,
}

impl<'inp, C: Context<'inp>> Input<'inp, C> {
  /// Marks this place. Until it is settled the input keeps what it lexes.
  #[inline]
  pub fn save(&mut self) -> Checkpoint<'inp, C> {
    self.cool();
    let c = &mut self.cold;
    if c.open == 0 {
      c.base = self.end;
    }
    c.open += 1;
    Checkpoint {
      head: self.head,
      start: self.start,
      end: self.end,
      taken: self.taken,
      state: self.state.clone(),
      before: self.before.clone(),
      had_aside: !self.aside.is_empty() || self.cold.lost,
      halt: if self.head == Head::Broken { self.stopped() } else { None },
      number: self.cold.next,
      branch: self.cold.branch,
      empties: self.cold.empties,
      open: self.cold.open,
      mark: self.emitter.mark(),
    }
  }

  #[cold]
  fn stopped(&self) -> Option<Halt> {
    self.cold.failure.as_ref().and_then(Fail::halt)
  }

  /// Stays here. The checkpoint is spent.
  #[inline]
  pub fn commit(&mut self, checkpoint: Checkpoint<'inp, C>) {
    self.cold.open = self.cold.open.min(checkpoint.open).saturating_sub(1);
    self.close();
    drop(checkpoint);
  }

  /// The last checkpoint is gone: what lies behind the head goes, and with nothing before it the
  /// next read is hot.
  #[inline]
  fn close(&mut self) {
    let c = &mut self.cold;
    if c.open == 0 {
      // The hot path does not count its items. So a raw checkpoint that outlived the others must
      // not find its number again.
      c.branches += 1;
      c.branch = c.branches;
      if c.next.saturating_sub(c.first) as usize >= c.window.len() {
        c.window.truncate(0);
      }
      self.heat();
    }
  }

  /// Goes back to `to`.
  ///
  /// The input is whole again before any code of the user's runs: the place is installed from the
  /// checkpoint, then the emitter goes back, and what the input let go of is dropped last.
  #[inline]
  pub fn restore(&mut self, to: Checkpoint<'inp, C>) {
    let c = &mut self.cold;
    c.open = c.open.min(to.open).saturating_sub(1);
    if c.branch == to.branch && self.taken == to.taken {
      let looked = to.head == Head::Unread && c.next == to.number + 1 && matches!(self.head, Head::Token(_) | Head::End);
      if looked || c.next == to.number && self.head == to.head && self.head != Head::Broken {
        // Nothing was taken: at most the head was read, and it is the one.
        self.close();
        return self.emitter.rewind(to.mark);
      }
    }
    if c.branch == to.branch && c.first <= to.number && c.failure.is_none() && to.halt.is_none() {
      let last = mem::replace(&mut c.next, to.number);
      let aside = if last == to.number {
        // Nothing was read since: what lies aside, if anything, is the head's.
        None
      } else {
        let aside = self.aside.take();
        match last.checked_sub(1 + c.first).and_then(|i| c.window.get_mut(i as usize)) {
          Some(slot) if !aside.is_empty() => Some(mem::replace(&mut slot.aside, aside)),
          _ => Some(aside),
        }
      };
      self.install(to, aside);
    } else {
      self.restore_rare(to);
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
    let old = (mem::replace(&mut self.state, to.state), mem::replace(&mut self.before, to.before));
    self.close();
    self.emitter.rewind(to.mark);
    drop((old, gone));
  }

  /// Back over a change of the state, over the edge of the memory, or out of a failure.
  #[cold]
  #[inline(never)]
  fn restore_rare(&mut self, to: Checkpoint<'inp, C>) {
    let c = &mut self.cold;
    let last = mem::replace(&mut c.next, to.number);
    let same = mem::replace(&mut c.branch, to.branch) == to.branch;
    let mut aside = self.aside.take();
    let failure = mem::replace(&mut c.failure, to.halt.map(Fail::Halt));
    c.stop = None;
    let mut window = None;
    if same && last == to.number {
      self.aside = mem::replace(&mut aside, Aside::Empty);
    } else if same
      && !aside.is_empty()
      && let Some(slot) = last.checked_sub(1 + c.first).and_then(|i| c.window.get_mut(i as usize))
    {
      aside = mem::replace(&mut slot.aside, aside);
    }
    if !same || c.first > to.number {
      // Lexed again from the place.
      c.first = to.number;
      window = Some(mem::take(&mut c.window));
    }
    self.install(to, (aside, failure, window));
  }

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
  #[inline]
  pub fn attempt_parse<F, T, E>(&mut self, f: F) -> Result<ParseAttempt<T>, E>
  where
    F: FnOnce(&mut Self) -> Result<ParseAttempt<T>, E>,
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

  /// Begins a branch that is settled later: it goes back when it is dropped.
  #[inline]
  pub fn begin(&mut self) -> Transaction<'_, 'inp, C> {
    let to = self.save();
    Transaction { input: self, to: Some(to) }
  }
}

/// A branch of the parse. Dropped, it goes back, and so it does when a panic passes through.
#[must_use = "a transaction that is dropped goes back"]
pub struct Transaction<'t, 'inp, C: Context<'inp>> {
  input: &'t mut Input<'inp, C>,
  to: Option<Checkpoint<'inp, C>>,
}

impl<'inp, C: Context<'inp>> Transaction<'_, 'inp, C> {
  /// Keeps the branch.
  #[inline]
  pub fn commit(mut self) {
    if let Some(to) = self.to.take() {
      self.input.commit(to);
    }
  }
  /// Goes back.
  #[inline]
  pub fn rollback(self) {}
}
impl<'inp, C: Context<'inp>> Drop for Transaction<'_, 'inp, C> {
  #[inline]
  fn drop(&mut self) {
    if let Some(to) = self.to.take() {
      self.input.restore(to);
    }
  }
}
impl<'inp, C: Context<'inp>> Deref for Transaction<'_, 'inp, C> {
  type Target = Input<'inp, C>;
  #[inline(always)]
  fn deref(&self) -> &Self::Target {
    self.input
  }
}
impl<'inp, C: Context<'inp>> DerefMut for Transaction<'_, 'inp, C> {
  #[inline(always)]
  fn deref_mut(&mut self) -> &mut Self::Target {
    self.input
  }
}
