//! What a sink writes down, over its own log: the cells of `cst/sink/tests.rs` that read the events
//! or the counts.
//!
//! An event holds the lexer's kind of a token now, which the mapper gets when the tree is made.
//! [`Doors::events`] puts it through the sink's mapper, so that the cells read the kinds that they
//! read before.
//!
//! Not moved: `open_chain_search_stays_subquadratic_on_the_raw_demote_shape` and
//! `open_chain_search_answers_what_the_parent_walk_answers`, since the log keeps no search
//! structure over the open nodes; `only_the_input_layers_lexer_error_carries_a_coverage_span`, since
//! no door raises a lexer error over a span of the caller's.

use core::{marker::PhantomData, num::NonZeroU32};
use std::{string::ToString, vec::Vec};

use rowan::GreenNode;

use super::*;
use crate::{
  SimpleSpan, Token,
  cst::event::Event,
  emitter::counted_mark::{CountedMark, MarkCount},
  error::UnexpectedToken,
  next::input::Balance,
  next::{
    Answer, Aside, CstEmitter, Emitter, Fatal, Input, Lexer, ParserContext, Scan, Verbose,
    cst::{CstProfile, FinishError, KindValidator, SinkMark, TOMBSTONE},
    input::Commit,
    problem::Problem,
  },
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

// ── The dialect ────────────────────────────────────────────────────────────────

const K_ROOT: u16 = 1;
const K_NODE: u16 = 2;
const K_LIST: u16 = 3;
const K_WRAP: u16 = 4;
const K_TOK: u16 = 10;
const K_ERR: u16 = 90;
const K_GAP: u16 = 91;

fn in_kind_space(kind: u16) -> bool {
  matches!(
    kind,
    K_ROOT | K_NODE | K_LIST | K_WRAP | K_TOK | K_ERR | K_GAP
  )
}

/// No UTF-8 text holds these bytes: a token of one stands for a kind that no text gives.
const AS_TOMBSTONE: u8 = 0xff;
const AS_OUTSIDE: u8 = 0xfe;
const OUTSIDE: u16 = 60_000;

fn map_tok(kind: u8, _: &str) -> u16 {
  match kind {
    AS_TOMBSTONE => TOMBSTONE,
    AS_OUTSIDE => OUTSIDE,
    _ => K_TOK,
  }
}

fn profile() -> CstProfile<u8> {
  CstProfile::new(map_tok, KindValidator::new(in_kind_space), K_ERR, K_GAP)
}

// ── What a cell reads of a sink, and the old names of its doors ────────────────

trait Doors<M>: Sized {
  fn events(&self) -> Vec<Event<SimpleSpan, u16>>;
  fn push_raw_event_for_tests(&mut self, event: Event<SimpleSpan, u16>);
  fn record_token(&mut self, token: &MiniTok, span: &SimpleSpan);
  fn depth(&self) -> i64;
  fn floor(&self) -> u64;
  fn diag_tail(&self) -> u64;
  fn journal_len(&self) -> usize;
  fn events_capacity(&self) -> usize;
  fn finish(self, root: u16) -> (Result<GreenNode, FinishError>, M);
  fn finish_partial(self, root: u16) -> (Result<GreenNode, FinishError>, M);

  fn recount_depth(&self) -> i64 {
    self.events().iter().map(Event::depth_delta).sum()
  }

  fn recount_diag_tail(&self) -> u64 {
    let events = self.events();
    let kept = events
      .iter()
      .rev()
      .take_while(|event| matches!(event, Event::Diag { .. }))
      .count();
    (events.len() - kept) as u64
  }

  fn forward_parent_at(&self, index: usize) -> Option<NonZeroU32> {
    match self.events().get(index) {
      Some(Event::StartNode { forward_parent, .. }) => *forward_parent,
      _ => None,
    }
  }

  /// Where each open node began, read off the events.
  fn open_chain(&self) -> Vec<u64> {
    let mut stack = Vec::new();
    for (index, event) in self.events().iter().enumerate() {
      match event.depth_delta() {
        1 => stack.push(index as u64),
        -1 => {
          stack.pop();
        }
        _ => {}
      }
    }
    stack
  }
}

impl<'inp, M> Doors<M> for Sink<'inp, MiniLexer<'inp>, M>
where
  M: Emitter<'inp, MiniLexer<'inp>, TestErr>,
{
  fn events(&self) -> Vec<Event<SimpleSpan, u16>> {
    let map = self.profile().mapper();
    self
      .log
      .seen()
      .iter()
      .map(|event| match *event {
        Event::StartNode {
          kind,
          forward_parent,
        } => Event::StartNode {
          kind,
          forward_parent,
        },
        Event::Token { kind, ref span } => Event::Token {
          kind: map(kind, ""),
          span: *span,
        },
        Event::FinishNode { kind } => Event::FinishNode { kind },
        Event::Demote { target } => Event::Demote { target },
        Event::StartAt { kind, target, prev } => Event::StartAt { kind, target, prev },
        Event::Diag { ref error_span } => Event::Diag {
          error_span: *error_span,
        },
      })
      .collect()
  }

  fn push_raw_event_for_tests(&mut self, event: Event<SimpleSpan, u16>) {
    self.log.append(match event {
      Event::StartNode {
        kind,
        forward_parent,
      } => Event::StartNode {
        kind,
        forward_parent,
      },
      Event::Token { kind, span } => Event::Token {
        kind: match kind {
          K_TOK => b'a',
          TOMBSTONE => AS_TOMBSTONE,
          OUTSIDE => AS_OUTSIDE,
          other => unreachable!("no byte stands for the kind {other}"),
        },
        span,
      },
      Event::FinishNode { kind } => Event::FinishNode { kind },
      Event::Demote { target } => Event::Demote { target },
      Event::StartAt { kind, target, prev } => Event::StartAt { kind, target, prev },
      Event::Diag { error_span } => Event::Diag { error_span },
    });
  }

  fn record_token(&mut self, token: &MiniTok, span: &SimpleSpan) {
    Emitter::<MiniLexer<'inp>, TestErr>::token(self, token.0, &span.start(), &span.end());
  }

  fn depth(&self) -> i64 {
    self.log.depth()
  }

  fn floor(&self) -> u64 {
    self.log.floor()
  }

  fn diag_tail(&self) -> u64 {
    self.log.diag_tail()
  }

  fn journal_len(&self) -> usize {
    self.log.journal()
  }

  fn events_capacity(&self) -> usize {
    self.log.reserved()
  }

  fn finish(self, root: u16) -> (Result<GreenNode, FinishError>, M) {
    self.into_tree(root, false)
  }

  fn finish_partial(self, root: u16) -> (Result<GreenNode, FinishError>, M) {
    self.into_tree(root, true)
  }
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

fn verbose_sink(src: &str) -> VerboseSink<'_> {
  sink_over(src, Verbose::new(), profile())
}

fn span(start: usize, end: usize) -> SimpleSpan {
  SimpleSpan::new(start, end)
}

fn rewind(sink: &mut VerboseSink<'_>, mark: SinkMark<Moment>) {
  Emitter::<MiniLexer<'_>, TestErr>::rewind(sink, &0, mark);
}

fn keep<M>(mark: M) {
  let _ = mark;
}

fn emit_error(sink: &mut VerboseSink<'_>, at: usize, tag: u8) {
  Emitter::<MiniLexer<'_>, TestErr>::error(sink, span(at, at + 1), TestErr::Custom(tag))
    .expect("verbose emitters collect");
}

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

fn tree(green: rowan::GreenNode) -> rowan::SyntaxNode<RawLang> {
  rowan::SyntaxNode::<RawLang>::new_root(green)
}

fn text(green: rowan::GreenNode) -> std::string::String {
  tree(green).text().to_string()
}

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

/// One line of tree shape, tokens included with their text.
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
fn emissions_buffer_in_order() {
  let mut sink = verbose_sink("a");
  sink.cst_start(K_NODE);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.cst_finish(K_NODE);
  assert_eq!(
    sink.events(),
    &[
      Event::StartNode {
        kind: K_NODE,
        forward_parent: None
      },
      Event::Token {
        kind: K_TOK,
        span: span(0, 1)
      },
      Event::FinishNode { kind: K_NODE },
    ]
  );
}

#[test]
fn mark_appends_an_inert_tombstone() {
  let mut sink = verbose_sink("");
  let mark = sink.cst_mark();
  assert_eq!(mark.index(), 0);
  assert_eq!(
    sink.events(),
    &[Event::StartNode {
      kind: TOMBSTONE,
      forward_parent: None
    }]
  );
}

/// The legal counterpart: rewinds strictly above a mark leave it spendable forever (the
/// pratt shape — an entry mark surviving per-iteration rollbacks).
#[test]
fn mark_survives_rewinds_strictly_above_it() {
  let mut sink = verbose_sink("abc");
  let mark = sink.cst_mark();
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  let ckp = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  sink.record_token(&MiniTok(b'b'), &span(1, 2));
  rewind(&mut sink, ckp);
  sink.record_token(&MiniTok(b'c'), &span(1, 2));
  sink.cst_start_at(mark, K_WRAP);
  sink.cst_finish(K_WRAP);
  assert_eq!(
    sink.forward_parent_at(0),
    NonZeroU32::new(3),
    "the wrap landed on the surviving tombstone (StartAt at index 3, target 0)"
  );
}

/// The demote leaves the buffer **balanced and append-only**: one extra event, no journal
/// entry, no interior write, and the abandoned node materializes into nothing.
#[test]
fn demote_materialises_as_inert() {
  let mut sink = verbose_sink("a");
  let mark = sink.cst_start(K_NODE);
  assert_eq!(mark.index(), 0, "the handback names the slot just appended");
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.cst_demote(mark, K_NODE);

  assert_eq!(
    sink.events(),
    &[
      Event::StartNode {
        kind: K_NODE,
        forward_parent: None
      },
      Event::Token {
        kind: K_TOK,
        span: span(0, 1)
      },
      Event::Demote { target: 0 },
    ],
    "the demote APPENDS: the slot keeps its real kind for the whole parse, and the decision \
     rides an event that a rollback can truncate"
  );
  assert_eq!(
    sink.journal_len(),
    0,
    "an appended event needs no undo entry — the truncation IS the undo"
  );

  let (green, _emitter) = sink.finish(K_ROOT);
  let green = green.expect("a demoted start leaves a balanced buffer");
  assert_eq!(text(green.clone()), "a");
  let root = tree(green);
  assert_eq!(
    root.children().count(),
    0,
    "canonicalization tombstones the slot; the abandoned node materializes into nothing"
  );
  assert_eq!(root.children_with_tokens().count(), 1, "the token is loose");
}

/// **Why the four-corpora byte-identity gate can hold at all.** The two brackets' failing exits
/// converge — at *materialization*, not in the buffer. The retro bracket leaves a `cst_mark`
/// tombstone unspent; the up-front bracket leaves a real-kind start plus the `Demote` that
/// names it, which canonicalization turns into exactly that tombstone before the walk begins.
/// So converting `ParseInput for Node` leaves every tree the error path produces bit-for-bit
/// alone, which is what the corpus hashes measure.
#[test]
fn a_demoted_start_and_an_unspent_mark_materialize_identically() {
  let mut up_front = verbose_sink("a");
  let mark = up_front.cst_start(K_NODE);
  up_front.record_token(&MiniTok(b'a'), &span(0, 1));
  up_front.cst_demote(mark, K_NODE);

  let mut retro = verbose_sink("a");
  let _unspent = retro.cst_mark();
  retro.record_token(&MiniTok(b'a'), &span(0, 1));

  assert_ne!(
    up_front.events(),
    retro.events(),
    "the buffers deliberately differ: the demote is an event, not a rewrite"
  );
  assert_eq!(
    up_front.journal_len(),
    retro.journal_len(),
    "both journal 0"
  );

  let (up_front_green, _emitter) = up_front.finish(K_ROOT);
  let (retro_green, _emitter) = retro.finish(K_ROOT);
  assert_eq!(
    up_front_green.expect("balanced"),
    retro_green.expect("balanced"),
    "the up-front bracket's Err exit materializes the retro bracket's Err exit, byte for byte"
  );
}

/// A truncation **strictly above** the `Demote` event leaves the demotion standing — the
/// ordinary direction: the bracket exited with an error and nothing rewound into its window,
/// so the abandoned node stays abandoned.
#[test]
fn demote_survives_a_truncation_strictly_above_it() {
  let mut sink = verbose_sink("ab");
  let mark = sink.cst_start(K_NODE);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.cst_demote(mark, K_NODE);
  let ckp = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  sink.record_token(&MiniTok(b'b'), &span(1, 2));
  rewind(&mut sink, ckp);

  assert_eq!(
    sink.events(),
    &[
      Event::StartNode {
        kind: K_NODE,
        forward_parent: None
      },
      Event::Token {
        kind: K_TOK,
        span: span(0, 1)
      },
      Event::Demote { target: 0 },
    ],
    "the rewind dropped the events above the mark and left the demote event standing"
  );
  // Balance is checked before the gap latch is consumed, so the only complaint being the
  // rewound `b`'s uncovered byte IS the still-balanced proof: a surviving Start with no
  // surviving Demote would have answered `UnclosedNodes` first.
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("the rewound token leaves byte 1 uncovered"),
    FinishError::UncoveredGap { start: 1, end: 2 }
  );
}

