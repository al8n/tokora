//! The input against an oracle that keeps nothing and scans every place afresh.
//!
//! A program is a row of random operations. The oracle does each in the plainest way, over a place
//! and a mode, and answers have to agree: tokens, errors, stops, and what the emitter holds.

use std::{
  format,
  panic::{AssertUnwindSafe, catch_unwind},
  string::String,
  vec,
  vec::Vec,
};

use super::*;
use crate::{
  Span as _,
  error::{UnexpectedEot, UnexpectedToken},
  input::Balance,
  next::{
    context::ParserContext,
    emitter::Fatal,
    memory::{Heap, Ring},
  },
  parse::ParseAttempt,
  utils::Expected,
};

type Off<S> = <S as Lexer<'static>>::Offset;
type Span<S> = <S as Lexer<'static>>::Span;
type Log<S> = Vec<(Span<S>, Oops)>;
type Cx<S, M, W> = ParserContext<'static, S, Oops, M, (), W>;
type In<S, M, W> = Input<'static, Cx<S, M, W>>;
type Failed<S> = Failure<Oops, Off<S>>;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Oops {
  Lexer(usize),
  Unexpected(String),
  End,
  Skipped(usize),
  Own(u64),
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

/// Where a parse stands, and nothing about how it came there.
struct Oracle<S: Subject> {
  src: &'static S::Source,
  whole: bool,
  verbose: bool,
  at: Off<S>,
  mode: Mode,
  taken: Off<S>,
  log: Log<S>,
  /// A stop was met: from now on every read gives it.
  stopped: Option<Halt<Off<S>>>,
}

impl<S: Subject> Clone for Oracle<S> {
  fn clone(&self) -> Self {
    Self {
      src: self.src,
      whole: self.whole,
      verbose: self.verbose,
      at: self.at.clone(),
      mode: self.mode,
      taken: self.taken.clone(),
      log: self.log.clone(),
      stopped: self.stopped.clone(),
    }
  }
}

impl<S: Subject> Oracle<S> {
  fn halt(&self, halt: Halt<Off<S>>) -> Read<S> {
    (Seen::Fail(Failure::Halt(halt)), self.at.clone(), self.mode)
  }

  /// The item at the place, and the place behind it. Errors on the way are told.
  fn read(&mut self) -> Read<S> {
    if let Some(halt) = self.stopped.clone() {
      return self.halt(halt);
    }
    let len = self.src.len();
    loop {
      let (mut mode, mut out, mut scratch) = (self.mode, Aside::Empty, S::Scratch::default());
      let scan = S::scan(self.src, self.at.clone(), &mut mode, &mut out, &mut scratch);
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
        Scan::Halt { at } => {
          let Aside::Error(bad) = out else {
            unreachable!()
          };
          if !self.verbose {
            self.stopped = Some(Halt::Lexer { at });
            return (
              Seen::Fail(Failure::Error(bad.into())),
              self.at.clone(),
              self.mode,
            );
          }
          self
            .log
            .push((S::span(self.src, at.clone(), at.clone()), bad.into()));
          return self.halt(Halt::Lexer { at });
        }
      };
      let open_end = match read {
        ReadFrontier::SpanEnd => end >= len,
        ReadFrontier::ReadTo(at) => at >= len,
        ReadFrontier::Unbounded => true,
      };
      if !self.whole && open_end {
        return self.halt(Halt::Incomplete {
          at: self.at.clone(),
        });
      }
      let Some(kind) = kind else {
        let Aside::Error(bad) = out else {
          unreachable!()
        };
        (self.at, self.mode) = (end.clone(), mode);
        if !self.verbose {
          return (Seen::Fail(Failure::Error(bad.into())), end, mode);
        }
        self.log.push((S::span(self.src, start, end), bad.into()));
        continue;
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
      (me.at, me.mode) = (at, mode);
    }
  }
}

// ── the emitters ──

/// Keeps what it is told; each of its methods is a hook of the user's.
struct Hooked<S: Subject>(Log<S>);

impl<S: Subject> Hooked<S> {
  fn tell(&mut self, span: Span<S>, error: Oops) -> Result<(), Oops> {
    self.0.push((span, error));
    hook();
    Ok(())
  }
}

impl<S: Subject> Emitter<'static, S, Oops> for Hooked<S> {
  type Mark = usize;

  fn mark(&mut self) -> usize {
    self.0.len()
  }

  fn rewind(&mut self, _: &Off<S>, mark: usize) {
    self.0.truncate(mark);
    hook();
  }

  fn error(&mut self, span: Span<S>, error: Oops) -> Result<(), Oops> {
    self.tell(span, error)
  }

  fn lexer_error(&mut self, span: Span<S>, error: Bad) -> Result<(), Oops> {
    self.tell(span, error.into())
  }

  fn skipped(&mut self, span: Span<S>, tokens: usize) -> Result<(), Oops> {
    self.tell(span, Oops::Skipped(tokens))
  }
}

