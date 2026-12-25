//! The input against an oracle that keeps nothing and scans every place afresh.
//!
//! A program is a row of random operations. The oracle does each in the plainest way, over a place
//! and a mode, and answers have to agree: tokens, errors, stops, and what the emitter holds.

use core::cell::Cell;
use std::{
  format,
  panic::{AssertUnwindSafe, catch_unwind},
  rc::Rc,
  string::String,
  vec,
  vec::Vec,
};

use self::lexers::*;
use super::*;
use crate::{
  Span as _, Token as _,
  error::{TooFew, UnexpectedEot, UnexpectedToken},
  next::emitter::ReplaySafeEmitter,
  next::input::Balance,
  next::{
    alloc::DefaultAlloc,
    context::ParserContext,
    emitter::{Answer, Ending, Fatal},
    fuzz::{Coverage, Op},
  },
  parse::ParseAttempt,
  utils::Expected,
};

pub mod lexers;

#[cfg(test)]
mod tests;

type Off<S> = <S as Lexer<'static>>::Offset;
type Span<S> = <S as Lexer<'static>>::Span;
type Log<S> = Vec<(Span<S>, Oops)>;
type Cx<S, M, W> = ParserContext<'static, S, Oops, M, (), DefaultAlloc, W>;
type In<S, M, W> = Input<'static, Cx<S, M, W>>;
type Failed<S> = Failure<Oops, Off<S>>;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Oops {
  Lexer(usize),
  Unexpected(String),
  End,
  Skipped(usize),
  Own(u64),
  Warned(u64),
  Few(usize),
}

impl From<Bad> for Oops {
  fn from(bad: Bad) -> Self {
    Self::Lexer(bad.0)
  }
}

fn unexpected(found: &Lexeme, wanted: Option<K>) -> Oops {
  Oops::Unexpected(format!("{found:?} for {wanted:?}"))
}

impl<S> From<UnexpectedToken<'_, Lexeme, K, S>> for Oops {
  fn from(token: UnexpectedToken<'_, Lexeme, K, S>) -> Self {
    let wanted = match token.expected() {
      Some(Expected::One(kind)) => Some(*kind),
      _ => None,
    };
    unexpected(token.found().expect("the token"), wanted)
  }
}

impl<S> From<TooFew<S>> for Oops {
  fn from(few: TooFew<S>) -> Self {
    Self::Few(few.nums())
  }
}

impl<O> From<UnexpectedEot<O, (), K>> for Oops {
  fn from(_: UnexpectedEot<O, (), K>) -> Self {
    Self::End
  }
}

// ── the oracle ──

#[derive(Debug, Clone, PartialEq, Eq)]
enum Seen<O> {
  Token(Lexeme, O, O),
  End(O),
  Fail(Failure<Oops, O>),
}

impl<O> Seen<O> {
  /// Nothing comes behind the end or a stop.
  const fn is_last(&self) -> bool {
    matches!(self, Self::End(_) | Self::Fail(Failure::Halt(_)))
  }

  fn kind(&self) -> Option<K> {
    match self {
      Self::Token(token, ..) => Some(token.kind()),
      _ => None,
    }
  }
}

/// What a read found, and the place behind it.
type Read<S> = (Seen<Off<S>>, Off<S>, Mode);

/// The reason of an emitter that holds enough.
const ENOUGH: u32 = 100;

/// How an emitter treats what it is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Manner {
  /// It keeps it.
  keeps: bool,
  /// It ends the parse with an error.
  ends: bool,
  /// It stops the parse once it holds so many.
  most: usize,
}

impl Manner {
  const GOES_ON: Self = Self {
    keeps: true,
    ends: false,
    most: usize::MAX,
  };
  const FATAL: Self = Self {
    keeps: false,
    ends: true,
    ..Self::GOES_ON
  };
  const SILENT: Self = Self {
    keeps: false,
    ..Self::GOES_ON
  };
}

/// The budget. An item is paid for when it is read first, and the items of a text come in one order:
/// so it is known by how many of them were read, wherever the parse went back to.
struct Purse {
  items: usize,
  paid: Cell<usize>,
  /// The memory keeps everything, and nobody has changed the lexer's state: then nothing is ever read
  /// again.
  exact: Cell<bool>,
}

impl Purse {
  fn new(items: usize, exact: bool) -> Rc<Self> {
    let (paid, exact) = (Cell::new(0), Cell::new(exact));
    Rc::new(Self { items, paid, exact })
  }
}

/// Where a parse stands, and nothing about how it came there.
struct Oracle<S: Subject> {
  src: &'static S::Source,
  whole: bool,
  manner: Manner,
  at: Off<S>,
  mode: Mode,
  /// How many items lie before the place. All places share the purse.
  number: usize,
  purse: Rc<Purse>,
  /// The borders of the last token taken.
  last: Off<S>,
  taken: Off<S>,
  log: Log<S>,
  /// A stop was met: from now on every read gives it.
  stopped: Option<Halt<Off<S>>>,
  /// It was the emitter that raised it, so it goes back with a branch.
  raised: bool,
  /// The last limit of the lexer's that was met.
  limit: Option<(Span<S>, Bad)>,
  /// The parse was stopped there, and the emitter ends the parse with the error: that is given first.
  waits: bool,
}

impl<S: Subject> Clone for Oracle<S> {
  fn clone(&self) -> Self {
    Self {
      src: self.src,
      whole: self.whole,
      manner: self.manner,
      at: self.at.clone(),
      mode: self.mode,
      number: self.number,
      purse: self.purse.clone(),
      last: self.last.clone(),
      taken: self.taken.clone(),
      log: self.log.clone(),
      stopped: self.stopped.clone(),
      raised: self.raised,
      limit: self.limit.clone(),
      waits: self.waits,
    }
  }
}

impl<S: Subject> Oracle<S> {
  /// Nothing stops the parse any more.
  fn goes_on(&mut self) {
    (self.stopped, self.raised, self.waits) = (None, false, false);
  }

  /// Tells something that is no error, and gives what the emitter answers.
  fn note(&mut self, span: Span<S>, what: Oops) -> Result<(), Failed<S>> {
    if self.manner.keeps {
      self.log.push((span, what));
    }
    if self.log.len() < self.manner.most {
      return Ok(());
    }
    Err(Failure::Halt(Halt::stopped(self.taken.clone(), ENOUGH)))
  }

  fn tell(&mut self, span: Span<S>, error: Oops) -> Result<(), Failed<S>> {
    self.note(span, error.clone())?;
    if self.manner.ends {
      return Err(Failure::Error(error));
    }
    Ok(())
  }

  /// The parse is stopped at a limit of the lexer's, and the emitter is told which one. All that it
  /// can do about that is to have the error given first.
  fn tell_the_limit(&mut self) {
    if let (Some(Halt::Lexer { .. }), Some((span, bad))) = (&self.stopped, self.limit.clone()) {
      let _ = self.note(span, bad.into());
      self.waits = self.manner.ends;
    }
  }
  fn halt(&self, halt: Halt<Off<S>>) -> Read<S> {
    (Seen::Fail(Failure::Halt(halt)), self.at.clone(), self.mode)
  }

  /// Pays for the item at the place, or says that the budget is spent.
  fn pay(&self) -> Option<Read<S>> {
    let Purse { items, paid, exact } = &*self.purse;
    if !exact.get() || self.number < paid.get() {
      return None;
    }
    if paid.get() < *items {
      paid.set(paid.get() + 1);
      return None;
    }
    let (at, limit) = (self.at.clone(), shown(*items as u64));
    Some(self.halt(Halt::Budget { at, limit }))
  }