/// A truncation **at or below** the slot erases the slot itself — which is precisely why the
/// write needs no journal entry: there is nothing left for a reverse-replay to restore onto.
#[test]
fn demote_dies_with_a_truncation_at_or_below_it() {
  let mut sink = verbose_sink("a");
  let ckp = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  let mark = sink.cst_start(K_NODE);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.cst_demote(mark, K_NODE);
  rewind(&mut sink, ckp);

  assert!(
    sink.events().is_empty(),
    "the truncation erased the very slot the write was made on"
  );
  assert_eq!(sink.journal_len(), 0);
}

/// **…and what a release build does with the double-demote residue instead**: canonicalization
/// refuses it, typed, through both doors. The buffer is built *directly* so the cell runs in
/// every build — in a debug build the misuse is refused at cause by the cell above and never
/// reaches materialization at all — and byte for byte it is what
/// `cst_start(K_NODE); cst_demote(mark, K_NODE); cst_demote(mark, K_NODE)` leaves behind.
///
/// The second pass over one target finds the slot its predecessor already tombstoned; there is
/// no reading of that buffer under which two brackets closed, so it is corruption rather than
/// incompleteness and `finish_partial` refuses it too.
#[test]
fn the_double_demote_residue_is_refused_typed_through_both_doors() {
  fn residue(src: &str) -> VerboseSink<'_> {
    let mut sink = verbose_sink(src);
    sink.push_raw_event_for_tests(Event::StartNode {
      kind: K_NODE,
      forward_parent: None,
    });
    sink.record_token(&MiniTok(b'a'), &span(0, 1));
    // Raw, because in a debug build `cst_demote`'s own suffix scan refuses the second one —
    // which is the very misuse this cell is about.
    sink.push_raw_event_for_tests(Event::Demote { target: 0 });
    sink.push_raw_event_for_tests(Event::Demote { target: 0 });
    sink
  }

  let (green, _emitter) = residue("a").finish(K_ROOT);
  assert_eq!(
    green.expect_err("the strict door refuses the second demote"),
    FinishError::StaleDemote {
      index: 3,
      target: 0
    }
  );

  let (green, _emitter) = residue("a").finish_partial(K_ROOT);
  assert_eq!(
    green.expect_err("and so does the tooling door — one canonicalization, one verdict"),
    FinishError::StaleDemote {
      index: 3,
      target: 0
    },
    "close_open_nodes relaxes end-of-stream opens, not a stream that closed one node twice"
  );
}

/// The canonicalization wall is positional, so it also backstops every shape the emission walls
/// already refuse in every build but the raw injection hook can still construct: a `Demote`
/// naming a `cst_mark` tombstone, and one naming a slot that is not a node start at all.
#[test]
fn canonicalization_refuses_a_demote_that_names_no_live_start() {
  let mut sink = verbose_sink("a");
  let _tomb = sink.cst_mark();
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.push_raw_event_for_tests(Event::Demote { target: 0 });
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("a cst_mark tombstone is spent by cst_start_at, never demoted"),
    FinishError::StaleDemote {
      index: 2,
      target: 0
    }
  );

  let mut sink = verbose_sink("a");
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.push_raw_event_for_tests(Event::Demote { target: 0 });
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("the target holds a token, not a start"),
    FinishError::StaleDemote {
      index: 1,
      target: 0
    }
  );

  let mut sink = verbose_sink("a");
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.push_raw_event_for_tests(Event::Demote { target: 99 });
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("out of bounds"),
    FinishError::StaleDemote {
      index: 1,
      target: 99
    }
  );

  // …and the `forward_parent: None` half of the same predicate, which the emission walls make
  // unreachable (only `cst_start_at` writes that field, and its wall demands a tombstone) and
  // which is therefore raw-injectable only. It is a typed refusal rather than the debug
  // `forward_parent` canary the eager encoding carried: the demote does not own that slot.
  let mut sink = verbose_sink("a");
  sink.push_raw_event_for_tests(Event::StartNode {
    kind: K_NODE,
    forward_parent: NonZeroU32::new(1),
  });
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.push_raw_event_for_tests(Event::Demote { target: 0 });
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("a real-kind start carrying a forward_parent is not this demote's own"),
    FinishError::StaleDemote {
      index: 2,
      target: 0
    }
  );
}

/// **The positional half of the wall, and the one demote shape whose residue is balanced.**
///
/// A `Demote` naming a slot *ahead* of itself is the only stale shape that leaves nothing
/// downstream to notice: canonicalization tombstones a start the walk has not opened yet, so
/// the node vanishes, the buffer stays balanced, pops still match pushes, and the tree
/// materializes one node short of what the stream said. Every other stale target leaves a
/// stream that reads wrong somewhere — the surplus finish, the unclosed node — and is caught
/// by a later law.
///
/// The stream below is that shape at its smallest: a demote at slot 0 naming slot 1, the start
/// it names, and a token inside it. Before the positional term existed this **materialized**,
/// returning `<root><tok/></root>` with the `K_NODE` silently erased. It is raw-injectable
/// only — `cst_demote` derives its target from a live slot strictly below the event it appends
/// — which is exactly why the release backstop has to carry the term the emission wall
/// guarantees.
#[test]
fn canonicalization_refuses_a_demote_naming_a_slot_above_itself() {
  fn future_target(src: &str) -> VerboseSink<'_> {
    let mut sink = verbose_sink(src);
    // The demote lands FIRST, naming the start that follows it.
    sink.push_raw_event_for_tests(Event::Demote { target: 1 });
    sink.push_raw_event_for_tests(Event::StartNode {
      kind: K_NODE,
      forward_parent: None,
    });
    sink.record_token(&MiniTok(b'a'), &span(0, 1));
    sink
  }

  let (green, _emitter) = future_target("a").finish(K_ROOT);
  assert_eq!(
    green.expect_err("a demote may only name a slot strictly below itself"),
    FinishError::StaleDemote {
      index: 0,
      target: 1
    },
    "without the positional term this materializes a tree with the future start erased, and \
     nothing downstream can tell it apart from a stream that never opened the node"
  );

  let (green, _emitter) = future_target("a").finish_partial(K_ROOT);
  assert_eq!(
    green.expect_err("and the tooling door, which tolerates incompleteness, not corruption"),
    FinishError::StaleDemote {
      index: 0,
      target: 1
    }
  );
}

/// The boundary of the same term: `>=`, not `>`. A demote naming **its own** index is refused
/// through both doors.
///
/// Its outcome does not depend on the positional term — a slot holding a `Demote` is not a
/// `StartNode`, so the content match refuses a self-target anyway — and that is the point of
/// pinning it. The two arms must agree on the boundary, so that a future rewrite of either one
/// cannot open a gap between them.
#[test]
fn canonicalization_refuses_a_demote_naming_its_own_slot() {
  fn self_target(src: &str) -> VerboseSink<'_> {
    let mut sink = verbose_sink(src);
    sink.push_raw_event_for_tests(Event::Demote { target: 0 });
    sink
  }

  let (green, _emitter) = self_target("").finish(K_ROOT);
  assert_eq!(
    green.expect_err("a demote cannot un-open itself"),
    FinishError::StaleDemote {
      index: 0,
      target: 0
    }
  );

  let (green, _emitter) = self_target("").finish_partial(K_ROOT);
  assert_eq!(
    green.expect_err("through the tooling door too"),
    FinishError::StaleDemote {
      index: 0,
      target: 0
    }
  );
}

/// **The interleaved-exit shape, and what release actually does with it.** Two brackets whose
/// closings cross — the enclosing start demoted while the inner one is still open — is the third
/// route that dips `cst_demote`'s debug suffix recount, and the only one of the three that is
/// *not* a misuse. Canonicalization is positional and order-blind, so it tombstones both slots
/// whichever order the two `Demote`s arrive in, and the two buffers materialize the **same
/// tree**.
///
/// That is the fact the debug assert's message stakes, so it is pinned rather than asserted.
/// Both buffers are built raw, because in a debug build the interleaved order is refused at the
/// emit site (`raw_interleaved_bracket_exits_panic_in_debug`, in `tests/parser_node.rs`) and
/// would never reach materialization at all.
#[test]
fn interleaved_and_innermost_first_demotes_materialize_the_same_tree() {
  fn built(src: &str, first: u64, second: u64) -> VerboseSink<'_> {
    let mut sink = verbose_sink(src);
    sink.push_raw_event_for_tests(Event::StartNode {
      kind: K_NODE,
      forward_parent: None,
    });
    sink.push_raw_event_for_tests(Event::StartNode {
      kind: K_LIST,
      forward_parent: None,
    });
    sink.record_token(&MiniTok(b'a'), &span(0, 1));
    sink.push_raw_event_for_tests(Event::Demote { target: first });
    sink.push_raw_event_for_tests(Event::Demote { target: second });
    sink.record_token(&MiniTok(b'b'), &span(1, 2));
    sink
  }

  // Interleaved: the ENCLOSING start (slot 0) closes first, while slot 1 is still open.
  let (interleaved, _emitter) = built("ab", 0, 1).finish(K_ROOT);
  // Innermost-first: the order the blessed bracket produces structurally.
  let (innermost_first, _emitter) = built("ab", 1, 0).finish(K_ROOT);

  let interleaved = interleaved.expect("release admits the interleaved order");
  let innermost_first = innermost_first.expect("and the innermost-first order, as always");
  assert_eq!(
    shape(&interleaved),
    "Root[Tok\"a\" Tok\"b\"]",
    "both brackets abandoned: no node at all, and losslessness holds"
  );
  assert_eq!(
    interleaved, innermost_first,
    "the two closing orders are byte-identical after canonicalization — the debug refusal of \
     the interleaved order is a strictness choice on the raw surface, not early detection of a \
     release defect"
  );
}

/// **What a release build does with the residue instead** — and it is what the `cst_demote` docs
/// now stake, so it is pinned here rather than argued.
///
/// The buffer is built *directly*, not by committing the misuse, and that is what lets the cell
/// run in **every** build: in a debug build the misuse is refused at cause by the cell above and
/// never reaches materialization at all. Byte for byte, this is what
/// `cst_start(K_NODE); token; cst_finish(K_NODE); cst_demote(mark, K_NODE)` leaves behind — the
/// real start, its finish, and the appended demote naming it.
///
/// The counting argument the docs make: canonicalization applies the demote, so the start's
/// `depth_delta` drops from 1 to 0 — one frame **push** removed and no **pop** — and pops
/// therefore exceed pushes and the replay walk must underflow. `finish` and `finish_partial`
/// are one walk over that canonicalized buffer — `close_open_nodes` relaxes end-of-stream opens
/// and gap tiling, never balance — so **both** doors refuse, typed. There is no door through
/// which this residue becomes a tree.
#[test]
fn the_finished_then_demoted_residue_is_refused_typed_through_both_doors() {
  fn residue(src: &str) -> VerboseSink<'_> {
    let mut sink = verbose_sink(src);
    sink.push_raw_event_for_tests(Event::StartNode {
      kind: K_NODE,
      forward_parent: None,
    });
    sink.record_token(&MiniTok(b'a'), &span(0, 1));
    // The finish the demote left behind. Raw throughout, because the misuse is refused at cause
    // in a debug build — which is the very imbalance this cell is about.
    sink.push_raw_event_for_tests(Event::FinishNode { kind: K_NODE });
    sink.push_raw_event_for_tests(Event::Demote { target: 0 });
    sink
  }

  assert_eq!(
    residue("a").events(),
    &[
      Event::StartNode {
        kind: K_NODE,
        forward_parent: None
      },
      Event::Token {
        kind: K_TOK,
        span: span(0, 1)
      },
      Event::FinishNode { kind: K_NODE },
      Event::Demote { target: 0 },
    ],
    "the residue is the post-misuse buffer exactly: the start, its token, the finish that \
     closed it, and the demote that came after"
  );

  let (green, _emitter) = residue("a").finish(K_ROOT);
  assert_eq!(
    green.expect_err("the strict door refuses the surplus finish"),
    FinishError::OrphanFinish { index: 2 }
  );

  let (green, _emitter) = residue("a").finish_partial(K_ROOT);
  assert_eq!(
    green.expect_err("and so does the tooling door — one walk, one balance check"),
    FinishError::OrphanFinish { index: 2 },
    "close_open_nodes relaxes end-of-stream opens, not a pop with nothing to pop"
  );
}

/// **The in-place defect, inverted.** A checkpoint captured between `cst_start` and `cst_demote`
/// promised a buffer whose slot holds a live `StartNode(K_NODE)`. The rollback truncates the
/// `Demote` and delivers exactly that: the node is open again, and a `finish` that follows is
/// answered with the typed refusal the restore contract implies.
///
/// Under an eager in-place rewrite this cell would read the other way — the tombstone would
/// survive the rollback, the retry re-balance the buffer, and `finish` return a tree with the
/// node silently omitted. Nothing downstream could detect that; this is the whole reason the
/// demotion is an event.
#[test]
fn a_rollback_into_the_demote_window_reopens_the_node() {
  let mut sink = verbose_sink("ab");
  let m = sink.cst_start(K_NODE); // slot 0
  let ckp = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink); // len 1: [StartNode(K_NODE)]
  sink.record_token(&MiniTok(b'a'), &span(0, 1)); // len 2
  sink.cst_demote(m, K_NODE); // len 3 — an APPEND above the checkpoint
  rewind(&mut sink, ckp); // truncate to len 1

  assert_eq!(
    sink.events(),
    &[Event::StartNode {
      kind: K_NODE,
      forward_parent: None
    }],
    "exact: the rollback restored the buffer the capture promised, demote and all"
  );

  // The retry that does not re-close. Under the eager rewrite this buffer was BALANCED and
  // `finish` handed back a tree; now the open node is still open and the refusal is typed.
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.record_token(&MiniTok(b'b'), &span(1, 2));
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("the reopened node is correctly reported open"),
    FinishError::UnclosedNodes { open: 1 }
  );
}

