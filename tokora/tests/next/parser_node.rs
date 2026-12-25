#![cfg(all(feature = "rowan_0_17", feature = "std", feature = "combinators"))]

//! The `node()` combinator contract over a real recording sink, driven through the public
//! lossless parse entry (`parse_lossless`, which mints the sink from the source it parses):
//!
//! - a decline leaves **no node** (not even an empty one);
//! - an error-path unwind leaves **no dangling start** — materialization stays balanced;
//! - nested nodes nest LIFO;
//! - the backtrack-equivalence seed: a decline-then-retry drive materializes the exact
//!   green tree of the straight drive;
//! - the pratt driver's `with_cst_kinds` hook: `1+2*3` materializes as properly nested
//!   binary-expression nodes, folds untouched.
//!
//! Moved from `tests/parser_node.rs`.

use core::{fmt, marker::PhantomData};

use tokora::{
  SimpleSpan, Token,
  error::UnexpectedToken,
  next::{
    Aside, Failure, Fatal, FatalContext, Halt, Input, Lexer, Limits, PResult, ParseAttempt,
    ParseInput, ParserContext, Scan, TryParseInput,
    combinator::{node, node_at, node_opt},
    cst::{CstProfile, FinishError, LosslessContext, parse_lossless},
    emitter::Verbose,
    pratt::{PrattFoldOp, PrattInfix, PrattLHS, PrattRHS, Precedenced, pratt},
  },
};

// ── A tiny real lexer: one byte per token ──────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Tok(u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LexErr;

impl Token<'_> for Tok {
  type Kind = u8;
  type Error = LexErr;

  const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;

  // honest: byte-per-token, never skips a byte
  const SURFACES_TRIVIA: bool = true;

  fn kind(&self) -> u8 {
    self.0
  }

  fn is_trivia(&self) -> bool {
    self.0 == b' '
  }
}

struct ByteLexer<'inp>(PhantomData<&'inp str>);

impl<'inp> Lexer<'inp> for ByteLexer<'inp> {
  type Offset = usize;
  type Source = str;
  type Token = Tok;
  type State = ();
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    src: &'inp str,
    at: usize,
    _: &mut (),
    out: &mut Aside<Tok, LexErr>,
    _: &mut (),
  ) -> Scan<u8, usize> {
    let Some(&byte) = src.as_bytes().get(at) else {
      return Scan::End { at };
    };
    if byte == b'!' {
      out.error(LexErr, at, at + 1)
    } else {
      Scan::Token {
        kind: byte,
        start: at,
        end: at + 1,
      }
    }
  }

  fn token(kind: u8, _: &'inp str) -> Tok {
    Tok(kind)
  }
}

// ── Error plumbing ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
enum TestErr {
  Lex,
  Unexpected,
  Boom,
  /// A stop of the parse, which is no error of the grammar any more.
  Halted(Halt),
}

impl From<Halt> for TestErr {
  fn from(halt: Halt) -> Self {
    Self::Halted(halt)
  }
}

impl fmt::Display for TestErr {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "{self:?}")
  }
}

impl From<LexErr> for TestErr {
  fn from(_: LexErr) -> Self {
    Self::Lex
  }
}

impl<'a, T, Kind: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, Kind, S, Lang>> for TestErr {
  fn from(_: UnexpectedToken<'a, T, Kind, S, Lang>) -> Self {
    Self::Unexpected
  }
}

// The two end-of-input members of `FromTokenErrors` as one `Set`-generic impl, plus the
// delimiter half. This fixture's grammar delimits nothing, but an error type absorbs the
// whole token-level set or it is not an error type.
impl<O, Lang: ?Sized, Set: Clone + 'static> From<tokora::error::UnexpectedEot<O, Lang, Set>>
  for TestErr
{
  fn from(_: tokora::error::UnexpectedEot<O, Lang, Set>) -> Self {
    Self::Unexpected
  }
}

// The typed pratt driver's stalled-report exits, one per report channel.
impl<O, Lang: ?Sized, Set: Clone + 'static> From<tokora::error::UnexpectedEoLhs<O, Lang, Set>>
  for TestErr
{
  fn from(_: tokora::error::UnexpectedEoLhs<O, Lang, Set>) -> Self {
    Self::Unexpected
  }
}

impl<O, Lang: ?Sized, Set: Clone + 'static> From<tokora::error::UnexpectedEoRhs<O, Lang, Set>>
  for TestErr
{
  fn from(_: tokora::error::UnexpectedEoRhs<O, Lang, Set>) -> Self {
    Self::Unexpected
  }
}

impl<O, Lang: ?Sized> From<tokora::error::RecursionLimitReached<O, Lang>> for TestErr {
  fn from(_: tokora::error::RecursionLimitReached<O, Lang>) -> Self {
    Self::Unexpected
  }
}

impl<O, Lang: ?Sized> From<tokora::error::NonAssociativeChain<O, Lang>> for TestErr {
  fn from(_: tokora::error::NonAssociativeChain<O, Lang>) -> Self {
    Self::Unexpected
  }
}

// ── Dialect fixture: the unified kind space, the mapper, the tree reader ────────

const K_ROOT: u16 = 1;
const K_NODE: u16 = 2;
const K_INNER: u16 = 3;
const K_LIST: u16 = 4;
const K_WRAP: u16 = 5;
const K_BIN: u16 = 6;
const K_ERR: u16 = 90;
const K_GAP: u16 = 91;

/// Token images: `100 + byte`, so every token kind is distinct and node kinds cannot
/// collide with them.
fn map_tok(kind: u8, _: &str) -> u16 {
  100 + kind as u16
}

type Ctx<'inp> = LosslessContext<'inp, ByteLexer<'inp>, TestErr, Verbose<TestErr>>;
type Ir<'inp> = Input<'inp, Ctx<'inp>>;
/// What a parser of this file fails with.
type Failed = Failure<TestErr>;

/// The fixture's kind space: the structural kinds above plus the `100 + byte` token images.
fn in_kind_space(kind: u16) -> bool {
  matches!(kind, K_ROOT..=K_BIN | K_ERR | K_GAP) || kind >= 100
}

