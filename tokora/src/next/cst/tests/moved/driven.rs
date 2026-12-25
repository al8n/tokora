//! The cells of `cst/sink/tests.rs` that drive an input, or that stand on a lexer or a wrapper of
//! their own.
//!
//! Not moved: `sink_bound_to_a_foreign_source_is_refused`,
//! `sink_bound_to_a_prefix_of_the_parsed_source_is_refused` and
//! `sink_bound_to_a_longer_extent_than_the_parse_is_accepted_at_the_seam`, since the input hands its
//! source to the sink and nothing is compared.

use std::{vec, vec::Vec};

use super::*;
use crate::{
  ParseAttempt,
  next::{
    Failure, Input, Limits, PResult, ParseInput, ParserContext,
    combinator::node,
    cst::{EventMark, LosslessContext, TriviaPolicy, parse_lossless},
    input::Commit,
    problem::Problem,
  },
};

type Sinking<'inp, M = Verbose<TestErr>> =
  ParserContext<'inp, MiniLexer<'inp>, TestErr, Sink<'inp, MiniLexer<'inp>, M>>;
/// A context whose emitter is any one.
type Over<'inp, M> = ParserContext<'inp, MiniLexer<'inp>, TestErr, M>;
type Ir<'inp, M> = Input<'inp, Over<'inp, M>>;

/// Forwards what an emitter has to say to `inner`, but `bind`, which it leaves out, and `token`,
/// which each wrapper says for itself.
macro_rules! forwards {
  () => {
    fn mark(&mut self) -> Self::Mark {
      self.0.mark()
    }

    fn rewind(&mut self, to: &usize, mark: Self::Mark) {
      self.0.rewind(to, mark);
    }

    fn error(&mut self, span: SimpleSpan, error: TestErr) -> Result<(), TestErr> {
      self.0.error(span, error)
    }

    fn lexer_error(&mut self, span: SimpleSpan, error: MiniErr) -> Result<(), TestErr> {
      Emitter::<MiniLexer<'inp>, TestErr>::lexer_error(&mut self.0, span, error)
    }
  };
}

// ── Every way to go back ───────────────────────────────────────────────────────

/// Forwards what is required, and nothing else.
struct Passing<E>(E);

impl<'inp, E> Emitter<'inp, MiniLexer<'inp>, TestErr> for Passing<E>
where
  E: Emitter<'inp, MiniLexer<'inp>, TestErr>,
{
  type Mark = E::Mark;

  forwards!();
}

/// Consumes one token of `"!a!b!c!d"`, with the lexer error in front of it.
fn eat<'inp, M>(inp: &mut Ir<'inp, M>)
where
  M: Emitter<'inp, MiniLexer<'inp>, TestErr> + 'inp,
{
  let _ = inp.next().expect("collects").expect("a token");
}

/// Each way to go back, with the number of tokens that stay consumed.
const WAYS: &[(&str, usize)] = &[
  ("attempt, accepted", 1),
  ("attempt, declined", 0),
  ("try_attempt, accepted", 1),
  ("try_attempt, failed", 0),
  ("look_ahead", 0),
  ("begin, committed", 1),
  ("begin, dropped", 0),
  ("begin with the commit policy, dropped", 1),
  ("savepoints: back to the first, then commit", 1),
  ("savepoints, dropped", 0),
  ("session points: one kept inside one rolled back", 0),
  ("raw: the older kept first, then back to the younger", 1),
  ("raw: the younger kept first, then back to the older", 0),
  ("raw: just dropped", 1),
];