  /// The item at the place, and the place behind it. Errors on the way are told.
  fn read(&mut self) -> Read<S> {
    if mem::take(&mut self.waits)
      && let Some((_, bad)) = self.limit.clone()
    {
      let error = Failure::Error(bad.into());
      return (Seen::Fail(error), self.at.clone(), self.mode);
    }
    if let Some(halt) = self.stopped.clone() {
      return self.halt(halt);
    }
    let len = self.src.len();
    loop {
      let (mut mode, mut out, mut scratch) = (self.mode, Aside::Empty, S::Scratch::default());
      let scan = S::scan(self.src, self.at.clone(), &mut mode, &mut out, &mut scratch);
      let held_back = |end: &Off<S>, read: ReadFrontier<Off<S>>| {
        !self.whole
          && match read {
            ReadFrontier::SpanEnd => *end >= len,
            ReadFrontier::ReadTo(at) => at >= len,
            ReadFrontier::Unbounded => true,
          }
      };
      let (kind, start, end, read) = match scan {
        Scan::Token { kind, start, end } => (Some(kind), start, end, ReadFrontier::SpanEnd),
        Scan::Looked {
          kind,
          start,
          end,
          read,
        } => (Some(kind), start, end, read),
        Scan::Error { start, end, read } => (None, start, end, read),
        Scan::End { at } if self.whole => return (Seen::End(at), self.at.clone(), self.mode),
        Scan::End { .. } => {
          return self.halt(Halt::Incomplete {
            at: self.at.clone(),
          });
        }
        Scan::Halt { end, read, .. } if held_back(&end, read.clone()) => {
          return self.halt(Halt::Incomplete {
            at: self.at.clone(),
          });
        }
        Scan::Halt { start, end, .. } => {
          let is_over = self.number >= self.purse.paid.get().max(self.purse.items);
          if self.purse.exact.get() && is_over {
            return self.pay().expect("nothing is left");
          }
          let Aside::Error(bad) = out else {
            unreachable!()
          };
          let span = S::span(self.src, start.clone(), end);
          self.goes_on();
          (self.stopped, self.limit) = (Some(Halt::Lexer { at: start }), Some((span, bad)));
          self.tell_the_limit();
          return self.read();
        }
      };
      if held_back(&end, read) {
        return self.halt(Halt::Incomplete {
          at: self.at.clone(),
        });
      }
      if let Some(spent) = self.pay() {
        return spent;
      }
      let Some(kind) = kind else {
        let Aside::Error(bad) = out else {
          unreachable!()
        };
        (self.at, self.mode) = (end.clone(), mode);
        self.number += 1;
        match self.tell(S::span(self.src, start, end.clone()), bad.into()) {
          Ok(()) => continue,
          Err(Failure::Halt(halt)) => {
            (self.stopped, self.raised) = (Some(halt.clone()), true);
            return self.halt(halt);
          }
          Err(failure) => return (Seen::Fail(failure), end, mode),
        }
      };
      let token = match out {
        Aside::Token(token) => token,
        _ => S::token(kind, text(self.src, &start, &end)),
      };
      return (Seen::Token(token, start, end.clone()), end, mode);
    }
  }

  /// Everything from here to the end or the first stop.
  fn rest(&self) -> Vec<Seen<Off<S>>> {
    let mut me = self.clone();
    let mut all = vec![];
    loop {
      let (seen, at, mode) = me.read();
      let done = seen.is_last();
      all.push(seen);
      if done {
        return all;
      }
      if let Some(Seen::Token(..)) = all.last() {
        me.number += 1;
      }
      (me.at, me.mode) = (at, mode);
    }
  }
}

// ── the emitters ──

/// Keeps what it is told; each of its methods is a hook of the user's. It may end the parse with each
/// error, or stop it once it holds enough.
struct Hooked<S: Subject, const ENDS: bool = false, const MOST: usize = { usize::MAX }>(Log<S>);

impl<S: Subject, const ENDS: bool, const MOST: usize> Hooked<S, ENDS, MOST> {
  fn note(&mut self, span: Span<S>, what: Oops) -> Answer<Oops> {
    self.0.push((span, what));
    hook();
    if self.0.len() < MOST {
      return Ok(());
    }
    Err(Ending::Stopped(ENOUGH))
  }

  fn tell(&mut self, span: Span<S>, error: Oops) -> Answer<Oops> {
    self.note(span, error.clone())?;
    if ENDS { Err(error.into()) } else { Ok(()) }
  }
}

impl<S: Subject, const ENDS: bool, const MOST: usize> Emitter<'static, S, Oops>
  for Hooked<S, ENDS, MOST>
{
  type Mark = usize;

  fn token(&mut self, _: K, _: &Off<S>, _: &Off<S>) {
    hook();
  }

  fn mark(&mut self) -> usize {
    hook();
    self.0.len()
  }

  fn rewind(&mut self, _: &Off<S>, mark: usize) {
    self.0.truncate(mark);
    hook();
  }

  fn error(&mut self, span: Span<S>, error: Oops) -> Answer<Oops> {
    self.tell(span, error)
  }

  fn lexer_error(&mut self, span: Span<S>, error: Bad) -> Answer<Oops> {
    self.tell(span, error.into())
  }

  fn warning(&mut self, span: Span<S>, warning: Oops) -> Answer<Oops> {
    self.note(span, warning)
  }

  fn skipped(&mut self, span: Span<S>, tokens: usize) -> Answer<Oops> {
    self.note(span, Oops::Skipped(tokens))
  }
}

impl<S: Subject, const ENDS: bool, const MOST: usize> ReplaySafeEmitter for Hooked<S, ENDS, MOST> {}

/// A memory that the programs run over.
pub trait Window<S: Subject>: Memory<Slot<'static, S>> + NewIn<DefaultAlloc> + 'static {}

impl<S: Subject, W: Memory<Slot<'static, S>> + NewIn<DefaultAlloc> + 'static> Window<S> for W {}

/// What an emitter holds, for the oracle to look at.
trait Holds<S: Subject>: Emitter<'static, S, Oops> + 'static {
  const MANNER: Manner;
  fn new() -> Self;
  fn log(&self) -> Option<&Log<S>>;
}

impl<S: Subject, const ENDS: bool, const MOST: usize> Holds<S> for Hooked<S, ENDS, MOST> {
  const MANNER: Manner = Manner {
    keeps: true,
    ends: ENDS,
    most: MOST,
  };

  fn new() -> Self {
    Self(vec![])
  }

  fn log(&self) -> Option<&Log<S>> {
    Some(&self.0)
  }
}

impl<S: Subject> Holds<S> for Fatal {
  const MANNER: Manner = Manner::FATAL;

  fn new() -> Self {
    Self
  }

  fn log(&self) -> Option<&Log<S>> {
    None
  }
}

// ── the programs ──

/// The budget is spent: the program ends. Did a read find that, or only a look from afar?
struct Spent {
  stopped: bool,
}

struct Point<S: Subject> {
  id: SessionPointId<'static>,
  made: u64,
  place: (Oracle<S>, Option<Read<S>>),
}

struct Model<S: Subject> {
  oracle: Oracle<S>,
  /// The oracle's head: was it read, so that its errors are told?
  read: Option<Read<S>>,
  /// Places where a hook that panics may leave the input: each open checkpoint, and where an
  /// operation was about to go.
  places: Vec<Oracle<S>>,
  /// How many places there were when something began that a panic takes back as a whole.
  whole: Option<usize>,
  /// The stop that was met before the last operation.
  met_before: Option<Halt<Off<S>>>,
  points: Vec<Point<S>>,
  /// Numbers for whatever can be gone back to.
  made: u64,
  /// The guards and expressions that are open, and the savepoints and raw checkpoints.
  guards: Vec<u64>,
  by_hand: Vec<u64>,
  /// Those of the two that are no checkpoints: nothing is kept for them.
  no_checkpoints: Vec<u64>,
  /// Several tokens are being taken at once.
  accepting: bool,
  /// How many levels can still be opened.
  levels: usize,
  most_levels: usize,
  budget: bool,
  bomb: bool,
  /// Raw checkpoints are settled in no order: then there are no points.
  raw: bool,
  /// Raw checkpoints that are open. A panic drops them, and nobody settles them then.
  saves: usize,
  /// What was done.
  coverage: Coverage,
}

type Step = Result<(), Spent>;

impl<S: Subject> Model<S> {
  fn new(src: &'static S::Source, whole: bool, manner: Manner, purse: Rc<Purse>) -> Self {
    let at = Off::<S>::default();
    Self {
      oracle: Oracle {
        src,
        whole,
        manner,
        at: at.clone(),
        mode: Mode::default(),
        number: 0,
        purse,
        last: at.clone(),
        taken: at,
        log: vec![],
        stopped: None,
        raised: false,
        limit: None,
        waits: false,
      },
      read: None,
      places: vec![],
      whole: None,
      met_before: None,
      points: vec![],
      made: 0,
      guards: vec![],
      by_hand: vec![],
      no_checkpoints: vec![],
      accepting: false,
      levels: usize::MAX,
      most_levels: usize::MAX,
      budget: false,
      bomb: false,
      raw: false,
      saves: 0,
      coverage: Coverage::new(),
    }
  }

