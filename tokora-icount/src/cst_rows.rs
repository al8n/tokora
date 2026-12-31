//! The CST rows: a tree built through a recording sink, three ways, one for each kind of ledger a
//! mark can be spent against (tokora issue #374).
//!
//! A recording sink checks a mark against its truncation ledger at every spend: every
//! `cst_start_at`, and the `cst_demote` of a node that is given up. The ledger gains an entry for
//! each rollback that truncates the event log, and an entry at or above a later one's position is
//! merged into it, so a run of rollbacks at rising positions leaves one entry each.
//!
//! The ledger exists only under tokora's `rowan_0_17`, so this module is compiled only with this
//! package's `cst` feature, into a binary of its own. `main.rs` says why the feature cannot be on
//! in the other rows' build.
//!
//! ## The rows
//!
//! | row | source | program | each spend meets |
//! |---|---|---|---|
//! | `cst_no_rollback` | `1 1 … 1` | before each operand a mark is minted, and after it the mark is spent to wrap it in an `Item` node | an empty ledger |
//! | `cst_current_era` | `1 1 … 1` | the same, after a look-ahead that consumes the operand, peeks past it and is rolled back | an entry for each operand so far, none of them younger than the mark |
//! | `cst_held_mark` | `1 + 1 + … + 1 ;`, [`CHAINS`] times | the typed Pratt driver with its CST seam, which wraps each fold in a `Bin` node | the expression's own entries: fold `i` spends a mark that `i` entries are younger than |
//!
//! `cst_current_era` is the issue's scenario. A downstream parser's two-token look-ahead consumes
//! a token inside an attempt that it always rolls back, and then a mark is minted and spent with no
//! rollback between, so every spend meets a long ledger with nothing in it younger than the mark.
//!
//! `cst_held_mark` is the other population, and tokora's own: `examples/calculator_cst.rs`'s
//! driver over a recording sink. An expression's frame mints its mark before anything of the
//! expression is read and spends it at every fold, while the frame that parses each right operand
//! reads the next token inside a guard and rolls it back: a `+`, which that frame's floor
//! excludes, or the `;`.
//!
//! `cst_no_rollback` is the control. Its program is `cst_current_era`'s with the look-ahead
//! compiled out, so the difference between the two rows is the look-ahead alone: its reads, its
//! rollback, and what the ledger that rollback grows costs every later spend.
//!
//! ## Sizes
//!
//! Every source holds [`OPERANDS`] operands, so the ledgers of the two rows that grow one reach
//! that many entries, which is long enough for a search over them to show the ledger's length.
//!
//! `cst_held_mark`'s source is [`CHAINS`] expressions rather than one. The driver nests a
//! left-associative chain one node per fold, so an expression of `n` operands is `n` levels deep
//! with the root, and `Cst::finish` refuses a tree deeper than `MAX_TREE_DEPTH`. The ledger
//! carries on across the expressions, so it holds the earlier expressions' entries too; the ones
//! younger than a spend's mark are its own expression's.
//!
//! ## An iteration, and what it is checked against
//!
//! An iteration is one `parse_lossless`, the `finish` that materializes its tree, and the tree's
//! drop: the whole of building a tree, of which the spends are one part.
//!
//! Every source is well-formed, so the error type is the Pratt rows' absorber, `PErr`, and none of
//! its conversions runs.
//!
//! Before the loop, a row builds its tree once and checks it: its text is the source, and it holds
//! as many nodes of the row's kind as the generator wrote. Every iteration, the row also checks the
//! era of a mark its program mints after its last read and never spends. The era rises by one at
//! each truncating rollback, so it says the parse grew the ledger the row describes: not at all
//! for `cst_no_rollback`, and once for each operand for the other two. In `cst_held_mark` that is
//! `CHAIN - 1` rollbacks an expression from the right operands' frames, each taking back its read
//! of the next `+` or of the `;`, and one from the expression's own frame, taking back its read of
//! the `;`. A row whose program stopped reaching the ledger it describes fails there, rather than
//! reading cheaper.

use std::hint::black_box;