fn go<'inp, M>(way: &str, inp: &mut Ir<'inp, M>)
where
  M: Emitter<'inp, MiniLexer<'inp>, TestErr> + 'inp,
{
  match way {
    "attempt, accepted" | "attempt, declined" => {
      let accept = way.ends_with("accepted");
      let got = inp.attempt(|inp| {
        eat(inp);
        accept.then_some(())
      });
      assert_eq!(got.is_some(), accept);
    }
    "try_attempt, accepted" | "try_attempt, failed" => {
      let accept = way.ends_with("accepted");
      let got: Result<(), ()> = inp.try_attempt(|inp| {
        eat(inp);
        accept.then_some(()).ok_or(())
      });
      assert_eq!(got.is_ok(), accept);
    }
    "look_ahead" => inp.look_ahead(eat),
    "begin, committed" => {
      let mut txn = inp.begin();
      eat(&mut txn);
      txn.commit();
    }
    "begin, dropped" => {
      let mut txn = inp.begin();
      eat(&mut txn);
    }
    "begin with the commit policy, dropped" => {
      let mut txn = inp.begin_with::<Commit>();
      eat(&mut txn);
    }
    "savepoints: back to the first, then commit" => {
      let mut txn = inp.begin_stacked();
      eat(&mut txn);
      let first = txn.savepoint();
      eat(&mut txn);
      let _second = txn.savepoint();
      eat(&mut txn);
      txn.rollback_to(first);
      txn.commit();
    }
    "savepoints, dropped" => {
      let mut txn = inp.begin_stacked();
      eat(&mut txn);
      let _first = txn.savepoint();
      eat(&mut txn);
    }
    "session points: one kept inside one rolled back" => {
      let outer = inp.begin_point();
      eat(inp);
      let inner = inp.begin_point();
      eat(inp);
      inp.commit_point(inner);
      inp.rollback_point(outer);
    }
    "raw: the older kept first, then back to the younger" => {
      let older = inp.save();
      eat(inp);
      let younger = inp.save();
      eat(inp);
      inp.commit(older);
      inp.restore(younger);
    }
    "raw: the younger kept first, then back to the older" => {
      let older = inp.save();
      eat(inp);
      let younger = inp.save();
      eat(inp);
      inp.commit(younger);
      inp.restore(older);
    }
    "raw: just dropped" => {
      let _dropped = inp.save();
      eat(inp);
    }
    other => unreachable!("no such way: {other}"),
  }
}

/// Eats one token, goes one way over `emitter`, and hands the emitter back.
fn after<M>(way: &str, emitter: M) -> M
where
  M: Emitter<'static, MiniLexer<'static>, TestErr> + 'static,
{
  let mut inp = Ir::<'static, M>::new("!a!b!c!d", emitter);
  eat(&mut inp);
  go(way, &mut inp);
  inp.into_emitter()
}

#[test]
fn every_way_to_go_back_over_verbose() {
  for (way, kept) in WAYS {
    let verbose = after(way, Verbose::<TestErr>::new());
    assert_eq!(verbose.diagnostics().count(), 1 + kept, "{way}");
  }
}

#[test]
fn every_way_to_go_back_over_a_wrapper() {
  for (way, kept) in WAYS {
    let alone = after(way, Passing(Verbose::<TestErr>::new()));
    assert_eq!(alone.0.diagnostics().count(), 1 + kept, "{way}, alone");
    let sink = after(
      way,
      Sink::new("!a!b!c!d", Passing(Verbose::<TestErr>::new()), profile()),
    );
    assert_eq!(
      sink.inner_ref().0.diagnostics().count(),
      1 + kept,
      "{way}, in a sink"
    );
  }
}

// ── Where a recovery's node may begin ──────────────────────────────────────────

const DECLINING_DOORS: [&str; 3] = ["attempt", "attempt_parse", "look_ahead"];

type FloorInput<'inp> = Input<'inp, Sinking<'inp>>;

fn declined<'inp>(
  door: &str,
  inp: &mut FloorInput<'inp>,
  body: impl FnOnce(&mut FloorInput<'inp>),
) {
  match door {
    "attempt" => {
      let declined: Option<()> = inp.attempt(|inp| {
        body(inp);
        None
      });
      assert!(declined.is_none());
    }
    "attempt_parse" => {
      let declined: PResult<'inp, ParseAttempt<()>, Sinking<'inp>> = inp.attempt_parse(|inp| {
        body(inp);
        Ok(ParseAttempt::Decline)
      });
      assert!(matches!(declined, Ok(ParseAttempt::Decline)));
    }
    "look_ahead" => inp.look_ahead(body),
    other => unreachable!("no such door: {other}"),
  }
}

