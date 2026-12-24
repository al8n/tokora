//! The input against an oracle that keeps nothing and scans every place afresh.

use std::{
  cell::{Cell, RefCell},
  collections::HashSet,
  panic::{AssertUnwindSafe, catch_unwind},
  string::{String, ToString},
  vec,
  vec::Vec,
};

use super::{lexer::text, *};
use crate::{SimpleSpan, Token as _, emitter::Fatal};

// ── a lexer with everything that is awkward ──

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum K {
  Name,
  Int,
  Float,
  Dot,
  Open,
  Close,
  Str,
  Half,
  OtherHalf,
  Dedent,
  Raw,
}
impl core::fmt::Display for K {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    write!(f, "{self:?}")
  }
}

thread_local! {
  /// Panic in the nth hook of the user's that runs from now on. Zero is never.
  static BOMB: Cell<u32> = const { Cell::new(0) };
  /// Only what the input itself runs counts: neither the oracle's scans nor the test's own drops.
  static ARMED: Cell<bool> = const { Cell::new(false) };
  static PLACES: RefCell<Vec<(usize, Mode)>> = const { RefCell::new(Vec::new()) };
}
fn hook() {
  let left = BOMB.get();
  if left != 0 && ARMED.get() {
    BOMB.set(left - 1);
    if left == 1 && !std::thread::panicking() {
      // No hook of the panic's own: the test wants thousands of these.
      std::panic::resume_unwind(std::boxed::Box::new("bomb"));
    }
  }
}

/// An operation of the input.
fn real<T>(f: impl FnOnce() -> T) -> T {
  ARMED.set(true);
  let out = f();
  ARMED.set(false);
  out
}

