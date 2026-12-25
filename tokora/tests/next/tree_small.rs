//! The cells about trees that stand among other suites: `tests/handler_coverage.rs`,
//! `tests/verbose_conformance.rs` and `tests/wapi_b.rs`.

use core::marker::PhantomData;

use crate::support::*;
use tokora::{
  error::TooFew,
  next::{
    Aside, CstEmitter, Lexer, Scan,
    cst::{CstProfile, KindValidator, LosslessContext, parse_lossless},
  },
};

// ── An emitter behind `&mut` ───────────────────────────────────────────────────

/// Counts what it is told: the calls of the diagnostics, and the events of a tree.
#[derive(Default)]
struct Tracking {
  calls: usize,
  cst_events: usize,
}

impl<'inp> Emitter<'inp, TestLexer<'inp>, E> for Tracking {
  type Mark = ();

  fn mark(&mut self) {}

  fn rewind(&mut self, _: &usize, (): ()) {}

  fn error(&mut self, _: SimpleSpan, _: E) -> Answer<'inp, TestLexer<'inp>, E> {
    self.calls += 1;
    Ok(())
  }

  fn lexer_error(&mut self, _: SimpleSpan, _: ()) -> Answer<'inp, TestLexer<'inp>, E> {
    self.calls += 1;
    Ok(())
  }

  fn token(&mut self, _: TokenKind, _: &usize, _: &usize) {
    self.cst_events += 1;
  }
}

impl<'inp> CstEmitter<'inp, TestLexer<'inp>, E> for Tracking {
  fn cst_start(&mut self, _: u16) -> tokora::next::cst::EventMark {
    self.cst_events += 1;
    inert()
  }

  fn cst_finish(&mut self, _: u16) {
    self.cst_events += 1;
  }

  fn cst_demote(&mut self, _: tokora::next::cst::EventMark, _: u16) {
    self.cst_events += 1;
  }

  fn cst_mark(&mut self) -> tokora::next::cst::EventMark {
    self.cst_events += 1;
    inert()
  }

  fn cst_start_at(&mut self, _: tokora::next::cst::EventMark, _: u16) {
    self.cst_events += 1;
  }
}

/// The mark that a recording of no tree gives.
fn inert() -> tokora::next::cst::EventMark {
  <Fatal as CstEmitter<'_, TestLexer<'_>, E>>::cst_mark(&mut Fatal)
}

type Ref<'a> = &'a mut Tracking;

#[test]
fn cst_emitter_mut_ref_start() {
  let mut emitter = Tracking::default();
  let mut r: &mut Tracking = &mut emitter;
  <Ref<'_> as CstEmitter<'_, TestLexer<'_>, E>>::cst_start(&mut r, 1);
  assert_eq!(emitter.cst_events, 1);
  assert_eq!(
    emitter.calls, 0,
    "an event must not masquerade as an emission"
  );
}

#[test]
fn emitter_mut_ref_commit_token() {
  let mut emitter = Tracking::default();
  let mut r: &mut Tracking = &mut emitter;
  <Ref<'_> as Emitter<'_, TestLexer<'_>, E>>::token(&mut r, TokenKind::Num, &0, &1);
  assert_eq!(emitter.cst_events, 1);
  assert_eq!(
    emitter.calls, 0,
    "a settle must not masquerade as an emission"
  );
}

#[test]
fn cst_emitter_mut_ref_finish() {
  let mut emitter = Tracking::default();
  let mut r: &mut Tracking = &mut emitter;
  <Ref<'_> as CstEmitter<'_, TestLexer<'_>, E>>::cst_finish(&mut r, 1);
  assert_eq!(emitter.cst_events, 1);
  assert_eq!(emitter.calls, 0);
}

#[test]
fn cst_emitter_mut_ref_mark_and_start_at() {
  let mut emitter = Tracking::default();
  let mut r: &mut Tracking = &mut emitter;
  let m = <Ref<'_> as CstEmitter<'_, TestLexer<'_>, E>>::cst_mark(&mut r);
  <Ref<'_> as CstEmitter<'_, TestLexer<'_>, E>>::cst_start_at(&mut r, m, 3);
  assert_eq!(emitter.cst_events, 2);
  assert_eq!(emitter.calls, 0);
}

#[test]
fn cst_emitter_bound_accepts_diagnostics_only_bundles() {
  fn requires_cst_emitter<'inp, T>(_: &T)
  where
    T: CstEmitter<'inp, TestLexer<'inp>, E>,
  {
  }

  let mut fatal = Fatal;
  let mut silent = Silent;
  let mut verbose = Verbose::<E>::new();
  let ignored = Ignored::<()>::default();
  requires_cst_emitter(&fatal);
  requires_cst_emitter(&silent);
  requires_cst_emitter(&verbose);
  requires_cst_emitter(&ignored);
  requires_cst_emitter(&&mut fatal);
  requires_cst_emitter(&&mut silent);
  requires_cst_emitter(&&mut verbose);

  // The inert mark a defaulted cst_mark returns can never name a live slot.
  let m = <Fatal as CstEmitter<'_, TestLexer<'_>, E>>::cst_mark(&mut fatal);
  assert_eq!(m.index(), u64::MAX);
}