/// Runs `script` over `"abcd"`, then reports a hole over everything it consumed. Returns the number
/// of tokens in front of the hole's error node, which is where it begins; `None` when there was no
/// token left to wrap. The old cell read the same number off the events.
fn wrap_start_after(script: impl FnOnce(&mut FloorInput<'static>)) -> Option<usize> {
  let mut inp = FloorInput::<'static>::new("abcd", verbose_sink("abcd"));
  script(&mut inp);
  let consumed = inp.offset();
  inp
    .emitter_mut()
    .skipped(span(0, consumed), consumed)
    .expect("verbose collects");
  let (green, _emitter) = inp.into_emitter().finish_partial(K_ROOT);
  let root = tree(green.expect("balanced"));
  let mut before = 0;
  for child in root.children_with_tokens() {
    match child {
      rowan::NodeOrToken::Node(node) if node.kind() == K_ERR => return Some(before),
      _ => before += 1,
    }
  }
  None
}

fn consume(inp: &mut FloorInput<'_>) {
  let _ = inp.next().expect("verbose collects").expect("a token");
}

#[test]
fn a_point_abandoned_in_a_declined_scope_does_not_raise_the_floor() {
  for door in DECLINING_DOORS {
    let start = wrap_start_after(|inp| {
      consume(inp);
      declined(door, inp, |inp| {
        let _abandoned = inp.begin_point();
      });
      assert_eq!(inp.points(), 0, "{door}: the rollback abandoned the point");
    });
    assert_eq!(start, Some(0), "{door}: the hole wraps the token before it");
  }
}

#[test]
fn a_point_committed_in_a_declined_scope_keeps_the_floor_it_raised() {
  for door in DECLINING_DOORS {
    let start = wrap_start_after(|inp| {
      consume(inp);
      let point = inp.begin_point();
      declined(door, inp, |inp| inp.commit_point(point));
    });
    assert_eq!(start, None, "{door}: the committed token is not wrapped");
  }
}

#[test]
fn a_point_abandoned_in_nested_declined_scopes_does_not_raise_the_floor() {
  for outer in DECLINING_DOORS {
    for inner in DECLINING_DOORS {
      let start = wrap_start_after(|inp| {
        consume(inp);
        declined(outer, inp, |inp| {
          declined(inner, inp, |inp| {
            let _abandoned = inp.begin_point();
          });
        });
      });
      assert_eq!(start, Some(0), "{outer}, {inner}");
    }
  }
}

#[test]
fn an_empty_accept_in_a_declined_scope_does_not_raise_the_floor() {
  for door in DECLINING_DOORS {
    let start = wrap_start_after(|inp| {
      consume(inp);
      declined(door, inp, |inp| {
        assert!(inp.attempt(|_| Some(())).is_some());
      });
    });
    assert_eq!(start, Some(0), "{door}");
  }
}

#[test]
fn a_rollback_does_not_lower_the_floor_below_an_earlier_commit() {
  for door in DECLINING_DOORS {
    let start = wrap_start_after(|inp| {
      consume(inp);
      let point = inp.begin_point();
      inp.commit_point(point);
      consume(inp);
      declined(door, inp, |inp| {
        consume(inp);
        assert!(inp.attempt(|_| Some(())).is_some());
      });
    });
    assert_eq!(start, Some(1), "{door}: only the first token was committed");
  }
}

// ── What flows to the tree ─────────────────────────────────────────────────────

/// Stands in front of a sink and writes down each token that is told to it: the old cells read the
/// same spans off the events.
struct Watch<'inp>(VerboseSink<'inp>, Vec<SimpleSpan>);

impl<'inp> Emitter<'inp, MiniLexer<'inp>, TestErr> for Watch<'inp> {
  type Mark = (SinkMark<Moment>, usize);

  fn mark(&mut self) -> Self::Mark {
    (self.0.mark(), self.1.len())
  }

  fn rewind(&mut self, to: &usize, (mark, len): Self::Mark) {
    self.1.truncate(len);
    self.0.rewind(to, mark);
  }

  fn error(&mut self, span: SimpleSpan, error: TestErr) -> Result<(), TestErr> {
    self.0.error(span, error)
  }

  fn lexer_error(&mut self, span: SimpleSpan, error: MiniErr) -> Result<(), TestErr> {
    Emitter::<MiniLexer<'inp>, TestErr>::lexer_error(&mut self.0, span, error)
  }

  fn skipped(&mut self, span: SimpleSpan, tokens: usize) -> Result<(), TestErr> {
    Emitter::<MiniLexer<'inp>, TestErr>::skipped(&mut self.0, span, tokens)
  }

  fn token(&mut self, kind: u8, start: &usize, end: &usize) {
    self.1.push(span(*start, *end));
    Emitter::<MiniLexer<'inp>, TestErr>::token(&mut self.0, kind, start, end);
  }
}

fn watching(src: &'static str) -> Ir<'static, Watch<'static>> {
  Ir::new(src, Watch(verbose_sink(src), Vec::new()))
}

#[test]
fn auto_emission_settles_flow_peeks_and_declines_do_not() {
  let mut inp = watching("abc");

  // A peek lexes ahead but settles nothing.
  inp.kinds::<2>().expect("verbose collects");
  assert_eq!(inp.emitter().1, [], "a peek emits no token event");

  inp.next().expect("collects").expect("a token");
  assert_eq!(inp.emitter().1, [span(0, 1)]);

  inp
    .try_expect(|t| t.data().0 == b'b')
    .expect("collects")
    .expect("b matches");
  assert_eq!(inp.emitter().1, [span(0, 1), span(1, 2)]);
  assert!(
    inp
      .try_expect(|t| t.data().0 == b'z')
      .expect("collects")
      .is_none(),
    "z does not match"
  );
  assert_eq!(
    inp.emitter().1,
    [span(0, 1), span(1, 2)],
    "a decline emits nothing"
  );

  let (green, _emitter) = inp.into_emitter().0.finish_partial(K_ROOT);
  let green = green.expect("token-only timeline, partial parse");
  assert_eq!(text(green), "abc", "committed tokens + the gap-tiled tail");
}