/// **The boundary case that killed the journal remedy, dissolved by construction.** A
/// write-time-length journal cannot fix an in-place demote, because the eager demote appended
/// *nothing*: capture-at-L → demote-at-L → rewind-to-L is a lawful rewind-to-current, a total
/// no-op that runs no truncation and no journal replay, so no length-keyed entry can tell a
/// capture taken before the demote from one taken after it. That is also the MOST common
/// failure shape (the inner parser fails before consuming, with a point opened at entry).
///
/// An appended demote ticks the length clock, so the two captures are no longer at the same
/// length and no rewind can straddle the demote invisibly.
#[test]
fn a_demote_ticks_the_length_clock_so_no_rewind_can_straddle_it() {
  let mut sink = verbose_sink("ab");
  let m = sink.cst_start(K_NODE); // slot 0
  let ckp = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink); // len 1
  sink.cst_demote(m, K_NODE); // len 2 — the clock ticked
  assert_eq!(
    sink.events().len(),
    2,
    "the failing exit is an event, so the capture at len 1 is strictly below it"
  );
  rewind(&mut sink, ckp); // a real truncation, not a rewind-to-current

  assert_eq!(
    sink.events(),
    &[Event::StartNode {
      kind: K_NODE,
      forward_parent: None
    }],
    "the capture promised StartNode(K_NODE) and got it back"
  );
}

/// The **success exit** under the same drive, unchanged — the precedent the failing exit now
/// matches rather than contradicts. The finish is an append, the rollback into the window
/// truncates it, the open node returns, and the resumed window may lawfully re-close (the
/// `#98` cross-checkpoint-close clause).
#[test]
fn the_success_exit_rollback_into_the_window_is_exact_and_reclosable() {
  let mut sink = verbose_sink("ab");
  let _m = sink.cst_start(K_NODE);
  let ckp = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.cst_finish(K_NODE); // success exit: an append
  rewind(&mut sink, ckp); // rollback into the window
  assert_eq!(
    sink.events(),
    &[Event::StartNode {
      kind: K_NODE,
      forward_parent: None
    }],
    "exact: the open node is back"
  );
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.record_token(&MiniTok(b'b'), &span(1, 2));
  sink.cst_finish(K_NODE); // the reopened frame re-closes — legal per #98
  let (green, _emitter) = sink.finish(K_ROOT);
  let root = tree(green.expect("balanced"));
  assert_eq!(
    root.first_child().expect("Root[Node]").kind(),
    K_NODE,
    "same drive, success exit: the node survives the window rollback"
  );
}

/// **E4, healed as a corollary.** A live mark between the slot and the exit freezes a depth over
/// the prefix below it, and the eager rewrite falsified that frozen fact in place: the row went
/// on claiming depth 1 over a prefix whose start had become a tombstone, which masked
/// `cst_finish`'s debug underflow wall and cost the at-cause tier.
///
/// With the demotion on an event, a frozen depth stays true because both the `+1` start and the
/// `−1` demote are *events* — nothing below a live mark can change under it. The mark here
/// survives the rollback, still reads 1, and the finish it governs is correctly admitted.
#[test]
fn a_frozen_row_depth_stays_true_across_a_demote_and_its_rollback() {
  let mut sink = verbose_sink("ab");
  let m = sink.cst_start(K_NODE); // slot 0
  let _outer = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink); // mark 1, depth 1 — stays live
  sink.record_token(&MiniTok(b'a'), &span(0, 1)); // len 2
  let ckp = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink); // mark 2, depth 1
  sink.record_token(&MiniTok(b'b'), &span(1, 2)); // len 3
  sink.cst_demote(m, K_NODE); // len 4 — appended, ABOVE both marks
  rewind(&mut sink, ckp); // spends mark 2, keeps mark 1

  assert_eq!(
    sink.events(),
    &[
      Event::StartNode {
        kind: K_NODE,
        forward_parent: None
      },
      Event::Token {
        kind: K_TOK,
        span: span(0, 1)
      },
    ],
    "the demote went with the rollback; the surviving mark's prefix is untouched"
  );

  // The surviving mark holds depth 1 over `[StartNode(K_NODE)]`, and that is still the truth,
  // so this finish is admitted rather than masked — the debug wall it consults is exact.
  sink.record_token(&MiniTok(b'b'), &span(1, 2));
  sink.cst_finish(K_NODE);
  let (green, _emitter) = sink.finish(K_ROOT);
  let green = green.expect("balanced");
  assert_eq!(text(green.clone()), "ab");
  assert_eq!(shape(&green), "Root[Node[Tok\"a\" Tok\"b\"]]");
}

/// F-A2 (the dangle): a wrap inside a to-be-declined branch writes the tombstone's
/// forward_parent; the decline truncates the StartAt but the write targets a pre-mark
/// slot — only the journal's reverse-replay restores it. Without it, the pointer dangles
/// above the truncation.
#[test]
fn rewind_reverses_the_forward_parent_write() {
  let mut sink = verbose_sink("abc");
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  let mark = sink.cst_mark();
  sink.record_token(&MiniTok(b'b'), &span(1, 2));
  let ckp = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);

  // The speculative wrap: StartAt + finish, with the journaled fp write onto index 1.
  sink.cst_start_at(mark, K_WRAP);
  sink.record_token(&MiniTok(b'c'), &span(2, 3));
  sink.cst_finish(K_WRAP);
  assert_eq!(sink.forward_parent_at(1), NonZeroU32::new(2));
  assert_eq!(sink.journal_len(), 1);

  // The decline: truncation must reverse the interior write, not just drop the suffix.
  rewind(&mut sink, ckp);
  assert_eq!(
    sink.forward_parent_at(1),
    None,
    "the journaled forward_parent write survived the rewind (F-A2's dangling pointer)"
  );
  assert_eq!(sink.journal_len(), 0);
  assert_eq!(
    sink.events().len(),
    3,
    "the log is back at the capture's length"
  );
}

/// F-A3 (the steal): after the decline, the retry opens an unrelated node and parses on.
/// With the write reversed, nothing ties the retry's events to the abandoned wrap — the
/// tombstone is pristine and no StartAt names it.
#[test]
fn regrown_branch_cannot_inherit_a_dead_wrap() {
  let mut sink = verbose_sink("abc");
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  let mark = sink.cst_mark();
  sink.record_token(&MiniTok(b'b'), &span(1, 2));
  let ckp = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  sink.cst_start_at(mark, K_WRAP);
  sink.record_token(&MiniTok(b'c'), &span(2, 3));
  sink.cst_finish(K_WRAP);
  rewind(&mut sink, ckp);

  // The retry: an unrelated List over the next token.
  sink.cst_start(K_LIST);
  sink.record_token(&MiniTok(b'd'), &span(2, 3));
  sink.cst_finish(K_LIST);

  assert_eq!(
    sink.forward_parent_at(1),
    None,
    "the dead wrap leaked into the retry's timeline (F-A3's stolen start)"
  );
  assert!(
    !sink
      .events()
      .iter()
      .any(|ev| matches!(ev, Event::StartAt { .. })),
    "no StartAt survives the decline"
  );
}

/// A capture of the empty log returns the inner emitter to its construction-time state.
#[test]
fn rewind_to_the_origin_empties_the_inner() {
  let mut sink = verbose_sink("");
  let start = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  emit_error(&mut sink, 0, 1);
  emit_error(&mut sink, 1, 2);
  rewind(&mut sink, start);
  assert!(sink.inner_ref().is_empty());
  assert_eq!(sink.events().len(), 0);
}

/// Record-then-propagate: the Diag slot lands on the `Err` edge too, so a fatal unwind's
/// guard-driven rewind still sees an exact log.
#[test]
fn diag_slot_lands_on_the_err_edge_too() {
  let mut sink: FatalSink<'_> = sink_over("a", Fatal, profile());
  let verdict = Emitter::<MiniLexer<'_>, TestErr>::error(&mut sink, span(0, 1), TestErr::Custom(9));
  assert!(verdict.is_err(), "fatal emitters reject");
  assert_eq!(
    sink.events().len(),
    1,
    "the forwarded diagnostic occupies its Diag slot even when the inner verdict is Err"
  );
  assert!(matches!(sink.events()[0], Event::Diag { .. }));
}

/// Labels forward to the inner emitter (they are scope state, not emissions — no Diag
/// slot), and the inner snapshots them into its own entries as usual.
#[test]
fn labels_forward_without_diag_slots() {
  let mut sink = verbose_sink("");
  Emitter::<MiniLexer<'_>, TestErr>::enter_label(&mut sink, "field");
  assert_eq!(sink.events().len(), 0, "a label is not an emission");
  emit_error(&mut sink, 0, 1);
  Emitter::<MiniLexer<'_>, TestErr>::exit_label(&mut sink);
  let told: Vec<_> = sink.inner_ref().diagnostics().collect();
  assert_eq!((told.len(), told[0].labels()), (1, &["field"][..]));
}

/// A rewind to the current length truncates nothing — the
/// era does not bump, so previously issued marks stay live.
#[test]
fn rewind_to_current_mark_is_truncation_free() {
  let mut sink = verbose_sink("");
  let mark = sink.cst_mark();
  let ckp = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  assert_eq!(sink.floor(), 1);
  rewind(&mut sink, ckp);
  assert_eq!(sink.floor(), 0, "the capture is over");
  // The mark predates the (no-op) rewind and must still spend cleanly.
  sink.cst_start_at(mark, K_WRAP);
  sink.cst_finish(K_WRAP);
}

/// The wrap brackets exactly the hole's buffered token events — interleaved Diag slots
/// ride inside, tokens outside the hole span stay outside.
#[test]
fn hole_wrap_brackets_the_buffered_suffix() {
  let mut sink = verbose_sink("xab");
  // A committed token BEFORE the hole: outside the wrap.
  sink.record_token(&MiniTok(b'x'), &span(0, 1));
  // The hole's tokens, with a crossed lexer error between them (a Diag slot).
  sink.record_token(&MiniTok(b'a'), &span(1, 2));
  Emitter::<MiniLexer<'_>, TestErr>::lexer_error(&mut sink, span(2, 3), MiniErr)
    .expect("verbose collects");
  sink.record_token(&MiniTok(b'b'), &span(3, 4));

  Emitter::<MiniLexer<'_>, TestErr>::skipped(&mut sink, span(1, 4), 2).expect("verbose collects");

  assert_eq!(
    sink.events(),
    &[
      Event::Token {
        kind: K_TOK,
        span: span(0, 1)
      },
      Event::StartNode {
        kind: K_ERR,
        forward_parent: None
      },
      Event::Token {
        kind: K_TOK,
        span: span(1, 2)
      },
      Event::Diag {
        error_span: Some(span(2, 3))
      },
      Event::Token {
        kind: K_TOK,
        span: span(3, 4)
      },
      Event::FinishNode { kind: K_ERR },
      Event::Diag { error_span: None },
    ]
  );
}

/// A zero-skip hole produces no node (and the crate's caller never even emits one).
#[test]
fn zero_skip_hole_makes_no_node() {
  let mut sink = verbose_sink("a");
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  Emitter::<MiniLexer<'_>, TestErr>::skipped(&mut sink, span(1, 1), 0).expect("collects");
  assert_eq!(sink.events().len(), 2, "one token, one Diag — no wrap");
  assert!(matches!(sink.events()[1], Event::Diag { .. }));
}

/// A hole with no buffered token events (no auto-emission wired, or a direct call) has
/// nothing to wrap: no node, just the forwarded diagnostic.
#[test]
fn tokenless_hole_makes_no_node() {
  let mut sink = verbose_sink("");
  Emitter::<MiniLexer<'_>, TestErr>::skipped(&mut sink, span(0, 4), 3).expect("collects");
  assert_eq!(sink.events().len(), 1);
  assert!(matches!(sink.events()[0], Event::Diag { .. }));
}

/// E6's one behavioural risk, met head-on: the scan enters at the start of the pure-`Diag`
/// tail, so a wrappable token **under** a diagnostic run must still be found and wrapped
/// (al8n/tokora#305). The ceiling skips exactly the iterations the `Diag` arm would have
/// `continue`d over; it is not a boundary on how far back the wrap may reach.
#[test]
fn hole_wrap_reaches_under_a_diagnostic_run() {
  let mut sink = verbose_sink("ab");
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  // Three diagnostics with no token between them: the buffer now ends in a pure-`Diag` tail,
  // which is the shape whose rescan was quadratic.
  emit_error(&mut sink, 0, 1);
  emit_error(&mut sink, 0, 2);
  emit_error(&mut sink, 0, 3);

  Emitter::<MiniLexer<'_>, TestErr>::skipped(&mut sink, span(0, 1), 1).expect("collects");

  assert!(
    matches!(sink.events()[0], Event::StartNode { kind: K_ERR, .. }),
    "the wrap still opens at the token beneath the Diag run: {:?}",
    sink.events()
  );
  assert!(
    matches!(sink.events()[5], Event::FinishNode { kind: K_ERR }),
    "…and closes above it: {:?}",
    sink.events()
  );
}

