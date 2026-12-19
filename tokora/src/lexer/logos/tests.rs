use super::super::{Lexer, Token as TokenTrait};
use crate::span::Span;

// The version-neutral surfaces: `crate::logos` is the crate alias (newest enabled
// version wins) and `super::{FromLogos, LogosLexer}` are the adapter re-exports that
// follow the same precedence. This module therefore compiles unchanged on 0.14, 0.15
// and 0.16, which is what lets the per-version CI legs run it at all three.
use crate::logos;

#[derive(Debug, Clone, PartialEq, logos::Logos)]
#[logos(crate = logos, skip r"[ \t\r\n]+")]
enum TestTok {
  #[token("+")]
  Plus,
  #[regex(r"[0-9]+")]
  Num,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum TestKind {
  Plus,
  Num,
}

impl core::fmt::Display for TestKind {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    match self {
      TestKind::Plus => write!(f, "+"),
      TestKind::Num => write!(f, "number"),
    }
  }
}

impl core::fmt::Display for TestTok {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    match self {
      TestTok::Plus => write!(f, "+"),
      TestTok::Num => write!(f, "number"),
    }
  }
}

impl TokenTrait<'_> for TestTok {
  type Kind = TestKind;
  type Error = ();

  const SCAN_LOOKAHEAD: crate::ScanLookahead = crate::ScanLookahead::Unbounded;

  fn kind(&self) -> TestKind {
    match self {
      TestTok::Plus => TestKind::Plus,
      TestTok::Num => TestKind::Num,
    }
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

type TestLexer<'a> = super::LogosLexer<'a, TestTok>;

#[test]
fn logos_lexer_new() {
  let lexer = TestLexer::new("42 + 1");
  let _ = lexer;
}

#[test]
fn logos_lexer_with_state() {
  let lexer = TestLexer::with_state("42 + 1", ());
  let _ = lexer;
}

#[test]
fn logos_lexer_lex_tokens() {
  let mut lexer = TestLexer::new("42 + 1");
  let tok1 = lexer.lex().unwrap().unwrap();
  assert_eq!(tok1.kind(), TestKind::Num);
  let tok2 = lexer.lex().unwrap().unwrap();
  assert_eq!(tok2.kind(), TestKind::Plus);
  let tok3 = lexer.lex().unwrap().unwrap();
  assert_eq!(tok3.kind(), TestKind::Num);
  assert!(lexer.lex().is_none());
}

#[test]
fn logos_lexer_source() {
  let mut lexer = TestLexer::new("hello");
  // Need to lex at least once to have a valid source reference
  assert_eq!(lexer.source(), "hello");
}

#[test]
fn logos_lexer_state() {
  let lexer = TestLexer::new("42");
  let _state: &() = lexer.state();
}

#[test]
fn logos_lexer_state_mut() {
  let mut lexer = TestLexer::new("42");
  let _state: &mut () = lexer.state_mut();
}

#[test]
fn logos_lexer_into_state() {
  let lexer = TestLexer::new("42");
  let _state: () = lexer.into_state();
}

#[test]
fn logos_lexer_check() {
  let lexer = TestLexer::new("42");
  assert!(lexer.check().is_ok());
}

#[test]
fn logos_lexer_span() {
  let mut lexer = TestLexer::new("42 + 1");
  let _ = lexer.lex(); // consume "42"
  let span = lexer.span();
  assert_eq!(span.start(), 0);
  assert_eq!(span.end(), 2);
}

#[test]
fn logos_lexer_slice() {
  let mut lexer = TestLexer::new("42 + 1");
  let _ = lexer.lex(); // consume "42"
  assert_eq!(lexer.slice(), "42");
}

#[test]
fn logos_lexer_bump() {
  let mut lexer = TestLexer::new("42 + 1");
  lexer.bump(&1);
  let _ = lexer;
}

#[test]
fn logos_lexer_inner() {
  let lexer = TestLexer::new("42");
  let _inner = lexer.inner();
}

#[test]
fn logos_lexer_inner_mut() {
  let mut lexer = TestLexer::new("42");
  let _inner = lexer.inner_mut();
}

#[test]
fn logos_lexer_into_inner() {
  let lexer = TestLexer::new("42");
  let _inner = lexer.into_inner();
}

#[test]
fn logos_lexer_into_lexer_trait() {
  use super::super::IntoLexer;
  use crate::logos::Logos;
  let raw_lexer = TestTok::lexer("42");
  let _logos_lexer: TestLexer<'_> = raw_lexer.into_lexer();
}

#[test]
fn logos_lexer_from_logos_identity() {
  use super::FromLogos;
  let tok = TestTok::Plus;
  let converted = TestTok::from_logos(tok.clone());
  assert_eq!(converted, tok);
}

// ── Limit-error latching ─────────────────────────────────────────────────

use crate::state::{TokenLimitExceeded, TokenLimiter};

#[derive(Debug, Clone, PartialEq)]
enum LimitErr {
  Lex,
  Limit(TokenLimitExceeded),
}

impl From<()> for LimitErr {
  fn from(_: ()) -> Self {
    LimitErr::Lex
  }
}

impl From<TokenLimitExceeded> for LimitErr {
  fn from(e: TokenLimitExceeded) -> Self {
    LimitErr::Limit(e)
  }
}

#[derive(Debug, Clone, PartialEq, logos::Logos)]
#[logos(crate = logos, extras = TokenLimiter, skip r"[ \t\r\n]+")]
enum LimitedTok {
  // Each scanned token bumps the limiter; the over-limit condition is caught by
  // `LogosLexer::lex` via `check()`, not by the callback itself.
  #[regex(r"[0-9]+", |lex| { lex.extras.increase(); })]
  Num,
}

impl core::fmt::Display for LimitedTok {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    write!(f, "number")
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum LimitedKind {
  Num,
}

impl core::fmt::Display for LimitedKind {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    write!(f, "number")
  }
}

impl TokenTrait<'_> for LimitedTok {
  type Kind = LimitedKind;
  type Error = LimitErr;

  const SCAN_LOOKAHEAD: crate::ScanLookahead = crate::ScanLookahead::Unbounded;

  fn kind(&self) -> LimitedKind {
    LimitedKind::Num
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

type LimitedLexer<'a> = super::LogosLexer<'a, LimitedTok>;

#[test]
fn logos_lexer_latches_after_limit_error() {
  // Limit of 2: the third scanned token trips `check()`.
  let mut lexer = LimitedLexer::with_state("1 2 3 4 5 6", TokenLimiter::with_limitation(2));

  assert!(matches!(lexer.lex(), Some(Ok(_))), "first token");
  assert!(matches!(lexer.lex(), Some(Ok(_))), "second token");

  // Third token trips the limiter: exactly one limit error is returned.
  assert!(
    matches!(lexer.lex(), Some(Err(LimitErr::Limit(_)))),
    "limit error on the tripping token"
  );

  let tokens_at_trip = lexer.state().tokens();
  assert_eq!(
    tokens_at_trip, 3,
    "three tokens were scanned before latching"
  );

  // Latched: every subsequent `lex()` is `None` and NO further scanning happens
  // (the counting callback proves bounded work — the count never advances).
  for _ in 0..5 {
    assert!(lexer.lex().is_none(), "latched to EOF");
  }
  assert_eq!(
    lexer.state().tokens(),
    tokens_at_trip,
    "no further tokens scanned after the latch"
  );
}

#[test]
fn logos_lexer_latch_inherited_by_lex_spanned() {
  use super::super::Lexed;

  // The `lex_spanned`/iterator surface routes through `lex`, so it inherits the latch.
  let mut lexer = LimitedLexer::with_state("1 2 3 4 5", TokenLimiter::with_limitation(2));

  let mut errors = 0usize;
  let mut last_was_error = false;
  while let Some(spanned) = Lexed::lex_spanned(&mut lexer) {
    let (_, lexed) = spanned.into_components();
    last_was_error = lexed.is_error();
    if last_was_error {
      errors += 1;
    }
  }

  assert_eq!(
    errors, 1,
    "exactly one limit error surfaced via lex_spanned"
  );
  assert!(
    last_was_error,
    "iteration stopped right after the limit error"
  );
  assert_eq!(
    lexer.state().tokens(),
    3,
    "bounded work: scanning stopped at the trip point"
  );
}

// ── Resuming across a limit trip (#398) ──────────────────────────────────

use crate::state::{RecursionLimitExceeded, RecursionLimiter};

#[derive(Debug, Clone, PartialEq)]
enum NestErr {
  Lex,
  Limit(RecursionLimitExceeded),
}

impl From<()> for NestErr {
  fn from(_: ()) -> Self {
    NestErr::Lex
  }
}

impl From<RecursionLimitExceeded> for NestErr {
  fn from(e: RecursionLimitExceeded) -> Self {
    NestErr::Limit(e)
  }
}

impl<'a, T, Kind: Clone, S, Lang: ?Sized> From<crate::error::UnexpectedToken<'a, T, Kind, S, Lang>>
  for NestErr
{
  fn from(_: crate::error::UnexpectedToken<'a, T, Kind, S, Lang>) -> Self {
    NestErr::Lex
  }
}

impl<O, Lang: ?Sized> From<crate::error::UnexpectedEot<O, Lang>> for NestErr {
  fn from(_: crate::error::UnexpectedEot<O, Lang>) -> Self {
    NestErr::Lex
  }
}

#[derive(Debug, Clone, PartialEq, logos::Logos)]
#[logos(crate = logos, extras = RecursionLimiter)]
enum NestTok {
  #[token("(", |lex| { lex.extras.increase(); })]
  LParen,
  #[token(")", |lex| { lex.extras.decrease(); })]
  RParen,
}

impl core::fmt::Display for NestTok {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    write!(f, "{}", self.kind())
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum NestKind {
  LParen,
  RParen,
}

impl core::fmt::Display for NestKind {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    f.write_str(match self {
      NestKind::LParen => "(",
      NestKind::RParen => ")",
    })
  }
}

impl TokenTrait<'_> for NestTok {
  type Kind = NestKind;
  type Error = NestErr;

  const SCAN_LOOKAHEAD: crate::ScanLookahead = crate::ScanLookahead::WithinSpan;

  fn kind(&self) -> NestKind {
    match self {
      NestTok::LParen => NestKind::LParen,
      NestTok::RParen => NestKind::RParen,
    }
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

type NestLexer<'a> = super::LogosLexer<'a, NestTok>;

#[test]
fn logos_lexer_can_latch_tracks_state_may_fail() {
  const {
    assert!(!<TestLexer<'static> as Lexer<'static>>::CAN_LATCH);
    assert!(<LimitedLexer<'static> as Lexer<'static>>::CAN_LATCH);
    assert!(<NestLexer<'static> as Lexer<'static>>::CAN_LATCH);
  }
}

const NEST_LIMIT: usize = 24;
// 25 opening parentheses followed by an unread closer: the 25th `(` exceeds depth 24.
const NEST_WITNESS: &str = "((((((((((((((((((((((((()";

#[test]
fn logos_lexer_with_state_stays_latched_at_unread_closer_after_depth_trip() {
  use super::super::IntoLexer;
  use crate::logos::Logos;

  assert_eq!(NEST_WITNESS.len(), NEST_LIMIT + 2);
  assert_eq!(NEST_WITNESS.as_bytes()[NEST_LIMIT + 1], b')');

  let mut lexer =
    NestLexer::with_state(NEST_WITNESS, RecursionLimiter::with_limitation(NEST_LIMIT));
  for _ in 0..NEST_LIMIT {
    assert_eq!(lexer.lex(), Some(Ok(NestTok::LParen)));
  }

  // 25th `(` pushes depth to 25 (> 24), reports the limit error once, and latches.
  match lexer.lex() {
    Some(Err(NestErr::Limit(e))) => {
      assert_eq!(e.depth(), NEST_LIMIT + 1);
      assert_eq!(e.limitation(), NEST_LIMIT);
    }
    other => panic!("expected recursion limit error on 25th `(`, got {other:?}"),
  }
  let tripped_end = lexer.span().end();
  assert_eq!(tripped_end, NEST_LIMIT + 1);
  let tripped_state = *lexer.state();
  assert_eq!(tripped_state.depth(), NEST_LIMIT + 1);
  assert!(lexer.lex().is_none(), "original instance is latched");

  // Rebuilding at the unread `)` must stay latched instead of lowering depth back to 24
  // and yielding the closer.
  let mut rebuilt = NestLexer::with_state(NEST_WITNESS, tripped_state);
  rebuilt.bump(&tripped_end);
  for _ in 0..3 {
    assert_eq!(
      rebuilt.lex(),
      None,
      "rebuilt lexer must stay latched at the unread `)`"
    );
  }
  assert_eq!(
    rebuilt.state().depth(),
    NEST_LIMIT + 1,
    "the unread `)` callback must not run"
  );
  let mut bumped_raw = NestTok::lexer_with_extras(NEST_WITNESS, tripped_state);
  bumped_raw.bump(tripped_end);
  let raw_span = bumped_raw.span();
  assert_eq!(
    (rebuilt.span().start(), rebuilt.span().end()),
    (raw_span.start, raw_span.end),
    "latched rebuilt lexer delegates span() to the bumped inner logos::Lexer without scanning"
  );
  assert_eq!(rebuilt.span().end(), tripped_end);
  assert!(rebuilt.span().start() <= rebuilt.span().end());

  // `IntoLexer::into_lexer` receives a pre-tripped state and must start latched too.
  let mut raw = NestTok::lexer_with_extras(NEST_WITNESS, tripped_state);
  raw.bump(tripped_end);
  let mut via_into: NestLexer<'_> = raw.into_lexer();
  for _ in 0..3 {
    assert_eq!(
      via_into.lex(),
      None,
      "into_lexer must start latched for a tripped state"
    );
  }
  assert_eq!(via_into.state().depth(), NEST_LIMIT + 1);
}

#[test]
fn logos_lexer_with_state_stays_latched_after_token_limiter_trip() {
  use super::super::IntoLexer;
  use crate::logos::Logos;

  let src = "1 2 3 4 5";
  let mut lexer = LimitedLexer::with_state(src, TokenLimiter::with_limitation(2));

  assert_eq!(lexer.lex(), Some(Ok(LimitedTok::Num)));
  assert_eq!(lexer.lex(), Some(Ok(LimitedTok::Num)));
  assert!(matches!(lexer.lex(), Some(Err(LimitErr::Limit(_)))));
  let tripped_end = lexer.span().end();
  assert_eq!(tripped_end, 5);
  let tripped_state = *lexer.state();
  assert_eq!(tripped_state.tokens(), 3);
  assert_eq!(lexer.lex(), None);

  let mut rebuilt = LimitedLexer::with_state(src, tripped_state);
  rebuilt.bump(&tripped_end);
  for _ in 0..3 {
    assert_eq!(
      rebuilt.lex(),
      None,
      "rebuilt lexer must yield None rather than scanning or re-reporting the trip"
    );
  }
  assert_eq!(rebuilt.state().tokens(), 3);

  let mut raw = LimitedTok::lexer_with_extras(src, tripped_state);
  raw.bump(tripped_end);
  let mut via_into: LimitedLexer<'_> = raw.into_lexer();
  for _ in 0..3 {
    assert_eq!(via_into.lex(), None);
  }
  assert_eq!(via_into.state().tokens(), 3);
}

#[test]
fn logos_lexer_reset_through_state_mut_stays_latched_live_but_rebuilt_lexes_again() {
  // TokenLimiter: resetting through `state_mut` does not unlatch the live instance,
  // while rebuilding from the reset state lexes the remaining input.
  let src = "1 2 3 4 5";
  let mut lexer = LimitedLexer::with_state(src, TokenLimiter::with_limitation(2));
  assert_eq!(lexer.lex(), Some(Ok(LimitedTok::Num)));
  assert_eq!(lexer.lex(), Some(Ok(LimitedTok::Num)));
  assert!(matches!(lexer.lex(), Some(Err(LimitErr::Limit(_)))));
  let tripped_end = lexer.span().end();

  *lexer.state_mut() = TokenLimiter::with_limitation(5);
  assert!(lexer.check().is_ok());
  assert_eq!(
    lexer.lex(),
    None,
    "live instance stays latched even after state_mut resets the limiter"
  );
  assert_eq!(lexer.state().tokens(), 0);

  let mut rebuilt = LimitedLexer::with_state(src, lexer.into_state());
  rebuilt.bump(&tripped_end);
  assert_eq!(rebuilt.lex(), Some(Ok(LimitedTok::Num)));
  assert_eq!(rebuilt.slice(), "4");
  assert_eq!(rebuilt.lex(), Some(Ok(LimitedTok::Num)));
  assert_eq!(rebuilt.slice(), "5");
  assert_eq!(rebuilt.lex(), None);
  assert_eq!(rebuilt.state().tokens(), 2);

  // RecursionLimiter: lowering depth back within the limit through `state_mut` keeps
  // the live instance latched, while rebuilding from the reset state lexes the `)`.
  let mut nest = NestLexer::with_state(NEST_WITNESS, RecursionLimiter::with_limitation(NEST_LIMIT));
  for _ in 0..NEST_LIMIT {
    assert_eq!(nest.lex(), Some(Ok(NestTok::LParen)));
  }
  assert!(matches!(nest.lex(), Some(Err(NestErr::Limit(_)))));
  let nest_end = nest.span().end();

  nest.state_mut().decrease();
  assert!(nest.check().is_ok());
  assert_eq!(nest.lex(), None, "live instance stays latched");
  assert_eq!(nest.state().depth(), NEST_LIMIT);

  let mut rebuilt_nest = NestLexer::with_state(NEST_WITNESS, nest.into_state());
  rebuilt_nest.bump(&nest_end);
  assert_eq!(rebuilt_nest.lex(), Some(Ok(NestTok::RParen)));
  assert_eq!(rebuilt_nest.state().depth(), NEST_LIMIT - 1);
  assert_eq!(rebuilt_nest.lex(), None);
}

#[test]
fn logos_lexer_pre_trip_state_still_lexes_on_as_before() {
  // TokenLimiter: a state captured before the trip still lexes through the remaining
  // valid tokens, reports the trip once, and then latches.
  let src = "1 2 3 4 5";
  let mut lexer = LimitedLexer::with_state(src, TokenLimiter::with_limitation(2));

  assert_eq!(lexer.lex(), Some(Ok(LimitedTok::Num)));
  let after_one_state = *lexer.state();
  let after_one_end = lexer.span().end();

  assert_eq!(lexer.lex(), Some(Ok(LimitedTok::Num)));
  let before_trip_state = *lexer.state();
  let before_trip_end = lexer.span().end();

  assert!(matches!(lexer.lex(), Some(Err(LimitErr::Limit(_)))));
  assert_eq!(lexer.lex(), None);

  let mut from_one = LimitedLexer::with_state(src, after_one_state);
  from_one.bump(&after_one_end);
  assert_eq!(from_one.lex(), Some(Ok(LimitedTok::Num)));
  assert_eq!(from_one.slice(), "2");
  assert!(matches!(from_one.lex(), Some(Err(LimitErr::Limit(_)))));
  assert_eq!(from_one.lex(), None);
  assert_eq!(from_one.state().tokens(), 3);

  let mut from_two = LimitedLexer::with_state(src, before_trip_state);
  from_two.bump(&before_trip_end);
  assert!(matches!(from_two.lex(), Some(Err(LimitErr::Limit(_)))));
  assert_eq!(from_two.lex(), None);
  assert_eq!(from_two.state().tokens(), 3);

  // RecursionLimiter: a state captured at depth 24 (before the 25th `(`) still lexes
  // the 25th `(`, trips once, and latches before the `)`.
  let mut nest = NestLexer::with_state(NEST_WITNESS, RecursionLimiter::with_limitation(NEST_LIMIT));
  for _ in 0..NEST_LIMIT {
    assert_eq!(nest.lex(), Some(Ok(NestTok::LParen)));
  }
  let pre_trip_state = *nest.state();
  let pre_trip_end = nest.span().end();
  assert!(matches!(nest.lex(), Some(Err(NestErr::Limit(_)))));
  assert_eq!(nest.lex(), None);

  let mut rebuilt = NestLexer::with_state(NEST_WITNESS, pre_trip_state);
  rebuilt.bump(&pre_trip_end);
  assert!(matches!(rebuilt.lex(), Some(Err(NestErr::Limit(_)))));
  assert_eq!(rebuilt.lex(), None);
  assert_eq!(rebuilt.state().depth(), NEST_LIMIT + 1);
}

#[test]
fn logos_lexer_with_state_latched_matches_with_state_contract() {
  use crate::state::State;

  // Fresh `new` starts unlatched.
  let fresh = NestLexer::new(NEST_WITNESS);
  assert!(!fresh.latched());

  // Passing and failing RecursionLimiter states: `with_state_latched(src, s, s.check().is_err())`
  // matches `with_state(src, s)` in latched flag, token stream, span and final state.
  let passing_depth = RecursionLimiter::with_limitation(NEST_LIMIT).with_depth(NEST_LIMIT);
  assert!(passing_depth.check().is_ok());
  let mut checked_pass = NestLexer::with_state(NEST_WITNESS, passing_depth);
  let mut latched_pass =
    NestLexer::with_state_latched(NEST_WITNESS, passing_depth, passing_depth.check().is_err());
  checked_pass.bump(&NEST_LIMIT);
  latched_pass.bump(&NEST_LIMIT);
  assert_eq!(checked_pass.latched(), latched_pass.latched());
  assert!(!latched_pass.latched());
  assert_eq!(checked_pass.lex(), latched_pass.lex());
  assert_eq!(checked_pass.latched(), latched_pass.latched());
  assert!(latched_pass.latched());
  assert_eq!(checked_pass.lex(), latched_pass.lex());
  assert_eq!(checked_pass.span(), latched_pass.span());
  assert_eq!(checked_pass.state(), latched_pass.state());

  // Live instance stays latched even after `state_mut` resets depth back within limit.
  latched_pass.state_mut().decrease();
  assert!(latched_pass.check().is_ok());
  assert!(latched_pass.latched());
  assert_eq!(latched_pass.lex(), None);

  let failing_depth = RecursionLimiter::with_limitation(NEST_LIMIT).with_depth(NEST_LIMIT + 1);
  assert!(failing_depth.check().is_err());
  let mut checked_fail = NestLexer::with_state(NEST_WITNESS, failing_depth);
  let mut latched_fail =
    NestLexer::with_state_latched(NEST_WITNESS, failing_depth, failing_depth.check().is_err());
  let at_closer = NEST_LIMIT + 1;
  checked_fail.bump(&at_closer);
  latched_fail.bump(&at_closer);
  assert_eq!(checked_fail.latched(), latched_fail.latched());
  assert!(latched_fail.latched());
  for _ in 0..3 {
    assert_eq!(checked_fail.lex(), None);
    assert_eq!(latched_fail.lex(), None);
  }
  assert_eq!(checked_fail.span(), latched_fail.span());
  assert_eq!(checked_fail.state(), latched_fail.state());

  // Same contract check for TokenLimiter.
  let src = "1 2 3 4";
  let passing_tok = TokenLimiter::with_limitation(2);
  let mut c_ok = LimitedLexer::with_state(src, passing_tok);
  let mut l_ok = LimitedLexer::with_state_latched(src, passing_tok, passing_tok.check().is_err());
  assert!(!l_ok.latched());
  for _ in 0..4 {
    assert_eq!(c_ok.lex(), l_ok.lex());
    assert_eq!(c_ok.latched(), l_ok.latched());
  }
  assert!(l_ok.latched());
  let failing_tok = *c_ok.state();
  assert!(failing_tok.check().is_err());
  let mut c_err = LimitedLexer::with_state(src, failing_tok);
  let mut l_err = LimitedLexer::with_state_latched(src, failing_tok, failing_tok.check().is_err());
  assert!(c_err.latched());
  assert!(l_err.latched());
  assert_eq!(c_err.lex(), None);
  assert_eq!(l_err.lex(), None);
}

#[test]
fn input_ref_witness_yields_nothing_past_depth_trip() {
  use crate::{
    cache::DefaultCache,
    emitter::{Fatal, Verbose},
    input::{Input, InputContext},
  };

  // Recovering emitter: 24 `(` succeed, the 25th trips and reports one limit diagnostic,
  // and neither `next` nor `peek_one` nor `try_expect` ever yields the trailing `)`.
  type VerboseNestCtx<'a> = (Verbose<NestErr>, DefaultCache<'a, NestLexer<'a>>);
  let mut verbose_input = Input::<NestLexer<'_>, VerboseNestCtx<'_>>::with_state_and_context(
    NEST_WITNESS,
    RecursionLimiter::with_limitation(NEST_LIMIT),
    InputContext::new(Verbose::new(), DefaultCache::<'_, NestLexer<'_>>::default()),
  );
  {
    let mut inp = verbose_input.as_ref();
    for _ in 0..NEST_LIMIT {
      let tok = inp.next().unwrap().expect("pre-trip `(`");
      assert_eq!(tok.into_data(), NestTok::LParen);
    }
    assert_eq!(inp.next().unwrap(), None, "25th `(` trips and stops");
    assert_eq!(inp.next().unwrap(), None, "trailing `)` is never yielded");
    assert!(inp.peek_one().unwrap().is_none());
    assert_eq!(inp.try_expect(|_| true).unwrap(), None);
  }
  let emitted: std::vec::Vec<&NestErr> = verbose_input
    .emitter()
    .errors()
    .values()
    .flat_map(|v| v.iter())
    .collect();
  assert_eq!(emitted.len(), 1);
  assert!(matches!(emitted[0], NestErr::Limit(_)));

  // Fatal emitter: `settle_fatal` commits the tripped state and its `Latched` bit on the 25th `(`,
  // so every subsequent read — including `inp.lexer()` directly — stays latched at the unread `)`.
  type FatalNestCtx<'a> = (Fatal<NestErr>, DefaultCache<'a, NestLexer<'a>>);
  let mut fatal_input = Input::<NestLexer<'_>, FatalNestCtx<'_>>::with_state_and_context(
    NEST_WITNESS,
    RecursionLimiter::with_limitation(NEST_LIMIT),
    InputContext::new(Fatal::of(), DefaultCache::<'_, NestLexer<'_>>::default()),
  );
  let mut inp = fatal_input.as_ref();
  for _ in 0..NEST_LIMIT {
    let tok = inp.next().unwrap().expect("pre-trip `(`");
    assert_eq!(tok.into_data(), NestTok::LParen);
  }
  assert!(matches!(inp.next(), Err(NestErr::Limit(_))));
  assert_eq!(inp.state().depth(), NEST_LIMIT + 1);
  assert_eq!(inp.next().unwrap(), None);
  assert!(inp.peek_one().unwrap().is_none());
  let mut rebuilt = inp.lexer();
  assert!(rebuilt.latched(), "settle_fatal must carry the latch");
  assert_eq!(
    rebuilt.lex(),
    None,
    "inp.lexer() at the unread `)` must stay latched instead of lowering depth to 24"
  );
  assert_eq!(rebuilt.state().depth(), NEST_LIMIT + 1);
}

#[test]
fn input_ref_external_tripped_state_latches_and_reset_unlatches() {
  use crate::{
    cache::DefaultCache,
    emitter::Fatal,
    input::{Input, InputContext},
  };

  type FatalNestCtx<'a> = (Fatal<NestErr>, DefaultCache<'a, NestLexer<'a>>);
  let tripped = RecursionLimiter::with_limitation(NEST_LIMIT).with_depth(NEST_LIMIT + 1);

  // 1. Tripped state passed to `Input::with_state_and_context`.
  let mut input = Input::<NestLexer<'_>, FatalNestCtx<'_>>::with_state_and_context(
    "))",
    tripped,
    InputContext::new(Fatal::of(), DefaultCache::<'_, NestLexer<'_>>::default()),
  );
  {
    let mut inp = input.as_ref();
    assert_eq!(inp.next().unwrap(), None);
    assert!(inp.peek_one().unwrap().is_none());
    assert_eq!(inp.try_expect(|_| true).unwrap(), None);
    let mut lex = inp.lexer();
    assert!(lex.latched());
    assert_eq!(lex.lex(), None);
    assert_eq!(inp.state().depth(), NEST_LIMIT + 1);
  }

  // 2. Tripped state installed via `set_state`, then cleared via `set_state`.
  let mut input2 = Input::<NestLexer<'_>, FatalNestCtx<'_>>::with_state_and_context(
    "())",
    RecursionLimiter::with_limitation(NEST_LIMIT),
    InputContext::new(Fatal::of(), DefaultCache::<'_, NestLexer<'_>>::default()),
  );
  {
    let mut inp = input2.as_ref();
    assert_eq!(inp.next().unwrap().unwrap().into_data(), NestTok::LParen);
    inp.set_state(tripped);
    assert_eq!(inp.next().unwrap(), None);
    assert!(inp.lexer().latched());
    assert_eq!(inp.lexer().lex(), None);
    assert_eq!(inp.state().depth(), NEST_LIMIT + 1);

    inp.set_state(RecursionLimiter::with_limitation(NEST_LIMIT));
    assert!(!inp.lexer().latched());
    assert_eq!(inp.next().unwrap().unwrap().into_data(), NestTok::RParen);
  }

  // 3. State mutated past limit via `state_mut`, then lowered back within limit via `state_mut`.
  let mut input3 = Input::<NestLexer<'_>, FatalNestCtx<'_>>::with_state_and_context(
    "())",
    RecursionLimiter::with_limitation(NEST_LIMIT),
    InputContext::new(Fatal::of(), DefaultCache::<'_, NestLexer<'_>>::default()),
  );
  {
    let mut inp = input3.as_ref();
    assert_eq!(inp.next().unwrap().unwrap().into_data(), NestTok::LParen);
    *inp.state_mut() = tripped;
    assert_eq!(inp.next().unwrap(), None);
    assert!(inp.lexer().latched());
    assert_eq!(inp.lexer().lex(), None);
    assert_eq!(inp.state().depth(), NEST_LIMIT + 1);

    inp.state_mut().decrease();
    assert!(!inp.lexer().latched());
    assert_eq!(inp.next().unwrap().unwrap().into_data(), NestTok::RParen);
  }
}

#[test]
fn input_ref_checkpoint_rewind_across_trip_and_post_trip_checkpoint() {
  use crate::{
    cache::DefaultCache,
    emitter::Fatal,
    input::{Input, InputContext},
  };

  type FatalNestCtx<'a> = (Fatal<NestErr>, DefaultCache<'a, NestLexer<'a>>);
  let mut input = Input::<NestLexer<'_>, FatalNestCtx<'_>>::with_state_and_context(
    NEST_WITNESS,
    RecursionLimiter::with_limitation(NEST_LIMIT),
    InputContext::new(Fatal::of(), DefaultCache::<'_, NestLexer<'_>>::default()),
  );
  let mut inp = input.as_ref();

  for _ in 0..20 {
    assert_eq!(inp.next().unwrap().unwrap().into_data(), NestTok::LParen);
  }
  let pre_trip = inp.save();

  for _ in 20..NEST_LIMIT {
    assert_eq!(inp.next().unwrap().unwrap().into_data(), NestTok::LParen);
  }
  assert!(matches!(inp.next(), Err(NestErr::Limit(_))));
  assert!(inp.lexer().latched());
  let post_trip = inp.save();

  // Replacing state clears `poison_boundary` and unlatches scanning; restoring the post-trip
  // checkpoint must restore the latch as well as the boundary and tripped state.
  inp.set_state(RecursionLimiter::with_limitation(NEST_LIMIT));
  assert!(!inp.lexer().latched());

  inp.restore(post_trip);
  assert_eq!(inp.state().depth(), NEST_LIMIT + 1);
  assert_eq!(inp.next().unwrap(), None);
  let mut after_post_restore = inp.lexer();
  assert!(after_post_restore.latched());
  assert_eq!(after_post_restore.lex(), None);

  // Rewinding to the pre-trip checkpoint lexes the remaining `(` again and re-trips on the 25th.
  inp.restore(pre_trip);
  assert_eq!(inp.state().depth(), 20);
  assert!(!inp.lexer().latched());
  for _ in 20..NEST_LIMIT {
    assert_eq!(inp.next().unwrap().unwrap().into_data(), NestTok::LParen);
  }
  assert!(matches!(inp.next(), Err(NestErr::Limit(_))));
  assert_eq!(inp.next().unwrap(), None);
  assert!(inp.lexer().latched());
}

#[test]
fn input_ref_uses_with_state_once_for_external_state_and_carries_latch_through_all_carriers() {
  use core::{cell::Cell, convert::Infallible};
  use hybrid_arraydeque::typenum::U2;
  use std::rc::Rc;

  use crate::{
    ReadFrontier, ScanLookahead, SimpleSpan, Source,
    cache::{DefaultCache, PeekedTokenExt},
    emitter::{Fatal, Verbose},
    input::{Input, InputContext},
    state::State,
  };

  #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
  enum MockKind {
    Normal,
    Latching,
  }

  impl core::fmt::Display for MockKind {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
      f.write_str(match self {
        MockKind::Normal => "a",
        MockKind::Latching => "!",
      })
    }
  }

  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  struct MockTok(MockKind);

  impl core::fmt::Display for MockTok {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
      write!(f, "{}", self.0)
    }
  }

  #[derive(Debug, Clone, PartialEq)]
  struct MockErr;

  impl From<Infallible> for MockErr {
    fn from(x: Infallible) -> Self {
      match x {}
    }
  }

  impl<'a, T, K: Clone, S, Lang: ?Sized> From<crate::error::UnexpectedToken<'a, T, K, S, Lang>>
    for MockErr
  {
    fn from(_: crate::error::UnexpectedToken<'a, T, K, S, Lang>) -> Self {
      MockErr
    }
  }

  impl TokenTrait<'_> for MockTok {
    type Kind = MockKind;
    type Error = Infallible;
    const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

    fn kind(&self) -> MockKind {
      self.0
    }

    fn is_trivia(&self) -> bool {
      false
    }
  }

  #[derive(Debug, Clone)]
  struct CountingState {
    tripped: bool,
    with_state_calls: Rc<Cell<usize>>,
    with_state_latched_calls: Rc<Cell<usize>>,
  }

  impl CountingState {
    fn new(tripped: bool) -> Self {
      Self {
        tripped,
        with_state_calls: Rc::new(Cell::new(0)),
        with_state_latched_calls: Rc::new(Cell::new(0)),
      }
    }

    fn checked_resumes(&self) -> usize {
      self.with_state_calls.get()
    }

    fn fast_resumes(&self) -> usize {
      self.with_state_latched_calls.get()
    }

    fn reset_counts(&self) {
      self.with_state_calls.set(0);
      self.with_state_latched_calls.set(0);
    }
  }

  impl State for CountingState {
    type Error = ();

    fn check(&self) -> Result<(), ()> {
      if self.tripped { Err(()) } else { Ok(()) }
    }
  }

  struct CountingLexer<'a> {
    src: &'a str,
    start: usize,
    end: usize,
    state: CountingState,
    latched: bool,
  }

  impl<'a> Lexer<'a> for CountingLexer<'a> {
    type State = CountingState;
    type Source = str;
    type Token = MockTok;
    type Span = SimpleSpan;
    type Offset = usize;

    const CAN_LATCH: bool = true;

    fn new(src: &'a str) -> Self {
      Self {
        src,
        start: 0,
        end: 0,
        state: CountingState::new(false),
        latched: false,
      }
    }

    fn with_state(src: &'a str, state: CountingState) -> Self {
      state.with_state_calls.set(state.with_state_calls.get() + 1);
      let latched = state.check().is_err();
      Self {
        src,
        start: 0,
        end: 0,
        state,
        latched,
      }
    }

    fn latched(&self) -> bool {
      self.latched
    }

    fn with_state_latched(src: &'a str, state: CountingState, latched: bool) -> Self {
      state
        .with_state_latched_calls
        .set(state.with_state_latched_calls.get() + 1);
      Self {
        src,
        start: 0,
        end: 0,
        state,
        latched,
      }
    }

    fn check(&self) -> Result<(), Infallible> {
      Ok(())
    }

    fn state(&self) -> &CountingState {
      &self.state
    }

    fn state_mut(&mut self) -> &mut CountingState {
      &mut self.state
    }

    fn into_state(self) -> CountingState {
      self.state
    }

    fn source(&self) -> &'a str {
      self.src
    }

    fn span(&self) -> SimpleSpan {
      SimpleSpan::new(self.start, self.end)
    }

    fn slice(&self) -> <Self::Source as Source<usize>>::Slice<'a> {
      &self.src[self.start..self.end]
    }

    fn lex(&mut self) -> Option<Result<MockTok, Infallible>> {
      if self.latched || self.end >= self.src.len() {
        self.start = self.end;
        return None;
      }
      self.start = self.end;
      self.end += 1;
      match self.src.as_bytes()[self.start] {
        b'!' => {
          // Yields the token AND latches: subsequent resumes from this token's state must
          // carry `latched == true` without running `with_state`.
          self.latched = true;
          Some(Ok(MockTok(MockKind::Latching)))
        }
        _ => Some(Ok(MockTok(MockKind::Normal))),
      }
    }

    fn read_frontier(&self) -> ReadFrontier<usize> {
      ReadFrontier::SpanEnd
    }

    fn bump(&mut self, n: &usize) {
      self.end += *n;
      self.start = self.end;
    }
  }

  type CachedCtx<'a> = (Fatal<MockErr>, DefaultCache<'a, CountingLexer<'a>>);
  type ZeroCacheCtx = (Fatal<MockErr>, ());

  // (a) Current state: external initial state calls `with_state` once, then `with_state_latched`.
  let st = CountingState::new(false);
  let mut input = Input::<CountingLexer<'_>, CachedCtx<'_>>::with_state_and_context(
    "aaaa",
    st.clone(),
    InputContext::new(
      Fatal::of(),
      DefaultCache::<'_, CountingLexer<'_>>::default(),
    ),
  );
  {
    let mut inp = input.as_ref();
    for _ in 0..4 {
      assert_eq!(inp.next().unwrap().unwrap().into_data().0, MockKind::Normal);
    }
    assert_eq!(inp.next().unwrap(), None);
  }
  assert_eq!(st.checked_resumes(), 1, "external state checked once");
  assert_eq!(
    st.fast_resumes(),
    5,
    "all resumes use with_state_latched after one-time resolution"
  );

  // (b) External tripped state: `with_state` runs once even when lexing yields `None` at once,
  // latching the input poison boundary so later scans short-circuit without rebuilding a lexer,
  // while repeated `inp.lexer()` calls reuse the recorded latch via `with_state_latched`.
  let tripped = CountingState::new(true);
  let mut tripped_input = Input::<CountingLexer<'_>, CachedCtx<'_>>::with_state_and_context(
    "aa",
    tripped.clone(),
    InputContext::new(
      Fatal::of(),
      DefaultCache::<'_, CountingLexer<'_>>::default(),
    ),
  );
  {
    let mut inp = tripped_input.as_ref();
    assert_eq!(inp.next().unwrap(), None);
    assert!(inp.at_scanner_stop());
    assert_eq!(tripped.checked_resumes(), 1);
    assert_eq!(tripped.fast_resumes(), 0);
    assert_eq!(inp.next().unwrap(), None);
    assert_eq!(tripped.checked_resumes(), 1);
    assert_eq!(tripped.fast_resumes(), 0);
    assert!(inp.lexer().latched());
    assert!(inp.lexer().latched());
    assert_eq!(tripped.checked_resumes(), 1);
    assert_eq!(tripped.fast_resumes(), 2);
  }

  // (c) Lookahead buffer (`DefaultCache`): `!` latches while entering the cache; resuming from
  // `cache.back()` and consuming into `Input::state` both preserve `latched == true` without
  // re-calling `with_state`.
  let st_cache = CountingState::new(false);
  let mut cache_input = Input::<CountingLexer<'_>, CachedCtx<'_>>::with_state_and_context(
    "a!a",
    st_cache.clone(),
    InputContext::new(
      Fatal::of(),
      DefaultCache::<'_, CountingLexer<'_>>::default(),
    ),
  );
  {
    let mut inp = cache_input.as_ref();
    {
      let peeked = inp.peek::<U2>().unwrap();
      assert_eq!(peeked.len(), 2);
      assert_eq!(peeked[0].token().0, MockKind::Normal);
      assert_eq!(peeked[1].token().0, MockKind::Latching);
    }
    assert_eq!(st_cache.checked_resumes(), 1);
    let mut lex = inp.lexer();
    assert!(lex.latched(), "cache.back() carries the latch");
    assert_eq!(lex.lex(), None);
    assert_eq!(st_cache.checked_resumes(), 1);
    assert_eq!(st_cache.fast_resumes(), 2);

    assert_eq!(inp.next().unwrap().unwrap().into_data().0, MockKind::Normal);
    assert_eq!(
      inp.next().unwrap().unwrap().into_data().0,
      MockKind::Latching
    );
    assert_eq!(
      inp.next().unwrap(),
      None,
      "latch copied out of cache prevents scanning trailing `a`"
    );
    assert_eq!(st_cache.checked_resumes(), 1);
    assert_eq!(
      st_cache.fast_resumes(),
      2,
      "known-latched next() short-circuits without rebuilding a lexer"
    );
  }

  // (d) Parked token (`()` zero-capacity cache): declining `!` parks it with `Latched`.
  let st_park = CountingState::new(false);
  let mut park_input = Input::<CountingLexer<'_>, ZeroCacheCtx>::with_state_and_context(
    "!a",
    st_park.clone(),
    InputContext::new(Fatal::of(), ()),
  );
  {
    let mut inp = park_input.as_ref();
    assert_eq!(inp.try_expect(|_| false).unwrap(), None);
    assert_eq!(st_park.checked_resumes(), 1);
    let mut lex = inp.lexer();
    assert!(lex.latched(), "parked token carries the latch");
    assert_eq!(lex.lex(), None);
    assert_eq!(st_park.checked_resumes(), 1);
    assert_eq!(st_park.fast_resumes(), 2);

    assert_eq!(
      inp.next().unwrap().unwrap().into_data().0,
      MockKind::Latching
    );
    assert_eq!(inp.next().unwrap(), None);
    assert_eq!(st_park.checked_resumes(), 1);
    assert_eq!(
      st_park.fast_resumes(),
      2,
      "known-latched next() short-circuits without rebuilding a lexer"
    );
  }

  // (e) Frontier (`skip_while` and `sync_to`): stops at the latch without scanning trailing `a`
  // and commits `Latched` into `Input::state`.
  let st_skip = CountingState::new(false);
  let mut skip_input = Input::<CountingLexer<'_>, CachedCtx<'_>>::with_state_and_context(
    "a!a",
    st_skip.clone(),
    InputContext::new(
      Fatal::of(),
      DefaultCache::<'_, CountingLexer<'_>>::default(),
    ),
  );
  {
    let mut inp = skip_input.as_ref();
    inp.skip_while(|_| true).unwrap();
    assert_eq!(
      inp.span().end(),
      2,
      "stopped after `!`, never scanned trailing `a`"
    );
    assert!(inp.lexer().latched());
    assert_eq!(inp.next().unwrap(), None);
    assert_eq!(st_skip.checked_resumes(), 1);
  }

  type VerboseCachedCtx<'a> = (Verbose<MockErr>, DefaultCache<'a, CountingLexer<'a>>);
  let st_sync = CountingState::new(false);
  let mut sync_input = Input::<CountingLexer<'_>, VerboseCachedCtx<'_>>::with_state_and_context(
    "a!a",
    st_sync.clone(),
    InputContext::new(
      Verbose::new(),
      DefaultCache::<'_, CountingLexer<'_>>::default(),
    ),
  );
  {
    let mut inp = sync_input.as_ref();
    assert!(inp.sync_to(|_| false, || None).unwrap().is_none());
    assert_eq!(
      inp.span().end(),
      2,
      "sync_to stopped at latch without scanning trailing `a`"
    );
    assert!(inp.lexer().latched());
    assert_eq!(inp.next().unwrap(), None);
    assert_eq!(st_sync.checked_resumes(), 1);
  }

  // (f) Checkpoints: save/restore preserves known `Latched` and `Unlatched` without re-calling
  // `with_state`.
  let st_ckp = CountingState::new(false);
  let mut ckp_input = Input::<CountingLexer<'_>, CachedCtx<'_>>::with_state_and_context(
    "a!a",
    st_ckp.clone(),
    InputContext::new(
      Fatal::of(),
      DefaultCache::<'_, CountingLexer<'_>>::default(),
    ),
  );
  {
    let mut inp = ckp_input.as_ref();
    assert_eq!(inp.next().unwrap().unwrap().into_data().0, MockKind::Normal);
    let ckp_unlatched = inp.save();
    assert_eq!(
      inp.next().unwrap().unwrap().into_data().0,
      MockKind::Latching
    );
    let ckp_latched = inp.save();

    // External surgery marks latch Unknown; restoring either checkpoint puts back the known latch.
    inp.set_state(st_ckp.clone());
    st_ckp.reset_counts();

    inp.restore(ckp_latched);
    assert!(inp.lexer().latched());
    assert_eq!(inp.next().unwrap(), None);
    assert_eq!(
      st_ckp.checked_resumes(),
      0,
      "restoring known-latched checkpoint uses with_state_latched"
    );
    assert_eq!(
      st_ckp.fast_resumes(),
      1,
      "shared lexer() calls with_state_latched once; known-latched next() short-circuits"
    );

    inp.restore(ckp_unlatched);
    assert!(!inp.lexer().latched());
    assert_eq!(
      inp.next().unwrap().unwrap().into_data().0,
      MockKind::Latching
    );
    assert_eq!(
      st_ckp.checked_resumes(),
      0,
      "restoring known-unlatched checkpoint uses with_state_latched"
    );
  }
}

