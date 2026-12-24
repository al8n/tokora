//! The input: a head that is read in place, one place that lexes, and a window that exists only
//! while something may ask for an item again.
//!
//! # How it goes
//!
//! The head is a kind and two borders. A look compares it, a take moves two offsets, and
//! [`Input::read`] scans the next item when a look finds the head unread.
//!
//! `fuel` counts the scans that may run before the cold path is asked. It is the one test of the
//! hot path, and it stands for all that is rare: a spent budget, a lexer that does not advance, a
//! source that may go on, an open checkpoint, and items in the window. In each of these cases
//! `fuel` is zero and its rest is parked in `hold`; then every read passes [`Input::read_cold`],
//! which gives an item from the window if it is there, and scans and keeps it if not.
//!
//! A checkpoint holds the head by value. So an attempt that declines at the first token copies a
//! few words and touches no window.
//!
//! An item is named by its number in the window. An offset names nothing: two items may stand at
//! one place.

mod ahead;
mod back;
mod look;

use core::{fmt, mem};

pub use ahead::Ahead;
pub use back::{Checkpoint, Transaction};

use super::{
  context::{Context, Kind, LexError, Mark, Scratch, Sp, Src, State, Text, Tok},
  emitter::{Emitter, Problem},
  fail::{Fail, Halt, PResult},
  lexer::{Aside, Lexer, Scan, text},
  memory::{Memory, Slot, What},
};
use crate::{Source, span::Spanned};

/// What a parse may use, and whether its source is whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
  /// How many items may be scanned. `usize::MAX` is no limit.
  pub items: usize,
  /// How many levels [`Input::descend`] may open at once.
  pub levels: usize,
  /// `false` says that more text may come behind the source's end.
  pub is_final: bool,
}

impl Limits {
  /// No budget of items, the crate's default of levels, a whole source.
  pub const DEFAULT: Self =
    Self { items: usize::MAX, levels: crate::state::RecursionLimiter::PARSE_DEFAULT_DEPTH, is_final: true };
}

impl Default for Limits {
  #[inline]
  fn default() -> Self {
    Self::DEFAULT
  }
}

/// The front of the stream. What is no token is an item of the same slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Head<K> {
  Token(K),
  /// Not read yet: the next scan starts at `end`, in `state`.
  Unread,
  End,
  /// A failure waits in `Cold::failure`. Beside it, `end` and `state` are where a scan would
  /// start again.
  Broken,
}

/// The input of a parse: a source, a lexer's place in it, and an emitter.
pub struct Input<'inp, C: Context<'inp>> {
  src: &'inp Src<'inp, C>,
  head: Head<Kind<'inp, C>>,
  /// The borders of the head. The next scan starts at `end`.
  start: usize,
  end: usize,
  /// The end of the last token taken.
  taken: usize,
  /// Scans until the cold path has to be asked.
  fuel: usize,
  levels: usize,
  /// The lexer's state after the head.
  state: State<'inp, C>,
  /// Where the head was read from.
  before: (usize, State<'inp, C>),
  aside: Aside<Tok<'inp, C>, LexError<'inp, C>>,
  scratch: Scratch<'inp, C>,
  emitter: C::Emitter,
  cold: Cold<'inp, C>,
}

/// What the hot path does not touch.
struct Cold<'inp, C: Context<'inp>> {
  failure: Option<Fail<C::Error>>,
  /// The stop that stays once `failure`, the error that told of it, was handed out.
  stop: Option<Halt>,

  /// `fuel`, parked while every read has to pass the cold path.
  hold: usize,
  /// The part of the budget that is neither in `fuel` nor in `hold`. `usize::MAX` is no limit.
  left: usize,
  /// The scans before the present filling, and how large that was.
  spent: usize,
  fill: usize,
  /// How far the source was read for good when it was filled, and when the first of the open
  /// checkpoints was made.
  filled_at: usize,
  base: usize,
  /// The scans of the hot path since the last filling that found the source read further, and
  /// `fuel` as it was when the hot path took over.
  hot: usize,
  heated: usize,
  /// The one scan beyond the budget was made: it asks whether the source ends just there.
  probed: bool,
  is_final: bool,
  /// How many items in a row took nothing from the source: of those that the hot path did not read.
  empties: usize,

