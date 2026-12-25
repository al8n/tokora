//! What the typed pratt driver **retains** while it descends, and what it still gives back.
//!
//! The driver used to open its cycle's `Commit` transaction before the operator was classified
//! and keep it open across the recursive operand parse, the fold and the CST wrap. A transaction
//! is not two words: its checkpoint carries the cursor, the committed span, a **clone of
//! `L::State`**, three offsets and an emitter mark. So a right-associative chain of depth `d`
//! pinned `d` of them at once, and a lexer with a large state paid `d` copies of it for as long as
//! the expression took to parse. The probe is now committed the instant the operator is accepted,
//! before any of that, and the only guard live across the recursion is one **expression-scoped**
//! guard opened by `ParseInput::parse_input`.
//!
//! This suite measures that with a lexer state that counts its own clones and drops, and then
//! pins the rollback semantics the narrowing had to preserve — because narrowing a guard is only
//! sound if every exit that used to restore still restores, and if the two exits that can no
//! longer restore for themselves are restored by something **wider**.
//!
//! One thing the narrowing does *not* preserve, and this suite could not pin: the probe's **pin**
//! is released with it, so during classify → recursion → fold → wrap the only live pin is the
//! expression base, and a rewind to a target between the two is no longer refused at the cause.
//! See `the_crossing_rewind_this_suite_could_not_reach` at the foot of this file for why no test
//! here exercises it — the short version is that it cannot be written from outside the crate at
//! all, with either guard shape.
//!
//! * **Probes A and B** are the discriminators: retained clones at the deepest frame, and the
//!   peak concurrent live states, are constants rather than functions of `d`. Both are linear in
//!   `d` on a per-cycle driver — `d + 1` and `d + 3`, measured by running these same cells against
//!   it. Both are asserted at their **exact** measured figures
//!   — `2` and `4`, at every depth in [`DEPTHS`] and in both profiles — and not as ceilings,
//!   because the claim the narrowing is justified by is a constant and a ceiling cannot pin one.
//! * **Probe C** is the time half, and is green on both sides on purpose: it pins that the space
//!   was not bought by re-saving. A "fix" that released a checkpoint early and re-took it per
//!   cycle would satisfy A and B and fail this. It stays an envelope for that reason — the
//!   narrowing moved its intercept, so an exact form could not be two-sided — but the envelope's
//!   slope is the measured one, which is what makes the sentence before this true.
//! * The **rollback cells** are the evidence. `unwind_restores_the_whole_expression` is red against
//!   per-cycle guards and green against the expression guard: per-cycle guards unwind only to the
//!   outermost live cycle's begin point, the expression guard unwinds to before the expression.
//!   `an_rhs_parser_panic_restores_the_whole_expression` is the same claim for the other unwind
//!   site — a panic raised inside `parse_pratt_rhs`, i.e. inside a *live probe guard* nested in
//!   an already-committed cycle — and `a_foot_of_cycle_refusal_restores_the_whole_expression`
//!   is the same claim for the non-panicking one. The `End`/floor/non-associative cells are
//!   keep-green: those exits still hold a live probe guard and must hand their deciding read
//!   straight back to the surrounding grammar.
//! * The **settle-shape cells** pin *how* every scope here is settled, not just that it is. The
//!   discriminator is a session point a hook opened and abandoned: it pins its base, and a
//!   *checked* `Transaction::rollback` refuses to cross a live pin — in release, *before* it
//!   restores anything — whereas `Transaction::rollback_abandoning_points` (and the rolling-back
//!   drop it names) abandons the point and then restores.
//!   `a_session_point_abandoned_in_a_fold_does_not_refuse_the_expression_rollback` pins that for
//!   the **expression** guard, and the five `..._across_an_abandoned_point` cells pin it for the
//!   five **cycle-scoped** probe exits, which called the checked verb until the point was
//!   made. `an_expression_rollback_takes_the_expressions_diagnostics_with_it` pins the other half
//!   of the settle — the emission log moves with the input, in both directions.
//! * The **profile cells** pin how many exits take an expression-scoped restore, which is the
//!   rest of that same contract sentence: *two, and in every build*. The guard is undecided for
//!   the whole of the driver's `parse`, so a `debug_assert` raised in there is a third one,
//!   visible only from a debug build — and the driver has three contract assertions to raise. The
//!   three `..._keeps_the_expression_in_both_profiles` cells assert the emission log and the
//!   handback with the same expected values on both sides of the profile split, and require the
//!   violation to arrive as a panic in debug and as the terminal error in release so neither side
//!   can pass vacuously.
//!
//! ## What this suite cannot reach: the `no_std` unwind edge
//!
//! The expression guard is `Rollback` policy rather than `Commit`, and the difference is
//! invisible from here. A `Commit` guard dropped mid-unwind rolls back too — but only in a
//! `std` build, where `Commit` reads `std::thread::panicking()`; under `no_std` the crate has no
//! panic fact to read, the constant is `false`, and a `Commit` guard *keeps* the torn
//! expression. That configuration cannot be exercised by any test in this file: observing a
//! caught unwind needs `catch_unwind`, which is `std`-only, so the very build in which the two
//! policies differ is the one in which the difference is unobservable. What is observable, and
//! is pinned above, is that the restore no longer depends on the unwind fact at all — the
//! foot-of-cycle and session-point cells reach the guard's rolling-back drop on paths where
//! nothing is panicking, which only a `ROLLBACK_ON_DROP` policy takes.
//!
//! The counters are process-global statics, so **every** test here — measuring or not — is
//! serialised behind [`MEASURE`], and takes the lock in a poison-tolerant way because one cell
//! panics by design.

use crate::support::*;
use tokora::{
  next::{Aside, Lexer, Problem, Scan},
  state::State,
};

use core::{
  cell::{Cell, RefCell},
  sync::atomic::{AtomicIsize, AtomicUsize, Ordering},
};
use std::sync::Mutex;

// ═══════════════════════════════════════════════════════════════════════════════
// The instrumented lexer state
// ═══════════════════════════════════════════════════════════════════════════════

/// Every `L::State` clone the input layer takes — a checkpoint capture is one — and every drop.
static CLONES: AtomicUsize = AtomicUsize::new(0);
/// Outstanding balance: states constructed or cloned, minus states dropped. Signed, because a
/// reset performed while a state is still live would otherwise underflow rather than read
/// negative, and a silent underflow is exactly the shape that makes a retention probe pass
/// vacuously.
static LIVE: AtomicIsize = AtomicIsize::new(0);
/// High-water mark of [`LIVE`].
static PEAK: AtomicIsize = AtomicIsize::new(0);

fn reset_counters() {
  CLONES.store(0, Ordering::Relaxed);
  LIVE.store(0, Ordering::Relaxed);
  PEAK.store(0, Ordering::Relaxed);
}

fn born() {
  let now = LIVE.fetch_add(1, Ordering::Relaxed) + 1;
  PEAK.fetch_max(now, Ordering::Relaxed);
}

/// A lexer state that is nothing but an accounting hook. It has no field: the whole point is that
/// what is being counted is the *number of live copies*, not their size — a real grammar's state
/// (a mode stack, an indentation stack, an interpolation depth) makes each copy expensive, and
/// this suite would rather fail on the count than on a benchmark.
#[derive(Debug)]
struct CountedState;

impl CountedState {
  fn new() -> Self {
    born();
    CountedState
  }
}

impl Default for CountedState {
  fn default() -> Self {
    Self::new()
  }
}

impl Clone for CountedState {
  fn clone(&self) -> Self {
    CLONES.fetch_add(1, Ordering::Relaxed);
    Self::new()
  }
}

impl Drop for CountedState {
  fn drop(&mut self) {
    LIVE.fetch_sub(1, Ordering::Relaxed);
  }
}

impl State for CountedState {
  type Error = ();

  fn check(&self) -> Result<(), ()> {
    Ok(())
  }
}

// ═══════════════════════════════════════════════════════════════════════════════
// Tokens and the one-character-per-token lexer
// ═══════════════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
  Num,
  Caret,
  Rewind,
}

impl core::fmt::Display for Kind {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    match self {
      Kind::Num => write!(f, "number"),
      Kind::Caret => write!(f, "^"),
      Kind::Rewind => write!(f, "@"),
    }
  }
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
  Num(i64),
  Caret,
  /// The foot-of-cycle fixture's token — see [`CountLexer::span`] for what makes it special and
  /// `a_fold_that_rewound_behind_the_operator_is_refused` for why nothing gentler reaches that
  /// check from outside the crate.
  Rewind,
}