/// The wrap survives a later rewind like any other events: a checkpoint below the hole
/// unwinds wrap and tokens together.
#[test]
fn hole_wrap_rewinds_with_the_log() {
  let mut sink = verbose_sink("xab");
  sink.record_token(&MiniTok(b'x'), &span(0, 1));
  let ckp = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  sink.record_token(&MiniTok(b'a'), &span(1, 2));
  sink.record_token(&MiniTok(b'b'), &span(2, 3));
  Emitter::<MiniLexer<'_>, TestErr>::skipped(&mut sink, span(1, 3), 2).expect("collects");
  assert_eq!(sink.events().len(), 6);
  rewind(&mut sink, ckp);
  assert_eq!(sink.events().len(), 1, "wrap, tokens, and Diag all unwind");
}

/// The capped inner's kept records and refused errors, read off the sink.
fn inner_tally(sink: &VerboseSink<'_>) -> (usize, u64) {
  (
    sink.inner_ref().diagnostics().len(),
    sink.inner_ref().refused_errors(),
  )
}

/// An inner `Verbose` with a ceiling rewinds with the log like any other: the row the sink
/// captures at `checkpoint` holds the inner's mark, which counts the errors it refused. So a
/// rolled-back branch that emitted past the ceiling leaves the inner's count and mark as they
/// were, and a kept one leaves them moved.
#[test]
fn a_capped_inner_rewinds_its_refused_errors_with_the_log() {
  let mut sink: VerboseSink<'_> = sink_over("", Verbose::with_max_diagnostics(2), profile());
  emit_error(&mut sink, 0, 1);
  emit_error(&mut sink, 1, 2);
  emit_error(&mut sink, 2, 3);
  assert_eq!(
    inner_tally(&sink),
    (2, 1),
    "the ceiling keeps two and counts the third"
  );

  let rolled_back = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  emit_error(&mut sink, 3, 4);
  emit_error(&mut sink, 4, 5);
  assert_eq!(inner_tally(&sink), (2, 3));
  rewind(&mut sink, rolled_back);
  assert_eq!(
    inner_tally(&sink),
    (2, 1),
    "the rolled-back branch's refused errors are uncounted with its Diag slots"
  );
  assert_eq!(sink.events().len(), 3);

  let kept = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  emit_error(&mut sink, 5, 6);
  keep(kept);
  assert_eq!(
    inner_tally(&sink),
    (2, 2),
    "the kept branch's refused error stays counted"
  );
  assert_eq!(sink.events().len(), 4);
}

/// A refused hole still wraps its tokens: the sink wraps a hole before it forwards the report,
/// whatever the inner then answers. `hole_wrap_rewinds_with_the_log`'s three tokens and hole,
/// over an inner that keeps nothing: the wrap and the `Diag` slot are in the event log, and the
/// inner keeps nothing and counts nothing.
#[test]
fn a_refused_hole_still_wraps_its_tokens() {
  let mut sink: VerboseSink<'_> = sink_over("xab", Verbose::with_max_diagnostics(0), profile());
  sink.record_token(&MiniTok(b'x'), &span(0, 1));
  sink.record_token(&MiniTok(b'a'), &span(1, 2));
  sink.record_token(&MiniTok(b'b'), &span(2, 3));
  Emitter::<MiniLexer<'_>, TestErr>::skipped(&mut sink, span(1, 3), 2).expect("collects");
  assert_eq!(
    sink.events(),
    &[
      Event::Token {
        kind: K_TOK,
        span: span(0, 1)
      },
      Event::StartNode {
        kind: K_ERR,
        forward_parent: None
      },
      Event::Token {
        kind: K_TOK,
        span: span(1, 2)
      },
      Event::Token {
        kind: K_TOK,
        span: span(2, 3)
      },
      Event::FinishNode { kind: K_ERR },
      Event::Diag { error_span: None },
    ],
    "the hole's tokens are wrapped and its Diag slot is appended, though the inner refused it"
  );
  assert_eq!(
    inner_tally(&sink),
    (0, 0),
    "a refused hole is neither kept nor counted"
  );
}

/// The reported condition, inverted. A caller-chosen span reaches back over a token
/// committed before a live checkpoint; the wrap start is floored at the mark, so the rewind
/// restores the pre-checkpoint log **exactly** instead of leaving an orphan error start
/// where a committed token used to be.
#[test]
fn hole_wrap_floors_at_the_youngest_live_row() {
  let mut sink = verbose_sink("a j");
  sink.record_token(&MiniTok(b'a'), &span(0, 1)); // idx 0 — committed
  sink.record_token(&MiniTok(b' '), &span(1, 2)); // idx 1 — committed trivia
  let before = sink.events().to_vec();
  let ckp = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink); // mark 2
  sink.record_token(&MiniTok(b'j'), &span(2, 3)); // idx 2 — the junk this transaction skipped

  // The span widens BACKWARD over the already-committed trivia at idx 1 — the shape an
  // IDE-facing recoverer produces when it reports "everything from the whitespace onward".
  Emitter::<MiniLexer<'_>, TestErr>::skipped(&mut sink, span(1, 3), 1).expect("collects");

  assert_eq!(
    sink.events(),
    &[
      Event::Token {
        kind: K_TOK,
        span: span(0, 1)
      },
      Event::Token {
        kind: K_TOK,
        span: span(1, 2)
      },
      Event::StartNode {
        kind: K_ERR,
        forward_parent: None
      },
      Event::Token {
        kind: K_TOK,
        span: span(2, 3)
      },
      Event::FinishNode { kind: K_ERR },
      Event::Diag { error_span: None },
    ],
    "the wrap starts AT the mark, not below it: the committed trivia stays outside"
  );

  rewind(&mut sink, ckp);
  assert_eq!(
    sink.events(),
    &before[..],
    "rewind is exact — before the floor this left `[T_a, StartNode(K_ERR)]`, a committed \
     token replaced by an unbalanced error start"
  );
}

/// Suffix discipline is untouched: when the span covers only tokens this transaction
/// settled, the floor is not the binding constraint and the whole hole is wrapped. This is
/// the shape every in-crate `sync_balanced` recovery produces.
#[test]
fn hole_wrap_covers_a_post_checkpoint_hole_whole() {
  let mut sink = verbose_sink("xyab");
  sink.record_token(&MiniTok(b'x'), &span(0, 1)); // idx 0
  let ckp = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink); // mark 1 — the floor
  sink.record_token(&MiniTok(b'y'), &span(1, 2)); // idx 1 — settled, outside the hole
  sink.record_token(&MiniTok(b'a'), &span(2, 3)); // idx 2 — the hole
  sink.record_token(&MiniTok(b'b'), &span(3, 4)); // idx 3 — the hole

  Emitter::<MiniLexer<'_>, TestErr>::skipped(&mut sink, span(2, 4), 2).expect("collects");

  assert_eq!(
    sink.events(),
    &[
      Event::Token {
        kind: K_TOK,
        span: span(0, 1)
      },
      Event::Token {
        kind: K_TOK,
        span: span(1, 2)
      },
      Event::StartNode {
        kind: K_ERR,
        forward_parent: None
      },
      Event::Token {
        kind: K_TOK,
        span: span(2, 3)
      },
      Event::Token {
        kind: K_TOK,
        span: span(3, 4)
      },
      Event::FinishNode { kind: K_ERR },
      Event::Diag { error_span: None },
    ],
    "wrap start 2 sits strictly above the floor 1 — the span's own reach binds, not the floor"
  );
  let _ = ckp;
}

/// No capture at all: the floor is 0 and the wrap may start at the very first event, which
/// is what an unguarded top-level recovery has always done.
#[test]
fn hole_wrap_with_no_capture_floors_at_zero() {
  let mut sink = verbose_sink("ab");
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.record_token(&MiniTok(b'b'), &span(1, 2));

  Emitter::<MiniLexer<'_>, TestErr>::skipped(&mut sink, span(0, 2), 2).expect("collects");

  assert_eq!(
    sink.events(),
    &[
      Event::StartNode {
        kind: K_ERR,
        forward_parent: None
      },
      Event::Token {
        kind: K_TOK,
        span: span(0, 1)
      },
      Event::Token {
        kind: K_TOK,
        span: span(1, 2)
      },
      Event::FinishNode { kind: K_ERR },
      Event::Diag { error_span: None },
    ],
    "no capture floors at 0 — the whole buffer is wrappable"
  );
}

/// The boundary itself: the wrap starts at exactly the mark index. A mark at `at`
/// names the prefix `0..at`, which an insert *at* `at` leaves byte-for-byte alone — so the
/// rewind is still exact at the tightest legal splice point.
#[test]
fn hole_wrap_at_the_floor_boundary_rewinds_exactly() {
  let mut sink = verbose_sink("ab");
  sink.record_token(&MiniTok(b'a'), &span(0, 1)); // idx 0
  let before = sink.events().to_vec();
  let ckp = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink); // mark 1 == the eventual wrap start
  sink.record_token(&MiniTok(b'b'), &span(1, 2)); // idx 1

  Emitter::<MiniLexer<'_>, TestErr>::skipped(&mut sink, span(1, 2), 1).expect("collects");

  assert_eq!(
    sink.events(),
    &[
      Event::Token {
        kind: K_TOK,
        span: span(0, 1)
      },
      Event::StartNode {
        kind: K_ERR,
        forward_parent: None
      },
      Event::Token {
        kind: K_TOK,
        span: span(1, 2)
      },
      Event::FinishNode { kind: K_ERR },
      Event::Diag { error_span: None },
    ],
    "at == floor == 1: the splice lands exactly on the mark"
  );

  rewind(&mut sink, ckp);
  assert_eq!(
    sink.events(),
    &before[..],
    "rewind to a mark the splice sat on is still exact"
  );
}

/// The floor's second term. a kept capture leaves `Sink::floor` where it raised it, and that
/// can be **above** the innermost live capture — so a floor read off the live ones alone
/// would still let the splice cross a frozen `(mark, depth)` prefix. Nothing tears, but the
/// depth memo goes stale: `derived_depth` keeps summing from a prefix that no longer holds
/// the events it was frozen over, and `cst_finish`'s global-underflow check then fires on a
/// buffer whose node genuinely is open.
#[test]
fn hole_wrap_floors_at_the_released_floor_too() {
  let mut sink = verbose_sink("abcde");
  sink.cst_start(K_NODE); // idx 0 — depth +1, still open at the end
  sink.record_token(&MiniTok(b'a'), &span(0, 1)); // idx 1
  let outer = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink); // mark 2 — stays live
  let before = sink.events().to_vec();
  sink.record_token(&MiniTok(b'b'), &span(1, 2)); // idx 2
  sink.record_token(&MiniTok(b'c'), &span(2, 3)); // idx 3
  sink.record_token(&MiniTok(b'd'), &span(3, 4)); // idx 4
  let inner = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink); // mark 5
  keep(inner); // committed → Sink::floor = mark 5
  sink.record_token(&MiniTok(b'e'), &span(4, 5)); // idx 5

  // Reaches down to idx 3: above the live capture (mark 2), below the kept one (5).
  Emitter::<MiniLexer<'_>, TestErr>::skipped(&mut sink, span(2, 5), 3).expect("collects");

  assert_eq!(
    sink.events().len(),
    9,
    "start, four tokens, the wrap's start, the junk token, the wrap's finish, the Diag"
  );
  assert_eq!(
    sink.events()[5],
    Event::StartNode {
      kind: K_ERR,
      forward_parent: None
    },
    "the wrap starts at the KEPT capture (5), not at the live one (2)"
  );

  // Would panic with "global underflow" on a staled memo — K_NODE is open, depth is 1.
  sink.cst_finish(K_NODE);

  rewind(&mut sink, outer);
  assert_eq!(
    sink.events(),
    &before[..],
    "the surviving live capture rewinds exactly"
  );
}

/// An older capture kept while a younger one, at a higher mark, is live: a rewind to the
/// younger keeps the older one's floor. The mistake: a mark that holds no floor, or one from
/// after its own capture.
#[test]
fn an_older_commit_stands_under_a_rewind_to_a_younger_capture() {
  let mut sink = verbose_sink("abc");
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  let older = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  sink.record_token(&MiniTok(b'b'), &span(1, 2));
  let younger = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  sink.record_token(&MiniTok(b'c'), &span(2, 3));

  keep(older);
  rewind(&mut sink, younger);
  Emitter::<MiniLexer<'_>, TestErr>::skipped(&mut sink, span(0, 2), 2).expect("collects");
  assert!(
    matches!(sink.events()[1], Event::StartNode { kind: K_ERR, .. }),
    "the wrap starts at the committed mark: {:?}",
    sink.events()
  );
}

/// Two captures with nothing recorded between them. The younger is kept, and the older still goes
/// back, with the floor from before both. The mistake: a floor found by the length, which the two
/// share.
#[test]
fn two_captures_at_one_length_stay_apart() {
  let mut sink = verbose_sink("ab");
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  let first = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  let second = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  keep(second);

  sink.record_token(&MiniTok(b'b'), &span(1, 2));
  rewind(&mut sink, first);
  assert_eq!(sink.events().len(), 1);
  assert_eq!(sink.floor(), 0);
}