/// A string token owns its text, and dropping it is a hook of the user's.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Owned(String);
impl Drop for Owned {
  fn drop(&mut self) {
    hook();
  }
}
#[derive(Debug, Clone, PartialEq, Eq)]
enum Tok {
  Plain(K, String),
  Str(Owned),
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct Bad(usize);
impl crate::Token<'_> for Tok {
  type Kind = K;
  type Error = Bad;
  const SCAN_LOOKAHEAD: crate::ScanLookahead = crate::ScanLookahead::WithinSpan;
  fn kind(&self) -> K {
    match self {
      Self::Plain(kind, _) => *kind,
      Self::Str(_) => K::Str,
    }
  }
  fn is_trivia(&self) -> bool {
    false
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
struct Mode {
  raw: bool,
  half: bool,
  dedents: u8,
  depth: u8,
}

struct Lex;
impl<'inp> Lexer<'inp> for Lex {
  type Source = str;
  type Token = Tok;
  type State = Mode;
  type Scratch = u32;
  type Span = SimpleSpan;

  fn scan(src: &'inp str, mut at: usize, state: &mut Mode, out: &mut Aside<Tok, Bad>, scratch: &mut u32) -> Scan<K> {
    *scratch += 1;
    PLACES.with_borrow_mut(|places| places.push((at, *state)));
    let b = src.as_bytes();
    if state.half {
      // The second of two tokens at one span.
      state.half = false;
      hook();
      return Scan::Token { kind: K::OtherHalf, start: at - 1, end: at };
    }
    if state.dedents != 0 {
      state.dedents -= 1;
      hook();
      return Scan::Token { kind: K::Dedent, start: at, end: at };
    }
    while at < b.len() && b[at] == b' ' {
      at += 1;
    }
    let Some(&c) = b.get(at) else {
      return Scan::End { at };
    };
    let one = |kind| Scan::Token { kind, start: at, end: at + 1 };
    if state.raw && c != b'}' {
      return one(K::Raw);
    }
    match c {
      b'a'..=b'z' => {
        let end = at + b[at..].iter().take_while(|c| c.is_ascii_lowercase()).count();
        Scan::Token { kind: K::Name, start: at, end }
      }
      b'0'..=b'9' => {
        let digits = |at: usize| b[at.min(b.len())..].iter().take_while(|c| c.is_ascii_digit()).count();
        let end = at + digits(at);
        if b.get(end) == Some(&b'.') {
          let more = digits(end + 1);
          if more != 0 {
            return Scan::Token { kind: K::Float, start: at, end: end + 1 + more };
          }
          return Scan::Token { kind: K::Int, start: at, end }.far(end + 1);
        }
        Scan::Token { kind: K::Int, start: at, end }
      }
      b'.' => one(K::Dot),
      b'"' => {
        let len = b[at + 1..].iter().take_while(|&&c| c != b'"').count();
        let end = at + 1 + len;
        if b.get(end).is_none() {
          return out.error(Bad(at), at, end);
        }
        out.token(Tok::Str(Owned(src[at + 1..end].to_string())));
        Scan::Token { kind: K::Str, start: at, end: end + 1 }
      }
      b'(' | b'{' => {
        state.depth += 1;
        hook();
        if state.depth > 3 {
          return out.halt(Bad(at), at);
        }
        one(K::Open)
      }
      b')' | b'}' => {
        state.depth = state.depth.saturating_sub(1);
        state.raw = false;
        one(K::Close)
      }
      b'%' => {
        state.half = true;
        one(K::Half)
      }
      b'~' => {
        state.dedents = 2;
        one(K::Dedent)
      }
      _ => out.error(Bad(at), at, at + 1),
    }
  }

  fn token(kind: K, text: &'inp str) -> Tok {
    Tok::Plain(kind, text.to_string())
  }
}

// ── the oracle ──

type Log = Vec<(SimpleSpan, Oops)>;
#[derive(Debug, Clone, PartialEq, Eq)]
struct Oops(usize);
impl<'inp> From<Problem<'inp, Lex>> for Oops {
  fn from(problem: Problem<'inp, Lex>) -> Self {
    match problem {
      Problem::Lexer(error) => Self(error.data.0),
      _ => unreachable!(),
    }
  }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Seen {
  Token(Tok, usize, usize),
  End,
  Fail(Fail<Oops>),
}

impl Seen {
  /// Nothing comes behind the end, a stop, or an error of the lexer's own limit.
  fn is_last(&self) -> bool {
    matches!(self, Self::End | Self::Fail(Fail::Halt(_)))
  }
}

/// Where a parse stands, and nothing about how it came there.
#[derive(Debug, Clone)]
struct Oracle<'inp> {
  src: &'inp str,
  whole: bool,
  verbose: bool,
  at: usize,
  mode: Mode,
  taken: usize,
  log: Log,
  /// The error of the lexer's own limit was handed out: from now on it is a stop.
  stopped: Option<usize>,
}
impl Oracle<'_> {
  /// The item at the place, and the place behind it. Errors on the way are told.
  fn read(&mut self) -> (Seen, usize, Mode) {
    if let Some(at) = self.stopped {
      return (Seen::Fail(Fail::Halt(Halt::Lexer { at })), self.at, self.mode);
    }
    loop {
      let (mut mode, mut out, mut scratch) = (self.mode, Aside::Empty, 0);
      let (kind, start, end, reach) = match Lex::scan(self.src, self.at, &mut mode, &mut out, &mut scratch) {
        Scan::Token { kind, start, end } => (Some(kind), start, end, end),
        Scan::Far { kind, start, end, read_to } => (Some(kind), start, end, read_to),
        Scan::Error { start, end, read_to } => (None, start, end, read_to),
        Scan::End { .. } if self.whole => return (Seen::End, self.at, self.mode),
        Scan::End { .. } => return (Seen::Fail(Fail::Halt(Halt::Incomplete { at: self.at })), self.at, self.mode),
        Scan::Halt { at } => {
          let Aside::Error(Bad(e)) = out else { unreachable!() };
          if !self.verbose {
            self.stopped = Some(at);
            return (Seen::Fail(Fail::Error(Oops(e))), self.at, self.mode);
          }
          self.log.push((SimpleSpan::new(at, at), Oops(e)));
          return (Seen::Fail(Fail::Halt(Halt::Lexer { at })), self.at, self.mode);
        }
      };
      if !self.whole && reach >= self.src.len() {
        return (Seen::Fail(Fail::Halt(Halt::Incomplete { at: self.at })), self.at, self.mode);
      }
      let Some(kind) = kind else {
        let Aside::Error(Bad(e)) = out else { unreachable!() };
        (self.at, self.mode) = (end, mode);
        if !self.verbose {
          return (Seen::Fail(Fail::Error(Oops(e))), end, mode);
        }
        self.log.push((SimpleSpan::new(start, end), Oops(e)));
        continue;
      };
      let token = match out {
        Aside::Token(token) => token,
        _ => Lex::token(kind, text(self.src, start, end)),
      };
      return (Seen::Token(token, start, end), end, mode);
    }
  }
  /// Everything from here to the end or the first stop.
  fn rest(&self) -> Vec<Seen> {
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

// ── the programs ──

struct Rng(u64);
impl Rng {
  fn below(&mut self, n: u64) -> u64 {
    self.0 ^= self.0 << 13;
    self.0 ^= self.0 >> 7;
    self.0 ^= self.0 << 17;
    (self.0 >> 11) % n
  }
}

trait Told {
  fn log(&self) -> Option<&Log>;
}
impl Told for Hooked {
  fn log(&self) -> Option<&Log> {
    Some(&self.0)
  }
}
impl Told for Fatal<Oops> {
  fn log(&self) -> Option<&Log> {
    None
  }
}
/// Keeps errors; each of its methods is a hook of the user's.
#[derive(Default)]
struct Hooked(Log);
impl Emitter<'_, Lex, Oops> for Hooked {
  type Mark = usize;
  fn mark(&mut self) -> usize {
    self.0.len()
  }
  fn rewind(&mut self, mark: usize) {
    self.0.truncate(mark);
    hook();
  }
  fn error(&mut self, span: SimpleSpan, error: Oops) -> Result<(), Oops> {
    self.0.push((span, error));
    hook();
    Ok(())
  }
}

type Cx<'inp, M, W> = ParserContext<'inp, Lex, Oops, M, (), W>;

struct Run<'inp, M, W>
where
  M: Emitter<'inp, Lex, Oops>,
  W: Memory<Slot<'inp, Lex>>,
{
  inp: Input<'inp, Cx<'inp, M, W>>,
  oracle: Oracle<'inp>,
  /// The oracle's head: was it read, so that its errors are told?
  read: Option<(Seen, usize, Mode)>,
  /// Places where a hook that panics may leave the input: each open checkpoint, and where an
  /// operation was about to go.
  places: Vec<Oracle<'inp>>,
  /// Several tokens are being taken at once.
  accepting: bool,
  budget: bool,
}

/// The budget is spent: the program ends.
enum Stop {
  Spent,
}

impl<'inp, M, W> Run<'inp, M, W>
where
  M: Emitter<'inp, Lex, Oops> + Told + 'inp,
  W: Memory<Slot<'inp, Lex>> + 'inp,
{
  fn head(&mut self) -> Seen {
    let read = self.read.get_or_insert_with(|| self.oracle.read());
    read.0.clone()
  }
  /// A failure that is an error was told: the stream goes on behind it.
  fn told(&mut self, seen: &Seen) {
    if let Seen::Fail(Fail::Error(_)) = seen {
      self.read = None;
    }
  }
  fn same<T>(&self, mine: Result<T, Fail<Oops>>, theirs: &Seen) -> Result<Option<T>, Stop> {
    match (mine, theirs) {
      (Err(Fail::Halt(Halt::Budget { .. })), _) if self.budget => Err(Stop::Spent),
      (Err(fail), Seen::Fail(theirs)) => {
        assert_eq!(&fail, theirs);
        Ok(None)
      }
      (Err(fail), theirs) => panic!("{fail:?}, but the oracle has {theirs:?}"),
      (Ok(_), Seen::Fail(theirs)) => panic!("an answer, but the oracle has {theirs:?}"),
      (Ok(mine), _) => Ok(Some(mine)),
    }
  }
  fn step(&mut self, rng: &mut Rng, depth: u32) -> Result<(), Stop> {
    // Kept when a panic passes: the operation may not have begun.
    self.places.push(self.oracle.clone());
    let out = self.op(rng, depth);
    self.places.pop();
    out
  }
  fn op(&mut self, rng: &mut Rng, depth: u32) -> Result<(), Stop> {
    let op = rng.below(16);
    if std::env::var_os("TOKORA_SEED").is_some() {
      std::eprintln!("{:depth$}{op} at {} {:?} | {:?}", "", self.oracle.at, self.read, self.inp, depth = 2 * depth as usize);
    }
    match op {
      0..=2 => {
        let theirs = self.head();
        let mine = real(|| self.inp.peek());
        if let Some(mine) = self.same(mine, &theirs)? {
          assert_eq!(mine, if let Seen::Token(token, ..) = &theirs { Some(token.kind()) } else { None });
        }
        self.told(&theirs);
      }
      3..=6 => {
        let theirs = self.head();
        let mine = real(|| self.inp.next());
        if let Some(mine) = self.same(mine, &theirs)? {
          match (mine, &theirs) {
            (Some(mine), Seen::Token(token, start, end)) => {
              assert_eq!((&mine.data, mine.span), (token, SimpleSpan::new(*start, *end)));
              self.take();
            }
            (None, Seen::End) => {}
            (mine, theirs) => panic!("{mine:?} is not {theirs:?}"),
          }
        }
        self.told(&theirs);
      }
      7 | 8 => {
        let theirs = self.head();
        let kind = [K::Name, K::Str, K::Half, K::Dedent, K::OtherHalf][rng.below(5) as usize];
        let mine = real(|| self.inp.eat(kind));
        if let Some(mine) = self.same(mine, &theirs)? {
          let want = matches!(&theirs, Seen::Token(token, ..) if token.kind() == kind);
          assert_eq!(mine.is_some(), want);
          if want {
            self.take();
          }
        }
        self.told(&theirs);
      }
      9 => {
        // look further, and perhaps take what was passed
        let theirs = self.head();
        if let Seen::Fail(_) = theirs {
          let mine = real(|| self.inp.ahead().next());
          let _ = self.same(mine, &theirs)?;
          self.told(&theirs);
          return Ok(());
        }
        let far = rng.below(7);
        let mut there = self.oracle.clone();
        let mut kinds = vec![];
        let mut end = false;
        let mut ahead = self.inp.ahead();
        for i in 0..=far {
          let theirs = if i == 0 { self.read.clone().unwrap() } else { Self::passing(&mut there) };
          let mine = real(|| ahead.next());
          match (mine, &theirs.0) {
            (Err(Fail::Halt(Halt::Budget { .. })), _) if self.budget => return Err(Stop::Spent),
            (Err(mine), Seen::Fail(theirs)) => {
              // An error of the lexer's own limit is told when the parser comes there.
              assert!(mine == *theirs || matches!((&mine, theirs), (Fail::Halt(Halt::Lexer { .. }), Fail::Error(_))));
              return Ok(());
            }
            (Ok(None), Seen::End) => {
              end = true;
              break;
            }
            (Ok(Some(mine)), Seen::Token(token, ..)) => assert_eq!(mine, token.kind()),
            (mine, theirs) => panic!("{mine:?} is not {theirs:?}"),
          }
          kinds.push(theirs.0.clone());
          (there.at, there.mode) = (theirs.1, theirs.2);
        }
        let _ = end;
        if rng.below(2) == 0 {
          self.accepting = true;
          let n = rng.below(kinds.len() as u64 + 1) as usize;
          assert_eq!(ahead.given(), kinds.len());
          kinds.truncate(n);
          let mine = real(|| ahead.accept(n));
          self.accepting = false;
          for _ in kinds {
            let theirs = self.head();
            if let Seen::Fail(_) = &theirs {
              let _ = self.same(mine, &theirs)?;
              self.told(&theirs);
              return Ok(());
            }
            self.take();
          }
          match mine {
            Err(Fail::Halt(Halt::Budget { .. })) if self.budget => return Err(Stop::Spent),
            mine => assert_eq!(mine, Ok(self.oracle.taken)),
          }
        }
      }
      10 => {
        let mode = Mode { raw: rng.below(2) == 0, ..*self.inp.state() };
        assert_eq!(*self.inp.state(), self.oracle.mode);
        self.places.push(Oracle { mode, stopped: None, ..self.oracle.clone() });
        real(|| self.inp.set_state(mode));
        self.places.pop();
        self.oracle.mode = mode;
        self.oracle.stopped = None;
        self.read = None;
      }
      11..=14 if depth < 4 => {
        let (oracle, read) = (self.oracle.clone(), self.read.clone());
        let keep = rng.below(3) == 0;
        let steps = rng.below(7);
        self.places.push(oracle.clone());
        let to = real(|| self.inp.save());
        for _ in 0..steps {
          if let Err(stop) = self.step(rng, depth + 1) {
            real(|| self.inp.restore(to));
            return Err(stop);
          }
        }
        if keep {
          real(|| self.inp.commit(to));
        } else {
          real(|| self.inp.restore(to));
          (self.oracle, self.read) = (oracle, read);
        }
        self.places.pop();
      }
      _ => {
        assert_eq!(self.inp.offset(), self.oracle.taken);
        // The head may be read on one side only: what is told before it is told by both.
        self.log();
      }
    }
    Ok(())
  }
  fn log(&mut self) {
    let theirs = self.head();
    let mine = real(|| self.inp.peek());
    if self.same(mine, &theirs).is_ok()
      && let Some(log) = self.inp.emitter().log()
    {
      assert_eq!(log, &self.oracle.log);
    }
    self.told(&theirs);
  }
  /// The next item of a look-ahead: errors are passed over in silence.
  fn passing(there: &mut Oracle<'inp>) -> (Seen, usize, Mode) {
    let verbose = core::mem::replace(&mut there.verbose, true);
    let out = there.read();
    there.verbose = verbose;
    out
  }
  fn take(&mut self) {
    let Some((Seen::Token(_, _, end), at, mode)) = self.read.take() else { unreachable!() };
    (self.oracle.at, self.oracle.mode, self.oracle.taken) = (at, mode, end);
  }
  /// What is left, read out on both sides.
  fn drain(&mut self) -> Vec<Seen> {
    let mut all = vec![];
    loop {
      let seen = match real(|| self.inp.next()) {
        Ok(Some(token)) => Seen::Token(token.data, token.span.start(), token.span.end()),
        Ok(None) => Seen::End,
        Err(fail) => Seen::Fail(fail),
      };
      let done = seen.is_last();
      all.push(seen);
      if done {
        return all;
      }
    }
  }
}

fn source(rng: &mut Rng) -> String {
  let parts = [
    "ab", "c", "12", "1.5", "7.", ".", "(", ")", "{", "}", "\"s t\"", "\"", "%", "~", "!", "?!", " ", "  ", "x",
  ];
  (0..rng.below(24)).map(|_| parts[rng.below(parts.len() as u64) as usize]).collect()
}

fn run<M, W>(seed: u64, emitter: impl Fn() -> M, verbose: bool, bomb: bool)
where
  M: Emitter<'static, Lex, Oops> + Told + 'static,
  W: Memory<Slot<'static, Lex>> + 'static,
{
  let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
  let src: &'static str = std::boxed::Box::leak(source(&mut rng).into_boxed_str());
  let whole = rng.below(4) != 0;
  let budget = !bomb && rng.below(4) == 0;
  let items = if budget { rng.below(40) as usize } else { usize::MAX };
  let limits = Limits { items, levels: 8, is_final: whole };
  BOMB.set(0);
  let mut run: Run<'static, M, W> = Run {
    inp: Input::with(src, Mode::default(), emitter(), limits),
    oracle: Oracle { src, whole, verbose, at: 0, mode: Mode::default(), taken: 0, log: vec![], stopped: None },
    read: None,
    places: vec![],
    accepting: false,
    budget,
  };
  for _ in 0..rng.below(30) {
    if bomb {
      // One hook panics within this step. The input then stands where the operation began, where
      // it was going, or at a checkpoint that was open: no token is lost, and none comes twice.
      BOMB.set(1 + rng.below(12) as u32);
      let went = catch_unwind(AssertUnwindSafe(|| run.step(&mut rng, 0)));
      ARMED.set(false);
      let burst = BOMB.replace(0) == 0 && went.is_err();
      if burst {
        let left = run.drain();
        run.places.push(run.oracle.clone());
        if let Some((_, at, mode)) = run.read {
          run.places.push(Oracle { at, mode, ..run.oracle.clone() });
        }
        let lawful = run.places.iter().any(|place| {
          let rest = place.rest();
          rest == left || run.accepting && rest.ends_with(&left)
        });
        assert!(lawful, "seed {seed}, {src:?}: after a panic {left:?} is left, of {:?}", run.oracle.rest());
        return;
      }
      if let Err(other) = went {
        std::panic::resume_unwind(other);
      }
      continue;
    }
    match run.step(&mut rng, 0) {
      Ok(()) => {}
      Err(Stop::Spent) => {
        assert!(run.inp.spent() <= items, "seed {seed}");
        return;
      }
    }
    assert!(run.inp.spent() <= items, "seed {seed}");
  }
  if !bomb {
    run.log();
  }
}

/// How many programs: more with `TOKORA_ORACLE`, one alone with `TOKORA_SEED`.
fn seeds() -> core::ops::Range<u64> {
  if let Some(seed) = std::env::var("TOKORA_SEED").ok().and_then(|n| n.parse().ok()) {
    return seed..seed + 1;
  }
  0..std::env::var("TOKORA_ORACLE").ok().and_then(|n| n.parse().ok()).unwrap_or(4_000)
}

#[test]
fn a_memory_is_a_queue() {
  a_queue::<Ring<u32, 3>>();
  a_queue::<Heap<u32, 3>>();
}

fn a_queue<W: Memory<u32>>() {
  let mut ring = W::default();
  let mut model = std::collections::VecDeque::new();
  let mut rng = Rng(77);
  for i in 0..10_000 {
    match rng.below(4) {
      0 | 1 => {
        let taken = ring.push(|| i);
        assert_eq!(taken, model.len() < 3);
        if taken {
          model.push_back(i);
        }
      }
      2 => assert_eq!(ring.pop_front(), model.pop_front()),
      _ => {
        let len = rng.below(4) as usize;
        ring.truncate(len);
        model.truncate(len);
      }
    }
    assert_eq!(ring.len(), model.len());
    for j in 0..4 {
      assert_eq!(ring.get_mut(j).copied(), model.get(j).copied());
    }
  }
}

fn every<W>(bomb: bool)
where
  W: Memory<Slot<'static, Lex>> + 'static,
{
  for seed in seeds() {
    let told = catch_unwind(|| {
      run::<Hooked, W>(seed, Hooked::default, true, bomb);
      run::<Fatal<Oops>, W>(seed, Fatal::new, false, bomb);
    });
    if let Err(why) = told {
      std::eprintln!("seed {seed}");
      std::panic::resume_unwind(why);
    }
  }
}

type S = Slot<'static, Lex>;

#[test]
fn any_memory_gives_the_oracle_s_answers() {
  every::<()>(false);
  every::<Ring<S, 1>>(false);
  every::<Ring<S, 4>>(false);
  every::<Heap<S, 3>>(false);
  every::<Heap<S>>(false);
}

/// Each hook of the user's panics in turn: the drop of a token, the lexer, the emitter.
#[test]
fn a_panic_skips_no_token() {
  every::<()>(true);
  every::<Ring<S, 4>>(true);
  every::<Heap<S>>(true);
}

/// No place is scanned twice while the memory suffices, no token owns anything, and nothing is
/// refused: neither by a rollback nor by a look-ahead.
#[test]
fn nothing_is_scanned_twice() {
  for seed in seeds() {
    let mut rng = Rng(seed.wrapping_mul(0x2545_F491_4F6C_DD1D) | 1);
    let parts = ["ab ", "12 ", "7. ", "%", "~", ") ", " "];
    let src: String = (0..rng.below(30)).map(|_| parts[rng.below(parts.len() as u64) as usize]).collect();
    let mut inp = Input::<FatalContext<'_, Lex, Oops>>::new(&src, Fatal::new());
    PLACES.with_borrow_mut(Vec::clear);
    fn go<'a>(inp: &mut Input<'a, FatalContext<'a, Lex, Oops>>, rng: &mut Rng, depth: u32) {
      for _ in 0..rng.below(8) {
        match rng.below(6) {
          0 => drop(inp.peek()),
          1 | 2 => drop(inp.next()),
          3 => {
            let mut ahead = inp.ahead();
            for _ in 0..rng.below(6) {
              drop(ahead.next());
            }
          }
          _ if depth < 4 => {
            let keep = rng.below(2) == 0;
            inp.attempt(|inp| {
              go(inp, rng, depth + 1);
              keep.then_some(())
            });
          }
          _ => {}
        }
      }
    }
    go(&mut inp, &mut rng, 0);
    while let Ok(Some(_)) = inp.next() {}
    PLACES.with_borrow(|places| {
      let mut seen = HashSet::new();
      for place in places {
        assert!(seen.insert(*place), "seed {seed}: {place:?} was scanned twice in {src:?}");
      }
    });
  }
}