impl core::fmt::Display for Tok {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    write!(f, "{self:?}")
  }
}

impl TokenT<'_> for Tok {
  type Kind = Kind;
  type Error = ();

  const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;

  fn kind(&self) -> Kind {
    match self {
      Tok::Num(_) => Kind::Num,
      Tok::Caret => Kind::Caret,
      Tok::Rewind => Kind::Rewind,
    }
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

/// One token per character over `1`-`9`, `^`, `@` and spaces.
///
/// A function of the source, the offset and the state now. The span that `@` reported falsely, to
/// move committed consumption backwards, is gone with the cells that needed it.
struct CountLexer<'a>(core::marker::PhantomData<&'a str>);

impl<'a> Lexer<'a> for CountLexer<'a> {
  type Offset = usize;
  type Source = str;
  type Token = Tok;
  type State = CountedState;
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    src: &'a str,
    at: usize,
    _: &mut CountedState,
    out: &mut Aside<Tok, ()>,
    _: &mut (),
  ) -> Scan<Kind, usize> {
    let b = src.as_bytes();
    let mut i = at;
    while i < b.len() && b[i] == b' ' {
      i += 1;
    }
    if i >= b.len() {
      return Scan::End { at: i };
    }
    let (start, end) = (i, i + 1);
    let token = match b[i] {
      b'^' => Tok::Caret,
      b'@' => Tok::Rewind,
      d if d.is_ascii_digit() => Tok::Num(i64::from(d - b'0')),
      _ => return out.error((), start, end),
    };
    let kind = token.kind();
    out.token(token);
    Scan::Token { kind, start, end }
  }

  fn token(_: Kind, _: &'a str) -> Tok {
    unreachable!("every token is left aside")
  }
}

// ═══════════════════════════════════════════════════════════════════════════════
// The fixture error
// ═══════════════════════════════════════════════════════════════════════════════

#[derive(Debug)]
struct RetErr;

impl From<Halt> for RetErr {
  fn from(_: Halt) -> Self {
    RetErr
  }
}

impl From<()> for RetErr {
  fn from(_: ()) -> Self {
    RetErr
  }
}
impl<'inp> From<UnexpectedToken<'inp, Tok, Kind, SimpleSpan>> for RetErr {
  fn from(_: UnexpectedToken<'inp, Tok, Kind, SimpleSpan>) -> Self {
    RetErr
  }
}
impl From<UnexpectedEoLhs> for RetErr {
  fn from(_: UnexpectedEoLhs) -> Self {
    RetErr
  }
}
impl From<UnexpectedEoRhs> for RetErr {
  fn from(_: UnexpectedEoRhs) -> Self {
    RetErr
  }
}
impl From<RecursionLimitReached> for RetErr {
  fn from(_: RecursionLimitReached) -> Self {
    RetErr
  }
}
impl From<NonAssociativeChain> for RetErr {
  fn from(_: NonAssociativeChain) -> Self {
    RetErr
  }
}
impl<O, Lang: ?Sized, Set: Clone + 'static> From<UnexpectedEot<O, Lang, Set>> for RetErr {
  fn from(_: UnexpectedEot<O, Lang, Set>) -> Self {
    RetErr
  }
}
/// What the productions ask of their context.
trait CountCx<'inp, E>:
  Context<'inp, Lexer = CountLexer<'inp>, Error = E, Lang = (), Alloc = DefaultAlloc>
{
}

impl<'inp, E, C> CountCx<'inp, E> for C where
  C: Context<'inp, Lexer = CountLexer<'inp>, Error = E, Lang = (), Alloc = DefaultAlloc>
{
}

type CountCtx<'inp> = FatalContext<'inp, CountLexer<'inp>, RetErr>;
type Ir<'inp, C> = Input<'inp, C>;

/// Runs `f` over `src`, under a limit of `levels` nested descents.
fn over_within<'inp, T>(
  levels: usize,
  src: &'inp str,
  f: impl FnOnce(&mut Ir<'inp, CountCtx<'inp>>) -> Result<T, Failure<RetErr>>,
) -> Result<T, RetErr> {
  let limits = Limits::DEFAULT.with_levels(levels);
  // `default` counts the state that it makes.
  #[allow(clippy::default_constructed_unit_structs)]
  let first = CountedState::default();
  let mut inp = Ir::<'inp, CountCtx<'inp>>::with(src, first, Fatal, limits);
  f(&mut inp).map_err(Failure::into_error)
}

/// Runs `f` over `src`.
fn over<'inp, T>(
  src: &'inp str,
  f: impl FnOnce(&mut Ir<'inp, CountCtx<'inp>>) -> Result<T, Failure<RetErr>>,
) -> Result<T, RetErr> {
  over_within(Limits::DEFAULT.levels, src, f)
}

// ═══════════════════════════════════════════════════════════════════════════════
// The measured grammar: `1 ^ 1 ^ 1 …`, right-associative
// ═══════════════════════════════════════════════════════════════════════════════

/// The binding power `^` reports. One value: this suite is about retention, not precedence.
const CARET: u8 = 5;

/// How many LHS entries this parse will make — `d + 1` for depth `d`. Set before the parse.
static TARGET_LHS_ENTRY: AtomicUsize = AtomicUsize::new(0);
/// LHS entries so far. Frame *k*'s LHS is entry *k + 1*, in strictly increasing depth order,
/// which is what makes the counter a depth probe without a separate stack.
static LHS_ENTRIES: AtomicUsize = AtomicUsize::new(0);
/// [`LIVE`] sampled at the entry to the **deepest** frame's LHS parser — the one moment every
/// frame of the chain is on the stack at once. This is the number the narrowing changes.
static LIVE_AT_DEEPEST: AtomicIsize = AtomicIsize::new(-1);

fn measured_lhs<'inp, Ctx: CountCx<'inp, RetErr>>(
  inp: &mut Ir<'inp, Ctx>,
) -> PResult<'inp, PrattLHS<i64, (), u8>, Ctx> {
  let entry = LHS_ENTRIES.fetch_add(1, Ordering::Relaxed) + 1;
  if entry == TARGET_LHS_ENTRY.load(Ordering::Relaxed) {
    // Sampled BEFORE this frame consumes anything, so what it counts is purely what the frames
    // above it are holding.
    LIVE_AT_DEEPEST.store(LIVE.load(Ordering::Relaxed), Ordering::Relaxed);
  }
  match inp.next()? {
    Some(tok) => match tok.into_data() {
      Tok::Num(n) => Ok(PrattLHS::Operand(n)),
      _ => Err(RetErr.into()),
    },
    None => Err(RetErr.into()),
  }
}

/// Right-associative `^`, and [`PrattRHS::End`] for everything else — including exhaustion, which
/// is what keeps the sentinel idiom out of this file.
fn measured_rhs<'inp, Ctx: CountCx<'inp, RetErr>>(
  inp: &mut Ir<'inp, Ctx>,
) -> PResult<'inp, PrattRHS<(), (), (), (), u8>, Ctx> {
  match inp.next()? {
    Some(tok) => match tok.into_data() {
      Tok::Caret => Ok(PrattRHS::Infix(Precedenced::new(
        PrattInfix::Right(()),
        CARET,
      ))),
      _ => Ok(PrattRHS::End),
    },
    None => Ok(PrattRHS::End),
  }
}

fn fold_prefix<'inp, Ctx: CountCx<'inp, RetErr>>(
  _i: &mut Ir<'inp, Ctx>,
  o: i64,
  _op: Precedenced<(), u8>,
) -> PResult<'inp, i64, Ctx> {
  Ok(o)
}

fn fold_postfix<'inp, Ctx: CountCx<'inp, RetErr>>(
  _i: &mut Ir<'inp, Ctx>,
  o: i64,
  _op: Precedenced<(), u8>,
) -> PResult<'inp, i64, Ctx> {
  Ok(o)
}

fn fold_infix<'inp, Ctx: CountCx<'inp, RetErr>>(
  _i: &mut Ir<'inp, Ctx>,
  l: i64,
  r: i64,
  _op: Precedenced<PrattInfix<(), (), ()>, u8>,
) -> PResult<'inp, i64, Ctx> {
  Ok(l + r)
}