  fn did(&mut self, op: Op) {
    self.coverage.mark(op);
  }

  fn head(&mut self) -> Seen<Off<S>> {
    let read = self.read.get_or_insert_with(|| self.oracle.read());
    read.0.clone()
  }

  /// A failure that is an error was told: the stream goes on behind it.
  fn told(&mut self, seen: &Seen<Off<S>>) {
    if let Seen::Fail(Failure::Error(_)) = seen {
      self.read = None;
    }
  }

  fn take(&mut self) -> Lexeme {
    let Some((Seen::Token(token, start, end), at, mode)) = self.read.take() else {
      unreachable!()
    };
    (self.oracle.at, self.oracle.mode) = (at, mode);
    (self.oracle.last, self.oracle.taken) = (start, end);
    self.oracle.number += 1;
    token
  }

  /// The head's kind, or `None` at the end. A failure is told.
  fn look(&mut self) -> Result<Option<K>, Failed<S>> {
    let head = self.head();
    self.told(&head);
    match head {
      Seen::Fail(failure) => Err(failure),
      head => Ok(head.kind()),
    }
  }

  fn tell(&mut self, span: Span<S>, error: Oops) -> Result<(), Failed<S>> {
    let answer = self.oracle.tell(span, error);
    self.heed(answer)
  }

  fn note(&mut self, span: Span<S>, what: Oops) -> Result<(), Failed<S>> {
    let answer = self.oracle.note(span, what);
    self.heed(answer)
  }

  /// If the emitter stops the parse, it is stopped. One that is stopped already keeps its stop.
  fn heed(&mut self, answer: Result<(), Failed<S>>) -> Result<(), Failed<S>> {
    let Err(Failure::Halt(halt)) = answer else {
      return answer;
    };
    if let Some(met) = self.met() {
      return Err(Failure::Halt(met));
    }
    let failure = self.stop(halt);
    self.oracle.raised = true;
    Err(failure)
  }

  fn place(&self) -> (Oracle<S>, Option<Read<S>>) {
    (self.oracle.clone(), self.read.clone())
  }

  /// The stop that was met, if there was one.
  fn met(&self) -> Option<Halt<Off<S>>> {
    match &self.read {
      Some((Seen::Fail(Failure::Halt(halt)), ..)) => Some(halt.clone()),
      _ => self.oracle.stopped.clone(),
    }
  }

  /// Where the parse stands, with the stop that it has met.
  fn stands(&self) -> Oracle<S> {
    Oracle {
      stopped: self.met(),
      ..self.oracle.clone()
    }
  }

  /// Goes back to `place`. A stop that was met since then stays, unless the emitter raised it. A limit
  /// of the lexer's is told again: what was told of it is gone.
  fn go_back(&mut self, place: (Oracle<S>, Option<Read<S>>)) {
    let met = if self.oracle.raised { None } else { self.met() };
    let limit = self.oracle.limit.take();
    (self.oracle, self.read) = place;
    if let Some(met) = met
      && self.met().as_ref() != Some(&met)
    {
      self.stop(met);
      self.oracle.limit = limit;
      self.oracle.tell_the_limit();
    }
  }

  /// Stops the parse.
  fn stop(&mut self, halt: Halt<Off<S>>) -> Failed<S> {
    self.oracle.goes_on();
    (self.oracle.stopped, self.read) = (Some(halt.clone()), None);
    Failure::Halt(halt)
  }

  /// The budget is spent, and the oracle does not know when: that ends the program.
  fn is_spent<T>(&self, mine: &Result<T, Failed<S>>) -> bool {
    let is_exact = self.oracle.purse.exact.get();
    self.budget && !is_exact && matches!(mine, Err(Failure::Halt(Halt::Budget { .. })))
  }

  /// Both sides answer the same.
  fn agree<T: PartialEq + fmt::Debug>(
    &self,
    mine: Result<T, Failed<S>>,
    theirs: Result<T, Failed<S>>,
  ) -> Step {
    if self.is_spent(&mine) {
      return Err(Spent { stopped: true });
    }
    assert_eq!(mine, theirs);
    Ok(())
  }

  fn span(&self, start: Off<S>, end: Off<S>) -> Span<S> {
    S::span(self.oracle.src, start, end)
  }

  fn since(&self, start: &Off<S>) -> Off<S> {
    self.oracle.taken.clone().max(start.clone())
  }

  fn steps<M, W>(&mut self, inp: &mut In<S, M, W>, rng: &mut Rng, depth: u32) -> Step
  where
    M: Holds<S>,
    W: Window<S>,
  {
    for _ in 0..rng.below(7) {
      self.step(inp, rng, depth + 1)?;
    }
    Ok(())
  }

  fn step<M, W>(&mut self, inp: &mut In<S, M, W>, rng: &mut Rng, depth: u32) -> Step
  where
    M: Holds<S>,
    W: Window<S>,
  {
    // Kept when a panic passes: the operation may not have begun.
    self.places.push(self.stands());
    self.met_before = self.met();
    self.op(inp, rng, depth)?;
    self.places.pop();
    assert_eq!(inp.points(), self.points.len());
    assert_eq!(inp.is_final(), self.oracle.whole);
    assert!(is_hot_by_right(inp), "a hot read would miss something");
    let last = self.span(self.oracle.last.clone(), self.oracle.taken.clone());
    assert_eq!(inp.span(), last, "the last token taken");
    if self.met().is_some()
      && let Some(log) = inp.emitter().log()
    {
      assert_eq!(
        log, &self.oracle.log,
        "a parse that was stopped has told why"
      );
    }
    let purse = &self.oracle.purse;
    if purse.exact.get() && !self.bomb {
      assert_eq!(inp.spent(), purse.paid.get(), "each item is paid for once");
    }
    Ok(())
  }