#[test]
fn input_ref_pre_tripped_state_is_terminal_under_complete_and_partial() {
  use hybrid_arraydeque::typenum::U2;

  use crate::{
    cache::DefaultCache,
    emitter::Verbose,
    error::{Incomplete, MaybeIncomplete, MaybeTerminal, UnexpectedEot, UnexpectedToken},
    input::{CloseStatus, Input, InputContext, Partial, TokenBudget},
  };

  #[derive(Debug, Clone, PartialEq)]
  enum TermErr {
    Lex(NestErr),
    Unexpected,
    Eot { terminal: bool },
    Incomplete,
  }

  impl From<NestErr> for TermErr {
    fn from(e: NestErr) -> Self {
      Self::Lex(e)
    }
  }

  impl<'a, T, K: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, K, S, Lang>> for TermErr {
    fn from(_: UnexpectedToken<'a, T, K, S, Lang>) -> Self {
      Self::Unexpected
    }
  }

  impl<O, Lang: ?Sized> From<UnexpectedEot<O, Lang>> for TermErr {
    fn from(e: UnexpectedEot<O, Lang>) -> Self {
      Self::Eot {
        terminal: e.is_terminal(),
      }
    }
  }

  impl<O> From<Incomplete<O>> for TermErr {
    fn from(_: Incomplete<O>) -> Self {
      Self::Incomplete
    }
  }

  impl MaybeIncomplete for TermErr {
    fn is_incomplete(&self) -> bool {
      matches!(self, Self::Incomplete)
    }
  }

  impl MaybeTerminal for TermErr {
    fn is_terminal(&self) -> bool {
      matches!(self, Self::Eot { terminal: true })
    }
  }

  type TermCtx<'a> = (Verbose<TermErr>, DefaultCache<'a, NestLexer<'a>>);
  let tripped = RecursionLimiter::with_limitation(NEST_LIMIT).with_depth(NEST_LIMIT + 1);

  // 1. Complete mode via `set_state` on unread input: every terminal-aware surface sees a
  // terminal stop, publishes the poison boundary, and emits zero duplicate diagnostics.
  let mut complete_input = Input::<NestLexer<'_>, TermCtx<'_>>::with_state_and_context(
    "()))",
    RecursionLimiter::with_limitation(NEST_LIMIT),
    InputContext::new(Verbose::new(), DefaultCache::<'_, NestLexer<'_>>::default()),
  );
  {
    let mut inp = complete_input.as_ref();
    assert_eq!(inp.next().unwrap().unwrap().into_data(), NestTok::LParen);
    inp.set_state(tripped);
    assert!(!inp.at_scanner_stop());

    let err = inp.next_or_stop().unwrap_err();
    assert!(err.is_terminal(), "next_or_stop must report terminal stop");
    assert!(inp.at_scanner_stop(), "poison boundary must be published");
    assert!(inp.try_expect_or_stop(|_| true).unwrap_err().is_terminal());
    assert!(
      inp
        .try_expect_map_or_stop(|_| Some(()))
        .unwrap_err()
        .is_terminal()
    );
    assert!(matches!(
      inp.probe_close(|_| true).unwrap(),
      CloseStatus::Tripped
    ));
    let (peeked, terminal, _) = inp.peek_with_emitter_terminal::<U2>().unwrap();
    assert!(peeked.is_empty());
    drop(peeked);
    assert!(terminal, "terminal-aware peek must report terminal stop");
    assert!(
      inp
        .peek_map::<U2, _, _>(|w| w.len())
        .unwrap_err()
        .is_terminal()
    );
    assert!(
      inp
        .peek_head_map(|t| t.into_data().kind())
        .unwrap_err()
        .is_terminal()
    );
  }
  assert!(
    complete_input.emitter().errors().is_empty(),
    "pre-tripped resume must not fabricate or re-emit diagnostics"
  );

  // 2. Complete mode: each individual entry point publishes the terminal stop on a fresh
  // pre-tripped state (no prior `next_or_stop` having latched the boundary).
  for via_state_mut in [false, true] {
    let mut input_try = Input::<NestLexer<'_>, TermCtx<'_>>::with_state_and_context(
      "))",
      RecursionLimiter::with_limitation(NEST_LIMIT),
      InputContext::new(Verbose::new(), DefaultCache::<'_, NestLexer<'_>>::default()),
    );
    {
      let mut inp = input_try.as_ref();
      if via_state_mut {
        *inp.state_mut() = tripped;
      } else {
        inp.set_state(tripped);
      }
      assert!(inp.try_expect_or_stop(|_| true).unwrap_err().is_terminal());
      assert!(inp.at_scanner_stop());
    }

    let mut input_probe = Input::<NestLexer<'_>, TermCtx<'_>>::with_state_and_context(
      "))",
      tripped,
      InputContext::new(Verbose::new(), DefaultCache::<'_, NestLexer<'_>>::default()),
    );
    {
      let mut inp = input_probe.as_ref();
      assert!(matches!(
        inp.probe_close(|_| true).unwrap(),
        CloseStatus::Tripped
      ));
      assert!(inp.at_scanner_stop());
    }

    let mut input_peek = Input::<NestLexer<'_>, TermCtx<'_>>::with_state_and_context(
      "))",
      tripped,
      InputContext::new(Verbose::new(), DefaultCache::<'_, NestLexer<'_>>::default()),
    );
    {
      let mut inp = input_peek.as_ref();
      let (peeked, terminal, _) = inp.peek_with_emitter_terminal::<U2>().unwrap();
      assert!(peeked.is_empty());
      drop(peeked);
      assert!(terminal);
      assert!(inp.at_scanner_stop());
    }
  }

  // 3. Met-ceiling `TokenBudget` with a pre-tripped state must still stop terminally instead of
  // letting `settle_met_ceiling`'s one-shot probe mistake the latched `None` for trailing EOF.
  let mut met_ceiling = Input::<NestLexer<'_>, TermCtx<'_>>::with_state_and_context(
    "))",
    tripped,
    InputContext::new(Verbose::new(), DefaultCache::<'_, NestLexer<'_>>::default())
      .with_token_budget(TokenBudget::with_limitation(0)),
  );
  {
    let mut inp = met_ceiling.as_ref();
    let err = inp.next_or_stop().unwrap_err();
    assert!(err.is_terminal());
    assert!(inp.at_scanner_stop());
    assert!(
      !inp.token_budget().refused_an_item(),
      "already-latched lexer stops before the token-budget probe runs"
    );
  }

  // 4. Non-final Partial mode: terminal beats incomplete — pre-tripped states never surface
  // `Incomplete`, whether injected at construction or via `set_state`.
  let mut partial_next = Input::<NestLexer<'_>, TermCtx<'_>, (), Partial>::with_state_and_context(
    "))",
    tripped,
    InputContext::new(Verbose::new(), DefaultCache::<'_, NestLexer<'_>>::default()),
  );
  {
    let mut inp = partial_next.as_ref();
    assert!(!inp.is_final());
    assert_eq!(
      inp.next().unwrap(),
      None,
      "pre-tripped non-final Partial next must yield Ok(None), never Incomplete"
    );
    assert!(inp.at_scanner_stop());
    let err = inp.next_or_stop().unwrap_err();
    assert!(err.is_terminal());
    assert!(!err.is_incomplete());
  }

  let mut partial_set = Input::<NestLexer<'_>, TermCtx<'_>, (), Partial>::with_state_and_context(
    "()))",
    RecursionLimiter::with_limitation(NEST_LIMIT),
    InputContext::new(Verbose::new(), DefaultCache::<'_, NestLexer<'_>>::default()),
  );
  {
    let mut inp = partial_set.as_ref();
    assert!(!inp.is_final());
    assert_eq!(inp.next().unwrap().unwrap().into_data(), NestTok::LParen);
    inp.set_state(tripped);
    let err = inp.try_expect_or_stop(|_| true).unwrap_err();
    assert!(err.is_terminal());
    assert!(!err.is_incomplete());
    assert!(matches!(
      inp.probe_close(|_| true).unwrap(),
      CloseStatus::Tripped
    ));
    let (peeked, terminal, _) = inp.peek_with_emitter_terminal::<U2>().unwrap();
    assert!(peeked.is_empty());
    assert!(terminal);
  }
}