fn measured_expr<'inp, Ctx: CountCx<'inp, RetErr>>(
  inp: &mut Ir<'inp, Ctx>,
) -> PResult<'inp, i64, Ctx> {
  pratt(
    measured_lhs,
    measured_rhs,
    fold_prefix,
    fold_infix,
    fold_postfix,
  )
  .parse_input(inp)
}

/// `"1 " + "^ 1 " * d` — `d` right-associative operators, so `d` nested driver frames.
fn chain(d: usize) -> String {
  let mut s = String::from("1 ");
  for _ in 0..d {
    s.push_str("^ 1 ");
  }
  s
}

/// One measurement: counters zeroed, the LHS sampler armed for depth `d`, one parse.
struct Measured {
  live_at_deepest: isize,
  peak: isize,
  clones: usize,
  value: i64,
}

/// The context the sweeping probes run under, and the one thing about it that is not incidental:
/// it sets its **own** recursion budget.
///
/// [`DEPTHS`] tops out at 64 operators, which is 65 live driver frames, and the input's *default*
/// budget is `RecursionLimiter::PARSE_DEFAULT_DEPTH` — 16, in every build, and deliberately
/// conservative because it is sized against the depth at which a measured *consumer* grammar
/// aborts on a 2 MiB thread. The probes outrun it: 65
/// frames is past 16 outright, and the point below stands whatever the figure is. A retention probe
/// that inherited it would stop measuring retention and start measuring the budget, and it would
/// do so silently: `measure` would fail at its `expect`, at one depth, for a reason that has
/// nothing to do with checkpoints. What the default is, and that both engines honour it, is
/// `pratt_limit.rs`'s subject; this suite says so explicitly and looks away.
fn measure(d: usize) -> Measured {
  let src = chain(d);
  LHS_ENTRIES.store(0, Ordering::Relaxed);
  TARGET_LHS_ENTRY.store(d + 1, Ordering::Relaxed);
  LIVE_AT_DEEPEST.store(-1, Ordering::Relaxed);
  reset_counters();
  let value: i64 = over_within(usize::MAX, &src, measured_expr).expect("the chain parses");
  let m = Measured {
    live_at_deepest: LIVE_AT_DEEPEST.load(Ordering::Relaxed),
    peak: PEAK.load(Ordering::Relaxed),
    clones: CLONES.load(Ordering::Relaxed),
    value,
  };
  assert_eq!(
    m.value,
    (d + 1) as i64,
    "the fixture must actually parse the whole chain at depth {d}, or the probe is measuring \
     nothing"
  );
  assert!(
    m.live_at_deepest >= 0,
    "the deepest LHS entry was never reached at depth {d}: the sampler is mis-armed and the \
     probe would pass vacuously"
  );
  m
}

/// The depths every probe sweeps. Two decades of `d`, so a retained-per-frame checkpoint cannot
/// hide inside a generous constant.
const DEPTHS: [usize; 6] = [2, 4, 8, 16, 32, 64];

/// The counters are process-global. Every cell in this file takes this, measuring or not.
static MEASURE: Mutex<()> = Mutex::new(());

fn measuring() -> std::sync::MutexGuard<'static, ()> {
  // One cell panics by design, so the lock is expected to be poisoned some of the time; a
  // poisoned counter mutex means "the previous test died", not "the counters are unusable".
  MEASURE.lock().unwrap_or_else(|e| e.into_inner())
}

// ═══════════════════════════════════════════════════════════════════════════════
// Probe A — retained clones at the deepest frame
// ═══════════════════════════════════════════════════════════════════════════════

/// Retained lexer-state clones at the deepest frame: the exact figure, not a ceiling.
///
/// The same at every depth in [`DEPTHS`] and in both profiles: **3** — the input's states on either
/// side of the token in front, and the one that the expression holds, to go back to if a panic ends
/// it. No operator probe is live at that instant: each frame commits its probe *before* it recurses.
///
/// Asserted exactly, because what is claimed is a *constant*, and a ceiling cannot pin one.
const RETAINED_EXACT: isize = 3;

#[test]
fn retained_state_clones_do_not_grow_with_operator_depth() {
  let _g = measuring();
  let mut rows = Vec::new();
  for d in DEPTHS {
    let m = measure(d);
    rows.push((d, m.live_at_deepest));
  }
  for (d, live) in &rows {
    assert_eq!(
      *live, RETAINED_EXACT,
      "depth {d}: {live} live lexer-state clones at the deepest frame, expected exactly \
       {RETAINED_EXACT}. Every live checkpoint holds one — cursor, span, `L::State`, three \
       offsets and an emitter mark apiece — so a count that tracks the depth means the driver is \
       holding one guard per operator cycle across the recursion again, and a count that is \
       merely higher means something is retained that the narrowing said was not. Rows: {rows:?}"
    );
  }
}

// ═══════════════════════════════════════════════════════════════════════════════
// Probe B — peak concurrent live states, and its independence from depth
// ═══════════════════════════════════════════════════════════════════════════════

/// Peak concurrent live lexer states over a whole parse: the exact figure, not a ceiling.
///
/// The same at every depth in [`DEPTHS`] and in both profiles: **5** — the three of
/// [`RETAINED_EXACT`], and the one operator probe that is live while the RHS parser is deciding,
/// which holds the states on either side of the token in front.
///
/// Asserting it at *every* depth is the shape claim the old `ceiling + slack` pair made in two
/// weaker steps. A driver retaining one checkpoint per frame moves this number with `d`; so does
/// a driver that holds one extra everywhere. Both now fail, and they fail at the depth where they
/// first appear rather than only at the ends of the sweep.
const PEAK_EXACT: isize = 5;

#[test]
fn peak_live_states_are_independent_of_operator_depth() {
  let _g = measuring();
  let mut rows = Vec::new();
  for d in DEPTHS {
    let m = measure(d);
    rows.push((d, m.peak));
  }
  for (d, peak) in &rows {
    assert_eq!(
      *peak,
      PEAK_EXACT,
      "depth {d}: peak {peak} concurrent live lexer states, expected exactly {PEAK_EXACT} — the \
       same figure at every depth from {} to {}. A peak that moves with `d` means the driver is \
       holding a guard per operator cycle across the recursion again; a peak that is flat but \
       higher means one more state is live throughout than the narrowing accounts for. Rows: \
       {rows:?}",
      DEPTHS[0],
      DEPTHS[DEPTHS.len() - 1]
    );
  }
}

// ═══════════════════════════════════════════════════════════════════════════════
// Probe C — the time half, green against both drivers.
// ═══════════════════════════════════════════════════════════════════════════════

/// The linear envelope on total state clones.
///
/// Six copies for an operator: each of its two tokens is scanned from a copy, and there are two
/// probes, the one that takes it and the one that finds nothing behind its right operand. A probe
/// opens a checkpoint, and that holds the state on either side of the token in front.
///
/// What the envelope keeps is the **slope**: a checkpoint that is taken once more in each cycle
/// breaks the line at `d = 32`.
fn clone_envelope(d: usize) -> usize {
  6 * d + 32
}

#[test]
fn total_state_clones_stay_inside_a_linear_envelope() {
  let _g = measuring();
  let mut rows = Vec::new();
  for d in DEPTHS {
    let m = measure(d);
    rows.push((d, m.clones));
  }
  for (d, clones) in &rows {
    assert!(
      *clones <= clone_envelope(*d),
      "depth {d}: {clones} total state clones, envelope {}. Checkpoint WORK must stay linear in \
       the number of operator probes — one save/settle pair per cycle plus one per expression. A \
       count above this line means a checkpoint is being re-taken rather than held, which trades \
       the space fix for time. Rows: {rows:?}",
      clone_envelope(*d)
    );
  }
}

// ═══════════════════════════════════════════════════════════════════════════════
// E10 / E11 — an unwind restores the whole expression
// ═══════════════════════════════════════════════════════════════════════════════

thread_local! {
  /// Armed once; the next `fold_infix` call panics and disarms itself so the unwind cannot meet a
  /// second panic.
  static FOLD_BOMB: Cell<bool> = const { Cell::new(false) };
}

fn panicking_fold_infix<'inp, Ctx: CountCx<'inp, RetErr>>(
  _i: &mut Ir<'inp, Ctx>,
  l: i64,
  r: i64,
  _op: Precedenced<PrattInfix<(), (), ()>, u8>,
) -> PResult<'inp, i64, Ctx> {
  if FOLD_BOMB.with(|c| c.replace(false)) {
    panic!("the armed fold panics");
  }
  Ok(l + r)
}