  fn op<M, W>(&mut self, inp: &mut In<S, M, W>, rng: &mut Rng, depth: u32) -> Step
  where
    M: Holds<S>,
    W: Window<S>,
  {
    let op = rng.below(40);
    if std::env::var_os("TOKORA_SEED").is_some() {
      let indent = 2 * depth as usize;
      let cold = &inp.cold;
      std::eprintln!(
        "{:indent$}{op} spent {}, paid {} of {} at {:?} {:?} | {inp:?} window {}..{} of {}, {:?} open",
        "",
        inp.spent(),
        self.oracle.purse.paid.get(),
        self.oracle.number,
        self.oracle.at,
        self.read,
        cold.first.wrapping_sub(FIRST) as i64,
        cold.next.wrapping_sub(FIRST) as i64,
        cold.window.len(),
        cold.open,
      );
    }
    let kind = rng.pick(&[
      K::Name,
      K::Str,
      K::Half,
      K::Dedent,
      K::OtherHalf,
      K::Close,
      K::Int,
    ]);
    match op {
      0 | 1 => {
        self.did(Op::Peek);
        let theirs = self.look();
        self.agree(real(|| inp.peek()), theirs)
      }
      2..=6 => {
        self.did(Op::Next);
        let head = self.head();
        let theirs = self.look().map(|kind| kind.map(|_| self.take()));
        let mine = real(|| inp.next());
        if let (Ok(Some(mine)), Seen::Token(_, start, end)) = (&mine, head) {
          assert_eq!(mine.span, self.span(start, end));
        }
        self.agree(mine.map(|token| token.map(|token| token.data)), theirs)
      }
      7 | 8 => {
        self.did(Op::Eat);
        let theirs = self.look().map(|head| {
          let is = head == Some(kind);
          if is {
            self.take();
          }
          is
        });
        self.agree(real(|| inp.eat(kind)).map(|span| span.is_some()), theirs)
      }
      9 => {
        self.did(Op::Expect);
        let theirs = self.look().and_then(|head| match head {
          Some(head) if head == kind => {
            self.take();
            Ok(())
          }
          Some(_) => {
            let Some((Seen::Token(found, ..), ..)) = &self.read else {
              unreachable!()
            };
            Err(Failure::Error(unexpected(found, Some(kind))))
          }
          None => Err(Failure::Error(Oops::End)),
        });
        self.agree(real(|| inp.expect(kind)).map(drop), theirs)
      }
      10 | 11 => self.further(inp, rng),
      12 => {
        self.did(Op::SetState);
        assert_eq!(*inp.state(), self.oracle.mode);
        let mode = Mode {
          raw: rng.below(2) == 0,
          ..self.oracle.mode
        };
        // Another state mends what the lexer did, and nothing else.
        let stays = self
          .met()
          .filter(|halt| matches!(halt, Halt::Depth { .. } | Halt::Stopped { .. }));
        let after = Oracle {
          mode,
          raised: self.oracle.raised && stays.is_some(),
          stopped: stays,
          waits: false,
          ..self.oracle.clone()
        };
        self.places.push(after.clone());
        self.oracle.purse.exact.set(false);
        if rng.below(2) == 0 {
          real(|| inp.set_state(mode));
        } else {
          real(|| *inp.state_mut() = mode);
        }
        self.places.pop();
        (self.oracle, self.read) = (after, None);
        Ok(())
      }
      13..=16 if depth < 4 => self.guard(inp, rng, depth),
      17 | 18 if depth < 4 => {
        // `real` is around each call, so that the steps inside are told apart.
        if rng.below(3) == 0 {
          self.stacked(
            || real(|| inp.begin_stacked_with::<Commit>()),
            true,
            rng,
            depth,
          )
        } else {
          self.stacked(|| real(|| inp.begin_stacked()), false, rng, depth)
        }
      }
      19 if depth < 4 => {
        let made = self.begin();
        self.by_hand.push(made);
        let place = self.place();
        self.saves += 1;
        let to = real(|| inp.save());
        self.steps(inp, rng, depth)?;
        self.saves -= 1;
        let back = rng.below(2) == 0;
        if !self.by_hand.contains(&made) {
          // An older point was gone back to. What is left of it changes nothing.
          if back {
            real(|| inp.commit(to));
          } else {
            self.is_stale(rng, || inp.restore(to));
          }
          self.places.pop();
          return Ok(());
        }
        if back {
          self.did(Op::Restore);
          real(|| inp.restore(to));
        } else {
          self.did(Op::Commit);
          real(|| inp.commit(to));
        }
        self.end(made, back.then_some(place));
        Ok(())
      }
      20 if !self.raw => {
        self.did(Op::BeginPoint);
        self.made += 1;
        let (made, place) = (self.made, self.place());
        let id = real(|| inp.begin_point());
        self.points.push(Point { id, made, place });
        Ok(())
      }
      21 | 22 => {
        self.settle_point(inp, rng);
        Ok(())
      }
      23 => {
        self.did(Op::SkipWhile);
        let kinds = [kind, rng.pick(&KINDS), rng.pick(&KINDS)];
        let theirs = self.while_in(&kinds, usize::MAX).map(|tokens| tokens.len());
        self.accepting = true;
        let mine = real(|| inp.skip_while(|token| kinds.contains(&token.data.kind())));
        self.accepting = false;
        self.agree(mine, theirs)
      }
      24 | 25 => self.sync(inp, rng, kind),
      26 => {
        self.accepting = true;
        let out = self.folds(inp, rng, kind);
        self.accepting = false;
        out
      }
      27 => {
        self.did(Op::Here);
        let start = match self.head() {
          Seen::Token(_, start, _) => Ok(start),
          Seen::End(_) => Ok(self.oracle.taken.clone()),
          Seen::Fail(_) => self.look().map(|_| unreachable!()),
        };
        let mine = real(|| inp.here());
        if let (Ok(start), Ok(_)) = (&start, &mine) {
          let end = self.since(start);
          assert_eq!(
            inp.since(start.clone()),
            self.span(start.clone(), end.clone())
          );
          assert_eq!(inp.text_since(start), text(self.oracle.src, start, &end));
          assert_eq!(inp.offset(), self.oracle.taken);
        }
        self.agree(mine, start)
      }
      39 => {
        self.did(Op::Spanning);
        // A stop waits for whoever reads on, and is met there. An error is handed out.
        let place = match self.head() {
          Seen::Token(_, start, _) => Ok(start),
          Seen::End(_) | Seen::Fail(Failure::Halt(_)) => Ok(self.oracle.taken.clone()),
          Seen::Fail(Failure::Error(_)) => self.look().map(|_| unreachable!()),
        };
        let place = place.map(|at| {
          let end = self.since(&at);
          self.span(at, end)
        });
        let mine = real(|| inp.spanning(|_| Ok(()))).map(|it| it.span);
        if let Some(halt) = inp.stopped() {
          // A budget that is spent does not come out here, and the model has none.
          self.agree(
            Err(Failure::Halt(halt.clone())),
            Err::<(), _>(Failure::Halt(halt)),
          )?;
        }
        self.agree(mine, place)
      }
      34 | 35 => self.asks(inp, rng, kind),
      36 => {
        self.did(Op::Head);
        let theirs = self.head();
        let shown = self.look().map(|_| match theirs {
          Seen::Token(token, start, end) => Some((token, self.span(start, end))),
          _ => None,
        });
        let mine = match rng.below(5) {
          4 => real(|| inp.at(kind)).map(|is| {
            let shown = shown.clone().ok().flatten();
            assert_eq!(
              is,
              shown
                .as_ref()
                .is_some_and(|(token, _)| token.kind() == kind)
            );
            shown
          }),
          0 => real(|| inp.is_end()).map(|end| {
            assert_eq!(end, shown == Ok(None));
            shown.clone().ok().flatten()
          }),
          1 => real(|| inp.head_satisfies(|token| token.kind() == kind)).map(|is| {
            let shown = shown.clone().ok().flatten();
            assert_eq!(
              is,
              shown
                .as_ref()
                .is_some_and(|(token, _)| token.kind() == kind)
            );
            shown
          }),
          2 => real(|| inp.peek_head_map(|token| (token.data.clone(), token.span.clone()))),
          _ => real(|| {
            let head = inp.head()?;
            Ok(head.map(|head| (head.token(), head.span())))
          }),
        };
        self.agree(mine, shown)
      }
      37 => {
        let span = self.span(self.oracle.taken.clone(), self.oracle.taken.clone());
        let n = rng.below(100);
        self.places.push(self.oracle.clone());
        let (mine, theirs) = if n % 2 == 0 {
          self.did(Op::Warn);
          let theirs = self.note(span.clone(), Oops::Warned(n));
          (real(|| inp.warn(span, Oops::Warned(n))), theirs)
        } else {
          self.did(Op::Problem);
          let few = || TooFew::new(span.clone(), n as usize, 100);
          // Once the parse was stopped nothing is known to be wrong.
          let theirs = match self.met() {
            Some(halt) => Err(Failure::Halt(halt)),
            None => self.tell(span.clone(), few().into()),
          };
          (real(|| inp.problem(span.clone(), few())), theirs)
        };
        self.places.pop();
        self.agree(mine, theirs)
      }
      28 => {
        self.did(Op::Emit);
        let span = self.span(self.oracle.taken.clone(), self.oracle.taken.clone());
        let error = Oops::Own(rng.below(100));
        self.places.push(self.oracle.clone());
        let theirs = self.tell(span.clone(), error.clone());
        let mine = real(|| inp.emit(span, error));
        self.places.pop();
        self.agree(mine, theirs)
      }
      29 | 30 if depth < 4 => {
        let mut ended = Ok(());
        let deep = self.levels == 0;
        self.did(if deep { Op::TooDeep } else { Op::Descend });
        let theirs = if deep {
          let at = self.oracle.taken.clone();
          let limit = shown(self.most_levels as u64);
          Err(self.stop(Halt::Depth { at, limit }))
        } else {
          Ok(())
        };
        self.levels = self.levels.saturating_sub(1);
        // `real` is not around it, so that the steps inside are told apart.
        let mine = inp.descend(|inp| {
          ended = self.steps(inp, rng, depth);
          Ok(())
        });
        self.levels += usize::from(!deep);
        ended?;
        assert_eq!(inp.levels_left(), self.levels);
        self.agree(mine, theirs)
      }
      #[cfg(feature = "pratt")]
      32 if depth < 4 => {
        // `real` is not around it, so that the steps inside are told apart.
        let outer = self.whole;
        self.whole = outer.or(Some(self.places.len()));
        self.made += 1;
        let made = self.made;
        self.guards.push(made);
        self.no_checkpoints.push(made);
        let out = inp.whole(|inp| self.steps(inp, rng, depth));
        self.guards.retain(|open| *open < made);
        self.whole = outer;
        out
      }
      33 => {
        // By hand, a stop is lifted. One whose cause is still there comes again.
        let met = self.met();
        if met.is_some() {
          self.did(Op::LiftStop);
        }
        let lifted = inp.lift_stop();
        let spent = lifted
          .clone()
          .map_or(Ok(()), |halt| Err(Failure::Halt(halt)));
        if self.is_spent(&spent) {
          return Err(Spent { stopped: false });
        }
        assert_eq!(lifted, met);
        if met.is_some() {
          self.oracle.goes_on();
          self.read = None;
        }
        Ok(())
      }
      38 if depth < 4 => {
        let theirs = self.look();
        let mine = real(|| inp.peek());
        let is_there = matches!(mine, Ok(Some(_)));
        self.agree(mine, theirs)?;
        if !is_there {
          return Ok(());
        }
        let made = self.begin();
        self.by_hand.push(made);
        self.no_checkpoints.push(made);
        let (mut place, is_hot) = (self.place(), inp.fuel != 0);
        let to = real(|| inp.remember());
        self.steps(inp, rng, depth)?;
        if !self.by_hand.contains(&made) {
          // An older point was gone back to, and this place is none any more.
          self.places.pop();
          return Ok(());
        }
        let again = rng.below(2) == 0;
        if again {
          self.did(Op::Again);
          if self.met().is_some() {
            self.oracle.goes_on();
            self.read = None;
          }
          if is_hot {
            // It is lexed again, and what was paid for it was given back, for the head, too.
            self.oracle.purse.paid.set(place.0.number);
            place.1 = None;
          } else {
            // Who has kept what was read, if anybody: what was open before, and is not settled since.
            let points = self.points.iter().map(|point| &point.made);
            let mut open = points.chain(&self.guards).chain(&self.by_hand);
            if !open.any(|open| *open < made && !self.no_checkpoints.contains(open)) {
              self.oracle.purse.exact.set(false);
            }
          }
          real(|| inp.go_again(to));
        }
        self.end(made, again.then_some(place));
        Ok(())
      }
      31 if rng.below(8) == 0 => {
        self.did(Op::Stop);
        let at = self.oracle.taken.clone();
        let reason = rng.below(9) as u32;
        let theirs = self.stop(Halt::Stopped { at, reason });
        assert_eq!(inp.stop(reason), theirs);
        Ok(())
      }
      _ => self.log(inp),
    }
  }

