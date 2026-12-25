//! Moved from `cst/sink/tests.rs`: the cells that say what a sink is told and what tree it makes
//! of it, through the sink's own doors. The cells that read the events themselves stand there,
//! over the old sink: the log of the new one shows none.

use core::marker::PhantomData;
use std::string::ToString;

use rowan::GreenNode;

use super::super::{CstProfile, FinishError, KindValidator, Sink, SinkMark, TOMBSTONE};
use crate::{
  SimpleSpan, Token,
  error::UnexpectedToken,
  next::{Answer, Aside, CstEmitter, Emitter, Fatal, Lexer, Scan, Verbose},
};

// ── A tiny real lexer: one byte per token, `!` is a lexer error ─────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MiniTok(u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MiniErr;

impl Token<'_> for MiniTok {
  type Kind = u8;
  type Error = MiniErr;

  const SCAN_LOOKAHEAD: crate::ScanLookahead = crate::ScanLookahead::Unbounded;

  // honest: byte-per-token, never skips a byte
  const SURFACES_TRIVIA: bool = true;

  fn kind(&self) -> u8 {
    self.0
  }

  fn is_trivia(&self) -> bool {
    self.0 == b' '
  }
}

struct MiniLexer<'inp>(PhantomData<&'inp str>);

impl<'inp> Lexer<'inp> for MiniLexer<'inp> {
  type Offset = usize;
  type Source = str;
  type Token = MiniTok;
  type State = ();
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    src: &'inp str,
    at: usize,
    _: &mut (),
    out: &mut Aside<MiniTok, MiniErr>,
    _: &mut (),
  ) -> Scan<u8, usize> {
    let Some(&byte) = src.as_bytes().get(at) else {
      return Scan::End { at };
    };
    if byte == b'!' {
      out.error(MiniErr, at, at + 1)
    } else {
      Scan::Token {
        kind: byte,
        start: at,
        end: at + 1,
      }
    }
  }

  fn token(kind: u8, _: &'inp str) -> MiniTok {
    MiniTok(kind)
  }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum TestErr {
  Lex,
  Unexpected,
  Custom(u8),
}

impl From<MiniErr> for TestErr {
  fn from(_: MiniErr) -> Self {
    Self::Lex
  }
}

impl<'a, T, Kind: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, Kind, S, Lang>> for TestErr {
  fn from(_: UnexpectedToken<'a, T, Kind, S, Lang>) -> Self {
    Self::Unexpected
  }
}

// ── The sink's doors under the names of the old ones ───────────────────────────

trait Doors<M>: Sized {
  fn record_token(&mut self, token: &MiniTok, span: &SimpleSpan);
  fn finish(self, root: u16) -> (Result<GreenNode, FinishError>, M);
  fn finish_partial(self, root: u16) -> (Result<GreenNode, FinishError>, M);
}

impl<'inp, M> Doors<M> for Sink<'inp, MiniLexer<'inp>, M>
where
  M: Emitter<'inp, MiniLexer<'inp>, TestErr>,
{
  fn record_token(&mut self, token: &MiniTok, span: &SimpleSpan) {
    Emitter::<MiniLexer<'inp>, TestErr>::token(self, token.0, &span.start(), &span.end());
  }

  fn finish(self, root: u16) -> (Result<GreenNode, FinishError>, M) {
    self.into_tree(root, false)
  }

  fn finish_partial(self, root: u16) -> (Result<GreenNode, FinishError>, M) {
    self.into_tree(root, true)
  }
}

fn map_tok(_: u8, _: &str) -> u16 {
  K_TOK
}

type VerboseSink<'inp> = Sink<'inp, MiniLexer<'inp>, Verbose<TestErr>>;
type Moment = <Verbose<TestErr> as Emitter<'static, MiniLexer<'static>, TestErr>>::Mark;

/// A sink that was told its source, as an input does it.
fn sink_over<'inp, M>(
  src: &'inp str,
  inner: M,
  profile: CstProfile<u8>,
) -> Sink<'inp, MiniLexer<'inp>, M>
where
  M: Emitter<'inp, MiniLexer<'inp>, TestErr>,
{
  let mut sink = Sink::new(inner, profile);
  Emitter::<MiniLexer<'inp>, TestErr>::bind(&mut sink, src);
  sink
}

fn in_kind_space(kind: u16) -> bool {
  matches!(
    kind,
    K_ROOT | K_NODE | K_LIST | K_WRAP | K_TOK | K_ERR | K_GAP
  )
}

fn profile() -> CstProfile<u8> {
  CstProfile::new(map_tok, KindValidator::new(in_kind_space), K_ERR, K_GAP)
}

fn verbose_sink(src: &str) -> VerboseSink<'_> {
  sink_over(src, Verbose::new(), profile())
}

fn span(start: usize, end: usize) -> SimpleSpan {
  SimpleSpan::new(start, end)
}

fn rewind(sink: &mut VerboseSink<'_>, mark: SinkMark<Moment>) {
  Emitter::<MiniLexer<'_>, TestErr>::rewind(sink, &0, mark);
}

fn emit_error(sink: &mut VerboseSink<'_>, at: usize, tag: u8) {
  Emitter::<MiniLexer<'_>, TestErr>::error(sink, span(at, at + 1), TestErr::Custom(tag))
    .expect("verbose emitters collect");
}

const K_NODE: u16 = 2;

const K_LIST: u16 = 3;

const K_WRAP: u16 = 4;

const K_TOK: u16 = 10;

const K_ERR: u16 = 90;

const K_GAP: u16 = 91;

/// A rewind truncates the tombstone; unrelated events regrow over its index; spending the
/// mark must panic, not wrap the regrown region.
#[test]
#[should_panic(expected = "stale EventMark")]
fn stale_mark_spend_panics_after_truncate_and_regrow() {
  let mut sink = verbose_sink("ab");
  let ckp = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  let mark = sink.cst_mark();
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  rewind(&mut sink, ckp);
  // Regrow: a token now occupies the mark's old index.
  sink.record_token(&MiniTok(b'b'), &span(0, 1));
  sink.cst_start_at(mark, K_WRAP);
}

/// The sharpest alias: the regrown event at the mark's index is ANOTHER tombstone, so the
/// positional check alone would validate it — only the era distinguishes the histories.
#[test]
#[should_panic(expected = "stale EventMark")]
fn stale_mark_panics_even_over_a_regrown_tombstone() {
  let mut sink = verbose_sink("");
  let ckp = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  let dead = sink.cst_mark();
  rewind(&mut sink, ckp);
  // Regrow a fresh tombstone at the very same index.
  let live = sink.cst_mark();
  assert_eq!(live.index(), dead.index());
  sink.cst_start_at(dead, K_WRAP);
}

/// An inert mark (a diagnostics-only emitter's defaulted `cst_mark`) can never spend on a
/// recording sink.
#[test]
#[should_panic(expected = "EventMark")]
fn inert_mark_spend_panics() {
  let mut fatal = Fatal;
  let inert = CstEmitter::<MiniLexer<'_>, TestErr>::cst_mark(&mut fatal);
  let mut sink = verbose_sink("a");
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.cst_start_at(inert, K_WRAP);
}

/// A mark minted by one sink must not validate on another, even when the foreign sink has
/// a live tombstone at the same index and era — the exact `(index: 0, era: 0)` collision
/// two fresh sinks mint. The witness runs in **every build**: this is the release-mode
/// regression (`cargo test --release`) for the cross-sink spend that the positional and
/// era checks alone would silently accept, wrapping an unrelated history.
#[test]
#[should_panic(expected = "different sink")]
fn foreign_sink_mark_panics() {
  let mut a = verbose_sink("");
  let mut b = verbose_sink("");
  let mark_a = a.cst_mark();
  let mark_b = b.cst_mark();
  assert_eq!(mark_a.index(), mark_b.index());
  assert_eq!(mark_a.era(), mark_b.era());
  b.cst_start_at(mark_a, K_WRAP);
}

/// The sharpest staleness alias, the demote twin of
/// `stale_mark_panics_even_over_a_regrown_tombstone`: the regrown event at the mark's index is
/// another `StartNode` of the *same kind*, so the positional and kind checks alone would both
/// validate — only the era separates the histories.
#[test]
#[should_panic(expected = "cst_demote on a mark")]
fn stale_demote_panics_even_over_a_regrown_start_of_the_same_kind() {
  let mut sink = verbose_sink("");
  let ckp = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  let dead = sink.cst_start(K_NODE);
  rewind(&mut sink, ckp);
  let live = sink.cst_start(K_NODE);
  assert_eq!(live.index(), dead.index());
  sink.cst_demote(dead, K_NODE);
}

/// A mark minted by one sink must not demote on another, even at the exact `(index: 0, era: 0)`
/// collision two fresh sinks mint — the identity half of the wall, unconditional in every build.
#[test]
#[should_panic(expected = "different sink")]
fn foreign_sink_demote_panics() {
  let mut a = verbose_sink("");
  let mut b = verbose_sink("");
  let mark_a = a.cst_start(K_NODE);
  let mark_b = b.cst_start(K_NODE);
  assert_eq!(mark_a.index(), mark_b.index());
  assert_eq!(mark_a.era(), mark_b.era());
  b.cst_demote(mark_a, K_NODE);
}

/// An inert mark (a diagnostics-only emitter's defaulted `cst_start`) can never demote on a
/// recording sink: its reserved witness names no sink.
#[test]
#[should_panic(expected = "different sink")]
fn inert_mark_demote_panics() {
  let mut fatal = Fatal;
  let inert = CstEmitter::<MiniLexer<'_>, TestErr>::cst_start(&mut fatal, K_NODE);
  let mut sink = verbose_sink("");
  sink.cst_demote(inert, K_NODE);
}

/// The kind is checked, not merely carried: demoting with the wrong kind is the leaked-finish
/// shape moved to the emit site, and the mark names the exact slot to check, so it is caught
/// here rather than deferred to materialization.
#[test]
#[should_panic(expected = "cst_demote on a mark")]
fn wrong_kind_demote_panics() {
  let mut sink = verbose_sink("");
  let mark = sink.cst_start(K_NODE);
  sink.cst_demote(mark, K_LIST);
}

/// The two mark provenances do not cross in this direction either: a `cst_mark` tombstone is
/// spent by `cst_start_at` and is never demotable. This is the half the slot-content check
/// answers on its own — a real-kind argument against a `TOMBSTONE` slot. The other half, a
/// `TOMBSTONE` **argument**, is not a content question at all and is refused separately; see
/// `demote_with_the_tombstone_kind_panics`.
#[test]
#[should_panic(expected = "cst_demote on a mark")]
fn demote_of_a_cst_mark_tombstone_panics() {
  let mut sink = verbose_sink("");
  let mark = sink.cst_mark();
  sink.cst_demote(mark, K_NODE);
}

/// The reserved kind is refused as an **argument**, before the slot is read at all — the check
/// that makes "the spend verbs do not cross" true rather than almost-true.
///
/// A content-only wall compares the slot's kind against the caller's, so `TOMBSTONE` against a
/// live tombstone *matches*, and the demote then writes `TOMBSTONE` over `TOMBSTONE`. In a
/// release build that is a silent no-op on a slot the caller never opened. The sharper shape it
/// also retires is a **retro-wrapped** tombstone, whose `forward_parent` is live: the same
/// content-only wall waves that through too, and only `cst_demote`'s debug `forward_parent`
/// canary would have caught it, far from the mistake. One compare against an immediate closes
/// both, in every build.
#[test]
#[should_panic(expected = "reserved TOMBSTONE kind")]
fn demote_with_the_tombstone_kind_panics() {
  let mut sink = verbose_sink("");
  let mark = sink.cst_mark();
  sink.cst_demote(mark, TOMBSTONE);
}

/// **Single-use, at the two tiers the appended encoding leaves available.** A demote no longer
/// rewrites the slot, so the slot cannot witness that it was already demoted and the
/// every-build content wall has nothing to read — the same reason it cannot see a finish. The
/// debug tier catches it at cause: the prior `Demote` is a −1 above the mark, so the exact
/// suffix recount dips.
///
/// That is a *narrowing* of the every-build refusal this bracket shipped with, taken
/// deliberately in exchange for one rollback law across both exits, and the release tier below
/// is what keeps it out of the silent class.
#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "a DOUBLE demote")]
fn a_second_demote_of_one_mark_panics_in_debug() {
  let mut sink = verbose_sink("");
  let mark = sink.cst_start(K_NODE);
  sink.cst_demote(mark, K_NODE);
  sink.cst_demote(mark, K_NODE);
}