#[test]
fn input_ref_shared_lexer_and_prefilled_unknown_cache_check_once() {
  use core::{cell::Cell, convert::Infallible};
  use hybrid_arraydeque::typenum::U2;
  use std::rc::Rc;

  use crate::{
    ReadFrontier, ScanLookahead, SimpleSpan, Source,
    cache::{CachedToken, CachedTokenOf, DefaultCache, PeekedTokenExt},
    emitter::{Fatal, Verbose},
    input::{Input, InputContext},
    span::Spanned,
    state::State,
  };

  #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
  struct TokKind;

  impl core::fmt::Display for TokKind {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
      f.write_str("a")
    }
  }

  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  struct Tok;

  impl core::fmt::Display for Tok {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
      f.write_str("a")
    }
  }

  #[derive(Debug, Clone, PartialEq)]
  struct Err0;

  impl From<Infallible> for Err0 {
    fn from(x: Infallible) -> Self {
      match x {}
    }
  }

  impl<'a, T, K: Clone, S, Lang: ?Sized> From<crate::error::UnexpectedToken<'a, T, K, S, Lang>>
    for Err0
  {
    fn from(_: crate::error::UnexpectedToken<'a, T, K, S, Lang>) -> Self {
      Err0
    }
  }

  impl TokenTrait<'_> for Tok {
    type Kind = TokKind;
    type Error = Infallible;
    const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

    fn kind(&self) -> TokKind {
      TokKind
    }

    fn is_trivia(&self) -> bool {
      false
    }
  }

  #[derive(Debug, Clone)]
  struct CntState {
    checked: Rc<Cell<usize>>,
    fast: Rc<Cell<usize>>,
  }

  impl CntState {
    fn new() -> Self {
      Self {
        checked: Rc::new(Cell::new(0)),
        fast: Rc::new(Cell::new(0)),
      }
    }
  }

  impl State for CntState {
    type Error = ();

    fn check(&self) -> Result<(), ()> {
      Ok(())
    }
  }

  struct CntLexer<'a> {
    src: &'a str,
    start: usize,
    end: usize,
    state: CntState,
    latched: bool,
  }

  impl<'a> Lexer<'a> for CntLexer<'a> {
    type State = CntState;
    type Source = str;
    type Token = Tok;
    type Span = SimpleSpan;
    type Offset = usize;

    const CAN_LATCH: bool = true;

    fn new(src: &'a str) -> Self {
      Self {
        src,
        start: 0,
        end: 0,
        state: CntState::new(),
        latched: false,
      }
    }

    fn with_state(src: &'a str, state: CntState) -> Self {
      state.checked.set(state.checked.get() + 1);
      Self {
        src,
        start: 0,
        end: 0,
        state,
        latched: false,
      }
    }

    fn latched(&self) -> bool {
      self.latched
    }

    fn with_state_latched(src: &'a str, state: CntState, latched: bool) -> Self {
      state.fast.set(state.fast.get() + 1);
      Self {
        src,
        start: 0,
        end: 0,
        state,
        latched,
      }
    }

    fn check(&self) -> Result<(), Infallible> {
      Ok(())
    }

    fn state(&self) -> &CntState {
      &self.state
    }

    fn state_mut(&mut self) -> &mut CntState {
      &mut self.state
    }

    fn into_state(self) -> CntState {
      self.state
    }

    fn source(&self) -> &'a str {
      self.src
    }

    fn span(&self) -> SimpleSpan {
      SimpleSpan::new(self.start, self.end)
    }

    fn slice(&self) -> <Self::Source as Source<usize>>::Slice<'a> {
      &self.src[self.start..self.end]
    }

    fn lex(&mut self) -> Option<Result<Tok, Infallible>> {
      if self.latched || self.end >= self.src.len() {
        self.start = self.end;
        return None;
      }
      self.start = self.end;
      self.end += 1;
      Some(Ok(Tok))
    }

    fn read_frontier(&self) -> ReadFrontier<usize> {
      ReadFrontier::SpanEnd
    }

    fn bump(&mut self, n: &usize) {
      self.end += *n;
      self.start = self.end;
    }
  }

  // 1. Shared `&self` `InputRef::lexer()` records nothing on an unresolved external state (so it
  // checks via `with_state` on each call until a `&mut` path resolves the latch); once a `&mut`
  // scan resolves it, subsequent `lexer()` calls use `with_state_latched`.
  type CntCtx<'a> = (Verbose<Err0>, DefaultCache<'a, CntLexer<'a>>);
  let st = CntState::new();
  let mut input = Input::<CntLexer<'_>, CntCtx<'_>>::with_state_and_context(
    "aaa",
    st.clone(),
    InputContext::new(Verbose::new(), DefaultCache::<'_, CntLexer<'_>>::default()),
  );
  {
    let mut inp = input.as_ref();
    let _ = inp.lexer();
    let _ = inp.lexer();
    assert_eq!(
      st.checked.get(),
      2,
      "shared lexer() records nothing on an unresolved external state"
    );
    assert_eq!(st.fast.get(), 0);

    assert!(inp.next().unwrap().is_some());
    assert_eq!(
      st.checked.get(),
      3,
      "first &mut scan resolves the external state once"
    );
    assert_eq!(st.fast.get(), 1);

    let _ = inp.lexer();
    let _ = inp.lexer();
    assert_eq!(st.checked.get(), 3);
    assert_eq!(
      st.fast.get(),
      3,
      "after &mut resolution, shared lexer() uses with_state_latched"
    );

    // Repeated non-matching `sync_through` calls after `set_state` check `with_state` once.
    inp.set_state(st.clone());
    st.checked.set(0);
    st.fast.set(0);
    assert!(inp.sync_through(|_| false, || None).unwrap().is_none());
    assert!(inp.sync_through(|_| false, || None).unwrap().is_none());
    assert_eq!(
      st.checked.get(),
      1,
      "rewinding sync_through preserves the derived entry latch across retries"
    );
    assert_eq!(st.fast.get(), 2);
  }

  // 2. A prefilled `Unknown` `CachedToken::new` in a full 1-entry cache (`Option`) persists its
  // derived latch on the first `peek::<U2>()` overflow so repeated `peek::<U2>()` calls do not
  // repeat `with_state`.
  type OneSlotCtx<'a> = (Fatal<Err0>, Option<CachedTokenOf<'a, CntLexer<'a>>>);
  let st_cache = CntState::new();
  let prefilled = Some(CachedToken::new(
    Spanned::new(SimpleSpan::new(0, 1), Tok),
    st_cache.clone(),
  ));
  let mut one_slot = Input::<CntLexer<'_>, OneSlotCtx<'_>>::with_state_and_context(
    "aaa",
    st_cache.clone(),
    InputContext::new(Fatal::of(), prefilled),
  );
  {
    let mut inp = one_slot.as_ref();
    for _ in 0..3 {
      let peeked = inp.peek::<U2>().unwrap();
      assert_eq!(peeked.len(), 2);
      assert_eq!(*peeked[0].token(), Tok);
      assert_eq!(*peeked[1].token(), Tok);
    }
    assert_eq!(
      st_cache.checked.get(),
      1,
      "prefilled Unknown entry in a full 1-entry cache must check with_state once"
    );
    assert_eq!(st_cache.fast.get(), 3);
  }
}

#[cfg(feature = "std")]
#[test]
fn sync_to_eof_latched_panic_commits_skipped_frontier() {
  use core::convert::Infallible;

  use crate::{
    ReadFrontier, ScanLookahead, SimpleSpan, Source,
    cache::DefaultCache,
    emitter::Verbose,
    input::{Input, InputContext},
  };

  #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
  struct PKind;

  impl core::fmt::Display for PKind {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
      f.write_str("a")
    }
  }

  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  struct PTok;

  impl core::fmt::Display for PTok {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
      f.write_str("a")
    }
  }

  #[derive(Debug, Clone, PartialEq)]
  struct PErr;

  impl From<Infallible> for PErr {
    fn from(x: Infallible) -> Self {
      match x {}
    }
  }

  impl<'a, T, K: Clone, S, Lang: ?Sized> From<crate::error::UnexpectedToken<'a, T, K, S, Lang>>
    for PErr
  {
    fn from(_: crate::error::UnexpectedToken<'a, T, K, S, Lang>) -> Self {
      PErr
    }
  }

  impl TokenTrait<'_> for PTok {
    type Kind = PKind;
    type Error = Infallible;
    const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

    fn kind(&self) -> PKind {
      PKind
    }

    fn is_trivia(&self) -> bool {
      false
    }
  }

  #[derive(Debug, Clone, Copy)]
  struct PanicAt(usize);

  impl crate::state::State for PanicAt {
    type Error = Infallible;

    fn check(&self) -> Result<(), Infallible> {
      Ok(())
    }
  }

  struct EofPanicLatchLexer<'a> {
    src: &'a str,
    start: usize,
    end: usize,
    at_eof: bool,
    panic_on_eof_call: PanicAt,
    eof_latched_calls: core::cell::Cell<usize>,
  }

  impl<'a> Lexer<'a> for EofPanicLatchLexer<'a> {
    type State = PanicAt;
    type Source = str;
    type Token = PTok;
    type Span = SimpleSpan;
    type Offset = usize;

    const CAN_LATCH: bool = true;

    fn new(src: &'a str) -> Self {
      Self::with_state(src, PanicAt(0))
    }

    fn with_state(src: &'a str, panic_on_eof_call: PanicAt) -> Self {
      Self {
        src,
        start: 0,
        end: 0,
        at_eof: false,
        panic_on_eof_call,
        eof_latched_calls: core::cell::Cell::new(0),
      }
    }

    fn latched(&self) -> bool {
      if self.at_eof {
        let n = self.eof_latched_calls.get() + 1;
        self.eof_latched_calls.set(n);
        assert!(
          n != self.panic_on_eof_call.0,
          "injected panic in EOF latched() call #{n}"
        );
      }
      false
    }

    fn check(&self) -> Result<(), Infallible> {
      Ok(())
    }

    fn state(&self) -> &PanicAt {
      &self.panic_on_eof_call
    }

    fn state_mut(&mut self) -> &mut PanicAt {
      &mut self.panic_on_eof_call
    }

    fn into_state(self) -> PanicAt {
      self.panic_on_eof_call
    }

    fn source(&self) -> &'a str {
      self.src
    }

    fn span(&self) -> SimpleSpan {
      SimpleSpan::new(self.start, self.end)
    }

    fn slice(&self) -> <Self::Source as Source<usize>>::Slice<'a> {
      &self.src[self.start..self.end]
    }

    fn lex(&mut self) -> Option<Result<PTok, Infallible>> {
      if self.end >= self.src.len() {
        self.start = self.end;
        self.at_eof = true;
        return None;
      }
      self.start = self.end;
      self.end += 1;
      Some(Ok(PTok))
    }

    fn read_frontier(&self) -> ReadFrontier<usize> {
      ReadFrontier::SpanEnd
    }

    fn bump(&mut self, n: &usize) {
      self.end += *n;
      self.start = self.end;
    }
  }

  type PanicCtx<'a> = (Verbose<PErr>, DefaultCache<'a, EofPanicLatchLexer<'a>>);

  // 1. Committing mode (`sync_to`): an unwind out of EOF `latched()` (both inside
  // `lex_within_boundary` on call #1 and right before `scope.disarm()` on call #2) runs while
  // `ScanScope` is still armed, committing the skipped frontier so retrying duplicates zero
  // diagnostics.
  for panic_call in [1usize, 2usize] {
    let mut input = Input::<EofPanicLatchLexer<'_>, PanicCtx<'_>>::with_state_and_context(
      "aa",
      PanicAt(panic_call),
      InputContext::new(
        Verbose::new(),
        DefaultCache::<'_, EofPanicLatchLexer<'_>>::default(),
      ),
    );
    {
      let mut inp = input.as_ref();
      let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = inp.sync_to(|_| false, || None);
      }));
      assert!(
        caught.is_err(),
        "EOF latched() panic #{panic_call} must unwind"
      );
      assert_eq!(
        inp.span().end(),
        2,
        "armed ScanScope must commit the skipped frontier when EOF latched() panics"
      );
      // Disarm for retry: at EOF must not re-skip or duplicate the two diagnostics.
      *inp.state_mut() = PanicAt(0);
      assert_eq!(inp.next().unwrap(), None);
    }
    let diag_count: usize = input.emitter().errors().values().map(|v| v.len()).sum();
    assert_eq!(
      diag_count, 2,
      "exactly the two skipped tokens were diagnosed, with no duplicates after retry"
    );
  }

  // 2. Rewinding mode (`sync_through`): never invokes `ScanMode::on_eof`'s `latched()` (call #2),
  // so call #2 never fires and rewinds cleanly without panicking.
  let mut rewind_input = Input::<EofPanicLatchLexer<'_>, PanicCtx<'_>>::with_state_and_context(
    "aa",
    PanicAt(2),
    InputContext::new(
      Verbose::new(),
      DefaultCache::<'_, EofPanicLatchLexer<'_>>::default(),
    ),
  );
  {
    let mut inp = rewind_input.as_ref();
    assert!(inp.sync_through(|_| false, || None).unwrap().is_none());
    assert_eq!(inp.span().end(), 0);
  }
  assert!(rewind_input.emitter().errors().is_empty());
}