#[test]
fn auto_emission_scan_skips_flow_and_the_stopper_waits() {
  let mut inp = watching("xy;z");

  let found = inp
    .sync_to(|t| t.data().0 == b';', || None)
    .expect("verbose collects")
    .is_ok();
  assert!(found, "the sync point exists");
  assert_eq!(
    inp.emitter().1,
    [span(0, 1), span(1, 2)],
    "both skipped tokens flowed at their skip settle; the unconsumed stopper did not"
  );

  inp.next().expect("collects").expect("the stopper");
  assert_eq!(
    inp.emitter().1,
    [span(0, 1), span(1, 2), span(2, 3)],
    "the stopper's event fires at its real consume, exactly once"
  );
}

#[test]
fn auto_emission_lexer_error_and_eof_emit_no_token_event() {
  let mut inp = watching("!a");

  let tok = inp.next().expect("verbose collects").expect("a token");
  assert_eq!(*tok.span_ref(), span(1, 2));
  assert_eq!(inp.emitter().1, [span(1, 2)]);

  assert!(inp.next().expect("collects").is_none());
  assert_eq!(inp.emitter().1, [span(1, 2)]);

  let (green, _emitter) = inp.into_emitter().0.finish(K_ROOT);
  assert_eq!(
    text(green.expect("gap tiling covers the error byte")),
    "!a",
    "round trip holds on the error-bearing input"
  );
}

#[derive(Debug, Default)]
struct Journal {
  journal: Vec<JEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JEntry {
  Token,
  Diag,
}

impl<'inp> Emitter<'inp, MiniLexer<'inp>, TestErr> for Journal {
  type Mark = usize;

  fn mark(&mut self) -> usize {
    self.journal.len()
  }

  fn rewind(&mut self, _: &usize, mark: usize) {
    self.journal.truncate(mark.min(self.journal.len()));
  }

  fn error(&mut self, _: SimpleSpan, _: TestErr) -> Result<(), TestErr> {
    self.journal.push(JEntry::Diag);
    Ok(())
  }

  fn lexer_error(&mut self, _: SimpleSpan, _: MiniErr) -> Result<(), TestErr> {
    self.journal.push(JEntry::Diag);
    Ok(())
  }

  fn problem<P: Problem<'inp, MiniLexer<'inp>>>(
    &mut self,
    _: SimpleSpan,
    _: P,
  ) -> Result<(), TestErr>
  where
    TestErr: From<P>,
  {
    self.journal.push(JEntry::Diag);
    Ok(())
  }

  fn token(&mut self, _: u8, _: &usize, _: &usize) {
    self.journal.push(JEntry::Token);
  }
}

#[test]
fn decline_rewinds_inner_to_checkpoint_reading_across_diag() {
  let mut inp =
    Input::<Sinking<'_, Journal>>::new("a!bc", Sink::new("a!bc", Journal::default(), profile()));

  inp.next().expect("collects").expect("a token");
  inp
    .next()
    .expect("collects")
    .expect("b token, crossing the ! lexer error");

  let declined: Option<()> = inp.attempt(|inp2| {
    inp2.next().expect("collects").expect("c token");
    None
  });
  assert!(
    declined.is_none(),
    "the closure returned None: the attempt declines"
  );

  assert_eq!(
    inp.emitter().inner_ref().journal,
    vec![JEntry::Token, JEntry::Diag, JEntry::Token],
    "the inner must be rewound to its checkpoint reading: a, the crossed diag, and b all survive"
  );
}

// ── Byte sources ───────────────────────────────────────────────────────────────

struct ByteSrcLexer<'inp>(PhantomData<&'inp [u8]>);

impl<'inp> Lexer<'inp> for ByteSrcLexer<'inp> {
  type Offset = usize;
  type Source = [u8];
  type Token = MiniTok;
  type State = ();
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    src: &'inp [u8],
    at: usize,
    _: &mut (),
    _: &mut Aside<MiniTok, MiniErr>,
    _: &mut (),
  ) -> Scan<u8, usize> {
    match src.get(at) {
      Some(&byte) => Scan::Token {
        kind: byte,
        start: at,
        end: at + 1,
      },
      None => Scan::End { at },
    }
  }

  fn token(kind: u8, _: <[u8] as crate::Source<usize>>::Slice<'inp>) -> MiniTok {
    MiniTok(kind)
  }
}