use tokora::{
  Emitter, InputRef, ParseContext, ParseInput, ScanLookahead, Token,
  cache::DefaultCache,
  cst::{CstProfile, KindValidator, MAX_TREE_DEPTH, parse_lossless},
  emitter::{CstEmitter, Fatal},
  lexer::LogosLexer,
  logos::{self, Logos},
  pratt::{PrattFoldOp, PrattInfix, PrattLHS, PrattRHS, Precedenced, pratt},
  rowan::{GreenNodeData, NodeOrToken},
};

use crate::pratt_fixture::PErr;

// ── The token ───────────────────────────────────────────────────────────────────────────────

/// The rows' token. Whitespace is a token, not a skip: a lossless tree covers every byte of its
/// source, and `parse_lossless` takes only a lexer that says it surfaces trivia.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Logos)]
#[logos(crate = logos)]
pub enum CTok {
  #[regex(r"[ \t\r\n]+")]
  Space,
  #[regex(r"[0-9]+")]
  Int,
  #[token("+")]
  Plus,
  #[token(";")]
  Semi,
}

impl core::fmt::Display for CTok {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    f.write_str(match self {
      CTok::Space => "whitespace",
      CTok::Int => "integer",
      CTok::Plus => "'+'",
      CTok::Semi => "';'",
    })
  }
}

impl Token<'_> for CTok {
  type Kind = CTok;
  type Error = ();

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::Unbounded;

  const SURFACES_TRIVIA: bool = true;

  fn kind(&self) -> CTok {
    *self
  }

  fn is_trivia(&self) -> bool {
    matches!(self, CTok::Space)
  }
}

pub type CLex<'a> = LogosLexer<'a, CTok>;

type CIn<'inp, 'x, Ctx> = InputRef<'inp, 'x, CLex<'inp>, Ctx>;

// ── The kinds ───────────────────────────────────────────────────────────────────────────────

const K_SPACE: u16 = 0;
const K_INT: u16 = 1;
const K_PLUS: u16 = 2;
const K_SEMI: u16 = 3;
/// The node the item rows wrap each operand in.
const K_ITEM: u16 = 4;
/// The node the typed driver wraps each fold in.
const K_BIN: u16 = 5;
const K_ERROR: u16 = 6;
const K_GAP: u16 = 7;
const K_ROOT: u16 = 8;

fn kind_of(tok: &CTok) -> u16 {
  match tok {
    CTok::Space => K_SPACE,
    CTok::Int => K_INT,
    CTok::Plus => K_PLUS,
    CTok::Semi => K_SEMI,
  }
}

fn cst_profile() -> CstProfile<CTok> {
  CstProfile::new(
    kind_of,
    KindValidator::new(|kind| kind <= K_ROOT),
    K_ERROR,
    K_GAP,
  )
}

// ── The sources ─────────────────────────────────────────────────────────────────────────────

/// Operands in every source.
const OPERANDS: usize = 4096;

/// Operands in each expression of `cst_held_mark`'s source.
const CHAIN: usize = 512;

/// Expressions in `cst_held_mark`'s source.
const CHAINS: usize = OPERANDS / CHAIN;

/// The truncating rollbacks `cst_current_era` and `cst_held_mark` make: one for each operand.
const ONE_PER_OPERAND: u64 = OPERANDS as u64;

const _: () = assert!(
  CHAINS * CHAIN == OPERANDS,
  "tokora-icount: the held-mark source's expressions do not divide its operands, so it would \
   hold fewer than the other rows' sources."
);

const _: () = assert!(
  CHAIN <= MAX_TREE_DEPTH,
  "tokora-icount: an expression of the held-mark source is deeper than `Cst::finish` takes. The \
   driver nests one node for each fold, so the expression and the root are `CHAIN` levels deep."
);

/// What a source is, and what the tree built over it must hold.
pub struct CstSource {
  /// The bytes.
  pub text: String,
  /// The node kind the program wraps each operand, or each fold, in.
  pub kind: u16,
  /// How many nodes of that kind the generator wrote.
  pub nodes: usize,
}

/// `1 1 … 1`, with [`OPERANDS`] operands, each to be wrapped in an `Item` node.
fn items_source() -> CstSource {
  let mut text = String::with_capacity(2 * OPERANDS);
  for i in 0..OPERANDS {
    if i > 0 {
      text.push(' ');
    }
    text.push('1');
  }
  text.push('\n');
  CstSource {
    text,
    kind: K_ITEM,
    nodes: OPERANDS,
  }
}