#[test]
fn trailing_logos_skip_trip_latches_and_stops_terminally() {
  use hybrid_arraydeque::typenum::U2;

  use crate::{
    cache::DefaultCache,
    emitter::Verbose,
    error::{Incomplete, MaybeIncomplete, MaybeTerminal, UnexpectedEot, UnexpectedToken},
    input::{Input, InputContext, Partial, TokenBudget},
  };

  #[derive(Debug, Clone, PartialEq, logos::Logos)]
  #[logos(crate = logos, extras = RecursionLimiter)]
  enum SkipTripTok {
    #[token("a")]
    A,
    #[regex(r"!", |lex| { lex.extras.increase(); logos::Skip })]
    SkipBang,
  }

  #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
  struct SkipTripKind;

  impl core::fmt::Display for SkipTripKind {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
      f.write_str("a")
    }
  }

  impl core::fmt::Display for SkipTripTok {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
      f.write_str("a")
    }
  }

  impl TokenTrait<'_> for SkipTripTok {
    type Kind = SkipTripKind;
    type Error = NestErr;
    const SCAN_LOOKAHEAD: crate::ScanLookahead = crate::ScanLookahead::WithinSpan;

    fn kind(&self) -> SkipTripKind {
      SkipTripKind
    }

    fn is_trivia(&self) -> bool {
      false
    }
  }

  #[derive(Debug, Clone, PartialEq)]
  enum SkipTermErr {
    Lex(NestErr),
    Unexpected,
    Eot { terminal: bool },
    Incomplete,
  }

  impl From<NestErr> for SkipTermErr {
    fn from(e: NestErr) -> Self {
      Self::Lex(e)
    }
  }

  impl<'a, T, K: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, K, S, Lang>> for SkipTermErr {
    fn from(_: UnexpectedToken<'a, T, K, S, Lang>) -> Self {
      Self::Unexpected
    }
  }

  impl<O, Lang: ?Sized> From<UnexpectedEot<O, Lang>> for SkipTermErr {
    fn from(e: UnexpectedEot<O, Lang>) -> Self {
      Self::Eot {
        terminal: e.is_terminal(),
      }
    }
  }

  impl<O> From<Incomplete<O>> for SkipTermErr {
    fn from(_: Incomplete<O>) -> Self {
      Self::Incomplete
    }
  }

  impl MaybeIncomplete for SkipTermErr {
    fn is_incomplete(&self) -> bool {
      matches!(self, Self::Incomplete)
    }
  }

  impl MaybeTerminal for SkipTermErr {
    fn is_terminal(&self) -> bool {
      matches!(self, Self::Eot { terminal: true })
    }
  }

  type SkipLexer<'a> = super::LogosLexer<'a, SkipTripTok>;
  type SkipCtx<'a> = (Verbose<SkipTermErr>, DefaultCache<'a, SkipLexer<'a>>);

  // 1. Direct `LogosLexer`: trailing `Skip` callbacks tripping `extras` before EOF must latch
  // `poisoned` so `latched()` agrees with checked `with_state`.
  let mut direct = SkipLexer::with_state("a!!!", RecursionLimiter::with_limitation(2));
  assert_eq!(direct.lex(), Some(Ok(SkipTripTok::A)));
  assert!(!direct.latched());
  assert_eq!(direct.lex(), None);
  assert!(
    direct.latched(),
    "trailing Skip trip reaching EOF must latch LogosLexer"
  );
  let rebuilt = SkipLexer::with_state("a!!!", direct.into_state());
  assert!(rebuilt.latched());

  // 2. `skip_while` / `sync_to` in Complete mode: trailing `Skip` trip stops terminally instead
  // of committing `(eof_span, failing_state, latched=false)`, so subsequent `next_or_stop`
  // reports a terminal stop and agrees with a no-op `state_mut()` + `next_or_stop`.
  for use_sync_to in [false, true] {
    let mut input = Input::<SkipLexer<'_>, SkipCtx<'_>>::with_state_and_context(
      "a!!!",
      RecursionLimiter::with_limitation(2),
      InputContext::new(Verbose::new(), DefaultCache::<'_, SkipLexer<'_>>::default()),
    );
    {
      let mut inp = input.as_ref();
      let base = inp.scanner_trip_snapshot();
      if use_sync_to {
        assert!(inp.sync_to(|_| false, || None).unwrap().is_none());
      } else {
        inp.skip_while(|_| true).unwrap();
      }
      assert!(
        inp.scanner_tripped_during_attempt(base),
        "trailing Skip trip must increment scanner_trips"
      );
      assert!(inp.at_scanner_stop());
      assert!(inp.next_or_stop().unwrap_err().is_terminal());
      // No-op `state_mut` re-checks from the committed pre-trip state; scanning again hits the
      // same trailing Skip trip and agrees on terminality.
      let _ = inp.state_mut();
      assert!(inp.next_or_stop().unwrap_err().is_terminal());
    }
  }

  // 3. Non-final `Partial` mode: trailing `Skip` trip beats `Incomplete`.
  let mut partial = Input::<SkipLexer<'_>, SkipCtx<'_>, (), Partial>::with_state_and_context(
    "!!!",
    RecursionLimiter::with_limitation(2),
    InputContext::new(Verbose::new(), DefaultCache::<'_, SkipLexer<'_>>::default()),
  );
  {
    let mut inp = partial.as_ref();
    assert!(!inp.is_final());
    let err = inp.next_or_stop().unwrap_err();
    assert!(err.is_terminal());
    assert!(!err.is_incomplete());
    assert!(inp.at_scanner_stop());
    let (peeked, terminal, _) = inp.peek_with_emitter_terminal::<U2>().unwrap();
    assert!(peeked.is_empty());
    assert!(terminal);
  }

  // 4. Met-ceiling `TokenBudget` probing trailing `Skip` that trips `extras`: stops terminally
  // via `lexer.latched()` without spuriously latching `token_budget.refused_an_item()`.
  let mut budgeted = Input::<SkipLexer<'_>, SkipCtx<'_>>::with_state_and_context(
    "a!!!",
    RecursionLimiter::with_limitation(2),
    InputContext::new(Verbose::new(), DefaultCache::<'_, SkipLexer<'_>>::default())
      .with_token_budget(TokenBudget::with_limitation(1)),
  );
  {
    let mut inp = budgeted.as_ref();
    assert_eq!(
      inp.next_or_stop().unwrap().unwrap().into_data(),
      SkipTripTok::A
    );
    let err = inp.next_or_stop().unwrap_err();
    assert!(err.is_terminal());
    assert!(inp.at_scanner_stop());
    assert!(
      !inp.token_budget().refused_an_item(),
      "trailing Skip trip is a lexer-state trip, not a token-budget item refusal"
    );
  }
}

#[test]
fn checkpoint_rollback_preserves_derived_regime_latch_and_isolates_regimes() {
  use core::{cell::Cell, convert::Infallible};
  use std::rc::Rc;

  use crate::{
    ReadFrontier, ScanLookahead, SimpleSpan, Source,
    cache::DefaultCache,
    emitter::Verbose,
    error::{MaybeTerminal, UnexpectedEot, UnexpectedToken},
    input::{Input, InputContext},
    state::State,
  };

  #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
  enum CkpKind {
    Normal,
    Latching,
  }

  impl core::fmt::Display for CkpKind {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
      f.write_str(match self {
        CkpKind::Normal => "a",
        CkpKind::Latching => "!",
      })
    }
  }

  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  struct CkpTok(CkpKind);

  impl core::fmt::Display for CkpTok {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
      write!(f, "{}", self.0)
    }
  }

  #[derive(Debug, Clone, PartialEq)]
  enum CkpErr {
    Unexpected,
    Eot { terminal: bool },
  }

  impl From<Infallible> for CkpErr {
    fn from(x: Infallible) -> Self {
      match x {}
    }
  }

  impl<'a, T, K: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, K, S, Lang>> for CkpErr {
    fn from(_: UnexpectedToken<'a, T, K, S, Lang>) -> Self {
      Self::Unexpected
    }
  }

  impl<O, Lang: ?Sized> From<UnexpectedEot<O, Lang>> for CkpErr {
    fn from(e: UnexpectedEot<O, Lang>) -> Self {
      Self::Eot {
        terminal: e.is_terminal(),
      }
    }
  }

  impl MaybeTerminal for CkpErr {
    fn is_terminal(&self) -> bool {
      matches!(self, Self::Eot { terminal: true })
    }
  }

  impl TokenTrait<'_> for CkpTok {
    type Kind = CkpKind;
    type Error = Infallible;
    const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

    fn kind(&self) -> CkpKind {
      self.0
    }

    fn is_trivia(&self) -> bool {
      false
    }
  }

  #[derive(Debug, Clone)]
  struct TrackedState {
    tripped: bool,
    checked: Rc<Cell<usize>>,
    fast: Rc<Cell<usize>>,
  }

  impl TrackedState {
    fn new(tripped: bool) -> Self {
      Self {
        tripped,
        checked: Rc::new(Cell::new(0)),
        fast: Rc::new(Cell::new(0)),
      }
    }
  }

  impl State for TrackedState {
    type Error = ();

    fn check(&self) -> Result<(), ()> {
      if self.tripped { Err(()) } else { Ok(()) }
    }
  }

  struct TrackedLexer<'a> {
    src: &'a str,
    start: usize,
    end: usize,
    state: TrackedState,
    latched: bool,
  }

  impl<'a> Lexer<'a> for TrackedLexer<'a> {
    type State = TrackedState;
    type Source = str;
    type Token = CkpTok;
    type Span = SimpleSpan;
    type Offset = usize;

    const CAN_LATCH: bool = true;

    fn new(src: &'a str) -> Self {
      Self::with_state(src, TrackedState::new(false))
    }

    fn with_state(src: &'a str, state: TrackedState) -> Self {
      state.checked.set(state.checked.get() + 1);
      let latched = state.check().is_err();
      Self {
        src,
        start: 0,
        end: 0,
        state,
        latched,
      }
    }

    fn latched(&self) -> bool {
      self.latched
    }

    fn with_state_latched(src: &'a str, state: TrackedState, latched: bool) -> Self {
      state.fast.set(state.fast.get() + 1);
      Self {
        src,
        start: 0,
        end: 0,
        state,
        latched,
      }
    }

    fn check(&self) -> Result<(), Infallible> {
      Ok(())
    }

    fn state(&self) -> &TrackedState {
      &self.state
    }

    fn state_mut(&mut self) -> &mut TrackedState {
      &mut self.state
    }

    fn into_state(self) -> TrackedState {
      self.state
    }

    fn source(&self) -> &'a str {
      self.src
    }

    fn span(&self) -> SimpleSpan {
      SimpleSpan::new(self.start, self.end)
    }

    fn slice(&self) -> <Self::Source as Source<usize>>::Slice<'a> {
      &self.src[self.start..self.end]
    }

    fn lex(&mut self) -> Option<Result<CkpTok, Infallible>> {
      if self.latched || self.end >= self.src.len() {
        self.start = self.end;
        return None;
      }
      self.start = self.end;
      self.end += 1;
      match self.src.as_bytes()[self.start] {
        b'!' => {
          self.latched = true;
          Some(Ok(CkpTok(CkpKind::Latching)))
        }
        _ => Some(Ok(CkpTok(CkpKind::Normal))),
      }
    }

    fn read_frontier(&self) -> ReadFrontier<usize> {
      ReadFrontier::SpanEnd
    }

    fn bump(&mut self, n: &usize) {
      self.end += *n;
      self.start = self.end;
    }
  }

  type TrackedCtx<'a> = (Verbose<CkpErr>, DefaultCache<'a, TrackedLexer<'a>>);

  // 1. Repeated `look_ahead(|i| i.next())` (mutable scan inside rollback) followed by
  // `look_ahead(|i| i.lexer())`, `inp.lexer()`, and committed `next()` check the external state
  // ONCE (rollback preserves the latch derived by the first `&mut` path).
  let st = TrackedState::new(false);
  let mut input = Input::<TrackedLexer<'_>, TrackedCtx<'_>>::with_state_and_context(
    "!a",
    st.clone(),
    InputContext::new(
      Verbose::new(),
      DefaultCache::<'_, TrackedLexer<'_>>::default(),
    ),
  );
  {
    let mut inp = input.as_ref();
    for _ in 0..3 {
      let tok = inp.look_ahead(|i| i.next().unwrap().unwrap().into_data().0);
      assert_eq!(tok, CkpKind::Latching);
    }
    for _ in 0..2 {
      let latched = inp.look_ahead(|i| i.lexer().latched());
      assert!(!latched);
    }
    assert!(!inp.lexer().latched());
    assert_eq!(
      inp.next().unwrap().unwrap().into_data().0,
      CkpKind::Latching
    );
  }
  assert_eq!(
    st.checked.get(),
    1,
    "look_ahead rollback must preserve the derived latch from the first &mut checked resume"
  );

  // 2. Multi-regime isolation: regime 0 (`Unlatched`) -> save cp0 -> consume `!` (post-token
  // `Latched`) -> save cp1 -> `set_state(tripped)` (regime 1 `Latched`) -> resolve regime 1 ->
  // restore cp1 (stays `Latched`, zero checks) -> restore cp0 (reconciles to regime 0's
  // `Unlatched`, never polluted by token 1's `Latched` or regime 1's `Latched`, zero checks).
  let st0 = TrackedState::new(false);
  let st1 = TrackedState::new(true);
  let mut multi = Input::<TrackedLexer<'_>, TrackedCtx<'_>>::with_state_and_context(
    "!a",
    st0.clone(),
    InputContext::new(
      Verbose::new(),
      DefaultCache::<'_, TrackedLexer<'_>>::default(),
    ),
  );
  {
    let mut inp = multi.as_ref();
    let cp0 = inp.save();
    assert_eq!(
      inp.next().unwrap().unwrap().into_data().0,
      CkpKind::Latching
    );
    assert_eq!(st0.checked.get(), 1);
    let cp1 = inp.save();

    inp.set_state(st1.clone());
    assert!(inp.next_or_stop().unwrap_err().is_terminal());
    assert_eq!(st1.checked.get(), 1);

    st0.checked.set(0);
    inp.restore(cp1);
    assert!(inp.lexer().latched(), "cp1 keeps post-`!` Latched");
    assert!(inp.next_or_stop().unwrap_err().is_terminal());
    assert_eq!(st0.checked.get(), 0);

    inp.restore(cp0);
    assert!(
      !inp.lexer().latched(),
      "cp0 reconciles to regime 0's initial Unlatched, not token 1 or regime 1"
    );
    assert_eq!(
      inp.next().unwrap().unwrap().into_data().0,
      CkpKind::Latching
    );
    assert_eq!(
      st0.checked.get(),
      0,
      "archived regime 0 initial latch avoids re-running with_state after cross-regime rollback"
    );
  }

  // 3. Unresolved regime 0 saved before `set_state` to tripped regime 1 must NOT import regime 1's
  // `Latched` on restore.
  let st_unres = TrackedState::new(false);
  let st_trip = TrackedState::new(true);
  let mut unres = Input::<TrackedLexer<'_>, TrackedCtx<'_>>::with_state_and_context(
    "aa",
    st_unres.clone(),
    InputContext::new(
      Verbose::new(),
      DefaultCache::<'_, TrackedLexer<'_>>::default(),
    ),
  );
  {
    let mut inp = unres.as_ref();
    let cp0 = inp.save();
    inp.set_state(st_trip.clone());
    assert!(inp.next_or_stop().unwrap_err().is_terminal());
    assert_eq!(st_trip.checked.get(), 1);

    inp.restore(cp0);
    let tok = inp.look_ahead(|i| i.next().unwrap().unwrap().into_data().0);
    assert_eq!(
      tok,
      CkpKind::Normal,
      "unresolved regime 0 must not inherit regime 1's Latched"
    );
    assert!(!inp.lexer().latched());
    assert_eq!(inp.next().unwrap().unwrap().into_data().0, CkpKind::Normal);
    assert_eq!(st_unres.checked.get(), 1);
  }
}

#[test]
fn state_mut_then_lexer_and_mutable_scan_follow_ruling_3() {
  use core::cell::Cell;
  use std::rc::Rc;

  use crate::{
    cache::DefaultCache,
    emitter::Verbose,
    error::{UnexpectedEot, UnexpectedToken},
    input::{Input, InputContext},
    state::State,
  };

  #[derive(Debug, Clone, PartialEq)]
  struct CheckTrippedErr;

  #[derive(Debug, Default, Clone)]
  struct CountingCheckExtras {
    tripped: bool,
    checks: Rc<Cell<usize>>,
  }

  impl CountingCheckExtras {
    fn new(tripped: bool, checks: Rc<Cell<usize>>) -> Self {
      Self { tripped, checks }
    }
  }

  impl State for CountingCheckExtras {
    type Error = CheckTrippedErr;

    fn check(&self) -> Result<(), CheckTrippedErr> {
      self.checks.set(self.checks.get() + 1);
      if self.tripped {
        Err(CheckTrippedErr)
      } else {
        Ok(())
      }
    }
  }

  #[derive(Debug, Clone, PartialEq)]
  enum CheckErr {
    Lex,
    Tripped,
    Unexpected,
    Eot,
  }

  impl From<()> for CheckErr {
    fn from(_: ()) -> Self {
      Self::Lex
    }
  }

  impl From<CheckTrippedErr> for CheckErr {
    fn from(_: CheckTrippedErr) -> Self {
      Self::Tripped
    }
  }

  impl<'a, T, K: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, K, S, Lang>> for CheckErr {
    fn from(_: UnexpectedToken<'a, T, K, S, Lang>) -> Self {
      Self::Unexpected
    }
  }

  impl<O, Lang: ?Sized> From<UnexpectedEot<O, Lang>> for CheckErr {
    fn from(_: UnexpectedEot<O, Lang>) -> Self {
      Self::Eot
    }
  }

  #[derive(Debug, Clone, PartialEq, logos::Logos)]
  #[logos(crate = logos, extras = CountingCheckExtras)]
  enum CheckTok {
    #[token("a")]
    A,
  }

  #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
  struct CheckKind;

  impl core::fmt::Display for CheckKind {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
      f.write_str("a")
    }
  }

  impl core::fmt::Display for CheckTok {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
      f.write_str("a")
    }
  }

  impl TokenTrait<'_> for CheckTok {
    type Kind = CheckKind;
    type Error = CheckErr;
    const SCAN_LOOKAHEAD: crate::ScanLookahead = crate::ScanLookahead::WithinSpan;

    fn kind(&self) -> CheckKind {
      CheckKind
    }

    fn is_trivia(&self) -> bool {
      false
    }
  }

  type CheckLexer<'a> = super::LogosLexer<'a, CheckTok>;
  type CheckCtx<'a> = (Verbose<CheckErr>, DefaultCache<'a, CheckLexer<'a>>);

  let checks = Rc::new(Cell::new(0));
  let mut input = Input::<CheckLexer<'_>, CheckCtx<'_>>::with_state_and_context(
    "aaa",
    CountingCheckExtras::new(false, checks.clone()),
    InputContext::new(
      Verbose::new(),
      DefaultCache::<'_, CheckLexer<'_>>::default(),
    ),
  );
  let mut inp = input.as_ref();

  // 1. `state_mut` to a tripped state, then `lexer()` twice: both are latched and yield `None`
  // without scanning, checking through `with_state` on each `&self` call while unresolved.
  *inp.state_mut() = CountingCheckExtras::new(true, checks.clone());
  checks.set(0);
  let mut l1 = inp.lexer();
  assert!(l1.latched());
  assert_eq!(l1.lex(), None);
  let mut l2 = inp.lexer();
  assert!(l2.latched());
  assert_eq!(l2.lex(), None);
  assert_eq!(
    checks.get(),
    2,
    "unresolved state_mut checks once per &self lexer() call until a &mut path resolves it"
  );

  // 2. `state_mut` to a valid state, then `lexer()`: it is unlatched and lexes tokens.
  *inp.state_mut() = CountingCheckExtras::new(false, checks.clone());
  checks.set(0);
  let mut valid_lex = inp.lexer();
  assert!(!valid_lex.latched());
  assert_eq!(valid_lex.lex(), Some(Ok(CheckTok::A)));

  // 3a. `state_mut` to a valid state, then a scan through `&mut` (`next`), then `lexer()` twice:
  // both `lexer()` calls use the recorded `Unlatched` latch with zero `State::check()` calls.
  *inp.state_mut() = CountingCheckExtras::new(false, checks.clone());
  checks.set(0);
  assert_eq!(inp.next().unwrap().unwrap().into_data(), CheckTok::A);
  assert_eq!(
    checks.get(),
    2,
    "one check in with_state on first &mut resume + one post-scan check in lex()"
  );
  checks.set(0);
  let mut after_valid_1 = inp.lexer();
  let mut after_valid_2 = inp.lexer();
  assert!(!after_valid_1.latched());
  assert!(!after_valid_2.latched());
  assert_eq!(
    checks.get(),
    0,
    "after &mut resolution, lexer() uses with_state_latched without re-running State::check"
  );
  assert_eq!(after_valid_1.lex(), Some(Ok(CheckTok::A)));
  assert_eq!(after_valid_2.lex(), Some(Ok(CheckTok::A)));

  // 3b. `state_mut` to a tripped state, then a scan through `&mut` (`next`), then `lexer()` twice:
  // both `lexer()` calls use the recorded `Latched` latch with zero `State::check()` calls.
  *inp.state_mut() = CountingCheckExtras::new(true, checks.clone());
  checks.set(0);
  assert_eq!(inp.next().unwrap(), None);
  assert!(inp.at_scanner_stop());
  assert_eq!(
    checks.get(),
    1,
    "first &mut scan resolves tripped external state once"
  );
  checks.set(0);
  let mut after_trip_1 = inp.lexer();
  let mut after_trip_2 = inp.lexer();
  assert!(after_trip_1.latched());
  assert!(after_trip_2.latched());
  assert_eq!(after_trip_1.lex(), None);
  assert_eq!(after_trip_2.lex(), None);
  assert_eq!(
    checks.get(),
    0,
    "after &mut resolution of a tripped state, lexer() uses recorded Latched with zero checks"
  );
}