/// The traded-away affordance, pinned rather than left to be discovered: a **demoted** start
/// mark is not a retro-wrap anchor. The slot keeps its real kind for the whole parse now, so
/// `cst_start_at`'s tombstone wall refuses it exactly as it refuses an un-demoted start mark
/// (`start_at_on_an_up_front_start_mark_panics` below). Recovery tooling that wants to wrap an
/// abandoned region mints its own `cst_mark`.
#[test]
#[should_panic(expected = "came from `cst_start`")]
fn start_at_on_a_demoted_start_mark_panics() {
  let mut sink = verbose_sink("a");
  let mark = sink.cst_start(K_NODE);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.cst_demote(mark, K_NODE);
  sink.cst_start_at(mark, K_WRAP);
}

/// **The first misuse the slot cannot witness**, caught at cause — in a debug build. Nothing
/// ever rewrites the slot: `cst_finish` is appended *above* it, so afterwards the slot still
/// holds a live `StartNode` of exactly the demoted kind and identity, bounds, era and content
/// all pass. Only a recount of the events above the mark sees the close, and that recount is
/// `cfg(debug_assertions)`-only because the release backstop is a typed refusal rather than a
/// wrong tree — pinned by
/// `the_finished_then_demoted_residue_is_refused_typed_through_both_doors` below.
#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "already took its SUCCESS exit")]
fn demote_of_a_finished_start_panics_in_debug() {
  let mut sink = verbose_sink("a");
  let mark = sink.cst_start(K_NODE);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.cst_finish(K_NODE);
  sink.cst_demote(mark, K_NODE);
}

/// **The #98-class guard on the debug scan.** A predicate that fires on a legal history is worse
/// than no predicate at all, and this repo has shipped that mistake once: the old `cst_finish`
/// assert compared depth against a *frozen* baseline and panicked on a legal cross-checkpoint
/// close. The new scan carries no baseline — it recounts the live suffix — and this cell is the
/// busiest legal frame that recount has to admit.
///
/// Every shape here puts a −1 above the mark's slot without closing the marked node: a
/// completed child (+1 then −1, never dipping), an unspent `cst_mark` tombstone (0 outright),
/// a completed retro wrap whose `StartAt` sits above the mark in **emission** order whatever it
/// hoists to (so its +1 still precedes its −1 there), and — the shape the appended encoding
/// adds — a **nested bracket that took its own failing exit**, which is a `Start(+1)` followed
/// by its own `Demote(−1)` and nets zero exactly like the completed child. The outer demote
/// must be silent, and the buffer must still materialize.
#[test]
fn demote_scan_admits_a_busy_legal_frame() {
  let mut sink = verbose_sink("abcd");
  let outer = sink.cst_start(K_NODE);

  // A completed child node.
  sink.cst_start(K_LIST);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.cst_finish(K_LIST);

  // A nested bracket that FAILED: its own Start/Demote pair nets zero above the outer mark.
  let inner = sink.cst_start(K_LIST);
  sink.record_token(&MiniTok(b'b'), &span(1, 2));
  sink.cst_demote(inner, K_LIST);

  // An unspent tombstone, left to materialize into nothing.
  let _unspent = sink.cst_mark();
  sink.record_token(&MiniTok(b'c'), &span(2, 3));

  // A completed retro wrap, hoisted below its own `StartAt` at materialization.
  let anchor = sink.cst_mark();
  sink.record_token(&MiniTok(b'd'), &span(3, 4));
  sink.cst_start_at(anchor, K_WRAP);
  sink.cst_finish(K_WRAP);

  // The demote under test: legal, and the scan must not fire on any of the above.
  sink.cst_demote(outer, K_NODE);

  let (green, _emitter) = sink.finish(K_ROOT);
  let green = green.expect("a legal demote over a busy frame still materializes");
  assert_eq!(text(green.clone()), "abcd", "losslessness holds");
  assert_eq!(
    shape(&green),
    "Root[List[Tok\"a\"] Tok\"b\" Tok\"c\" Wrap[Tok\"d\"]]",
    "both demoted nodes vanish; every completed structure above them survives"
  );
}

/// …and the mirror wall, which is what keeps the shared `EventMark` type honest: an up-front
/// start mark is refused by `cst_start_at`. `validate_mark` demands a live **tombstone**, and a
/// real-kind `StartNode` is not one — retro-wrapping an already-open node would nest it inside
/// a wrap of itself.
#[test]
#[should_panic(expected = "came from `cst_start`")]
fn start_at_on_an_up_front_start_mark_panics() {
  let mut sink = verbose_sink("a");
  let mark = sink.cst_start(K_NODE);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.cst_start_at(mark, K_WRAP);
}

/// **The panic residue, pinned.** A panic that escapes *every* guard is the one exit the
/// up-front bracket does not close — no `catch_unwind` is involved, so there is no mechanism to
/// test, only the residue it leaves: an open node. This cell says what that residue costs, and
/// it costs nothing new — it is the pre-existing fatal-abort shape, already walled two ways.
/// (A guard-mediated unwind never reaches here: the guard's rewind truncates the start away,
/// which `demote_dies_with_a_truncation_at_or_below_it` above holds.)
#[test]
fn a_start_left_open_by_an_escaping_panic_is_refused_by_finish_and_closed_by_finish_partial() {
  let mut sink = verbose_sink("a");
  let _never_closed = sink.cst_start(K_NODE);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("the success door refuses a leftover open node, typed"),
    FinishError::UnclosedNodes { open: 1 }
  );

  let mut sink = verbose_sink("a");
  let _never_closed = sink.cst_start(K_NODE);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  let (green, _emitter) = sink.finish_partial(K_ROOT);
  let green = green.expect("the tooling door closes it per its existing contract");
  assert_eq!(text(green.clone()), "a", "losslessness holds either way");
  let root = tree(green);
  assert_eq!(root.first_child().expect("Root[Node]").kind(), K_NODE);
}

/// …and the failing exit's twin of that re-close, which under the eager rewrite was a **misuse
/// caught by a debug wall**: a continuation that trusted the restore law and re-closed the
/// promised node was closing a node the buffer no longer had open. It is now simply correct —
/// the node really is open again, the finish really does close it, and the tree is the one the
/// restore contract described.
#[test]
fn a_reclose_after_a_rollback_into_the_demote_window_is_legal() {
  let mut sink = verbose_sink("ab");
  let m = sink.cst_start(K_NODE);
  let ckp = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.cst_demote(m, K_NODE);
  rewind(&mut sink, ckp);

  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.record_token(&MiniTok(b'b'), &span(1, 2));
  sink.cst_finish(K_NODE); // trusts the promise — and the promise is now true
  let (green, _emitter) = sink.finish(K_ROOT);
  let green = green.expect("balanced");
  assert_eq!(text(green.clone()), "ab", "losslessness holds");
  assert_eq!(
    shape(&green),
    "Root[Node[Tok\"a\" Tok\"b\"]]",
    "the resumed window re-closed the node the rollback reopened"
  );
}

/// A finish with no open node anywhere is true global underflow: detect at cause in
/// debug builds. The narrowed assert leaves this case unchanged — baseline and global
/// depth already agreed at zero here, with no live checkpoint in play.
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "no open node")]
fn orphan_finish_debug_asserts_at_emission() {
  let mut sink = verbose_sink("a");
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.cst_finish(K_NODE);
}

/// The leaked-finish MISUSE shape, now a typed error: `cst_start(A); checkpoint m;
/// cst_start(B); rewind(m); <token settles>; cst_finish(B)`. The finish was meant for B, but B's
/// start died with the rewind, so it lands on ancestor A. After the rewind the event buffer
/// is byte-identical to a legal `A`-close
/// (`cst_finish_across_a_live_checkpoint_is_legal_and_materializes`) — depth cannot tell them
/// apart, nor can the whole buffer. The kind the finish carries can, and does.
///
/// Falsified by: an `Ok` tree (the old balanced-but-wrong outcome), an `OrphanFinish` (this
/// is not underflow — a node *is* open), or a `MismatchedFinish` naming the wrong pair.
#[test]
fn mismatched_finish_kind_is_a_typed_error() {
  let mut sink = verbose_sink("a");
  sink.cst_start(K_NODE);
  let ckp = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  sink.cst_start(K_LIST); // the start this finish was meant to close …
  rewind(&mut sink, ckp); //  … rolled back: K_LIST never existed
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.cst_finish(K_LIST); // leaked: it would close the ancestor K_NODE instead
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("the leaked finish must be named, not dressed up as a tree"),
    FinishError::MismatchedFinish {
      index: 2,
      expected: K_NODE,
      found: K_LIST
    }
  );
}

/// The genuinely-legal case that must not panic — a node whose start was emitted and
/// NEVER rolled back, closed across a still-live checkpoint: `cst_start(A); checkpoint m;
/// <token settles>; cst_finish` (balanced, non-leaked). Under commit/release both events survive
/// balanced; under a rewind of `m` this very finish is what truncates and `A` reopens (the
/// contract's blessed truncate-and-reopen semantics — not exercised here, see the
/// rewind-recovery tests elsewhere in this file). The old assert panicked on it; the
/// narrowed assert must pass in both debug and release and materialize `Root[Node]`.
#[test]
fn cst_finish_across_a_live_checkpoint_is_legal_and_materializes() {
  let mut sink = verbose_sink("a");
  sink.cst_start(K_NODE);
  let _ckp = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.cst_finish(K_NODE);
  let (green, _emitter) = sink.finish(K_ROOT);
  let root = tree(green.expect("a balanced stream materializes"));
  assert_eq!(root.first_child().expect("Root[Node]").kind(), K_NODE);
}

/// The same legal history, read by the **materialization** wall rather than by the emit-time
/// assert: `cst_start(A); checkpoint; token; cst_finish(A)`. The kind `cst_finish` now carries
/// is what names the leaked finish next door, and the risk of any identity check is that it
/// re-refuses this shape — the exact false positive issue #98 was about, one layer down. It
/// must materialize `Root[Node]` with no error.
///
/// Falsified by: any `Err` at all, and in particular a `MismatchedFinish` — the frame this
/// finish lands on IS the node it named.
#[test]
fn legal_cross_checkpoint_close_still_accepted() {
  let mut sink = verbose_sink("a");
  sink.cst_start(K_NODE);
  let _ckp = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.cst_finish(K_NODE);
  let (green, _emitter) = sink.finish(K_ROOT);
  let root = tree(green.expect("a live checkpoint does not make a matching close a mismatch"));
  assert_eq!(root.first_child().expect("Root[Node]").kind(), K_NODE);
  assert_eq!(root.text().to_string(), "a");
}

/// The narrowing must still catch a *genuine* global underflow —
/// closing when nothing is open anywhere — in every debug build, checkpoint or not (the
/// protection the narrowing must preserve).
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "global underflow")]
fn cst_finish_debug_asserts_on_genuine_global_underflow_across_a_checkpoint() {
  let mut sink = verbose_sink("a");
  let _ckp = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.cst_finish(K_NODE); // nothing was ever open — global underflow, checkpoint or not
}

/// Rewind recovers the inner emitter's state from the mark that `inner.checkpoint()` gave when
/// the sink's own was taken: exactly the diagnostics recorded
/// below the mark survive, on values not guesses.
#[test]
fn rewind_recovers_the_inner_mark_from_the_sinks_own() {
  let mut sink = verbose_sink("");
  emit_error(&mut sink, 0, 1);
  let ckp = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  emit_error(&mut sink, 1, 2);
  emit_error(&mut sink, 2, 3);
  assert_eq!(sink.inner_ref().errors().count(), 3);

  rewind(&mut sink, ckp);
  let errors: Vec<_> = sink.inner_ref().errors().map(|(span, _)| *span).collect();
  assert_eq!(
    errors,
    [span(0, 1)],
    "exactly the pre-mark diagnostic survives"
  );
}

/// A raw-u16 language: kinds pass through untouched, so tests assert on the dialect
/// constants directly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum RawLang {}

impl rowan::Language for RawLang {
  type Kind = u16;

  fn kind_from_raw(raw: rowan::SyntaxKind) -> u16 {
    raw.0
  }

  fn kind_to_raw(kind: u16) -> rowan::SyntaxKind {
    rowan::SyntaxKind(kind)
  }
}

