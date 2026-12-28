//! The input of a parse.
//!
//! # How it goes
//!
//! The next token lies at the head: a kind and two borders. A look compares it, a take moves two
//! offsets, and `Input::read` scans the next item when a look finds the head unread.
//!
//! `fuel` counts the scans that may run before the cold path is asked. It is the one test of the
//! hot path, and it stands for all that is rare: a spent budget, a lexer that gives an empty item, a
//! source that may go on, an open checkpoint, and items in the window. In each of these cases
//! `fuel` is zero and its rest is parked in `hold`. Then a read goes through `Input::read_short`
//! or `Input::read_cold`, which gives an item from the window if it is there, and scans and keeps
//! it if not.
//!
//! A checkpoint holds the head by value. So an attempt that declines at its first token copies a few
//! words and touches no window.
//!
//! An item is named by its number in the window. An offset names nothing: two items may stand at one
//! place. The input compares and clones offsets, and computes none.

mod ahead;
mod back;
mod balance;
mod look;
mod session;
#[cfg(feature = "rowan_0_17")]
mod session_lossless;
mod skip;

use core::{fmt, mem};

pub use ahead::Ahead;
pub use back::{Commit, DropPolicy, Rollback, Transaction};
pub use balance::{Balance, DelimClass, Hole};

#[cfg(any(feature = "unstable-raw", test))]
#[cfg_attr(docsrs, doc(cfg(feature = "unstable-raw")))]
pub use back::Checkpoint;
#[cfg(any(feature = "std", feature = "alloc"))]
pub use back::{SavepointId, SessionPointId, StackedTransaction};
pub(crate) use look::HeadMark;
#[cfg(feature = "pratt")]
pub(crate) use look::Step;
pub use look::{HeadRef, Wanted};
pub use session::{Budget, PartialSession, Resume};
pub use skip::Missed;

#[cfg(any(feature = "std", feature = "alloc"))]
use super::alloc::try_box_in;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::boxed::Box;

use super::{
  alloc::NewIn,
  context::Context,
  emitter::{Answer, Emitter, Ending},
  failure::{Failure, FailureOf, Halt, PResult, shown},
  lexer::{Aside, Empties, KindOf, LexErrorOf, Lexer, Scan, SliceOf, text},
  memory::{Memory, Slot, What},
};
use crate::{Source, lexer::ReadFrontier, span::Spanned};

// What a context's lexer reads and gives, for the signatures of parsers and of types of one's own.

/// The lexer of context `C`.
pub type LexerOf<'inp, C> = <C as Context<'inp>>::Lexer;
/// A place in the source.
pub type Offset<'inp, C> = <LexerOf<'inp, C> as Lexer<'inp>>::Offset;
/// The lexer's state.
pub type State<'inp, C> = <LexerOf<'inp, C> as Lexer<'inp>>::State;
/// The source.
pub type Src<'inp, C> = <LexerOf<'inp, C> as Lexer<'inp>>::Source;
/// A span.
pub type Sp<'inp, C> = <LexerOf<'inp, C> as Lexer<'inp>>::Span;
/// A token.
pub type Tok<'inp, C> = <LexerOf<'inp, C> as Lexer<'inp>>::Token;
/// The kind of a token.
pub type Kind<'inp, C> = KindOf<'inp, LexerOf<'inp, C>>;
/// A piece of the source.
pub type Text<'inp, C> = SliceOf<'inp, LexerOf<'inp, C>>;

type Scratch<'inp, C> = <LexerOf<'inp, C> as Lexer<'inp>>::Scratch;
type LexError<'inp, C> = LexErrorOf<'inp, LexerOf<'inp, C>>;
type AsideOf<'inp, C> = Aside<Tok<'inp, C>, LexError<'inp, C>>;
type Mark<'inp, C> = <<C as Context<'inp>>::Emitter as Emitter<
  'inp,
  LexerOf<'inp, C>,
  <C as Context<'inp>>::Error,
>>::Mark;

/// What a parse may use, and whether its source is whole.
///
/// ```
/// use tokora::Limits;
///
/// let limits = Limits::DEFAULT.with_items(10_000).with_levels(64);
/// assert!(limits.is_final);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Limits {
  /// How many items may be read: see [`Input::spent`]. `usize::MAX` is no limit.
  ///
  /// An item that the [memory](Context::Memory) did not keep counts again when it is read again. So a
  /// parse that goes back needs more of them over a small memory than over one that keeps all.
  pub items: usize,
  /// How many levels [`Input::descend`] may open at once.
  pub levels: usize,
  /// `false` says that more may come behind the source's end.
  pub is_final: bool,
}

impl Limits {
  /// No budget of items, the crate's default of levels, a whole source.
  pub const DEFAULT: Self = Self {
    items: usize::MAX,
    levels: crate::state::RecursionLimiter::PARSE_DEFAULT_DEPTH,
    is_final: true,
  };

  /// At most so many [`items`](Self::items).
  #[inline]
  #[must_use]
  pub const fn with_items(self, items: usize) -> Self {
    Self { items, ..self }
  }

  /// At most so many [`levels`](Self::levels) at once.
  #[inline]
  #[must_use]
  pub const fn with_levels(self, levels: usize) -> Self {
    Self { levels, ..self }
  }

  /// Is the source whole? With `false`, more may come behind its end.
  #[inline]
  #[must_use]
  pub const fn with_is_final(self, is_final: bool) -> Self {
    Self { is_final, ..self }
  }
}

/// All that an input is made of beside its source, by name: see [`Input::from_parts`].
///
/// ```ignore
/// // The window lies in a buffer of the caller's, and all else in an arena.
/// let parts = Parts {
///   memory: Lent::new(&mut slots),
///   limits: Limits::DEFAULT.with_levels(64),
///   ..Parts::new_in(emitter, &arena)
/// };
/// let mut inp = Input::from_parts(src, parts);
/// ```
pub struct Parts<'inp, C: Context<'inp>> {
  /// Where the first scan starts.
  pub at: Offset<'inp, C>,
  /// The lexer's state there.
  pub state: State<'inp, C>,
  /// Where errors go.
  pub emitter: C::Emitter,
  /// What the parse may use, and whether its source is whole.
  pub limits: Limits,
  /// Where lexed items stay while something may ask for them again. It has to be empty.
  pub memory: C::Memory,
  /// Where all other memory comes from.
  pub alloc: C::Alloc,
  /// How often the window's memory has refused an item: see [`Input::refused_items`]. The input goes on
  /// counting from here.
  pub refused_items: u64,
}