type ByteSink<'inp> = Sink<'inp, ByteSrcLexer<'inp>, Verbose<TestErr>>;

fn record_byte(sink: &mut ByteSink<'_>, kind: u8, start: usize, end: usize) {
  Emitter::<ByteSrcLexer<'_>, TestErr>::token(sink, kind, &start, &end);
}

#[test]
fn utf8_byte_source_materializes() {
  let src: &[u8] = "aé".as_bytes(); // 3 bytes: 'a', then a 2-byte 'é'
  let mut sink: ByteSink<'_> = Sink::new(src, Verbose::new(), profile());
  record_byte(&mut sink, b'a', 0, 1);
  record_byte(&mut sink, 0xC3, 1, 3);
  let (green, _emitter) = sink.into_tree(K_ROOT, false);
  assert_eq!(
    text(green.expect("valid UTF-8 bytes are a source like any other")),
    "aé"
  );
}

#[test]
fn non_utf8_byte_source_refused() {
  let src: &[u8] = &[b'a', 0x80, b'c'];
  let mut sink: ByteSink<'_> = Sink::new(src, Verbose::new(), profile());
  record_byte(&mut sink, b'a', 0, 1);
  let (green, _emitter) = sink.into_tree(K_ROOT, false);
  assert_eq!(
    green.expect_err("a non-UTF-8 source has no green tree"),
    FinishError::NonUtf8Source { valid_up_to: 1 }
  );
}

// ── Holes, and a language that admits no other kind ────────────────────────────

fn skipped(sink: &mut VerboseSink<'_>, start: usize, end: usize, tokens: usize) {
  Emitter::<MiniLexer<'_>, TestErr>::skipped(sink, span(start, end), tokens).expect("collects");
}

#[test]
fn hole_wrap_materializes_as_an_error_node_with_real_tokens() {
  let mut sink = verbose_sink("{xy}");
  sink.record_token(&MiniTok(b'{'), &span(0, 1));
  sink.record_token(&MiniTok(b'x'), &span(1, 2));
  sink.record_token(&MiniTok(b'y'), &span(2, 3));
  skipped(&mut sink, 1, 3, 2);
  sink.record_token(&MiniTok(b'}'), &span(3, 4));

  let (green, _emitter) = sink.finish(K_ROOT);
  let green = green.expect("the hole wrap balances");
  assert_eq!(text(green.clone()), "{xy}");
  let root = tree(green);
  let error_node = root.first_child().expect("Root[.., Error[..], ..]");
  assert_eq!(error_node.kind(), K_ERR);
  assert_eq!(error_node.text().to_string(), "xy");
  assert_eq!(
    error_node.children_with_tokens().count(),
    2,
    "the REAL skipped tokens are the error node's children"
  );
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum StrictLang {}

impl rowan::Language for StrictLang {
  type Kind = u16;

  fn kind_from_raw(raw: rowan::SyntaxKind) -> u16 {
    assert!(
      in_kind_space(raw.0),
      "kind {} is outside the dialect's kind space",
      raw.0
    );
    raw.0
  }

  fn kind_to_raw(kind: u16) -> rowan::SyntaxKind {
    rowan::SyntaxKind(kind)
  }
}

#[test]
fn no_ok_tree_panics_a_conforming_language() {
  let mut sink = verbose_sink("abcde");
  sink.cst_start(K_NODE);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));

  let mark = sink.cst_mark();
  sink.record_token(&MiniTok(b'b'), &span(1, 2));
  sink.cst_start_at(mark, K_WRAP);
  sink.cst_finish(K_WRAP);

  sink.cst_start(K_LIST);
  sink.record_token(&MiniTok(b'c'), &span(2, 3));
  sink.cst_finish(K_LIST);

  sink.record_token(&MiniTok(b'd'), &span(3, 4));
  skipped(&mut sink, 3, 4, 1);

  Emitter::<MiniLexer<'_>, TestErr>::lexer_error(&mut sink, span(4, 5), MiniErr)
    .expect("verbose collects");
  sink.cst_finish(K_NODE);

  let (green, _emitter) = sink.finish(K_ROOT);
  let green = green.expect("every kind in this stream is admitted by the fixture validator");
  let root = rowan::SyntaxNode::<StrictLang>::new_root(green);
  assert_eq!(root.text().to_string(), "abcde");

  let seen: Vec<u16> = root
    .descendants_with_tokens()
    .map(|element| element.kind())
    .collect();
  assert!(
    seen.contains(&K_ERR) && seen.contains(&K_GAP) && seen.contains(&K_WRAP),
    "the cell must actually exercise the synthesized kinds: {seen:?}"
  );
}