const K_ROOT: u16 = 1;

fn tree(green: rowan::GreenNode) -> rowan::SyntaxNode<RawLang> {
  rowan::SyntaxNode::<RawLang>::new_root(green)
}

fn text(green: rowan::GreenNode) -> std::string::String {
  tree(green).text().to_string()
}

/// The fixture kinds by name, for the shape renderer below.
fn kind_name(kind: u16) -> &'static str {
  match kind {
    K_ROOT => "Root",
    K_NODE => "Node",
    K_LIST => "List",
    K_WRAP => "Wrap",
    K_TOK => "Tok",
    K_ERR => "Err",
    K_GAP => "Gap",
    other => unreachable!("kind {other} is outside the fixture dialect"),
  }
}

/// One line of tree *shape*, tokens included with their text: `Root[Node[Tok"a" Gap"!"]]`.
///
/// Placement cells assert on this rather than on a list of top-level kinds, because a flat
/// list hides the one thing they exist to pin — which node a gap ended up **inside**. It also
/// makes a failure readable: the diff is the tree, not an index into a vector.
fn shape(green: &rowan::GreenNode) -> std::string::String {
  fn render(node: &rowan::SyntaxNode<RawLang>, out: &mut std::string::String) {
    out.push_str(kind_name(node.kind()));
    out.push('[');
    for (position, child) in node.children_with_tokens().enumerate() {
      if position > 0 {
        out.push(' ');
      }
      match child {
        rowan::NodeOrToken::Node(inner) => render(&inner, out),
        rowan::NodeOrToken::Token(token) => {
          out.push_str(kind_name(token.kind()));
          out.push('"');
          out.push_str(token.text());
          out.push('"');
        }
      }
    }
    out.push(']');
  }

  let mut out = std::string::String::new();
  render(&tree(green.clone()), &mut out);
  out
}

#[test]
fn finish_builds_the_straight_tree() {
  let mut sink = verbose_sink("a");
  sink.cst_start(K_NODE);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.cst_finish(K_NODE);
  let (green, _emitter) = sink.finish(K_ROOT);
  let green = green.expect("a balanced stream materializes");
  let root = tree(green.clone());
  assert_eq!(root.kind(), K_ROOT);
  let node = root.first_child().expect("Root[Node]");
  assert_eq!(node.kind(), K_NODE);
  assert_eq!(text(green), "a");
}

/// THE round-trip law, structural: an input with a lexer error (its bytes covered by no
/// committed token, since a skipped error settles nothing) still satisfies
/// `tree.text() == source` — the uncovered bytes tile as `gap_kind` tokens.
#[test]
fn round_trip_with_a_lexer_error_is_structural() {
  let mut sink = verbose_sink("a!c");
  // Source "a!c": the `!` is a lexer error — a diagnostic, never a token event.
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  Emitter::<MiniLexer<'_>, TestErr>::lexer_error(&mut sink, span(1, 2), MiniErr)
    .expect("verbose collects");
  sink.record_token(&MiniTok(b'c'), &span(2, 3));
  let (green, emitter) = sink.finish(K_ROOT);
  let green = green.expect("gap tiling makes the error-bearing input materialize");
  assert_eq!(
    text(green.clone()),
    "a!c",
    "losslessness is structural, not lexer luck"
  );

  // The gap is a real token of the configured kind, and the diagnostic survived.
  let root = tree(green);
  let kinds: std::vec::Vec<u16> = root.children_with_tokens().map(|el| el.kind()).collect();
  assert_eq!(kinds, std::vec![K_TOK, K_GAP, K_TOK]);
  assert_eq!(emitter.errors().count(), 1);
}

/// **The gap-placement law.** A gap is tiled where it *opens* — immediately after the token it
/// trails, in the node open at that moment — so the *same* uncovered region tiles into the
/// *same* node whether or not more input happens to follow it.
///
/// The two halves below are one stream and its truncation: identical events, identical refused
/// byte, identical enclosing node — the second one simply has nothing after the gap. Placement
/// used to split here, the tail becoming a child of the synthetic **root** while the mid-stream
/// run stayed inside `K_NODE`, so a consumer reading the dialect's own document node saw
/// garbage in one case and not the other for a reason that is not about the garbage.
///
/// This cell is the readable statement of the law; [`appending_a_token_never_moves_a_gap`] is
/// the law itself, checked over a corpus with the second half **generated** rather than
/// written. A hand-written "same stream, one token longer" tends to be a different parse rather
/// than the same one continued, so the mechanical check is the part that has teeth and this one
/// is the part that explains what it means.
///
/// Teeth (measured): tiling a run at the token that *reveals* it instead of the token it trails
/// turns the trailing half into `Root[Node[Tok"a"] Gap"!"]` and reds this cell, while the
/// mid-stream half stays green. That is the asymmetry, stated as a diff.
#[test]
fn a_trailing_gap_joins_the_node_of_the_token_it_trails() {
  // Mid-stream: the `!` at [1,2) opens the instant `a` settles, so it tiles into the node open
  // then — `K_NODE`.
  let mut sink = verbose_sink("a!b");
  sink.cst_start(K_NODE);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  Emitter::<MiniLexer<'_>, TestErr>::lexer_error(&mut sink, span(1, 2), MiniErr)
    .expect("verbose collects");
  sink.record_token(&MiniTok(b'b'), &span(2, 3));
  sink.cst_finish(K_NODE);
  let (green, _emitter) = sink.finish(K_ROOT);
  let mid = green.expect("the covering diagnostic licenses the gap");
  assert_eq!(shape(&mid), r#"Root[Node[Tok"a" Gap"!" Tok"b"]]"#);
  assert_eq!(text(mid), "a!b", "losslessness, mid-stream");

  // Trailing: the identical stream with the following token deleted. Same refused byte, same
  // enclosing node — and now nothing follows it.
  let mut sink = verbose_sink("a!");
  sink.cst_start(K_NODE);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  Emitter::<MiniLexer<'_>, TestErr>::lexer_error(&mut sink, span(1, 2), MiniErr)
    .expect("verbose collects");
  sink.cst_finish(K_NODE);
  let (green, _emitter) = sink.finish(K_ROOT);
  let tail = green.expect("the covering diagnostic licenses the trailing gap too");
  assert_eq!(
    shape(&tail),
    r#"Root[Node[Tok"a" Gap"!"]]"#,
    "the tail is in `K_NODE` because `a` was: placement must not be decided by whether more \
     input followed"
  );
  assert_eq!(text(tail), "a!", "losslessness, trailing");
}

/// **Where the diagnostic sits decides nothing**, and that is a hard requirement rather than a
/// nicety. This cell moves one `emit_lexer_error` across a `cst_finish` and across an unwrapped
/// checkpoint, and the tree does not move.
///
/// Why it is hard: a prefilled lookahead cache **hoists** a lexer-class diagnostic earlier in
/// the event stream. `input_ref`'s cache-transparency matrix says so in as many words — "a peek
/// EMITS the lexer errors it crosses, when it crosses them; prefetching therefore moves such a
/// diagnostic earlier in the timeline", and its `Emission::is_lexer_class` exists precisely to
/// state that a prefill can hoist *only* that class. The token event stream is exactly invariant
/// under prefill; the diagnostic stream is not. So the two streams below are **one parse under
/// two peek schedules**, not two parses, and a rule that reads a diagnostic's position would
/// make the materialized tree a function of how far the caller happened to look ahead.
///
/// Two plausible shapes of the trailing rule do read it, and both are why this cell exists. One
/// asks whether a close is the last event *to drive the builder*: a `Diag` drives nothing, so it
/// is skipped and the close still counts as last. The other holds the close and releases it at
/// **any** following event, `Diag` included — which fixes the skip and makes the tree depend on
/// the hoist instead, splitting exactly the pair below into two shapes. Placement reads tokens
/// and structure only, so neither hole is expressible.
///
/// [`hoisting_a_lexer_error_never_moves_a_gap`] checks this over a corpus, by moving every
/// diagnostic to every slot; this cell is the one worked example.
///
/// Teeth (measured): holding a root child's close and releasing it at the next event of any kind
/// reds this cell with `Root[Node[Tok"a"] Gap"!"]`, and it is the only mutation that reds it
/// **together with** [`hoisting_a_lexer_error_never_moves_a_gap`]. Skipping `Diag` when deciding
/// whether a close is last leaves both green, which is exactly the shape of the hole this cell
/// guards: that rule is peek-stable by accident, and releasing at any event gives that away
/// without gaining append-invariance either.
#[test]
fn moving_the_lexer_error_across_the_close_does_not_move_the_gap() {
  // The parse: open `K_NODE`, settle `a`, refuse `!`, close. The refusal is recorded INSIDE the
  // node.
  let mut sink = verbose_sink("a!");
  sink.cst_start(K_NODE);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  Emitter::<MiniLexer<'_>, TestErr>::lexer_error(&mut sink, span(1, 2), MiniErr)
    .expect("verbose collects");
  sink.cst_finish(K_NODE);
  let (green, _emitter) = sink.finish(K_ROOT);
  let inside = green.expect("the covering diagnostic licenses the gap");
  assert_eq!(shape(&inside), r#"Root[Node[Tok"a" Gap"!"]]"#);

  // The same parse whose caller peeked one token further before closing: the identical
  // diagnostic is emitted one slot later, AFTER the close. Nothing else differs.
  let mut sink = verbose_sink("a!");
  sink.cst_start(K_NODE);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.cst_finish(K_NODE);
  Emitter::<MiniLexer<'_>, TestErr>::lexer_error(&mut sink, span(1, 2), MiniErr)
    .expect("verbose collects");
  let (green, _emitter) = sink.finish(K_ROOT);
  let hoisted = green.expect("the covering diagnostic licenses the gap");
  assert_eq!(
    shape(&hoisted),
    r#"Root[Node[Tok"a" Gap"!"]]"#,
    "the run trails `a`, and `a` is in `K_NODE`: how far the caller peeked before closing the \
     node cannot be visible in the tree"
  );
  assert_eq!(
    inside, hoisted,
    "one parse under two peek schedules is one green tree, node for node"
  );

  // A second event kind that a rule reading event *positions* would also trip over: an
  // unwrapped checkpoint, structurally inert at materialization. Inserting one after the close
  // must be as invisible as hoisting the diagnostic was.
  let mut sink = verbose_sink("a!");
  sink.cst_start(K_NODE);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  Emitter::<MiniLexer<'_>, TestErr>::lexer_error(&mut sink, span(1, 2), MiniErr)
    .expect("verbose collects");
  sink.cst_finish(K_NODE);
  let _unwrapped = sink.cst_mark();
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect("explained trailing gap"),
    inside,
    "an abandoned checkpoint is not a fact about where the refused bytes belong"
  );
  assert_eq!(text(inside), "a!", "losslessness under every schedule");

  // And the mirror image: a run the parse refused at ROOT level, after `K_NODE` closed and
  // after a root-level token settled. It trails a root-level token, so it stays at the root —
  // whether or not another token follows. Placement is about which token a run trails, not
  // about depth for its own sake.
  let mut sink = verbose_sink("ab!c");
  sink.cst_start(K_NODE);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.cst_finish(K_NODE);
  sink.record_token(&MiniTok(b'b'), &span(1, 2));
  Emitter::<MiniLexer<'_>, TestErr>::lexer_error(&mut sink, span(2, 3), MiniErr)
    .expect("verbose collects");
  sink.record_token(&MiniTok(b'c'), &span(3, 4));
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    shape(&green.expect("explained gap")),
    r#"Root[Node[Tok"a"] Tok"b" Gap"!" Tok"c"]"#,
    "mid-stream: the run trails the root-level `b`, so it is a root child"
  );

  let mut sink = verbose_sink("ab!");
  sink.cst_start(K_NODE);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.cst_finish(K_NODE);
  sink.record_token(&MiniTok(b'b'), &span(1, 2));
  Emitter::<MiniLexer<'_>, TestErr>::lexer_error(&mut sink, span(2, 3), MiniErr)
    .expect("verbose collects");
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    shape(&green.expect("explained trailing gap")),
    r#"Root[Node[Tok"a"] Tok"b" Gap"!"]"#,
    "and trailing: deleting the token that follows cannot pull it into a node it never trailed"
  );
}