fn profile() -> CstProfile<u8> {
  CstProfile::new(
    map_tok,
    tokora::next::cst::KindValidator::new(in_kind_space),
    K_ERR,
    K_GAP,
  )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum RawLang {}

impl tokora::rowan::Language for RawLang {
  type Kind = u16;

  fn kind_from_raw(raw: tokora::rowan::SyntaxKind) -> u16 {
    raw.0
  }

  fn kind_to_raw(kind: u16) -> tokora::rowan::SyntaxKind {
    tokora::rowan::SyntaxKind(kind)
  }
}

fn tree(green: tokora::rowan::GreenNode) -> tokora::rowan::SyntaxNode<RawLang> {
  tokora::rowan::SyntaxNode::new_root(green)
}

/// Runs `parser` over `src` through the lossless driver, then materializes.
fn run<'inp, O>(
  src: &'inp str,
  parser: impl FnMut(&mut Ir<'inp>) -> Result<O, Failed>,
) -> (
  Result<O, TestErr>,
  Result<tokora::rowan::GreenNode, FinishError>,
) {
  let (cst, res) =
    parse_lossless::<Ctx<'inp>, _, _>(src, (), Verbose::new(), profile(), Limits::DEFAULT, parser);
  let (green, _emitter) = cst.finish(K_ROOT);
  (res.map_err(Failure::into_error), green)
}

// ── Little parsers ──────────────────────────────────────────────────────────────

/// Consumes exactly one token.
fn take_one<'inp>(inp: &mut Ir<'inp>) -> PResult<'inp, (), Ctx<'inp>> {
  match inp.next()? {
    Some(_) => Ok(()),
    None => Err(TestErr::Boom.into()),
  }
}

/// Consumes exactly two tokens.
fn take_two<'inp>(inp: &mut Ir<'inp>) -> PResult<'inp, (), Ctx<'inp>> {
  take_one(inp)?;
  take_one(inp)
}

/// Declines unless the next token is `x`; consumes it when it is.
fn try_x<'inp>(inp: &mut Ir<'inp>) -> PResult<'inp, ParseAttempt<()>, Ctx<'inp>> {
  Ok(match inp.try_expect(|t| t.data().0 == b'x')? {
    Some(_) => ParseAttempt::Accept(()),
    None => ParseAttempt::Decline,
  })
}

/// Consumes one token, then fails.
fn boom_after_one<'inp>(inp: &mut Ir<'inp>) -> PResult<'inp, (), Ctx<'inp>> {
  take_one(inp)?;
  Err(TestErr::Boom.into())
}

// ═══════════════════════════════════════════════════════════════════════════════
// node()
// ═══════════════════════════════════════════════════════════════════════════════

/// The basic bracket: everything the sub-parse committed becomes the node's children,
/// and the round-trip law holds.
#[test]
fn node_wraps_the_committed_region() {
  let (res, green) = run("ab", |inp| node(K_NODE, take_two).parse_input(inp));
  assert_eq!(res, Ok(()));
  let green = green.expect("balanced by construction");
  let root = tree(green);
  assert_eq!(root.text().to_string(), "ab");
  let node = root.first_child().expect("Root[Node]");
  assert_eq!(node.kind(), K_NODE);
  assert_eq!(node.text().to_string(), "ab");
  assert_eq!(node.children_with_tokens().count(), 2, "both tokens inside");
}

/// A decline records no node — not an empty one, none at all — and consumes nothing:
/// the following parser sees the token and the tree holds it loose.
#[test]
fn node_decline_leaves_no_node() {
  let (res, green) = run("a", |inp| {
    let attempt = node(K_NODE, try_x).try_parse_input(inp)?;
    assert!(
      matches!(attempt, ParseAttempt::Decline),
      "the sub-parser declines on `a`"
    );
    take_one(inp)
  });
  assert_eq!(res, Ok(()));
  let root = tree(green.expect("nothing dangles"));
  assert_eq!(root.text().to_string(), "a");
  assert_eq!(root.children().count(), 0, "no node was recorded");
  assert_eq!(
    root.children_with_tokens().count(),
    1,
    "the declined token was consumed by the follower, loose in the root"
  );
}

/// A panic takes a node back whole: the input stands where the node began, and what is parsed then has
/// its tokens once in the tree, and no node.
#[test]
fn a_node_whose_parser_panics_was_never_begun() {
  fn dies<'inp>(inp: &mut Ir<'inp>) -> PResult<'inp, (), Ctx<'inp>> {
    take_one(inp)?;
    std::panic::resume_unwind(Box::new("the grammar's own mistake"))
  }
  fn maybe_dies<'inp>(inp: &mut Ir<'inp>) -> PResult<'inp, ParseAttempt<()>, Ctx<'inp>> {
    dies(inp).map(ParseAttempt::Accept)
  }
  type Form = for<'a, 'inp> fn(&'a mut Ir<'inp>) -> PResult<'inp, (), Ctx<'inp>>;
  let forms: [Form; 5] = [
    |inp| node(K_NODE, dies).parse_input(inp),
    |inp| node(K_NODE, maybe_dies).try_parse_input(inp).map(drop),
    |inp| node_opt(K_NODE, maybe_dies).parse_input(inp).map(drop),
    |inp| {
      let mark = inp.cst_mark();
      node_at(mark, K_NODE, dies).parse_input(inp)
    },
    |inp| {
      let mark = inp.cst_mark();
      node_at(mark, K_NODE, maybe_dies)
        .try_parse_input(inp)
        .map(drop)
    },
  ];
  for (i, form) in forms.into_iter().enumerate() {
    let (res, green) = run("abc", |inp| {
      take_one(inp)?;
      let went = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| form(inp)));
      assert!(went.is_err(), "form {i}");
      assert_eq!(inp.offset(), 1, "form {i}");
      node(K_INNER, take_two).parse_input(inp)
    });
    assert_eq!(res, Ok(()), "form {i}");
    let root = tree(green.expect("each node is ended"));
    assert_eq!(root.text().to_string(), "abc", "form {i}");
    let nodes: Vec<_> = root.descendants().map(|node| node.kind()).collect();
    assert_eq!(nodes, [K_ROOT, K_INNER], "form {i}");
  }
}