// ── A recording sink around a recording emitter ────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Byte(u8);

impl TokenT<'_> for Byte {
  type Kind = u8;
  type Error = ();

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::Unbounded;
  const SURFACES_TRIVIA: bool = true;

  fn kind(&self) -> u8 {
    self.0
  }

  fn is_trivia(&self) -> bool {
    self.0 == b' '
  }
}

struct Bytes<'inp>(PhantomData<&'inp str>);

impl<'inp> Lexer<'inp> for Bytes<'inp> {
  type Offset = usize;
  type Source = str;
  type Token = Byte;
  type State = ();
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    src: &'inp str,
    at: usize,
    _: &mut (),
    _: &mut Aside<Byte, ()>,
    _: &mut (),
  ) -> Scan<u8, usize> {
    match src.as_bytes().get(at) {
      Some(&byte) => Scan::Token {
        kind: byte,
        start: at,
        end: at + 1,
      },
      None => Scan::End { at },
    }
  }

  fn token(kind: u8, _: &'inp str) -> Byte {
    Byte(kind)
  }
}

/// Under a recording sink, a rolled-back specialized emission is undone on the inner emitter.
#[test]
fn sink_verbose_inner_agrees_after_rollback() {
  type Sinking<'inp> = LosslessContext<'inp, Bytes<'inp>, E, Verbose<E>>;
  const K_ROOT: u16 = 1;
  const K_ERR: u16 = 90;
  const K_GAP: u16 = 91;

  fn map_tok(kind: u8, _: &str) -> u16 {
    100 + kind as u16
  }

  let profile = CstProfile::new(
    map_tok,
    KindValidator::new(|kind| matches!(kind, K_ROOT | K_ERR | K_GAP) || kind >= 100),
    K_ERR,
    K_GAP,
  );
  let span = SimpleSpan::new(0usize, 1usize);

  let (cst, res) = parse_lossless::<Sinking<'_>, _, _>(
    "ab",
    (),
    Verbose::<E>::new(),
    profile,
    Limits::DEFAULT,
    |inp: &mut Input<'static, Sinking<'static>>| -> PResult<'static, (), Sinking<'static>> {
      // The inner's own reading, observed rather than captured.
      let inner_before = inp.emitter().inner_ref().diagnostics().len();
      {
        let mut tx = inp.begin();
        tx.problem(span, TooFew::new(span, 1, 3))?;
        tx.rollback();
      }
      let inner_after = inp.emitter().inner_ref().diagnostics().len();
      assert_eq!(
        inner_after, inner_before,
        "the sink's rewind restores the inner emitter's own reading"
      );
      assert!(
        inp.emitter().inner_ref().is_empty(),
        "the forwarded specialized diagnostic is undone with the branch: {:?}",
        inp.emitter().inner_ref()
      );
      Ok(())
    },
  );
  assert!(res.is_ok(), "the sink leg never propagates");

  let (_green, emitter) = cst.finish(K_ROOT);
  assert!(
    emitter.is_empty(),
    "nothing survives the rolled-back branch"
  );
}

// ── `syntax_kinds!` and the profile ────────────────────────────────────────────

tokora::syntax_kinds! {
  /// The kinds of the probe.
  pub enum ProbeKinds {
    Name,
    Int,
    Document,
  }
}

#[test]
fn syntax_kinds_validator_and_the_sink_profile_cannot_disagree() {
  fn map(k: ProbeKinds, _: &str) -> u16 {
    k.raw()
  }

  // Every declared kind is admitted by the generated validator, as read by the
  // profile's own construction-time enforcement.
  for k in ProbeKinds::ALL {
    let profile = CstProfile::new(
      map as fn(ProbeKinds, &str) -> u16,
      ProbeKinds::validator(),
      k.raw(),
      k.raw(),
    );
    let _ = profile;
  }

  // A kind one past the declaration is refused where the mistake is, not one
  // materialization later. This is the cell that fails if `validator()` is
  // generated from anything other than `COUNT` — `accept_all()` passes it green.
  let refused = std::panic::catch_unwind(|| {
    CstProfile::new(
      map as fn(ProbeKinds, &str) -> u16,
      ProbeKinds::validator(),
      ProbeKinds::COUNT,
      0,
    )
  });
  assert!(
    refused.is_err(),
    "an undeclared kind must not reach a sink through a profile built from this \
     declaration's own validator"
  );
}