/// Gives an empty token for ever.
struct Stands;
impl<'inp> Lexer<'inp> for Stands {
  type Source = str;
  type Token = Tok;
  type State = ();
  type Scratch = ();
  type Span = SimpleSpan;
  fn scan(_: &'inp str, at: usize, (): &mut (), _: &mut Aside<Tok, Bad>, (): &mut ()) -> Scan<K> {
    Scan::Token { kind: K::Dedent, start: at, end: at }
  }
  fn token(kind: K, text: &'inp str) -> Tok {
    Tok::Plain(kind, text.to_string())
  }
}
impl<'inp> From<Problem<'inp, Stands>> for Oops {
  fn from(_: Problem<'inp, Stands>) -> Self {
    Self(0)
  }
}

/// A lexer that never advances ends the parse, however the parser reads.
#[test]
fn a_lexer_that_stands_still_is_stopped() {
  type Cx<'a, W> = ParserContext<'a, Stands, Oops, Fatal<Oops>, (), W>;
  fn ends<W: Memory<Slot<'static, Stands>> + 'static>(name: &str, is_final: bool, step: impl Fn(&mut Input<'static, Cx<'static, W>>, usize) -> bool) {
    let limits = Limits { is_final, ..Limits::DEFAULT };
    let mut inp = Input::<Cx<'static, W>>::with("some text", (), Fatal::new(), limits);
    let steps = (0..10_000).take_while(|&i| step(&mut inp, i)).count();
    assert!(steps < 1_000, "{name}, {is_final}: {steps} steps with {}", std::any::type_name::<W>());
    assert_eq!(inp.peek(), Err(Fail::Halt(Halt::Stuck { at: 0 })));
  }
  fn each<W: Memory<Slot<'static, Stands>> + 'static>() {
    for is_final in [true, false] {
      ends::<W>("next", is_final, |inp, _| inp.next().is_ok());
      ends::<W>("kept", is_final, |inp, _| inp.attempt(|inp| inp.next().ok()).is_some());
      ends::<W>("declined, then next", is_final, |inp, _| {
        inp.attempt(|inp| inp.next().ok().and(None::<()>));
        inp.next().is_ok()
      });
      ends::<W>("by turns", is_final, |inp, i| if i % 2 == 0 { inp.next().is_ok() } else { inp.attempt(|inp| inp.next().ok()).is_some() });
      ends::<W>("a look at three", is_final, |inp, _| inp.kinds::<3>().is_ok() && inp.next().is_ok());
    }
  }
  each::<()>();
  each::<Ring<Slot<'static, Stands>, 2>>();
  each::<Heap<Slot<'static, Stands>>>();
}