  /// The next token is shown, or handed out to be given back, and taken if the answer is a yes.
  fn asks<M, W>(&mut self, inp: &mut In<S, M, W>, rng: &mut Rng, kind: K) -> Step
  where
    M: Holds<S>,
    W: Window<S>,
  {
    let way = rng.below(7);
    self.did(match way {
      0 => Op::TryExpect,
      1 => Op::TryExpectMap,
      2 | 3 => Op::TryExpectAndThen,
      4 => Op::TryExpectTake,
      _ => Op::Select,
    });
    let is = |token: Spanned<&Lexeme, &Span<S>>| token.data.kind() == kind;
    let refused = || Oops::Own(way);
    let theirs = self.look().and_then(|head| match (head, way) {
      (Some(head), 3) if head == kind => Err(Failure::Error(refused())),
      (Some(head), 4) if head == kind => {
        // It is taken, and then what is made of it is an error.
        self.take();
        Err(Failure::Error(refused()))
      }
      (Some(head), _) if head == kind => Ok(Some(self.take())),
      _ => Ok(None),
    });
    let mine = real(|| {
      Ok(match way {
        0 => inp.try_expect(is)?.map(|token| token.data),
        1 => {
          let token = inp.try_expect_map(|token| is(token).then_some(7))?;
          token.map(|(seven, token)| {
            assert_eq!(seven, 7);
            token.data
          })
        }
        2 | 3 => {
          let answer = if way == 2 { Ok(7) } else { Err(refused()) };
          let token = inp.try_expect_and_then(|token| is(token).then_some(answer))?;
          token.map(|(_, token)| token.data)
        }
        4 => inp.try_expect_take(is, |_| Err(Failure::Error(refused())))?,
        _ => match inp.peek()? {
          Some(head) => inp.take_token_if(head, |token| {
            assert_eq!(token.data.kind(), head);
            lexers::hook();
            if head == kind {
              Ok(token.data)
            } else {
              Err(token)
            }
          }),
          None => None,
        },
      })
    });
    self.agree(mine, theirs)
  }

  /// The source is whole now: what waited for more is read again, also by those who go back.
  fn seal(&mut self) {
    let waits = |read: &Option<Read<S>>| matches!(read, Some((Seen::Fail(Failure::Halt(halt)), ..)) if halt.is_incomplete());
    let points = self.points.iter_mut().map(|point| &mut point.place);
    let points = points.map(|(oracle, read)| (oracle, read));
    for (oracle, read) in points.chain([(&mut self.oracle, &mut self.read)]) {
      oracle.whole = true;
      if waits(read) {
        *read = None;
      }
      oracle.stopped = oracle.stopped.take().filter(|halt| !halt.is_incomplete());
    }
  }

  /// Something that can be gone back to begins.
  fn begin(&mut self) -> u64 {
    self.made += 1;
    self.places.push(self.stands());
    self.made
  }

  /// What was made as `made` ends, with all that was made later, and goes back to `place`, if there
  /// is one.
  fn end(&mut self, made: u64, place: Option<(Oracle<S>, Option<Read<S>>)>) {
    self.guards.retain(|open| *open < made);
    self.by_hand.retain(|open| *open < made);
    self.places.pop();
    if let Some(place) = place {
      self.go_back(place);
      self.points.retain(|point| point.made < made);
    }
  }

  fn guard<M, W>(&mut self, inp: &mut In<S, M, W>, rng: &mut Rng, depth: u32) -> Step
  where
    M: Holds<S>,
    W: Window<S>,
  {
    let made = self.begin();
    self.guards.push(made);
    let place = self.place();
    let back = match rng.below(8) {
      0 => {
        let mut guard = real(|| inp.begin_with::<Commit>());
        self.steps(&mut guard, rng, depth)?;
        match rng.below(3) {
          0 => {
            self.did(Op::TransactionRollback);
            real(|| guard.rollback());
            true
          }
          1 => {
            self.did(Op::TransactionCommit);
            real(|| guard.commit());
            false
          }
          _ => {
            self.did(Op::TransactionDropKeeps);
            real(|| drop(guard));
            false
          }
        }
      }
      1 => {
        let mut guard = real(|| inp.begin());
        self.steps(&mut guard, rng, depth)?;
        let keep = rng.below(2) == 0;
        if keep {
          self.did(Op::TransactionCommit);
          real(|| guard.commit());
        } else {
          self.did(Op::TransactionDrop);
          real(|| drop(guard));
        }
        !keep
      }
      way => {
        // The closures: `real` is not around them, so that the steps inside are told apart.
        let back = rng.below(3) != 0;
        self.did(match (way, back) {
          (2 | 3, true) => Op::AttemptDeclines,
          (2 | 3, false) => Op::AttemptKeeps,
          (4 | 5, true) => Op::TryAttemptFails,
          (4 | 5, false) => Op::TryAttemptKeeps,
          (6, true) => Op::AttemptParseDeclines,
          (6, false) => Op::AttemptParseAccepts,
          _ => Op::LookAhead,
        });
        let mut ended = Ok(());
        let mut steps = |inp: &mut In<S, M, W>| {
          ended = self.steps(inp, rng, depth);
        };
        match way {
          2 | 3 => {
            let out = inp.attempt(|inp| {
              steps(inp);
              (!back).then_some(())
            });
            assert_eq!(out.is_none(), back);
          }
          4 | 5 => {
            let out = inp.try_attempt(|inp| {
              steps(inp);
              if back { Err(()) } else { Ok(()) }
            });
            assert_eq!(out.is_err(), back);
          }
          6 => {
            let _ = inp.attempt_parse(|inp| {
              steps(inp);
              Ok(if back {
                ParseAttempt::Decline
              } else {
                ParseAttempt::Accept(())
              })
            });
          }
          _ => inp.look_ahead(|inp| steps(inp)),
        }
        ended?;
        back || way == 7
      }
    };
    self.end(made, back.then_some(place));
    Ok(())
  }