impl<'inp, C: Context<'inp>> Parts<'inp, C> {
  /// The beginning of a source, the lexer's first state, [`Limits::DEFAULT`], and an allocator that
  /// needs no value, as the heap of the program.
  #[inline]
  pub fn new(emitter: C::Emitter) -> Self
  where
    State<'inp, C>: Default,
    C::Alloc: Default,
  {
    Self::new_in(emitter, C::Alloc::default())
  }

  /// The same with this allocator, which the window is made with, too.
  #[inline]
  pub fn new_in(emitter: C::Emitter, alloc: C::Alloc) -> Self
  where
    State<'inp, C>: Default,
  {
    Self::starting_in(State::<'inp, C>::default(), emitter, alloc)
  }

  /// The same in this state of the lexer.
  #[inline]
  pub fn starting_in(state: State<'inp, C>, emitter: C::Emitter, alloc: C::Alloc) -> Self {
    Self {
      at: Offset::<'inp, C>::default(),
      state,
      emitter,
      limits: Limits::DEFAULT,
      memory: C::Memory::new_in(alloc.clone()),
      alloc,
      refused_items: 0,
    }
  }
}

impl<'inp, C: Context<'inp>> fmt::Debug for Parts<'inp, C> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Parts")
      .field("at", &self.at)
      .field("limits", &self.limits)
      .field("refused_items", &self.refused_items)
      .finish_non_exhaustive()
  }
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
  /// A failure waits in `Cold::failure`. Beside it, `end` and `state` are where a scan would start
  /// again.
  Broken,
}

/// The input of a parse: a source, a lexer's place in it, and an emitter.
///
/// It is a value and borrows nothing but the source. A parse that is kept open is an input that is
/// kept.
pub struct Input<'inp, C: Context<'inp>> {
  src: &'inp Src<'inp, C>,
  head: Head<Kind<'inp, C>>,
  /// The borders of the head. The next scan starts at `end`.
  start: Offset<'inp, C>,
  end: Offset<'inp, C>,
  /// The borders of the last token taken.
  last: Offset<'inp, C>,
  taken: Offset<'inp, C>,
  /// Scans until the cold path has to be asked.
  fuel: usize,
  levels: usize,
  /// The lexer's state behind the head.
  state: State<'inp, C>,
  /// Where the head was read from.
  before: (Offset<'inp, C>, State<'inp, C>),
  aside: AsideOf<'inp, C>,
  scratch: Scratch<'inp, C>,
  emitter: C::Emitter,
  cold: Cold<'inp, C>,
}

/// The number of the first item. An item that the hot path read has none; if it is given back while
/// somebody may come back, it is read again under the number before the next one.
const FIRST: u64 = 1 << 63;

/// No item has this number.
const NOBODY: u64 = u64::MAX;

/// The number of the window's first item while the window is [away](Cold::away): no item is in it, and
/// none is the next to be kept.
const AWAY: u64 = u64::MAX - 1;

/// What the hot path does not touch.
struct Cold<'inp, C: Context<'inp>> {
  failure: Option<FailureOf<'inp, C>>,
  /// The stop that stays once `failure`, the error that told of it, was handed out.
  stop: Option<Halt<Offset<'inp, C>>>,
  /// The failure is a stop, and it is the emitter that raised it.
  raised: bool,
  /// Which limit of the lexer's own has stopped the parse. If a branch goes back, the emitter loses the
  /// error with it, and the stop stays: then the error is told again.
  limit: Option<Limit<'inp, C>>,

  /// `fuel`, parked while every read has to pass the cold path.
  hold: usize,
  /// The budget. `usize::MAX` is no limit.
  items: usize,
  /// How many levels there are together.
  levels: usize,
  /// The one scan beyond the budget was made: it asks whether the source ends just there.
  probed: bool,
  is_final: bool,
  /// Not zero only while `fuel` is: the hot path counts no empty items.
  empties: Empties,
  /// The same in front of the last item that was read: whoever gives that back has read nothing.
  empties_before: Empties,
  /// How many empty tokens were taken, but for the one that `is_head_empty` says: a token without a width
  /// moves no offset. Modulo 2^32: it is only compared at one offset, and there are fewer in a row.
  empties_taken: u32,
  /// The last token that was read is empty, and was not given back. If it is no longer the head, it was
  /// taken, and the next read counts it. So the usual take asks for nothing: behind an empty item no read
  /// is a short one.
  is_head_empty: bool,

  /// How many checkpoints are open.
  open: back::Level,
  /// Items behind the head: read under an open checkpoint, or looked at from afar.
  window: C::Memory,
  /// The number of the window's first item, and of the next item to be read.
  first: u64,
  next: u64,
  /// Which course of states it is: a change of the state from outside begins a new one, and whoever goes
  /// back before the change comes back to the old one.
  course: u64,
  /// The same with a new number whenever the items are counted anew: what the numbers belong to.
  branch: u64,
  branches: u64,
  /// How often the state was changed from outside.
  changes: u64,
  /// How many scans were made in a [look-ahead](Input::look_ahead), of items that the parse has not
  /// come to.
  looked: usize,
  /// How many look-aheads run.
  looking: usize,
  /// How often the window refused an item.
  refused: u64,
  /// What [`reads`](Input::reads) has above `next`, modulo 2^64: the items that the input stands in front
  /// of again, without the ends of the source that have a number.
  gone_back: u64,
  /// The number of the window's first item that the parse has not come to: only a look-ahead has read
  /// it. [`NOBODY`] if there is none.
  unmet: u64,
  /// The branch in which the outermost look-ahead began.
  home: u64,
  /// The look-ahead has changed the state there, or was stopped. The window holds what the parse comes
  /// back to, and the look-ahead does without it: here is the number of its first item.
  away: Option<u64>,
  /// The head left something aside, and that was given away before a rollback. The hot path does not
  /// look here, so no read is hot meanwhile.
  lost: bool,
  /// The operand that is read next stands on the right of an infix operator.
  #[cfg(feature = "pratt")]
  right: bool,
  /// What a parser of an expression did wrong. The expression says it with a panic once it has ended,
  /// so that the input stands where it does without one.
  #[cfg(all(feature = "pratt", debug_assertions))]
  wrong: Option<&'static str>,
  #[cfg(any(feature = "std", feature = "alloc"))]
  points: back::Points<'inp, C>,
  hand: back::Hand,
  alloc: C::Alloc,
  /// How many traced parsers are running.
  #[cfg(feature = "trace")]
  depth: usize,
  /// Where trace events are handed; `None` falls back to stderr (with `std`) or nothing.
  #[cfg(feature = "trace")]
  tracer: Option<&'inp dyn crate::trace::Tracer>,
}