/// `1 + 1 + … + 1 ;`, with [`CHAIN`] operands, on each of [`CHAINS`] lines: a `Bin` node for each
/// of an expression's `CHAIN - 1` folds.
fn chains_source() -> CstSource {
  let mut text = String::with_capacity(4 * OPERANDS);
  for _ in 0..CHAINS {
    for k in 0..CHAIN {
      text.push_str(if k == 0 { "1" } else { " + 1" });
    }
    text.push_str(" ;\n");
  }
  CstSource {
    text,
    kind: K_BIN,
    nodes: CHAINS * (CHAIN - 1),
  }
}

// ── The item rows ───────────────────────────────────────────────────────────────────────────

/// `cst_no_rollback`'s program: the item program with the look-ahead compiled out.
fn no_rollback<'inp, Ctx>(inp: &mut CIn<'inp, '_, Ctx>) -> Result<u64, PErr>
where
  Ctx: ParseContext<'inp, CLex<'inp>>,
  Ctx::Emitter: CstEmitter<'inp, CLex<'inp>> + Emitter<'inp, CLex<'inp>, Error = PErr>,
  Ctx::Cache: Clone,
{
  items::<Ctx, false>(inp)
}

/// `cst_current_era`'s program: the item program with the look-ahead compiled in.
fn current_era<'inp, Ctx>(inp: &mut CIn<'inp, '_, Ctx>) -> Result<u64, PErr>
where
  Ctx: ParseContext<'inp, CLex<'inp>>,
  Ctx::Emitter: CstEmitter<'inp, CLex<'inp>> + Emitter<'inp, CLex<'inp>, Error = PErr>,
  Ctx::Cache: Clone,
{
  items::<Ctx, true>(inp)
}

/// Each operand wrapped in an `Item` node, through a mark minted before it and spent after it. With
/// `LOOK_AHEAD`, a look-ahead first consumes the operand and peeks past it, and its rollback takes
/// back a consumed token, which is a truncation at a position past the last one.
///
/// Returns the era of a mark minted after the last read and never spent: the truncating rollbacks
/// the parse recorded.
fn items<'inp, Ctx, const LOOK_AHEAD: bool>(inp: &mut CIn<'inp, '_, Ctx>) -> Result<u64, PErr>
where
  Ctx: ParseContext<'inp, CLex<'inp>>,
  Ctx::Emitter: CstEmitter<'inp, CLex<'inp>> + Emitter<'inp, CLex<'inp>, Error = PErr>,
  Ctx::Cache: Clone,
{
  loop {
    inp.skip_while(|t| t.is_trivia())?;
    if inp.peek_kind()?.is_none() {
      break;
    }
    if LOOK_AHEAD {
      let after = inp.look_ahead(|inp| -> Result<Option<CTok>, PErr> {
        inp.try_expect(|_| true)?;
        inp.peek_kind()
      })?;
      // The generator follows every operand with whitespace, the last one with a newline.
      if after != Some(CTok::Space) {
        return Err(PErr);
      }
    }
    let mark = inp.cst_mark();
    if inp.try_expect(|t| matches!(t.data(), CTok::Int))?.is_none() {
      return Err(PErr);
    }
    inp.cst_start_at(mark, K_ITEM);
    inp.cst_finish(K_ITEM);
  }
  Ok(inp.cst_mark().era())
}

// ── The held-mark row ───────────────────────────────────────────────────────────────────────

/// The one operator's power. `+` associates to the left, so the frame that parses its right
/// operand admits only an operator that binds tighter, and declines the next `+`.
const PREC_SUM: i64 = 1;

/// An operand, after the trivia before it.
fn held_lhs<'inp, Ctx>(inp: &mut CIn<'inp, '_, Ctx>) -> Result<PrattLHS<(), (), i64>, PErr>
where
  Ctx: ParseContext<'inp, CLex<'inp>>,
  Ctx::Emitter: Emitter<'inp, CLex<'inp>, Error = PErr>,
{
  inp.skip_while(|t| t.is_trivia())?;
  if inp.try_expect(|t| matches!(t.data(), CTok::Int))?.is_none() {
    return Err(PErr);
  }
  Ok(PrattLHS::Operand(()))
}