/// Raw checkpoints settled in any order, or never: a place is always a place.
#[test]
fn raw_checkpoints_in_any_order() {
  fn each<W: Memory<S> + 'static>() {
    for seed in seeds() {
      let mut rng = Rng(seed.wrapping_mul(0xD6E8_FEB8_6659_FD93) | 1);
      let src: &'static str = std::boxed::Box::leak(source(&mut rng).into_boxed_str());
      let mut run: Run<'static, Fatal<Oops>, W> = Run {
        inp: Input::with(src, Mode::default(), Fatal::new(), Limits::DEFAULT),
        oracle: Oracle { src, whole: true, verbose: false, at: 0, mode: Mode::default(), taken: 0, log: vec![], stopped: None },
        read: None,
        places: vec![],
        accepting: false,
        budget: false,
      };
      let mut open = vec![];
      for _ in 0..rng.below(40) {
        match rng.below(8) {
          0 | 1 => open.push((run.inp.save(), run.oracle.clone(), run.read.clone())),
          2 | 3 if !open.is_empty() => {
            let (to, oracle, read) = open.swap_remove(rng.below(open.len() as u64) as usize);
            match rng.below(4) {
              0 => run.inp.commit(to),
              1 => drop(to),
              _ => {
                run.inp.restore(to);
                (run.oracle, run.read) = (oracle, read);
              }
            }
          }
          _ => assert!(run.step(&mut rng, 3).is_ok(), "seed {seed}"),
        }
      }
      assert_eq!(run.inp.offset(), run.oracle.taken, "seed {seed}");
    }
  }
  each::<()>();
  each::<Ring<S, 4>>();
  each::<Heap<S>>();
}