/// **Depth is read off the token, not chosen.** A run goes at whatever depth the token it
/// trails was committed at — `K_LIST` here, two levels down — and the *number* of frames that
/// close between the run and the end of the stream has nothing to do with it.
///
/// This replaces a rule that said "one level, into the root's last child". That phrasing was an
/// artifact of the mechanism it came from: a walk that withheld exactly one close could not
/// express any other depth, so "one level" looked like a law when it was a limitation. Both
/// halves below now agree at the deeper level, which is the point — the mid-stream half is not
/// a different answer to be reconciled, it is the same answer.
///
/// The trailing half deliberately ends with the **two closes adjacent**, so a rule that tried to
/// pick a frame at the end of the walk would have both on offer and would have to choose. This
/// one never looks: by the time the first close is read the run is already in the tree.
///
/// Teeth (measured): tiling a run at the token that reveals it instead of at the token it
/// trails reds the mid-stream half first, with `Root[Node[List[Tok"a"] Gap"!" Tok"b"]]` —
/// the run one level up, in the node that revealed it. The three close-holding mutations (never
/// release; release unless the next event drives the builder; release at the next event of any
/// kind) red it the same way, which is the point: every rule that decides depth at or after the
/// close gets this stream wrong.
#[test]
fn a_trailing_gap_lands_at_the_depth_of_the_token_it_trails() {
  let nested = |sink: &mut VerboseSink<'_>| {
    sink.cst_start(K_NODE);
    sink.cst_start(K_LIST);
    sink.record_token(&MiniTok(b'a'), &span(0, 1));
    Emitter::<MiniLexer<'_>, TestErr>::lexer_error(sink, span(1, 2), MiniErr)
      .expect("verbose collects");
    sink.cst_finish(K_LIST);
  };

  // Mid-stream: `a` settled inside `K_LIST`, so the run it trails is inside `K_LIST` — even
  // though the token that reveals the run settles one level up, in `K_NODE`.
  let mut sink = verbose_sink("a!b");
  nested(&mut sink);
  sink.record_token(&MiniTok(b'b'), &span(2, 3));
  sink.cst_finish(K_NODE);
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    shape(&green.expect("explained gap")),
    r#"Root[Node[List[Tok"a" Gap"!"] Tok"b"]]"#,
    "the run opened while `K_LIST` was still open, and it was tiled then"
  );

  // Trailing: the same depth, with two closes adjacent so an end-of-walk rule would have a
  // choice to make.
  let mut sink = verbose_sink("a!");
  nested(&mut sink);
  sink.cst_finish(K_NODE);
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    shape(&green.expect("explained trailing gap")),
    r#"Root[Node[List[Tok"a" Gap"!"]]]"#,
    "deleting the following token changes nothing: the run was placed when `a` settled"
  );

  // The same trailing parse with the byte refused between the two closes rather than before
  // them — a hoist of the diagnostic by one slot. Same answer, because the diagnostic's slot is
  // not consulted; `a` is still the token the run trails.
  let mut sink = verbose_sink("a!");
  sink.cst_start(K_NODE);
  sink.cst_start(K_LIST);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.cst_finish(K_LIST);
  Emitter::<MiniLexer<'_>, TestErr>::lexer_error(&mut sink, span(1, 2), MiniErr)
    .expect("verbose collects");
  sink.cst_finish(K_NODE);
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    shape(&green.expect("explained trailing gap")),
    r#"Root[Node[List[Tok"a" Gap"!"]]]"#,
    "still inside `K_LIST`, with the refusal recorded after `K_LIST` closed"
  );

  // Two children of the root: the run trails `b`, which settled in `K_LIST`, so `K_LIST` gets
  // it — and `K_NODE`, which closed long before, does not.
  let mut sink = verbose_sink("ab!");
  sink.cst_start(K_NODE);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.cst_finish(K_NODE);
  sink.cst_start(K_LIST);
  sink.record_token(&MiniTok(b'b'), &span(1, 2));
  Emitter::<MiniLexer<'_>, TestErr>::lexer_error(&mut sink, span(2, 3), MiniErr)
    .expect("verbose collects");
  sink.cst_finish(K_LIST);
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    shape(&green.expect("explained trailing gap")),
    r#"Root[Node[Tok"a"] List[Tok"b" Gap"!"]]"#,
    "the run goes with the token before it, not with the last child for being last"
  );
}

/// The two shapes in which a trailing run stays a **root** child, and they are not exceptions:
/// in one the token it trails settled at root level, in the other there is no token at all.
///
/// Stated as cells because a reader who has just learnt "the tail joins the last child's
/// content" will expect the tail to descend here, and silence is how a rule acquires an
/// undocumented third case.
///
/// Teeth (measured): holding a root child's close and never releasing it ("the tail joins
/// the last child" read as the rule rather than as a consequence) makes the first half
/// `Root[Node[Tok"a" Tok"b" Gap"!"]]`, swallowing a **root-level token** into the node before
/// it. The same mutation reds `hole_wrap_materializes_as_an_error_node_with_real_tokens` on
/// `tree.text()`, so a withheld close is not even a placement-only change.
#[test]
fn a_trailing_gap_stays_at_the_root_when_the_token_it_trails_did() {
  // The run trails a root-level settle, made after `K_NODE` closed.
  let mut sink = verbose_sink("ab!");
  sink.cst_start(K_NODE);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.cst_finish(K_NODE);
  sink.record_token(&MiniTok(b'b'), &span(1, 2));
  Emitter::<MiniLexer<'_>, TestErr>::lexer_error(&mut sink, span(2, 3), MiniErr)
    .expect("verbose collects");
  let (green, _emitter) = sink.finish(K_ROOT);
  let green = green.expect("explained trailing gap");
  assert_eq!(
    shape(&green),
    r#"Root[Node[Tok"a"] Tok"b" Gap"!"]"#,
    "the run trails `b`, and `b` is a root child: it stays where `b` is"
  );
  assert_eq!(text(green), "ab!");

  // The root has NO children: nothing lexable, and no structure over it either.
  let mut sink = verbose_sink("!");
  Emitter::<MiniLexer<'_>, TestErr>::lexer_error(&mut sink, span(0, 1), MiniErr)
    .expect("verbose collects");
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    shape(&green.expect("explained trailing gap")),
    r#"Root[Gap"!"]"#,
    "no token to trail and no node open: the root keeps it"
  );
}

/// **A LEADING run — one no token trails — is the single case placed where it is discovered.**
///
/// There is no "the token before it" to attach to, so it tiles at the first committed token, in
/// whatever node that token lands in. That is not a loophole in the rule: appending events
/// cannot change which token is first, so the placement is as fixed as any other, and
/// [`appending_a_token_never_moves_a_gap`] covers this shape in its corpus.
///
/// The second half is the same clause with **no** committed token anywhere, which is what a
/// wholly unlexable source produces —
/// [`a_source_with_nothing_lexable_keeps_its_gap_at_the_root_either_way`] is that case in full.
///
/// Teeth (measured): the over-consistent reading of the fallback — tile a leading run at the
/// very start of the walk, in the root, because that is where it "opens" — yields
/// `Root[Gap"!" Node[Tok"b"]]`, ejecting leading trivia from the node the parse opened over it
/// and leaving that node starting at offset 1. This cell and
/// [`finish_partial_trailing_gap_tiles_into_the_innermost_open_node`] are what rule that out.
#[test]
fn a_leading_gap_tiles_at_the_first_token_that_follows_it() {
  let mut sink = verbose_sink("!b");
  Emitter::<MiniLexer<'_>, TestErr>::lexer_error(&mut sink, span(0, 1), MiniErr)
    .expect("verbose collects");
  sink.cst_start(K_NODE);
  sink.record_token(&MiniTok(b'b'), &span(1, 2));
  sink.cst_finish(K_NODE);
  let (green, _emitter) = sink.finish(K_ROOT);
  let green = green.expect("explained gap");
  assert_eq!(
    shape(&green),
    r#"Root[Node[Gap"!" Tok"b"]]"#,
    "no token precedes the run, so it tiles where the walk first sees it — inside `K_NODE`, \
     with the token that revealed it"
  );
  assert_eq!(text(green), "!b");

  // The refusal recorded after `K_NODE` opened instead of before it: the same tree, because a
  // diagnostic's slot is never read.
  let mut sink = verbose_sink("!b");
  sink.cst_start(K_NODE);
  Emitter::<MiniLexer<'_>, TestErr>::lexer_error(&mut sink, span(0, 1), MiniErr)
    .expect("verbose collects");
  sink.record_token(&MiniTok(b'b'), &span(1, 2));
  sink.cst_finish(K_NODE);
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    shape(&green.expect("explained gap")),
    r#"Root[Node[Gap"!" Tok"b"]]"#
  );
}

/// **A source with nothing lexable in it keeps its gap at the root** — the fallback clause, on
/// the input that makes it sharpest.
///
/// This is what a lossless grammar produces for an unterminated string, an unterminated block
/// string, a lone stray punctuator: the root production opens its document node before it can
/// know whether a token follows, every byte is explained by a lexer error, and the parse
/// finishes with **zero committed tokens**. So there is no token for the run to trail, the
/// fallback clause applies, and the tree is `Root[Node@0..0[], Gap@0..len]`.
///
/// **Putting the run inside the node here is tempting, and wrong**, so the reasoning is
/// recorded. That shape, `Root[Node@0..len[Gap]]`, argues the document node "was opened over
/// those bytes". The argument is appealing and it is wrong for a measurable reason: the
/// identical parse with one lexable byte appended tiles that same run **at the root** — there is
/// still no token before it — so descending here would make the shape depend on whether a
/// lexable byte followed, which is the exact asymmetry the placement rule exists to delete. It is
/// an instance of the defect, and [`appending_a_token_never_moves_a_gap`] measures it as one.
///
/// The second half is the twin that decides it. One committed token is enough for the node to
/// take the run — because now there *is* a token to trail — and the node widens over it. So the
/// two halves differ, and they differ for a reason that is about the parse: in one the document
/// matched something and the garbage follows it, in the other the document matched nothing at
/// all and the garbage is beside it. Nothing about either answer changes when input is appended.
///
/// Teeth (measured): the most sensitive cell in the battery — all five mutations red it, with
/// **three** distinct wrong answers. The three close-holding mutations put the run inside the
/// node (`Root[Node[Gap"ab"]]`); tiling a leading run at the start of the walk puts it before
/// the node (`Root[Gap"ab" Node[]]`); tiling at the revealing token leaves the first two blocks
/// alone and reds the third instead (`Root[Node[Tok"a"] Gap"b"]`).
#[test]
fn a_source_with_nothing_lexable_keeps_its_gap_at_the_root_either_way() {
  let mut sink = verbose_sink("ab");
  Emitter::<MiniLexer<'_>, TestErr>::lexer_error(&mut sink, span(0, 2), MiniErr)
    .expect("verbose collects");
  sink.cst_start(K_NODE);
  sink.cst_finish(K_NODE);
  let (green, _emitter) = sink.finish(K_ROOT);
  let green = green.expect("the lexer refused every byte and said so");
  assert_eq!(
    shape(&green),
    r#"Root[Node[] Gap"ab"]"#,
    "no committed token anywhere, so the run trails nothing and tiles where the walk ends"
  );
  assert_eq!(
    tree(green.clone())
      .first_child()
      .expect("Root[Node[..]]")
      .text_range(),
    rowan::TextRange::new(rowan::TextSize::new(0), rowan::TextSize::new(0)),
    "the node measures what it matched, which is nothing"
  );
  assert_eq!(text(green), "ab");

  // The twin that forces the answer above: the identical parse with one lexable byte appended
  // at the end of the source. The run is the same `[0,2)`, still preceded by no token, and it
  // is still a root child — so the first half must place it at the root too, or placement would
  // once again turn on whether a lexable byte followed.
  let mut sink = verbose_sink("abc");
  Emitter::<MiniLexer<'_>, TestErr>::lexer_error(&mut sink, span(0, 2), MiniErr)
    .expect("verbose collects");
  sink.cst_start(K_NODE);
  sink.cst_finish(K_NODE);
  sink.record_token(&MiniTok(b'c'), &span(2, 3));
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    shape(&green.expect("explained gap")),
    r#"Root[Node[] Gap"ab" Tok"c"]"#,
    "one lexable byte after the garbage, and the garbage is still a root child: this is the \
     twin that makes the first half's answer the only symmetric one"
  );

  // And the twin that shows the fallback is narrow: one committed token inside the node is
  // enough for the run to trail it, and the node widens over the run.
  let mut sink = verbose_sink("ab");
  sink.cst_start(K_NODE);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  Emitter::<MiniLexer<'_>, TestErr>::lexer_error(&mut sink, span(1, 2), MiniErr)
    .expect("verbose collects");
  sink.cst_finish(K_NODE);
  let (green, _emitter) = sink.finish(K_ROOT);
  let green = green.expect("explained gap");
  assert_eq!(
    shape(&green),
    r#"Root[Node[Tok"a" Gap"b"]]"#,
    "there is a token to trail now, so the run is inside the node with it"
  );
  assert_eq!(
    tree(green)
      .first_child()
      .expect("Root[Node[..]]")
      .text_range(),
    rowan::TextRange::new(rowan::TextSize::new(0), rowan::TextSize::new(2)),
    "the node widens over the run it took: `0..1` becomes `0..2`"
  );
}