/// An error-path unwind leaves no dangling start: the buffer stays balanced. `finish`'s
/// balance check precedes its gap-coverage check, so a dangling start would surface as
/// `UnclosedNodes`; instead the only complaint is the unconsumed `b` — `UncoveredGap`. That
/// ordering *is* the no-dangling-start proof. The committed prefix plus the tiled tail then
/// round-trip through the tooling door (`finish_partial`), with no node recorded.
#[test]
fn node_error_unwind_leaves_no_dangling_start() {
  let (res, green) = run("ab", |inp| node(K_NODE, boom_after_one).parse_input(inp));
  assert_eq!(res, Err(TestErr::Boom));
  assert_eq!(
    green.expect_err("balanced buffer: not UnclosedNodes, only the unconsumed `b`"),
    FinishError::UncoveredGap { start: 1, end: 2 }
  );

  // The aborted parse's tree: `finish_partial` tiles the unconsumed `b`, closing nothing
  // (the buffer was already balanced), so the round trip holds with no node.
  let (cst, res) = parse_lossless::<Ctx<'_>, _, _>(
    "ab",
    (),
    Verbose::new(),
    profile(),
    Limits::DEFAULT,
    |inp: &mut Ir<'static>| node(K_NODE, boom_after_one).parse_input(inp),
  );
  assert_eq!(res.map_err(Failure::into_error), Err(TestErr::Boom));
  let (green, _emitter) = cst.finish_partial(K_ROOT);
  let root = tree(green.expect("finish_partial tiles the tail"));
  assert_eq!(
    root.text().to_string(),
    "ab",
    "committed `a` + gap-tiled `b`"
  );
  assert_eq!(root.children().count(), 0, "no node survives the unwind");
}

/// Nested nodes nest last-in-first-out: the inner wrap closes inside the outer one.
#[test]
fn nested_nodes_nest_lifo() {
  let (res, green) = run("abc", |inp| {
    node(K_NODE, |inp: &mut Ir<'static>| {
      take_one(inp)?;
      node(K_INNER, take_one).parse_input(inp)?;
      take_one(inp)
    })
    .parse_input(inp)
  });
  assert_eq!(res, Ok(()));
  let root = tree(green.expect("balanced"));
  assert_eq!(root.text().to_string(), "abc");
  let outer = root.first_child().expect("Root[Node]");
  assert_eq!(outer.kind(), K_NODE);
  assert_eq!(outer.text().to_string(), "abc");
  let inner = outer.first_child().expect("Node[.., Inner, ..]");
  assert_eq!(inner.kind(), K_INNER);
  assert_eq!(inner.text().to_string(), "b");
}

/// The backtrack-equivalence seed: an attempt that consumed, wrapped, and declined leaves
/// the retry timeline byte-identical to the straight drive's — compared as materialized
/// green trees (buffer nonces are route-dependent by design).
#[test]
fn backtrack_equivalence_seed_declined_wrap_vs_straight() {
  fn straight<'inp>(inp: &mut Ir<'inp>) -> PResult<'inp, (), Ctx<'inp>> {
    node(K_NODE, take_two).parse_input(inp)
  }

  let (res, green_straight) = run("ab", straight);
  assert_eq!(res, Ok(()));

  let (res, green_backtracked) = run("ab", |inp| {
    let declined: Option<()> = inp.attempt(|inp| {
      // The abandoned branch consumes and wraps a different shape...
      node(K_LIST, take_one).parse_input(inp).ok()?;
      // ...then declines: the wrap, its tokens, and its tombstone all rewind.
      None
    });
    assert!(declined.is_none());
    straight(inp)
  });
  assert_eq!(res, Ok(()));

  assert_eq!(
    green_straight.expect("straight"),
    green_backtracked.expect("backtracked"),
    "same final timeline, byte-identical green trees"
  );
}

// ═══════════════════════════════════════════════════════════════════════════════
// The two brackets — up-front (`ParseInput`) and retro (everything else)
// ═══════════════════════════════════════════════════════════════════════════════
//
// `Node` carries an up-front bracket as a `ParseInput` (`cst_start` at entry, `cst_finish` or
// `cst_demote` at exit) and the retro one as a `TryParseInput` (`cst_mark` at entry, spent as a
// retro-wrap on acceptance only), because a declining parser's kind is not knowable at entry —
// a decline must leave *nothing*, on a path that also consumes nothing. The two encodings are
// observationally equivalent, and these two cells are what keeps them so.

/// **The equivalence.** Same source, same kind, same committed region: the two brackets build
/// the byte-identical green tree. This is the crate-local half of the four-corpora
/// byte-identity gate, and unlike that gate it is not blind to the retro path.
#[test]
fn the_up_front_and_retro_brackets_build_the_identical_tree() {
  /// Accepts and consumes two tokens, declining only on an empty input.
  fn try_two<'inp>(inp: &mut Ir<'inp>) -> PResult<'inp, ParseAttempt<()>, Ctx<'inp>> {
    match inp.try_expect(|t| t.data().0 == b'a')? {
      Some(_) => {
        take_one(inp)?;
        Ok(ParseAttempt::Accept(()))
      }
      None => Ok(ParseAttempt::Decline),
    }
  }

  let (res, up_front) = run("ab", |inp| node(K_NODE, take_two).parse_input(inp));
  assert_eq!(res, Ok(()));

  let (res, retro) = run("ab", |inp| {
    let attempt = node(K_NODE, try_two).try_parse_input(inp)?;
    assert!(matches!(attempt, ParseAttempt::Accept(())));
    Ok(())
  });
  assert_eq!(res, Ok(()));

  assert_eq!(
    up_front.expect("the up-front bracket balances"),
    retro.expect("the retro bracket balances"),
    "the two bracket encodings must materialize the same tree — a divergence here is a wrong \
     tree that the GraphQL corpora, which drive only the up-front path, cannot see"
  );
}