#[cfg(feature = "std")]
#[test]
fn latched_resume_publishes_scanner_trip_before_offset_clone_or_drop_unwind() {
  use core::{cell::Cell, convert::Infallible};
  use hybrid_arraydeque::typenum::U2;
  use std::rc::Rc;

  use crate::{
    ReadFrontier, ScanLookahead, Source,
    cache::DefaultCache,
    emitter::Verbose,
    error::UnexpectedToken,
    input::{Input, InputContext},
  };

  std::thread_local! {
    static CLONE_COUNT: Cell<usize> = const { Cell::new(0) };
    static CLONE_BOMB: Cell<usize> = const { Cell::new(0) };
  }

  #[derive(Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
  struct ArmedOffset(usize);

  impl Clone for ArmedOffset {
    fn clone(&self) -> Self {
      let n = CLONE_COUNT.with(|c| {
        let v = c.get() + 1;
        c.set(v);
        v
      });
      if CLONE_BOMB.with(Cell::get) == n {
        panic!("armed offset clone #{n}");
      }
      Self(self.0)
    }
  }

  #[derive(Debug)]
  struct ArmedSrc<'a>(&'a str);

  impl Source<ArmedOffset> for ArmedSrc<'_> {
    type Slice<'source>
      = &'source str
    where
      Self: 'source;

    fn is_empty(&self) -> bool {
      self.0.is_empty()
    }

    fn len(&self) -> ArmedOffset {
      ArmedOffset(self.0.len())
    }

    fn as_slice(&self) -> Self::Slice<'_> {
      self.0
    }

    fn slice<R>(&self, range: R) -> Option<Self::Slice<'_>>
    where
      R: core::ops::RangeBounds<ArmedOffset>,
    {
      self.0.get((
        range.start_bound().map(|s| s.0),
        range.end_bound().map(|s| s.0),
      ))
    }

    fn find_boundary(&self, index: ArmedOffset) -> ArmedOffset {
      index
    }

    fn is_boundary(&self, index: ArmedOffset) -> bool {
      self.0.is_char_boundary(index.0)
    }
  }

  #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
  struct ArmedSpan {
    start: ArmedOffset,
    end: ArmedOffset,
  }

  impl Span for ArmedSpan {
    type Offset = ArmedOffset;

    fn new(start: ArmedOffset, end: ArmedOffset) -> Self {
      Self { start, end }
    }

    fn into_range(self) -> core::ops::Range<ArmedOffset> {
      self.start..self.end
    }

    fn start_ref(&self) -> &ArmedOffset {
      &self.start
    }

    fn start_mut(&mut self) -> &mut ArmedOffset {
      &mut self.start
    }

    fn into_start(self) -> ArmedOffset {
      self.start
    }

    fn end_ref(&self) -> &ArmedOffset {
      &self.end
    }

    fn end_mut(&mut self) -> &mut ArmedOffset {
      &mut self.end
    }

    fn into_end(self) -> ArmedOffset {
      self.end
    }

    fn bump(&mut self, n: &ArmedOffset) {
      self.end.0 += n.0;
    }
  }

  #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
  struct ArmedKind;

  impl core::fmt::Display for ArmedKind {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
      f.write_str("a")
    }
  }

  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  struct ArmedTok;

  impl core::fmt::Display for ArmedTok {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
      f.write_str("a")
    }
  }

  #[derive(Debug, Clone, PartialEq)]
  struct ArmedErr;

  impl From<Infallible> for ArmedErr {
    fn from(x: Infallible) -> Self {
      match x {}
    }
  }

  impl<'a, T, K: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, K, S, Lang>> for ArmedErr {
    fn from(_: UnexpectedToken<'a, T, K, S, Lang>) -> Self {
      Self
    }
  }

  impl TokenTrait<'_> for ArmedTok {
    type Kind = ArmedKind;
    type Error = Infallible;
    const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

    fn kind(&self) -> ArmedKind {
      ArmedKind
    }

    fn is_trivia(&self) -> bool {
      false
    }
  }

  #[derive(Debug, Clone)]
  struct ArmedState {
    arm_next_clone_bomb: bool,
    panic_on_lexer_drop: Rc<Cell<bool>>,
  }

  impl crate::state::State for ArmedState {
    type Error = Infallible;

    fn check(&self) -> Result<(), Infallible> {
      Ok(())
    }
  }

  struct ArmedLexer<'a> {
    src: &'a ArmedSrc<'a>,
    state: ArmedState,
  }

  impl Drop for ArmedLexer<'_> {
    fn drop(&mut self) {
      if self.state.panic_on_lexer_drop.replace(false) {
        panic!("armed lexer drop after latched with_state");
      }
    }
  }

  impl<'a> Lexer<'a> for ArmedLexer<'a> {
    type State = ArmedState;
    type Source = ArmedSrc<'a>;
    type Token = ArmedTok;
    type Span = ArmedSpan;
    type Offset = ArmedOffset;

    const CAN_LATCH: bool = true;

    fn new(src: &'a ArmedSrc<'a>) -> Self {
      Self::with_state(
        src,
        ArmedState {
          arm_next_clone_bomb: false,
          panic_on_lexer_drop: Rc::new(Cell::new(false)),
        },
      )
    }

    fn with_state(src: &'a ArmedSrc<'a>, state: ArmedState) -> Self {
      Self { src, state }
    }

    fn latched(&self) -> bool {
      if self.state.arm_next_clone_bomb {
        let next_clone = CLONE_COUNT.with(Cell::get) + 1;
        CLONE_BOMB.with(|b| b.set(next_clone));
      }
      true
    }

    fn check(&self) -> Result<(), Infallible> {
      Ok(())
    }

    fn state(&self) -> &ArmedState {
      &self.state
    }

    fn state_mut(&mut self) -> &mut ArmedState {
      &mut self.state
    }

    fn into_state(self) -> ArmedState {
      self.state.clone()
    }

    fn source(&self) -> &'a ArmedSrc<'a> {
      self.src
    }

    fn span(&self) -> ArmedSpan {
      ArmedSpan::new(ArmedOffset(0), ArmedOffset(0))
    }

    fn slice(&self) -> &'a str {
      ""
    }

    fn lex(&mut self) -> Option<Result<ArmedTok, Infallible>> {
      None
    }

    fn read_frontier(&self) -> ReadFrontier<ArmedOffset> {
      ReadFrontier::SpanEnd
    }

    fn bump(&mut self, _n: &ArmedOffset) {
      panic!("latched scanner resume must short-circuit before bump()");
    }
  }

  type ArmedCtx<'a> = (
    Verbose<ArmedErr, ArmedSpan>,
    DefaultCache<'a, ArmedLexer<'a>>,
  );
  let src = ArmedSrc("aa");

  // 1. `Offset::clone` armed inside `latched()` to panic on the very next clone (during
  // `install_latched_boundary`): `scanner_trips` is ALREADY incremented before the unwind on
  // `next`, `peek`, and `sync_to`.
  for op in 0..3 {
    CLONE_COUNT.with(|c| c.set(0));
    CLONE_BOMB.with(|b| b.set(0));
    let state = ArmedState {
      arm_next_clone_bomb: true,
      panic_on_lexer_drop: Rc::new(Cell::new(false)),
    };
    let mut input = Input::<ArmedLexer<'_>, ArmedCtx<'_>>::with_state_and_context(
      &src,
      state,
      InputContext::new(
        Verbose::new(),
        DefaultCache::<'_, ArmedLexer<'_>>::default(),
      ),
    );
    let mut inp = input.as_ref();
    let base = inp.scanner_trip_snapshot();
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match op {
      0 => {
        let _ = inp.next();
      }
      1 => {
        let _ = inp.peek_with_emitter_terminal::<U2>();
      }
      _ => {
        let _ = inp.sync_to(|_| false, || None);
      }
    }));
    CLONE_BOMB.with(|b| b.set(0));
    assert!(
      caught.is_err(),
      "armed offset clone must unwind for op {op}"
    );
    assert!(
      inp.scanner_tripped_during_attempt(base),
      "scanner_trips must be incremented BEFORE offset clone unwind for op {op}"
    );
  }

  // 2. `Lexer::drop` armed to panic after `with_state` observes `latched() == true`: BOTH
  // `scanner_trips` AND `poison_boundary` (`at_scanner_stop()`) are already published before the
  // lexer drops.
  CLONE_BOMB.with(|b| b.set(0));
  let drop_bomb = Rc::new(Cell::new(true));
  let mut drop_input = Input::<ArmedLexer<'_>, ArmedCtx<'_>>::with_state_and_context(
    &src,
    ArmedState {
      arm_next_clone_bomb: false,
      panic_on_lexer_drop: drop_bomb,
    },
    InputContext::new(
      Verbose::new(),
      DefaultCache::<'_, ArmedLexer<'_>>::default(),
    ),
  );
  {
    let mut inp = drop_input.as_ref();
    let base = inp.scanner_trip_snapshot();
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
      let _ = inp.next();
    }));
    assert!(caught.is_err(), "armed lexer drop must unwind");
    assert!(
      inp.scanner_tripped_during_attempt(base),
      "scanner_trips must be published before lexer drop"
    );
    assert!(
      inp.at_scanner_stop(),
      "poison_boundary must be published before lexer drop"
    );
  }
}

// ── A logos error that COINCIDES with a state trip (#267) ────────────────
//
// The section above is the whole precedence question asked of a *token*: the item scanned
// cleanly, `check()` failed after it, and the state error replaces it. A logos callback is
// equally free to mutate `extras` and then return `Err` for the SAME matched item, and that
// item is a completed scan too — the tally moved. The defect this fixture pins is the
// asymmetry: a post-scan check placed inside the token arm treats a lexer error as if nothing
// had been scanned, so the two events happening at once report the *lexer* error, latch
// nothing, and let a recovery loop go on scanning past the configured limit.
//
// SIMULTANEITY IS THE DEFECT'S NAME. Each half alone is already covered — a clean token that
// trips is `logos_lexer_latches_after_limit_error`, and a lexer error that trips nothing is
// `logos_error_without_a_trip_stays_recoverable` below — and each half alone passes under the
// defect. Only the cell where both land on one item separates the two implementations.

/// The precedence fixture's error type. It is also the `logos(error = ...)` type, because the
/// witness needs a callback that can *return* one, and it keeps the two classes apart by value
/// so a test can say which of them was reported rather than only that something failed.
#[derive(Debug, Clone, Default, PartialEq)]
enum TripErr {
  #[default]
  Lex,
  Limit(TokenLimitExceeded),
  Incomplete,
}

impl From<TokenLimitExceeded> for TripErr {
  fn from(e: TokenLimitExceeded) -> Self {
    TripErr::Limit(e)
  }
}

impl<'a, T, Kind: Clone, S, Lang: ?Sized> From<crate::error::UnexpectedToken<'a, T, Kind, S, Lang>>
  for TripErr
{
  fn from(_: crate::error::UnexpectedToken<'a, T, Kind, S, Lang>) -> Self {
    TripErr::Lex
  }
}

impl<O, Lang: ?Sized> From<crate::error::UnexpectedEot<O, Lang>> for TripErr {
  fn from(_: crate::error::UnexpectedEot<O, Lang>) -> Self {
    TripErr::Lex
  }
}

impl From<crate::error::Incomplete<usize>> for TripErr {
  fn from(_: crate::error::Incomplete<usize>) -> Self {
    TripErr::Incomplete
  }
}

impl crate::error::MaybeIncomplete for TripErr {
  fn is_incomplete(&self) -> bool {
    matches!(self, TripErr::Incomplete)
  }
}

#[derive(Debug, Clone, PartialEq, logos::Logos)]
#[logos(crate = logos, extras = TokenLimiter, error = TripErr, skip r"[ \t\r\n]+")]
enum TripTok {
  /// THE WITNESS. One legal callback that both bumps the limiter and fails for the same
  /// matched item, which is the coincidence the adapter has to rank.
  #[regex(r"x", |lex| { lex.extras.increase(); Err::<(), TripErr>(TripErr::Lex) })]
  X,

  /// A lexer error that leaves the state alone — the control for "a raw logos error whose
  /// `check()` is still `Ok` stays an ordinary, recoverable error".
  #[regex(r"e", |_| { Err::<(), TripErr>(TripErr::Lex) })]
  E,

  /// A clean item that only counts, for arranging a trip without a lexer error.
  #[regex(r"n", |lex| { lex.extras.increase(); })]
  N,
}

impl core::fmt::Display for TripTok {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    write!(f, "{}", self.kind())
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum TripKind {
  X,
  E,
  N,
}

impl core::fmt::Display for TripKind {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    f.write_str(match self {
      TripKind::X => "x",
      TripKind::E => "e",
      TripKind::N => "n",
    })
  }
}

impl TokenTrait<'_> for TripTok {
  type Kind = TripKind;
  type Error = TripErr;

  const SCAN_LOOKAHEAD: crate::ScanLookahead = crate::ScanLookahead::Unbounded;

  fn kind(&self) -> TripKind {
    match self {
      TripTok::X => TripKind::X,
      TripTok::E => TripKind::E,
      TripTok::N => TripKind::N,
    }
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

type TripLexer<'a> = super::LogosLexer<'a, TripTok>;

/// Drains a lexer to exhaustion (or to its latch), returning what each call answered and the
/// scan tally the callbacks left behind. `cap` bounds the drain so an unlatched lexer under a
/// tripped limit — the defective behaviour — reports its unbounded scanning as a long list
/// rather than hanging the suite.
fn drain(lexer: &mut TripLexer<'_>, cap: usize) -> (std::vec::Vec<Option<TripErr>>, usize) {
  let mut seen = std::vec::Vec::new();
  for _ in 0..cap {
    match lexer.lex() {
      None => {
        seen.push(None);
        break;
      }
      Some(Ok(_)) => seen.push(Some(TripErr::default())),
      Some(Err(e)) => seen.push(Some(e)),
    }
  }
  let tokens = lexer.state().tokens();
  (seen, tokens)
}

#[test]
fn logos_error_and_simultaneous_trip_returns_the_state_error_and_latches() {
  // The audit's own witness, spelled as it filed it: source `"xx"`, limit zero, a callback that
  // increments extras past the limit and returns a raw logos error for the same matched `x`.
  //
  // What it observed at the audited revision, and what this cell now refuses:
  //
  //   lex #1       -> Some(Err(TripErr::Lex))     <- the raw logos error, state never consulted
  //   state.check  -> Err(TokenLimitExceeded)     <- tripped, and nothing latched
  //   lex #2       -> Some(Err(TripErr::Lex))     <- scanning continues past the limit
  //   scan count   -> 2
  let mut lexer = TripLexer::with_state("xx", TokenLimiter::with_limitation(0));

  let first = lexer.lex();
  assert!(
    matches!(first, Some(Err(TripErr::Limit(_)))),
    "the tripped state outranks the raw logos error it arrived with, got {first:?}"
  );

  let tokens_at_trip = lexer.state().tokens();
  assert_eq!(tokens_at_trip, 1, "exactly one item was scanned");

  for _ in 0..5 {
    assert_eq!(
      lexer.lex(),
      None,
      "latched to EOF, exactly as the token arm latches"
    );
  }
  assert_eq!(
    lexer.state().tokens(),
    tokens_at_trip,
    "bounded work: no further scanning after the latch"
  );
}

#[test]
fn logos_error_without_a_trip_stays_recoverable() {
  // The other half of the ranking, and the reason the repair cannot be "latch on any error":
  // an `e` fails without touching the limiter, so `check()` is `Ok` and the raw logos error is
  // forwarded unchanged. A recovery caller sees every one of them and end of input after.
  let mut lexer = TripLexer::with_state("ee", TokenLimiter::with_limitation(usize::MAX));
  let (seen, tokens) = drain(&mut lexer, 8);

  assert_eq!(
    seen,
    std::vec![Some(TripErr::Lex), Some(TripErr::Lex), None],
    "two ordinary lexer errors, then a genuine end of input — no latch"
  );
  assert_eq!(tokens, 0, "neither error touched the limiter");
}

#[test]
fn a_pre_tripped_state_outranks_a_raw_logos_error() {
  // The trip need not happen ON the failing item: a state already over its limit when the scan
  // begins is the same terminal fact, so the first completed scan reports it whatever that scan
  // produced. Here the item is an `e`, whose callback never touches extras — so the ONLY thing
  // that can turn this into a limit error is a post-scan check that runs on the error arm.
  let mut lexer = TripLexer::with_state("ee", TokenLimiter::with_limitation(0));
  lexer.state_mut().increase();
  assert!(lexer.check().is_err(), "the fixture starts out tripped");

  let (seen, _) = drain(&mut lexer, 8);
  assert!(
    matches!(seen.as_slice(), [Some(TripErr::Limit(_)), None]),
    "the state error is reported once and the lexer latches, got {seen:?}"
  );
}

#[test]
fn a_clean_token_that_trips_is_unchanged() {
  // The existing control, re-run on THIS fixture so the two arms are compared over one lexer:
  // `n` scans cleanly and trips, and that has always reported the state error. A repair that
  // only moved the check must leave this exactly where it was.
  let mut lexer = TripLexer::with_state("nn", TokenLimiter::with_limitation(0));
  let (seen, tokens) = drain(&mut lexer, 8);

  assert!(
    matches!(seen.as_slice(), [Some(TripErr::Limit(_)), None]),
    "a token that trips reports the state error and latches, got {seen:?}"
  );
  assert_eq!(tokens, 1, "bounded work on the token arm too");
}

// ── The same precedence, seen through `InputRef` ─────────────────────────
//
// `InputRef` rebuilds a lexer per operation, so it never inherits the adapter's own latch: it
// asks `check()` itself and records a poison boundary. That half was already right. What it
// could not do was report the *value*, because it builds its trip verdict out of the error
// `lex` already returned — so a trip that arrived wearing a logos error was latched correctly
// and diagnosed wrongly. These two cells read the retained diagnostic rather than the boundary
// for exactly that reason.

type TripCtx<'a> = (
  crate::emitter::Verbose<TripErr>,
  crate::cache::DefaultCache<'a, TripLexer<'a>>,
);

fn tripping_input(
  src: &str,
  limit: usize,
) -> crate::input::Input<'_, TripLexer<'_>, TripCtx<'_>, ()> {
  crate::input::Input::with_state_and_context(
    src,
    TokenLimiter::with_limitation(limit),
    crate::input::InputContext::new(
      crate::emitter::Verbose::<TripErr>::new(),
      crate::cache::DefaultCache::<'_, TripLexer<'_>>::default(),
    ),
  )
}