/// One buffered event, as data, so a stream can be transformed rather than retyped.
#[derive(Clone, Copy, Debug)]
enum PlacementOp {
  Start(u16),
  Finish(u16),
  Tok(u8, usize, usize),
  Diag(usize, usize),
  Mark,
}

/// Replays a `PlacementOp` script through the real sink doors.
fn placement_drive(
  src: &str,
  ops: &[PlacementOp],
  partial: bool,
) -> Result<rowan::GreenNode, FinishError> {
  let mut sink = verbose_sink(src);
  for op in ops {
    match *op {
      PlacementOp::Start(kind) => {
        let _up_front = sink.cst_start(kind);
      }
      PlacementOp::Finish(kind) => sink.cst_finish(kind),
      PlacementOp::Tok(byte, lo, hi) => sink.record_token(&MiniTok(byte), &span(lo, hi)),
      PlacementOp::Diag(lo, hi) => {
        Emitter::<MiniLexer<'_>, TestErr>::lexer_error(&mut sink, span(lo, hi), MiniErr)
          .expect("verbose collects");
      }
      PlacementOp::Mark => {
        let _abandoned = sink.cst_mark();
      }
    }
  }
  if partial {
    sink.finish_partial(K_ROOT).0
  } else {
    sink.finish(K_ROOT).0
  }
}

/// Every `Gap` token's position in the tree, as `Root>Node>List:"!"`. Appending a root-level
/// token at the very end cannot change any of these strings — it adds a *later* sibling and
/// re-parents nothing — so an append pair that disagrees here has moved a gap.
fn gap_ancestry(green: &rowan::GreenNode) -> std::vec::Vec<std::string::String> {
  fn walk(
    node: &rowan::SyntaxNode<RawLang>,
    path: &mut std::vec::Vec<&'static str>,
    out: &mut std::vec::Vec<std::string::String>,
  ) {
    path.push(kind_name(node.kind()));
    for child in node.children_with_tokens() {
      match child {
        rowan::NodeOrToken::Node(inner) => walk(&inner, path, out),
        rowan::NodeOrToken::Token(token) => {
          if token.kind() == K_GAP {
            out.push(std::format!("{}:{:?}", path.join(">"), token.text()));
          }
        }
      }
    }
    path.pop();
  }
  let mut out = std::vec::Vec::new();
  walk(&tree(green.clone()), &mut std::vec::Vec::new(), &mut out);
  out
}

/// The corpus both laws run over: `(label, source, script)`. Every shape the placement cells
/// above state in prose is here, plus the orderings none of them thought to write — a
/// diagnostic on either side of a close, an abandoned checkpoint after one, adjacent closes,
/// a leading run, a run with no committed token anywhere.
fn placement_corpus() -> std::vec::Vec<(&'static str, &'static str, std::vec::Vec<PlacementOp>)> {
  use PlacementOp::{Diag, Finish, Mark, Start, Tok};
  std::vec![
    (
      "trailing, refusal inside the node",
      "a!",
      std::vec![Start(K_NODE), Tok(b'a', 0, 1), Diag(1, 2), Finish(K_NODE)]
    ),
    (
      "trailing, refusal after the close",
      "a!",
      std::vec![Start(K_NODE), Tok(b'a', 0, 1), Finish(K_NODE), Diag(1, 2)]
    ),
    (
      "trailing, abandoned checkpoint after the close",
      "a!",
      std::vec![
        Start(K_NODE),
        Tok(b'a', 0, 1),
        Diag(1, 2),
        Finish(K_NODE),
        Mark
      ]
    ),
    (
      "mid-stream, token settles inside the node",
      "a!b",
      std::vec![
        Start(K_NODE),
        Tok(b'a', 0, 1),
        Diag(1, 2),
        Tok(b'b', 2, 3),
        Finish(K_NODE)
      ]
    ),
    (
      "mid-stream, token settles at the root",
      "a!b",
      std::vec![
        Start(K_NODE),
        Tok(b'a', 0, 1),
        Finish(K_NODE),
        Diag(1, 2),
        Tok(b'b', 2, 3)
      ]
    ),
    (
      "trailing, nested, refusal before the inner close",
      "a!",
      std::vec![
        Start(K_NODE),
        Start(K_LIST),
        Tok(b'a', 0, 1),
        Diag(1, 2),
        Finish(K_LIST),
        Finish(K_NODE)
      ]
    ),
    (
      "trailing, nested, refusal between the two closes",
      "a!",
      std::vec![
        Start(K_NODE),
        Start(K_LIST),
        Tok(b'a', 0, 1),
        Finish(K_LIST),
        Diag(1, 2),
        Finish(K_NODE)
      ]
    ),
    (
      "trailing, two root children, refusal inside the last",
      "ab!",
      std::vec![
        Start(K_NODE),
        Tok(b'a', 0, 1),
        Finish(K_NODE),
        Start(K_LIST),
        Tok(b'b', 1, 2),
        Diag(2, 3),
        Finish(K_LIST)
      ]
    ),
    (
      "trailing, two root children, refusal after the last close",
      "ab!",
      std::vec![
        Start(K_NODE),
        Tok(b'a', 0, 1),
        Finish(K_NODE),
        Start(K_LIST),
        Tok(b'b', 1, 2),
        Finish(K_LIST),
        Diag(2, 3)
      ]
    ),
    (
      "trailing, the root's last child is a token",
      "ab!",
      std::vec![
        Start(K_NODE),
        Tok(b'a', 0, 1),
        Finish(K_NODE),
        Tok(b'b', 1, 2),
        Diag(2, 3)
      ]
    ),
    (
      "trailing, the root has no children",
      "!",
      std::vec![Diag(0, 1)]
    ),
    (
      "no committed token, refusal before the node opens",
      "ab",
      std::vec![Diag(0, 2), Start(K_NODE), Finish(K_NODE)]
    ),
    (
      "no committed token, refusal inside the node",
      "ab",
      std::vec![Start(K_NODE), Diag(0, 2), Finish(K_NODE)]
    ),
    (
      "leading run before the first token",
      "!b",
      std::vec![Diag(0, 1), Start(K_NODE), Tok(b'b', 1, 2), Finish(K_NODE)]
    ),
    (
      "leading and trailing runs around one token",
      "!b?",
      std::vec![
        Start(K_NODE),
        Diag(0, 1),
        Tok(b'b', 1, 2),
        Diag(2, 3),
        Finish(K_NODE)
      ]
    ),
    (
      "a frame that opens and closes over no token at all",
      "a!",
      std::vec![
        Start(K_NODE),
        Tok(b'a', 0, 1),
        Diag(1, 2),
        Finish(K_NODE),
        Start(K_LIST),
        Finish(K_LIST)
      ]
    ),
    (
      "an unbalanced stream, for the tolerant door",
      "ab",
      std::vec![Start(K_NODE), Tok(b'a', 0, 1)]
    ),
  ]
}

/// **Law 1 — nothing that follows a run can move it.** For every stream in the corpus, appending
/// one root-level token that starts exactly where the source ended must leave every gap in the
/// node it was already in.
///
/// A hand-written "mid-stream twin" tends to be a *different parse* rather than the same one
/// continued, so the twin agrees while the append does not. Here the twin is
/// `ops.push(Tok(len, len + 1))` and cannot be anything else.
///
/// Only the `Ok`/`Ok` pairs are compared: appending a token can legitimately change whether the
/// **zero-token wall** fires, and that is a coverage verdict, not a placement one.
///
/// Teeth (measured): holding the close unless the next event drives the builder, and holding it
/// until the next event of any kind, both red this cell, each on `trailing, refusal inside the
/// node` first. Tiling at the revealing token and never releasing the close leave it green, and
/// that is the division of labour: this cell says a rule must be *consistent*, and the shape
/// cells above say **which** consistent rule.
#[test]
fn appending_a_token_never_moves_a_gap() {
  for (label, src, ops) in placement_corpus() {
    for partial in [false, true] {
      let short = placement_drive(src, &ops, partial);
      let long_src = std::format!("{src}x");
      let mut long_ops = ops.clone();
      long_ops.push(PlacementOp::Tok(b'x', src.len(), src.len() + 1));
      let long = placement_drive(&long_src, &long_ops, partial);
      if let (Ok(short), Ok(long)) = (&short, &long) {
        assert_eq!(
          gap_ancestry(short),
          gap_ancestry(long),
          "{label} (partial={partial}): appending a token moved a gap\n  \
           without it: {}\n  with it:    {}",
          shape(short),
          shape(long)
        );
        assert_eq!(text(short.clone()), src, "{label}: losslessness, short");
        assert_eq!(text(long.clone()), long_src, "{label}: losslessness, long");
      }
    }
  }
}

/// **Law 2 — a hoisting diagnostic cannot move a run either.** For every stream in the corpus,
/// moving each `emit_lexer_error` to every other slot must produce the byte-identical green
/// tree.
///
/// This is not a hygiene property, it is a correctness one. A prefilled lookahead cache emits
/// the lexer errors it crosses *when it crosses them*, so prefetching moves such a diagnostic
/// earlier in the event stream — `input_ref`'s cache-transparency matrix states exactly that,
/// and its `Emission::is_lexer_class` exists to say that a prefill can hoist only that class.
/// The token event stream is invariant under prefill; the diagnostic stream is not. So the
/// variants below are one parse under different peek schedules, and if the tree moved, the CST
/// would be a function of how far the caller happened to look ahead.
///
/// Teeth (measured): holding a root child's close and releasing it at the next event whatever it is
/// reds this cell, first on `trailing, refusal inside the node` with the diagnostic moved from slot
/// 2 to slot 3: the `Diag` released the hold, so which side of the close it fell on decided the
/// tree. It is the **only** mutation in the battery that reds this cell. Skipping `Diag` when
/// deciding whether a close is last leaves it green, and law 1 above is what catches that one
/// instead.
#[test]
fn hoisting_a_lexer_error_never_moves_a_gap() {
  for (label, src, ops) in placement_corpus() {
    for partial in [false, true] {
      let Ok(baseline) = placement_drive(src, &ops, partial) else {
        continue;
      };
      for from in 0..ops.len() {
        if !matches!(ops[from], PlacementOp::Diag(..)) {
          continue;
        }
        for to in 0..ops.len() {
          if to == from {
            continue;
          }
          let mut moved = ops.clone();
          let diag = moved.remove(from);
          moved.insert(to, diag);
          let other = placement_drive(src, &moved, partial).unwrap_or_else(|err| {
            std::panic!("{label}: hoisting a diagnostic broke the parse: {err:?}")
          });
          assert_eq!(
            baseline,
            other,
            "{label} (partial={partial}): moving the diagnostic from slot {from} to {to} \
             changed the tree\n  before: {}\n  after:  {}",
            shape(&baseline),
            shape(&other)
          );
        }
      }
    }
  }
}