/// The parse_partial round-threading configuration: a `&mut Sink<E>` in the emitter
/// seat. Every event lands in the sink through the blanket forward.
#[test]
fn mut_ref_sink_records_events() {
  let mut sink = verbose_sink("a");
  {
    let mut threaded: &mut VerboseSink<'_> = &mut sink;
    CstEmitter::<MiniLexer<'_>, TestErr>::cst_start(&mut threaded, K_NODE);
    let tok = MiniTok(b'a');
    let sp = span(0, 1);
    Emitter::<MiniLexer<'_>, TestErr>::token(&mut threaded, tok.0, &sp.start(), &sp.end());
    let mark = CstEmitter::<MiniLexer<'_>, TestErr>::cst_mark(&mut threaded);
    CstEmitter::<MiniLexer<'_>, TestErr>::cst_start_at(&mut threaded, mark, K_WRAP);
    CstEmitter::<MiniLexer<'_>, TestErr>::cst_finish(&mut threaded, K_WRAP);
    CstEmitter::<MiniLexer<'_>, TestErr>::cst_finish(&mut threaded, K_NODE);
  }
  assert_eq!(sink.events().len(), 6);
}

/// F-A6/F-A1 at the wall: an orphan finish is a typed error — rowan's silent absorption
/// of one level of imbalance under the root wrapper is unreachable, because the sink's
/// own stack refuses before the builder sees the pop.
#[test]
fn orphan_finish_is_a_typed_error_not_an_absorbed_close() {
  let mut sink = verbose_sink("a");
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  // The release-build shape (debug builds refuse this at emission): a finish whose start
  // was rolled back away.
  sink.push_raw_event_for_tests(Event::FinishNode { kind: K_NODE });
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("the imbalance must be refused, never absorbed"),
    FinishError::OrphanFinish { index: 1 }
  );
}

/// F-A7's release backstop: a reserved (tombstone-band) kind on a token event is refused
/// at materialization — rowan would otherwise defer it to a query-time panic arbitrarily
/// far from the parse.
#[test]
fn reserved_kind_is_refused_at_finish() {
  let mut sink = verbose_sink("a");
  sink.push_raw_event_for_tests(Event::Token {
    kind: TOMBSTONE,
    span: span(0, 1),
  });
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("the reserved band never reaches rowan"),
    FinishError::ReservedKind { index: 0 }
  );

  let (green, _emitter) = verbose_sink("").finish(TOMBSTONE);
  assert_eq!(
    green.expect_err("the root kind is validated too"),
    FinishError::ReservedRootKind
  );
}

/// Offsets beyond u32 are refused whole — rowan text sizes are u32 and nothing truncates
/// silently.
#[test]
fn offset_overflow_is_refused() {
  let mut sink = verbose_sink("a");
  sink.record_token(&MiniTok(b'a'), &span(0, u32::MAX as usize + 10));
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("no silent truncation"),
    FinishError::OffsetOverflow { index: 0 }
  );
}

/// A StartAt whose target is not a live tombstone is refused (the release backstop
/// behind the panic-at-spend validation).
#[test]
fn stale_start_at_target_is_refused_at_finish() {
  let mut sink = verbose_sink("a");
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.push_raw_event_for_tests(Event::StartAt {
    kind: K_WRAP,
    target: 0,
    prev: None,
  });
  sink.push_raw_event_for_tests(Event::FinishNode { kind: K_WRAP });
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("a wrap must target a tombstone"),
    FinishError::StaleStartAt {
      index: 1,
      target: 0
    }
  );
}

/// The journal-integrity canary: a forward_parent pointer with no matching StartAt is
/// the un-journaled abandoned wrap (the F-A2/F-A3 corruption shape) — surfaced as a
/// typed error, never a stolen start.
#[test]
fn dangling_forward_parent_is_refused_at_finish() {
  let mut sink = verbose_sink("a");
  sink.push_raw_event_for_tests(Event::StartNode {
    kind: TOMBSTONE,
    forward_parent: NonZeroU32::new(2),
  });
  sink.push_raw_event_for_tests(Event::Token {
    kind: K_TOK,
    span: span(0, 1),
  });
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("a dangling wrap pointer is corruption, not a tree"),
    FinishError::DanglingForwardParent { index: 0 }
  );
}

/// The same pair, with a hole wrapped in between: the splice put a node start into the prefix, and
/// its finish is above it. The mistake: a ledger that knows truncations only, which lets the
/// younger mark keep the start and drop the finish.
#[test]
#[should_panic(expected = "rewind to a dead mark")]
fn a_hole_wrap_ends_a_dead_mark_whose_prefix_it_splices() {
  let mut sink = verbose_sink("ab");
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.record_token(&MiniTok(b'b'), &span(1, 2));
  let older = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  let younger = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  rewind(&mut sink, older);
  Emitter::<MiniLexer<'_>, TestErr>::skipped(&mut sink, span(1, 2), 1).expect("collects");
  assert!(matches!(
    sink.events()[1],
    Event::StartNode { kind: K_ERR, .. }
  ));
  rewind(&mut sink, younger);
}

/// Commits in any order: the outer capture is kept first, and the inner one still goes back to its
/// own place. The mistake: a commit that ends the captures younger than itself.
#[test]
fn keeping_an_outer_capture_leaves_the_inner_one_good() {
  let mut sink = verbose_sink("abc");
  Sink::record_token(&mut sink, &MiniTok(b'a'), &span(0, 1));
  let outer = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  Sink::record_token(&mut sink, &MiniTok(b'b'), &span(1, 2));
  let inner = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  Sink::record_token(&mut sink, &MiniTok(b'c'), &span(2, 3));
  keep(outer);
  rewind(&mut sink, inner);
  assert_eq!(sink.events().len(), 2);
  assert_eq!(sink.floor(), 1, "the outer commit stands");
}

/// Closes `depth` enclosing nodes through the handle's emitter — the valid closes whose
/// depth a wrong rewind would corrupt.
fn close_open_nodes(sink: &mut VerboseSink<'_>, depth: usize) {
  for _ in 0..depth {
    CstEmitter::<MiniLexer<'_>, TestErr>::cst_finish(sink, K_NODE);
  }
}

/// The chain survives the normal backtracking rhythm. Two wraps on one target, a truncation
/// between them, a regrow, and a fresh spend: the tombstone's head pointer and every `prev`
/// link must describe exactly the wraps that survived.
///
/// This is the property that makes the chain safe without any extra bookkeeping: `prev`
/// always points strictly *older*, and truncation removes only a suffix, so a surviving
/// `StartAt`'s chain is intact by construction. Falsified by: a head pointer naming a
/// truncated slot, a link that outlives the wrap it named, or a materialization that loses a
/// node.
#[test]
fn wrap_chain_survives_rewind_and_regrow() {
  let mut sink = verbose_sink("a");
  let mark = sink.cst_mark(); // index 0
  sink.record_token(&MiniTok(b'a'), &span(0, 1)); // index 1
  let ckp = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink); // the truncation point, index 2

  // The branch that dies: one wrap declared and then rolled back.
  sink.cst_start_at(mark, K_WRAP); // index 2
  assert_eq!(
    sink.forward_parent_at(0),
    NonZeroU32::new(2),
    "the head points at the newest wrap while it is live"
  );
  rewind(&mut sink, ckp);
  assert_eq!(
    sink.forward_parent_at(0),
    None,
    "the journal restored the head along with the truncation"
  );

  // Regrow: two wraps on the same target, the second declared after the first.
  sink.cst_start_at(mark, K_WRAP); // index 2
  sink.cst_start_at(mark, K_NODE); // index 3
  assert_eq!(
    sink.forward_parent_at(0),
    NonZeroU32::new(3),
    "the head names the NEWEST wrap; the older one rides its `prev`"
  );
  sink.cst_finish(K_WRAP);
  sink.cst_finish(K_NODE);

  let (green, _emitter) = sink.finish(K_ROOT);
  let green = green.expect("a regrown chain materializes");
  assert_eq!(text(green.clone()), "a");
  // Materialization order is newest-first, so the LAST-declared wrap is the outer node.
  let root = tree(green);
  let outer = root
    .children()
    .next()
    .expect("one retro-wrapped node under the root");
  assert_eq!(outer.kind(), K_NODE, "the later wrap is the outer node");
  let inner = outer
    .children()
    .next()
    .expect("the earlier wrap nests inside");
  assert_eq!(inner.kind(), K_WRAP);
}

/// A `StartAt` that no chain reaches is **refused**, never silently dropped.
///
/// This is the one integrity question following chains introduces. The old shape
/// materialized every `StartAt` from a keyed index built over the whole buffer, so an
/// unreachable one could not exist; a chain walk only materializes what the target's head
/// pointer leads to, and a node that vanishes from an otherwise-`Ok` tree is exactly the
/// lossless-but-wrong-shape failure this walk exists to refuse.
///
/// The cell is built by raw event injection **on purpose**: the public API cannot produce an
/// unreachable `StartAt` — `cst_start_at` writes the head pointer and the journal restores it
/// — and that unreachability-through-the-API is precisely the integrity being pinned, not a
/// gap in it. Falsified by: an `Ok` tree (the node dropped in silence), or any other error.
#[test]
fn unreachable_start_at_is_refused_not_dropped() {
  let mut sink = verbose_sink("a");
  // A tombstone whose head names the SECOND wrap only.
  sink.push_raw_event_for_tests(Event::StartNode {
    kind: TOMBSTONE,
    forward_parent: NonZeroU32::new(3),
  }); // index 0
  sink.push_raw_event_for_tests(Event::Token {
    kind: K_TOK,
    span: span(0, 1),
  }); // index 1
  // index 2: a wrap of the same target that the chain does not reach — its `prev` is unset,
  // and the head skips over it.
  sink.push_raw_event_for_tests(Event::StartAt {
    kind: K_WRAP,
    target: 0,
    prev: None,
  });
  sink.push_raw_event_for_tests(Event::StartAt {
    kind: K_NODE,
    target: 0,
    prev: None,
  }); // index 3
  sink.push_raw_event_for_tests(Event::FinishNode { kind: K_NODE });

  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("an unreachable retro-wrap is corruption, not a node to drop"),
    FinishError::DanglingForwardParent { index: 0 }
  );
}

/// A kind the dialect's own validator rejects never reaches rowan: materialization refuses it
/// with the offending index and value, instead of leaving a `kind_from_raw` panic to fire at
/// some later query.
///
/// Falsified by: an `Ok` tree, a `ReservedKind` (60 000 is not the reserved band), or an
/// `InvalidDialectKind` naming a different kind.
///
/// Both halves reach materialization through raw event injection, which is the point: that is
/// the ONE route by which a kind arrives without passing a door, and it is `pub(crate)`. Every
/// route a caller outside this crate can take — `cst_start`, `cst_start_at`, and the single
/// `record_token` body behind both token doors — validates in every build and panics at the
/// cause. This wall is the in-crate backstop for the raw route, and it is
/// `debug_assertions`-gated: it has teeth in debug-assertions test runs and the CI profiles
/// that run this cell; release-profile test runs do not exercise that wall.
///
/// **Debug-only, and deliberately so.** The wall this exercises is `cfg!(debug_assertions)`-
/// gated in the walk, because keeping it per-event in release costs a measured 4.4% on ordinary
/// materialization while every externally reachable door already validates unconditionally.
/// This cell would therefore pass vacuously under `cargo test --release` — it would observe an
/// `Ok` tree and no refusal — so it is compiled only where the wall exists. The doors' own
/// every-build refusals are pinned separately and run in both profiles.
#[cfg(debug_assertions)]
#[test]
fn out_of_language_kind_refused() {
  const OUT_OF_LANGUAGE: u16 = OUTSIDE;

  // A dialect that names only the low kinds — and a stream that leaks one far above them.
  let narrow = CstProfile::new(map_tok, KindValidator::new(|k| k < 100), K_ERR, K_GAP);
  let mut sink: VerboseSink<'_> = sink_over("a", Verbose::new(), narrow);
  sink.push_raw_event_for_tests(Event::Token {
    kind: OUT_OF_LANGUAGE,
    span: span(0, 1),
  });
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("a kind outside the dialect's space is not a tree"),
    FinishError::InvalidDialectKind {
      index: 0,
      kind: OUT_OF_LANGUAGE
    }
  );

  // The node channel is walled by the same predicate, from the same one call.
  let narrow = CstProfile::new(map_tok, KindValidator::new(|k| k < 100), K_ERR, K_GAP);
  let mut sink: VerboseSink<'_> = sink_over("a", Verbose::new(), narrow);
  sink.push_raw_event_for_tests(Event::StartNode {
    kind: OUT_OF_LANGUAGE,
    forward_parent: None,
  });
  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("node kinds are validated too"),
    FinishError::InvalidDialectKind {
      index: 0,
      kind: OUT_OF_LANGUAGE
    }
  );
}