/// A panic through a fold leaves the input where the expression started, not where the innermost
/// live cycle started.
///
/// This is the E10/E11 compensation, and it is the one cell in this file that is **red before the
/// narrowing**. `Commit`'s "a panic is not a decision" was written for this loop, and the state it
/// names — the operator consumed, the right-hand side absent — is what a half-applied cycle
/// leaves. With a guard per cycle, an unwind rolled back to the outermost *live cycle's* begin
/// point, which is after the expression's own left-hand side: the surrounding grammar resumed
/// mid-expression, seeing `^` where it had handed over `1`. With one expression-scoped guard the
/// unwind restores the whole expression, so the very next token is the one the expression began
/// with.
///
/// Strictly broader, never narrower — which is the only way a narrowing of the *live* scope can
/// be sound.
#[test]
fn unwind_restores_the_whole_expression() {
  let _g = measuring();
  let probe = |inp: &mut Ir<'static, CountCtx<'static>>| -> Result<(bool, Option<(usize, usize)>), Failure<RetErr>> {
    FOLD_BOMB.with(|c| c.set(true));
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
      pratt(
        measured_lhs,
        measured_rhs,
        fold_prefix,
        panicking_fold_infix,
        fold_postfix,
      )
      .parse_input(inp)
    }));
    // The bomb must actually have gone off, or this cell proves nothing.
    assert!(caught.is_err(), "the fixture needs the fold to panic");
    let front = inp.next()?.map(|t| (t.span().start(), t.span().end()));
    Ok((caught.is_err(), front))
  };

  LHS_ENTRIES.store(0, Ordering::Relaxed);
  TARGET_LHS_ENTRY.store(0, Ordering::Relaxed);
  let (panicked, front): (bool, Option<(usize, usize)>) =
    over("1 ^ 1 ^ 1", probe).expect("the probe converts the outcome into a report");

  assert!(panicked);
  assert_eq!(
    front,
    Some((0, 1)),
    "after an unwind through a fold, the surrounding grammar must be handed back the token the \
     expression began with — offset 0. A per-cycle guard restores only to the innermost live \
     cycle's begin point and leaves the front at the first `^` (offset 2) or later, which is the \
     'operator consumed, right-hand side absent' state `Commit` documents"
  );
}

// ═══════════════════════════════════════════════════════════════════════════════
// Every probe exit still rolls back
// ═══════════════════════════════════════════════════════════════════════════════
//
// These three are keep-green. Each still holds a LIVE probe guard at the moment it decides — the
// narrowing's commit sits strictly behind all of them — so what the RHS parser consumed while
// deciding must come straight back to the surrounding grammar. The shape is
// `pratt_progress_guard.rs`'s `a_below_floor_report_that_consumed_nothing_still_ends_the_loop_cleanly`,
// generalised to the three exits and to a report that DID consume.

/// Consumes the `^` and then declares the expression over: the driver must hand the `^` back.
fn end_after_consuming_rhs<'inp, Ctx: CountCx<'inp, RetErr>>(
  inp: &mut Ir<'inp, Ctx>,
) -> PResult<'inp, PrattRHS<(), (), (), (), u8>, Ctx> {
  let _ = inp.next()?;
  Ok(PrattRHS::End)
}

/// Consumes the `^` and reports a postfix one level under a raised entry floor.
fn below_floor_after_consuming_rhs<'inp, Ctx: CountCx<'inp, RetErr>>(
  inp: &mut Ir<'inp, Ctx>,
) -> PResult<'inp, PrattRHS<(), (), (), (), u8>, Ctx> {
  let _ = inp.next()?;
  Ok(PrattRHS::Postfix(Precedenced::new((), CARET - 1)))
}

/// Reports the same **non-associative** `^` at every position, consuming it each time. The second
/// one in a row is the repeat the driver refuses.
fn neither_rhs<'inp, Ctx: CountCx<'inp, RetErr>>(
  inp: &mut Ir<'inp, Ctx>,
) -> PResult<'inp, PrattRHS<(), (), (), (), u8>, Ctx> {
  match inp.next()? {
    Some(tok) => match tok.into_data() {
      Tok::Caret => Ok(PrattRHS::Infix(Precedenced::new(
        PrattInfix::Neither(()),
        CARET,
      ))),
      _ => Ok(PrattRHS::End),
    },
    None => Ok(PrattRHS::End),
  }
}

/// Runs `rhs` over `src` at entry floor `floor` and reports what the surrounding grammar is handed
/// back afterwards.
macro_rules! handback_cell {
  ($name:ident, $rhs:expr, $floor:expr, $src:literal, $want:expr, $why:literal) => {
    #[test]
    fn $name() {
      let _g = measuring();
      let probe = |inp: &mut Ir<'static, CountCtx<'static>>| -> Result<(i64, Option<(usize, usize)>), Failure<RetErr>> {
        let v = pratt(measured_lhs, $rhs, fold_prefix, fold_infix, fold_postfix)
          .min_precedence($floor)
          .parse_input(inp)?;
        let front = inp.next()?.map(|t| (t.span().start(), t.span().end()));
        Ok((v, front))
      };
      LHS_ENTRIES.store(0, Ordering::Relaxed);
      TARGET_LHS_ENTRY.store(0, Ordering::Relaxed);
      let got: (i64, Option<(usize, usize)>) = over($src, probe)
        .expect("the probe converts the outcome into a report");
      assert_eq!(got, $want, $why);
    }
  };
}

/// The [`handback_cell!`] twin for the one probe exit that ends the **parse** rather than the
/// expression: the non-associative repeat, which restores the deciding read exactly as the other
/// four do and then returns `NonAssociativeChain`. The pratt parser's `Err` is caught inside the
/// probe so the same question can still be asked of it — *what is the surrounding grammar handed
/// back?* — which is the retention property these cells exist to pin, and which the repeat's
/// contract did not change.
macro_rules! handback_err_cell {
  ($name:ident, $rhs:expr, $floor:expr, $src:literal, $want:expr, $why:literal) => {
    #[test]
    fn $name() {
      let _g = measuring();
      let probe = |inp: &mut Ir<'static, CountCtx<'static>>| -> Result<Option<(usize, usize)>, Failure<RetErr>> {
        let outcome = pratt(measured_lhs, $rhs, fold_prefix, fold_infix, fold_postfix)
          .min_precedence($floor)
          .parse_input(inp);
        assert!(
          outcome.is_err(),
          "a second same-power non-associative operator must fail the parse"
        );
        Ok(inp.next()?.map(|t| (t.span().start(), t.span().end())))
      };
      LHS_ENTRIES.store(0, Ordering::Relaxed);
      TARGET_LHS_ENTRY.store(0, Ordering::Relaxed);
      let got: Option<(usize, usize)> = over($src, probe)
        .expect("the probe converts the outcome into a report");
      assert_eq!(got, $want, $why);
    }
  };
}

handback_cell!(
  a_consuming_end_report_is_rolled_back,
  end_after_consuming_rhs,
  0u8,
  "1 ^ 1",
  (1i64, Some((2usize, 3usize))),
  "PrattRHS::End restores whatever the decision consumed: the `^` at offset 2 must be sitting in \
   front of the surrounding grammar, not swallowed by the expression that declined it"
);

handback_cell!(
  a_floor_declined_report_is_rolled_back,
  below_floor_after_consuming_rhs,
  CARET,
  "1 ^ 1",
  (1i64, Some((2usize, 3usize))),
  "a report the floor declines is not this expression's operator: the deciding read is rolled \
   back and the `^` goes to the surrounding grammar"
);

handback_err_cell!(
  a_non_associative_repeat_is_rolled_back,
  neither_rhs,
  0u8,
  "1 ^ 1 ^ 1",
  Some((6usize, 7usize)),
  "the second non-associative operator at the same power is refused, and the read that reported \
   it is rolled back: the second `^` at offset 6 is sitting in front of the surrounding grammar. \
   A driver that committed its probe before this check would eat it. (What the returned \
   `NonAssociativeChain` NAMES is the restore target — the committed frontier at 5 — not this \
   token; see `pratt_limit.rs`, which is where that is measured.)"
);