/// **The decline path stays retro, and stays balanced.** The regression this pins is the
/// tempting generalisation: converting `TryParseInput for Node` to the up-front bracket too.
/// A decline would then leave an open `StartNode` that no exit closes — `cst_demote` is the
/// *failure* exit and a decline is not a failure — and the strict `finish` door would refuse
/// the whole parse with `UnclosedNodes` even though the grammar behaved perfectly. The cell is
/// green today and reds on that change, which is exactly its job.
#[test]
fn a_decline_leaves_the_buffer_balanced_and_the_strict_finish_door_open() {
  let (res, green) = run("ab", |inp| {
    // Declines twice — once bare, once through `node_opt`'s adapter — with a successful
    // up-front node between them, so a dangling start from either decline is visible.
    let first = node(K_NODE, try_x).try_parse_input(inp)?;
    assert!(matches!(first, ParseAttempt::Decline));
    node(K_INNER, take_one).parse_input(inp)?;
    assert_eq!(node_opt(K_NODE, try_x).parse_input(inp)?, None);
    take_one(inp)
  });
  assert_eq!(res, Ok(()));

  let root = tree(green.expect(
    "the strict door: two declines leave nothing open, so `finish` succeeds rather than \
     reporting UnclosedNodes",
  ));
  assert_eq!(root.text().to_string(), "ab");
  assert_eq!(
    root.children().count(),
    1,
    "only the accepted node exists — a decline records no node, not even an empty one"
  );
  assert_eq!(root.first_child().expect("Root[Inner]").kind(), K_INNER);
}

// ═══════════════════════════════════════════════════════════════════════════════
// node_at() / node_opt()
// ═══════════════════════════════════════════════════════════════════════════════

/// The retro-wrap shape: a caller-held mark taken before the first child, spent by
/// `node_at` once the continuation reveals what the child began.
#[test]
fn node_at_wraps_from_the_caller_mark() {
  let (res, green) = run("a:", |inp| {
    let mark = inp.cst_mark();
    take_one(inp)?; // the name, committed before the wrap is known
    node_at(mark, K_WRAP, take_one).parse_input(inp) // `:` decides: it was an alias
  });
  assert_eq!(res, Ok(()));
  let root = tree(green.expect("balanced"));
  assert_eq!(root.text().to_string(), "a:");
  let wrap = root.first_child().expect("Root[Wrap]");
  assert_eq!(wrap.kind(), K_WRAP);
  assert_eq!(
    wrap.text().to_string(),
    "a:",
    "the wrap reaches back to the mark, over the caller-committed name"
  );
}

/// `node_at` on the error path leaves the caller's mark unspent: no node, balanced buffer.
#[test]
fn node_at_error_unwind_spends_nothing() {
  let (res, green) = run("ab", |inp| {
    let mark = inp.cst_mark();
    take_one(inp)?;
    node_at(mark, K_WRAP, boom_after_one).parse_input(inp)
  });
  assert_eq!(res, Err(TestErr::Boom));
  let root = tree(green.expect("balanced: the mark was never spent"));
  assert_eq!(root.children().count(), 0, "no wrap on the error path");
  assert_eq!(root.text().to_string(), "ab");
}

/// `node_opt` is the optional-description shape: absent yields `None` and **no** node;
/// present yields `Some` wrapped in the node.
#[test]
fn node_opt_absent_records_nothing_present_wraps() {
  let (res, green) = run("a", |inp| {
    let absent = node_opt(K_NODE, try_x).parse_input(inp)?;
    assert_eq!(absent, None, "no `x`: declined");
    take_one(inp)
  });
  assert_eq!(res, Ok(()));
  let root = tree(green.expect("balanced"));
  assert_eq!(root.children().count(), 0, "no empty optional node");

  let (res, green) = run("xa", |inp| {
    let present = node_opt(K_NODE, try_x).parse_input(inp)?;
    assert_eq!(present, Some(()));
    take_one(inp)
  });
  assert_eq!(res, Ok(()));
  let root = tree(green.expect("balanced"));
  let node = root.first_child().expect("Root[Node, a]");
  assert_eq!(node.kind(), K_NODE);
  assert_eq!(node.text().to_string(), "x");
}

const PREC_SUM: i64 = 1;
const PREC_PROD: i64 = 2;

fn pratt_lhs<'inp>(inp: &mut Ir<'inp>) -> PResult<'inp, PrattLHS<i64, (), i64>, Ctx<'inp>> {
  match inp.next()? {
    Some(tok) if tok.data().0.is_ascii_digit() => {
      Ok(PrattLHS::Operand(i64::from(tok.data().0 - b'0')))
    }
    _ => Err(TestErr::Unexpected.into()),
  }
}

fn pratt_rhs<'inp>(inp: &mut Ir<'inp>) -> PResult<'inp, PrattRHS<u8, u8, u8, (), i64>, Ctx<'inp>> {
  Ok(match inp.next()? {
    Some(tok) => match tok.data().0 {
      op @ b'+' => PrattRHS::Infix(Precedenced::new(PrattInfix::Left(op), PREC_SUM)),
      op @ b'*' => PrattRHS::Infix(Precedenced::new(PrattInfix::Left(op), PREC_PROD)),
      // Non-associative at the sum level, so `1=2=3` is a declared chain the driver refuses.
      op @ b'=' => PrattRHS::Infix(Precedenced::new(PrattInfix::Neither(op), PREC_SUM)),
      _ => PrattRHS::End,
    },
    None => PrattRHS::End,
  })
}

fn pratt_fold_prefix<'inp>(
  _: &mut Ir<'inp>,
  operand: i64,
  _: Precedenced<(), i64>,
) -> PResult<'inp, i64, Ctx<'inp>> {
  Ok(operand)
}

fn pratt_fold_infix<'inp>(
  _: &mut Ir<'inp>,
  left: i64,
  right: i64,
  op: Precedenced<PrattInfix<u8, u8, u8>, i64>,
) -> PResult<'inp, i64, Ctx<'inp>> {
  let op = match op.into_data() {
    PrattInfix::Left(op) | PrattInfix::Right(op) | PrattInfix::Neither(op) => op,
  };
  Ok(match op {
    b'+' | b'=' => left + right,
    b'*' => left * right,
    _ => unreachable!(),
  })
}

fn pratt_fold_postfix<'inp>(
  _: &mut Ir<'inp>,
  operand: i64,
  _: Precedenced<(), i64>,
) -> PResult<'inp, i64, Ctx<'inp>> {
  Ok(operand)
}

/// Every infix fold wraps as a binary expression; nothing else records a node.
fn bin_kinds(op: PrattFoldOp<'_, (), u8, u8, u8, ()>) -> Option<u16> {
  match op {
    PrattFoldOp::Infix(_) => Some(K_BIN),
    PrattFoldOp::Prefix(_) | PrattFoldOp::Postfix(_) => None,
  }
}