/// `(ordinary lexer diagnostics, limit diagnostics)` retained by the verbose emitter.
fn retained<'a, Cmpl>(
  input: &crate::input::Input<'a, TripLexer<'a>, TripCtx<'a>, (), Cmpl>,
) -> (usize, usize)
where
  Cmpl: crate::input::Completeness,
{
  let all = input.emitter().errors();
  let lex = all
    .values()
    .flatten()
    .filter(|e| matches!(e, TripErr::Lex))
    .count();
  let limit = all
    .values()
    .flatten()
    .filter(|e| matches!(e, TripErr::Limit(_)))
    .count();
  (lex, limit)
}

#[test]
fn a_complete_scan_diagnoses_the_trip_with_the_state_error() {
  let mut input = tripping_input("xx", 0);
  {
    let mut inp = input.as_ref();
    let before = inp.scanner_trip_snapshot();
    assert_eq!(
      inp.next(),
      Ok(None),
      "the trip is terminal: the scan ends rather than yielding a token"
    );
    assert!(
      inp.scanner_tripped_during_attempt(before),
      "and the terminal probe fired, so the poison boundary latched"
    );
  }
  assert_eq!(
    retained(&input),
    (0, 1),
    "the terminal diagnostic is the STATE error, not the logos error the item arrived with"
  );
}

#[test]
fn a_partial_frontier_diagnoses_the_trip_with_the_state_error() {
  // The frontier case the terminal-first ranking exists for, now with the payload attached:
  // the tripping item ends exactly at a non-final buffer end, where the holdback would
  // otherwise withhold it as `Incomplete`. It is reported as a trip — carrying the state error.
  let mut input = crate::input::Input::<
    TripLexer<'_>,
    TripCtx<'_>,
    (),
    crate::input::Partial,
  >::with_state_and_context(
    "x",
    TokenLimiter::with_limitation(0),
    crate::input::InputContext::new(
      crate::emitter::Verbose::<TripErr>::new(),
      crate::cache::DefaultCache::<'_, TripLexer<'_>>::default(),
    ),
  );
  {
    let mut inp = input.as_ref();
    let before = inp.scanner_trip_snapshot();
    assert_eq!(
      inp.next(),
      Ok(None),
      "terminal beats incomplete: the trip is not withheld for more bytes"
    );
    assert!(
      inp.scanner_tripped_during_attempt(before),
      "and the terminal probe fired at the frontier"
    );
  }
  assert_eq!(
    retained(&input),
    (0, 1),
    "the frontier path reports the state payload too"
  );
}

// ── Provenance: `next()` is not a scan ───────────────────────────────────
//
// The value channel is read off `extras` after `inner.next()` returns, and the temptation is to
// treat "recorded during this call" as "recorded for this item". It is not. `logos` handles
// `Skip` INSIDE the same `next()` — `CallbackResult for Skip` does `lex.trivia(); T::lex(lex)`
// recursively on 0.14/0.15, and 0.16's `_take_action` does `$lex.trivia(); ... continue` — so one
// call can run several DFA scans and several callbacks before it returns an item.
//
// A trivia callback therefore records for a scan that produced NOTHING, and the scan that does
// produce the item may run no callback at all. Freshness cannot tell those apart; the trivia's
// value survives and is read as the item's. Because the skipped scan precedes the item, its
// offset is BELOW the item's real DFA frontier — the one direction that under-reports, which is
// the direction that lets an unstable item be committed.
//
// So a recorded value carries WHICH SCAN recorded it, and the adapter accepts it only for the
// item that scan produced. The key is the scan's start offset: inside a callback `lex.span()`
// is the current match, and `token_start` is reset by `trivia()` before each rescan, so a
// recorder has it for free — and after `next()` the adapter has the returned item's span.

/// Records `(scan start, probed-to)` exactly the way the doc tells a recorder to.
#[derive(Debug, Clone, Default, PartialEq)]
struct PeekRecorder {
  probe: Option<(usize, usize)>,
}

impl crate::state::State for PeekRecorder {
  type Error = TripErr;

  fn check(&self) -> Result<(), Self::Error> {
    Ok(())
  }

  fn take_probe(&mut self) -> Option<crate::state::Probe> {
    self
      .probe
      .take()
      .map(|(from, to)| crate::state::Probe::new(from, to))
  }
}

/// The recorder body both callbacks below share: absolute offsets, keyed by the current match's
/// start, which is what `lex.span()` reports inside a callback.
///
/// `beyond` counts offsets **past the terminator**, not bytes of lookahead. `span.end` is the
/// first offset outside the half-open match, so `beyond == 0` records `span.end` — the
/// one-boundary-byte probe a maximal-munch scan makes — and `beyond == 1` records one offset
/// further. Reading it as a byte count is the off-by-one `Probe::new` now spells out.
fn record(lex: &mut logos::Lexer<'_, TriviaTok>, beyond: usize) {
  let span = lex.span();
  lex.extras.probe = Some((span.start, span.end + beyond));
}

#[derive(Debug, Clone, PartialEq, logos::Logos)]
#[logos(crate = logos, extras = PeekRecorder, error = TripErr)]
enum TriviaTok {
  /// **The witness.** Trivia with a callback: it records and returns `Skip`, so the scan that
  /// records is not the scan whose item `next()` returns. It records only its own end, which is
  /// strictly below the frontier of anything scanned after it.
  #[regex(r"[ \t]+", |lex| { record(lex, 0); logos::Skip })]
  Ws,

  /// The prefix-backtracking pair, both **callback-free**: deciding `Int` probes into the
  /// `Float` arm and rolls back to the accepting prefix, and nothing records that.
  #[regex(r"[0-9]+")]
  Int,
  #[regex(r"[0-9]+\.[0-9]+")]
  Float,
  #[token(".")]
  Dot,

  /// The accept path: a token whose OWN scan records. Provenance must not cost this precision.
  #[regex(r"[a-z]+", |lex| { record(lex, 1); })]
  Word,
}

impl core::fmt::Display for TriviaTok {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    write!(f, "{}", self.kind())
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum TriviaKind {
  Ws,
  Int,
  Float,
  Dot,
  Word,
}

impl core::fmt::Display for TriviaKind {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    f.write_str(match self {
      TriviaKind::Ws => "whitespace",
      TriviaKind::Int => "int",
      TriviaKind::Float => "float",
      TriviaKind::Dot => "dot",
      TriviaKind::Word => "word",
    })
  }
}

impl TokenTrait<'_> for TriviaTok {
  type Kind = TriviaKind;
  type Error = TripErr;

  // `Unbounded` deliberately: it is the answer an item whose own scan recorded nothing must
  // fall back to, and every reject-path cell below reads it. There is no default to fall into
  // any more, so this line is the claim rather than the absence of one.
  const SCAN_LOOKAHEAD: crate::ScanLookahead = crate::ScanLookahead::Unbounded;

  fn kind(&self) -> TriviaKind {
    match self {
      TriviaTok::Ws => TriviaKind::Ws,
      TriviaTok::Int => TriviaKind::Int,
      TriviaTok::Float => TriviaKind::Float,
      TriviaTok::Dot => TriviaKind::Dot,
      TriviaTok::Word => TriviaKind::Word,
    }
  }

  fn is_trivia(&self) -> bool {
    matches!(self, TriviaTok::Ws)
  }
}

type TriviaLexer<'a> = super::LogosLexer<'a, TriviaTok>;

#[test]
fn a_skipped_scans_probe_does_not_answer_for_the_token_that_follows_it() {
  // `"  1."`. One `lex()` call runs two scans: the `Ws` callback records `(0, 2)` and skips,
  // then the DFA rescans from 2, probes into the `Float` arm, hits end of input at 4, and
  // backtracks to `Int@2..3`. That second scan ran no callback, so nothing was recorded FOR IT
  // and the honest answer is the vocabulary's class claim.
  //
  // Under the per-`next()` clear the trivia's `2` survives and is read as the integer's
  // frontier — below the item's real DFA frontier, which is the unsound direction.
  let mut lexer = TriviaLexer::new("  1.");
  assert_eq!(lexer.lex(), Some(Ok(TriviaTok::Int)));
  assert_eq!((lexer.span().start(), lexer.span().end()), (2, 3));
  assert_eq!(
    lexer.read_frontier(),
    crate::ReadFrontier::Unbounded,
    "the skipped trivia's probe belongs to the trivia, not to the integer scanned after it"
  );
}

#[test]
fn a_skipped_scans_probe_does_not_answer_for_the_error_that_follows_it() {
  // The error arm, for the reason the post-scan `check()` covers both arms: a callback can
  // mutate `extras` and the item can still arrive as an `Err`. Here the recording callback runs
  // on the trivia and the item is a raw logos error for `#`, whose scan ran no callback at all.
  let mut lexer = TriviaLexer::new("  #");
  assert_eq!(lexer.lex(), Some(Err(TripErr::Lex)));
  assert_eq!((lexer.span().start(), lexer.span().end()), (2, 3));
  assert_eq!(
    lexer.read_frontier(),
    crate::ReadFrontier::Unbounded,
    "an item that arrives as an error is a completed scan too, and it did not record this"
  );
}

#[test]
fn a_probe_the_items_own_scan_recorded_still_answers_for_it() {
  // The accept path, and the control that keeps the two cells above from passing because the
  // adapter simply stopped reading the channel. Same recording trivia in front, but the `Word`
  // scan records for ITSELF — start 2, matching the item's span start — so the value answers.
  let mut lexer = TriviaLexer::new("  ab");
  assert_eq!(lexer.lex(), Some(Ok(TriviaTok::Word)));
  assert_eq!((lexer.span().start(), lexer.span().end()), (2, 4));
  assert_eq!(
    lexer.read_frontier(),
    crate::ReadFrontier::ReadTo(5),
    "a value recorded by the scan that produced the item is exactly what the channel is for"
  );
}

type TriviaCtx<'a> = (
  crate::emitter::Verbose<TripErr>,
  crate::cache::DefaultCache<'a, TriviaLexer<'a>>,
);

/// Drains a partial input over `src` with the trivia vocabulary, returning the kinds the driver
/// actually YIELDED beside the result that stopped it.
fn run_trivia_partial(
  src: &str,
  is_final: bool,
) -> (std::vec::Vec<TriviaKind>, Result<Option<()>, TripErr>) {
  run_trivia_partial_from(src, PeekRecorder::default(), is_final)
}

/// [`run_trivia_partial`] starting from a state that already carries a value — the shape
/// `InputRef::resume_from` produces, where a recording made by some earlier scan travels in the
/// state into a lexer that never ran it.
fn run_trivia_partial_from(
  src: &str,
  state: PeekRecorder,
  is_final: bool,
) -> (std::vec::Vec<TriviaKind>, Result<Option<()>, TripErr>) {
  let mut input = crate::input::Input::<
    TriviaLexer<'_>,
    TriviaCtx<'_>,
    (),
    crate::input::Partial,
  >::with_state_and_context(
    src,
    state,
    crate::input::InputContext::new(
      crate::emitter::Verbose::<TripErr>::new(),
      crate::cache::DefaultCache::<'_, TriviaLexer<'_>>::default(),
    ),
  );
  if is_final {
    input.seal();
  }
  let mut inp = input.as_ref();
  let mut kinds = std::vec::Vec::new();
  let result = loop {
    match inp.next() {
      Ok(Some(t)) => kinds.push(t.data().kind()),
      Ok(None) => break Ok(None),
      Err(e) => break Err(e),
    }
  };
  (kinds, result)
}

#[test]
fn the_driver_withholds_the_item_a_skipped_scans_probe_would_have_released() {
  // The same defect one level up, where it is an unsoundness rather than a wrong answer.
  //
  // Non-final `"  1."`, buffer end 4. `Int@2..3` reports the trivia's stale `2`; the driver
  // floors that at the item's own span end, 3, and `3 < 4` COMMITS it. Append `5` and the same
  // bytes are one `Float@2..5` — chunked equivalence broken, on exactly the trivia-skipping
  // path the protocol claims to cover.
  assert_eq!(
    run_trivia_partial("  1.", false),
    (std::vec![], Err(TripErr::Incomplete)),
    "nothing may be committed out of a buffer whose last bytes are still being read"
  );

  // The append that proves the withholding was right and not merely conservative.
  assert_eq!(
    run_trivia_partial("  1.5", true).0,
    std::vec![TriviaKind::Float],
    "one byte more and the committed integer was never an integer"
  );
}

#[test]
fn a_probe_left_by_a_scan_that_produced_no_item_does_not_survive_the_next_call() {
  // `"  "` is all trivia: the callback records `(0, 2)`, the rescan hits end of input, and
  // `lex()` returns `None` with a value still sitting in the state. No item was produced, so
  // nothing asks `read_frontier` about it — but the leftover must not be able to reach a later
  // item either. The `take_probe` before each scan is what guarantees that, and it is the guard
  // provenance cannot supply: a rebuilt lexer positioned by `bump` can start an item at exactly
  // the offset a stale value was keyed to.
  let mut lexer = TriviaLexer::new("  ");
  assert_eq!(lexer.lex(), None);
  assert_eq!(lexer.state().probe, Some((0, 2)), "the trivia did record");
  assert_eq!(lexer.lex(), None);
  assert_eq!(
    lexer.state().probe,
    None,
    "the next scan cleared it before running, so no later item can inherit it"
  );
}

#[test]
fn a_probe_restored_with_the_state_cannot_answer_for_a_rebuilt_lexers_first_item() {
  // Why the pre-scan take is kept rather than retired as redundant, spelled as a falsifier.
  //
  // The input layer rebuilds a lexer through `with_state` + `bump`
  // (`InputRef::resume_from`), so a value recorded by some earlier scan — in another lexer, at
  // another buffer length — travels in the state. An equal start is only *evidence* of
  // provenance, and here it is misleading evidence: the state claims a scan from 0 probed to 1,
  // and the rebuilt lexer's first item really does begin at 0, so the check would accept it.
  //
  // `Int@0..1` in `"1."` is decided by probing offset 2 and finding end of input, so accepting
  // the restored `1` is the same under-report the skipped-trivia cells above pin. Taking the
  // value before the scan removes it before any start can be matched against it.
  let mut lexer = TriviaLexer::with_state(
    "1.",
    PeekRecorder {
      probe: Some((0, 1)),
    },
  );
  assert_eq!(lexer.lex(), Some(Ok(TriviaTok::Int)));
  assert_eq!((lexer.span().start(), lexer.span().end()), (0, 1));
  assert_eq!(
    lexer.read_frontier(),
    crate::ReadFrontier::Unbounded,
    "the scan that produced this item recorded nothing — the value arrived with the state"
  );
}

#[test]
fn a_probe_restored_with_the_state_cannot_release_an_item_out_of_a_growing_buffer() {
  // The cell above one level up, where the same accepted value is an unsoundness rather than a
  // wrong answer — and the reason the channel is ONE consuming operation rather than a reader
  // beside a reset.
  //
  // While those were two independently defaulted members, a `State` could override the reader and
  // silently inherit the empty reset. The adapter then called a reset that did nothing, the scan
  // recorded nothing, and provenance ACCEPTED the restored value because the starts matched. A
  // recorded value answers the frontier contract outright, so the vocabulary's honest `Unbounded`
  // was never consulted: `read_frontier` returned `ReadTo(1)`, the driver floored it at the item's
  // own span end — still 1 — and `1 < 2` committed `Int` out of a buffer still being read. One
  // appended byte and the same offsets are `Float@0..3`.
  //
  // `State::take_probe` consumes, so the pre-scan take IS the reset and there is no sibling to
  // inherit. This cell is what fails if that take is ever dropped from `lex`.
  assert_eq!(
    run_trivia_partial_from(
      "1.",
      PeekRecorder {
        probe: Some((0, 1)),
      },
      false,
    ),
    (std::vec![], Err(TripErr::Incomplete)),
    "a value recorded before this lexer existed may not release an item out of a growing buffer"
  );

  // The append that proves the withholding was right and not merely conservative.
  assert_eq!(
    run_trivia_partial_from(
      "1.5",
      PeekRecorder {
        probe: Some((0, 1)),
      },
      true,
    )
    .0,
    std::vec![TriviaKind::Float],
    "one byte more and the committed integer was never an integer"
  );
}

#[test]
fn latched_tail_invariant_blocks_further_lexing_across_peek_look_ahead_and_consume() {
  use core::{cell::Cell, convert::Infallible};
  use std::rc::Rc;

  use crate::{
    Lexer, ReadFrontier, ScanLookahead, SimpleSpan, Token,
    cache::{DefaultCache, PeekedTokenExt},
    emitter::Verbose,
    error::{MaybeTerminal, UnexpectedEot, UnexpectedToken},
    input::{Input, InputContext},
    utils::typenum::{U1, U2},
  };

  #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
  struct SingleKind;

  impl core::fmt::Display for SingleKind {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
      f.write_str("single")
    }
  }

  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  struct SingleTok(u8);

  impl Token<'_> for SingleTok {
    type Kind = SingleKind;
    type Error = Infallible;
    const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

    fn kind(&self) -> Self::Kind {
      SingleKind
    }

    fn is_trivia(&self) -> bool {
      false
    }
  }

  #[derive(Debug, Clone, PartialEq)]
  enum LatchErr {
    Unexpected,
    Eot { terminal: bool },
  }

  impl From<Infallible> for LatchErr {
    fn from(x: Infallible) -> Self {
      match x {}
    }
  }

  impl<'a, T, K: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, K, S, Lang>> for LatchErr {
    fn from(_: UnexpectedToken<'a, T, K, S, Lang>) -> Self {
      Self::Unexpected
    }
  }

  impl<O, Lang: ?Sized> From<UnexpectedEot<O, Lang>> for LatchErr {
    fn from(e: UnexpectedEot<O, Lang>) -> Self {
      Self::Eot {
        terminal: e.is_terminal(),
      }
    }
  }

  impl MaybeTerminal for LatchErr {
    fn is_terminal(&self) -> bool {
      matches!(self, Self::Eot { terminal: true })
    }
  }

  #[derive(Debug, Clone)]
  struct LatchState {
    lex_calls: Rc<Cell<usize>>,
    latched: bool,
  }

  impl crate::state::State for LatchState {
    type Error = Infallible;
    const MAY_FAIL: bool = true;

    fn check(&self) -> Result<(), Self::Error> {
      Ok(())
    }
  }

  struct LatchOnFirstLexer<'a> {
    src: &'a str,
    start: usize,
    end: usize,
    latched: bool,
    state: LatchState,
  }

  impl<'a> Lexer<'a> for LatchOnFirstLexer<'a> {
    type State = LatchState;
    type Source = str;
    type Token = SingleTok;
    type Span = SimpleSpan;
    type Offset = usize;

    const CAN_LATCH: bool = true;

    fn new(src: &'a str) -> Self {
      Self::with_state(
        src,
        LatchState {
          lex_calls: Rc::new(Cell::new(0)),
          latched: false,
        },
      )
    }

    fn with_state(src: &'a str, state: LatchState) -> Self {
      let latched = state.latched;
      Self {
        src,
        start: 0,
        end: 0,
        latched,
        state,
      }
    }

    fn latched(&self) -> bool {
      self.latched
    }

    fn with_state_latched(src: &'a str, state: LatchState, latched: bool) -> Self {
      Self {
        src,
        start: 0,
        end: 0,
        latched,
        state,
      }
    }

    fn check(&self) -> Result<(), Infallible> {
      Ok(())
    }

    fn state(&self) -> &LatchState {
      &self.state
    }

    fn state_mut(&mut self) -> &mut LatchState {
      &mut self.state
    }

    fn into_state(self) -> LatchState {
      self.state
    }

    fn source(&self) -> &'a str {
      self.src
    }

    fn span(&self) -> SimpleSpan {
      SimpleSpan::new(self.start, self.end)
    }

    fn slice(&self) -> &'a str {
      &self.src[self.start..self.end]
    }

    fn lex(&mut self) -> Option<Result<SingleTok, Infallible>> {
      self.state.lex_calls.set(self.state.lex_calls.get() + 1);
      if self.latched || self.end >= self.src.len() {
        return None;
      }
      self.start = self.end;
      self.end += 1;
      self.latched = true;
      self.state.latched = true;
      Some(Ok(SingleTok(self.src.as_bytes()[self.start])))
    }

    fn read_frontier(&self) -> ReadFrontier<usize> {
      ReadFrontier::SpanEnd
    }

    fn bump(&mut self, n: &usize) {
      self.end += *n;
    }
  }

  type LatchCtx<'a> = (Verbose<LatchErr>, DefaultCache<'a, LatchOnFirstLexer<'a>>);

  // 1. `peek::<U2>()` caches tok1 (which latches), consults the tail latch before lexing a second
  // token, reports `terminal == true`, and keeps `lex_calls == 1` across repeated peeks,
  // `look_ahead` rollback, and consuming `tok1` followed by `next()` / `next_or_stop()`.
  let calls = Rc::new(Cell::new(0));
  let mut input = Input::<LatchOnFirstLexer<'_>, LatchCtx<'_>>::with_state_and_context(
    "abc",
    LatchState {
      lex_calls: Rc::clone(&calls),
      latched: false,
    },
    InputContext::new(
      Verbose::new(),
      DefaultCache::<'_, LatchOnFirstLexer<'_>>::default(),
    ),
  );
  {
    let mut inp = input.as_ref();
    let (peeked, terminal, _) = inp.peek_with_emitter_terminal::<U2>().unwrap();
    assert_eq!(peeked.len(), 1);
    assert_eq!(*peeked[0].token(), SingleTok(b'a'));
    drop(peeked);
    assert!(terminal, "latched tail must mark the short peek terminal");
    assert_eq!(calls.get(), 1, "must not call lex() past a latched tail");

    // Second peek must serve the cached latched token without lexing again.
    let (peeked, terminal, _) = inp.peek_with_emitter_terminal::<U2>().unwrap();
    assert_eq!(peeked.len(), 1);
    drop(peeked);
    assert!(terminal);
    assert_eq!(calls.get(), 1);

    // `look_ahead` draining `tok1` and rolling back must preserve both `tok1` and its latched tail.
    let seen = inp.look_ahead(|inp| {
      let tok = inp.next().unwrap().expect("tok1 inside look_ahead");
      assert_eq!(*tok.data(), SingleTok(b'a'));
      assert!(
        inp.next().unwrap().is_none(),
        "must stop after latched tok1 inside look_ahead"
      );
      tok.into_data()
    });
    assert_eq!(seen, SingleTok(b'a'));
    assert_eq!(calls.get(), 1, "look_ahead must not lex past latched tail");

    let (peeked, terminal, _) = inp.peek_with_emitter_terminal::<U2>().unwrap();
    assert_eq!(peeked.len(), 1);
    drop(peeked);
    assert!(terminal);
    assert_eq!(calls.get(), 1);

    // Consuming `tok1` transfers the tail latch onto the committed state.
    let tok = inp.next().unwrap().expect("tok1");
    assert_eq!(*tok.data(), SingleTok(b'a'));
    assert!(
      inp.lexer().latched(),
      "inp.lexer() must observe latched state"
    );
    assert!(inp.next().unwrap().is_none());
    assert!(inp.next_or_stop().unwrap_err().is_terminal());
    assert_eq!(
      calls.get(),
      1,
      "must never lex again after consuming latched tail"
    );
  }

  // 2. `peek::<U1>()` populates only the latched tail (no boundary installed yet); consuming `tok1`
  // transfers `tail_latch` to `state_latch`, so the next read stops with zero further `lex()` calls.
  let calls = Rc::new(Cell::new(0));
  let mut input = Input::<LatchOnFirstLexer<'_>, LatchCtx<'_>>::with_state_and_context(
    "abc",
    LatchState {
      lex_calls: Rc::clone(&calls),
      latched: false,
    },
    InputContext::new(
      Verbose::new(),
      DefaultCache::<'_, LatchOnFirstLexer<'_>>::default(),
    ),
  );
  {
    let mut inp = input.as_ref();
    let peeked = inp.peek::<U1>().unwrap();
    assert_eq!(peeked.len(), 1);
    drop(peeked);
    assert_eq!(calls.get(), 1);
    assert!(
      !inp.at_scanner_stop(),
      "U1 peek stopped on count, not boundary"
    );
    assert!(
      inp.lexer().latched(),
      "tail latch must make inp.lexer() latched"
    );

    let tok = inp.next().unwrap().expect("tok1");
    assert_eq!(*tok.data(), SingleTok(b'a'));
    assert!(
      inp.lexer().latched(),
      "transferred state latch must remain latched"
    );
    assert!(inp.next_or_stop().unwrap_err().is_terminal());
    assert!(inp.at_scanner_stop());
    assert_eq!(
      calls.get(),
      1,
      "transferred latch must stop without lexing again"
    );
  }
}