#[test]
fn profile_is_reusable_with_a_non_copy_token() {
  // The profile is over the kind now, which is `Copy`: the token does not stand in it.
  let profile: CstProfile<u8> = profile();

  let first: VerboseSink<'_> = Sink::new("a", Verbose::new(), profile);
  let second: VerboseSink<'_> = Sink::new("b", Verbose::new(), profile);

  assert_eq!(first.profile().error_kind(), K_ERR);
  assert_eq!(second.profile().gap_kind(), K_GAP);

  let rendered = std::format!("{profile:?}");
  assert_eq!(rendered, "CstProfile { error_kind: 90, gap_kind: 91, .. }");
  assert_eq!(
    std::format!("{:?}", profile.validator()),
    "KindValidator(..)"
  );
}

// ── The source, and what stands between the input and the sink ─────────────────

// The old cells lent the sink to the input. Its lifetime is the input's now, so a lent sink stays
// lent for as long as it lives: it is moved in, and taken back with `into_emitter`.

fn drain<'inp, M>(inp: &mut Ir<'inp, M>)
where
  M: Emitter<'inp, MiniLexer<'inp>, TestErr> + 'inp,
{
  while let Ok(Some(_)) = inp.next() {}
}

#[test]
fn sink_and_parse_over_one_buffer_agree_on_identity() {
  let buf = std::string::String::from("ab");
  let src: &str = &buf;

  let sink: VerboseSink<'_> = Sink::new(src, Verbose::new(), profile());
  let mut inp = Ir::<VerboseSink<'_>>::new(src, sink);
  drain(&mut inp);
  let (green, _emitter) = inp.into_emitter().finish(K_ROOT);
  let green = green.expect("a matching pairing must materialize");
  assert_eq!(
    text(green),
    "ab",
    "the tree's text is the one buffer both sides hold"
  );
}

#[test]
fn a_second_reference_to_one_buffer_is_not_refused() {
  let buf = std::string::String::from("ab");
  let sink_view: &str = &buf;
  let parse_view: &str = &buf[..];

  let sink: VerboseSink<'_> = Sink::new(sink_view, Verbose::new(), profile());
  let mut inp = Ir::<VerboseSink<'_>>::new(parse_view, sink);
  drain(&mut inp);
  let (green, _emitter) = inp.into_emitter().finish(K_ROOT);
  assert_eq!(
    text(green.expect("two views of one buffer are one source")),
    "ab"
  );
}

/// Forwards all but `bind`.
struct NonForwarding<'inp>(VerboseSink<'inp>);

/// Forwards all but `token`.
struct HalfForward<'inp>(VerboseSink<'inp>);

/// Forwards the first token, and no other.
struct PartialForward<'inp>(VerboseSink<'inp>, usize);

macro_rules! sink_forwards {
  () => {
    type Mark = SinkMark<Moment>;

    forwards!();

    fn skipped(&mut self, span: SimpleSpan, tokens: usize) -> Result<(), TestErr> {
      Emitter::<MiniLexer<'inp>, TestErr>::skipped(&mut self.0, span, tokens)
    }
  };
}

macro_rules! tree_forwards {
  ($($name:ident)+) => {$(
    impl<'inp> CstEmitter<'inp, MiniLexer<'inp>, TestErr> for $name<'inp> {
      fn cst_start(&mut self, kind: u16) -> EventMark {
        CstEmitter::<MiniLexer<'inp>, TestErr>::cst_start(&mut self.0, kind)
      }

      fn cst_finish(&mut self, kind: u16) {
        CstEmitter::<MiniLexer<'inp>, TestErr>::cst_finish(&mut self.0, kind);
      }

      fn cst_demote(&mut self, mark: EventMark, kind: u16) {
        CstEmitter::<MiniLexer<'inp>, TestErr>::cst_demote(&mut self.0, mark, kind);
      }

      fn cst_mark(&mut self) -> EventMark {
        CstEmitter::<MiniLexer<'inp>, TestErr>::cst_mark(&mut self.0)
      }

      fn cst_start_at(&mut self, mark: EventMark, kind: u16) {
        CstEmitter::<MiniLexer<'inp>, TestErr>::cst_start_at(&mut self.0, mark, kind);
      }
    }
  )+};
}

tree_forwards!(NonForwarding HalfForward PartialForward);

impl<'inp> Emitter<'inp, MiniLexer<'inp>, TestErr> for NonForwarding<'inp> {
  sink_forwards!();