/// The failing-first pratt shape: `1+2*3` materializes as properly nested binary
/// expressions — multiplication inside addition — with the fold hooks untouched (they
/// compute the same `i64` they always did).
#[test]
fn pratt_with_cst_kinds_materializes_nested_bin_exprs() {
  let parser = pratt(
    pratt_lhs,
    pratt_rhs,
    pratt_fold_prefix,
    pratt_fold_infix,
    pratt_fold_postfix,
  )
  .with_cst_kinds(bin_kinds);
  let (cst, res) = parse_lossless::<Ctx<'_>, _, _>(
    "1+2*3",
    (),
    Verbose::new(),
    profile(),
    Limits::DEFAULT,
    parser,
  );
  assert_eq!(
    res.map_err(Failure::into_error),
    Ok(7),
    "the folds still fold"
  );

  let (green, _emitter) = cst.finish(K_ROOT);
  let root = tree(green.expect("driver-held marks balance"));
  assert_eq!(root.text().to_string(), "1+2*3");

  let outer = root.first_child().expect("Root[Bin]");
  assert_eq!(outer.kind(), K_BIN);
  assert_eq!(outer.text().to_string(), "1+2*3");

  let inner = outer.first_child().expect("Bin[1, +, Bin[2, *, 3]]");
  assert_eq!(inner.kind(), K_BIN, "the higher-power fold nests inside");
  assert_eq!(inner.text().to_string(), "2*3");
  assert_eq!(
    inner.children().count(),
    0,
    "the inner expression is tokens only"
  );
}

/// A chain is as deep a tree as it has folds, though the parse needs two levels. The default refuses
/// more than a thread's stack is sure to drop, and whoever has the stack may say how deep it may be:
/// the root is one level, and so is each fold.
#[test]
fn a_long_chain_is_a_deep_tree_and_the_caller_may_allow_it() {
  use tokora::next::cst::MAX_TREE_DEPTH;
  let chain = |folds: usize| {
    let text = format!("1{}", "+1".repeat(folds));
    let parser = pratt(
      pratt_lhs,
      pratt_rhs,
      pratt_fold_prefix,
      pratt_fold_infix,
      pratt_fold_postfix,
    )
    .with_cst_kinds(bin_kinds);
    let errors = Verbose::new();
    let limits = Limits::DEFAULT;
    let text: &'static str = Box::leak(text.into_boxed_str());
    let (cst, res) = parse_lossless::<Ctx<'_>, _, _>(text, (), errors, profile(), limits, parser);
    assert_eq!(res.map_err(Failure::into_error), Ok(folds as i64 + 1));
    cst
  };
  let depth_of = |green: tokora::rowan::GreenNode| {
    let mut depth = 0;
    let mut node = Some(tree(green));
    while let Some(at) = node {
      depth += 1;
      node = at.first_child();
    }
    depth
  };
  let deepest = |cst: tokora::next::cst::Cst<'static, _, _>| cst.finish(K_ROOT).0.map(depth_of);

  assert_eq!(chain(1).max_tree_depth(), MAX_TREE_DEPTH);
  assert_eq!(deepest(chain(MAX_TREE_DEPTH - 1)), Ok(MAX_TREE_DEPTH));
  let too_deep = |depth: usize| {
    Err(FinishError::TooDeep {
      depth: depth as u64,
    })
  };
  assert_eq!(deepest(chain(MAX_TREE_DEPTH)), too_deep(MAX_TREE_DEPTH));
  // More, up to the very level.
  let more = MAX_TREE_DEPTH + 500;
  assert_eq!(deepest(chain(more - 1).with_max_tree_depth(more)), Ok(more));
  assert_eq!(
    deepest(chain(more).with_max_tree_depth(more)),
    too_deep(more)
  );
  // And less, for a thread with a small stack.
  assert_eq!(deepest(chain(2).with_max_tree_depth(3)), Ok(3));
  assert_eq!(deepest(chain(3).with_max_tree_depth(3)), too_deep(3));
}

/// **A non-associative repeat records no node for the aborted cycle, and the folds before it
/// keep theirs.**
///
/// `1=2=3` with `=` non-associative: the driver folds `1=2` (one `K_BIN`), then meets the second
/// `=` at the same power and fails. The failing cycle aborts before `classify`, before the fold
/// and before `wrap_at`, and the probe's rollback erases the events its deciding read recorded —
/// so exactly one node exists. The already-folded cycle survives because the repeat is a
/// *cycle-scoped* exit: the wrapper commits the expression guard rather than rolling it back.
#[test]
fn pratt_with_cst_kinds_records_no_node_for_a_non_associative_repeat() {
  let parser = pratt(
    pratt_lhs,
    pratt_rhs,
    pratt_fold_prefix,
    pratt_fold_infix,
    pratt_fold_postfix,
  )
  .with_cst_kinds(bin_kinds);
  let (cst, res) = parse_lossless::<Ctx<'_>, _, _>(
    "1=2=3",
    (),
    Verbose::new(),
    profile(),
    Limits::DEFAULT,
    parser,
  );
  assert_eq!(
    res.map_err(Failure::into_error),
    Err(TestErr::Unexpected),
    "the repeated `=` fails the parse"
  );

  // The unconsumed handback (`=3`) is tiled rather than reported as a gap: what this cell is
  // about is which *nodes* exist, not who covers the tail.
  let (green, _emitter) = cst.finish_partial(K_ROOT);
  let root = tree(green.expect("driver-held marks balance"));
  assert_eq!(root.text().to_string(), "1=2=3");
  let kids: Vec<_> = root.children().collect();
  assert_eq!(
    kids.len(),
    1,
    "one node for the surviving fold, none for the aborted cycle"
  );
  assert_eq!(kids[0].kind(), K_BIN);
  // *A gap is tiled where it opens*: the handback's uncovered run opens the instant `2` settles,
  // and `2` settled inside the surviving `K_BIN`, so the run tiles there and the node widens over
  // it — `1=2=3`, not `1=2`. That is placement, not folding: the fold still covers exactly the
  // three tokens it folded, which is what the aborted cycle recording no node means here.
  assert_eq!(kids[0].text().to_string(), "1=2=3");
  let folded: String = kids[0]
    .children_with_tokens()
    .filter_map(|el| el.into_token())
    .filter(|t| t.kind() != K_GAP)
    .map(|t| t.text().to_string())
    .collect();
  assert_eq!(
    folded, "1=2",
    "the surviving fold's own tokens are `1=2`; the trailing gap it houses is not one of them"
  );
}

