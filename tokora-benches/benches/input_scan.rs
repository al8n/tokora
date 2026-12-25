//! Scanner drain benchmarks for the `Input` hot paths.
//!
//! These exercise the real per-operation scanner protocol over a synthetic source large enough
//! (~128 KiB) to dominate the fixed per-parse setup cost, so a full drain resolves ~1-2% deltas.
//!
//! Benches:
//!   * `next_drain` — `while let Some = next()` to EOF. THE hot path.
//!   * `skip_trivia_next` — alternating `skip_while(trivia)` + `next()`.
//!   * `try_expect_hits` — `try_expect` with an always-matching predicate (commit path).
//!   * `try_expect_misses` — `try_expect` with a never-matching predicate (put-back path),
//!     interleaved with `next()` to advance.
//!   * `peek1_then_next` — `peek` + `next`.
//!
//! The source contains only well-formed idents/ints/puncts/whitespace, so the emitter is never
//! invoked — the measurement is pure lex/keep/commit.
//!
//! A further group lives below: `input/dispatch` (peek vs fused dispatch, over a light and a heavy
//! lexer state).

/// The wall-clock regression gate's measurement window, shared by all five bench binaries.
/// A no-op unless `ci/wallclock/run.sh` set its environment; see the module for what it
/// overrides and why it is not the criterion command line.
mod support;

use core::{fmt::Write as _, time::Duration};
use std::hint::black_box;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};

use tokora::{
  SimpleSpan, Token,
  error::{UnexpectedEnd, UnexpectedToken},
  logos::{self, Logos},
  next::{
    FatalContext, Input, PResult, ParseInput, Parser,
    combinator::any,
    lexer::logos::LogosLexer,
    parse::{ParseChoice, ParseTokenChoice},
  },
  span::Spanned,
  state::State,
};

// ── Fixture: a small ident/int/punct/whitespace-trivia token enum ─────────────

#[derive(Debug, Clone, PartialEq, Logos)]
#[logos(crate = logos)]
enum BenchTok {
  /// Whitespace trivia — kept as a token (not `skip`ped) so `skip_while`
  /// and the trivia-skipping paths have something to consume.
  #[regex(r"[ \t\r\n]+")]
  Ws,
  #[regex(r"[A-Za-z_][A-Za-z0-9_]*")]
  Ident,
  #[regex(r"[0-9]+")]
  Int,
  #[token("+")]
  #[token("-")]
  #[token("*")]
  #[token("/")]
  #[token("=")]
  #[token(",")]
  #[token(";")]
  Punct,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum BenchKind {
  Ws,
  Ident,
  Int,
  Punct,
}

impl core::fmt::Display for BenchKind {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    let s = match self {
      BenchKind::Ws => "whitespace",
      BenchKind::Ident => "identifier",
      BenchKind::Int => "integer",
      BenchKind::Punct => "punctuation",
    };
    f.write_str(s)
  }
}

impl core::fmt::Display for BenchTok {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    core::fmt::Display::fmt(&self.kind(), f)
  }
}

impl Token<'_> for BenchTok {
  type Kind = BenchKind;
  type Error = ();

  const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;

  fn kind(&self) -> BenchKind {
    match self {
      BenchTok::Ws => BenchKind::Ws,
      BenchTok::Ident => BenchKind::Ident,
      BenchTok::Int => BenchKind::Int,
      BenchTok::Punct => BenchKind::Punct,
    }
  }

  fn is_trivia(&self) -> bool {
    matches!(self, BenchTok::Ws)
  }
}

type BenchLexer<'a> = LogosLexer<'a, BenchTok>;

// A trivial emitter error. The benches never emit (well-formed source); the `From`s only say what
// the grammar can meet.
#[derive(Debug, Default, Clone)]
struct BenchError;

impl From<()> for BenchError {
  fn from(_: ()) -> Self {
    BenchError
  }
}

impl<'a, T, K: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, K, S, Lang>> for BenchError {
  fn from(_: UnexpectedToken<'a, T, K, S, Lang>) -> Self {
    BenchError
  }
}

impl<H, O, Lang: ?Sized, Set: Clone + 'static> From<UnexpectedEnd<H, O, Lang, Set>> for BenchError {
  fn from(_: UnexpectedEnd<H, O, Lang, Set>) -> Self {
    BenchError
  }
}