/// Both doors agree on a **balanced** stream: `finish_partial` is the tolerant door for
/// *incompleteness*, and a balanced stream is not incomplete, so it must not get a different
/// tree. Pinned because the tail's placement is now decided in the walk rather than after it,
/// and the walk is shared.
#[test]
fn finish_partial_places_a_balanced_trailing_gap_exactly_as_finish_does() {
  let balanced = |sink: &mut VerboseSink<'_>| {
    sink.cst_start(K_NODE);
    sink.record_token(&MiniTok(b'a'), &span(0, 1));
    Emitter::<MiniLexer<'_>, TestErr>::lexer_error(sink, span(1, 2), MiniErr)
      .expect("verbose collects");
    sink.cst_finish(K_NODE);
  };

  let mut sink = verbose_sink("a!");
  balanced(&mut sink);
  let (strict, _emitter) = sink.finish(K_ROOT);

  let mut sink = verbose_sink("a!");
  balanced(&mut sink);
  let (tolerant, _emitter) = sink.finish_partial(K_ROOT);

  let strict = strict.expect("balanced and explained");
  let tolerant = tolerant.expect("balanced and explained");
  assert_eq!(shape(&strict), r#"Root[Node[Tok"a" Gap"!"]]"#);
  assert_eq!(
    strict, tolerant,
    "the tooling door relaxes incompleteness, not placement: a balanced stream has one tree"
  );
}

/// Where a trailing gap lands when `finish_partial` is called with a node still open. Here the
/// run *does* trail a token — `a`, inside the open `K_NODE` — so the ordinary clause already
/// answers it.
///
/// The end-of-walk tiling that the doc calls the innermost-open-node case is the **fallback**
/// clause, and it is reachable through this door alone: a run no token precedes, tiled before
/// the loop that closes the open frames, so rowan appends it to whatever node is still open.
/// `finish` never sees that shape — an unbalanced stream is refused outright — and the second
/// half below is it.
///
/// Teeth (measured): tiling a leading run at the start of the walk instead yields
/// `Root[Gap"ab" Node[List[]]]`, putting the run outside both open frames.
#[test]
fn finish_partial_trailing_gap_tiles_into_the_innermost_open_node() {
  let mut sink = verbose_sink("ab");
  sink.cst_start(K_NODE);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  // `K_NODE` is deliberately never finished, and `b` at [1,2) is an uncovered trailing gap.
  let (green, _emitter) = sink.finish_partial(K_ROOT);
  let root = tree(green.expect("finish_partial tolerates the open node and tiles the tail"));

  // The root's only child is the open node — the gap did NOT tile beside it.
  let top: std::vec::Vec<u16> = root.children_with_tokens().map(|el| el.kind()).collect();
  assert_eq!(
    top,
    std::vec![K_NODE],
    "the trailing gap must not be a child of the root while a node is open",
  );

  // It tiled inside the innermost open node, after that node's own token.
  let inner = root
    .first_child()
    .expect("the open node survives as a node");
  let kinds: std::vec::Vec<u16> = inner.children_with_tokens().map(|el| el.kind()).collect();
  assert_eq!(
    kinds,
    std::vec![K_TOK, K_GAP],
    "the trailing gap tiles into the innermost OPEN node, not the root",
  );

  // Losslessness holds either way — which is why placement needed its own pin.
  assert_eq!(root.text().to_string(), "ab");

  // The fallback clause, which only this door can reach: no committed token at all, two frames
  // open. The run trails nothing, so it tiles at the end of the walk — and the walk ends with
  // `K_LIST` open, so `K_LIST` gets it rather than the root.
  let mut sink = verbose_sink("ab");
  sink.cst_start(K_NODE);
  sink.cst_start(K_LIST);
  let (green, _emitter) = sink.finish_partial(K_ROOT);
  assert_eq!(
    shape(&green.expect("the tooling door tiles the un-diagnosed run")),
    r#"Root[Node[List[Gap"ab"]]]"#,
    "the innermost OPEN node takes a run no token precedes"
  );
}

/// The gap-coverage law at the mechanism level (the partial-drop signature the zero-token
/// wall cannot see): tokens `a` and `c` survive over `"abc"` but the `b` at `[1, 2)` was
/// dropped and no lexer error covers it. `finish` refuses the unexplained gap with the exact
/// dropped span; `finish_partial` — the tooling door — tiles it instead. A gap a lexer error
/// *does* cover stays legal under `finish` (the round-trip oracle above is that green case).
#[test]
fn uncovered_gap_refused_by_finish_tiled_by_partial() {
  let dropped_b = |sink: &mut VerboseSink<'_>| {
    sink.record_token(&MiniTok(b'a'), &span(0, 1));
    sink.record_token(&MiniTok(b'c'), &span(2, 3)); // the `b` at [1,2) never settled
  };

  // The success door refuses the unexplained gap, naming exactly the dropped byte range.
  let mut sink = verbose_sink("abc");
  dropped_b(&mut sink);
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("a dropped committed token is an unexplained gap"),
    FinishError::UncoveredGap { start: 1, end: 2 }
  );

  // The tooling door tolerates the incompleteness and tiles it — the round trip still holds.
  let mut sink = verbose_sink("abc");
  dropped_b(&mut sink);
  let (green, _emitter) = sink.finish_partial(K_ROOT);
  assert_eq!(
    text(green.expect("finish_partial tiles the uncovered gap")),
    "abc"
  );
}

/// Leading and trailing uncovered bytes tile too — **when a recorded lexer error explains
/// them**. Here the lexer refused the leading and trailing bytes (diagnostics, no tokens),
/// so both tile as gaps around the one committed token and the round trip holds. An
/// *un*explained leading/trailing gap is the `UncoveredGap` refusal, covered separately.
#[test]
fn leading_and_trailing_gaps_tile() {
  let mut sink = verbose_sink("abc");
  Emitter::<MiniLexer<'_>, TestErr>::lexer_error(&mut sink, span(0, 1), MiniErr)
    .expect("verbose collects");
  sink.record_token(&MiniTok(b'b'), &span(1, 2));
  Emitter::<MiniLexer<'_>, TestErr>::lexer_error(&mut sink, span(2, 3), MiniErr)
    .expect("verbose collects");
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    text(green.expect("error-covered leading and trailing gaps tile")),
    "abc"
  );
}

/// An empty buffer over an empty source is a bare root; over a nonempty source the whole
/// span is one *unexplained* gap — `finish` refuses it (nothing covers those bytes),
/// `finish_partial` tiles it (the tooling door).
#[test]
fn empty_buffer_finishes() {
  let (green, _emitter) = verbose_sink("").finish(K_ROOT);
  assert_eq!(text(green.expect("bare root")), "");

  let (green, _emitter) = verbose_sink("xy").finish(K_ROOT);
  assert_eq!(
    green.expect_err("nothing covers the source"),
    FinishError::UncoveredGap { start: 0, end: 2 }
  );

  let (green, _emitter) = verbose_sink("xy").finish_partial(K_ROOT);
  assert_eq!(text(green.expect("the tooling door tiles it")), "xy");
}

/// The token-channel wall, at the mechanism level: a *balanced* stream that builds
/// structure without one committed token over a nonempty source is the
/// half-forwarding-wrapper signature (structuring forwarded, `Emitter::commit_token`
/// inherited as the core no-op) — refused by `finish` AND `finish_partial` alike, never
/// dressed up by gap tiling as a plausible tree. The driven regression is
/// `half_forwarding_wrapper_is_refused_at_finish` in `tests/parser_node.rs`.
#[test]
fn balanced_structure_without_tokens_is_refused() {
  let mut sink = verbose_sink("ab");
  sink.cst_start(K_NODE);
  sink.cst_finish(K_NODE);
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("structure without tokens over a nonempty source"),
    FinishError::StructureWithoutTokens
  );

  // The retro-wrap flavour of the same shape (a spent mark, still no token).
  let mut sink = verbose_sink("ab");
  let mark = sink.cst_mark();
  sink.cst_start_at(mark, K_WRAP);
  sink.cst_finish(K_WRAP);
  let (green, _emitter) = sink.finish_partial(K_ROOT);
  assert_eq!(
    green.expect_err("the wall holds through the partial door too — the stream is balanced"),
    FinishError::StructureWithoutTokens
  );
}

/// The wall's exact boundary, so it can never overfire: an **empty source** makes a
/// token-less node legal (there was nothing to consume), a token-less stream with **no
/// structure** is an unexplained gap `finish` refuses but `finish_partial` tiles, and an
/// **aborted** stream with open nodes keeps its `finish_partial` door (the open nodes are
/// the abort witness).
#[test]
fn token_channel_wall_boundaries() {
  // Empty source: a token-less node is a legitimate empty match.
  let mut sink = verbose_sink("");
  sink.cst_start(K_NODE);
  sink.cst_finish(K_NODE);
  let (green, _emitter) = sink.finish(K_ROOT);
  let root = tree(green.expect("nothing to consume, nothing severed"));
  assert_eq!(root.first_child().expect("Root[Node]").kind(), K_NODE);

  // No structure and no tokens over a nonempty source: the wall stays silent (nothing was
  // built), but every byte is unexplained — the gap-coverage law refuses it, while the
  // tooling door tiles it.
  let (green, _emitter) = verbose_sink("ab").finish(K_ROOT);
  assert_eq!(
    green.expect_err("an unexplained gap, not the honest tree"),
    FinishError::UncoveredGap { start: 0, end: 2 }
  );
  let (green, _emitter) = verbose_sink("ab").finish_partial(K_ROOT);
  assert_eq!(text(green.expect("the partial door tiles it")), "ab");

  // Aborted before the first settle, open node standing: the partial door still opens —
  // the imbalance is the abort witness the wall exempts.
  let mut sink = verbose_sink("ab");
  sink.cst_start(K_NODE);
  let (green, _emitter) = sink.finish_partial(K_ROOT);
  assert_eq!(
    text(green.expect("the abort shape keeps its tooling door")),
    "ab"
  );
}

/// The wall's **lossless** boundary: a token-free parse whose every source byte a recorded
/// lexer error explains is an honest parse of unlexable bytes, not a severed token channel.
///
/// This is the shape a lossless grammar produces for a source with nothing lexable in it —
/// `"unterminated` in an editor buffer — because its root production opens the document node
/// before it can know whether any token follows. The wall used to refuse it, which made a
/// half-typed string a materialization failure and, one `expect` upstream, a crash.
///
/// The two halves are the whole of the distinction the wall now draws, over the *same*
/// zero-token structure and the *same* nonempty source: with the covering error the tree is
/// honest and tiles, without it the bytes are unexplained and the wall fires. Deleting the
/// `first_uncovered_gap` test reds the first half; deleting the wall reds the second.
#[test]
fn structure_without_tokens_is_legal_where_a_lexer_error_explains_every_byte() {
  // Explained: one error over the whole source, one open-then-closed node, no tokens.
  let mut sink = verbose_sink("ab");
  Emitter::<MiniLexer<'_>, TestErr>::lexer_error(&mut sink, span(0, 2), MiniErr)
    .expect("verbose collects");
  sink.cst_start(K_NODE);
  sink.cst_finish(K_NODE);
  let (green, _emitter) = sink.finish(K_ROOT);
  let green = green.expect("the lexer refused every byte and said so — an honest tree");
  assert_eq!(text(green.clone()), "ab", "every byte tiles as a gap");
  assert_eq!(
    shape(&green),
    r#"Root[Node[] Gap"ab"]"#,
    "the node the grammar opened must survive — beside the tile, since a run that no committed \
     token precedes has nothing to trail and stays at the root"
  );

  // Unexplained: the identical stream minus the diagnostic is the severed channel, and the
  // wall still names it precisely rather than deferring to the gap-coverage law.
  let mut sink = verbose_sink("ab");
  sink.cst_start(K_NODE);
  sink.cst_finish(K_NODE);
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("nothing explains these bytes"),
    FinishError::StructureWithoutTokens
  );

  // Partially explained is still the severed channel: one byte with no covering error is
  // enough, and the wall — not `UncoveredGap` — is what reports it.
  let mut sink = verbose_sink("ab");
  Emitter::<MiniLexer<'_>, TestErr>::lexer_error(&mut sink, span(0, 1), MiniErr)
    .expect("verbose collects");
  sink.cst_start(K_NODE);
  sink.cst_finish(K_NODE);
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("byte 1 is unexplained"),
    FinishError::StructureWithoutTokens
  );
}

/// A fatal abort leaves open nodes: `finish` refuses with the open count;
/// `finish_partial` closes them (the explicit apollo-style opt-in) and the round-trip
/// law still holds on the partial tree.
#[test]
fn unclosed_nodes_refuse_finish_but_finish_partial_closes() {
  let mut sink = verbose_sink("a");
  sink.cst_start(K_NODE);
  sink.cst_start(K_LIST);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("open nodes refuse the total finish"),
    FinishError::UnclosedNodes { open: 2 }
  );

  let mut sink = verbose_sink("a");
  sink.cst_start(K_NODE);
  sink.cst_start(K_LIST);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  let (green, _emitter) = sink.finish_partial(K_ROOT);
  let green = green.expect("the partial opt-in closes the open nodes");
  assert_eq!(text(green.clone()), "a");
  let root = tree(green);
  let node = root.first_child().expect("Root[Node[..]]");
  assert_eq!(node.kind(), K_NODE);
  assert_eq!(node.first_child().expect("Node[List[..]]").kind(), K_LIST);
}