  /// `keeps`: a drop of the guard that `begin` gives leaves what was done.
  fn stacked<'g, M, W, P>(
    &mut self,
    begin: impl FnOnce() -> StackedTransaction<'g, 'static, Cx<S, M, W>, P>,
    keeps: bool,
    rng: &mut Rng,
    depth: u32,
  ) -> Step
  where
    M: Holds<S>,
    W: Window<S>,
    P: DropPolicy,
  {
    let made = self.begin();
    self.guards.push(made);
    let places = self.places.len();
    let place = self.place();
    let mut guard = begin();
    let mut saves = vec![];
    for _ in 0..rng.below(8) {
      match rng.below(6) {
        0 | 1 => {
          self.did(Op::Savepoint);
          let places = self.places.len();
          let made = self.begin();
          self.by_hand.push(made);
          saves.push((real(|| guard.savepoint()), made, self.place(), places));
        }
        2 if !saves.is_empty() => {
          let to = rng.below(saves.len() as u64) as usize;
          let (id, made, place, places) = saves[to].clone();
          self.did(Op::RollbackTo);
          real(|| guard.rollback_to(id));
          self.places.truncate(places + 1);
          if let Some((newer, ..)) = saves.drain(to + 1..).next() {
            self.is_stale(rng, || guard.release(newer));
          }
          self.by_hand.retain(|open| *open <= made);
          self.go_back(place);
          self.points.retain(|point| point.made < made);
        }
        3 if !saves.is_empty() => {
          let to = rng.below(saves.len() as u64) as usize;
          let (id, _, _, places) = saves[to].clone();
          self.did(Op::Release);
          real(|| guard.release(id));
          self.places.truncate(places);
          for (id, made, ..) in saves.drain(to..) {
            self.by_hand.retain(|open| *open != made);
            self.is_stale(rng, || guard.rollback_to(id));
          }
        }
        _ => {
          self.step(&mut guard, rng, depth + 1)?;
          // An older point may have been gone back to: those behind it went with it.
          let gone = |save: &(_, u64, _, _)| !self.by_hand.contains(&save.1);
          if let Some(first) = saves.iter().position(gone) {
            assert!(saves[first..].iter().all(gone));
            for (id, ..) in saves.drain(first..) {
              self.is_stale(rng, || guard.release(id));
            }
          }
        }
      }
    }
    let back = rng.below(3) != 0;
    let by_hand = rng.below(2) == 0 || keeps && back;
    let is_dropped = if back {
      !by_hand
    } else {
      keeps && rng.below(2) == 0
    };
    self.did(match (is_dropped, back) {
      (true, true) => Op::StackedDrop,
      (true, false) => Op::StackedDropKeeps,
      (false, true) => Op::StackedRollback,
      (false, false) => Op::StackedCommit,
    });
    real(|| match (is_dropped, back) {
      (true, _) => drop(guard),
      (false, true) => guard.rollback(),
      (false, false) => guard.commit(),
    });
    self.places.truncate(places);
    self.end(made, back.then_some(place));
    Ok(())
  }

  /// Now and then: the name that `f` uses is refused, and nothing moved.
  fn is_stale(&self, rng: &mut Rng, f: impl FnOnce()) {
    if !self.bomb && rng.below(16) == 0 {
      assert!(catch_unwind(AssertUnwindSafe(f)).is_err());
    }
  }

  fn settle_point<M, W>(&mut self, inp: &mut In<S, M, W>, rng: &mut Rng)
  where
    M: Holds<S>,
    W: Window<S>,
  {
    let Some(point) = self.points.last() else {
      return;
    };
    let (id, back) = (point.id, rng.below(2) == 0);
    let mut settle = || {
      if back {
        inp.rollback_point(id);
      } else {
        inp.commit_point(id);
      }
    };
    if back && self.guards.last().is_some_and(|open| *open > point.made) {
      // A guard that was begun after it is open.
      return self.is_stale(rng, settle);
    }
    real(&mut settle);
    self.did(if back {
      Op::RollbackPoint
    } else {
      Op::CommitPoint
    });
    if let Some(point) = self.points.pop()
      && back
    {
      self.go_back(point.place);
      self.by_hand.retain(|open| *open < point.made);
    }
  }

  /// Look further, and perhaps take what was passed.
  fn further<M, W>(&mut self, inp: &mut In<S, M, W>, rng: &mut Rng) -> Step
  where
    M: Holds<S>,
    W: Window<S>,
  {
    self.did(Op::Ahead);
    let far = rng.below(7);
    let places = self.places.len();
    let mut there = self.oracle.clone();
    let mut ahead = inp.ahead();
    let mut passed = 0;
    for i in 0..=far {
      let (mut seen, at, mode) = if i == 0 {
        let head = self.head();
        self.told(&head);
        self
          .read
          .clone()
          .unwrap_or((head, there.at.clone(), there.mode))
      } else {
        // Errors are passed over in silence, until the parser comes there.
        there.manner = Manner::SILENT;
        there.read()
      };
      // What stops the look stops the parse, which tells which limit the lexer has met.
      if i != 0
        && let Seen::Fail(Failure::Halt(halt)) = &seen
      {
        self.places.push(self.oracle.clone());
        self.stop(halt.clone());
        self.oracle.limit = there.limit.clone().or(self.oracle.limit.take());
        self.oracle.tell_the_limit();
        seen = self.head();
        self.told(&seen);
      }
      // Now and then the token is looked at first, which changes nothing.
      let looks = rng.below(4);
      if looks < 2 {
        let shown = if looks == 0 {
          real(|| ahead.peek()).map(drop)
        } else {
          let shown = real(|| {
            let head = ahead.head()?;
            Ok(head.map(|head| (head.token(), head.text(), head.span())))
          });
          if let (Ok(shown), Seen::Token(token, start, end)) = (&shown, &seen) {
            let text = text(self.oracle.src, start, end);
            let span = self.span(start.clone(), end.clone());
            assert_eq!(shown, &Some((token.clone(), text, span)));
          }
          shown.map(drop)
        };
        if self.is_spent(&shown) {
          return Err(Spent { stopped: true });
        }
        if let Seen::Fail(failure) = &seen {
          assert_eq!(shown.as_ref(), Err(failure));
          self.places.truncate(places);
          return Ok(());
        }
        assert_eq!(shown, Ok(()));
      }
      let mine = real(|| ahead.next());
      if self.is_spent(&mine) {
        return Err(Spent { stopped: true });
      }
      match seen {
        Seen::Fail(failure) => {
          assert_eq!(mine, Err(failure));
          self.places.truncate(places);
          return Ok(());
        }
        seen => assert_eq!(mine, Ok(seen.kind())),
      }
      if mine == Ok(None) {
        assert_eq!(ahead.next(), Ok(None), "the end stays the end");
        break;
      }
      passed += 1;
      if i == 0 {
        there.number = self.oracle.number;
      }
      there.number += 1;
      (there.at, there.mode) = (at, mode);
    }
    assert_eq!(ahead.given(), passed);
    if rng.below(2) == 0 {
      return Ok(());
    }
    let n = rng.below(passed as u64 + 1) as usize;
    self.did(Op::Accept);
    self.accepting = true;
    let mine = real(|| ahead.accept(n));
    self.accepting = false;
    let mut theirs = Ok(());
    for _ in 0..n {
      match self.look() {
        Ok(_) => drop(self.take()),
        Err(failure) => {
          theirs = Err(failure);
          break;
        }
      }
    }
    let theirs = theirs.map(|()| self.oracle.taken.clone());
    self.agree(mine, theirs)
  }

  /// Takes at most `most` tokens of these kinds.
  fn while_in(&mut self, kinds: &[K], most: usize) -> Result<Vec<Lexeme>, Failed<S>> {
    let mut tokens = vec![];
    while tokens.len() < most
      && let Some(kind) = self.look()?
      && kinds.contains(&kind)
    {
      tokens.push(self.take());
    }
    Ok(tokens)
  }

  fn folds<M, W>(&mut self, inp: &mut In<S, M, W>, rng: &mut Rng, kind: K) -> Step
  where
    M: Holds<S>,
    W: Window<S>,
  {
    let kinds = [kind, K::Name, K::Raw, K::Int];
    let fits = |token: Spanned<&Lexeme, &Span<S>>| kinds.contains(&token.data.kind());
    let push = |mut all: Vec<Lexeme>, token: Spanned<Lexeme, Span<S>>| {
      all.push(token.data);
      all
    };
    let backwards = |tokens: Vec<Lexeme>| tokens.into_iter().rev().collect::<Vec<_>>();
    let n = rng.below(5) as usize;
    let way = rng.below(4);
    self.did(match way {
      0 => Op::Fold,
      1 => Op::Foldn,
      2 => Op::FoldrWithin,
      _ => Op::Foldrn,
    });
    match way {
      0 => {
        let theirs = self.while_in(&kinds, usize::MAX);
        self.agree(real(|| inp.fold(fits, Vec::new, push)), theirs)
      }
      1 => {
        let theirs = self.while_in(&KINDS, n);
        self.agree(real(|| inp.foldn(Vec::new, push, n)), theirs)
      }
      2 => {
        let theirs = self.while_in(&kinds, 3).map(backwards);
        self.agree(
          real(|| inp.foldr_within::<3, _, _, _, _>(fits, Vec::new, push)),
          theirs,
        )
      }
      _ => {
        let theirs = self.while_in(&KINDS, n).map(backwards);
        self.agree(real(|| inp.foldrn(Vec::new, push, n)), theirs)
      }
    }
  }

  fn sync<M, W>(&mut self, inp: &mut In<S, M, W>, rng: &mut Rng, kind: K) -> Step
  where
    M: Holds<S>,
    W: Window<S>,
  {
    let place = self.place();
    self.places.push(self.oracle.clone());
    self.accepting = true;
    let stop = |token: Spanned<&Lexeme, &Span<S>>| token.data.kind() == kind;
    let wanted = || Some(Expected::one(kind));
    let way = rng.below(3);
    self.did(match way {
      0 => Op::SyncTo,
      1 => Op::SyncThrough,
      _ => Op::SyncBalanced,
    });
    let theirs = if way == 2 {
      self.balanced(kind)
    } else {
      self.told_until(kind).map(|found| found.map(|_| 0))
    };
    let theirs = match theirs {
      Ok(Ok(_)) if way == 1 => Ok(Ok(self.take()).map(|token| (Some(token), 0))),
      Ok(found) => Ok(found.map(|n| (None, n))),
      Err(failure) => Err(failure),
    };
    let nothing_found = way != 0 && matches!(theirs, Ok(Err(_)));
    if nothing_found || matches!(theirs, Err(Failure::Halt(Halt::Incomplete { .. }))) {
      self.go_back(place);
    }
    let mine = real(|| match way {
      0 => {
        let found = inp.sync_to(stop, wanted)?;
        Ok(found.map(|found| {
          assert_eq!(found, kind);
          (None, 0)
        }))
      }
      1 => Ok(
        inp
          .sync_through(stop, wanted)?
          .map(|token| (Some(token.data), 0)),
      ),
      _ => {
        let pairs = |kind: &K| match kind {
          K::Open => Balance::Open(()),
          K::Close => Balance::Close(()),
          _ => Balance::Neutral,
        };
        Ok(
          inp
            .sync_balanced(pairs, stop)?
            .map(|hole| (None, hole.skipped())),
        )
      }
    });
    self.accepting = false;
    self.places.pop();
    self.agree(mine, theirs)
  }

  fn told_until(&mut self, kind: K) -> Result<Result<K, Missed<Off<S>>>, Failed<S>> {
    loop {
      match self.look()? {
        Some(head) if head == kind => return Ok(Ok(head)),
        Some(_) => {
          let start = match self.head() {
            Seen::Token(_, start, _) => start,
            _ => unreachable!(),
          };
          let token = self.take();
          let span = self.span(start, self.oracle.taken.clone());
          self.tell(span, unexpected(&token, Some(kind)))?;
        }
        None => return Ok(Err(self.missed())),
      }
    }
  }

  fn missed(&mut self) -> Missed<Off<S>> {
    match self.head() {
      Seen::End(scanned_to) => Missed { scanned_to },
      _ => unreachable!(),
    }
  }

  fn balanced(&mut self, kind: K) -> Result<Result<usize, Missed<Off<S>>>, Failed<S>> {
    let (mut depth, mut tokens, mut from) = (0_u32, 0, None);
    loop {
      match self.look()? {
        Some(head) if depth == 0 && head == kind => {
          if let Some(from) = from {
            let span = self.span(from, self.oracle.taken.clone());
            self.note(span, Oops::Skipped(tokens))?;
          }
          return Ok(Ok(tokens));
        }
        Some(head) => {
          if let Seen::Token(_, start, _) = self.head() {
            from.get_or_insert(start);
          }
          match head {
            K::Open => depth += 1,
            K::Close => depth = depth.saturating_sub(1),
            _ => {}
          }
          self.take();
          tokens += 1;
        }
        None => return Ok(Err(self.missed())),
      }
    }
  }

  /// The emitter holds what the oracle was told. The head may be read on one side only, so both look
  /// at it first.
  fn log<M, W>(&mut self, inp: &mut In<S, M, W>) -> Step
  where
    M: Holds<S>,
    W: Window<S>,
  {
    let theirs = self.look();
    self.agree(real(|| inp.peek()), theirs)?;
    if let Some(log) = inp.emitter().log() {
      assert_eq!(log, &self.oracle.log);
    }
    Ok(())
  }

  /// After a panic the input stands where the operation began, where it was going, or at a
  /// checkpoint that was open: no token is lost, and none comes twice.
  fn survives<M, W>(&mut self, inp: &mut In<S, M, W>)
  where
    M: Holds<S>,
    W: Window<S>,
  {
    let mut left = vec![];
    loop {
      let seen = match inp.next() {
        Ok(Some(token)) => {
          let (start, end) = (token.span.start(), token.span.end());
          Seen::Token(token.data, start, end)
        }
        Ok(None) => Seen::End(inp.end_of_source()),
        Err(failure) => Seen::Fail(failure),
      };
      let done = seen.is_last();
      left.push(seen);
      if done {
        break;
      }
    }
    // A stop that was met stays, wherever the panic went back to. One that was mended is met again
    // where the mending was taken back.
    let mut met = vec![self.met(), self.met_before.take()];
    met.extend(self.places.iter().map(|place| place.stopped.clone()));
    // Whoever goes back to a point that stood at a stop has met it again.
    met.extend(self.points.iter().map(|point| match &point.place {
      (_, Some((Seen::Fail(Failure::Halt(halt)), ..))) => Some(halt.clone()),
      (oracle, _) => oracle.stopped.clone(),
    }));
    if let Some(began) = self.whole {
      // Nothing that lies behind its beginning.
      self.places.truncate(began);
    } else {
      self.places.push(self.oracle.clone());
      for point in &self.points {
        let (mut place, read) = point.place.clone();
        if let Some((Seen::Fail(Failure::Halt(halt)), ..)) = read {
          place.stopped = Some(halt);
        }
        self.places.push(place);
      }
      if let Some((_, at, mode)) = self.read.clone() {
        self.places.push(Oracle {
          at,
          mode,
          ..self.oracle.clone()
        });
      }
    }
    // The last limit that was met, here or at a place to go back to. Its error may have been told again
    // when the panic went back, and not given yet.
    let mut limits = vec![self.oracle.limit.clone()];
    limits.extend(self.places.iter().map(|place| place.limit.clone()));
    limits.dedup();
    for place in self.places.clone() {
      for met in met.iter().flatten() {
        let stopped = Oracle {
          stopped: Some(met.clone()),
          raised: false,
          waits: false,
          ..place.clone()
        };
        if stopped.manner.ends && matches!(met, Halt::Lexer { .. }) {
          self.places.extend(limits.iter().map(|limit| Oracle {
            limit: limit.clone(),
            waits: true,
            ..stopped.clone()
          }));
        }
        self.places.push(stopped);
      }
    }
    let lawful = self.places.iter().any(|place| {
      let rest = place.rest();
      rest == left || self.accepting && rest.ends_with(&left)
    });
    assert!(
      lawful,
      "after a panic {left:?} is left, of {:?}",
      self.oracle.rest()
    );
  }
}