type Cx<'a, L> = FatalContext<'a, L, BenchError>;
type Scan<'a> = Input<'a, Cx<'a, BenchLexer<'a>>>;
type Scanned<'a, T> = PResult<'a, T, Cx<'a, BenchLexer<'a>>>;

// ── Drivers ───────────────────────────────────────────────────────────────────

/// Drain every token with `next` — the per-token scanner hot path.
fn next_drain<'a>(inp: &mut Scan<'a>) -> Scanned<'a, usize> {
  let mut n = 0usize;
  while let Some(tok) = inp.next()? {
    black_box(&tok);
    n += 1;
  }
  Ok(n)
}

/// Alternate trivia skipping and consumption.
fn skip_trivia_next<'a>(inp: &mut Scan<'a>) -> Scanned<'a, usize> {
  let mut n = 0usize;
  loop {
    inp.skip_while(|t| t.data.is_trivia())?;
    match inp.next()? {
      Some(tok) => {
        black_box(&tok);
        n += 1;
      }
      None => break,
    }
  }
  Ok(n)
}

/// Always-true predicate: every call commits one token.
fn try_expect_hits<'a>(inp: &mut Scan<'a>) -> Scanned<'a, usize> {
  let mut n = 0usize;
  while let Some(tok) = inp.try_expect(|_t| true)? {
    black_box(&tok);
    n += 1;
  }
  Ok(n)
}

/// Always-false predicate: every call leaves the token where it is (then `next` advances).
fn try_expect_misses<'a>(inp: &mut Scan<'a>) -> Scanned<'a, usize> {
  let mut n = 0usize;
  loop {
    let put_back = inp.try_expect(|_t| false)?;
    debug_assert!(put_back.is_none());
    black_box(&put_back);
    match inp.next()? {
      Some(tok) => {
        black_box(&tok);
        n += 1;
      }
      None => break,
    }
  }
  Ok(n)
}

/// Peek one token, then consume it.
fn peek1_then_next<'a>(inp: &mut Scan<'a>) -> Scanned<'a, usize> {
  let mut n = 0usize;
  loop {
    let got = inp.peek()?.is_some();
    black_box(got);
    match inp.next()? {
      Some(tok) => {
        black_box(&tok);
        n += 1;
      }
      None => break,
    }
  }
  Ok(n)
}

// ── Synthetic source ──────────────────────────────────────────────────────────

/// ~128 KiB of well-formed `ident = int + ident ;` lines. Large enough that the
/// per-token scanner work dominates the fixed per-parse setup.
fn synthetic_source() -> String {
  const TARGET: usize = 128 * 1024;
  let mut s = String::with_capacity(TARGET + 64);
  let mut i = 0u32;
  while s.len() < TARGET {
    let a = i;
    let m = i.wrapping_mul(2654435761) % 100_000;
    let b = i % 4093;
    let _ = writeln!(s, "var{a} = {m} + val{b} ;");
    i = i.wrapping_add(1);
  }
  s
}

// ── Harness ───────────────────────────────────────────────────────────────────

/// One row: a whole parse of `$src` by `$driver`.
macro_rules! bench_driver {
  ($group:ident, $src:ident, $name:literal, $driver:ident) => {
    $group.bench_function($name, |b| {
      b.iter(|| {
        let n = Parser::new($driver)
          .parse_str(black_box($src.as_str()))
          .unwrap();
        black_box(n)
      })
    });
  };
}

fn bench(c: &mut Criterion) {
  let src = synthetic_source();

  let mut group = c.benchmark_group("input/scan");
  group.throughput(Throughput::Bytes(src.len() as u64));
  group.measurement_time(Duration::from_secs(3));
  group.warm_up_time(Duration::from_secs(1));
  support::gate_overrides(&mut group);

  bench_driver!(group, src, "next_drain", next_drain);
  bench_driver!(group, src, "skip_trivia_next", skip_trivia_next);
  bench_driver!(group, src, "try_expect_hits", try_expect_hits);
  bench_driver!(group, src, "try_expect_misses", try_expect_misses);
  bench_driver!(group, src, "peek1_then_next", peek1_then_next);

  group.finish();
}