/// A level is given back on every way out, and a refused one is no stop for good.
#[test]
fn levels_come_back() {
  let limits = Limits { levels: 2, ..Limits::DEFAULT };
  let mut inp = Input::<FatalContext<'_, Lex, Oops>>::with("a b c", Mode::default(), Fatal::new(), limits);
  fn deep<'a>(inp: &mut Input<'a, FatalContext<'a, Lex, Oops>>, n: usize) -> Result<usize, Fail<Oops>> {
    if n == 0 { Ok(inp.offset()) } else { inp.descend(|inp| deep(inp, n - 1)) }
  }
  assert_eq!(deep(&mut inp, 2), Ok(0));
  assert_eq!(deep(&mut inp, 3), Err(Fail::Halt(Halt::Depth { at: 0 })));
  let went = catch_unwind(AssertUnwindSafe(|| {
    let _ = inp.descend::<()>(|_| std::panic::resume_unwind(std::boxed::Box::new("bomb")));
  }));
  assert!(went.is_err());
  assert_eq!(deep(&mut inp, 2), Ok(0));
  assert_eq!(inp.kinds(), Ok([Some(K::Name), Some(K::Name), Some(K::Name), None]));
}

// ── two dialects, one grammar ──

macro_rules! dialect {
  ($lexer:ident, $kind:ident, $token:ident, $lang:ident, $comma:literal) => {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    enum $kind {
      Word,
      Comma,
    }
    impl core::fmt::Display for $kind {
      fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
      }
    }
    #[derive(Debug, Clone, PartialEq, Eq)]
    enum $token<'a> {
      Word(&'a str),
      Comma,
    }
    impl<'a> crate::Token<'a> for $token<'a> {
      type Kind = $kind;
      type Error = Bad;
      const SCAN_LOOKAHEAD: crate::ScanLookahead = crate::ScanLookahead::WithinSpan;
      fn kind(&self) -> $kind {
        match self {
          Self::Word(_) => $kind::Word,
          Self::Comma => $kind::Comma,
        }
      }
      fn is_trivia(&self) -> bool {
        false
      }
    }
    struct $lexer;
    impl<'inp> Lexer<'inp> for $lexer {
      type Source = str;
      type Token = $token<'inp>;
      type State = ();
      type Scratch = ();
      type Span = SimpleSpan;
      fn scan(src: &'inp str, mut at: usize, (): &mut (), out: &mut Aside<$token<'inp>, Bad>, (): &mut ()) -> Scan<$kind> {
        let b = src.as_bytes();
        while b.get(at) == Some(&b' ') {
          at += 1;
        }
        match b.get(at) {
          None => Scan::End { at },
          Some(&$comma) => Scan::Token { kind: $kind::Comma, start: at, end: at + 1 },
          Some(c) if c.is_ascii_lowercase() => {
            let end = at + b[at..].iter().take_while(|c| c.is_ascii_lowercase()).count();
            Scan::Token { kind: $kind::Word, start: at, end }
          }
          Some(_) => out.error(Bad(at), at, at + 1),
        }
      }
      fn token(kind: $kind, text: &'inp str) -> $token<'inp> {
        match kind {
          $kind::Word => $token::Word(text),
          $kind::Comma => $token::Comma,
        }
      }
    }
    struct $lang;
    impl<'inp, M, W> Words<'inp> for ParserContext<'inp, $lexer, Said, M, $lang, W>
    where
      M: Emitter<'inp, $lexer, Said, $lang> + 'inp,
      W: Memory<Slot<'inp, $lexer>> + 'inp,
    {
      const WORD: $kind = $kind::Word;
      const COMMA: $kind = $kind::Comma;
    }
    /// One error type for both languages, and each with its own words.
    impl<'inp> From<Problem<'inp, $lexer, $lang>> for Said {
      fn from(problem: Problem<'inp, $lexer, $lang>) -> Self {
        match problem {
          Problem::UnexpectedToken(_) => Self(stringify!($lang), "a token"),
          _ => Self(stringify!($lang), "something else"),
        }
      }
    }
  };
}
#[derive(Debug, PartialEq, Eq)]
struct Said(&'static str, &'static str);