// ═══════════════════════════════════════════════════════════════════════════════
// All five probe exits, with a session point the RHS parser abandoned
// ═══════════════════════════════════════════════════════════════════════════════
//
// The three cells above prove three of the probe exits *restore*. These five — the same three,
// plus both report-boundary stalls — prove that all five restore **the way the drop path does**:
// reconciling, not refusing. They are the red-before/green-after evidence for the third settle
// verb, and there is one per `rollback` call site the driver had.
//
// `parse_pratt_rhs` is grammar-author code holding a full `InputRef`, so it may open a
// [session point](tokora::InputRef::begin_point) and abandon it while deciding. That is legal:
// `begin_point`'s contract says an abandoned point keeps its progress and is released with the
// handle. What it also does is leave the point's base **pinned**, and a pin is what a *checked*
// restore refuses to cross — a release panic, in every allocator build, raised before anything is
// restored. So a probe exit spelled `Transaction::rollback` turns an ordinary handback into a
// panic, with the deciding read still consumed for any host that catches. Spelled
// `rollback_abandoning_points`, the point is abandoned and the restore proceeds, exactly as the
// expression guard's own rolling-back drop has always done for `Fault::Rewind`.
//
// Red baseline: all five panic at the pin against a narrowed driver whose five probe exits call
// `txn.rollback()` — not against the wide cycle guard this suite's other cells discriminate
// against. Green: the three handback cells assert the same handback their non-leaking twins do,
// byte for byte, and the two stall cells reach the contract violation they were written to report.

/// [`end_after_consuming_rhs`], having first opened a session point it never settles.
fn point_leaking_end_rhs<'inp, Ctx: CountCx<'inp, RetErr>>(
  inp: &mut Ir<'inp, Ctx>,
) -> PResult<'inp, PrattRHS<(), (), (), (), u8>, Ctx> {
  let _ = inp.begin_point();
  end_after_consuming_rhs(inp)
}

/// [`below_floor_after_consuming_rhs`], having first opened a session point it never settles.
fn point_leaking_below_floor_rhs<'inp, Ctx: CountCx<'inp, RetErr>>(
  inp: &mut Ir<'inp, Ctx>,
) -> PResult<'inp, PrattRHS<(), (), (), (), u8>, Ctx> {
  let _ = inp.begin_point();
  below_floor_after_consuming_rhs(inp)
}

/// [`neither_rhs`], having first opened a session point it never settles — on **every** call, so
/// the exits cross a point opened by an already-committed cycle as well as one opened by their
/// own.
fn point_leaking_neither_rhs<'inp, Ctx: CountCx<'inp, RetErr>>(
  inp: &mut Ir<'inp, Ctx>,
) -> PResult<'inp, PrattRHS<(), (), (), (), u8>, Ctx> {
  let _ = inp.begin_point();
  neither_rhs(inp)
}

handback_cell!(
  a_consuming_end_report_is_rolled_back_across_an_abandoned_point,
  point_leaking_end_rhs,
  0u8,
  "1 ^ 1",
  (1i64, Some((2usize, 3usize))),
  "an abandoned session point pins its base; the `PrattRHS::End` exit must reconcile it and \
   restore, handing the `^` at offset 2 to the surrounding grammar. Spelled with the checked \
   `Transaction::rollback` this exit panics at the pin instead, with nothing restored"
);

handback_cell!(
  a_floor_declined_report_is_rolled_back_across_an_abandoned_point,
  point_leaking_below_floor_rhs,
  CARET,
  "1 ^ 1",
  (1i64, Some((2usize, 3usize))),
  "the floor-decline exit must reconcile the abandoned point and restore, not refuse to cross it: \
   a report the floor declines is an ordinary handback, never a panic"
);

handback_err_cell!(
  a_non_associative_repeat_is_rolled_back_across_an_abandoned_point,
  point_leaking_neither_rhs,
  0u8,
  "1 ^ 1 ^ 1",
  Some((6usize, 7usize)),
  "the non-associative repeat exit must reconcile the abandoned points and restore. This one also \
   crosses a point opened by a cycle that has since COMMITTED its probe, so the reconciliation \
   has to abandon exactly the points younger than the exiting probe's base and leave the older \
   one alone"
);

/// Opens a session point it never settles, then reports an admitted `Postfix` having consumed
/// nothing — the postfix report-boundary stall, with a pin above the probe base.
fn point_leaking_stalled_postfix_rhs<'inp, Ctx: CountCx<'inp, RetErr>>(
  inp: &mut Ir<'inp, Ctx>,
) -> PResult<'inp, PrattRHS<(), (), (), (), u8>, Ctx> {
  let _ = inp.begin_point();
  Ok(PrattRHS::Postfix(Precedenced::new((), CARET)))
}

/// The infix twin of [`point_leaking_stalled_postfix_rhs`] — the other report-boundary stall, and
/// the other `rollback` call site in the `Infix` arm.
fn point_leaking_stalled_infix_rhs<'inp, Ctx: CountCx<'inp, RetErr>>(
  inp: &mut Ir<'inp, Ctx>,
) -> PResult<'inp, PrattRHS<(), (), (), (), u8>, Ctx> {
  let _ = inp.begin_point();
  Ok(PrattRHS::Infix(Precedenced::new(
    PrattInfix::Right(()),
    CARET,
  )))
}

/// The two report-boundary stalls, which roll their cycle back and *then* assert.
///
/// Both profiles discriminate, and on different observables. **Debug**: the exit must reach its
/// own `debug_assert` — the "consumed nothing" contract violation it exists to report — so a
/// settle that refused at the pin first fails the `expected` match. **Release**: there is no
/// assertion, so the exit must return the terminal error; a settle that refused unwinds out of
/// the parse instead and fails the test.
macro_rules! stalled_point_cell {
  ($name:ident, $rhs:expr, $why:literal) => {
    #[test]
    #[cfg_attr(debug_assertions, should_panic(expected = "operator and took nothing"))]
    fn $name() {
      let _g = measuring();
      LHS_ENTRIES.store(0, Ordering::Relaxed);
      TARGET_LHS_ENTRY.store(0, Ordering::Relaxed);
      let outcome: Result<i64, RetErr> = over(
        "1 ^ 1",
        |inp: &mut Ir<'static, CountCtx<'static>>| -> Result<i64, Failure<RetErr>> {
          pratt(measured_lhs, $rhs, fold_prefix, fold_infix, fold_postfix).parse_input(inp)
        },
      );
      assert!(outcome.is_err(), $why);
    }
  };
}

stalled_point_cell!(
  a_stalled_postfix_report_is_rolled_back_across_an_abandoned_point,
  point_leaking_stalled_postfix_rhs,
  "release: the postfix report-boundary stall is a terminal error, not a panic — the rollback \
   ahead of the assertion must reconcile the abandoned point rather than refuse at its pin"
);

stalled_point_cell!(
  a_stalled_infix_report_is_rolled_back_across_an_abandoned_point,
  point_leaking_stalled_infix_rhs,
  "release: the infix report-boundary stall is a terminal error, not a panic — the rollback ahead \
   of the assertion must reconcile the abandoned point rather than refuse at its pin"
);

// ═══════════════════════════════════════════════════════════════════════════════
// The expression-scoped settle: what it restores, and how it is settled
// ═══════════════════════════════════════════════════════════════════════════════
//
// The E9 cell above proves the foot-of-cycle refusal *reports*. These prove it **restores**, and
// that the guard's own settle survives the two things that can make a restore refuse or diverge:
// a live pin above the base, and a build with no panic fact to read.

/// The front-read half of [`front_after_settle`]: the token the surrounding grammar is handed.
fn front<'inp, Ctx: CountCx<'inp, RetErr>>(inp: &mut Ir<'inp, Ctx>) -> Option<(usize, usize)> {
  inp
    .next()
    .ok()
    .flatten()
    .map(|t| (t.span().start(), t.span().end()))
}

thread_local! {
  /// Calls to let through before the armed RHS parser panics; `None` once it has fired, so the
  /// unwind cannot meet a second panic.
  static RHS_BOMB: Cell<Option<usize>> = const { Cell::new(None) };
}

/// [`measured_rhs`], with a bomb on the *n*-th call.
fn panicking_measured_rhs<'inp, Ctx: CountCx<'inp, RetErr>>(
  inp: &mut Ir<'inp, Ctx>,
) -> PResult<'inp, PrattRHS<(), (), (), (), u8>, Ctx> {
  match RHS_BOMB.with(|c| c.get()) {
    Some(0) => {
      RHS_BOMB.with(|c| c.set(None));
      panic!("the armed RHS parser panics");
    }
    Some(n) => RHS_BOMB.with(|c| c.set(Some(n - 1))),
    None => {}
  }
  measured_rhs(inp)
}