// ── Kind-dispatch benchmarks (group `input/dispatch`) ─────────────────────────
//
// Each driver drains the same ~128 KiB source, classifying every head token against one 8-kind
// table and consuming it. The pairs isolate the dispatch shape:
//
//   * peek_combinator  — `dispatch_on_kind` (looks at the head, leaves it, the branch consumes it)
//   * peek_inputref    — the same shape hand-written: `peek` + position in the table + `next`
//   * fused_inputref   — the fused primitive: one `try_expect_map` whose predicate is the table
//   * fused_combinator — `fused_dispatch_on_kind` (the combinator over the fused primitive)
//
// The `*_heavy` variants run the identical drivers over a lexer whose `L::State` carries a 256-byte
// scratch array, so what each scan and each kept token costs in state shows. The names keep
// `inputref`, so that the figures compare.

#[derive(Debug, Clone, PartialEq, Logos)]
#[logos(crate = logos)]
enum DispTok {
  #[regex(r"[ \t\r\n]+")]
  Ws,
  #[regex(r"[A-Za-z_][A-Za-z0-9_]*")]
  Ident,
  #[regex(r"[0-9]+")]
  Int,
  #[token("+")]
  Plus,
  #[token("*")]
  Star,
  #[token("=")]
  Eq,
  #[token(",")]
  Comma,
  #[token(";")]
  Semi,
}

/// A deliberately large `State`.
#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
struct HeavyState {
  scratch: [u64; 32],
}

impl State for HeavyState {
  type Error = ();

  fn check(&self) -> Result<(), ()> {
    Ok(())
  }
}

#[derive(Debug, Clone, PartialEq, Logos)]
#[logos(crate = logos, extras = HeavyState)]
enum DispTokHeavy {
  #[regex(r"[ \t\r\n]+")]
  Ws,
  #[regex(r"[A-Za-z_][A-Za-z0-9_]*")]
  Ident,
  #[regex(r"[0-9]+")]
  Int,
  #[token("+")]
  Plus,
  #[token("*")]
  Star,
  #[token("=")]
  Eq,
  #[token(",")]
  Comma,
  #[token(";")]
  Semi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum DispKind {
  Ws,
  Ident,
  Int,
  Plus,
  Star,
  Eq,
  Comma,
  Semi,
}

impl core::fmt::Display for DispKind {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    let s = match self {
      DispKind::Ws => "whitespace",
      DispKind::Ident => "identifier",
      DispKind::Int => "integer",
      DispKind::Plus => "'+'",
      DispKind::Star => "'*'",
      DispKind::Eq => "'='",
      DispKind::Comma => "','",
      DispKind::Semi => "';'",
    };
    f.write_str(s)
  }
}

const DISP_TABLE: &[DispKind; 8] = &[
  DispKind::Ws,
  DispKind::Ident,
  DispKind::Int,
  DispKind::Plus,
  DispKind::Star,
  DispKind::Eq,
  DispKind::Comma,
  DispKind::Semi,
];

macro_rules! disp_token_impl {
  ($tok:ident) => {
    impl core::fmt::Display for $tok {
      fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Display::fmt(&self.kind(), f)
      }
    }

    impl Token<'_> for $tok {
      type Kind = DispKind;
      type Error = ();

      const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;

      fn kind(&self) -> DispKind {
        match self {
          $tok::Ws => DispKind::Ws,
          $tok::Ident => DispKind::Ident,
          $tok::Int => DispKind::Int,
          $tok::Plus => DispKind::Plus,
          $tok::Star => DispKind::Star,
          $tok::Eq => DispKind::Eq,
          $tok::Comma => DispKind::Comma,
          $tok::Semi => DispKind::Semi,
        }
      }

      fn is_trivia(&self) -> bool {
        matches!(self, $tok::Ws)
      }
    }
  };
}

disp_token_impl!(DispTok);
disp_token_impl!(DispTokHeavy);

type DispLexer<'a> = LogosLexer<'a, DispTok>;
type HeavyLexer<'a> = LogosLexer<'a, DispTokHeavy>;