/// Which limit the lexer has met, and with what text. It goes with the stop: into each place that is
/// remembered while the parse is stopped there, and back out of it.
struct Limit<'inp, C: Context<'inp>> {
  error: LexError<'inp, C>,
  start: Offset<'inp, C>,
  end: Offset<'inp, C>,
  /// The course of states that it ends: nobody reads past it without a change of the state. So one that is
  /// only met again has the same number, and one that another state meets at the same place has not.
  course: u64,
  owed: Owed,
}

/// What the emitter has still to be asked about a limit of the lexer's. If it panics before, the next read
/// asks.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Owed {
  Nothing,
  /// It has not heard of the limit.
  Report,
  /// It has, and what it answered was handed out: that is wanted once more.
  Answer,
}

impl<'inp, C: Context<'inp>> Clone for Limit<'inp, C> {
  fn clone(&self) -> Self {
    Self {
      error: self.error.clone(),
      start: self.start.clone(),
      end: self.end.clone(),
      course: self.course,
      owed: self.owed,
    }
  }
}

impl<'inp, C: Context<'inp>> Input<'inp, C> {
  /// An input over `src` in the lexer's first state, with [`Limits::DEFAULT`].
  #[inline]
  pub fn new(src: &'inp Src<'inp, C>, emitter: C::Emitter) -> Self
  where
    State<'inp, C>: Default,
    C::Alloc: Default,
  {
    Self::from_parts(src, Parts::new(emitter))
  }

  /// [`new`](Self::new) with an allocator: all that the parse keeps comes from there. See
  /// [`alloc`](super::alloc).
  #[inline]
  pub fn new_in(src: &'inp Src<'inp, C>, emitter: C::Emitter, alloc: C::Alloc) -> Self
  where
    State<'inp, C>: Default,
  {
    Self::from_parts(src, Parts::new_in(emitter, alloc))
  }

  /// An input over `src` that begins in `state` and stays within `limits`.
  #[inline]
  pub fn with(
    src: &'inp Src<'inp, C>,
    state: State<'inp, C>,
    emitter: C::Emitter,
    limits: Limits,
  ) -> Self
  where
    C::Alloc: Default,
  {
    let parts = Parts::starting_in(state, emitter, C::Alloc::default());
    Self::from_parts(src, Parts { limits, ..parts })
  }

  /// An input over `src` of all that it is made of.
  pub fn from_parts(src: &'inp Src<'inp, C>, parts: Parts<'inp, C>) -> Self {
    let Parts {
      at,
      state,
      mut emitter,
      limits,
      memory,
      alloc,
      refused_items,
    } = parts;
    emitter.bind(src);
    let mut input = Self {
      src,
      head: Head::Unread,
      start: at.clone(),
      end: at.clone(),
      last: at.clone(),
      taken: at.clone(),
      fuel: 0,
      levels: limits.levels,
      before: (at, state.clone()),
      state,
      aside: Aside::Empty,
      scratch: Scratch::<'inp, C>::default(),
      emitter,
      cold: Cold {
        failure: None,
        stop: None,
        raised: false,
        limit: None,
        hold: limits.items,
        items: limits.items,
        levels: limits.levels,
        probed: false,
        is_final: limits.is_final,
        empties: Empties::NONE,
        empties_before: Empties::NONE,
        empties_taken: 0,
        is_head_empty: false,
        open: back::Level::NONE,
        window: memory,
        first: FIRST,
        next: FIRST,
        course: 0,
        branch: 0,
        branches: 0,
        changes: 0,
        looked: 0,
        refused: refused_items,
        gone_back: 0,
        looking: 0,
        unmet: NOBODY,
        home: 0,
        away: None,
        #[cfg(feature = "pratt")]
        right: false,
        #[cfg(all(feature = "pratt", debug_assertions))]
        wrong: None,
        lost: false,
        #[cfg(any(feature = "std", feature = "alloc"))]
        points: back::Points::new_in(alloc.clone()),
        hand: back::Hand::NONE,
        alloc,
        #[cfg(feature = "trace")]
        depth: 0,
        #[cfg(feature = "trace")]
        tracer: None,
      },
    };
    input.heat();
    input
  }

  /// Hands every [`TraceEvent`](crate::trace::TraceEvent) of this parse to `tracer` instead of
  /// writing to stderr.
  #[cfg(feature = "trace")]
  #[cfg_attr(docsrs, doc(cfg(feature = "trace")))]
  #[inline]
  #[must_use]
  pub fn with_tracer(mut self, tracer: &'inp dyn crate::trace::Tracer) -> Self {
    self.cold.tracer = Some(tracer);
    self
  }

  /// All that the input was made of, at the place where it stands: to go on over a source that has
  /// grown, as with [`resume`](Self::resume), or to use the memory again for another source.
  pub fn into_parts(self) -> Parts<'inp, C> {
    let Resume { at, state } = self.resume();
    let limits = Limits {
      items: self.cold.items,
      levels: self.cold.levels,
      is_final: self.cold.is_final,
    };
    let mut memory = self.cold.window;
    memory.truncate(0);
    Parts {
      at,
      state,
      emitter: self.emitter,
      limits,
      memory,
      alloc: self.cold.alloc,
      refused_items: self.cold.refused,
    }
  }

  /// Where the parse takes its memory from, for a parser that builds something of its own:
  /// `Vec::new_in(inp.alloc())`.
  #[inline(always)]
  pub fn alloc(&self) -> C::Alloc {
    self.cold.alloc.clone()
  }

  /// Puts `value` into a box in the parse's memory, for a tree that holds itself. If there is no
  /// memory for it the parse stops, where `Box::new_in` ends the program.
  ///
  /// ```ignore
  /// enum Expr<A: Allocator> {
  ///   Number(i64),
  ///   Negated(Box<Expr<A>, A>),
  /// }
  ///
  /// Ok(Expr::Negated(inp.boxed(inner)?))
  /// ```
  ///
  /// A box holds its allocator: over the heap of the program it is one word, over an `&Arena` two.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  #[inline]
  pub fn boxed<T>(&mut self, value: T) -> PResult<'inp, Box<T, C::Alloc>, C> {
    self.boxed_in(value, self.alloc())
  }

  /// [`boxed`](Self::boxed) in another memory than the parse's.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  #[inline]
  pub fn boxed_in<T, A>(&mut self, value: T, alloc: A) -> PResult<'inp, Box<T, A>, C>
  where
    A: core::alloc::Allocator,
  {
    try_box_in(value, alloc).map_err(|_| self.out_of_memory())
  }

  /// A list in the parse's memory, with room for `n` items. If there is no memory for that the parse
  /// stops, where `Vec::with_capacity_in` ends the program.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  pub fn list_with_capacity<T>(
    &mut self,
    n: usize,
  ) -> PResult<'inp, std::vec::Vec<T, C::Alloc>, C> {
    let mut list = std::vec::Vec::new_in(self.alloc());
    match list.try_reserve_exact(n) {
      Ok(()) => Ok(list),
      Err(_) => Err(self.out_of_memory()),
    }
  }

  /// Puts `item` behind the `items`. If there is no memory for it the parse stops.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  #[inline]
  pub fn push_into<T, A>(
    &mut self,
    items: &mut std::vec::Vec<T, A>,
    item: T,
  ) -> PResult<'inp, (), C>
  where
    A: core::alloc::Allocator,
  {
    if items.len() == items.capacity() && items.try_reserve(1).is_err() {
      return Err(self.out_of_memory());
    }
    items.push(item);
    Ok(())
  }

  /// Stops the parse, since there is no memory for something that it needs: for a parser that takes
  /// memory itself. What tokora takes stops the parse by itself.
  #[cold]
  #[inline(never)]
  pub fn out_of_memory(&mut self) -> FailureOf<'inp, C> {
    let at = self.taken.clone();
    self.stop_with(Halt::Memory { at })
  }

  // ── reading: the one place that lexes, counts and stops ─────────────────────────────────────

  /// Reads the next item into the head.
  #[inline(never)]
  fn read(&mut self) {
    self.read_item();
    trace!(self, "{}", self.trace_head());
  }

  #[inline(always)]
  fn read_item(&mut self) {
    if self.fuel != 0 {
      self.fuel -= 1;
      self.aside.clear();
      match self.scan() {
        Scan::Token { kind, start, end }
        | Scan::Looked {
          kind, start, end, ..
        } => {
          if end > self.before.0 {
            self.start = start;
            self.end = end;
            self.head = Head::Token(kind);
            return;
          }
          self.settle_token(kind, start, end);
        }
        scan => self.settle(scan),
      }
      if self.head != Head::Unread {
        return self.refund();
      }
    } else if self.read_short() {
      return;
    }
    self.read_cold();
  }

  /// Scans from `end` on, and remembers where that was. A lexer that panics leaves the state as it
  /// was, and nothing aside.
  #[inline(always)]
  fn scan(&mut self) -> Scan<Kind<'inp, C>, Offset<'inp, C>> {
    struct Undo<'a, S: Clone, T, E>(&'a mut S, &'a S, &'a mut Aside<T, E>);
    impl<S: Clone, T, E> Drop for Undo<'_, S, T, E> {
      fn drop(&mut self) {
        *self.0 = self.1.clone();
        self.2.clear();
      }
    }
    self.before = (self.end.clone(), self.state.clone());
    let at = self.end.clone();
    let undo = Undo(&mut self.state, &self.before.1, &mut self.aside);
    let scan = LexerOf::<'inp, C>::scan(self.src, at, undo.0, undo.2, &mut self.scratch);
    mem::forget(undo);
    scan
  }

  /// The usual read where something is rare, but not here: a checkpoint is open, or more may come
  /// behind the source. A plain token is scanned, and kept if somebody may come back for it.
  #[inline(always)]
  fn read_short(&mut self) -> bool {
    let c = &mut self.cold;
    let len = c.window.len();
    if len == 0 {
      c.first = c.next;
    } else if c.open == back::Level::NONE && c.first == c.next {
      return self.replay_short();
    }
    // Nothing to replay, and the last item left nothing aside that its slot wants back.
    let at_the_end = c.next.wrapping_sub(c.first) == len as u64;
    let usual = if c.open != back::Level::NONE {
      at_the_end
    } else {
      len == 0 && !c.is_final
    };
    if !usual || c.hold == 0 || c.empties != Empties::NONE || !self.aside.is_empty() {
      return false;
    }
    c.hold -= 1;
    let scan = self.scan();
    let (kind, start, end) = match scan {
      Scan::Token { kind, start, end }
        if end > self.before.0 && (self.cold.is_final || end < self.src.len()) =>
      {
        (kind, start, end)
      }
      Scan::Looked {
        kind, start, end, ..
      } if end > self.before.0 && self.cold.is_final => (kind, start, end),
      scan => {
        self.settle(scan);
        self.refund();
        return self.head != Head::Unread;
      }
    };
    self.start = start;
    self.end = end;
    self.head = Head::Token(kind);
    // The number first: a memory that panics leaves a head that is counted.
    self.cold.next += 1;
    self.cold.empties_before = Empties::NONE;
    self.cold.lost = false;
    if self.cold.open != back::Level::NONE {
      self.keep(What::Token(kind));
    }
    true
  }

  /// The usual read behind a look at two tokens: the window has the next item, nobody comes back for it,
  /// and it is a plain token. It is a call, so that the hot path need not save registers for it.
  #[inline(never)]
  fn replay_short(&mut self) -> bool {
    let c = &mut self.cold;
    let is_plain = c.next < c.unmet
      && c.empties == Empties::NONE
      && c
        .window
        .get_mut(0)
        .is_some_and(|slot| matches!(slot.what, What::Token(_)) && slot.end > self.end);
    if !is_plain {
      return false;
    }
    self.aside.clear();
    let c = &mut self.cold;
    let Some(slot) = c.window.pop_front() else {
      return false;
    };
    let What::Token(kind) = slot.what else {
      return false;
    };
    c.first += 1;
    c.next += 1;
    c.empties_before = Empties::NONE;
    c.lost = slot.had_aside && slot.aside.is_empty();
    self.before = (
      mem::replace(&mut self.end, slot.end),
      mem::replace(&mut self.state, slot.state),
    );
    self.start = slot.start;
    self.aside = slot.aside;
    self.head = Head::Token(kind);
    self.heat();
    true
  }

  /// Everything rare about a read.
  #[cold]
  #[inline(never)]
  fn read_cold(&mut self) {
    self.cool();
    self.count_the_empty();
    drop(self.give_back());
    while self.head == Head::Unread {
      if self.cold.empties.too_many() {
        self.halt(Halt::Stuck {
          at: self.end.clone(),
        });
        break;
      }
      if self.cold.open == back::Level::NONE {
        self.forget_behind();
      }
      if self.replay() {
        continue;
      }
      if !self.pay() {
        self.read_beyond();
        break;
      }
      self.aside.clear();
      let scan = self.scan();
      self.settle(scan);
      self.refund();
    }
    self.heat();
  }

  /// A token that is not plain. It is built again here, so that a plain one need not be a value in
  /// memory.
  #[cold]
  #[inline(never)]
  fn settle_token(&mut self, kind: Kind<'inp, C>, start: Offset<'inp, C>, end: Offset<'inp, C>) {
    self.settle(Scan::Token { kind, start, end });
  }

  /// Installs what a scan found, if it is not a plain token on the hot path.
  #[inline(never)]
  fn settle(&mut self, scan: Scan<Kind<'inp, C>, Offset<'inp, C>>) {
    if self.waits(&scan) {
      // It is not read, so nobody pays for it, and what it left aside is nobody's.
      self.cold.hold += 1;
      (self.end, self.state) = self.before.clone();
      self.halt(Halt::Incomplete {
        at: self.end.clone(),
      });
      return self.aside.clear();
    }
    let (what, start, end) = match scan {
      Scan::Token { kind, start, end }
      | Scan::Looked {
        kind, start, end, ..
      } => (What::Token(kind), start, end),
      Scan::Error { start, end, .. } => (What::Error, start, end),
      Scan::End { at } => (What::End, at.clone(), at),
      Scan::Halt { start, end, .. } => {
        // The place stays: the same scan stops again, whoever asks. It is not read, either.
        self.cold.hold += 1;
        (self.end, self.state) = self.before.clone();
        self.halt(Halt::Lexer { at: start.clone() });
        let aside = self.aside.take();
        return self.meet_the_limit(aside, start, end);
      }
    };
    self.cold.empties_before = self.cold.empties;
    if what == What::End {
      // The end is no item, and whoever finds it has not gone on. It has a number all the same.
      self.cold.gone_back = self.cold.gone_back.wrapping_sub(1);
    } else {
      self.cold.empties = self.cold.empties.then(&self.before.0, &end);
    }
    if self.cold.empties != Empties::NONE {
      self.cool();
    }
    (self.start, self.end) = (start, end);
    match what {
      What::Token(kind) => self.head = Head::Token(kind),
      What::End => self.head = Head::End,
      What::Error => {}
    }
    let c = &mut self.cold;
    c.is_head_empty = matches!(what, What::Token(_)) && c.empties != Empties::NONE;
    if c.window.len() == 0 {
      c.first = c.next;
    }
    let is_next = c.next.wrapping_sub(c.first) == c.window.len() as u64;
    // The number first: a memory that panics leaves a head that is counted.
    c.next += 1;
    c.lost = false;
    if c.open != back::Level::NONE && is_next {
      self.keep(what);
    }
    if what == What::Error {
      self.tell_the_refusal();
    }
  }

  /// More may come behind the source, and could change what this scan has found.
  #[inline]
  fn waits(&self, scan: &Scan<Kind<'inp, C>, Offset<'inp, C>>) -> bool {
    if self.cold.is_final {
      return false;
    }
    let (end, read) = match scan {
      Scan::End { .. } => return true,
      Scan::Token { end, .. } => (end, &ReadFrontier::SpanEnd),
      Scan::Looked { end, read, .. }
      | Scan::Error { end, read, .. }
      | Scan::Halt { end, read, .. } => (end, read),
    };
    match read {
      ReadFrontier::SpanEnd => *end >= self.src.len(),
      ReadFrontier::ReadTo(at) => *at >= self.src.len(),
      ReadFrontier::Unbounded => true,
    }
  }

  /// Puts the item that was just read into the window. The caller knows that it is the next there.
  #[inline(always)]
  fn keep(&mut self, what: What<Kind<'inp, C>>) {
    self.keep_with(what, !self.aside.is_empty());
  }

  #[inline(always)]
  fn keep_with(&mut self, what: What<Kind<'inp, C>>, had_aside: bool) {
    let (start, end, state) = (&self.start, &self.end, &self.state);
    let aside = &self.aside;
    // A look-ahead takes the token out of the head, and the parse finds it here.
    let is_copied = had_aside && self.cold.looking != 0;
    let is_kept = self.cold.window.push(|| Slot {
      what,
      start: start.clone(),
      end: end.clone(),
      state: state.clone(),
      had_aside,
      // Nothing that is refused is made, and dropped here: the item is not in its place yet.
      aside: if is_copied {
        aside.clone()
      } else {
        Aside::Empty
      },
    });
    if !is_kept {
      self.cold.refused += 1;
    }
  }

  /// The head is this item, and its borders are there. An error is told, and the stream goes on
  /// behind it unless the emitter ends the parse.
  fn place(&mut self, what: What<Kind<'inp, C>>) {
    match what {
      What::Token(kind) => self.head = Head::Token(kind),
      What::End => self.head = Head::End,
      What::Error => self.tell_the_refusal(),
    }
  }

  /// The text that was just read is no token, and what the lexer left aside says why.
  fn tell_the_refusal(&mut self) {
    if let Aside::Error(error) = self.aside.take()
      && let Err(ending) = self.report(error, self.start.clone(), self.end.clone())
    {
      let failure = ending.into_failure(self.taken.clone());
      let raised = matches!(failure, Failure::Halt(_));
      self.fail_with(failure);
      self.cold.raised = raised;
    }
  }

  /// The parse was stopped at `start..end`, where the lexer has met a limit of its own. The error that
  /// it left aside says which.
  #[cold]
  fn meet_the_limit(
    &mut self,
    aside: AsideOf<'inp, C>,
    start: Offset<'inp, C>,
    end: Offset<'inp, C>,
  ) {
    if let Aside::Error(error) = aside {
      self.cold.limit = Some(Limit {
        error,
        start,
        end,
        course: self.cold.course,
        owed: Owed::Report,
      });
      self.ask_about_the_limit();
    }
  }

  /// Asks the emitter what it has still to be asked about the limit that has stopped the parse.
  #[cold]
  fn ask_about_the_limit(&mut self) {
    match self.cold.limit.as_ref().map(|limit| limit.owed) {
      None | Some(Owed::Nothing) => return,
      Some(Owed::Report) => self.tell_the_limit(),
      Some(Owed::Answer) => {
        // It may hold the report from before, and this one is for its answer alone.
        let mark = self.emitter.mark();
        self.tell_the_limit();
        self.emitter.rewind(&self.taken, mark);
      }
    }
    self.owe(Owed::Nothing);
  }

  #[cold]
  fn owe(&mut self, owed: Owed) {
    if let Some(limit) = &mut self.cold.limit {
      limit.owed = owed;
    }
  }

  /// If the parse is stopped at a limit of the lexer's: tells which one. If the emitter ends the parse with
  /// the error, that is given once, and the stop stands behind it.
  #[cold]
  fn tell_the_limit(&mut self) {
    let Some(Limit {
      error, start, end, ..
    }) = &self.cold.limit
    else {
      return;
    };
    let halt = Halt::Lexer { at: start.clone() };
    if !matches!(&self.cold.failure, Some(Failure::Halt(met)) if *met == halt) {
      return;
    }
    let (error, start, end) = (error.clone(), start.clone(), end.clone());
    // A stop that the emitter raises changes nothing: the parse is stopped.
    if let Err(Ending::Error(error)) = self.report(error, start, end) {
      self.cold.failure = Some(Failure::Error(error));
      self.cold.stop = Some(halt);
    }
  }

  fn report(
    &mut self,
    error: LexError<'inp, C>,
    start: Offset<'inp, C>,
    end: Offset<'inp, C>,
  ) -> Answer<C::Error> {
    trace!(self, "error {start:?}..{end:?}, of the lexer: {error:?}");
    let span = LexerOf::<'inp, C>::span(self.src, start, end);
    self.emitter.lexer_error(span, error)
  }

  fn halt(&mut self, halt: Halt<Offset<'inp, C>>) {
    self.fail_with(Failure::Halt(halt));
  }

  /// Stops the parse. Every read from here on gives `halt`, so that nobody can take it for the text
  /// not being there.
  #[cold]
  #[inline(never)]
  pub(crate) fn stop_with(&mut self, halt: Halt<Offset<'inp, C>>) -> FailureOf<'inp, C> {
    trace!(self, "stop: {halt}");
    self.cool();
    let is_kept = self.keep_the_head();
    self.unread();
    self.halt(halt.clone());
    if !is_kept {
      self.forget_ahead();
    }
    Failure::Halt(halt)
  }

  /// The parse is about to be stopped, and the head is given back. It goes into the window, if it is
  /// not there, so that whoever lifts the stop finds it there: it was read, and is paid for. `false`:
  /// there was no room, and what the window holds behind the gap is of no use.
  fn keep_the_head(&mut self) -> bool {
    let what = match self.head {
      Head::Token(kind) => What::Token(kind),
      Head::End => What::End,
      Head::Unread | Head::Broken => return true,
    };
    let c = &mut self.cold;
    let (number, ahead) = (c.next - 1, c.window.len());
    if ahead != 0 && c.first != c.next {
      // It is there, or the memory has refused it.
      return true;
    }
    // What it left aside may have been given away.
    self.keep_with(what, !self.aside.is_empty() || self.cold.lost);
    let c = &mut self.cold;
    if c.window.len() == ahead {
      return false;
    }
    // It was put behind the items that a look has read ahead, and belongs in front of them. No number
    // names a place there meanwhile.
    c.first = AWAY;
    for _ in 0..ahead {
      if let Some(slot) = c.window.pop_front()
        && !c.window.push(|| slot)
      {
        // What is behind the gap would be taken for what is not there. All of it is lexed again.
        c.refused += 1;
        c.window.truncate(0);
        return false;
      }
    }
    c.first = number;
    true
  }

  fn fail_with(&mut self, failure: FailureOf<'inp, C>) {
    self.head = Head::Broken;
    self.cold.failure = Some(failure);
    self.cold.raised = false;
  }

  /// Stops the parse because the emitter says so. A parse that is stopped already keeps its stop.
  ///
  /// The emitter says it again when it is so again. So this stop goes with the branch in which it was
  /// raised, as what was told there does.
  #[cold]
  #[inline(never)]
  pub(crate) fn raise(&mut self, halt: Halt<Offset<'inp, C>>) -> FailureOf<'inp, C> {
    if self.head == Head::Broken
      && let Some(met) = self.stopped()
    {
      return Failure::Halt(met);
    }
    let failure = self.stop_with(halt);
    self.cold.raised = true;
    failure
  }

  // ── the budget ──────────────────────────────────────────────────────────────────────────────

  /// Every read passes the cold path from here on.
  #[inline(always)]
  fn cool(&mut self) {
    self.cold.hold += mem::take(&mut self.fuel);
  }

  /// If nothing is rare any more, the next read is hot.
  #[inline(always)]
  fn heat(&mut self) {
    let c = &mut self.cold;
    if c.open == back::Level::NONE
      && c.is_final
      // The hot path writes neither, and both are so behind its reads.
      && c.empties == Empties::NONE
      && c.empties_before == Empties::NONE
      && c.window.is_empty()
      && !c.lost
    {
      self.fuel += mem::take(&mut c.hold);
    }
  }

  /// Pays for one scan on the cold path. `false`: the budget is spent.
  fn pay(&mut self) -> bool {
    self.cool();
    if self.cold.hold == 0 {
      if self.cold.items != usize::MAX {
        return false;
      }
      // No limit, and more scans than a `usize` counts.
      self.cold.hold = usize::MAX;
    }
    self.cold.hold -= 1;
    true
  }

  fn spent_at(&self, at: Offset<'inp, C>) -> Halt<Offset<'inp, C>> {
    let limit = shown(self.cold.items as u64);
    Halt::Budget { at, limit }
  }

  /// Stops the parse: nobody can pay for the scan at `at`.
  #[cold]
  fn over_budget(&mut self, at: Offset<'inp, C>) -> FailureOf<'inp, C> {
    self.stop_with(self.spent_at(at))
  }

  /// The budget is spent, so nothing more is read. But the end of the source is no item, and where more
  /// may come nobody knows yet what the last one is: so one scan may ask what stands here, once a
  /// parse.
  fn may_probe(&mut self) -> bool {
    !mem::replace(&mut self.cold.probed, true)
  }

  #[cold]
  fn read_beyond(&mut self) {
    let at = self.end.clone();
    let mut halt = self.spent_at(at.clone());
    if self.may_probe() {
      self.aside.clear();
      let scan = self.scan();
      let waits = self.waits(&scan);
      if waits {
        halt = Halt::Incomplete { at };
      }
      self.cold.probed = !waits && !matches!(scan, Scan::End { .. });
      if !waits && !self.cold.probed {
        return self.settle(scan);
      }
      self.state = self.before.1.clone();
      self.aside.clear();
    }
    self.halt(halt);
  }

  /// The end is no item: finding it costs nothing.
  #[inline]
  fn refund(&mut self) {
    if self.head == Head::End {
      self.cold.hold += 1;
    }
  }

  /// How many items were read, tokens and refused texts alike. The end of the source is none, and
  /// neither is what stopped the parse.
  ///
  /// An item is paid for once. After a rollback it comes again for nothing, also when a branch had
  /// taken the token itself out and it is lexed again. Two things are read anew, and paid for again:
  /// what the [memory](Context::Memory) did not keep, and what was read in another state of the lexer.
  #[inline]
  pub const fn spent(&self) -> usize {
    self
      .cold
      .items
      .wrapping_sub(self.fuel)
      .wrapping_sub(self.cold.hold)
  }

  /// How many of [`spent`](Self::spent)'s scans only a [look-ahead](Self::look_ahead) has wanted so
  /// far.
  ///
  /// So `spent() - look_ahead_spent()` is at any moment what the same parse would have spent without
  /// its look-aheads: its own reads, and its kept and its refused attempts alike.
  ///
  /// What a look-ahead has scanned stays in the memory. When the parse comes to such an item it takes
  /// it over without a scan, and the count goes down by one. An item that the parse never comes to, or
  /// that the memory had no room for, stays in the count.
  ///
  /// So the difference is exact as long as the memory has room for all that is read. Once it has
  /// [refused](Self::refused_items) an item, what a look-ahead has put there may change which items the
  /// parse has to lex again.
  ///
  /// The count moves when a look-ahead ends and not while it reads, and one inside of another is
  /// counted once. A look-ahead that meets a [stop](Halt) stops the parse, and then nothing is
  /// promised.
  #[inline]
  pub const fn look_ahead_spent(&self) -> usize {
    self.cold.looked
  }

  /// How often the window's [memory](Context::Memory) refused an item, because it was full or because
  /// there was no more memory.
  ///
  /// A refused item is lexed again if it is wanted again, and paid for again. So this says nothing about
  /// the answer, but something about the time, and why a [budget](Limits::items) was spent so soon: over
  /// a memory that is large enough it stays zero. [`parse_in`](crate::parse::parse_in) gives it back with the
  /// other [`Parts`].
  #[inline]
  pub const fn refused_items(&self) -> u64 {
    self.cold.refused
  }

  /// How many items were read under a checkpoint so far, tokens and refused texts, as often as somebody
  /// read them: one that a look has given back or walked over, too. Neither the end of the source is one,
  /// nor a read that a stop has met. Without a checkpoint they are not counted.
  #[inline]
  pub(crate) const fn reads(&self) -> u64 {
    self.cold.next.wrapping_add(self.cold.gone_back)
  }

  // ── the window ──────────────────────────────────────────────────────────────────────────────

  /// Nobody can go back any more: what lies before the next item goes.
  #[inline(always)]
  fn forget_behind(&mut self) {
    self.forget_before(self.cold.next);
  }

  /// What the window holds in front of the item of this number goes.
  #[inline(always)]
  fn forget_before(&mut self, number: u64) {
    let c = &mut self.cold;
    while c.first < number && !c.window.is_empty() {
      // The number first: a token whose `Drop` panics leaves a window that is right.
      c.first += 1;
      drop(c.window.pop_front());
    }
    if c.unmet < c.first {
      c.unmet_goes_with_the_window();
    }
  }

  /// Gives the next item from the window, if it is there. It was paid for when it was scanned.
  fn replay(&mut self) -> bool {
    let c = &mut self.cold;
    let (number, looks) = (c.next, c.looking != 0);
    let slot = if c.open == back::Level::NONE && c.first == number {
      // Nobody comes back for it.
      let slot = c.window.pop_front();
      c.first += u64::from(slot.is_some());
      slot
    } else {
      let slot = c.slot(number);
      slot.map(|slot| Slot {
        what: slot.what,
        start: slot.start.clone(),
        end: slot.end.clone(),
        state: slot.state.clone(),
        had_aside: slot.had_aside,
        aside: slot.hand_out(looks),
      })
    };
    let Some(Slot {
      what,
      start,
      end,
      state,
      had_aside,
      aside,
    }) = slot
    else {
      return false;
    };
    if number >= c.unmet && !looks {
      c.meet(number, what == What::End);
    }
    c.lost = had_aside && aside.is_empty();
    c.next += 1;
    c.empties_before = c.empties;
    if what == What::End {
      c.gone_back = c.gone_back.wrapping_sub(1);
    } else {
      c.empties = c.empties.then(&self.end, &end);
    }
    c.is_head_empty = matches!(what, What::Token(_)) && c.empties != Empties::NONE;
    self.start = start;
    let before = (
      mem::replace(&mut self.end, end),
      mem::replace(&mut self.state, state),
    );
    let old = (
      mem::replace(&mut self.before, before),
      mem::replace(&mut self.aside, aside),
    );
    if what == What::Error && self.cold.lost {
      self.recall();
    }
    self.place(what);
    drop(old);
    true
  }

  /// What was read behind the next item goes, and the head was given back: a parser that goes on
  /// from here reads it again. The items go before the numbers change: the `Drop` of a token may
  /// panic, and what is left has to be in its place then.
  ///
  /// In a look-ahead they stay: the parse comes back to them.
  fn forget_ahead(&mut self) {
    let c = &mut self.cold;
    if c.looking != 0 && c.branch == c.home && c.away.is_none() && !c.window.is_empty() {
      c.away = Some(mem::replace(&mut c.first, AWAY));
    }
    if c.away.is_some() {
      return self.aside.clear();
    }
    let keep = c.next.saturating_sub(c.first) as usize;
    c.window.truncate(keep);
    c.unmet = if c.looking != 0 {
      c.unmet.min(c.next)
    } else {
      NOBODY
    };
    if keep == 0 {
      c.first = c.next;
    }
    self.aside.clear();
  }

  /// The slot of the last item that was read, if the window holds it.
  #[inline]
  fn last_slot(&mut self) -> Option<&mut Slot<'inp, LexerOf<'inp, C>>> {
    let last = self.cold.next.checked_sub(1)?;
    self.cold.slot(last)
  }

  /// What the last item left aside and nobody took goes back to its slot. Gives what found no place.
  #[must_use = "it is dropped once the input is whole"]
  fn give_back(&mut self) -> AsideOf<'inp, C> {
    if self.aside.is_empty() {
      return Aside::Empty;
    }
    let aside = self.aside.take();
    self.cold.give_to(self.cold.next, aside)
  }

  /// Gets what the head left aside once more: from its slot, if nobody took it out, or by another
  /// scan. That one costs nothing: the item was paid for when it was read first.
  #[cold]
  #[inline(never)]
  fn recall(&mut self) {
    let looks = self.cold.looking != 0;
    let slot = self.last_slot().filter(|slot| !slot.aside.is_empty());
    self.aside = match slot {
      Some(slot) => slot.hand_out(looks),
      None => {
        let (at, mut state) = self.before.clone();
        let mut aside = Aside::Empty;
        let _ = LexerOf::<'inp, C>::scan(self.src, at, &mut state, &mut aside, &mut self.scratch);
        aside
      }
    };
    self.cold.lost = false;
  }

  /// How many empty tokens were taken so far.
  #[inline]
  fn empties_taken(&self) -> u32 {
    let is_taken = self.cold.is_head_empty && !matches!(self.head, Head::Token(_));
    let taken = self.cold.empties_taken;
    taken.wrapping_add(u32::from(is_taken))
  }

  /// Another token is read: the last one is gone.
  #[inline]
  fn count_the_empty(&mut self) {
    self.cold.empties_taken = self.empties_taken();
    self.cold.is_head_empty &= matches!(self.head, Head::Token(_));
  }

  /// The head is as good as unread again: the place before it is where the next scan starts.
  fn unread(&mut self) {
    match self.head {
      Head::Token(_) | Head::End => {
        let gone = self.give_back();
        (self.end, self.state) = self.before.clone();
        self.cold.empties = self.cold.empties_before;
        self.cold.is_head_empty = false;
        self.cold.next -= 1;
        self.cold.gone_back = self.cold.gone_back.wrapping_add(1);
        self.cold.lost = false;
        self.head = Head::Unread;
        drop(gone);
      }
      Head::Broken => {
        self.head = Head::Unread;
        self.cold.stop = None;
        drop((self.cold.failure.take(), self.cold.limit.take()));
      }
      Head::Unread => {}
    }
  }
}

impl<'inp, C: Context<'inp>> Cold<'inp, C> {
  /// The item of this number, if the window holds it.
  #[inline]
  fn slot(&mut self, number: u64) -> Option<&mut Slot<'inp, LexerOf<'inp, C>>> {
    let place = number.checked_sub(self.first)?;
    if place < self.window.len() as u64 {
      self.window.get_mut(place as usize)
    } else {
      None
    }
  }

  /// The window has let go of items that only a look-ahead had read: the parse comes to none of them.
  #[cold]
  fn unmet_goes_with_the_window(&mut self) {
    self.unmet = self.unmet.max(self.first);
    if self.unmet >= self.first + self.window.len() as u64 {
      self.unmet = NOBODY;
    }
  }

  /// The parse comes to an item that only a look-ahead has read. The end of the source is none: to
  /// find it costs nothing.
  #[cold]
  fn meet(&mut self, number: u64, is_end: bool) {
    self.looked -= usize::from(!is_end);
    let behind = self.first + self.window.len() as u64;
    self.unmet = if number + 1 == behind {
      NOBODY
    } else {
      number + 1
    };
  }

  /// `aside` is what the item before `next` left and nobody took: it goes back to its slot. Gives
  /// what has no place there, or had the place before.
  ///
  /// A look-ahead reads copies, and the slot has what the parse finds there. So only what was given
  /// away before goes in.
  #[cold]
  fn give_to(&mut self, next: u64, aside: AsideOf<'inp, C>) -> AsideOf<'inp, C> {
    let looks = self.looking != 0;
    let Some(slot) = next.checked_sub(1).and_then(|last| self.slot(last)) else {
      return aside;
    };
    if looks && !slot.aside.is_empty() {
      return aside;
    }
    mem::replace(&mut slot.aside, aside)
  }
}

impl<'inp, L: Lexer<'inp>> Slot<'inp, L> {
  /// Hands out what lies aside here. A look-ahead gets a copy: what the parse finds here stays for the
  /// parse.
  fn hand_out(&mut self, looks: bool) -> Aside<L::Token, LexErrorOf<'inp, L>> {
    if looks {
      self.aside.clone()
    } else {
      self.aside.take()
    }
  }
}