/// The unconfigured driver stays tree-silent over a recording sink: no `with_cst_kinds`,
/// no expression nodes — only the committed tokens flow (and here nothing flows into
/// nodes at all).
#[test]
fn pratt_without_cst_kinds_records_no_nodes() {
  let parser = pratt(
    pratt_lhs,
    pratt_rhs,
    pratt_fold_prefix,
    pratt_fold_infix,
    pratt_fold_postfix,
  );
  let (cst, res) = parse_lossless::<Ctx<'_>, _, _>(
    "1+2*3",
    (),
    Verbose::new(),
    profile(),
    Limits::DEFAULT,
    parser,
  );
  assert_eq!(res.map_err(Failure::into_error), Ok(7));

  let (green, _emitter) = cst.finish(K_ROOT);
  let root = tree(green.expect("token-only timelines balance trivially"));
  assert_eq!(root.text().to_string(), "1+2*3");
  assert_eq!(root.children().count(), 0, "no nodes without the hook");
}

/// One assembly, two configurations: the same `node`-bearing parser drives over a plain
/// diagnostics emitter (no sink anywhere) through the defaulted no-op event channel.
#[test]
fn node_over_a_diagnostics_only_emitter_is_inert() {
  type Plain<'inp> = FatalContext<'inp, ByteLexer<'inp>, TestErr>;

  fn parser<'inp>(inp: &mut Input<'inp, Plain<'inp>>) -> PResult<'inp, (), Plain<'inp>> {
    node(K_NODE, |inp: &mut Input<'inp, Plain<'inp>>| {
      match inp.next()? {
        Some(_) => Ok(()),
        None => Err(TestErr::Boom.into()),
      }
    })
    .parse_input(inp)
  }

  let res = parser(&mut Input::new("a", Fatal)).map_err(Failure::into_error);
  assert_eq!(
    res,
    Ok(()),
    "the inert event channel costs nothing and changes nothing"
  );
}

// ── What a parser tells licenses no gap ─────────────────────────────────────────

/// Takes the `a` of `ab`, runs `parser`, and leaves a `b` that no token covers.
fn refuses_the_uncovered(parser: impl for<'inp> Fn(&mut Ir<'inp>) -> Result<(), Failed>) {
  let (cst, res) = parse_lossless::<Ctx<'_>, _, _>(
    "ab",
    (),
    Verbose::new(),
    profile(),
    Limits::DEFAULT,
    |inp: &mut Ir<'_>| {
      take_one(inp)?;
      parser(inp)
    },
  );
  assert_eq!(res, Ok(()), "the parse itself succeeds");
  let (green, emitter) = cst.finish(K_ROOT);
  assert_eq!(green, Err(FinishError::UncoveredGap { start: 1, end: 2 }));
  assert_eq!(emitter.errors().count(), 1, "it was told");
}

/// A parser may tell a lexer's error over a text that it never took. Only the parse's own lexer
/// excuses a byte that no token covers.
#[test]
fn a_lexer_error_that_a_parser_tells_licenses_no_gap() {
  refuses_the_uncovered(|inp| inp.emit(SimpleSpan::new(1, 2), LexErr.into()));
}

/// A second parse, over a text of its own, refuses a byte at the very place of the `b`.
#[test]
fn what_an_inner_parse_tells_licenses_no_gap() {
  refuses_the_uncovered(|inp| {
    type Inner<'inp> = ParserContext<'inp, ByteLexer<'inp>, TestErr, Verbose<TestErr>>;
    let mut inner = Input::<Inner<'_>>::new("z!", Verbose::new());
    while let Ok(Some(_)) = inner.next() {}
    let told = inner.into_emitter();
    for (span, error) in told.errors() {
      inp.emit(*span, error.clone())?;
    }
    Ok(())
  });
}

// ═══════════════════════════════════════════════════════════════════════════════
// The up-front bracket under a session point: one bracket, two exits, one rollback law
// ═══════════════════════════════════════════════════════════════════════════════
//
// The sink suite holds these three laws at the event level. Here they are through the PUBLIC
// surface only, because that is where the hazard lives: `EventMark` is a deliberately unbranded
// `Copy` POD (a pratt driver holds one across arbitrarily many folds), so the raw bracket —
// `ParseState::cst_start` / `cst_demote` — composes freely with session points, which are public
// and non-lexical by design. A driver can therefore roll back INTO a bracket's own window, and both
// exits have to answer that the same way.

/// **The reachability pin that decided the remedy.** A live emitter row can sit ABOVE an
/// up-front bracket's slot at demote time, on a fully supported and completely harmless
/// history: the inner parser opens a session point and `?`-fails out without settling it —
/// the documented-legal abandonment shape, whose bookkeeping the handle's drop reclaims.
///
/// This is why the two cheap remedies were rejected. "Refuse the demote when a live row sits
/// above the slot" would panic *here*, on code that ends with a correct tree and never rewinds
/// into the window at all.
#[test]
fn a_live_point_above_the_slot_at_demote_time_is_a_legal_and_harmless_history() {
  let (res, green) = run("ab", |inp| {
    let r: Result<(), Failed> = node(K_NODE, |ii: &mut Ir<'static>| {
      // Supported public API, abandoned by the early return below, exactly as the session
      // docs bless. Its emitter row is live — and above the bracket's slot — when the Err arm
      // demotes.
      let _abandoned = ii.begin_point();
      take_one(ii)?; // consumes 'a' through the open point (progress: kept)
      Err(TestErr::Boom.into())
    })
    .parse_input(inp);
    assert_eq!(
      r.map_err(Failure::into_error),
      Err(TestErr::Boom),
      "the bracket failed and demoted"
    );
    // No rollback anywhere: the driver accepts the kept progress and parses on.
    take_one(inp) // consumes 'b'
  });
  assert_eq!(res, Ok(()));
  let green = green.expect("a completely lawful parse: finish succeeds");
  let root = tree(green);
  assert_eq!(root.text(), "ab");
  assert!(
    root.children().all(|c| c.kind() != K_NODE),
    "the failed bracket correctly leaves no node"
  );
}