#[cfg(feature = "std")]
#[test]
fn exact_token_budget_does_not_suppress_terminal_eof_latch() {
  use crate::{
    SimpleSpan, Token,
    cache::DefaultCache,
    emitter::Verbose,
    error::{MaybeTerminal, UnexpectedEot, UnexpectedToken},
    input::{Input, InputContext, TokenBudget},
    lexer::ScanLookahead,
  };
  use core::convert::Infallible;

  #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
  struct EofKind;

  impl core::fmt::Display for EofKind {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
      f.write_str("eof-tok")
    }
  }

  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  struct EofTok(u8);

  impl Token<'_> for EofTok {
    type Kind = EofKind;
    type Error = Infallible;
    const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

    fn kind(&self) -> Self::Kind {
      EofKind
    }

    fn is_trivia(&self) -> bool {
      false
    }
  }

  #[derive(Debug, Clone, PartialEq)]
  enum EofErr {
    Unexpected,
    Eot { terminal: bool },
  }

  impl From<Infallible> for EofErr {
    fn from(x: Infallible) -> Self {
      match x {}
    }
  }

  impl<'a, T, K: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, K, S, Lang>> for EofErr {
    fn from(_: UnexpectedToken<'a, T, K, S, Lang>) -> Self {
      Self::Unexpected
    }
  }

  impl<O, Lang: ?Sized> From<UnexpectedEot<O, Lang>> for EofErr {
    fn from(e: UnexpectedEot<O, Lang>) -> Self {
      Self::Eot {
        terminal: e.is_terminal(),
      }
    }
  }

  impl MaybeTerminal for EofErr {
    fn is_terminal(&self) -> bool {
      matches!(self, Self::Eot { terminal: true })
    }
  }

  #[derive(Debug, Clone, Default)]
  struct EofLatchState {
    latched: bool,
  }

  impl crate::state::State for EofLatchState {
    type Error = Infallible;
    const MAY_FAIL: bool = true;

    fn check(&self) -> Result<(), Self::Error> {
      Ok(())
    }
  }

  /// Emits one byte token per byte and latches while returning `None` on its first EOF poll.
  struct LatchOnEofLexer<'a> {
    src: &'a str,
    start: usize,
    end: usize,
    latched: bool,
    state: EofLatchState,
  }

  impl<'a> Lexer<'a> for LatchOnEofLexer<'a> {
    type State = EofLatchState;
    type Source = str;
    type Token = EofTok;
    type Span = SimpleSpan;
    type Offset = usize;

    const CAN_LATCH: bool = true;

    fn new(src: &'a str) -> Self {
      Self::with_state(src, EofLatchState::default())
    }

    fn with_state(src: &'a str, state: EofLatchState) -> Self {
      let latched = state.latched;
      Self {
        src,
        start: 0,
        end: 0,
        latched,
        state,
      }
    }

    fn latched(&self) -> bool {
      self.latched
    }

    fn with_state_latched(src: &'a str, state: EofLatchState, latched: bool) -> Self {
      Self {
        src,
        start: 0,
        end: 0,
        latched,
        state,
      }
    }

    fn check(&self) -> Result<(), Infallible> {
      Ok(())
    }

    fn state(&self) -> &EofLatchState {
      &self.state
    }

    fn state_mut(&mut self) -> &mut EofLatchState {
      &mut self.state
    }

    fn into_state(self) -> EofLatchState {
      self.state
    }

    fn source(&self) -> &'a str {
      self.src
    }

    fn span(&self) -> SimpleSpan {
      SimpleSpan::new(self.start, self.end)
    }

    fn slice(&self) -> &'a str {
      &self.src[self.start..self.end]
    }

    fn lex(&mut self) -> Option<Result<EofTok, Infallible>> {
      if self.latched {
        return None;
      }
      self.start = self.end;
      if self.start >= self.src.len() {
        self.state.latched = true;
        self.latched = true;
        return None;
      }
      let b = self.src.as_bytes()[self.start];
      self.end = self.start + 1;
      Some(Ok(EofTok(b)))
    }

    fn read_frontier(&self) -> crate::ReadFrontier<usize> {
      crate::ReadFrontier::SpanEnd
    }

    fn bump(&mut self, n: &usize) {
      self.end += *n;
    }
  }

  type EofCtx<'a> = (Verbose<EofErr>, DefaultCache<'a, LatchOnEofLexer<'a>>);

  // 1. Minimal empty-source case with budget 0: `next_or_stop` must still observe the terminal
  // EOF latch rather than returning ordinary EOF via the positional shortcut.
  let mut empty_budget = Input::<LatchOnEofLexer<'_>, EofCtx<'_>>::with_state_and_context(
    "",
    EofLatchState::default(),
    InputContext::new(
      Verbose::new(),
      DefaultCache::<'_, LatchOnEofLexer<'_>>::default(),
    )
    .with_token_budget(TokenBudget::with_limitation(0)),
  );
  {
    let mut inp = empty_budget.as_ref();
    let base = inp.scanner_trip_snapshot();
    let err = inp.next_or_stop().unwrap_err();
    assert!(
      err.is_terminal(),
      "budget 0 over empty source must still observe latched EOF stop"
    );
    assert!(inp.at_scanner_stop());
    assert!(inp.scanner_tripped_during_attempt(base));
  }

  // 2. Non-empty source of length N with exact budget N: after consuming all N tokens, the
  // EOF poll must observe the terminal latch identically to an unlimited budget.
  let mut exact_budget = Input::<LatchOnEofLexer<'_>, EofCtx<'_>>::with_state_and_context(
    "ab",
    EofLatchState::default(),
    InputContext::new(
      Verbose::new(),
      DefaultCache::<'_, LatchOnEofLexer<'_>>::default(),
    )
    .with_token_budget(TokenBudget::with_limitation(2)),
  );
  {
    let mut inp = exact_budget.as_ref();
    assert_eq!(inp.next().unwrap().unwrap().into_data(), EofTok(b'a'));
    assert_eq!(inp.next().unwrap().unwrap().into_data(), EofTok(b'b'));
    let base = inp.scanner_trip_snapshot();
    let err = inp.next_or_stop().unwrap_err();
    assert!(
      err.is_terminal(),
      "exact budget N must match unlimited scan on latched EOF"
    );
    assert!(inp.at_scanner_stop());
    assert!(inp.scanner_tripped_during_attempt(base));
  }
}

#[cfg(feature = "std")]
#[test]
fn panicking_drop_during_rollback_eviction_clears_tail_latch() {
  use crate::{
    SimpleSpan, Token,
    cache::DefaultCache,
    emitter::Verbose,
    error::{UnexpectedEot, UnexpectedToken},
    input::{Input, InputContext},
    lexer::ScanLookahead,
    utils::typenum::U1,
  };
  use core::{cell::Cell, convert::Infallible};
  use std::rc::Rc;

  #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
  struct BombKind;

  impl core::fmt::Display for BombKind {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
      f.write_str("bomb")
    }
  }

  #[derive(Debug, Clone)]
  struct BombTok {
    byte: u8,
    bomb: Rc<Cell<bool>>,
  }

  impl Drop for BombTok {
    fn drop(&mut self) {
      if self.bomb.take() {
        panic!("armed token drop during rollback eviction");
      }
    }
  }

  impl Token<'_> for BombTok {
    type Kind = BombKind;
    type Error = Infallible;
    const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

    fn kind(&self) -> Self::Kind {
      BombKind
    }

    fn is_trivia(&self) -> bool {
      false
    }
  }

  #[derive(Debug, Clone, PartialEq)]
  enum BombErr {
    Unexpected,
    Eot,
  }

  impl From<Infallible> for BombErr {
    fn from(x: Infallible) -> Self {
      match x {}
    }
  }

  impl<'a, T, K: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, K, S, Lang>> for BombErr {
    fn from(_: UnexpectedToken<'a, T, K, S, Lang>) -> Self {
      Self::Unexpected
    }
  }

  impl<O, Lang: ?Sized> From<UnexpectedEot<O, Lang>> for BombErr {
    fn from(_: UnexpectedEot<O, Lang>) -> Self {
      Self::Eot
    }
  }

  #[derive(Debug, Clone)]
  struct BombState {
    bomb: Rc<Cell<bool>>,
    latch_byte: u8,
    latched: bool,
  }

  impl crate::state::State for BombState {
    type Error = Infallible;
    const MAY_FAIL: bool = true;

    fn check(&self) -> Result<(), Self::Error> {
      Ok(())
    }
  }

  struct BombLatchLexer<'a> {
    src: &'a str,
    start: usize,
    end: usize,
    latched: bool,
    state: BombState,
  }

  impl<'a> Lexer<'a> for BombLatchLexer<'a> {
    type State = BombState;
    type Source = str;
    type Token = BombTok;
    type Span = SimpleSpan;
    type Offset = usize;

    const CAN_LATCH: bool = true;

    fn new(src: &'a str) -> Self {
      Self::with_state(
        src,
        BombState {
          bomb: Rc::new(Cell::new(false)),
          latch_byte: b'a',
          latched: false,
        },
      )
    }

    fn with_state(src: &'a str, state: BombState) -> Self {
      let latched = state.latched;
      Self {
        src,
        start: 0,
        end: 0,
        latched,
        state,
      }
    }

    fn latched(&self) -> bool {
      self.latched
    }

    fn with_state_latched(src: &'a str, state: BombState, latched: bool) -> Self {
      Self {
        src,
        start: 0,
        end: 0,
        latched,
        state,
      }
    }

    fn check(&self) -> Result<(), Infallible> {
      Ok(())
    }

    fn state(&self) -> &BombState {
      &self.state
    }

    fn state_mut(&mut self) -> &mut BombState {
      &mut self.state
    }

    fn into_state(self) -> BombState {
      self.state
    }

    fn source(&self) -> &'a str {
      self.src
    }

    fn span(&self) -> SimpleSpan {
      SimpleSpan::new(self.start, self.end)
    }

    fn slice(&self) -> &'a str {
      &self.src[self.start..self.end]
    }

    fn lex(&mut self) -> Option<Result<BombTok, Infallible>> {
      if self.latched {
        return None;
      }
      self.start = self.end;
      if self.start >= self.src.len() {
        return None;
      }
      let byte = self.src.as_bytes()[self.start];
      self.end = self.start + 1;
      if byte == self.state.latch_byte {
        self.state.latched = true;
        self.latched = true;
      }
      Some(Ok(BombTok {
        byte,
        bomb: Rc::clone(&self.state.bomb),
      }))
    }

    fn read_frontier(&self) -> crate::ReadFrontier<usize> {
      crate::ReadFrontier::SpanEnd
    }

    fn bump(&mut self, n: &usize) {
      self.end += *n;
    }
  }

  type BombCtx<'a> = (Verbose<BombErr>, DefaultCache<'a, BombLatchLexer<'a>>);

  // 1. `pop_back` tail prune during rollback at offset 0: if the evicted latched token's Drop
  // panics, catching the panic must NOT leave an orphaned `Latched` tail poisoning offset 0.
  let bomb = Rc::new(Cell::new(false));
  let mut input = Input::<BombLatchLexer<'_>, BombCtx<'_>>::with_state_and_context(
    "ab",
    BombState {
      bomb: Rc::clone(&bomb),
      latch_byte: b'a',
      latched: false,
    },
    InputContext::new(
      Verbose::new(),
      DefaultCache::<'_, BombLatchLexer<'_>>::default(),
    ),
  );
  {
    let mut inp = input.as_ref();
    let ckp = inp.save();
    assert_eq!(inp.peek::<U1>().unwrap().len(), 1);
    bomb.set(true);
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
      inp.restore(ckp);
    }));
    assert!(caught.is_err(), "armed token Drop must panic on pop_back");
    assert!(
      !inp.lexer().latched(),
      "tail latch must be cleared before dropping evicted token"
    );
    let tok = inp
      .next()
      .unwrap()
      .expect("offset 0 must remain readable after interrupted rollback eviction");
    assert_eq!(tok.into_data().byte, b'a');
  }

  // 2. `reconcile_cache_geometry` (`cursor < front_start`) eviction sibling: save at 0, consume
  // `a` (offset 1), peek latched `b` (front_start = 1 > cursor = 0), arm Drop, and restore to 0.
  let bomb2 = Rc::new(Cell::new(false));
  let mut input2 = Input::<BombLatchLexer<'_>, BombCtx<'_>>::with_state_and_context(
    "ab",
    BombState {
      bomb: Rc::clone(&bomb2),
      latch_byte: b'b',
      latched: false,
    },
    InputContext::new(
      Verbose::new(),
      DefaultCache::<'_, BombLatchLexer<'_>>::default(),
    ),
  );
  {
    let mut inp = input2.as_ref();
    let ckp = inp.save();
    assert_eq!(inp.next().unwrap().unwrap().into_data().byte, b'a');
    assert_eq!(inp.peek::<U1>().unwrap().len(), 1);
    bomb2.set(true);
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
      inp.restore(ckp);
    }));
    assert!(
      caught.is_err(),
      "armed token Drop must panic during reconcile_cache_geometry"
    );
    assert!(
      !inp.lexer().latched(),
      "geometry eviction must clear tail latch before dropping last cached token"
    );
    let tok = inp
      .next()
      .unwrap()
      .expect("committed offset 1 must remain readable after interrupted geometry eviction");
    assert_eq!(tok.into_data().byte, b'b');
  }
}

#[cfg(feature = "std")]
#[test]
fn explicitly_latched_error_is_terminal_in_partial_and_fatal_paths() {
  use crate::{
    SimpleSpan, Token,
    cache::DefaultCache,
    emitter::{Fatal, Verbose},
    error::{Incomplete, MaybeIncomplete, MaybeTerminal, UnexpectedEot, UnexpectedToken},
    input::{Input, InputContext, Partial},
    lexer::ScanLookahead,
  };

  #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
  struct SentKind;

  impl core::fmt::Display for SentKind {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
      f.write_str("sent")
    }
  }

  #[derive(Debug, Clone, PartialEq, Eq)]
  struct SentLexErr;

  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  struct SentTok;

  impl Token<'_> for SentTok {
    type Kind = SentKind;
    type Error = SentLexErr;
    const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

    fn kind(&self) -> Self::Kind {
      SentKind
    }

    fn is_trivia(&self) -> bool {
      false
    }
  }

  #[derive(Debug, Clone, PartialEq)]
  enum SentErr {
    Lex,
    Unexpected,
    Eot { terminal: bool },
    Incomplete,
  }

  impl From<SentLexErr> for SentErr {
    fn from(_: SentLexErr) -> Self {
      Self::Lex
    }
  }

  impl<'a, T, K: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, K, S, Lang>> for SentErr {
    fn from(_: UnexpectedToken<'a, T, K, S, Lang>) -> Self {
      Self::Unexpected
    }
  }

  impl<O, Lang: ?Sized> From<UnexpectedEot<O, Lang>> for SentErr {
    fn from(e: UnexpectedEot<O, Lang>) -> Self {
      Self::Eot {
        terminal: e.is_terminal(),
      }
    }
  }

  impl<O> From<Incomplete<O>> for SentErr {
    fn from(_: Incomplete<O>) -> Self {
      Self::Incomplete
    }
  }

  impl MaybeIncomplete for SentErr {
    fn is_incomplete(&self) -> bool {
      matches!(self, Self::Incomplete)
    }
  }

  impl MaybeTerminal for SentErr {
    fn is_terminal(&self) -> bool {
      matches!(self, Self::Eot { terminal: true })
    }
  }

  #[derive(Debug, Clone, Default)]
  struct SentState {
    latched: bool,
  }

  impl crate::state::State for SentState {
    type Error = SentLexErr;
    const MAY_FAIL: bool = true;

    fn check(&self) -> Result<(), Self::Error> {
      // Deliberately returns `Ok(())` while terminality is signalled via `Lexer::latched`.
      Ok(())
    }
  }

  struct ExplicitLatchErrLexer<'a> {
    src: &'a str,
    start: usize,
    end: usize,
    latched: bool,
    state: SentState,
  }

  impl<'a> Lexer<'a> for ExplicitLatchErrLexer<'a> {
    type State = SentState;
    type Source = str;
    type Token = SentTok;
    type Span = SimpleSpan;
    type Offset = usize;

    const CAN_LATCH: bool = true;

    fn new(src: &'a str) -> Self {
      Self::with_state(src, SentState::default())
    }

    fn with_state(src: &'a str, state: SentState) -> Self {
      let latched = state.latched;
      Self {
        src,
        start: 0,
        end: 0,
        latched,
        state,
      }
    }

    fn latched(&self) -> bool {
      self.latched
    }

    fn with_state_latched(src: &'a str, state: SentState, latched: bool) -> Self {
      Self {
        src,
        start: 0,
        end: 0,
        latched,
        state,
      }
    }

    fn check(&self) -> Result<(), SentLexErr> {
      Ok(())
    }

    fn state(&self) -> &SentState {
      &self.state
    }

    fn state_mut(&mut self) -> &mut SentState {
      &mut self.state
    }

    fn into_state(self) -> SentState {
      self.state
    }

    fn source(&self) -> &'a str {
      self.src
    }

    fn span(&self) -> SimpleSpan {
      SimpleSpan::new(self.start, self.end)
    }

    fn slice(&self) -> &'a str {
      &self.src[self.start..self.end]
    }

    fn lex(&mut self) -> Option<Result<SentTok, SentLexErr>> {
      if self.latched {
        return None;
      }
      self.start = self.end;
      if self.start >= self.src.len() {
        return None;
      }
      let byte = self.src.as_bytes()[self.start];
      self.end = self.start + 1;
      if byte == b'!' {
        self.state.latched = true;
        self.latched = true;
        Some(Err(SentLexErr))
      } else {
        Some(Ok(SentTok))
      }
    }

    fn read_frontier(&self) -> crate::ReadFrontier<usize> {
      crate::ReadFrontier::SpanEnd
    }

    fn bump(&mut self, n: &usize) {
      self.end += *n;
    }
  }

  // 1. Non-final `Partial` mode: an explicitly latched error at the buffer end must NOT be
  // withheld as `Incomplete`; it must emit, latch the boundary, and count a scanner trip.
  type PartialVerboseCtx<'a> = (
    Verbose<SentErr>,
    DefaultCache<'a, ExplicitLatchErrLexer<'a>>,
  );
  let mut partial =
    Input::<ExplicitLatchErrLexer<'_>, PartialVerboseCtx<'_>, (), Partial>::with_state_and_context(
      "!",
      SentState::default(),
      InputContext::new(
        Verbose::new(),
        DefaultCache::<'_, ExplicitLatchErrLexer<'_>>::default(),
      ),
    );
  {
    let mut inp = partial.as_ref();
    let base = inp.scanner_trip_snapshot();
    let res = inp.next();
    assert!(
      matches!(res, Ok(None)),
      "explicitly latched error on non-final boundary must stop terminally, got {res:?}"
    );
    assert!(inp.at_scanner_stop());
    assert!(inp.scanner_tripped_during_attempt(base));
  }

  // 2. Rejecting (`Fatal`) emitter: `classify` must publish the trip and boundary before
  // `settle_fatal` returns the rejected error.
  type FatalCtx<'a> = (Fatal<SentErr>, DefaultCache<'a, ExplicitLatchErrLexer<'a>>);
  let mut fatal = Input::<ExplicitLatchErrLexer<'_>, FatalCtx<'_>>::with_state_and_context(
    "!a",
    SentState::default(),
    InputContext::new(
      Fatal::of(),
      DefaultCache::<'_, ExplicitLatchErrLexer<'_>>::default(),
    ),
  );
  {
    let mut inp = fatal.as_ref();
    let base = inp.scanner_trip_snapshot();
    assert_eq!(inp.next().unwrap_err(), SentErr::Lex);
    assert!(
      inp.at_scanner_stop(),
      "fatal reject of explicitly latched error must leave poison boundary latched"
    );
    assert!(
      inp.scanner_tripped_during_attempt(base),
      "fatal reject of explicitly latched error must count scanner trip"
    );
  }
}