/// **A PIN OF A KNOWN-OPEN DEFECT.** Duplicated **zero-width** token events survive: the
/// monotone wall is `start < covered`, and two `[0, 0)` spans never satisfy it.
///
/// **This is a SEPARATE defect from the parse-to-emitter identity gap, and it is deliberately
/// not grouped with it.** Nothing here involves a session, a second attempt, or two parses:
/// the log below is one a *single* parse could produce, so an identity check between a parse
/// and its emitter would close nothing here and this cell would keep passing on its wrong
/// answer. What it actually pins is a materialization property — `finish` does not refuse
/// duplicate zero-width token spans — and it flips only when materialization starts doing so.
///
/// Zero-width committed tokens are outside what a conforming lexer produces: a token is a span
/// of consumed bytes, and a lexer that returns them without advancing does not terminate. So
/// this is unreachable by driving a well-behaved dialect, which is why it is a smaller defect
/// than its neighbours rather than a member of their class. It is pinned anyway for two routes
/// the crate already treats as real: the raw event surface used here, and a third-party
/// `Lexer` that does not honour the contract — the sink's release walls exist precisely for
/// histories the emission-time asserts refuse.
#[test]
fn duplicate_zero_width_tokens_are_not_yet_detected() {
  let mut sink = verbose_sink("a");
  for _ in 0..2 {
    sink.push_raw_event_for_tests(Event::Token {
      kind: K_TOK,
      span: span(0, 0),
    });
  }
  sink.record_token(&MiniTok(b'a'), &span(0, 1));

  let (green, _emitter) = sink.finish(K_ROOT);
  let green = green.expect("zero-width spans slip past the monotone wall");
  assert_eq!(text(green.clone()), "a");
  let kinds: std::vec::Vec<u16> = tree(green)
    .children_with_tokens()
    .map(|e| e.kind())
    .collect();
  assert_eq!(
    kinds,
    std::vec![K_TOK, K_TOK, K_TOK],
    "three tokens where one was real: the duplicates are indistinguishable in the tree"
  );
}

/// The construction-time reservation is **the source's length rounded up to a power of two,
/// capped** — the capacity the `Vec`'s own doubling would have reached, bought in one step.
///
/// The rounding is the load-bearing half and it is pinned as a *measured* fact, not a
/// preference: reserving the raw length instead under-reserves a lossless log (1.11 events per
/// byte on the reference document), so the log overruns the reservation and pays a
/// double-sized reallocation on top of a large eager one — measured **slower than reserving
/// nothing**. A power of two is exactly the block the growth would have ended on.
///
/// The cap is the safety half: past it the byte count stops being evidence about the event
/// count, and a grammar whose tokens are long must not reserve gigabytes.
///
/// Falsified by: a reservation that is not a power of two (the trap above), one that scales
/// past the cap, or one that allocates for an empty source.
#[test]
fn the_event_log_reserves_the_doubling_chains_own_capacity() {
  let empty = verbose_sink("");
  assert_eq!(
    empty.events_capacity(),
    0,
    "an empty source must not allocate an event log at all"
  );

  let small = "a".repeat(210);
  let small_sink = verbose_sink(&small);
  assert_eq!(
    small_sink.events_capacity(),
    256,
    "a 210-byte source reserves 256 events — the capacity doubling would have reached, and \
     not one allocation more"
  );

  // The reference document's ratio, restated as the property that matters: the reservation
  // must be at or above the event count, or it buys a big allocation AND a reallocation.
  let alias_len = 57_741usize;
  assert!(
    crate::cst::sink::event_capacity_for(alias_len) >= 64_085,
    "a source of {alias_len} bytes reserves {} events, below the 64,085 a lossless parse of \
     it records: the log would overrun its own reservation",
    crate::cst::sink::event_capacity_for(alias_len)
  );

  let big = "a".repeat(crate::cst::sink::event_capacity_for(usize::MAX) * 2);
  let big_sink = verbose_sink(&big);
  assert_eq!(
    big_sink.events_capacity(),
    crate::cst::sink::event_capacity_for(usize::MAX),
    "past the cap the reservation stops: the byte count is no longer evidence about the \
     event count, and a grammar with long tokens must not reserve gigabytes"
  );
}

/// The maintained scalars against their oracles, after every step of whatever the caller just
/// did.
///
/// E6 (the `Diag`-tail start) rides E5's coverage deliberately: the two are written by the same
/// one append door and restored by the same rule off the same mark, so the paths that can drift
/// one are the paths that can drift the other — and every caller of this helper already walks
/// all of them (nesting, tombstones, retro-wraps, demotes, tokens, diagnostics, hole wraps,
/// checkpoint/release, and all four rewind arms).
#[track_caller]
fn depth_matches_oracle(sink: &VerboseSink<'_>, at: &str) {
  assert_eq!(
    sink.depth(),
    sink.recount_depth(),
    "the maintained depth drifted from a full recount after {at}"
  );
  assert_eq!(
    sink.diag_tail(),
    sink.recount_diag_tail(),
    "the maintained Diag-tail start drifted from a full recount after {at}"
  );
  // E7/E8 the same way, and this one carries more than drift detection: the demote wall's
  // verdict is now the chain's, so this equality IS the equivalence the wall rests on, checked
  // against a from-scratch replay on every shape these callers build.
}

/// Every write and restore path for E5, checked against the full recount after each step:
/// nesting, tombstones, retro-wraps, demotes, tokens, diagnostics, and a hole wrap.
#[test]
fn depth_tracks_the_recount_across_every_emission_shape() {
  let mut sink = verbose_sink("abcd");
  depth_matches_oracle(&sink, "construction");
  assert_eq!(sink.depth(), 0, "an empty log has no open node");

  sink.cst_start(K_LIST);
  depth_matches_oracle(&sink, "cst_start");
  assert_eq!(sink.depth(), 1);

  let tomb = sink.cst_mark();
  depth_matches_oracle(&sink, "cst_mark (an inert tombstone: delta 0)");
  assert_eq!(
    sink.depth(),
    1,
    "a tombstone opens nothing until it is spent"
  );

  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  depth_matches_oracle(&sink, "record_token");

  emit_error(&mut sink, 0, 1);
  depth_matches_oracle(&sink, "a forwarded diagnostic");

  sink.cst_start_at(tomb, K_WRAP);
  depth_matches_oracle(&sink, "cst_start_at (a retro-wrap: delta +1)");
  assert_eq!(sink.depth(), 2);
  sink.cst_finish(K_WRAP);
  depth_matches_oracle(&sink, "the retro-wrap's finish");
  assert_eq!(sink.depth(), 1);

  let start = sink.cst_start(K_NODE);
  sink.record_token(&MiniTok(b'b'), &span(1, 2));
  sink.cst_demote(start, K_NODE);
  depth_matches_oracle(&sink, "cst_demote (the failing exit: delta -1)");
  assert_eq!(sink.depth(), 1, "Start(+1) … Demote(-1) nets zero");

  sink.record_token(&MiniTok(b'c'), &span(2, 3));
  Emitter::<MiniLexer<'_>, TestErr>::skipped(&mut sink, span(2, 3), 1)
    .expect("verbose emitters collect");
  depth_matches_oracle(&sink, "a hole wrap (Start + Finish: net zero)");
  assert_eq!(sink.depth(), 1, "the hole wrap is depth-neutral");

  sink.cst_finish(K_LIST);
  depth_matches_oracle(&sink, "the outermost finish");
  assert_eq!(sink.depth(), 0);
}

/// Deep nesting, then unwound: the scalar must be exact at every level in both directions.
#[test]
fn depth_tracks_the_recount_across_deep_nesting() {
  const D: usize = 64;
  let mut sink = verbose_sink("");
  for i in 0..D {
    sink.cst_start(K_NODE);
    assert_eq!(sink.depth(), i as i64 + 1);
    depth_matches_oracle(&sink, "a nested start");
  }
  for i in (0..D).rev() {
    sink.cst_finish(K_NODE);
    assert_eq!(sink.depth(), i as i64);
    depth_matches_oracle(&sink, "a nested finish");
  }
}

/// The arms of `rewind`, each restoring E5 the way its own contract says it must:
/// the mark's depth, the origin's zero, and the arm that truncates nothing.
#[test]
fn depth_restores_across_every_rewind_arm() {
  // (1) A truncating rewind onto a capture: the mark's depth.
  let mut sink = verbose_sink("ab");
  sink.cst_start(K_LIST);
  sink.cst_start(K_NODE);
  let ckp = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  assert_eq!(sink.depth(), 2, "the mark holds depth 2");
  sink.cst_start(K_WRAP);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  assert_eq!(sink.depth(), 3);
  rewind(&mut sink, ckp);
  depth_matches_oracle(&sink, "a truncating rewind");
  assert_eq!(sink.depth(), 2, "the abandoned branch's open node is gone");

  // Regrowth over the rewound region stays exact.
  sink.cst_start(K_WRAP);
  sink.cst_finish(K_WRAP);
  depth_matches_oracle(&sink, "regrowth after a rewind");
  assert_eq!(sink.depth(), 2);

  // (2) Rewind to the ORIGIN: depth 0, the empty log's own value.
  let mut sink = verbose_sink("ab");
  let start = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  sink.cst_start(K_LIST);
  sink.cst_start(K_NODE);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  assert_eq!(sink.depth(), 2);
  rewind(&mut sink, start);
  depth_matches_oracle(&sink, "an unwind to the origin");
  assert_eq!(sink.depth(), 0);
  assert!(sink.events().is_empty());

  // (3) Rewind to CURRENT length: truncates nothing, so the scalar is already right.
  let mut sink = verbose_sink("ab");
  sink.cst_start(K_LIST);
  let ckp = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  rewind(&mut sink, ckp);
  depth_matches_oracle(&sink, "a rewind-to-current");
  assert_eq!(sink.depth(), 1, "the still-open node stays open");

  // (4) TRUNCATE AND REOPEN — the arm a scalar depth cannot tell from arm (1), and the one
  // E7/E8 have to get right on their own. The node open at the mark is CLOSED above it and a
  // different node is opened in its place, so the rewind must reopen the first: same depth,
  // different node. It is also the case that makes reclaiming a closed node's chain slot
  // unsound — a reclaiming design hands the freed slot to `K_NODE`, the rewind then drops it as
  // "above the mark", and the mark's chain head is left naming nothing (see `OpenNode`).
  let mut sink = verbose_sink("ab");
  sink.cst_start(K_LIST);
  let ckp = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  sink.cst_finish(K_LIST);
  sink.cst_start(K_NODE);
  assert_eq!(sink.depth(), 1, "same depth as the mark, a different node");
  rewind(&mut sink, ckp);
  depth_matches_oracle(&sink, "a truncate-and-reopen rewind");
  assert_eq!(sink.depth(), 1);
  assert_eq!(
    sink.open_chain(),
    std::vec![0],
    "the rewind must reopen the node the mark had open, not leave the one that replaced it"
  );
}

/// A kept capture touches no event, so E5 is untouched by it — and a later rewind to an older one
/// must still restore that one's depth.
#[test]
fn depth_survives_a_commit_and_a_rewind_below_it() {
  let mut sink = verbose_sink("abc");
  sink.cst_start(K_LIST);
  let outer = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  sink.cst_start(K_NODE);
  let inner = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  keep(inner);
  depth_matches_oracle(&sink, "a commit");
  assert_eq!(sink.depth(), 2, "a kept branch changes no event");

  sink.cst_start(K_WRAP);
  assert_eq!(sink.depth(), 3);
  rewind(&mut sink, outer);
  depth_matches_oracle(&sink, "a rewind below the kept capture");
  assert_eq!(sink.depth(), 1);
}

/// The raw injection hook charges E5 like every other append — the shapes it builds are
/// exactly the corrupt ones the oracle most needs to agree about.
#[test]
fn depth_tracks_the_recount_across_raw_injection() {
  let mut sink = verbose_sink("");
  sink.push_raw_event_for_tests(Event::StartNode {
    kind: K_NODE,
    forward_parent: None,
  });
  depth_matches_oracle(&sink, "an injected StartNode");
  sink.push_raw_event_for_tests(Event::FinishNode { kind: K_NODE });
  depth_matches_oracle(&sink, "an injected FinishNode");
  // The orphan finish the emission door refuses: the scalar goes negative, which is why E5 is
  // signed — an unsigned cell would wrap and hide exactly the state the check looks for.
  sink.push_raw_event_for_tests(Event::FinishNode { kind: K_NODE });
  depth_matches_oracle(&sink, "an injected orphan finish");
  assert_eq!(sink.depth(), -1);
}