/// A panic raised inside `parse_pratt_rhs` restores the whole expression too.
///
/// The companion to `unwind_restores_the_whole_expression`, and the site that cell could not
/// reach: a fold panics with **no** guard of its own live, while the RHS parser panics inside the
/// operator *probe* guard, nested in a cycle the driver already committed. The unwind therefore
/// crosses two guards, and the answer must still be the outer one's — the probe's own restore
/// only reaches the top of this cycle.
///
/// The bomb is armed for the **second** RHS call, so the first `^` has been accepted, its probe
/// committed and its recursion entered before anything panics. A per-cycle driver restores to the
/// outermost live cycle's base, which is after the expression's left-hand side.
#[test]
fn an_rhs_parser_panic_restores_the_whole_expression() {
  let _g = measuring();
  let probe = |inp: &mut Ir<'static, CountCtx<'static>>| -> Result<(bool, Option<(usize, usize)>), Failure<RetErr>> {
    RHS_BOMB.with(|c| c.set(Some(1)));
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
      pratt(
        measured_lhs,
        panicking_measured_rhs,
        fold_prefix,
        fold_infix,
        fold_postfix,
      )
      .parse_input(inp)
    }));
    assert!(caught.is_err(), "the fixture needs the RHS parser to panic");
    let front = inp.next()?.map(|t| (t.span().start(), t.span().end()));
    Ok((caught.is_err(), front))
  };

  LHS_ENTRIES.store(0, Ordering::Relaxed);
  TARGET_LHS_ENTRY.store(0, Ordering::Relaxed);
  let (panicked, front): (bool, Option<(usize, usize)>) =
    over("1 ^ 1 ^ 1", probe).expect("the probe converts the outcome into a report");

  assert!(panicked);
  assert_eq!(
    front,
    Some((0, 1)),
    "after an unwind through the RHS parser, the surrounding grammar must be handed back the \
     token the expression began with — offset 0. The probe guard alone restores only this \
     cycle's deciding read; the expression guard is what takes back the committed cycle in \
     front of it"
  );
}

// ═══════════════════════════════════════════════════════════════════════════════
// The emission log moves with the input — in both directions
// ═══════════════════════════════════════════════════════════════════════════════

/// One entry of [`CollectingEm`]'s unified log, tagged by the channel it arrived on.
///
/// Two channels, **one** log, because that is the shape the [`Emitter`] contract mandates and the
/// shape the contract on `Pratt` turns on: `Emitter::checkpoint` returns a single mark and
/// `Emitter::rewind` is required to restore *every* channel to it — diagnostics and the token
/// settles the CST channel is built from alike. An emitter that gave the two channels separate
/// marks would not be a compliant one, which is exactly why the driver cannot rewind one without
/// the other. The crate's own recording sink is this shape (a single event buffer, truncated to
/// the mark); this is that shape at fixture scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rec {
  /// A diagnostic, by its span start.
  Diag(usize),
  /// A committed token, by its span start — `Emitter::commit_token`, the auto-emission hook.
  Settle(usize),
}

thread_local! {
  /// Everything [`CollectingEm`] has recorded, in arrival order across both channels.
  ///
  /// Outside the emitter on purpose: the emitter is moved into the `ParserContext` and dies with
  /// the parse, and one half of the cell below reads the log *after* a debug assertion has
  /// unwound out of that parse.
  static LOG: RefCell<Vec<Rec>> = const { RefCell::new(Vec::new()) };
}

/// The diagnostic channel of the log, as span starts.
fn diags() -> Vec<usize> {
  LOG.with(|d| {
    d.borrow()
      .iter()
      .filter_map(|r| match r {
        Rec::Diag(at) => Some(*at),
        Rec::Settle(_) => None,
      })
      .collect()
  })
}

/// The token-settle channel of the log, as span starts — what a recording sink would have built
/// its tree from.
fn settles() -> Vec<usize> {
  LOG.with(|d| {
    d.borrow()
      .iter()
      .filter_map(|r| match r {
        Rec::Settle(at) => Some(*at),
        Rec::Diag(_) => None,
      })
      .collect()
  })
}

/// The crate's own collecting shape: the mark **is** the log length, and rewinding truncates to
/// it. Nothing clever — the point of the cell below is what the *driver* asks this emitter to do,
/// not what the emitter does with the request.
struct CollectingEm;

impl<'inp> Emitter<'inp, CountLexer<'inp>, RetErr> for CollectingEm {
  type Mark = usize;

  fn mark(&mut self) -> usize {
    LOG.with(|d| d.borrow().len())
  }

  fn rewind(&mut self, _: &usize, mark: usize) {
    LOG.with(|d| d.borrow_mut().truncate(mark));
  }

  fn error(&mut self, span: SimpleSpan, _: RetErr) -> Answer<RetErr> {
    LOG.with(|d| d.borrow_mut().push(Rec::Diag(span.start())));
    Ok(())
  }

  fn lexer_error(&mut self, span: SimpleSpan, _: ()) -> Answer<RetErr> {
    LOG.with(|d| d.borrow_mut().push(Rec::Diag(span.start())));
    Ok(())
  }

  fn problem<P: Problem<'inp, CountLexer<'inp>>>(&mut self, _: SimpleSpan, _: P) -> Answer<RetErr>
  where
    RetErr: From<P>,
  {
    Ok(())
  }

  fn token(&mut self, _: Kind, start: &usize, _: &usize) {
    LOG.with(|d| d.borrow_mut().push(Rec::Settle(*start)));
  }
}

thread_local! {
  /// Armed per parse: only the outermost left-hand side records, so the log below is a fact about
  /// the expression's own LHS and not about how many frames the chain has.
  static LHS_DIAG: Cell<bool> = const { Cell::new(false) };
}

/// [`measured_lhs`], plus one recoverable diagnostic from the outermost left-hand side — a real
/// complaint about the user's input, of the kind an LHS legitimately makes and the misbehaving
/// fold has nothing to do with.
fn diagnosing_lhs<'inp, Ctx: CountCx<'inp, RetErr>>(
  inp: &mut Ir<'inp, Ctx>,
) -> PResult<'inp, PrattLHS<i64, (), u8>, Ctx> {
  if LHS_DIAG.with(|c| c.replace(false)) {
    inp.emit(SimpleSpan::new(0, 1), RetErr)?;
  }
  measured_lhs(inp)
}

type Collecting<'inp> = ParserContext<'inp, CountLexer<'inp>, RetErr, CollectingEm>;

/// The marker span start of the diagnostic the erasing half emits **before** entering the pratt
/// parser.
///
/// Deliberately not a position in this source: the contract's dividing line is *temporal* —
/// emitted before the parser was entered, or after — and a marker that cannot be confused with the
/// left-hand side's own diagnostic at offset 0 is what makes the two sides of that line separable
/// in one log.
const PRE_EXPR_DIAG: usize = 100;

/// Emits [`PRE_EXPR_DIAG`] through the input's emitter, before the pratt parser is entered.
///
/// A named helper rather than an inline call for the same reason [`diagnosing_lhs`] is one: the
/// `Ctx::Emitter` bound is what makes `emit_error` resolve to the one impl.
fn emit_pre_expression_diag<'inp, Ctx: CountCx<'inp, RetErr>>(
  inp: &mut Ir<'inp, Ctx>,
) -> PResult<'inp, (), Ctx> {
  inp.emit(SimpleSpan::new(PRE_EXPR_DIAG, PRE_EXPR_DIAG + 1), RetErr)
}