/// What an emitter holds, for the oracle to look at.
trait Holds<S: Subject>: Emitter<'static, S, Oops> + 'static {
  const VERBOSE: bool;
  fn new() -> Self;
  fn log(&self) -> Option<&Log<S>>;
}

impl<S: Subject> Holds<S> for Hooked<S> {
  const VERBOSE: bool = true;

  fn new() -> Self {
    Self(vec![])
  }

  fn log(&self) -> Option<&Log<S>> {
    Some(&self.0)
  }
}

impl<S: Subject> Holds<S> for Fatal {
  const VERBOSE: bool = false;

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
  /// Several tokens are being taken at once.
  accepting: bool,
  /// How many levels can still be opened.
  levels: usize,
  most_levels: usize,
  budget: bool,
  bomb: bool,
  /// Raw checkpoints are settled in no order: then there are no points.
  raw: bool,
}

type Step = Result<(), Spent>;

impl<S: Subject> Model<S> {
  fn new(src: &'static S::Source, whole: bool, verbose: bool) -> Self {
    let at = Off::<S>::default();
    Self {
      oracle: Oracle {
        src,
        whole,
        verbose,
        at: at.clone(),
        mode: Mode::default(),
        taken: at,
        log: vec![],
        stopped: None,
      },
      read: None,
      places: vec![],
      whole: None,
      met_before: None,
      points: vec![],
      made: 0,
      guards: vec![],
      by_hand: vec![],
      accepting: false,
      levels: usize::MAX,
      most_levels: usize::MAX,
      budget: false,
      bomb: false,
      raw: false,
    }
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
    let Some((Seen::Token(token, _, end), at, mode)) = self.read.take() else {
      unreachable!()
    };
    (self.oracle.at, self.oracle.mode, self.oracle.taken) = (at, mode, end);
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
    if !self.oracle.verbose {
      return Err(Failure::Error(error));
    }
    self.oracle.log.push((span, error));
    Ok(())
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

  /// Goes back to `place`. If nobody said so by hand, a stop that was met since then `stays`.
  fn go_back(&mut self, place: (Oracle<S>, Option<Read<S>>), stays: bool) {
    let met = if stays { self.met() } else { None };
    (self.oracle, self.read) = place;
    if met.is_some() {
      (self.oracle.stopped, self.read) = (met, None);
    }
  }

  /// Stops the parse.
  fn stop(&mut self, halt: Halt<Off<S>>) -> Failed<S> {
    (self.oracle.stopped, self.read) = (Some(halt.clone()), None);
    Failure::Halt(halt)
  }

  /// Both sides answer the same.
  fn agree<T: PartialEq + fmt::Debug>(
    &self,
    mine: Result<T, Failed<S>>,
    theirs: Result<T, Failed<S>>,
  ) -> Step {
    if self.budget && matches!(mine, Err(Failure::Halt(Halt::Budget { .. }))) {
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
    W: Memory<Slot<'static, S>> + 'static,
  {
    for _ in 0..rng.below(7) {
      self.step(inp, rng, depth + 1)?;
    }
    Ok(())
  }

  fn step<M, W>(&mut self, inp: &mut In<S, M, W>, rng: &mut Rng, depth: u32) -> Step
  where
    M: Holds<S>,
    W: Memory<Slot<'static, S>> + 'static,
  {
    // Kept when a panic passes: the operation may not have begun.
    self.places.push(self.stands());
    self.met_before = self.met();
    self.op(inp, rng, depth)?;
    self.places.pop();
    assert_eq!(inp.points(), self.points.len());
    Ok(())
  }

  fn op<M, W>(&mut self, inp: &mut In<S, M, W>, rng: &mut Rng, depth: u32) -> Step
  where
    M: Holds<S>,
    W: Memory<Slot<'static, S>> + 'static,
  {
    let op = rng.below(34);
    if std::env::var_os("TOKORA_SEED").is_some() {
      let indent = 2 * depth as usize;
      let cold = &inp.cold;
      std::eprintln!(
        "{:indent$}{op} at {:?} {:?} | {inp:?} window {}..{} of {}, {:?} open",
        "",
        self.oracle.at,
        self.read,
        cold.first - FIRST,
        cold.next - FIRST,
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
        let theirs = self.look();
        self.agree(real(|| inp.peek()), theirs)
      }
      2..=6 => {
        let head = self.head();
        let theirs = self.look().map(|kind| kind.map(|_| self.take()));
        let mine = real(|| inp.next());
        if let (Ok(Some(mine)), Seen::Token(_, start, end)) = (&mine, head) {
          assert_eq!(mine.span, self.span(start, end));
        }
        self.agree(mine.map(|token| token.map(|token| token.data)), theirs)
      }
      7 | 8 => {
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
          stopped: stays,
          ..self.oracle.clone()
        };
        self.places.push(after.clone());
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
      17 | 18 if depth < 4 => self.stacked(inp, rng, depth),
      19 if depth < 4 => {
        let made = self.begin();
        self.by_hand.push(made);
        let place = self.place();
        let to = real(|| inp.save());
        self.steps(inp, rng, depth)?;
        let back = rng.below(2) == 0;
        if !self.by_hand.contains(&made) {
          // An older point was gone back to. What is left of it changes nothing.
          if back {
            real(|| inp.commit(to));
          }
          self.places.pop();
          return Ok(());
        }
        if back {
          real(|| inp.restore(to));
        } else {
          real(|| inp.commit(to));
        }
        self.end(made, back.then_some(place), false);
        Ok(())
      }
      20 if !self.raw => {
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
      28 => {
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
        let theirs = if deep {
          let at = self.oracle.taken.clone();
          let limit = self.most_levels;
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
        let out = inp.whole(|inp| self.steps(inp, rng, depth));
        self.guards.retain(|open| *open < made);
        self.whole = outer;
        out
      }
      33 => {
        // By hand, a stop is lifted. One whose cause is still there comes again.
        let met = self.met();
        let lifted = inp.lift_stop();
        if self.budget && matches!(lifted, Some(Halt::Budget { .. })) {
          return Err(Spent { stopped: false });
        }
        assert_eq!(lifted, met);
        if met.is_some() {
          (self.oracle.stopped, self.read) = (None, None);
        }
        Ok(())
      }
      31 if rng.below(8) == 0 => {
        let at = self.oracle.taken.clone();
        let theirs = self.stop(Halt::Stopped { at });
        assert_eq!(inp.stop(), theirs);
        Ok(())
      }
      _ => self.log(inp),
    }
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
  /// is one. Then a stop `stays` if nobody went back by hand.
  fn end(&mut self, made: u64, place: Option<(Oracle<S>, Option<Read<S>>)>, stays: bool) {
    self.guards.retain(|open| *open < made);
    self.by_hand.retain(|open| *open < made);
    self.places.pop();
    if let Some(place) = place {
      self.go_back(place, stays);
      self.points.retain(|point| point.made < made);
    }
  }

  fn guard<M, W>(&mut self, inp: &mut In<S, M, W>, rng: &mut Rng, depth: u32) -> Step
  where
    M: Holds<S>,
    W: Memory<Slot<'static, S>> + 'static,
  {
    let made = self.begin();
    self.guards.push(made);
    let place = self.place();
    let mut by_hand = false;
    let back = match rng.below(8) {
      0 => {
        let mut guard = real(|| inp.begin_with::<Commit>());
        self.steps(&mut guard, rng, depth)?;
        match rng.below(3) {
          0 => {
            real(|| guard.rollback());
            by_hand = true;
            true
          }
          1 => {
            real(|| guard.commit());
            false
          }
          _ => {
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
          real(|| guard.commit());
        } else {
          real(|| drop(guard));
        }
        !keep
      }
      way => {
        // The closures: `real` is not around them, so that the steps inside are told apart.
        let back = rng.below(3) != 0;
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
    self.end(made, back.then_some(place), !by_hand);
    Ok(())
  }

  fn stacked<M, W>(&mut self, inp: &mut In<S, M, W>, rng: &mut Rng, depth: u32) -> Step
  where
    M: Holds<S>,
    W: Memory<Slot<'static, S>> + 'static,
  {
    let made = self.begin();
    self.guards.push(made);
    let places = self.places.len();
    let place = self.place();
    let mut guard = real(|| inp.begin_stacked());
    let mut saves = vec![];
    for _ in 0..rng.below(8) {
      match rng.below(6) {
        0 | 1 => {
          let places = self.places.len();
          let made = self.begin();
          self.by_hand.push(made);
          saves.push((real(|| guard.savepoint()), made, self.place(), places));
        }
        2 if !saves.is_empty() => {
          let to = rng.below(saves.len() as u64) as usize;
          let (id, made, place, places) = saves[to].clone();
          real(|| guard.rollback_to(id));
          self.places.truncate(places + 1);
          if let Some((newer, ..)) = saves.drain(to + 1..).next() {
            self.is_stale(rng, || guard.release(newer));
          }
          self.by_hand.retain(|open| *open <= made);
          self.go_back(place, false);
          self.points.retain(|point| point.made < made);
        }
        3 if !saves.is_empty() => {
          let to = rng.below(saves.len() as u64) as usize;
          let (id, _, _, places) = saves[to].clone();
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
    let by_hand = rng.below(2) == 0;
    match by_hand {
      _ if !back => real(|| guard.commit()),
      true => real(|| guard.rollback()),
      false => real(|| drop(guard)),
    }
    self.places.truncate(places);
    self.end(made, back.then_some(place), !by_hand);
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
    W: Memory<Slot<'static, S>> + 'static,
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
    if let Some(point) = self.points.pop()
      && back
    {
      self.go_back(point.place, false);
      self.by_hand.retain(|open| *open < point.made);
    }
  }

  /// Look further, and perhaps take what was passed.
  fn further<M, W>(&mut self, inp: &mut In<S, M, W>, rng: &mut Rng) -> Step
  where
    M: Holds<S>,
    W: Memory<Slot<'static, S>> + 'static,
  {
    let far = rng.below(7);
    let mut there = self.oracle.clone();
    let mut ahead = inp.ahead();
    let mut passed = 0;
    for i in 0..=far {
      let (seen, at, mode) = if i == 0 {
        let head = self.head();
        self.told(&head);
        self
          .read
          .clone()
          .unwrap_or((head, there.at.clone(), there.mode))
      } else {
        // Errors are passed over in silence, until the parser comes there.
        there.verbose = true;
        there.read()
      };
      let mine = real(|| ahead.next());
      if self.budget && matches!(mine, Err(Failure::Halt(Halt::Budget { .. }))) {
        return Err(Spent { stopped: false });
      }
      match seen {
        Seen::Fail(failure) => {
          assert_eq!(mine, Err(failure));
          return Ok(());
        }
        seen => assert_eq!(mine, Ok(seen.kind())),
      }
      if mine == Ok(None) {
        assert_eq!(ahead.next(), Ok(None), "the end stays the end");
        break;
      }
      passed += 1;
      (there.at, there.mode) = (at, mode);
    }
    assert_eq!(ahead.given(), passed);
    if rng.below(2) == 0 {
      return Ok(());
    }
    let n = rng.below(passed as u64 + 1) as usize;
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
    W: Memory<Slot<'static, S>> + 'static,
  {
    let kinds = [kind, K::Name, K::Raw, K::Int];
    let fits = |token: Spanned<&Lexeme, &Span<S>>| kinds.contains(&token.data.kind());
    let push = |mut all: Vec<Lexeme>, token: Spanned<Lexeme, Span<S>>| {
      all.push(token.data);
      all
    };
    let backwards = |tokens: Vec<Lexeme>| tokens.into_iter().rev().collect::<Vec<_>>();
    let n = rng.below(5) as usize;
    match rng.below(4) {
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
    W: Memory<Slot<'static, S>> + 'static,
  {
    let place = self.place();
    self.places.push(self.oracle.clone());
    self.accepting = true;
    let stop = |token: Spanned<&Lexeme, &Span<S>>| token.data.kind() == kind;
    let wanted = || Some(Expected::one(kind));
    let way = rng.below(3);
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
      self.go_back(place, true);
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
            if self.oracle.verbose {
              self.oracle.log.push((span, Oops::Skipped(tokens)));
            }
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
    W: Memory<Slot<'static, S>> + 'static,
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
    W: Memory<Slot<'static, S>> + 'static,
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
    for place in self.places.clone() {
      let stopped = met.iter().flatten().map(|met| Oracle {
        stopped: Some(met.clone()),
        ..place.clone()
      });
      self.places.extend(stopped);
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

fn run<S, M, W>(seed: u64, bomb: bool)
where
  S: Subject,
  M: Holds<S>,
  W: Memory<Slot<'static, S>> + 'static,
{
  let mut rng = Rng::new(seed);
  let src = S::source(&mut rng);
  let whole = rng.below(4) != 0;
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
  let mut model = Model::<S>::new(src, whole, M::VERBOSE);
  (model.budget, model.bomb) = (budget, bomb);
  (model.levels, model.most_levels) = (limits.levels, limits.levels);
  for _ in 0..rng.below(30) {
    if bomb {
      arm(1 + rng.below(12) as u32);
      let went = catch_unwind(AssertUnwindSafe(|| {
        model.step(&mut inp, &mut rng, 0).is_ok()
      }));
      if disarm() && went.is_err() {
        return model.survives(&mut inp);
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
      return;
    }
    if model.points.is_empty() {
      assert_eq!(inp.cold.open, back::Level::NONE, "a level is left over");
    }
    if rng.below(16) == 0 && !model.oracle.whole {
      // The rest of the source came, and it was nothing.
      inp.seal();
      model.seal();
    }
    if rng.below(16) == 0 && model.points.is_empty() {
      // The parse goes on in another input.
      let resume = inp.resume();
      assert_eq!(
        (&resume.at, resume.state),
        (&model.oracle.at, model.oracle.mode)
      );
      let limits = Limits {
        is_final: model.oracle.whole,
        ..limits
      };
      inp = Input::resume_at(src, resume, inp.into_emitter(), limits);
      model.oracle.taken = model.oracle.at.clone();
      (model.oracle.stopped, model.read) = (None, None);
    }
  }
  if !bomb {
    let _ = model.log(&mut inp);
  }
}

/// How many programs: more with `TOKORA_ORACLE`, one alone with `TOKORA_SEED`.
pub fn seeds() -> core::ops::Range<u64> {
  let number = |name| std::env::var(name).ok().and_then(|n| n.parse().ok());
  match number("TOKORA_SEED") {
    Some(seed) => seed..seed + 1,
    None => 0..number("TOKORA_ORACLE").unwrap_or(4_000),
  }
}

fn every<S, W>(bomb: bool)
where
  S: Subject,
  W: Memory<Slot<'static, S>> + 'static,
{
  for seed in seeds() {
    let told = catch_unwind(|| {
      run::<S, Hooked<S>, W>(seed, bomb);
      run::<S, Fatal, W>(seed, bomb);
    });
    if let Err(why) = told {
      std::eprintln!("seed {seed} with {}", std::any::type_name::<W>());
      std::panic::resume_unwind(why);
    }
  }
}

type T = Slot<'static, Lex>;
type B = Slot<'static, Before>;

#[test]
fn a_text_with_no_memory() {
  every::<Lex, ()>(false);
}

#[test]
fn a_text_with_a_small_memory() {
  every::<Lex, Ring<T, 1>>(false);
  every::<Lex, Ring<T, 4>>(false);
}

#[test]
fn a_text_with_the_heap() {
  every::<Lex, Heap<T, 3>>(false);
  every::<Lex, Heap<T>>(false);
}

/// A memory of a user's own, through the trait alone: two places, and a refusal of the rest.
struct Own<T>(Vec<T>);

impl<T> Default for Own<T> {
  fn default() -> Self {
    Self(Vec::new())
  }
}

impl<T> Memory<T> for Own<T> {
  fn push(&mut self, make: impl FnOnce() -> T) -> bool {
    let room = self.0.len() < 2;
    if room {
      self.0.push(make());
    }
    room
  }

  fn pop_front(&mut self) -> Option<T> {
    (!self.0.is_empty()).then(|| self.0.remove(0))
  }

  fn truncate(&mut self, len: usize) {
    self.0.truncate(len);
  }

  fn len(&self) -> usize {
    self.0.len()
  }

  fn get_mut(&mut self, i: usize) -> Option<&mut T> {
    self.0.get_mut(i)
  }
}

#[test]
fn a_text_with_a_memory_of_the_users() {
  every::<Lex, Own<T>>(false);
}

#[test]
fn tokens_that_were_lexed_before() {
  every::<Before, Ring<B, 2>>(false);
  every::<Before, Heap<B>>(false);
}

/// Each hook of the user's panics in turn: the drop of a token, the lexer, the emitter.
#[test]
fn a_panic_skips_no_token() {
  every::<Lex, ()>(true);
  every::<Lex, Ring<T, 4>>(true);
  every::<Lex, Heap<T>>(true);
  every::<Before, Heap<B>>(true);
}

/// Raw checkpoints settled in any order, or never: a place is always a place.
#[test]
fn raw_checkpoints_in_any_order() {
  fn each<S: Subject, W: Memory<Slot<'static, S>> + 'static>() {
    for seed in seeds() {
      let mut rng = Rng::new(seed ^ 0xD6E8_FEB8_6659_FD93);
      let src = S::source(&mut rng);
      let mut inp = In::<S, Fatal, W>::new(src, Fatal);
      let mut model = Model::<S>::new(src, true, false);
      model.raw = true;
      model.levels = Limits::DEFAULT.levels;
      model.most_levels = Limits::DEFAULT.levels;
      let mut open = vec![];
      for _ in 0..rng.below(40) {
        match rng.below(8) {
          0 | 1 => open.push((inp.save(), model.place())),
          2 | 3 if !open.is_empty() => {
            let (to, place) = open.swap_remove(rng.below(open.len() as u64) as usize);
            match rng.below(4) {
              0 => inp.commit(to),
              1 => drop(to),
              _ => {
                inp.restore(to);
                model.go_back(place, false);
              }
            }
          }
          _ => assert!(model.step(&mut inp, &mut rng, 3).is_ok(), "seed {seed}"),
        }
      }
      assert_eq!(inp.offset(), model.oracle.taken, "seed {seed}");
    }
  }
  each::<Lex, ()>();
  each::<Lex, Ring<T, 4>>();
  each::<Lex, Heap<T>>();
  each::<Before, Heap<B>>();
}

// ── the same program without its looks ──

/// A step of a program that is written down before it runs, so that it runs twice: with its
/// look-aheads, and without them.
#[derive(Debug)]
enum Act {
  Next,
  Peek,
  Head,
  Eat(K),
  /// Looks so far ahead, and takes so many of them.
  Ahead(usize, usize),
  Raw(bool),
  Skip(K),
  Attempt(Vec<Act>, bool),
  Guard(Vec<Act>, bool),
  Save(Vec<Act>, bool),
  Look(Vec<Act>),
}

fn acts(rng: &mut Rng, depth: u32) -> Vec<Act> {
  (0..rng.below(8)).map(|_| act(rng, depth)).collect()
}

fn act(rng: &mut Rng, depth: u32) -> Act {
  match rng.below(if depth < 3 { 17 } else { 10 }) {
    0..=2 => Act::Next,
    3 => Act::Peek,
    4 => Act::Head,
    5 => Act::Eat(rng.pick(&KINDS)),
    6 => {
      let far = rng.below(6) as usize;
      Act::Ahead(far, rng.below(far as u64 + 1) as usize)
    }
    7 => Act::Raw(rng.below(2) == 0),
    8 => Act::Skip(rng.pick(&KINDS)),
    9 => Act::Peek,
    10 => Act::Attempt(acts(rng, depth + 1), rng.below(2) == 0),
    11 => Act::Guard(acts(rng, depth + 1), rng.below(2) == 0),
    12 => Act::Save(acts(rng, depth + 1), rng.below(2) == 0),
    _ => Act::Look(acts(rng, depth + 1)),
  }
}

/// A look-ahead has stopped the parse: the two runs are compared up to here.
const STOPPED: &str = "a look met a stop";

/// Runs `acts`. Outside every look-ahead it writes down after each step what that saw, what the
/// emitter holds, and what was spent outside the look-aheads.
fn play<S, M, W>(
  inp: &mut In<S, M, W>,
  acts: &[Act],
  looks: bool,
  inside: bool,
  seen: &mut Vec<String>,
) where
  S: Subject,
  M: Holds<S>,
  W: Memory<Slot<'static, S>> + 'static,
{
  for act in acts {
    if std::env::var_os("TOKORA_SEED").is_some() && !inside {
      let c = &inp.cold;
      std::eprintln!(
        "T{} {act:.60?} | {:?} tk {:?} m {:?} s {} l {} lost {} as {} w {}..{} open {:?} em {:?} hot {}",
        u8::from(looks),
        inp.head,
        inp.taken,
        (
          inp.state().raw,
          inp.state().half,
          inp.state().dedents,
          inp.state().depth
        ),
        inp.spent(),
        inp.look_ahead_spent(),
        c.lost,
        !inp.aside.is_empty(),
        c.first.wrapping_sub(FIRST) as i64,
        c.next.wrapping_sub(FIRST) as i64,
        c.open,
        c.empties != Empties::NONE,
        inp.fuel != 0
      );
    }
    let saw = match act {
      Act::Next => format!("{:?}", inp.next()),
      Act::Peek => format!("{:?}", inp.peek()),
      Act::Head => format!(
        "{:?}",
        inp
          .head()
          .map(|head| head.map(|head| (head.kind(), head.span())))
      ),
      Act::Eat(kind) => format!("{:?}", inp.eat(*kind)),
      Act::Ahead(far, taken) => {
        let mut ahead = inp.ahead();
        let kinds: Vec<_> = (0..*far).map(|_| ahead.next()).collect();
        let taken = (*taken).min(ahead.given());
        format!("{kinds:?} {:?}", ahead.accept(taken))
      }
      Act::Raw(raw) => {
        inp.set_state(Mode {
          raw: *raw,
          ..*inp.state()
        });
        String::new()
      }
      Act::Skip(kind) => format!("{:?}", inp.skip_while(|token| token.data.kind() == *kind)),
      Act::Attempt(inner, keep) => {
        let kept = inp.attempt(|inp| {
          play(inp, inner, looks, inside, seen);
          keep.then_some(())
        });
        format!("{kept:?}")
      }
      Act::Guard(inner, keep) => {
        let mut guard = inp.begin();
        play(&mut guard, inner, looks, inside, seen);
        if *keep {
          guard.commit();
        } else {
          drop(guard);
        }
        String::new()
      }
      Act::Save(inner, back) => {
        let to = inp.save();
        play(inp, inner, looks, inside, seen);
        if *back {
          inp.restore(to);
        } else {
          inp.commit(to);
        }
        String::new()
      }
      Act::Look(inner) => {
        // A stop that is met stays, also behind a look-ahead: the program goes on without it, on
        // both sides.
        inp.lift_stop();
        if looks {
          inp.look_ahead(|inp| play(inp, inner, looks, true, seen));
          // A look-ahead that meets a stop changes what the parse does: nothing is promised then.
          if inp.lift_stop().is_some() {
            seen.push(STOPPED.into());
            return;
          }
        }
        String::new()
      }
    };
    if !inside {
      let (spent, looked) = (inp.spent(), inp.look_ahead_spent());
      assert!(looked <= spent);
      let what = match act {
        Act::Look(_) => "Look".into(),
        Act::Attempt(..) => "Attempt".into(),
        Act::Guard(..) => "Guard".into(),
        Act::Save(..) => "Save".into(),
        act => format!("{act:?}"),
      };
      seen.push(format!(
        "{what}: {saw} {:?} spent {}",
        inp.emitter().log(),
        spent - looked
      ));
    }
  }
}

/// `spent() - look_ahead_spent()` is what the same program spends with its look-aheads left out,
/// and they change nothing that it sees.
fn without_looks<S, W>()
where
  S: Subject,
  W: Memory<Slot<'static, S>> + 'static,
{
  fn once<S, M, W>(seed: u64)
  where
    S: Subject,
    M: Holds<S>,
    W: Memory<Slot<'static, S>> + 'static,
  {
    let mut rng = Rng::new(seed);
    let src = S::source(&mut rng);
    let program: Vec<Act> = (0..rng.below(16)).map(|_| act(&mut rng, 0)).collect();
    let run = |looks| {
      let limits = Limits {
        levels: 8,
        ..Limits::DEFAULT
      };
      let mut inp = In::<S, M, W>::with(src, Mode::default(), M::new(), limits);
      let mut seen = vec![];
      play(&mut inp, &program, looks, false, &mut seen);
      seen
    };
    let (with, without) = (run(true), run(false));
    for (step, (with, without)) in with.iter().zip(&without).enumerate() {
      if with == STOPPED {
        return;
      }
      assert_eq!(
        with, without,
        "seed {seed}, step {step} of {program:?} over {src:?}"
      );
    }
    assert_eq!(with.len(), without.len());
  }

  for seed in seeds() {
    let told = catch_unwind(|| {
      once::<S, Hooked<S>, W>(seed);
      once::<S, Fatal, W>(seed);
    });
    if let Err(why) = told {
      std::eprintln!("seed {seed} with {}", std::any::type_name::<W>());
      std::panic::resume_unwind(why);
    }
  }
}

#[test]
fn looks_are_counted_apart_with_no_memory() {
  without_looks::<Lex, ()>();
}

#[test]
fn looks_are_counted_apart_with_a_small_memory() {
  without_looks::<Lex, Ring<T, 1>>();
  without_looks::<Lex, Ring<T, 4>>();
  without_looks::<Lex, Own<T>>();
}

#[test]
fn looks_are_counted_apart_with_the_heap() {
  without_looks::<Lex, Heap<T, 3>>();
  without_looks::<Lex, Heap<T>>();
}

#[test]
fn looks_are_counted_apart_over_tokens_lexed_before() {
  without_looks::<Before, Ring<B, 2>>();
  without_looks::<Before, Heap<B>>();
}