/// Does the memory keep whatever a program can read?
fn keeps_all<S: Subject, W: Window<S>>() -> bool {
  let mut memory = Parts::<Cx<S, Fatal, W>>::new(Fatal).memory;
  let slot = || Slot {
    what: What::End,
    start: Off::<S>::default(),
    end: Off::<S>::default(),
    state: Mode::default(),
    had_aside: false,
    aside: Aside::Empty,
  };
  (0..256).all(|_| memory.push(slot))
}

/// A hot read asks for nothing that is rare. So there is fuel for one only where nothing is.
fn is_hot_by_right<S, M, W>(inp: &In<S, M, W>) -> bool
where
  S: Subject,
  M: Holds<S>,
  W: Window<S>,
{
  let c = &inp.cold;
  let nothing_is_open = c.open == back::Level::NONE && c.window.is_empty();
  let nothing_is_rare = c.is_final && c.empties == Empties::NONE && !c.lost;
  inp.fuel == 0 || nothing_is_open && nothing_is_rare
}

/// One program over an input whose memory is a `W`. With a `bomb` some hook of the user's panics.
fn run<S, M, W>(seed: u64, bomb: bool) -> Coverage
where
  S: Subject,
  M: Holds<S>,
  W: Window<S>,
{
  let mut rng = Rng::new(seed);
  let all = S::source(&mut rng);
  let whole = rng.below(4) != 0;
  let src = if whole || rng.below(4) == 0 {
    all
  } else {
    S::cut(all, &mut rng)
  };
  let budget = !bomb && rng.below(4) == 0;
  let items = if budget {
    rng.below(40) as usize
  } else {
    usize::MAX
  };
  let limits = Limits {
    items,
    levels: rng.below(4) as usize,
    is_final: whole,
  };
  let mut inp = In::<S, M, W>::with(src, Mode::default(), M::new(), limits);
  let keeps_all = keeps_all::<S, W>();
  let mut model = Model::<S>::new(src, whole, M::MANNER, Purse::new(items, keeps_all));
  (model.budget, model.bomb) = (budget, bomb);
  (model.levels, model.most_levels) = (limits.levels, limits.levels);
  for _ in 0..rng.below(30) {
    if bomb {
      arm(1 + rng.below(12) as u32);
      let went = catch_unwind(AssertUnwindSafe(|| {
        model.step(&mut inp, &mut rng, 0).is_ok()
      }));
      if disarm() && went.is_err() {
        model.did(Op::Panic);
        if model.points.is_empty() && model.saves == 0 {
          assert_eq!(inp.cold.open, back::Level::NONE, "a level is left over");
        }
        assert!(is_hot_by_right(&inp), "a hot read would miss something");
        model.survives(&mut inp);
        return model.coverage;
      }
      if let Err(other) = went {
        std::panic::resume_unwind(other);
      }
      continue;
    }
    let went = model.step(&mut inp, &mut rng, 0);
    assert!(inp.spent() <= items);
    if let Err(Spent { stopped }) = went {
      // A stop that a read has met is one until somebody goes back by hand, and here all that was
      // open was dropped.
      let peeked = inp.peek();
      let budget = matches!(peeked, Err(Failure::Halt(Halt::Budget { .. })));
      assert!(budget || !stopped, "{peeked:?}");
      model.did(Op::OverBudget);
      return model.coverage;
    }
    if model.points.is_empty() {
      assert_eq!(inp.cold.open, back::Level::NONE, "a level is left over");
    }
    if rng.below(16) == 0 && !model.oracle.whole {
      // The rest of the source came, and it was nothing.
      model.did(Op::Seal);
      inp = inp.seal();
      model.seal();
    }
    if rng.below(16) == 0 && model.points.is_empty() {
      // The parse goes on in another input, and perhaps more of the source has come.
      model.did(Op::Resume);
      if !model.oracle.whole && rng.below(2) == 0 {
        model.did(Op::Grow);
        (model.oracle.src, model.oracle.whole) = (all, rng.below(2) == 0);
      }
      let resume = inp.resume();
      assert_eq!(
        (&resume.at, resume.state),
        (&model.oracle.at, model.oracle.mode)
      );
      let limits = Limits {
        is_final: model.oracle.whole,
        ..limits
      };
      inp = Input::resume_at(model.oracle.src, resume, inp.into_emitter(), limits);
      model.oracle.taken = model.oracle.at.clone();
      model.oracle.last = model.oracle.at.clone();
      model.oracle.goes_on();
      model.oracle.number = 0;
      model.oracle.purse = Purse::new(items, keeps_all);
      model.read = None;
    }
  }
  if !bomb {
    let _ = model.log(&mut inp);
  }
  model.coverage
}