/// The next operator, after the trivia before it. Anything else ends the expression: the `;`, or
/// the end of the input. As in `calculator_cst.rs`, the read consumes whatever it finds, and the
/// driver rolls back a read that ends the expression or that the floor declines.
fn held_rhs<'inp, Ctx>(inp: &mut CIn<'inp, '_, Ctx>) -> Result<PrattRHS<(), (), (), (), i64>, PErr>
where
  Ctx: ParseContext<'inp, CLex<'inp>>,
  Ctx::Emitter: Emitter<'inp, CLex<'inp>, Error = PErr>,
{
  inp.skip_while(|t| t.is_trivia())?;
  let plus = inp
    .next()?
    .is_some_and(|tok| matches!(tok.data(), CTok::Plus));
  Ok(if plus {
    PrattRHS::Infix(Precedenced::new(PrattInfix::Left(()), PREC_SUM))
  } else {
    PrattRHS::End
  })
}

/// Never reached: the table has no prefix operator.
fn held_fold_prefix<'inp, Ctx>(
  _inp: &mut CIn<'inp, '_, Ctx>,
  _operand: (),
  _operator: Precedenced<(), i64>,
) -> Result<(), PErr>
where
  Ctx: ParseContext<'inp, CLex<'inp>>,
  Ctx::Emitter: Emitter<'inp, CLex<'inp>, Error = PErr>,
{
  Ok(())
}

/// No value is built: the tree is the product, and the driver's CST seam records each fold.
fn held_fold_infix<'inp, Ctx>(
  _inp: &mut CIn<'inp, '_, Ctx>,
  _left: (),
  _right: (),
  _operator: Precedenced<PrattInfix<(), (), ()>, i64>,
) -> Result<(), PErr>
where
  Ctx: ParseContext<'inp, CLex<'inp>>,
  Ctx::Emitter: Emitter<'inp, CLex<'inp>, Error = PErr>,
{
  Ok(())
}

/// Never reached: the table has no postfix operator.
fn held_fold_postfix<'inp, Ctx>(
  _inp: &mut CIn<'inp, '_, Ctx>,
  _operand: (),
  _operator: Precedenced<(), i64>,
) -> Result<(), PErr>
where
  Ctx: ParseContext<'inp, CLex<'inp>>,
  Ctx::Emitter: Emitter<'inp, CLex<'inp>, Error = PErr>,
{
  Ok(())
}

/// The CST seam: a `Bin` node for each fold.
fn held_kinds(op: PrattFoldOp<'_, (), (), (), (), ()>) -> Option<u16> {
  match op {
    PrattFoldOp::Infix(_) => Some(K_BIN),
    PrattFoldOp::Prefix(_) | PrattFoldOp::Postfix(_) => None,
  }
}

/// One expression through the typed driver, with its CST seam.
fn held_expr<'inp, Ctx>(inp: &mut CIn<'inp, '_, Ctx>) -> Result<(), PErr>
where
  Ctx: ParseContext<'inp, CLex<'inp>>,
  Ctx::Emitter: CstEmitter<'inp, CLex<'inp>> + Emitter<'inp, CLex<'inp>, Error = PErr>,
{
  pratt(
    held_lhs,
    held_rhs,
    held_fold_prefix,
    held_fold_infix,
    held_fold_postfix,
  )
  .with_cst_kinds(held_kinds)
  .parse_input(inp)
}

/// `cst_held_mark`'s program: each expression, then its `;`. Returns the era of a mark minted
/// after the last read and never spent, as [`items`] does.
fn held_mark<'inp, Ctx>(inp: &mut CIn<'inp, '_, Ctx>) -> Result<u64, PErr>
where
  Ctx: ParseContext<'inp, CLex<'inp>>,
  Ctx::Emitter: CstEmitter<'inp, CLex<'inp>> + Emitter<'inp, CLex<'inp>, Error = PErr>,
{
  loop {
    inp.skip_while(|t| t.is_trivia())?;
    if inp.peek_kind()?.is_none() {
      break;
    }
    held_expr(inp)?;
    inp.skip_while(|t| t.is_trivia())?;
    if inp
      .try_expect(|t| matches!(t.data(), CTok::Semi))?
      .is_none()
    {
      return Err(PErr);
    }
  }
  Ok(inp.cst_mark().era())
}

// ── The checks ──────────────────────────────────────────────────────────────────────────────