// ═══════════════════════════════════════════════════════════════════════════════
// …and it takes them on TWO exits, in EVERY build — the third rollback that must not exist
// ═══════════════════════════════════════════════════════════════════════════════
//
// The cell above pins what an expression-scoped restore takes. These three pin how many exits
// take it, which is the other half of the same sentence: "on the two exits that restore the whole
// expression, and on those two only".
//
// WHAT WOULD BREAK IT. The expression guard is `Rollback` policy and is undecided for the whole of
// the driver's own `parse`, so ANY panic raised in there — including one the driver raises itself —
// is an expression-scoped restore. Three exits report a "consume what you report" violation and
// each of them has a `debug_assert` attached: the prefix stall, and the report-boundary stall in
// the `Postfix` and `Infix` arms. Raise those assertions where the violation is detected and a
// debug build unwinds through the undecided guard and erases the whole expression, on the exact
// inputs where a release build keeps it and returns the terminal error — a third whole-expression
// rollback, in one profile only, undocumented because it is invisible from the release side.
//
// The same is true of the terminal error itself, one step quieter and in BOTH profiles: building it
// clones an `L::Offset` and runs the grammar's `From`, and a panicking `Offset::clone` is caller
// code this repository treats as reachable. So the driver carries the offsets and the channel out
// in its `Fault` — data only, no error — and the wrapper commits, then asserts, then builds. These
// cells cannot reach the clone edge (no fixture can make a `usize` clone panic), so what they pin
// is the settle each posture takes; the construction ordering is pinned by `Fault` carrying no `E`
// and `parse` carrying no `From<UnexpectedEo…>` bound, which is a compile-time fact.
//
// WHAT THESE CELLS ASSERT. The observables the contract is written in — the emission log and the
// token the surrounding grammar is handed next — with the SAME expected values on both sides of
// the profile split. The split is confined to how the violation arrives (a panic in debug, the
// terminal error in release) and each side is required to arrive that way, so neither can pass
// vacuously. Red against the assertion moved back inside `parse`: the debug run reports the log as
// `[Diag(PRE_EXPR_DIAG)]` — the left-hand side's own diagnostic and its token settle erased — while
// the release run reports all three entries, which is precisely the divergence.

/// Reports a `Prefix` having consumed nothing — the LHS report-boundary stall — after emitting one
/// diagnostic of its own.
///
/// The diagnostic is what makes the cell discriminate at all. The stall's own precondition is that
/// committed consumption did not advance, so the input position is the same whether the expression
/// is kept or rolled back; the emission log is not.
fn diagnosing_stalled_prefix_lhs<'inp, Ctx: CountCx<'inp, RetErr>>(
  inp: &mut Ir<'inp, Ctx>,
) -> PResult<'inp, PrattLHS<i64, (), u8>, Ctx> {
  if LHS_DIAG.with(|c| c.replace(false)) {
    inp.emit(SimpleSpan::new(0, 1), RetErr)?;
  }
  Ok(PrattLHS::Prefix(Precedenced::new((), CARET)))
}

/// Reports an admitted `Postfix` having consumed nothing — the report-boundary stall in the
/// `Postfix` arm. No session point: [`point_leaking_stalled_postfix_rhs`] is the settle-verb
/// fixture, this one is the profile-divergence fixture.
fn stalled_postfix_rhs<'inp, Ctx: CountCx<'inp, RetErr>>(
  _inp: &mut Ir<'inp, Ctx>,
) -> PResult<'inp, PrattRHS<(), (), (), (), u8>, Ctx> {
  Ok(PrattRHS::Postfix(Precedenced::new((), CARET)))
}

/// The `Infix` twin of [`stalled_postfix_rhs`] — the other report-boundary stall, and the other
/// site the assertion had to be lifted out of.
fn stalled_infix_rhs<'inp, Ctx: CountCx<'inp, RetErr>>(
  _inp: &mut Ir<'inp, Ctx>,
) -> PResult<'inp, PrattRHS<(), (), (), (), u8>, Ctx> {
  Ok(PrattRHS::Infix(Precedenced::new(
    PrattInfix::Right(()),
    CARET,
  )))
}

/// Drives `body` onto a report-boundary stall and reports the emission log and where the input
/// stands, having first required the violation to arrive the way the profile says it should.
///
/// The sibling of [`settle`], and deliberately stricter in the one place it matters. `settle`
/// *tolerates* a debug panic because the exits it serves restore either way; here the panic is the
/// thing under test, so a debug build that does not panic has lost the assertion entirely and the
/// cell would then pin nothing about where it fires. A release build that panics has had a settle
/// refuse instead of restore, which is the failure mode the sibling names.
///
/// A stop stays, so there is no front token to read behind it.
fn stall_outcome<'inp, Ctx: CountCx<'inp, RetErr>, F>(
  inp: &mut Ir<'inp, Ctx>,
  body: F,
) -> (Vec<Rec>, usize)
where
  F: FnOnce(&mut Ir<'inp, Ctx>) -> Result<i64, Failure<RetErr>>,
{
  LHS_ENTRIES.store(0, Ordering::Relaxed);
  TARGET_LHS_ENTRY.store(0, Ordering::Relaxed);
  let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| body(inp)));
  // Matched against the profile rather than asserted about it: `cfg!` is a constant, and an
  // `assert!` over one is a lint. The four arms are the whole truth table, and only two of them
  // are the contract.
  match (&outcome, cfg!(debug_assertions)) {
    // Debug: the driver's own "consumed nothing" assertion, raised in the wrapper once the
    // expression guard has committed.
    (Err(_), true) => {}
    // Release: no assertion exists, so the violation must arrive as the terminal error.
    (Ok(r), false) => assert!(
      r.is_err(),
      "release: a report-boundary stall is the terminal error, never a truncated `Ok` — got {r:?}"
    ),
    (Ok(r), true) => panic!(
      "a debug build must reach the driver's own 'consumed nothing' assertion — got {r:?}. \
       Without it this cell measures the release path twice and pins nothing about where that \
       assertion fires"
    ),
    (Err(_), false) => panic!(
      "a release build has no assertion to raise on this exit, so an unwind out of it means a \
       settle refused rather than restored"
    ),
  }
  let log = LOG.with(|d| d.borrow().clone());
  (log, inp.offset())
}

/// One report-boundary stall, measured on both channels of the log and on the handback, with the
/// expectations outside the profile split.
macro_rules! stall_keeps_the_expression_cell {
  ($name:ident, $lhs:expr, $rhs:expr, $log:expr, $front:expr, $why:literal) => {
    #[test]
    fn $name() {
      let _g = measuring();
      LOG.with(|d| d.borrow_mut().clear());
      LHS_DIAG.with(|c| c.set(true));
      let mut input = Ir::<'static, Collecting<'static>>::new("1 ^ 1", CollectingEm);
      let (log, front) =
        (|inp: &mut Ir<'static, Collecting<'static>>| -> Result<_, Failure<RetErr>> {
          // The surrounding grammar's own complaint, emitted before the parser is entered: the
          // bound that separates "kept the expression" from "cleared the log".
          emit_pre_expression_diag(inp).expect("the collecting emitter accepts");
          Ok(stall_outcome(inp, |inp| {
            pratt($lhs, $rhs, fold_prefix, fold_infix, fold_postfix).parse_input(inp)
          }))
        })(&mut input)
        .expect("the probe converts the outcome into a report");

      assert_eq!(log, $log, "{}. Got {:?}", $why, log);
      assert_eq!(
        front, $front,
        "{}. The handback must be the committed one in both profiles too — got {:?}",
        $why, front
      );
    }
  };
}

stall_keeps_the_expression_cell!(
  a_stalled_prefix_report_keeps_the_expression_in_both_profiles,
  diagnosing_stalled_prefix_lhs,
  measured_rhs,
  vec![Rec::Diag(PRE_EXPR_DIAG), Rec::Diag(0)],
  0,
  "the prefix stall precedes the recursion, the fold and the wrap, and by its own precondition \
   consumed nothing — so it restores nothing and the driver has no business erasing what the LHS \
   parser emitted on its way to the violation. A `debug_assert` raised at the detection site \
   erases exactly that diagnostic, in debug only"
);

stall_keeps_the_expression_cell!(
  a_stalled_postfix_report_keeps_the_expression_in_both_profiles,
  diagnosing_lhs,
  stalled_postfix_rhs,
  vec![Rec::Diag(PRE_EXPR_DIAG), Rec::Diag(0), Rec::Settle(0)],
  1,
  "the postfix report-boundary stall rolls back THE CYCLE — the deciding read, nothing else — so \
   the expression's left-hand side, its diagnostic and its token settle all survive, and the `^` \
   the stalled report declined to consume is handed on. A `debug_assert` raised before the return \
   unwinds through the expression guard instead and takes all three, in debug only"
);

stall_keeps_the_expression_cell!(
  a_stalled_infix_report_keeps_the_expression_in_both_profiles,
  diagnosing_lhs,
  stalled_infix_rhs,
  vec![Rec::Diag(PRE_EXPR_DIAG), Rec::Diag(0), Rec::Settle(0)],
  1,
  "the infix report-boundary stall is the same exit one arm over, and the same assertion had to \
   be lifted out of it: cycle-scoped restore, expression kept, `^` handed on, in both profiles"
);