/// What a traced parse shows of its input.
#[cfg(feature = "trace")]
impl<'inp, C: Context<'inp>> Input<'inp, C> {
  pub(crate) const fn trace_depth(&self) -> usize {
    self.cold.depth
  }

  pub(crate) const fn trace_depth_mut(&mut self) -> &mut usize {
    &mut self.cold.depth
  }

  pub(crate) const fn tracer(&self) -> Option<&'inp dyn crate::trace::Tracer> {
    self.cold.tracer
  }

  /// What was read into the head.
  fn trace_head(&self) -> impl fmt::Display + '_ {
    fmt::from_fn(|f| match self.head {
      Head::Token(kind) => write!(f, "next {kind:?} {:?}..{:?}", self.start, self.end),
      Head::End => write!(f, "next: the end"),
      Head::Unread => write!(f, "next: nothing"),
      Head::Broken => match self.stopped() {
        Some(halt) => write!(f, "stop: {halt}"),
        None => write!(f, "the emitter ends the parse"),
      },
    })
  }
}

impl<'inp, C: Context<'inp>> fmt::Debug for Input<'inp, C> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Input")
      .field("head", &self.head)
      .field("taken", &self.taken)
      .finish_non_exhaustive()
  }
}

#[cfg(any(all(test, feature = "std"), feature = "fuzz"))]
pub(super) mod oracle;
#[cfg(all(test, feature = "std"))]
mod tests;