/// A mapper that leaks the reserved kind is refused in every build, before a tree holds it: the
/// mapper runs when the tree is made.
#[test]
fn a_mapper_that_leaks_the_reserved_kind_is_refused_in_every_build() {
  fn bad_map(_: u8, _: &str) -> u16 {
    TOMBSTONE
  }
  let profile = CstProfile::new(bad_map, KindValidator::new(in_kind_space), K_ERR, K_GAP);
  for partial in [false, true] {
    let mut sink: VerboseSink<'_> = sink_over("a", Verbose::new(), profile);
    sink.record_token(&MiniTok(b'a'), &span(0, 1));
    let (green, _emitter) = if partial {
      sink.finish_partial(K_ROOT)
    } else {
      sink.finish(K_ROOT)
    };
    assert_eq!(green, Err(FinishError::ReservedKind { index: 0 }));
  }
}

/// Overlapping and non-monotone token spans are refused — the no-duplication half of the
/// round-trip law (a double emission cannot silently duplicate text).
#[test]
fn overlapping_spans_are_refused() {
  let mut sink = verbose_sink("abc");
  sink.record_token(&MiniTok(b'a'), &span(0, 2));
  sink.record_token(&MiniTok(b'b'), &span(1, 3));
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("overlap is a hard error"),
    FinishError::OverlappingSpans { index: 1 }
  );
}

/// A span the source cannot slice (beyond its end) is refused: the events and the source
/// disagree and no tree should pretend otherwise.
#[test]
fn span_out_of_bounds_is_refused() {
  let mut sink = verbose_sink("ab");
  sink.record_token(&MiniTok(b'a'), &span(0, 5));
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("events and source must agree"),
    FinishError::SpanOutOfBounds { index: 0 }
  );
}

/// A wrap that crosses a node boundary (mark taken inside a node, completed after the
/// node closed) is refused — the hoisted open would otherwise steal the enclosing
/// node's finish.
#[test]
fn improper_wrap_across_a_node_boundary_is_refused() {
  let mut sink = verbose_sink("a");
  sink.cst_start(K_NODE);
  let mark = sink.cst_mark();
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.cst_finish(K_NODE); // closes K_NODE — the mark is now interior to a closed node
  sink.cst_start_at(mark, K_WRAP);
  sink.cst_finish(K_WRAP);
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("a wrap cannot cross a node boundary"),
    FinishError::ImproperWrap {
      start_at: 4,
      finish: 3
    }
  );
}

/// L1c pinned: the pratt double-wrap — same-target StartAts open in reverse buffer
/// order, so `1+2+3` replays as Bin(Bin(1,+,2),+,3).
#[test]
fn pratt_double_wrap_replays_inside_out() {
  let mut sink = verbose_sink("1+2+3");
  let mark = sink.cst_mark();
  sink.record_token(&MiniTok(b'1'), &span(0, 1));
  sink.record_token(&MiniTok(b'+'), &span(1, 2));
  sink.record_token(&MiniTok(b'2'), &span(2, 3));
  sink.cst_start_at(mark, K_WRAP); // fold 1: Bin[1,+,2]
  sink.cst_finish(K_WRAP);
  sink.record_token(&MiniTok(b'+'), &span(3, 4));
  sink.record_token(&MiniTok(b'3'), &span(4, 5));
  sink.cst_start_at(mark, K_WRAP); // fold 2: the OUTER Bin
  sink.cst_finish(K_WRAP);

  let (green, _emitter) = sink.finish(K_ROOT);
  let green = green.expect("the double wrap is balanced");
  assert_eq!(text(green.clone()), "1+2+3");
  let root = tree(green);
  let outer = root.first_child().expect("Root[Bin]");
  assert_eq!(outer.kind(), K_WRAP);
  assert_eq!(outer.text().to_string(), "1+2+3");
  let inner = outer.first_child().expect("Bin[Bin[..],+,3]");
  assert_eq!(inner.kind(), K_WRAP);
  assert_eq!(inner.text().to_string(), "1+2");
}

/// Two wraps on ONE target, closed by two kind-carrying finishes: both are accepted, and the
/// tree is `K_NODE[K_WRAP[tok]]`.
///
/// This is the cell that fixes the order the kind check has to agree with. Same-target wraps
/// are hoisted to the target and opened **newest-first**, so the LAST-declared wrap is the
/// OUTER node and the first `cst_finish` closes the FIRST-declared one. An identity check
/// derived from the emission-order suffix would expect the opposite pairing and refuse this
/// legal history — which is exactly why `Sink::cst_finish` carries no emit-time kind assert.
///
/// Falsified by: a `MismatchedFinish` (the check read the order backwards), or a tree with
/// `K_WRAP` outside `K_NODE`.
#[test]
fn two_wraps_on_one_target_close_in_materialization_order() {
  let mut sink = verbose_sink("a");
  let mark = sink.cst_mark();
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.cst_start_at(mark, K_WRAP); // declared first  → the INNER node
  sink.cst_start_at(mark, K_NODE); // declared second → the OUTER node
  sink.cst_finish(K_WRAP);
  sink.cst_finish(K_NODE);

  let (green, _emitter) = sink.finish(K_ROOT);
  let green = green.expect("both closes match the frames they land on");
  assert_eq!(text(green.clone()), "a");
  let root = tree(green);
  let outer = root.first_child().expect("Root[Node]");
  assert_eq!(outer.kind(), K_NODE, "the later wrap is the outer node");
  let inner = outer.first_child().expect("Node[Wrap]");
  assert_eq!(inner.kind(), K_WRAP);
  assert_eq!(inner.text().to_string(), "a");
}

/// F-A3 at the tree: the declined wrap leaves no trace — the retry's tree is exactly the
/// straight tree, gap-tiled over the byte the abandoned branch had consumed.
#[test]
fn declined_wrap_leaves_the_retry_tree_pristine() {
  let mut sink = verbose_sink("abd");
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  let mark = sink.cst_mark();
  sink.record_token(&MiniTok(b'b'), &span(1, 2));
  let ckp = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  sink.cst_start_at(mark, K_WRAP);
  sink.record_token(&MiniTok(b'c'), &span(2, 3));
  sink.cst_finish(K_WRAP);
  rewind(&mut sink, ckp);

  // The retry consumes a different shape.
  sink.cst_start(K_LIST);
  sink.record_token(&MiniTok(b'd'), &span(2, 3));
  sink.cst_finish(K_LIST);

  let (green, _emitter) = sink.finish(K_ROOT);
  let green = green.expect("the retry timeline is clean");
  assert_eq!(text(green.clone()), "abd");
  let root = tree(green);
  let kinds: std::vec::Vec<u16> = root.children_with_tokens().map(|el| el.kind()).collect();
  assert_eq!(
    kinds,
    std::vec![K_TOK, K_TOK, K_LIST],
    "no wrap node survives the decline (F-A3's steal is unrepresentable)"
  );
}

/// Backtrack equivalence, seed form: a straight drive and a decline-then-retry drive of
/// the same final timeline materialize byte-identical green trees.
#[test]
fn backtrack_equivalence_yields_identical_green_trees() {
  let drive = |sink: &mut VerboseSink<'_>| {
    sink.cst_start(K_NODE);
    sink.record_token(&MiniTok(b'a'), &span(0, 1));
    sink.record_token(&MiniTok(b'b'), &span(1, 2));
    sink.cst_finish(K_NODE);
  };

  let mut straight = verbose_sink("ab");
  drive(&mut straight);
  let (straight_green, _emitter) = straight.finish(K_ROOT);

  let mut backtracked = verbose_sink("ab");
  let ckp = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut backtracked);
  backtracked.cst_start(K_LIST);
  backtracked.record_token(&MiniTok(b'a'), &span(0, 1));
  rewind(&mut backtracked, ckp);
  drive(&mut backtracked);
  let (backtracked_green, _emitter) = backtracked.finish(K_ROOT);

  assert_eq!(
    straight_green.expect("straight"),
    backtracked_green.expect("backtracked"),
    "same final timeline, byte-identical green tree"
  );
}

/// Diag slots and unwrapped tombstones are invisible to the tree, and the inner emitter
/// comes back with its diagnostics intact.
#[test]
fn diag_slots_and_inert_tombstones_are_invisible() {
  let mut sink = verbose_sink("a");
  let _unspent = sink.cst_mark();
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  emit_error(&mut sink, 0, 7);
  let (green, emitter) = sink.finish(K_ROOT);
  let green = green.expect("marks and diag slots are structural silence");
  assert_eq!(text(green.clone()), "a");
  let root = tree(green);
  assert_eq!(
    root.children_with_tokens().count(),
    1,
    "one token, nothing else"
  );
  assert_eq!(
    emitter.errors().count(),
    1,
    "the diagnostics survive materialization"
  );
}

/// Closes `depth` enclosing nodes through the handle's emitter — the valid closes whose
/// depth a wrong rewind would corrupt.
fn close_open_nodes(sink: &mut VerboseSink<'_>, depth: usize) {
  for _ in 0..depth {
    CstEmitter::<MiniLexer<'_>, TestErr>::cst_finish(sink, K_NODE);
  }
}

/// A diagnostic that starts strictly *after* the tiling cursor must not let the run before it
/// escape untiled: the tree stays lossless, and the unexplained prefix is still named as the
/// leftmost run.
///
/// Teeth: implement the `Diag` arm as `[max(covered, start), end)` (tile == licence) and
/// the text becomes `"acde"` — `tree.text() != source`, losslessness gone — with the
/// refusal moving to `UncoveredGap { start: 3, end: 4 }`.
#[test]
fn diag_starting_after_covered_keeps_the_tree_lossless() {
  // H1: source "abcde", events Token[0,1) · Diag[2,3) · Token[4,5).
  let h1 = |sink: &mut VerboseSink<'_>| {
    sink.record_token(&MiniTok(b'a'), &span(0, 1));
    Emitter::<MiniLexer<'_>, TestErr>::lexer_error(sink, span(2, 3), MiniErr)
      .expect("verbose collects");
    sink.record_token(&MiniTok(b'e'), &span(4, 5));
  };

  let mut sink = verbose_sink("abcde");
  h1(&mut sink);
  let (green, _emitter) = sink.finish_partial(K_ROOT);
  assert_eq!(
    text(green.expect("the tooling door tiles every gap")),
    "abcde",
    "no source byte may be skipped by the Diag arm"
  );

  let mut sink = verbose_sink("abcde");
  h1(&mut sink);
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("byte [1,2) is covered by no token and named by no diagnostic"),
    FinishError::UncoveredGap { start: 1, end: 2 }
  );
}

/// A diagnostic absorbing to the source end still leaves an earlier dropped committed token refused
/// — the tile and the licence are different intervals, and only the licence may explain a byte.
///
/// Teeth: with tile == licence this returns **`Ok`** with text `"acd"` — a dropped
/// committed token silently materialized, the crate's worst failure class.
#[test]
fn diag_absorbing_to_source_end_still_refuses_the_dropped_token() {
  // H2: source "abcd", events Token[0,1) · Diag[2,4).
  let h2 = |sink: &mut VerboseSink<'_>| {
    sink.record_token(&MiniTok(b'a'), &span(0, 1));
    Emitter::<MiniLexer<'_>, TestErr>::lexer_error(sink, span(2, 4), MiniErr)
      .expect("verbose collects");
  };

  let mut sink = verbose_sink("abcd");
  h2(&mut sink);
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("byte [1,2) is explained by nothing"),
    FinishError::UncoveredGap { start: 1, end: 2 }
  );

  let mut sink = verbose_sink("abcd");
  h2(&mut sink);
  let (green, _emitter) = sink.finish_partial(K_ROOT);
  assert_eq!(
    text(green.expect("the tooling door tiles it")),
    "abcd",
    "losslessness holds through the absorbing diagnostic"
  );
}