/// The failure arm of the per-iteration check, out of line so that the check itself is a compare
/// and a branch.
#[cold]
#[inline(never)]
fn rollbacks_mismatch(row: &str, expected: u64, got: u64) -> ! {
  panic!(
    "{row}: the parse recorded {got} truncating rollbacks where its program and its source make \
     {expected}. Its spends met another ledger than the one the row describes, so it measured \
     another spend."
  )
}

/// The check made once before the loop: the tree's text is the source, and the tree holds as many
/// nodes of the row's kind as the generator wrote.
fn check_tree(row: &str, src: &CstSource, tree: &GreenNodeData) {
  let text = tree.to_string();
  assert!(
    text == src.text,
    "{row}: the tree's text is not the source: {} bytes against {}. A lossless tree's text is \
     its source, so the parse covered something other than what the generator wrote.",
    text.len(),
    src.text.len(),
  );
  let nodes = count_nodes(tree, src.kind);
  assert!(
    nodes == src.nodes,
    "{row}: the tree holds {nodes} nodes of kind {}, where the generator wrote {}. The program \
     wrapped something other than what the row says it wraps.",
    src.kind,
    src.nodes,
  );
}

/// The nodes of `kind` in the tree.
fn count_nodes(root: &GreenNodeData, kind: u16) -> usize {
  let mut stack = vec![root];
  let mut found = 0;
  while let Some(node) = stack.pop() {
    if node.kind().0 == kind {
      found += 1;
    }
    for child in node.children() {
      if let NodeOrToken::Node(child) = child {
        stack.push(child);
      }
    }
  }
  found
}

// ── The registry ────────────────────────────────────────────────────────────────────────────

/// The one place a CST row's name is written, as `pratt_workloads!` is for the Pratt rows. A row
/// names its program, its source, and the truncating rollbacks a parse of it must record.
macro_rules! cst_workloads {
  ($($name:literal => $program:ident($src:expr, $rollbacks:expr)),* $(,)?) => {
    /// Every CST row, in the order the table above has them.
    pub const NAMES: &[&str] = &[$($name),*];

    /// Runs `iters` iterations of `name`, returning a checksum folded over every iteration, or
    /// `None` if the name is not in this table.
    pub fn run(name: &str, iters: u64) -> Option<usize> {
      match name {
        $(
          $name => {
            let src = $src;
            let rollbacks: u64 = $rollbacks;
            let text: &str = src.text.as_str();
            let profile = cst_profile();

            // The check, before the loop and in a scope of its own, so that it is a fixed cost
            // of the process and its tree is gone before the first measured iteration.
            {
              let (cst, parsed) = parse_lossless(
                text,
                (),
                Fatal::<PErr>::new(),
                profile,
                DefaultCache::<CLex<'_>>::default(),
                $program,
              );
              let got = parsed.expect(concat!($name, ": the fixture no longer parses"));
              if got != rollbacks {
                rollbacks_mismatch($name, rollbacks, got);
              }
              let (tree, _) = cst.finish(K_ROOT);
              let tree = tree.expect(concat!($name, ": the fixture's tree does not materialize"));
              check_tree($name, &src, &tree);
            }

            let mut acc = 0usize;
            for _ in 0..iters {
              let (cst, parsed) = parse_lossless(
                black_box(text),
                (),
                Fatal::<PErr>::new(),
                profile,
                DefaultCache::<CLex<'_>>::default(),
                $program,
              );
              let got = parsed.expect(concat!($name, ": the fixture no longer parses"));
              if got != rollbacks {
                rollbacks_mismatch($name, rollbacks, got);
              }
              let (tree, _) = cst.finish(K_ROOT);
              let tree = tree.expect(concat!($name, ": the fixture's tree does not materialize"));
              // The tree's length: the same every iteration and never zero, as
              // `ci/icount/measure.py` requires of what a row folds into its checksum.
              acc = acc.wrapping_add(black_box(usize::from(tree.text_len())));
            }
            Some(acc)
          }
        )*
        _ => None,
      }
    }
  };
}

cst_workloads! {
  "cst_no_rollback" => no_rollback(items_source(), 0),
  "cst_current_era" => current_era(items_source(), ONE_PER_OPERAND),
  "cst_held_mark" => held_mark(chains_source(), ONE_PER_OPERAND),
}