/// al8n/tokora#250 — the undo journal stays exact across a hole wrap with **no** fix-up pass.
/// The proof is that every entry's `StartAt` sits strictly below the splice point; this is the
/// executable half: wrap a hole above a live retro-wrap chain, then rewind below the chain and
/// require the journal to restore the tombstone's `forward_parent` to what it was.
#[test]
fn a_hole_wrap_leaves_the_undo_journal_exact_without_a_fixup() {
  let mut sink = verbose_sink("abcd");
  let start = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  let tomb = sink.cst_mark();
  assert_eq!(sink.forward_parent_at(0), None);

  // Two same-target retro-wraps: two live journal entries, the chain head on the tombstone.
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  sink.cst_start_at(tomb, K_WRAP);
  sink.cst_finish(K_WRAP);
  let after_first = Emitter::<MiniLexer<'_>, TestErr>::mark(&mut sink);
  let head_after_first = sink.forward_parent_at(0);
  sink.cst_start_at(tomb, K_WRAP);
  sink.cst_finish(K_WRAP);
  assert_eq!(sink.journal_len(), 2, "two live journaled writes");

  // A recovery hole above them: one token, wrapped in place.
  sink.record_token(&MiniTok(b'b'), &span(1, 2));
  let before = sink.events().len();
  Emitter::<MiniLexer<'_>, TestErr>::skipped(&mut sink, span(1, 2), 1)
    .expect("verbose emitters collect");
  assert_eq!(
    sink.events().len(),
    before + 3,
    "the wrap splices a StartNode, appends a FinishNode, and the report takes a Diag slot"
  );
  assert_eq!(
    sink.journal_len(),
    2,
    "a hole wrap neither adds nor drops a journaled write"
  );
  depth_matches_oracle(&sink, "a hole wrap above a live retro-wrap chain");

  // The entries still name what they named: rewinding below the SECOND wrap must restore the
  // chain head the FIRST wrap left. A journal index renamed by the splice would restore the
  // wrong slot (or none) and leave the tombstone pointing at a wrap that no longer exists.
  rewind(&mut sink, after_first);
  assert_eq!(
    sink.forward_parent_at(0),
    head_after_first,
    "the undo journal restored the exact chain head the first wrap left"
  );
  assert_eq!(sink.journal_len(), 1, "the second wrap's entry popped");

  // And all the way down: the tombstone comes back unwrapped.
  rewind(&mut sink, start);
  assert_eq!(sink.journal_len(), 0);
  assert_eq!(sink.depth(), 0);
}

/// al8n/tokora#305 at its recorded size: `H` recovery holes whose span matches no buffered
/// token, so each wrap appends no structural event and leaves one more slot for the next
/// backward scan to step over. Release profile.
///
/// The figure is what the whole call costs — the scan, the event slot, and the inner emitter's
/// collected diagnostic — so it is a **ceiling** on the scan rather than the scan alone, and it
/// is not the same instrument as the figure the CHANGELOG quotes for this shape.
#[test]
#[ignore = "wall-time measurement; run with --release --ignored --nocapture"]
fn measure_hole_wrap_scan_at_the_recorded_size() {
  const H: usize = 32768;
  let mut events = 0;
  // Best of five. The shape allocates — an event per hole and a collected diagnostic per hole —
  // so a single run reads the allocator's mood as much as the scan's cost; the minimum is the
  // least-noise estimator of the same quantity, and it is what makes the figure reproducible.
  let best = (0..5)
    .map(|_| {
      let mut sink = verbose_sink("");
      let started = std::time::Instant::now();
      for _ in 0..H {
        Emitter::<MiniLexer<'_>, TestErr>::skipped(&mut sink, span(0, 1), 1).expect("collects");
      }
      let elapsed = started.elapsed();
      events = sink.events().len();
      elapsed
    })
    .min()
    .expect("five runs");
  std::eprintln!(
    "#305 hole wrap: H = {H}, {events} events, best of 5 = {:.3} ms",
    best.as_secs_f64() * 1e3
  );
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

/// **Why the ceiling is not a ceiling on the sink's own recorded depth.**
///
/// Materialization *hoists* every retro-wrap to its target, and same-target wraps open
/// newest-first, so `n` wraps of one anchor nest `n` deep in the tree while the recorded
/// open-node depth never leaves `1`. That is not an exotic shape: it is exactly what
/// `Pratt::with_cst_kinds` emits for an `n`-operator expression, which mints one anchor per
/// expression and spends it once per fold.
///
/// So a ceiling charged at `Sink::depth` would have bounded nothing on this crate's own
/// blessed Pratt path. The ceiling is charged where the frames actually are — `replay`'s
/// builder stack — and this cell is the reason.
#[test]
fn same_target_wraps_nest_in_the_tree_while_the_recorded_depth_never_leaves_one() {
  const WRAPS: usize = 8;

  let mut sink = verbose_sink("a");
  let mark = sink.cst_mark();
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  for _ in 0..WRAPS {
    sink.cst_start_at(mark, K_WRAP);
    CstEmitter::<MiniLexer<'_>, TestErr>::cst_finish(&mut sink, K_WRAP);
    assert!(
      sink.depth() <= 1,
      "the recorded depth is emission-order: every wrap opens and closes at the same level"
    );
  }
  assert_eq!(sink.depth(), 0, "the stream is balanced");

  let (green, _emitter) = sink.finish(K_ROOT);
  let green = green.expect("eight wraps is nowhere near the ceiling");
  assert_eq!(
    green_depth(&green),
    WRAPS + 1,
    "the tree is one frame per wrap plus the root — depth the recorded counter never saw"
  );
}

/// And the ceiling catches that shape: `MAX_TREE_DEPTH` wraps of ONE anchor is one level past
/// the ceiling once the root is counted, refused, while the recorded depth stayed at `1`
/// throughout.
#[test]
fn the_ceiling_catches_the_retro_wrap_shape_the_recorded_depth_cannot_see() {
  let mut sink = verbose_sink("a");
  let mark = sink.cst_mark();
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  for _ in 0..crate::cst::MAX_TREE_DEPTH {
    sink.cst_start_at(mark, K_WRAP);
    CstEmitter::<MiniLexer<'_>, TestErr>::cst_finish(&mut sink, K_WRAP);
  }
  assert_eq!(
    sink.recount_depth(),
    0,
    "the whole stream nets to zero and never exceeded one open node"
  );

  let (green, _emitter) = sink.finish(K_ROOT);
  assert_eq!(
    green.expect_err("root + one frame per wrap is one past the ceiling"),
    FinishError::TooDeep {
      depth: crate::cst::MAX_TREE_DEPTH as u64,
    }
  );
}

type FatalSink<'inp> = Sink<'inp, MiniLexer<'inp>, Fatal>;

fn sink_with_open_nodes(src: &str, depth: usize) -> VerboseSink<'_> {
  let mut sink = verbose_sink(src);
  for _ in 0..depth {
    sink.cst_start(K_NODE);
  }
  sink
}

// ── Cells that drive an input ──────────────────────────────────────────────────

type Over<'inp, M> = ParserContext<'inp, MiniLexer<'inp>, TestErr, M>;
type Ir<'inp, M> = Input<'inp, Over<'inp, M>>;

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

/// Counts the tokens it is told, under marks that count themselves.
#[derive(Debug, Default)]
struct CountingEmitter {
  committed: usize,
  marks: MarkCount,
}

impl<'inp> Emitter<'inp, MiniLexer<'inp>, TestErr> for CountingEmitter {
  type Mark = CountedMark<usize>;

  fn mark(&mut self) -> CountedMark<usize> {
    self.marks.mark(self.committed)
  }

  fn rewind(&mut self, _: &usize, mark: CountedMark<usize>) {
    self.committed = mark.spend();
  }

  fn error(&mut self, _: SimpleSpan, _: TestErr) -> Answer<TestErr> {
    Ok(())
  }

  fn lexer_error(&mut self, _: SimpleSpan, _: MiniErr) -> Answer<TestErr> {
    Ok(())
  }

  fn problem<P: Problem<'inp, MiniLexer<'inp>>>(&mut self, _: SimpleSpan, _: P) -> Answer<TestErr>
  where
    TestErr: From<P>,
  {
    Ok(())
  }

  fn token(&mut self, _: u8, _: &usize, _: &usize) {
    self.committed += 1;
  }
}

#[derive(Debug, Default)]
struct JournalingEmitter {
  journal: Vec<JEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JEntry {
  Token,
  Diag,
}

impl<'inp> Emitter<'inp, MiniLexer<'inp>, TestErr> for JournalingEmitter {
  type Mark = usize;

  fn mark(&mut self) -> usize {
    self.journal.len()
  }

  fn rewind(&mut self, _: &usize, mark: usize) {
    self.journal.truncate(mark.min(self.journal.len()));
  }

  fn error(&mut self, _: SimpleSpan, _: TestErr) -> Answer<TestErr> {
    self.journal.push(JEntry::Diag);
    Ok(())
  }

  fn lexer_error(&mut self, _: SimpleSpan, _: MiniErr) -> Answer<TestErr> {
    self.journal.push(JEntry::Diag);
    Ok(())
  }

  fn token(&mut self, _: u8, _: &usize, _: &usize) {
    self.journal.push(JEntry::Token);
  }
}

fn tokens_of<'inp, M>(sink: &Sink<'inp, MiniLexer<'inp>, M>) -> usize
where
  M: Emitter<'inp, MiniLexer<'inp>, TestErr>,
{
  sink
    .events()
    .iter()
    .filter(|event| matches!(event, Event::Token { .. }))
    .count()
}

#[test]
fn every_way_to_go_back_over_a_sink() {
  for (way, kept) in WAYS {
    let sink = after(
      way,
      sink_over("!a!b!c!d", CountingEmitter::default(), profile()),
    );
    let tokens = tokens_of(&sink);
    assert_eq!(tokens, 1 + kept, "{way}: the sink's log");
    assert_eq!(sink.inner_ref().committed, 1 + kept, "{way}: the inner");
    assert_eq!(sink.inner_ref().marks.live(), 0, "{way}: a mark is left");
  }
}

#[test]
fn auto_emission_settle_fatal_emits_no_token_event() {
  let mut inp = Ir::<Sink<'_, MiniLexer<'_>, Fatal>>::new("!a", sink_over("!a", Fatal, profile()));

  let res = inp.next();
  assert!(res.is_err(), "the fatal emitter rejects the lexer error");

  let events = inp.emitter().events();
  assert!(
    events.iter().all(|ev| !matches!(ev, Event::Token { .. })),
    "a rejected error item settles a position, never a token event: {events:?}"
  );
}

/// The parenthesis pair for the recovery-skip scenario below.
fn counting_pairs(kind: &u8) -> Balance<u8> {
  match *kind {
    b'(' => Balance::Open(b'('),
    b')' => Balance::Close(b'('),
    _ => Balance::Neutral,
  }
}

#[test]
fn commit_token_forwards_to_the_inner_emitter_recovery_skips_included() {
  let sink = sink_over("a(b)c;d", CountingEmitter::default(), profile());
  let mut inp = Ir::<Sink<'_, MiniLexer<'_>, CountingEmitter>>::new("a(b)c;d", sink);

  inp.next().expect("collects").expect("a token");

  let hole = inp
    .sync_balanced(counting_pairs, |t| t.data().0 == b';')
    .expect("collects")
    .expect("the depth-0 `;` is a sync point");
  assert_eq!(
    hole.skipped(),
    4,
    "`(`, `b`, `)`, `c` all fall inside the hole"
  );

  inp.next().expect("collects").expect("the `;` sync point");
  inp.next().expect("collects").expect("the trailing `d`");

  let recorded = tokens_of(inp.emitter());
  assert_eq!(
    recorded, 7,
    "a, (, b, ), c, ;, d: seven committed tokens on the sink's own event stream"
  );
  assert_eq!(
    inp.emitter().inner_ref().committed,
    recorded,
    "the inner's count must match the sink's own, recovery-skipped tokens included"
  );
}

#[test]
fn decline_rewinds_inner_to_checkpoint_reading_no_diag() {
  let mut inp = Ir::<Sink<'_, MiniLexer<'_>, JournalingEmitter>>::new(
    "abc",
    sink_over("abc", JournalingEmitter::default(), profile()),
  );

  inp.next().expect("collects").expect("a token");
  inp.next().expect("collects").expect("b token");

  let declined: Option<()> = inp.attempt(|inp2| {
    inp2.next().expect("collects").expect("c token");
    None
  });
  assert!(
    declined.is_none(),
    "the closure returned None: the attempt declines"
  );

  let recorded = tokens_of(inp.emitter());
  assert_eq!(recorded, 2, "a, b survive on the sink's own event stream");
  assert_eq!(
    inp.emitter().inner_ref().journal,
    std::vec![JEntry::Token, JEntry::Token],
    "the inner must be rewound to its checkpoint reading (a, b survive), not past them"
  );
  assert_eq!(
    inp.emitter().inner_ref().journal.len(),
    recorded,
    "the inner's surviving forwards must agree with the sink's own token-event count"
  );
}

type FloorInput<'inp> = Ir<'inp, VerboseSink<'inp>>;