#[cfg(test)]
mod auto_traits_test {
  use core::panic::UnwindSafe;

  use super::*;
  use crate::{Fatal, FatalContext, ScanLookahead, SimpleSpan, Token};

  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  struct Tok;

  impl Token<'_> for Tok {
    type Kind = char;
    type Error = ();
    const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;
    fn kind(&self) -> char {
      ' '
    }
    fn is_trivia(&self) -> bool {
      false
    }
  }

  struct Lex;

  impl<'inp> Lexer<'inp> for Lex {
    type Offset = usize;
    type Source = str;
    type Token = Tok;
    type State = ();
    type Scratch = ();
    type Span = SimpleSpan;

    fn scan(
      _: &'inp str,
      at: usize,
      (): &mut (),
      _: &mut Aside<Tok, ()>,
      (): &mut (),
    ) -> Scan<char> {
      Scan::End { at }
    }

    fn token(_: char, _: &'inp str) -> Tok {
      Tok
    }
  }

  #[test]
  fn input_is_send_and_unwind_safe() {
    fn assert_auto<T: Send + UnwindSafe>() {}
    assert_auto::<Input<'static, FatalContext<'static, Lex, ()>>>();
    let _ = Input::<FatalContext<'_, Lex, ()>>::new("", Fatal);
  }
}