#[cfg(feature = "std")]
#[test]
fn regime_archive_stays_bounded_across_repeated_attempts_and_rekeys() {
  use crate::{
    cache::DefaultCache,
    emitter::Verbose,
    input::{Input, InputContext},
    state::RecursionLimiter,
  };

  type NestCtx<'a> = (Verbose<NestErr>, DefaultCache<'a, NestLexer<'a>>);
  let src = "()".repeat(80);

  // 1. Repeated successful attempts at constant checkpoint depth 1, each calling `set_state`
  // and consuming a token: committed checkpoints must retire their pending/archived entries so
  // the archive stays empty after each commit instead of growing linearly with N.
  let mut input = Input::<NestLexer<'_>, NestCtx<'_>>::with_state_and_context(
    &src,
    RecursionLimiter::with_limitation(200),
    InputContext::new(Verbose::new(), DefaultCache::<'_, NestLexer<'_>>::default()),
  );
  {
    let mut inp = input.as_ref();
    for _ in 0..64 {
      let ok = inp.attempt(|inp| {
        // Each iteration enters at `UnknownRegime`, resolves the regime by lexing one token,
        // re-keys via `set_state` (archiving the resolved regime for the live attempt checkpoint
        // and leaving the next iteration at `UnknownRegime`), then commits.
        let _ = inp.next().unwrap()?;
        inp.set_state(RecursionLimiter::with_limitation(200));
        assert_eq!(
          inp.regime_archive_lens(),
          (1, 1),
          "depth-1 attempt must keep exactly one pending and one archived entry"
        );
        Some(())
      });
      assert_eq!(ok, Some(()));
      assert_eq!(
        inp.regime_archive_lens(),
        (0, 0),
        "committed attempt must retire both pending and archived regime entries"
      );
    }
    // Also verify repeated attempts that call `set_state` and then consume a token inside each
    // attempt stay bounded at (0, 0) once resolved.
    for _ in 0..32 {
      let ok = inp.attempt(|inp| {
        inp.set_state(RecursionLimiter::with_limitation(200));
        let _ = inp.next().unwrap()?;
        Some(())
      });
      assert_eq!(ok, Some(()));
      assert_eq!(inp.regime_archive_lens(), (0, 0));
    }
  }

  // 2. A single long-lived outer checkpoint saved at `UnknownRegime`, followed by repeated
  // `set_state` + lex re-keys with no inner checkpoints: only the checkpoint-referenced outer
  // regime is archived (size stays (1, 1) across 64 re-keys), and restoring the outer checkpoint
  // still reconciles its initial latch and clears the archive to (0, 0).
  let mut input2 = Input::<NestLexer<'_>, NestCtx<'_>>::with_state_and_context(
    &src,
    RecursionLimiter::with_limitation(200),
    InputContext::new(Verbose::new(), DefaultCache::<'_, NestLexer<'_>>::default()),
  );
  {
    let mut inp = input2.as_ref();
    let outer = inp.save();
    assert_eq!(inp.regime_archive_lens(), (1, 0));
    let _ = inp
      .next()
      .unwrap()
      .expect("resolve outer regime initial latch");
    for _ in 0..64 {
      inp.set_state(RecursionLimiter::with_limitation(200));
      let _ = inp
        .next()
        .unwrap()
        .expect("resolve transient rekeyed regime");
      assert_eq!(
        inp.regime_archive_lens(),
        (1, 1),
        "unreferenced transient regimes must not grow the archive under a single outer checkpoint"
      );
    }
    inp.restore(outer);
    assert_eq!(
      inp.regime_archive_lens(),
      (0, 0),
      "restoring the sole outer checkpoint must clear pending and archived entries"
    );
    assert!(!inp.lexer().latched());
    assert!(inp.next().unwrap().is_some());
  }

  // 3. Abandoned session points (`begin_point()` dropped with the handle) must be pruned when
  // the next handle is borrowed via `as_ref()`, retiring both pending and archived entries.
  let mut input3 = Input::<NestLexer<'_>, NestCtx<'_>>::with_state_and_context(
    &src,
    RecursionLimiter::with_limitation(200),
    InputContext::new(Verbose::new(), DefaultCache::<'_, NestLexer<'_>>::default()),
  );
  {
    let mut inp = input3.as_ref();
    let _abandoned = inp.begin_point();
    let _ = inp.next().unwrap().expect("resolve abandoned regime");
    inp.set_state(RecursionLimiter::with_limitation(200));
    assert_eq!(inp.regime_archive_lens(), (1, 1));
  }
  {
    let inp = input3.as_ref();
    assert_eq!(
      inp.regime_archive_lens(),
      (0, 0),
      "borrowing a fresh handle must prune archive entries from abandoned session points"
    );
  }

  // 4. Open N `UnknownRegime` checkpoints before the first read, resolve the initial latch with
  // `next()`, then open and commit younger checkpoints: the younger commits carry a known latch
  // and must leave the N pending archive entries untouched until those outer points commit.
  let mut input4 = Input::<NestLexer<'_>, NestCtx<'_>>::with_state_and_context(
    &src,
    RecursionLimiter::with_limitation(200),
    InputContext::new(Verbose::new(), DefaultCache::<'_, NestLexer<'_>>::default()),
  );
  {
    let mut inp = input4.as_ref();
    let mut outer_pts = std::vec::Vec::new();
    for _ in 0..16 {
      outer_pts.push(inp.begin_point());
    }
    assert_eq!(inp.regime_archive_lens(), (16, 0));
    let _ = inp.next().unwrap().expect("resolve initial latch");
    for _ in 0..64 {
      let inner = inp.begin_point();
      inp.commit_point(inner);
      assert_eq!(inp.regime_archive_lens(), (16, 0));
    }
    while let Some(pt) = outer_pts.pop() {
      inp.commit_point(pt);
    }
    assert_eq!(inp.regime_archive_lens(), (0, 0));
  }
}

#[cfg(feature = "std")]
#[test]
fn interrupted_geometry_eviction_preserves_unconsumed_prefix() {
  use crate::{
    SimpleSpan, Token,
    cache::DefaultCache,
    emitter::Verbose,
    error::{UnexpectedEot, UnexpectedToken},
    input::{Input, InputContext},
    lexer::ScanLookahead,
    utils::typenum::U3,
  };
  use core::cell::Cell;
  use std::rc::Rc;

  #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
  struct PrefixKind;

  impl core::fmt::Display for PrefixKind {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
      f.write_str("prefix")
    }
  }

  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  struct PrefixLexErr;

  #[derive(Debug, Clone)]
  struct PrefixTok {
    byte: u8,
    panic_byte: Rc<Cell<u8>>,
  }

  impl Drop for PrefixTok {
    fn drop(&mut self) {
      if self.panic_byte.get() == self.byte {
        self.panic_byte.set(0);
        panic!("armed token drop on byte {}", self.byte as char);
      }
    }
  }

  impl Token<'_> for PrefixTok {
    type Kind = PrefixKind;
    type Error = PrefixLexErr;
    const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

    fn kind(&self) -> Self::Kind {
      PrefixKind
    }

    fn is_trivia(&self) -> bool {
      false
    }
  }

  #[derive(Debug, Clone, PartialEq)]
  enum PrefixErr {
    Lex,
    Unexpected,
    Eot,
  }

  impl From<PrefixLexErr> for PrefixErr {
    fn from(_: PrefixLexErr) -> Self {
      Self::Lex
    }
  }

  impl<'a, T, K: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, K, S, Lang>> for PrefixErr {
    fn from(_: UnexpectedToken<'a, T, K, S, Lang>) -> Self {
      Self::Unexpected
    }
  }

  impl<O, Lang: ?Sized> From<UnexpectedEot<O, Lang>> for PrefixErr {
    fn from(_: UnexpectedEot<O, Lang>) -> Self {
      Self::Eot
    }
  }

  #[derive(Debug, Clone)]
  struct PrefixState {
    panic_byte: Rc<Cell<u8>>,
    tripped: bool,
  }

  impl crate::state::State for PrefixState {
    type Error = PrefixLexErr;
    const MAY_FAIL: bool = true;

    fn check(&self) -> Result<(), Self::Error> {
      if self.tripped {
        Err(PrefixLexErr)
      } else {
        Ok(())
      }
    }
  }

  /// Skips ASCII spaces, yields single-byte tokens, and trips on `'!'`.
  struct PrefixLexer<'a> {
    src: &'a str,
    start: usize,
    end: usize,
    latched: bool,
    state: PrefixState,
  }

  impl<'a> Lexer<'a> for PrefixLexer<'a> {
    type State = PrefixState;
    type Source = str;
    type Token = PrefixTok;
    type Span = SimpleSpan;
    type Offset = usize;

    const CAN_LATCH: bool = true;

    fn new(src: &'a str) -> Self {
      Self::with_state(
        src,
        PrefixState {
          panic_byte: Rc::new(Cell::new(0)),
          tripped: false,
        },
      )
    }

    fn with_state(src: &'a str, state: PrefixState) -> Self {
      let latched = state.tripped;
      Self {
        src,
        start: 0,
        end: 0,
        latched,
        state,
      }
    }

    fn latched(&self) -> bool {
      self.latched
    }

    fn with_state_latched(src: &'a str, state: PrefixState, latched: bool) -> Self {
      Self {
        src,
        start: 0,
        end: 0,
        latched,
        state,
      }
    }

    fn check(&self) -> Result<(), PrefixLexErr> {
      crate::state::State::check(&self.state)
    }

    fn state(&self) -> &PrefixState {
      &self.state
    }

    fn state_mut(&mut self) -> &mut PrefixState {
      &mut self.state
    }

    fn into_state(self) -> PrefixState {
      self.state
    }

    fn source(&self) -> &'a str {
      self.src
    }

    fn span(&self) -> SimpleSpan {
      SimpleSpan::new(self.start, self.end)
    }

    fn slice(&self) -> &'a str {
      &self.src[self.start..self.end]
    }

    fn lex(&mut self) -> Option<Result<PrefixTok, PrefixLexErr>> {
      if self.latched {
        return None;
      }
      let bytes = self.src.as_bytes();
      while self.end < bytes.len() && bytes[self.end] == b' ' {
        self.end += 1;
      }
      self.start = self.end;
      if self.start >= bytes.len() {
        return None;
      }
      let byte = bytes[self.start];
      self.end = self.start + 1;
      if byte == b'!' {
        self.state.tripped = true;
        self.latched = true;
        Some(Err(PrefixLexErr))
      } else {
        Some(Ok(PrefixTok {
          byte,
          panic_byte: Rc::clone(&self.state.panic_byte),
        }))
      }
    }

    fn read_frontier(&self) -> crate::ReadFrontier<usize> {
      crate::ReadFrontier::SpanEnd
    }

    fn bump(&mut self, n: &usize) {
      self.end += *n;
    }
  }

  type PrefixCtx<'a> = (Verbose<PrefixErr>, DefaultCache<'a, PrefixLexer<'a>>);

  // Arm both `b'a'` (front token) and `b'b'` (newest token) over `" ab!"`: because geometry
  // eviction pops newest-first, interrupting on either token must never silently skip `'a'`.
  for arm in [b'a', b'b'] {
    let panic_byte = Rc::new(Cell::new(0));
    let mut input = Input::<PrefixLexer<'_>, PrefixCtx<'_>>::with_state_and_context(
      " ab!",
      PrefixState {
        panic_byte: Rc::clone(&panic_byte),
        tripped: false,
      },
      InputContext::new(
        Verbose::new(),
        DefaultCache::<'_, PrefixLexer<'_>>::default(),
      ),
    );
    {
      let mut inp = input.as_ref();
      let ckp = inp.save();
      assert_eq!(inp.peek::<U3>().unwrap().len(), 2);
      panic_byte.set(arm);
      let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        inp.restore(ckp);
      }));
      assert!(caught.is_err(), "armed drop on {} must panic", arm as char);
      let first = inp
        .next()
        .unwrap()
        .expect("first unconsumed token must remain readable");
      assert_eq!(
        first.into_data().byte,
        b'a',
        "interrupted eviction on {} must not silently skip 'a'",
        arm as char
      );
      let second = inp
        .next()
        .unwrap()
        .expect("second unconsumed token must follow 'a'");
      assert_eq!(second.into_data().byte, b'b');
    }
  }
}

#[cfg(feature = "std")]
#[test]
fn interrupted_rollback_retires_session_point_and_bounds_archive() {
  use crate::{
    SimpleSpan, Token,
    cache::DefaultCache,
    emitter::Verbose,
    error::{UnexpectedEot, UnexpectedToken},
    input::{Input, InputContext},
    lexer::ScanLookahead,
    utils::typenum::U1,
  };
  use core::{cell::Cell, convert::Infallible};
  use std::rc::Rc;

  #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
  struct GuardKind;

  impl core::fmt::Display for GuardKind {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
      f.write_str("guard")
    }
  }

  #[derive(Debug, Clone)]
  struct GuardTok(Rc<Cell<bool>>);

  impl Drop for GuardTok {
    fn drop(&mut self) {
      if self.0.take() {
        panic!("armed token drop during session rollback");
      }
    }
  }

  impl Token<'_> for GuardTok {
    type Kind = GuardKind;
    type Error = Infallible;
    const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

    fn kind(&self) -> Self::Kind {
      GuardKind
    }

    fn is_trivia(&self) -> bool {
      false
    }
  }

  #[derive(Debug, Clone, PartialEq)]
  enum GuardErr {
    Unexpected,
    Eot,
  }

  impl From<Infallible> for GuardErr {
    fn from(x: Infallible) -> Self {
      match x {}
    }
  }

  impl<'a, T, K: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, K, S, Lang>> for GuardErr {
    fn from(_: UnexpectedToken<'a, T, K, S, Lang>) -> Self {
      Self::Unexpected
    }
  }

  impl<O, Lang: ?Sized> From<UnexpectedEot<O, Lang>> for GuardErr {
    fn from(_: UnexpectedEot<O, Lang>) -> Self {
      Self::Eot
    }
  }

  #[derive(Debug, Clone)]
  struct GuardState(Rc<Cell<bool>>);

  impl crate::state::State for GuardState {
    type Error = Infallible;
    const MAY_FAIL: bool = true;

    fn check(&self) -> Result<(), Self::Error> {
      Ok(())
    }
  }

  struct GuardLexer<'a> {
    src: &'a str,
    start: usize,
    end: usize,
    latched: bool,
    state: GuardState,
  }

  impl<'a> Lexer<'a> for GuardLexer<'a> {
    type State = GuardState;
    type Source = str;
    type Token = GuardTok;
    type Span = SimpleSpan;
    type Offset = usize;

    const CAN_LATCH: bool = true;

    fn new(src: &'a str) -> Self {
      Self::with_state(src, GuardState(Rc::new(Cell::new(false))))
    }

    fn with_state(src: &'a str, state: GuardState) -> Self {
      Self {
        src,
        start: 0,
        end: 0,
        latched: false,
        state,
      }
    }

    fn latched(&self) -> bool {
      self.latched
    }

    fn with_state_latched(src: &'a str, state: GuardState, latched: bool) -> Self {
      Self {
        src,
        start: 0,
        end: 0,
        latched,
        state,
      }
    }

    fn check(&self) -> Result<(), Infallible> {
      Ok(())
    }

    fn state(&self) -> &GuardState {
      &self.state
    }

    fn state_mut(&mut self) -> &mut GuardState {
      &mut self.state
    }

    fn into_state(self) -> GuardState {
      self.state
    }

    fn source(&self) -> &'a str {
      self.src
    }

    fn span(&self) -> SimpleSpan {
      SimpleSpan::new(self.start, self.end)
    }

    fn slice(&self) -> &'a str {
      &self.src[self.start..self.end]
    }

    fn lex(&mut self) -> Option<Result<GuardTok, Infallible>> {
      if self.latched {
        return None;
      }
      self.start = self.end;
      if self.start >= self.src.len() {
        return None;
      }
      self.end = self.start + 1;
      Some(Ok(GuardTok(Rc::clone(&self.state.0))))
    }

    fn read_frontier(&self) -> crate::ReadFrontier<usize> {
      crate::ReadFrontier::SpanEnd
    }

    fn bump(&mut self, n: &usize) {
      self.end += *n;
    }
  }

  type GuardCtx<'a> = (Verbose<GuardErr>, DefaultCache<'a, GuardLexer<'a>>);

  // 1. Repeated interrupted `rollback_point` + `set_state` at depth 1 must retire the consumed
  // checkpoint's lineage and archive entries rather than stranding them across iterations.
  let bomb = Rc::new(Cell::new(false));
  let mut input = Input::<GuardLexer<'_>, GuardCtx<'_>>::with_state_and_context(
    "abcd",
    GuardState(Rc::clone(&bomb)),
    InputContext::new(
      Verbose::new(),
      DefaultCache::<'_, GuardLexer<'_>>::default(),
    ),
  );
  {
    let mut inp = input.as_ref();
    for _ in 0..32 {
      let pt = inp.begin_point();
      assert_eq!(inp.regime_archive_lens(), (1, 0));
      assert_eq!(inp.peek::<U1>().unwrap().len(), 1);
      bomb.set(true);
      let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        inp.rollback_point(pt);
      }));
      assert!(caught.is_err());
      assert_eq!(
        inp.live_checkpoints_len(),
        0,
        "interrupted rollback_point must retire its lineage entry"
      );
      assert_eq!(
        inp.regime_archive_lens(),
        (0, 0),
        "interrupted rollback_point must retire its regime archive entry"
      );
      inp.set_state(GuardState(Rc::clone(&bomb)));
      assert_eq!(
        inp.regime_archive_lens(),
        (0, 0),
        "subsequent set_state must not archive against a retired interrupted point"
      );
    }
  }

  // 2. An interrupted inner rollback must retire only the inner point and leave an outer live
  // point intact and settleable.
  let bomb2 = Rc::new(Cell::new(false));
  let mut input2 = Input::<GuardLexer<'_>, GuardCtx<'_>>::with_state_and_context(
    "abcd",
    GuardState(Rc::clone(&bomb2)),
    InputContext::new(
      Verbose::new(),
      DefaultCache::<'_, GuardLexer<'_>>::default(),
    ),
  );
  {
    let mut inp = input2.as_ref();
    let outer = inp.begin_point();
    let inner = inp.begin_point();
    assert_eq!(inp.live_checkpoints_len(), 2);
    assert_eq!(inp.regime_archive_lens(), (2, 0));
    assert_eq!(inp.peek::<U1>().unwrap().len(), 1);
    bomb2.set(true);
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
      inp.rollback_point(inner);
    }));
    assert!(caught.is_err());
    assert_eq!(inp.live_checkpoints_len(), 1);
    assert_eq!(inp.regime_archive_lens(), (1, 0));
    inp.commit_point(outer);
    assert_eq!(inp.live_checkpoints_len(), 0);
    assert_eq!(inp.regime_archive_lens(), (0, 0));
  }
}

#[test]
fn logos_lexer_new_latches_when_default_extras_fails_check() {
  #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
  struct AlwaysFailErr;

  #[derive(Debug, Clone, Default)]
  struct FailingDefaultState;

  impl crate::state::State for FailingDefaultState {
    type Error = AlwaysFailErr;
    const MAY_FAIL: bool = true;

    fn check(&self) -> Result<(), AlwaysFailErr> {
      Err(AlwaysFailErr)
    }
  }

  #[derive(Debug, Clone, PartialEq, logos::Logos)]
  #[logos(crate = logos, extras = FailingDefaultState, error = AlwaysFailErr)]
  enum FailingDefaultTok {
    #[token("a")]
    A,
  }

  impl TokenTrait<'_> for FailingDefaultTok {
    type Kind = TestKind;
    type Error = AlwaysFailErr;
    const SCAN_LOOKAHEAD: crate::ScanLookahead = crate::ScanLookahead::WithinSpan;

    fn kind(&self) -> TestKind {
      TestKind::Num
    }

    fn is_trivia(&self) -> bool {
      false
    }
  }

  let mut fresh = super::LogosLexer::<FailingDefaultTok>::new("a");
  assert!(
    fresh.latched(),
    "LogosLexer::new must start latched when Default extras fails State::check"
  );
  assert!(fresh.lex().is_none());

  let state = super::LogosLexer::<FailingDefaultTok>::new("a").into_state();
  let mut resumed = super::LogosLexer::<FailingDefaultTok>::with_state("a", state);
  assert!(resumed.latched());
  assert!(resumed.lex().is_none());
}