  fn token(&mut self, kind: u8, start: &usize, end: &usize) {
    Emitter::<MiniLexer<'inp>, TestErr>::token(&mut self.0, kind, start, end);
  }
}

impl<'inp> Emitter<'inp, MiniLexer<'inp>, TestErr> for HalfForward<'inp> {
  sink_forwards!();

  fn bind(&mut self, src: &'inp str) {
    Emitter::<MiniLexer<'inp>, TestErr>::bind(&mut self.0, src);
  }
}

impl<'inp> Emitter<'inp, MiniLexer<'inp>, TestErr> for PartialForward<'inp> {
  sink_forwards!();

  fn bind(&mut self, src: &'inp str) {
    Emitter::<MiniLexer<'inp>, TestErr>::bind(&mut self.0, src);
  }

  fn token(&mut self, kind: u8, start: &usize, end: &usize) {
    if self.1 == 0 {
      Emitter::<MiniLexer<'inp>, TestErr>::token(&mut self.0, kind, start, end);
    }
    self.1 += 1;
  }
}

#[test]
fn a_non_forwarding_wrapper_is_not_caught() {
  let sink: VerboseSink<'_> = Sink::new("XY", Verbose::new(), profile());
  let mut inp = Ir::<NonForwarding<'_>>::new("ab", NonForwarding(sink));
  drain(&mut inp);
  let (green, _emitter) = inp.into_emitter().0.finish(K_ROOT);
  assert_eq!(
    text(green.expect("the wrapper hid the binding, so nothing refused the pairing")),
    "XY",
    "the residue: an emitter wrapper that does not forward the binding leaves the sink's own \
     source, and no bound can see the omission"
  );
}

#[test]
fn an_all_diagnostic_parse_through_a_non_forwarding_wrapper_is_not_caught() {
  let sink: VerboseSink<'_> = Sink::new("XY", Verbose::new(), profile());
  let mut inp = Ir::<NonForwarding<'_>>::new("!!", NonForwarding(sink));
  drain(&mut inp);
  let (green, _emitter) = inp.into_emitter().0.finish(K_ROOT);
  let green = green.expect(
    "today: a diagnostics-only parse arms no parse witness, so the wall stays silent and the \
     gap-licensed tree materializes over the sink's own buffer",
  );
  assert_eq!(
    text(green),
    "XY",
    "the residue, stated exactly: the parse read \"!!\" and the tree's text is the sink's \"XY\""
  );
}

#[test]
fn a_structured_all_diagnostic_parse_through_a_non_forwarding_wrapper_is_not_caught() {
  let sink: VerboseSink<'_> = Sink::new("XY", Verbose::new(), profile());
  let mut inp = Ir::<NonForwarding<'_>>::new("!!", NonForwarding(sink));
  inp.cst_start(K_NODE);
  drain(&mut inp);
  inp.cst_finish(K_NODE);
  let (green, _emitter) = inp.into_emitter().0.finish(K_ROOT);
  let green = green.expect(
    "today: the diagnostics explain every byte, so the qualified zero-token wall stays silent \
     and the gap-licensed tree materializes",
  );
  let root = tree(green.clone());
  let node = root
    .first_child()
    .expect("the node the wrapper forwarded survives");
  assert_eq!(node.kind(), K_NODE);
  assert_eq!(
    shape(&green),
    r#"Root[Node[] Gap"XY"]"#,
    "no token ever settled at all, so the run trails nothing and tiles beside the forwarded \
     node rather than inside it"
  );
  assert_eq!(text(green), "XY");
}

#[test]
fn a_recorded_span_with_no_settle_behind_it_materializes_like_any_other() {
  let mut sink = verbose_sink("ab");
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.record_token(&MiniTok(b'b'), &span(1, 2));
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    text(green.expect("hand-emitted spans materialize like any other")),
    "ab",
    "a Token event is a span, and materialization asks nothing about how it got there"
  );
}

#[test]
fn a_wrapper_forwards_the_node_brackets_failing_exit() {
  let buf = std::string::String::from("a");
  let src: &str = &buf;
  let sink: VerboseSink<'_> = Sink::new(src, Verbose::new(), profile());
  let mut inp = Ir::<NonForwarding<'_>>::new(src, NonForwarding(sink));
  let mark = inp.cst_start(K_NODE);
  drain(&mut inp);
  inp.cst_demote(mark, K_NODE);

  let (green, _emitter) = inp.into_emitter().0.finish(K_ROOT);
  let green = green.expect("the demote arrived, so the buffer is balanced");
  assert_eq!(shape(&green), r#"Root[Tok"a"]"#);
  assert_eq!(text(green), "a", "the demote costs the tree no text");
}

/// Two tokens in a node.
fn two_in_a_node<'inp, M>(inp: &mut Ir<'inp, M>) -> PResult<'inp, (), Over<'inp, M>>
where
  M: CstEmitter<'inp, MiniLexer<'inp>, TestErr> + 'inp,
{
  node(K_NODE, |inp: &mut Ir<'inp, M>| {
    for _ in 0..2 {
      assert!(inp.next()?.is_some());
    }
    Ok(())
  })
  .parse_input(inp)
}