/// The programs of `seed` over a source of `S`, with an emitter that lets the parse go on, with one
/// that ends it, and with one that keeps what it is told and ends or stops the parse all the same.
pub fn case<S, W>(seed: u64, bomb: bool) -> Coverage
where
  S: Subject,
  W: Window<S>,
{
  let told = catch_unwind(|| {
    let mut coverage = run::<S, Hooked<S>, W>(seed, bomb);
    coverage.merge(&run::<S, Fatal, W>(seed, bomb));
    // After a panic nobody knows how much the emitter holds.
    coverage.merge(&if bomb || seed.is_multiple_of(2) {
      run::<S, Hooked<S, true>, W>(seed, bomb)
    } else {
      run::<S, Hooked<S, false, 3>, W>(seed, bomb)
    });
    coverage
  });
  told.unwrap_or_else(|why| {
    std::eprintln!("seed {seed} with {}", std::any::type_name::<W>());
    std::panic::resume_unwind(why)
  })
}

/// A session over a text that comes in pieces: each attempt gives what the text so far has, and the
/// last one what the whole has.
pub fn pieces(seed: u64) -> Coverage {
  let mut coverage = Coverage::new();
  coverage.mark(Op::Session);
  let mut rng = Rng::new(seed);
  let all = Lex::source(&mut rng);
  let items = if rng.below(3) == 0 {
    rng.below(12) as usize
  } else {
    usize::MAX
  };
  let rest = |src, is_final| {
    let purse = Purse::new(items, true);
    let model = Model::<Lex>::new(src, is_final, Manner::GOES_ON, purse);
    model.oracle.rest()
  };
  let mut session = PartialSession::new(Mode::default(), Budget::Unbounded).with_limits(Limits {
    items,
    ..Limits::DEFAULT
  });
  let (mut len, mut spent) = (0, 0);
  loop {
    let is_final = len == all.len() && rng.below(2) == 0;
    let src = &all[..len];
    let mut given = vec![];
    let out = session.parse::<Cx<Lex, Hooked<Lex>, ()>, _>(src, is_final, Hooked::new(), |inp| {
      loop {
        given.push(match inp.next()? {
          Some(token) => Seen::Token(token.data, token.span.start(), token.span.end()),
          None => return Ok(inp.end_of_source()),
        });
      }
    });
    given.push(out.map_or_else(Seen::Fail, Seen::End));
    assert_eq!(given, rest(src, is_final), "seed {seed}, {src:?}");
    spent += len as u64;
    assert_eq!(
      (session.spent(), session.budget()),
      (spent, Budget::Unbounded)
    );
    let waits =
      matches!(given.last(), Some(Seen::Fail(Failure::Halt(halt))) if halt.is_incomplete());
    let latched = given.last().and_then(|seen| match seen {
      Seen::Fail(Failure::Halt(halt)) if !waits => Some(halt),
      _ => None,
    });
    assert_eq!(session.latched(), latched);
    let taken = given.iter().rev().find_map(|seen| match seen {
      Seen::Token(_, _, end) => Some(*end),
      _ => None,
    });
    assert_eq!(*session.committed(), taken.unwrap_or(0));
    if !waits {
      // Whatever ends the session ends the parse of the whole text there, too.
      assert_eq!(given, rest(all, true), "seed {seed}, {src:?} of {all:?}");
      return coverage;
    }
    len = (len + rng.below(6) as usize).min(all.len());
  }
}