macro_rules! dispatch_drivers {
  ($lexer:ident, $tok:ident, $arm:ident, $peekc:ident, $peekr:ident, $fused:ident, $fusedc:ident) => {
    /// Shared branch body of the fused combinator: consume the head by value.
    fn $arm<'a>(
      head: Spanned<$tok, SimpleSpan>,
      _inp: &mut Input<'a, Cx<'a, $lexer<'a>>>,
    ) -> PResult<'a, (), Cx<'a, $lexer<'a>>> {
      black_box(&head);
      Ok(())
    }

    fn $peekc<'a>(
      inp: &mut Input<'a, Cx<'a, $lexer<'a>>>,
    ) -> PResult<'a, usize, Cx<'a, $lexer<'a>>> {
      let mut n = 0usize;
      let mut parser =
        (any(), any(), any(), any(), any(), any(), any(), any()).dispatch_on_kind(DISP_TABLE);
      loop {
        match parser.parse_input(inp) {
          Ok(tok) => {
            black_box(&tok);
            n += 1;
          }
          Err(_) => break,
        }
      }
      Ok(n)
    }

    fn $peekr<'a>(
      inp: &mut Input<'a, Cx<'a, $lexer<'a>>>,
    ) -> PResult<'a, usize, Cx<'a, $lexer<'a>>> {
      let mut n = 0usize;
      while let Some(kind) = inp.peek()? {
        black_box(DISP_TABLE.iter().position(|c| *c == kind));
        let tok = inp.next()?;
        black_box(&tok);
        n += 1;
      }
      Ok(n)
    }

    fn $fused<'a>(
      inp: &mut Input<'a, Cx<'a, $lexer<'a>>>,
    ) -> PResult<'a, usize, Cx<'a, $lexer<'a>>> {
      let mut n = 0usize;
      while let Some((idx, tok)) =
        inp.try_expect_map(|t| DISP_TABLE.iter().position(|c| *c == t.data.kind()))?
      {
        black_box((idx, &tok));
        n += 1;
      }
      Ok(n)
    }

    fn $fusedc<'a>(
      inp: &mut Input<'a, Cx<'a, $lexer<'a>>>,
    ) -> PResult<'a, usize, Cx<'a, $lexer<'a>>> {
      let mut n = 0usize;
      let mut parser =
        ($arm, $arm, $arm, $arm, $arm, $arm, $arm, $arm).fused_dispatch_on_kind(DISP_TABLE);
      loop {
        match parser.parse_input(inp) {
          Ok(out) => {
            black_box(&out);
            n += 1;
          }
          Err(_) => break,
        }
      }
      Ok(n)
    }
  };
}

dispatch_drivers!(
  DispLexer,
  DispTok,
  dispatch_head_arm,
  dispatch_peek_combinator,
  dispatch_peek_inputref,
  dispatch_fused_inputref,
  dispatch_fused_combinator
);
dispatch_drivers!(
  HeavyLexer,
  DispTokHeavy,
  dispatch_head_arm_heavy,
  dispatch_peek_combinator_heavy,
  dispatch_peek_inputref_heavy,
  dispatch_fused_inputref_heavy,
  dispatch_fused_combinator_heavy
);

/// ~128 KiB of well-formed `ident = int * ident , int + ident ;` lines — a mix
/// that hits all 8 table kinds (trivia included, as tokens).
fn dispatch_source() -> String {
  const TARGET: usize = 128 * 1024;
  let mut s = String::with_capacity(TARGET + 64);
  let mut i = 0u32;
  while s.len() < TARGET {
    let a = i;
    let m = i.wrapping_mul(2654435761) % 100_000;
    let b = i % 4093;
    let _ = writeln!(s, "var{a} = {m} * val{b} , {a} + w{b} ;");
    i = i.wrapping_add(1);
  }
  s
}

fn dispatch_bench(c: &mut Criterion) {
  let src = dispatch_source();

  let mut group = c.benchmark_group("input/dispatch");
  group.throughput(Throughput::Bytes(src.len() as u64));
  group.measurement_time(Duration::from_secs(3));
  group.warm_up_time(Duration::from_secs(1));
  support::gate_overrides(&mut group);

  bench_driver!(group, src, "peek_combinator", dispatch_peek_combinator);
  bench_driver!(group, src, "peek_inputref", dispatch_peek_inputref);
  bench_driver!(group, src, "fused_inputref", dispatch_fused_inputref);
  bench_driver!(group, src, "fused_combinator", dispatch_fused_combinator);
  bench_driver!(
    group,
    src,
    "peek_combinator_heavy",
    dispatch_peek_combinator_heavy
  );
  bench_driver!(
    group,
    src,
    "peek_inputref_heavy",
    dispatch_peek_inputref_heavy
  );
  bench_driver!(
    group,
    src,
    "fused_inputref_heavy",
    dispatch_fused_inputref_heavy
  );
  bench_driver!(
    group,
    src,
    "fused_combinator_heavy",
    dispatch_fused_combinator_heavy
  );

  group.finish();
}

criterion_group!(benches, bench, dispatch_bench);
criterion_main!(benches);