// ═══════════════════════════════════════════════════════════════════════════════
// The cell that is missing, and why — the crossing rewind
// ═══════════════════════════════════════════════════════════════════════════════
//
// `the_crossing_rewind_this_suite_could_not_reach`. There is no `#[test]` under this heading, and
// that is deliberate: a fabricated assertion here would be worse than the gap.
//
// WHAT WOULD BE PINNED. A transaction guard pins its begin point, and the pin check is
// release-active in every allocator build: a checked restore to a target below a live pin panics
// at the restore that caused it. The old cycle guard pinned the cycle base across classify, the
// recursion, the fold and the CST wrap, so a hook that rewound to a target between the expression
// base and the cycle base was refused loudly. The narrowing commits the probe before that window
// opens, so within it that rewind now succeeds silently — the one dimension in which the change is
// *narrower* rather than wider, written up on the `Pratt` type doc. A cell pinning the new
// behaviour, and a second cell pinning the conditional `EventMark`-era backstop under
// `with_cst_kinds` plus a recording sink, both belong here.
//
// WHY NEITHER IS WRITTEN. A crossing rewind cannot be expressed from outside the crate, before the
// change or after it. Every primitive that moves committed consumption backwards is one of two
// shapes:
//
//   * lexically scoped to the call that opened it — `begin`, `begin_with`, `attempt`,
//     `try_attempt`, `begin_stacked` and its savepoints. The furthest back any of these reaches is
//     the entry of the hook that opened it, and every pratt hook's entry is at or above the
//     current cycle's base. So none of them can cross.
//   * named by a token branded with the input handle's `'closure` lifetime — `SessionPointId` for
//     `begin_point`/`rollback_point`, `Checkpoint` for `save`/`restore` under `unstable-raw`. The
//     brand is *invariant* (a `PhantomData<fn(&'closure ()) -> &'closure ()>`), and every pratt
//     hook reaches the driver through `ParseInput`, whose method takes
//     `&mut InputRef<'inp, '_, …>` — an elided lifetime in `FnMut(…)` sugar, i.e. **higher-ranked**.
//     So a hook is instantiated at every `'closure`, and no value it can hold across calls may
//     mention one.
//
// Both were checked against the compiler rather than reasoned about. A `'static` thread-local
// holding a `SessionPointId` fails with `E0521: borrowed data escapes outside of function …
// argument requires that `'inp` must outlive `'static``. Closures sharing a
// `Cell<Option<SessionPointId<'c>>>` for a named `'c` — the shape that would otherwise work —
// compile individually and then fail at the call site with `E0599: no method named `parse_input`
// found for struct `Pratt<…>``, because a closure fixed at one `'c` does not satisfy the
// higher-ranked bound.
//
// CONSEQUENCE. The pin narrowing is real as a code-shape fact and is documented as one, but this
// suite cannot demonstrate it, and by the same argument neither can any downstream grammar trigger
// it. If the input layer ever grows a rewind verb that is neither lexically scoped nor branded —
// or if the pratt hooks stop being higher-ranked over `'closure` — the two cells described above
// become writable and should be written in the same commit.

// ═══════════════════════════════════════════════════════════════════════════════
// A fold that goes back behind its operator
// ═══════════════════════════════════════════════════════════════════════════════
//
// The fold restores a checkpoint that the left-hand side left behind it. The expression is refused
// as stuck, and the whole of it goes back, with what it told. In a debug build the refusal is a
// panic too, once the expression is back.

#[cfg(feature = "unstable-raw")]
mod rewinds {
  use std::{
    cell::RefCell,
    panic::{AssertUnwindSafe, catch_unwind},
  };

  use tokora::next::Checkpoint;

  use super::*;

  thread_local! {
    static MARK: RefCell<Option<Checkpoint<'static, Collecting<'static>>>> =
      const { RefCell::new(None) };
  }

  /// The left-hand side, and a checkpoint behind the first one.
  fn marking_lhs(
    inp: &mut Ir<'static, Collecting<'static>>,
  ) -> PResult<'static, PrattLHS<i64, (), u8>, Collecting<'static>> {
    let out = diagnosing_lhs(inp)?;
    MARK.with(|mark| {
      let mut mark = mark.borrow_mut();
      if mark.is_none() {
        *mark = Some(inp.save());
      }
    });
    Ok(out)
  }

  fn rewinding_fold_infix<const POINT: bool>(
    inp: &mut Ir<'static, Collecting<'static>>,
    l: i64,
    r: i64,
    _op: Precedenced<PrattInfix<(), (), ()>, u8>,
  ) -> PResult<'static, i64, Collecting<'static>> {
    if let Some(mark) = MARK.with(|mark| mark.borrow_mut().take()) {
      inp.restore(mark);
      if POINT {
        // Opened and never settled.
        let _ = inp.begin_point();
      }
    }
    Ok(l + r)
  }

  /// What came of the expression: stopped as stuck, or, in a debug build, the panic that says so.
  fn refused<const POINT: bool>(inp: &mut Ir<'static, Collecting<'static>>) -> bool {
    let outcome = catch_unwind(AssertUnwindSafe(|| {
      pratt(
        marking_lhs,
        measured_rhs,
        fold_prefix,
        rewinding_fold_infix::<POINT>,
        fold_postfix,
      )
      .parse_input(inp)
    }));
    match outcome {
      Ok(out) => matches!(out, Err(Failure::Halt(Halt::Stuck { .. }))),
      Err(panic) => {
        cfg!(debug_assertions)
          && panic
            .downcast_ref::<String>()
            .is_some_and(|said| said.contains("went back behind the operator"))
      }
    }
  }

  fn fresh(diagnose: bool) -> Ir<'static, Collecting<'static>> {
    MARK.with(|mark| *mark.borrow_mut() = None);
    LOG.with(|log| log.borrow_mut().clear());
    LHS_DIAG.with(|flag| flag.set(diagnose));
    LHS_ENTRIES.store(0, Ordering::Relaxed);
    TARGET_LHS_ENTRY.store(0, Ordering::Relaxed);
    #[allow(clippy::default_constructed_unit_structs)]
    let first = CountedState::default();
    Ir::<'static, Collecting<'static>>::with("1 ^ 1 @", first, CollectingEm, Limits::DEFAULT)
  }

  #[test]
  fn a_fold_that_rewound_behind_the_operator_is_refused() {
    let _g = measuring();
    let mut inp = fresh(false);
    assert!(refused::<false>(&mut inp));
  }

  /// An expression that a stop ends is not put back: the input stays where the fold left it.
  #[test]
  fn a_refusal_leaves_the_input_where_the_fold_put_it() {
    let _g = measuring();
    let mut inp = fresh(false);
    assert!(refused::<false>(&mut inp));
    inp.lift_stop();
    assert_eq!(front(&mut inp), Some((2, 3)));
  }

  #[test]
  fn a_session_point_abandoned_in_a_fold_does_not_change_where_a_refusal_leaves_the_input() {
    let _g = measuring();
    let mut inp = fresh(false);
    assert!(refused::<true>(&mut inp));
    inp.lift_stop();
    assert_eq!(front(&mut inp), Some((2, 3)));
  }

  /// What was told before a stop stays; what the fold's own restore took back does not come again.
  #[test]
  fn an_expression_that_is_refused_keeps_what_was_told_before_the_stop() {
    let _g = measuring();

    // An expression that is kept keeps what it told.
    let mut inp = fresh(true);
    let out = pratt(
      diagnosing_lhs,
      measured_rhs,
      fold_prefix,
      fold_infix,
      fold_postfix,
    )
    .parse_input(&mut inp);
    assert!(matches!(out, Ok(2)));
    assert_eq!(diags(), [0]);
    assert_eq!(settles(), [0, 2, 4]);

    // A refused one keeps what was told in front of the place that the fold went back to.
    let mut inp = fresh(true);
    emit_pre_expression_diag(&mut inp).expect("the collecting emitter goes on");
    assert!(refused::<false>(&mut inp));
    assert_eq!(diags(), [PRE_EXPR_DIAG, 0]);
    assert_eq!(settles(), [0]);
    inp.lift_stop();
    assert_eq!(front(&mut inp), Some((2, 3)));
  }
}