#[test]
fn stacked_savepoints_leave_the_floor_of_what_stands() {
  type Script = fn(&mut FloorInput<'static>);
  let cases: &[(&str, bool, Script)] = &[
    ("rollback_to, then commit", true, |inp| {
      let mut txn = inp.begin_stacked();
      let first = txn.savepoint();
      let _second = txn.savepoint();
      let _third = txn.savepoint();
      txn.rollback_to(first);
      txn.commit();
    }),
    ("release, then commit", true, |inp| {
      let mut txn = inp.begin_stacked();
      let first = txn.savepoint();
      let _second = txn.savepoint();
      txn.release(first);
      txn.commit();
    }),
    ("rollback", false, |inp| {
      let mut txn = inp.begin_stacked();
      let _first = txn.savepoint();
      let _second = txn.savepoint();
      txn.rollback();
    }),
    ("dropped", false, |inp| {
      let mut txn = inp.begin_stacked();
      let _first = txn.savepoint();
      let _second = txn.savepoint();
    }),
    (
      "a raw restore below the savepoints, then dropped",
      false,
      |inp| {
        let mut txn = inp.begin_stacked();
        let raw = txn.save();
        let _first = txn.savepoint();
        let _second = txn.savepoint();
        txn.restore(raw);
      },
    ),
    (
      "a session point between the savepoints, then dropped",
      false,
      |inp| {
        let mut txn = inp.begin_stacked();
        let _first = txn.savepoint();
        let _point = txn.begin_point();
        let _second = txn.savepoint();
      },
    ),
  ];
  for depth in 1..=3usize {
    for (name, stands, script) in cases {
      let mut inp = FloorInput::<'static>::new("abcdef", sink_with_open_nodes("abcdef", depth));
      script(&mut inp);
      assert_eq!(inp.points(), 0, "{name}");
      close_open_nodes(inp.emitter_mut(), depth);
      let want = if *stands { depth as u64 } else { 0 };
      assert_eq!(inp.emitter().floor(), want, "{name}, depth {depth}");
      assert_eq!(inp.emitter().depth(), 0, "{name}, depth {depth}");
    }
  }
}

#[test]
fn a_borrowed_inner_composes_like_an_owned_one() {
  let mut verbose = Verbose::<TestErr>::new();
  {
    let mut inp = Ir::<Sink<'_, MiniLexer<'_>, &mut Verbose<TestErr>>>::new(
      "abcdef",
      sink_over("abcdef", &mut verbose, profile()),
    );
    let committed: Option<()> = inp.attempt(|inp| inp.next().ok().flatten().map(|_| ()));
    assert!(committed.is_some());
    let declined: Option<()> = inp.attempt(|inp| {
      let _ = inp.next();
      None
    });
    assert!(declined.is_none());
    assert_eq!(inp.emitter().events().len(), 1, "one attempt was kept");
  }
  assert_eq!(
    verbose.errors().count(),
    0,
    "the borrowed inner is still the one the sink forwarded to"
  );
}

/// Writes down the tokens that it is told, with their offsets.
#[derive(Debug, Default)]
struct Told(Vec<(u8, usize, usize)>);

impl<'inp> Emitter<'inp, MiniLexer<'inp>, TestErr> for Told {
  type Mark = usize;

  fn mark(&mut self) -> usize {
    self.0.len()
  }

  fn rewind(&mut self, _: &usize, mark: usize) {
    self.0.truncate(mark);
  }

  fn error(&mut self, _: SimpleSpan, _: TestErr) -> Answer<TestErr> {
    Ok(())
  }

  fn lexer_error(&mut self, _: SimpleSpan, _: MiniErr) -> Answer<TestErr> {
    Ok(())
  }

  fn token(&mut self, kind: u8, start: &usize, end: &usize) {
    self.0.push((kind, *start, *end));
  }
}

/// The inner emitter is told each token with the offsets that it was read at.
#[test]
fn the_inner_emitter_is_told_the_offsets_of_each_token() {
  let mut inp =
    Ir::<Sink<'_, MiniLexer<'_>, Told>>::new("a!bc", sink_over("a!bc", Told::default(), profile()));
  while inp.next().expect("collects").is_some() {}

  assert_eq!(
    inp.emitter().inner_ref().0,
    std::vec![(b'a', 0, 1), (b'b', 2, 3), (b'c', 3, 4)]
  );
}

// ── A mark that an older rewind has cut away ───────────────────────────────────

type ToldSink<'inp> = Sink<'inp, MiniLexer<'inp>, Told>;
type ToldMark = SinkMark<usize>;

fn told_sink(src: &str) -> ToldSink<'_> {
  sink_over(src, Told::default(), profile())
}

fn mark(sink: &mut ToldSink<'_>) -> ToldMark {
  Emitter::<MiniLexer<'_>, TestErr>::mark(sink)
}

fn back(sink: &mut ToldSink<'_>, to: ToldMark) {
  Emitter::<MiniLexer<'_>, TestErr>::rewind(sink, &0, to);
}

/// What going back to an older mark leaves of a younger one. It names one event more than are left.
fn dead_mark(sink: &mut ToldSink<'_>) -> ToldMark {
  let older = mark(sink);
  sink.record_token(&MiniTok(b'z'), &span(0, 1));
  let younger = mark(sink);
  back(sink, older);
  younger
}

fn caught<T>(run: impl FnOnce() -> T) -> std::boxed::Box<dyn core::any::Any + Send> {
  match std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)) {
    Ok(_) => panic!("it has to panic"),
    Err(payload) => payload,
  }
}

/// In every build, and also if the log has grown to the length that the mark names.
#[test]
#[should_panic(expected = "rewind to a dead mark")]
fn a_dead_mark_is_refused() {
  let mut sink = told_sink("ab");
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  let dead = dead_mark(&mut sink);
  sink.record_token(&MiniTok(b'b'), &span(1, 2));
  assert_eq!(sink.events().len(), 2);
  back(&mut sink, dead);
}

/// Who catches that panic has the sink as it was: the log, its links and its floor, the marks, and
/// the inner emitter, which is not told to go back alone.
#[test]
fn a_refused_mark_changes_nothing() {
  let mut sink = told_sink("ab");
  let place = CstEmitter::<MiniLexer<'_>, TestErr>::cst_mark(&mut sink);
  let dead = dead_mark(&mut sink);
  sink.record_token(&MiniTok(b'a'), &span(0, 1));
  let live = mark(&mut sink);
  sink.record_token(&MiniTok(b'b'), &span(1, 2));
  CstEmitter::<MiniLexer<'_>, TestErr>::cst_start_at(&mut sink, place, K_NODE);
  CstEmitter::<MiniLexer<'_>, TestErr>::cst_finish(&mut sink, K_NODE);

  let seen = |sink: &ToldSink<'_>| {
    let events = std::format!("{:?}", sink.events());
    let link = sink.forward_parent_at(0);
    let inner = sink.inner_ref().0.clone();
    (
      events,
      link,
      sink.floor(),
      sink.diag_tail(),
      sink.depth(),
      inner,
    )
  };
  let before = seen(&sink);
  assert!(
    before.1.is_some() && before.2 == 2,
    "there is something to lose"
  );
  let payload = caught(|| back(&mut sink, dead));
  let why = payload
    .downcast_ref::<std::string::String>()
    .expect("a text");
  assert!(why.contains("rewind to a dead mark"), "{why}");
  assert_eq!(seen(&sink), before);

  // Marks and rewinds go on from there.
  let another = CstEmitter::<MiniLexer<'_>, TestErr>::cst_mark(&mut sink);
  CstEmitter::<MiniLexer<'_>, TestErr>::cst_start_at(&mut sink, another, K_LIST);
  back(&mut sink, live);
  assert_eq!((sink.events().len(), sink.floor()), (2, 0));
  assert_eq!(sink.inner_ref().0, [(b'a', 0, 1)]);
  sink.record_token(&MiniTok(b'b'), &span(1, 2));
  let (green, _) = sink.finish(K_ROOT);
  assert_eq!(shape(&green.expect("a tree")), "Root[Tok\"a\" Tok\"b\"]");
}

/// While a panic is on its way a second one would end the program, so nothing is said then. The sink
/// remembers it: there is no tree of a branch that should have been gone, through neither door, also
/// if a good mark is gone back to later.
#[test]
fn a_mark_that_is_refused_during_a_panic_leaves_no_tree() {
  struct Back<'a, 'inp>(&'a mut ToldSink<'inp>, Vec<ToldMark>);

  impl Drop for Back<'_, '_> {
    fn drop(&mut self) {
      for to in self.1.drain(..) {
        back(self.0, to);
      }
    }
  }

  let broken = |also_a_good_one: bool| {
    let mut sink = told_sink("ab");
    let start = mark(&mut sink);
    sink.record_token(&MiniTok(b'a'), &span(0, 1));
    let dead = dead_mark(&mut sink);
    sink.record_token(&MiniTok(b'b'), &span(1, 2));
    let mut marks = std::vec![dead];
    marks.extend(also_a_good_one.then_some(start));
    let payload = caught(|| {
      let _guard = Back(&mut sink, marks);
      panic!("the first failure");
    });
    assert_eq!(payload.downcast_ref(), Some(&"the first failure"));
    sink
  };
  let sink = broken(false);
  assert_eq!(sink.events().len(), 2);
  assert_eq!(sink.inner_ref().0, [(b'a', 0, 1), (b'b', 1, 2)]);

  let refused = FinishError::UnpairedSettle { mark: 2, len: 2 };
  for good in [false, true] {
    assert_eq!(broken(good).finish(K_ROOT).0, Err(refused));
    assert_eq!(broken(good).finish_partial(K_ROOT).0, Err(refused));
  }
}

// ── What a tree costs ──────────────────────────────────────────────────────────

/// One event is 32 bytes. The log is the largest thing that a tree is made from, so an event that
/// grows is felt in every one, and nothing else would notice.
#[test]
fn an_event_is_thirty_two_bytes() {
  assert_eq!(core::mem::size_of::<Event<SimpleSpan, u8>>(), 32);
  assert_eq!(core::mem::size_of::<Event<SimpleSpan, u16>>(), 32);
}

/// The steps of making a tree, and the tree.
fn steps_of(sink: VerboseSink<'_>) -> (u64, GreenNode) {
  use crate::cst::sink::finish::w;

  w::reset();
  let (green, _) = sink.finish(K_ROOT);
  (w::read(), green.expect("a tree"))
}

/// A text of errors and tokens in turn takes one step an event, and what the gaps cost: their spans
/// are put in order and merged once, and each gap looks into them from where the last one stopped.
/// To look from the beginning each time would be quadratic.
#[test]
fn a_tree_takes_a_step_for_each_event_and_each_gap() {
  for n in [100_u64, 400, 1600] {
    let src = "!a".repeat(n as usize);
    let mut sink = verbose_sink(&src);
    for i in 0..n as usize {
      let lo = 2 * i;
      Emitter::<MiniLexer<'_>, TestErr>::lexer_error(&mut sink, span(lo, lo + 1), MiniErr)
        .expect("verbose collects");
      sink.record_token(&MiniTok(b'a'), &span(lo + 1, lo + 2));
    }
    let (steps, green) = steps_of(sink);
    assert_eq!(text(green), src);

    let (events, gaps) = (2 * n, n);
    let sorted = n * u64::from(n.next_power_of_two().trailing_zeros());
    let merged = n;
    let looked = 2 * gaps - 1;
    assert_eq!(
      steps,
      events + sorted + merged + gaps + looked,
      "{n} errors"
    );
  }
}

/// Nodes from a mark on: one step for each event, one for each link that such a node writes, and at
/// most two to find what comes behind a token.
#[test]
fn a_tree_takes_a_step_for_each_node_from_a_mark_on() {
  let nodes = 64_u64;
  let src = "a".repeat(nodes as usize);
  let mut sink = verbose_sink(&src);
  for i in 0..nodes as usize {
    let place = CstEmitter::<MiniLexer<'_>, TestErr>::cst_mark(&mut sink);
    sink.record_token(&MiniTok(b'a'), &span(i, i + 1));
    CstEmitter::<MiniLexer<'_>, TestErr>::cst_start_at(&mut sink, place, K_WRAP);
    CstEmitter::<MiniLexer<'_>, TestErr>::cst_finish(&mut sink, K_WRAP);
  }
  let (steps, green) = steps_of(sink);
  assert_eq!(text(green), src);
  let (events, links, looked) = (4 * nodes, nodes, 2 * (nodes - 1) + 1);
  assert_eq!(steps, events + links + looked);
}

/// A sink holds the events of one parse. A second one over another text would give a tree with the nodes
/// of the first and the words of the second, so it is refused where it begins. One that goes on, over a
/// text that begins with what was read, is the same parse.
#[test]
fn a_parse_of_another_text_does_not_begin_with_a_sink_that_was_used() {
  type In<'a> = Input<'a, Over<'a, VerboseSink<'a>>>;
  fn after<'a>(first: &'a str, tokens: usize, second: &'a str) -> std::thread::Result<In<'a>> {
    let mut inp = In::new(first, Sink::new(Verbose::new(), profile()));
    for _ in 0..tokens {
      assert!(inp.next().expect("no stop").is_some());
    }
    let sink = inp.into_emitter();
    std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| In::new(second, sink)))
  }

  for (first, tokens, second) in [
    ("ab", 2, "xb"),
    ("ab", 2, "a"),
    ("a!", 1, "x!"),
    ("!a", 1, ""),
  ] {
    let why = after(first, tokens, second).expect_err("it is another text");
    let why = why.downcast::<&str>().expect("a message");
    assert!(why.contains("each parse has a sink of its own"), "{why}");
  }
  // What was read is there, or nothing was.
  for (first, tokens, second) in [("ab", 1, "axyz"), ("ab", 2, "ab"), ("ab", 0, "xy")] {
    assert!(after(first, tokens, second).is_ok(), "{first} {second}");
  }
}

/// A parser may refuse a text as the lexer does: no token has to cover it then.
#[cfg(feature = "std")]
#[test]
fn what_a_parser_refuses_as_the_lexer_does_needs_no_token() {
  type In<'a> = Input<'a, Over<'a, VerboseSink<'a>>>;
  let mut inp = In::new("ab", Sink::new(Verbose::new(), profile()));
  assert!(inp.next().expect("no stop").is_some());
  assert_eq!(inp.lexer_error(span(0, 1), MiniErr), Ok(()));
  assert_eq!(inp.lexer_error(span(1, 2), MiniErr), Ok(()));
  let (green, told) = inp.into_emitter().finish(K_ROOT);
  assert_eq!(text(green.expect("a tree")), "ab");
  assert_eq!(told.errors().count(), 2);
}