  /// How many checkpoints are open.
  open: usize,
  /// Items behind the head: read under an open checkpoint, or looked at from afar.
  window: C::Memory,
  /// The number of the window's first item, and of the next item to be read.
  first: u64,
  next: u64,
  /// Which course of states the numbers belong to: a change of the state begins a new one.
  branch: u64,
  branches: u64,
  /// The head left something aside, and that was given away before a rollback.
  lost: bool,
}

impl<'inp, C: Context<'inp>> Input<'inp, C> {
  /// An input over `src` in the lexer's first state, with [`Limits::DEFAULT`].
  #[inline]
  pub fn new(src: &'inp Src<'inp, C>, emitter: C::Emitter) -> Self
  where
    State<'inp, C>: Default,
  {
    Self::with(src, State::<'inp, C>::default(), emitter, Limits::DEFAULT)
  }

  /// An input over `src` that begins in `state` and stays within `limits`.
  #[inline]
  pub fn with(src: &'inp Src<'inp, C>, state: State<'inp, C>, mut emitter: C::Emitter, limits: Limits) -> Self {
    emitter.bind(src);
    let mut input = Self {
      src,
      head: Head::Unread,
      start: 0,
      end: 0,
      taken: 0,
      fuel: 0,
      levels: limits.levels,
      before: (0, state.clone()),
      state,
      aside: Aside::Empty,
      scratch: Scratch::<'inp, C>::default(),
      emitter,
      cold: Cold {
        failure: None,
        stop: None,
        hold: 0,
        left: limits.items,
        spent: 0,
        fill: 0,
        filled_at: 0,
        base: 0,
        hot: 0,
        heated: 0,
        probed: false,
        is_final: limits.is_final,
        empties: 0,
        open: 0,
        window: C::Memory::default(),
        first: 0,
        next: 0,
        branch: 0,
        branches: 0,
        lost: false,
      },
    };
    input.fill();
    input.heat();
    input
  }

  // ── reading: the one place that lexes, counts and stops ─────────────────────────────────────

  /// Reads the next item into the head.
  #[inline(never)]
  fn read(&mut self) {
    if self.fuel != 0 {
      self.fuel -= 1;
      let at = self.end;
      self.aside.clear();
      self.before = (at, self.state.clone());
      let scan = scan_or_undo::<C>(self.src, at, &mut self.state, &self.before.1, &mut self.aside, &mut self.scratch);
      if let Scan::Token { kind, start, end } = scan {
        self.start = start;
        self.end = end;
        self.head = Head::Token(kind);
        return;
      }
      self.settle(at, scan);
      if self.head != Head::Unread {
        return self.refund();
      }
    } else if self.read_kept() {
      return;
    }
    self.read_cold();
  }

  /// The usual read under an open checkpoint: a plain token, scanned and kept.
  #[inline(always)]
  fn read_kept(&mut self) -> bool {
    let c = &mut self.cold;
    let len = c.window.len();
    if len == 0 {
      c.first = c.next;
    }
    // Nothing to replay, and the last item left nothing aside that its slot wants back.
    let at_the_end = c.next.wrapping_sub(c.first) == len as u64;
    if c.open == 0 || c.hold == 0 || !c.is_final || !at_the_end || c.empties != 0 || !self.aside.is_empty() {
      return false;
    }
    c.hold -= 1;
    let at = self.end;
    self.before = (at, self.state.clone());
    let scan = scan_or_undo::<C>(self.src, at, &mut self.state, &self.before.1, &mut self.aside, &mut self.scratch);
    let (kind, start, end) = match scan {
      Scan::Token { kind, start, end } if end > at => (kind, start, end),
      _ => {
        self.settle(at, scan);
        self.refund();
        return self.head != Head::Unread;
      }
    };
    self.start = start;
    self.end = end;
    self.head = Head::Token(kind);
    let (state, had_aside) = (&self.state, !self.aside.is_empty());
    c_push(&mut self.cold, || Slot {
      what: What::Token(kind),
      start,
      end,
      state: state.clone(),
      had_aside,
      aside: Aside::Empty,
    });
    true
  }

  /// Everything rare about a read.
  #[cold]
  #[inline(never)]
  fn read_cold(&mut self) {
    self.cool();
    self.give_back();
    while self.head == Head::Unread {
      if self.cold.empties > self.still() {
        self.halt(Halt::Stuck { at: self.end });
        break;
      }
      if self.cold.open == 0 {
        self.forget_behind();
      }
      if self.replay() {
        continue;
      }
      if let Err(halt) = self.charge() {
        if !self.ends_here(halt) {
          self.halt(halt);
        }
        break;
      }
      let at = self.end;
      self.aside.clear();
      self.before = (at, self.state.clone());
      let scan = scan_or_undo::<C>(self.src, at, &mut self.state, &self.before.1, &mut self.aside, &mut self.scratch);
      self.settle(at, scan);
      self.refund();
    }
    self.heat();
  }

  /// Installs what a scan found, if it is not a plain token on the hot path.
  #[inline(never)]
  fn settle(&mut self, at: usize, scan: Scan<Kind<'inp, C>>) {
    let (what, start, end, reach) = match scan {
      Scan::Token { kind, start, end } => (What::Token(kind), start, end, end),
      Scan::Far { kind, start, end, read_to } => (What::Token(kind), start, end, read_to.max(end)),
      Scan::Error { start, end, read_to } => (What::Error, start, end, read_to.max(end)),
      Scan::End { at } => (What::End, at, at, usize::MAX),
      Scan::Halt { at: stop } => {
        // The place stays: the same scan stops again, whoever asks.
        (self.end, self.state) = self.before.clone();
        let halt = Halt::Lexer { at: stop };
        self.halt(halt);
        if let Aside::Error(error) = self.aside.take()
          && let Err(error) = self.report(error, stop, stop)
        {
          self.cold.stop = Some(halt);
          self.fail_with(Fail::Error(error));
        }
        return;
      }
    };
    if !self.cold.is_final && reach >= self.src.len() {
      // More text may change this item: it was not read, and what it left aside is nobody's.
      (self.end, self.state) = self.before.clone();
      self.halt(Halt::Incomplete { at });
      return self.aside.clear();
    }
    if end > at || what == What::End {
      self.cold.empties = 0;
    } else {
      self.cold.empties += 1;
    }
    let c = &mut self.cold;
    if c.open != 0 {
      if c.window.len() == 0 {
        c.first = c.next;
      }
      if (c.next - c.first) as usize == c.window.len() {
        let (state, had_aside) = (&self.state, !self.aside.is_empty());
        c.window.push(|| Slot { what, start, end, state: state.clone(), had_aside, aside: Aside::Empty });
      }
    }
    c.next += 1;
    c.lost = false;
    self.place(what, start, end);
  }

  /// The head is this item. An error is told, and the stream goes on behind it unless the emitter
  /// ends the parse.
  fn place(&mut self, what: What<Kind<'inp, C>>, start: usize, end: usize) {
    (self.start, self.end) = (start, end);
    match what {
      What::Token(kind) => self.head = Head::Token(kind),
      What::End => self.head = Head::End,
      What::Error => {
        if let Aside::Error(error) = self.aside.take()
          && let Err(error) = self.report(error, start, end)
        {
          return self.fail_with(Fail::Error(error));
        }
        self.emitter.refused(start..end);
      }
    }
  }

  fn report(&mut self, error: LexError<'inp, C>, start: usize, end: usize) -> Result<(), C::Error> {
    let span = <C::Lexer as Lexer<'inp>>::span(self.src, start, end);
    self.emitter.problem(span.clone(), Problem::Lexer(Spanned::new(span, error)))
  }

  fn halt(&mut self, halt: Halt) {
    self.fail_with(Fail::Halt(halt));
  }

  fn fail_with(&mut self, failure: Fail<C::Error>) {
    self.head = Head::Broken;
    self.cold.failure = Some(failure);
  }

  // ── the budget ──────────────────────────────────────────────────────────────────────────────

  /// Fills `hold` from the budget: with as much as the rest of the source can use. A lexer that
  /// advances needs no more. When it runs dry with budget left, `charge` asks why.
  #[inline]
  fn fill(&mut self) {
    let rest = self.src.len().saturating_sub(self.end);
    let c = &mut self.cold;
    c.spent += c.fill;
    c.fill = c.left.min(rest.saturating_mul(2).saturating_add(64));
    if c.left != usize::MAX {
      c.left -= c.fill;
    }
    c.filled_at = if c.open == 0 { self.end } else { c.base };
    c.hold = c.fill;
  }

  /// Every read passes the cold path from here on.
  #[inline(always)]
  fn cool(&mut self) {
    let fuel = mem::take(&mut self.fuel);
    let c = &mut self.cold;
    c.hot += mem::take(&mut c.heated) - fuel;
    c.hold += fuel;
  }

  /// Nothing is rare any more: the next read is hot. Behind an empty item it is not, so that they
  /// are counted one by one, and a lexer that stands still is stopped at one place each time.
  #[inline(always)]
  fn heat(&mut self) {
    let c = &mut self.cold;
    if c.open == 0 && c.is_final && c.empties == 0 && c.window.len() == 0 {
      self.fuel += mem::take(&mut c.hold);
      c.heated = self.fuel;
    }
  }

  /// How many items may stand at one place: one for each byte that may have opened a level, and some.
  #[inline]
  fn still(&self) -> usize {
    self.src.len() + 64
  }

  /// Pays for one scan on the cold path.
  fn charge(&mut self) -> Result<(), Halt> {
    self.cool();
    if self.cold.hold == 0 {
      let at = self.end;
      if self.cold.left == 0 {
        return Err(Halt::Budget { at });
      }
      if at > self.cold.filled_at {
        self.cold.hot = 0;
      } else if self.cold.hot > self.still() {
        return Err(Halt::Stuck { at });
      }
      self.fill();
    }
    self.cold.hold -= 1;
    Ok(())
  }

  /// A spent budget at the very end of the source is no stop. One scan may ask, once a parse.
  fn ends_here(&mut self, halt: Halt) -> bool {
    if !matches!(halt, Halt::Budget { .. }) || !self.cold.is_final || mem::replace(&mut self.cold.probed, true) {
      return false;
    }
    let at = self.end;
    self.aside.clear();
    self.before = (at, self.state.clone());
    let scan = scan_or_undo::<C>(self.src, at, &mut self.state, &self.before.1, &mut self.aside, &mut self.scratch);
    let ends = matches!(scan, Scan::End { .. });
    if ends {
      self.cold.probed = false;
      self.settle(at, scan);
    } else {
      self.state = self.before.1.clone();
      self.aside.clear();
    }
    ends
  }

  /// The end is no item: finding it costs nothing.
  fn refund(&mut self) {
    if self.head != Head::End {
      return;
    }
    self.cold.hold += 1;
  }

  /// How many items were scanned. A rollback gives none back, and a replay counts for nothing.
  #[inline]
  pub fn spent(&self) -> usize {
    self.cold.spent + (self.cold.fill - self.fuel - self.cold.hold)
  }

  // ── the window ──────────────────────────────────────────────────────────────────────────────

  /// Nobody can go back any more: what lies before the next item goes.
  #[inline(always)]
  fn forget_behind(&mut self) {
    let c = &mut self.cold;
    while c.first < c.next && c.window.len() != 0 {
      // The number first: a token whose `Drop` panics leaves a window that is right.
      c.first += 1;
      drop(c.window.pop_front());
    }
  }

  /// Gives the next item from the window, if it is there.
  fn replay(&mut self) -> bool {
    let c = &mut self.cold;
    if c.window.len() == 0 {
      return false;
    }
    let Some(slot) = c.next.checked_sub(c.first).and_then(|i| c.window.get_mut(i as usize)) else {
      return false;
    };
    let state = slot.state.clone();
    let (what, start, end) = (slot.what, slot.start, slot.end);
    let aside = slot.aside.take();
    c.lost = slot.had_aside && aside.is_empty();
    c.next += 1;
    c.empties = if end > self.end || what == What::End { 0 } else { c.empties + 1 };
    let old = (
      mem::replace(&mut self.before, (self.end, mem::replace(&mut self.state, state))),
      mem::replace(&mut self.aside, aside),
    );
    if what == What::Error
      && self.cold.lost
      && let Err(halt) = self.recall()
    {
      // Not read after all: the error is told by whoever can pay for it.
      (self.end, self.state) = self.before.clone();
      self.cold.next -= 1;
      self.halt(halt);
    } else {
      self.place(what, start, end);
    }
    drop(old);
    true
  }

  /// What the last item left aside and nobody took goes back to its slot.
  fn give_back(&mut self) {
    let c = &mut self.cold;
    if !self.aside.is_empty()
      && let Some(slot) = c.next.checked_sub(1 + c.first).and_then(|i| c.window.get_mut(i as usize))
    {
      let old = mem::replace(&mut slot.aside, self.aside.take());
      drop(old);
    }
  }

  /// Scans the head once more, for what it left aside and gave away. It is paid for again.
  #[cold]
  #[inline(never)]
  fn recall(&mut self) -> Result<(), Halt> {
    self.charge()?;
    let (at, mut state) = self.before.clone();
    self.cold.lost = false;
    let _ = <C::Lexer as Lexer<'inp>>::scan(self.src, at, &mut state, &mut self.aside, &mut self.scratch);
    Ok(())
  }

  /// The head is as good as unread again: the place before it is where the next scan starts.
  fn unread(&mut self) {
    match self.head {
      Head::Token(_) | Head::End => {
        self.give_back();
        (self.end, self.state) = self.before.clone();
        self.cold.next = self.cold.next.saturating_sub(1);
        self.head = Head::Unread;
      }
      Head::Broken => {
        self.head = Head::Unread;
        self.cold.stop = None;
        drop(self.cold.failure.take());
      }
      Head::Unread => {}
    }
  }
}

/// Keeps the item that was just read. The caller knows that its number is the window's next.
#[inline(always)]
fn c_push<'inp, C: Context<'inp>>(c: &mut Cold<'inp, C>, make: impl FnOnce() -> Slot<'inp, C::Lexer>) {
  c.window.push(make);
  c.next += 1;
  c.lost = false;
}

/// One scan. A lexer that panics leaves the state as it was.
#[inline(always)]
fn scan_or_undo<'inp, C: Context<'inp>>(
  src: &'inp Src<'inp, C>,
  at: usize,
  state: &mut State<'inp, C>,
  before: &State<'inp, C>,
  aside: &mut Aside<Tok<'inp, C>, LexError<'inp, C>>,
  scratch: &mut Scratch<'inp, C>,
) -> Scan<Kind<'inp, C>> {
  struct Undo<'a, S: Clone>(&'a mut S, &'a S);
  impl<S: Clone> Drop for Undo<'_, S> {
    fn drop(&mut self) {
      *self.0 = self.1.clone();
    }
  }
  let undo = Undo(state, before);
  let scan = <C::Lexer as Lexer<'inp>>::scan(src, at, undo.0, aside, scratch);
  mem::forget(undo);
  scan
}

impl<'inp, C: Context<'inp>> fmt::Debug for Input<'inp, C> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Input").field("head", &self.head).field("taken", &self.taken).finish_non_exhaustive()
  }
}