/// `UncoveredGap` keeps its precedence: it is latched during the walk and consumed at the END of
/// it, so every in-walk wall and the balance wall still answer first.
///
/// Teeth: refuse in-walk at the token instead of latching, and all three cells become
/// `UncoveredGap { start: 0, end: 1 }`.
#[test]
fn uncovered_gap_keeps_its_error_precedence() {
  // (A) an unclosed node outranks the uncovered gap.
  let mut sink = verbose_sink("abc");
  sink.cst_start(K_NODE);
  sink.record_token(&MiniTok(b'b'), &span(1, 2));
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("balance is checked before the gap latch is consumed"),
    FinishError::UnclosedNodes { open: 1 }
  );

  // (B) a later overlapping token span outranks it.
  let mut sink = verbose_sink("abc");
  sink.record_token(&MiniTok(b'b'), &span(1, 2)); // reveals the unexplained gap [0,1)
  sink.record_token(&MiniTok(b'a'), &span(0, 1)); // index 1: non-monotone
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("the in-walk span wall answers first"),
    FinishError::OverlappingSpans { index: 1 }
  );

  // (C) a later out-of-bounds token span outranks it.
  let mut sink = verbose_sink("abc");
  sink.record_token(&MiniTok(b'b'), &span(1, 2)); // reveals the unexplained gap [0,1)
  sink.record_token(&MiniTok(b'c'), &span(2, 99)); // index 1: past the source end
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("the in-walk bounds wall answers first"),
    FinishError::SpanOutOfBounds { index: 1 }
  );
}

/// A partially explained run names the exact span — the leftmost byte that no committed token
/// covers and no diagnostic span covers, with the end at the first licence that begins after it.
///
/// Teeth: a bare `[covered, end)` tile with no separate licence names nothing here and
/// returns `Ok`.
#[test]
fn partially_explained_run_names_todays_span() {
  // "abcdef" / Token[0,1) · Diag[3,4) · Token[5,6): [1,3) is unexplained, [3,4) is named.
  let h = |sink: &mut VerboseSink<'_>| {
    sink.record_token(&MiniTok(b'a'), &span(0, 1));
    Emitter::<MiniLexer<'_>, TestErr>::lexer_error(sink, span(3, 4), MiniErr)
      .expect("verbose collects");
    sink.record_token(&MiniTok(b'f'), &span(5, 6));
  };

  let mut sink = verbose_sink("abcdef");
  h(&mut sink);
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("[1,3) is covered by neither a token nor a diagnostic"),
    FinishError::UncoveredGap { start: 1, end: 3 }
  );

  let mut sink = verbose_sink("abcdef");
  h(&mut sink);
  let (green, _emitter) = sink.finish_partial(K_ROOT);
  assert_eq!(
    text(green.expect("the tooling door tiles the whole run")),
    "abcdef"
  );
}

/// A profile whose gap kind IS the reserved tombstone is a contradiction the sink could never
/// materialize (its own tiling would leak the reserved band), so it is refused where the
/// mistake is — at construction, in every build — and the message names the field.
///
/// Falsified by: no panic, or a panic that does not name `CstProfile.gap_kind`.
#[test]
#[should_panic(expected = "CstProfile.gap_kind")]
fn tombstone_gap_kind_refused_at_construction() {
  let _ = CstProfile::new(map_tok, KindValidator::accept_all(), K_ERR, TOMBSTONE);
}

/// The error-kind twin of the cell above: a recovery-hole wrap of the reserved kind would be
/// refused by the sink's own materialization, so the profile refuses it first.
///
/// Falsified by: no panic, or a panic that does not name `CstProfile.error_kind`.
#[test]
#[should_panic(expected = "CstProfile.error_kind")]
fn tombstone_error_kind_refused_at_construction() {
  let _ = CstProfile::new(map_tok, KindValidator::accept_all(), TOMBSTONE, K_GAP);
}

/// A diagnostic span is evidence — it is the one thing that licenses a gap tile — so a span
/// that does not slice the source is refused rather than clamped into range, through **both**
/// doors. The old clamp turned `0..99` over `"abc"` into `0..3`, which covered the dropped
/// byte and let the tree through.
///
/// The control is the point of the cell: without the diagnostic the same stream yields
/// `UncoveredGap { start: 0, end: 2 }`, so the refusal above is the span wall firing and not
/// the gap law firing for an unrelated reason.
///
/// Falsified by: an `Ok` tree from either door, an `UncoveredGap` where the malformed span is
/// present, or a control that does not reach `UncoveredGap`.
#[test]
fn malformed_diag_span_refused_by_both_doors() {
  let malformed = |sink: &mut VerboseSink<'_>| {
    // `0..99` over a 3-byte source: an end far past the source end.
    Emitter::<MiniLexer<'_>, TestErr>::lexer_error(sink, span(0, 99), MiniErr)
      .expect("verbose collects");
    sink.record_token(&MiniTok(b'c'), &span(2, 3));
  };

  let mut sink = verbose_sink("abc");
  malformed(&mut sink);
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("a span that cannot slice the source licenses nothing"),
    FinishError::InvalidDiagnosticSpan { index: 0 }
  );

  let mut sink = verbose_sink("abc");
  malformed(&mut sink);
  let (green, _emitter) = sink.finish_partial(K_ROOT);
  assert_eq!(
    green.expect_err("the tooling door tolerates incompleteness, not corruption"),
    FinishError::InvalidDiagnosticSpan { index: 0 }
  );

  // The control: the same dropped bytes, no diagnostic at all.
  let mut sink = verbose_sink("abc");
  sink.record_token(&MiniTok(b'c'), &span(2, 3));
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("the cell must not be passing for the wrong reason"),
    FinishError::UncoveredGap { start: 0, end: 2 }
  );
}

/// The extent projection on the **third** `REFERENT_IS_BYTES` backing. `str` and `[u8]` are
/// exercised by every cell above; `BStr` is not, and the extent half rests on it being
/// `#[repr(transparent)]` over `[u8]` so that `size_of_val` reads a byte length rather than a
/// struct size. That is a fact about someone else's type, so it is checked rather than assumed.
///
/// Falsifying output: a wrong extent. That would mean the seam compares a struct size against a
/// byte length for `BStr` sources, refusing or accepting on nonsense.
#[cfg(feature = "bstr_1")]
#[test]
fn bstr_projects_a_byte_extent_like_the_other_unsized_backings() {
  use crate::source::SourceIdentity;
  use bstr_1::ByteSlice;

  let buf = b"abcd";
  let full: &bstr_1::BStr = buf[..].as_bstr();
  let prefix: &bstr_1::BStr = buf[..2].as_bstr();

  assert_eq!(
    SourceIdentity::of(full).extent(),
    4,
    "BStr is repr(transparent) over [u8], so its extent is a byte length"
  );
  assert_eq!(SourceIdentity::of(prefix).extent(), 2);
  assert_eq!(
    SourceIdentity::of(full).addr(),
    SourceIdentity::of(prefix).addr(),
    "…and two BStr prefixes of one buffer still share an origin"
  );
  assert!(SourceIdentity::of(full).covers(SourceIdentity::of(prefix)));
  assert!(!SourceIdentity::of(prefix).covers(SourceIdentity::of(full)));
}

/// The materialized tree's own nesting depth, walked **iteratively**.
///
/// Deliberately not recursive: an oracle for a depth ceiling that itself recurses over the
/// tree is a second stack consumer inside the cell, and one that could abort on the very
/// input the cell exists to characterize is not an oracle.
fn green_depth(root: &rowan::GreenNode) -> usize {
  let mut deepest = 0usize;
  let mut stack: std::vec::Vec<(&rowan::GreenNodeData, usize)> = std::vec![(&**root, 1usize)];
  while let Some((node, at)) = stack.pop() {
    deepest = deepest.max(at);
    for child in node.children() {
      if let rowan::NodeOrToken::Node(inner) = child {
        stack.push((inner, at + 1));
      }
    }
  }
  deepest
}

/// A sink holding one straight chain of `opens` directly nested nodes around a single token.
fn nested_chain(src: &str, opens: usize) -> VerboseSink<'_> {
  let mut sink = verbose_sink(src);
  for _ in 0..opens {
    sink.cst_start(K_NODE);
  }
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  close_open_nodes(&mut sink, opens);
  sink
}

/// The wall, from both sides: a tree exactly at the ceiling materializes, and one level past
/// it is refused — through the strict door **and** through the tolerant one.
///
/// `finish_partial` refuses too, and that is the deliberate part. It tolerates *incompleteness*
/// — open nodes an aborted parse left behind — and the way it tolerates them is by closing
/// them, which for this stream would build exactly the tree being refused. A value that cannot
/// be dropped is not an incompleteness a tooling door can absorb.
#[test]
fn a_tree_at_the_ceiling_materializes_and_one_level_past_it_is_refused_at_both_doors() {
  // The synthetic root wrapper is one of the levels, so the events may open one fewer.
  let at_ceiling = crate::cst::MAX_TREE_DEPTH - 1;

  let (green, _emitter) = nested_chain("a", at_ceiling).finish(K_ROOT);
  let green = green.expect("a tree exactly at the ceiling is one rowan can still release");
  assert_eq!(
    green_depth(&green),
    crate::cst::MAX_TREE_DEPTH,
    "the accepted tree must sit exactly ON the ceiling, or the cell below is testing a \
     boundary one level away from the one that ships"
  );

  let too_deep = FinishError::TooDeep {
    depth: crate::cst::MAX_TREE_DEPTH as u64,
  };

  let (green, _emitter) = nested_chain("a", at_ceiling + 1).finish(K_ROOT);
  assert_eq!(
    green.expect_err("one level past the ceiling is refused, not returned"),
    too_deep
  );

  let (green, _emitter) = nested_chain("a", at_ceiling + 1).finish_partial(K_ROOT);
  assert_eq!(
    green.expect_err("and the tooling door refuses it too — this is not incompleteness"),
    too_deep,
    "finish_partial absorbs open nodes by closing them, which here would build the very tree \
     that cannot be dropped"
  );
}

/// **The stated minimum stack is a contract, so it is RUN rather than asserted.** Both
/// materialization outcomes, at the ceiling, on a thread of exactly
/// [`MIN_SUPPORTED_STACK`](crate::cst::MIN_SUPPORTED_STACK).
///
/// The second half is the one that needs saying. A refused materialization is still **holding
/// everything it built** — the walk refuses at the open that would cross the ceiling, so the
/// builder is carrying a completed subtree at the ceiling when the `Err` unwinds past it. A
/// ceiling that bounds only the accepted tree would have converted an abort into an abort, and
/// this cell is the difference between believing it does not and having run it.
///
/// **How this cell fails is not an assertion.** A drop that overruns the stack ABORTS — no
/// unwind, no panic, no `catch_unwind` — so a regression here kills the test binary rather than
/// printing a message. That is the only shape available for the property, and it is exactly why
/// the property cannot live in prose.
#[test]
fn both_materialization_outcomes_survive_the_ceiling_on_the_minimum_supported_stack() {
  let handle = std::thread::Builder::new()
    .stack_size(crate::cst::MIN_SUPPORTED_STACK)
    .spawn(|| {
      // The accepted tree, at the ceiling: built here, and dropped here.
      let at_ceiling = crate::cst::MAX_TREE_DEPTH - 1;
      let (green, _emitter) = nested_chain("a", at_ceiling).finish(K_ROOT);
      let green = green.expect("a tree at the ceiling materializes");
      assert_eq!(green_depth(&green), crate::cst::MAX_TREE_DEPTH);
      drop(green);

      // The REFUSED one, and the shape that matters: a completed chain at the ceiling is
      // already in the builder when a second chain crosses it, so the `Err` drops a tree the
      // full depth of the ceiling rather than a flat run of open frames.
      let mut sink = verbose_sink("a");
      for _ in 0..at_ceiling {
        sink.cst_start(K_NODE);
      }
      sink.record_token(&MiniTok(b'a'), &span(0, 1));
      close_open_nodes(&mut sink, at_ceiling);
      for _ in 0..crate::cst::MAX_TREE_DEPTH {
        sink.cst_start(K_NODE);
      }
      let (green, _emitter) = sink.finish(K_ROOT);
      assert_eq!(
        green.expect_err("the second chain crosses the ceiling"),
        FinishError::TooDeep {
          depth: crate::cst::MAX_TREE_DEPTH as u64,
        }
      );
    })
    .expect("the probe thread starts");
  handle
    .join()
    .expect("neither outcome may abort or panic on the stack this crate says it needs");
}

mod driven;