/// **The in-place defect, inverted, at the public surface.** The raw bracket takes its FAILING exit
/// below a session point, and the driver then rolls back into the window. Every documented duty is
/// upheld — the bracket takes exactly one closing exit, and the point settles newest-first — so
/// `restore`'s contract ("the buffer as it was when the mark was captured") says the node is open
/// again and `finish` must refuse `UnclosedNodes`.
///
/// It now does. Under the eager in-place rewrite this same drive returned a *tree* with the node
/// silently gone: the rollback discarded the demote's own evidence but kept its effect, leaving
/// a balanced buffer with one fewer node than the checkpoint promised, undetectable by anything
/// downstream.
#[test]
fn raw_bracket_failing_exit_below_a_point_is_exactly_restored_by_the_rollback() {
  let (res, green) = run("ab", |inp| {
    let m_cell = core::cell::Cell::new(None);
    // 1. Open the bracket through the public raw surface.
    m_cell.set(Some(inp.cst_start(K_NODE)));
    // 2. A session point ABOVE the slot.
    let id = inp.begin_point();
    // 3. Content.
    take_one(inp)?; // 'a'
    // 4. The failing exit, below the point.
    inp.cst_demote(m_cell.get().expect("stashed"), K_NODE);
    // 5. Roll back INTO the (slot, demote] window.
    inp.rollback_point(id);
    // 6. Continue; per the restore law the node is open again.
    take_one(inp)?; // 'a'
    take_one(inp) // 'b'
  });
  assert_eq!(res, Ok(()));
  let err = green.expect_err("typed: the reopened node is correctly reported open");
  assert!(
    matches!(err, FinishError::UnclosedNodes { .. }),
    "unexpected refusal shape: {err:?}"
  );
}

/// The SUCCESS exit under the IDENTICAL drive — one line differs from the cell above, and the
/// two now answer identically. This is the precedent the failing exit was made to match: the
/// finish is an append, the rollback truncates it, the node is open again, and `finish` gives
/// the typed refusal the law promises.
#[test]
fn raw_bracket_success_exit_below_a_point_is_exactly_restored_by_the_rollback() {
  let (res, green) = run("ab", |inp| {
    let m_cell = core::cell::Cell::new(None);
    m_cell.set(Some(inp.cst_start(K_NODE)));
    let id = inp.begin_point();
    take_one(inp)?; // 'a'
    // The SUCCESS exit, below the point.
    inp.cst_finish(K_NODE);
    inp.rollback_point(id);
    take_one(inp)?; // 'a'
    take_one(inp) // 'b'
  });
  assert_eq!(res, Ok(()));
  let err = green.expect_err("typed: the reopened node is correctly reported open");
  assert!(
    matches!(err, FinishError::UnclosedNodes { .. }),
    "unexpected refusal shape: {err:?}"
  );
}

// ═══════════════════════════════════════════════════════════════════════════════
// Two raw brackets: innermost-first closings are the contract, and debug says so
// ═══════════════════════════════════════════════════════════════════════════════
//
// `node()` mints and spends its mark inside one call frame, so its exits nest structurally and
// a grammar can never reach the shape below. The raw surface can: `cst_start` hands back a
// `Copy` mark, so two brackets' closings can be emitted in either order. These two cells pin
// which order the surface asks for and what the other one costs.

/// The **interleaved** order — the enclosing start demoted while the inner one is still open —
/// is refused at the emit site in a debug build. The dip is positional: the ancestor's `Demote`
/// sits above the inner slot with its paired `+1` *below* it, so the inner node was closed by
/// nothing.
///
/// This is a strictness choice rather than early detection: release admits the same order and
/// materialises the identical both-abandoned tree, which
/// `interleaved_and_innermost_first_demotes_materialize_the_same_tree` in the sink suite pins
/// directly. The cell exists so the *emit-site* half of that statement is checked too, and it
/// drives the raw surface the way a caller would.
#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "closings INTERLEAVE instead of nesting")]
fn raw_interleaved_bracket_exits_panic_in_debug() {
  let _ = run("ab", |inp| {
    let outer = core::cell::Cell::new(None);
    let inner = core::cell::Cell::new(None);
    outer.set(Some(inp.cst_start(K_NODE)));
    inner.set(Some(inp.cst_start(K_INNER)));
    take_one(inp)?; // 'a', inside both
    // The ENCLOSING bracket's failing exit, emitted while the inner node is still open.
    inp.cst_demote(outer.get().expect("stashed"), K_NODE);
    // …and now the inner one. Its slot is untouched and passes every content check; only the
    // suffix recount sees that an ancestor already closed out from under it.
    inp.cst_demote(inner.get().expect("stashed"), K_INNER);
    take_one(inp) // 'b'
  });
}

/// The **innermost-first** order under the identical drive — one pair of lines swapped — is
/// admitted in every build, and both brackets abandon: no node at all, and the two tokens land
/// loose in the root with losslessness intact.
#[test]
fn raw_innermost_first_bracket_exits_are_admitted_and_abandon_both() {
  let (res, green) = run("ab", |inp| {
    let outer = core::cell::Cell::new(None);
    let inner = core::cell::Cell::new(None);
    outer.set(Some(inp.cst_start(K_NODE)));
    inner.set(Some(inp.cst_start(K_INNER)));
    take_one(inp)?; // 'a', inside both
    inp.cst_demote(inner.get().expect("stashed"), K_INNER);
    inp.cst_demote(outer.get().expect("stashed"), K_NODE);
    take_one(inp) // 'b'
  });
  assert_eq!(res, Ok(()));
  let green = green.expect("innermost-first closings are the contract, in every build");
  let root = tree(green);
  assert_eq!(root.text(), "ab", "losslessness holds");
  assert_eq!(
    root.children().count(),
    0,
    "both brackets took their failing exit: neither node materializes"
  );
  assert_eq!(
    root.children_with_tokens().count(),
    2,
    "the two tokens are loose in the root"
  );
}