/// What the shared grammar needs of a dialect.
trait Words<'inp>: Context<'inp, Lexer: Lexer<'inp, Source = str>> {
  const WORD: KindOf<'inp, <Self as Context<'inp>>::Lexer>;
  const COMMA: KindOf<'inp, <Self as Context<'inp>>::Lexer>;
}
dialect!(LexA, KindA, TokenA, LangA, b',');
dialect!(LexB, KindB, TokenB, LangB, b';');

fn word<'inp, C: Words<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, &'inp str, C> {
  use crate::{error::UnexpectedToken, utils::Expected};
  if inp.at(C::WORD)? {
    let span = inp.take();
    return Ok(inp.text(&span));
  }
  let at = inp.since(inp.offset());
  Err(Fail::new(Problem::UnexpectedToken(UnexpectedToken::with_expected_of(at, Expected::one(C::WORD)))))
}
fn words<'inp, C: Words<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, Vec<&'inp str>, C> {
  many::repeated_while(word, |kind| kind == C::WORD).separated_by(C::COMMA).at_least(1).collect_with(Vec::new).parse_input(inp)
}

#[test]
fn two_dialects_share_a_grammar() {
  type A<'a> = FatalContext<'a, LexA, Said, LangA>;
  type B<'a> = FatalContext<'a, LexB, Said, LangB>;
  fn go<'a, C: Words<'a, Emitter: Default, Lexer: Lexer<'a, State: Default>>>(src: &'a str) -> PResult<'a, Vec<&'a str>, C> {
    parse::<C, _>(words, src)
  }
  assert_eq!(go::<A<'_>>("a, bc, d"), Ok(vec!["a", "bc", "d"]));
  assert_eq!(go::<B<'_>>("a; bc; d"), Ok(vec!["a", "bc", "d"]));
  assert_eq!(go::<A<'_>>("a, , d"), Err(Fail::Error(Said("LangA", "a token"))));
  assert_eq!(go::<B<'_>>("; d"), Err(Fail::Error(Said("LangB", "a token"))));
  assert_eq!(go::<B<'_>>(""), Err(Fail::Error(Said("LangB", "something else"))));
}