#[test]
fn half_forwarding_wrapper_is_refused_at_finish() {
  let sink: VerboseSink<'_> = Sink::new("ab", Verbose::new(), profile());
  let mut inp = Ir::<HalfForward<'_>>::new("ab", HalfForward(sink));
  let res = two_in_a_node(&mut inp);
  assert!(res.is_ok(), "the parse itself succeeds — that is the trap");

  let (green, _emitter) = inp.into_emitter().0.finish(K_ROOT);
  let err = match green {
    Err(err) => err,
    Ok(tree_ok) => panic!(
      "finish must refuse the severed token channel, got a plausible tree: {:?}",
      text(tree_ok)
    ),
  };
  assert!(
    matches!(err, FinishError::StructureWithoutTokens),
    "expected StructureWithoutTokens, got {err:?}"
  );
}

#[test]
fn partial_forwarding_wrapper_is_refused_at_finish() {
  let sink: VerboseSink<'_> = Sink::new("ab", Verbose::new(), profile());
  let mut inp = Ir::<PartialForward<'_>>::new("ab", PartialForward(sink, 0));
  let res = two_in_a_node(&mut inp);
  assert!(res.is_ok(), "the parse itself succeeds — that is the trap");

  let (green, _emitter) = inp.into_emitter().0.finish(K_ROOT);
  let err = match green {
    Err(err) => err,
    Ok(tree_ok) => panic!(
      "finish must refuse the dropped token, got a plausible tree: {:?}",
      text(tree_ok)
    ),
  };
  assert!(
    matches!(err, FinishError::UncoveredGap { start: 1, end: 2 }),
    "expected UncoveredGap {{ start: 1, end: 2 }} over the dropped 'b', got {err:?}"
  );
}

// ── The driver ─────────────────────────────────────────────────────────────────

type Driven<'inp> = LosslessContext<'inp, MiniLexer<'inp>, TestErr, Verbose<TestErr>>;

fn drv_drain<'inp>(inp: &mut Input<'inp, Driven<'inp>>) -> PResult<'inp, usize, Driven<'inp>> {
  let mut n = 0;
  while inp.next()?.is_some() {
    n += 1;
  }
  Ok(n)
}

fn driven(
  src: &str,
) -> (
  crate::next::cst::Cst<'_, MiniLexer<'_>, Verbose<TestErr>>,
  Result<usize, Option<TestErr>>,
) {
  let (cst, parsed) = parse_lossless::<Driven<'_>, _, _>(
    src,
    (),
    Verbose::<TestErr>::new(),
    profile(),
    Limits::DEFAULT,
    drv_drain,
  );
  (cst, parsed.map_err(Failure::error))
}

#[test]
fn parse_lossless_mints_the_sink_from_the_source_it_parses() {
  let src = "a b";
  let (cst, parsed) = driven(src);
  assert_eq!(parsed, Ok(3));

  let (green, emitter) = cst.finish(K_ROOT);
  assert_eq!(text(green.expect("a covered parse materializes")), src);
  assert!(emitter.errors().is_empty());
}

#[test]
fn parse_lossless_partial_completes_when_final() {
  // One driver with its limits now: the whole source is `Limits::is_final`.
  const { assert!(Limits::DEFAULT.is_final) };
  let (cst, parsed) = driven("ab");
  assert_eq!(parsed, Ok(2));
  let (green, _emitter) = cst.finish(K_ROOT);
  assert_eq!(
    text(green.expect("a sealed, covered parse materializes")),
    "ab"
  );
}

#[test]
fn cst_carries_the_trivia_policy_to_materialization() {
  let (cst, parsed) = driven("a b");
  assert_eq!(parsed, Ok(3));

  let cst = cst.with_trivia_policy(TriviaPolicy::AsEmitted);
  assert_eq!(cst.trivia_policy(), TriviaPolicy::AsEmitted);
  assert_eq!(cst.profile().error_kind(), K_ERR);
  assert_eq!(cst.profile().gap_kind(), K_GAP);
  assert!(cst.inner_ref().errors().is_empty());

  let (green, _emitter) = cst.finish(K_ROOT);
  assert_eq!(
    text(green.expect("AsEmitted is the replay the walk performs")),
    "a b"
  );
}