// ═══════════════════════════════════════════════════════════════════════════════
// A rollback BELOW an in-progress bracket's start: the sink mechanism, and the wall
// ═══════════════════════════════════════════════════════════════════════════════
//
// The session-point block further up asks what happens when a point sits ABOVE a bracket's
// slot. This block asks the mirror question — a point opened BEFORE the bracket, rolled back
// BELOW its start — which is the one that matters for the blessed combinator.
//
// The answer has two halves, and they are pinned separately because they are different kinds
// of fact:
//
// - **At the sink**, the mechanism is real: the rollback truncates the slot away, the mark
//   stales, and the failing exit's `cst_demote` hits `validate_start_mark`'s every-build
//   assert. `raw_demote_after_a_rollback_below_the_start_panics` drives exactly that, through
//   the raw surface, where it is the documented contract.
// - **Through `node()`, it is unreachable**, and not by a runtime check — `take_point`'s settle
//   scan is newest-first, and a point opened before the bracket has no younger open above it,
//   so the scan would accept it. It is unreachable because the *type system* refuses to carry a
//   `SessionPointId` across the bracket boundary at all. That is the load-bearing fact, and it
//   is pinned as two compile-fail cases: `tests/ui/session_point_cannot_cross_into_a_bracket.rs`
//   and its `_impl` companion.
//
// The last cell in the block is the asymmetry control: opened inside, rolled back inside, green.

/// **The mechanism, at the raw surface, where it is the published contract.** A session point
/// opened *below* a raw bracket's `cst_start`, rolled back after the content is recorded: the
/// truncation takes the slot with it, so the mark is stale and `cst_demote` refuses to spend it
/// — in **every** build, because naming whatever else lands at that index would be the
/// wrong-tree class nothing downstream can detect.
///
/// Unconditional rather than `#[cfg(debug_assertions)]`: this is the identity/liveness wall, not
/// the debug suffix recount.
///
/// This is precisely what would fire *inside* `node()` if a pre-bracket point could be settled
/// in its inner parser. It cannot — see the compile-fail cases named above — so this cell is the
/// raw surface's contract and not a reachable defect of the combinator.
#[test]
#[should_panic(expected = "does not name a live open node")]
fn raw_demote_after_a_rollback_below_the_start_panics() {
  let _ = run("ab", |inp| {
    // The emitter row lands BELOW the slot: the point opens before the bracket does.
    let id = inp.begin_point();
    let m_cell = core::cell::Cell::new(None);
    m_cell.set(Some(inp.cst_start(K_NODE)));
    take_one(inp)?; // 'a'
    // Truncates the slot away and records the truncation era.
    inp.rollback_point(id);
    // The failing exit, now spending a mark whose slot is gone.
    inp.cst_demote(m_cell.get().expect("stashed"), K_NODE);
    take_one(inp)
  });
}

/// **And the retro encoding is not a refuge from it.** The same drive, one encoding back: a
/// `cst_mark` minted above the point, staled by the same rollback, then handed to `node_at` —
/// which is a *public API argument*, not an internal handback. It panics too, on the
/// pre-existing `validate_mark` wall, and on the **success** exit rather than the failing one.
///
/// The cell exists because the panic can look like a regression the up-front bracket introduced. It
/// is not: a rollback below a pending wrap's anchor has always been a spend-time panic, and the
/// retro shape reaches it on the exit a grammar is *more* likely to take.
#[test]
#[should_panic(expected = "stale EventMark")]
fn retro_node_at_over_a_mark_staled_by_the_same_rollback_panics_too() {
  let _ = run("ab", |inp| {
    let id = inp.begin_point();
    let m_cell = core::cell::Cell::new(None);
    m_cell.set(Some(inp.cst_mark()));
    take_one(inp)?; // 'a'
    inp.rollback_point(id); // stales the mark
    node_at(m_cell.get().expect("stashed"), K_NODE, take_one).parse_input(inp)
  });
}

/// **The asymmetry control, and the settled twin of the abandon-shape cell above.** A session
/// point opened *inside* the blessed bracket's inner parser and rolled back there sits ABOVE the
/// slot, so the truncation stops short of it: the start survives, the mark stays live, and the
/// failing exit's demote is valid. A bracket cannot be staled from inside itself.
///
/// `a_live_point_above_the_slot_at_demote_time_is_a_legal_and_harmless_history` is the same
/// geometry with the point *abandoned*; this one **settles** it, which is the stronger claim —
/// the rollback actually runs, and the demote that follows it still validates.
#[test]
fn a_point_opened_inside_the_bracket_and_rolled_back_inside_keeps_the_demote_valid() {
  let (res, green) = run("ab", |inp| {
    let r: Result<(), Failed> = node(K_NODE, |ii: &mut Ir<'static>| {
      // The row lands ABOVE the slot: the point opens after the bracket's own cst_start.
      let id = ii.begin_point();
      take_one(ii)?; // 'a'
      ii.rollback_point(id); // truncates back to just above the slot
      Err(TestErr::Boom.into()) // the failing exit, demoting a still-live mark
    })
    .parse_input(inp);
    assert_eq!(
      r.map_err(Failure::into_error),
      Err(TestErr::Boom),
      "the bracket failed and demoted"
    );
    take_one(inp)?; // 'a' again — the rollback un-consumed it
    take_one(inp) // 'b'
  });
  assert_eq!(res, Ok(()));
  let green = green.expect("lawful parse: balanced buffer, full coverage");
  let root = tree(green);
  assert_eq!(root.text(), "ab", "losslessness holds");
  assert_eq!(
    root.children().count(),
    0,
    "the failed bracket correctly leaves no node"
  );
}

/// A point from outside of `node` cannot be gone back to inside of it: the input refuses, as it does
/// inside an expression that was begun after the point. The node and the point are then as before.
#[test]
fn a_point_from_outside_of_a_node_cannot_make_it_panic() {
  let (res, _) = run("ab", |inp| {
    let id = inp.begin_point();
    let mut refused = String::new();
    let r: Result<(), Failed> = node(K_NODE, |ii: &mut Ir<'static>| {
      take_one(ii)?;
      let went = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| ii.rollback_point(id)));
      if let Err(panic) = went {
        refused = panic
          .downcast_ref::<&str>()
          .map(|said| (*said).into())
          .or_else(|| panic.downcast_ref::<String>().cloned())
          .unwrap_or_default();
      }
      Err(TestErr::Boom.into())
    })
    .parse_input(inp);
    assert!(r.is_err());
    assert!(refused.contains("settled out of order"), "{refused:?}");
    inp.commit_point(id);
    Ok(())
  });
  assert_eq!(res, Ok(()));
}
