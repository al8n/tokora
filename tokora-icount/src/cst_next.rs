//! The rows of `cst_rows.rs` over the trees of `tokora::next`: the same sources and the same
//! programs. The build script picks this file if the sibling `tokora/` has them.

use std::hint::black_box;

use tokora::{
  ScanLookahead, Token,
  logos::{self, Logos},
  next::{
    Context, CstEmitter, Fatal, Input, Limits, PResult, ParseInput,
    cst::{CstProfile, KindValidator, LosslessContext, MAX_TREE_DEPTH, parse_lossless},
    lexer::logos::LogosLexer,
    pratt::{PrattFoldOp, PrattInfix, PrattLHS, PrattRHS, Precedenced, pratt},
  },
  rowan::{GreenNodeData, NodeOrToken},
};

use crate::pratt_fixture::PErr;

/// Integers, one operator, a terminator, and blanks as tokens.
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

const K_SPACE: u16 = 0;
const K_INT: u16 = 1;
const K_PLUS: u16 = 2;
const K_SEMI: u16 = 3;
const K_ITEM: u16 = 4;
const K_BIN: u16 = 5;
const K_ERROR: u16 = 6;
const K_GAP: u16 = 7;
const K_ROOT: u16 = 8;

fn cst_profile() -> CstProfile<CTok> {
  let kind_of = |token, _: &str| match token {
    CTok::Space => K_SPACE,
    CTok::Int => K_INT,
    CTok::Plus => K_PLUS,
    CTok::Semi => K_SEMI,
  };
  let validator = KindValidator::new(|kind| kind <= K_ROOT);
  CstProfile::new(kind_of, validator, K_ERROR, K_GAP)
}

const OPERANDS: usize = 4096;
const CHAIN: usize = 512;
const CHAINS: usize = OPERANDS / CHAIN;
/// How often a program goes back over something that it had taken: never, or once for each operand.
const NEVER: u64 = 0;
const ONE_PER_OPERAND: u64 = OPERANDS as u64;

const _: () = assert!(CHAINS * CHAIN == OPERANDS && CHAIN <= MAX_TREE_DEPTH);

struct CstSource {
  text: String,
  /// The kind that the program makes nodes of, and how many.
  kind: u16,
  nodes: usize,
}

fn items_source() -> CstSource {
  let mut text = vec!["1"; OPERANDS].join(" ");
  text.push('\n');
  CstSource {
    text,
    kind: K_ITEM,
    nodes: OPERANDS,
  }
}

fn chains_source() -> CstSource {
  let mut chain = vec!["1"; CHAIN].join(" + ");
  chain.push_str(" ;\n");
  CstSource {
    text: chain.repeat(CHAINS),
    kind: K_BIN,
    nodes: CHAINS * (CHAIN - 1),
  }
}

type C<'a> = LosslessContext<'a, LogosLexer<'a, CTok>, PErr, Fatal>;

/// A grammar's context: this row's own, or any that has nodes.
trait Cx<'a>:
  Context<
    'a,
    Lexer = LogosLexer<'a, CTok>,
    Error = PErr,
    Lang = (),
    Emitter: CstEmitter<'a, LogosLexer<'a, CTok>, PErr>,
  >
{
}
impl<'a, C> Cx<'a> for C where
  C: Context<
      'a,
      Lexer = LogosLexer<'a, CTok>,
      Error = PErr,
      Lang = (),
      Emitter: CstEmitter<'a, LogosLexer<'a, CTok>, PErr>,
    >
{
}

fn trivia<'a, C: Cx<'a>>(inp: &mut Input<'a, C>) -> PResult<'a, (), C> {
  inp.skip_while(|token| token.data.is_trivia()).map(drop)
}

fn one<'a, C: Cx<'a>>(inp: &mut Input<'a, C>, kind: CTok) -> PResult<'a, (), C> {
  match inp.try_expect(|token| *token.data == kind)? {
    Some(_) => Ok(()),
    None => Err(PErr.into()),
  }
}

fn no_rollback<'a, C: Cx<'a>>(inp: &mut Input<'a, C>) -> PResult<'a, u64, C> {
  items::<C, false>(inp)
}

fn current_era<'a, C: Cx<'a>>(inp: &mut Input<'a, C>) -> PResult<'a, u64, C> {
  items::<C, true>(inp)
}

/// One node for each integer, from a mark in front of it; with `LOOK_AHEAD` behind a look that takes
/// it and gives it back.
fn items<'a, C: Cx<'a>, const LOOK_AHEAD: bool>(inp: &mut Input<'a, C>) -> PResult<'a, u64, C> {
  loop {
    trivia(inp)?;
    if inp.is_end()? {
      return Ok(inp.cst_mark().era());
    }
    if LOOK_AHEAD {
      let after = inp.look_ahead(|inp| {
        inp.try_expect(|_| true)?;
        inp.peek()
      })?;
      if after != Some(CTok::Space) {
        return Err(PErr.into());
      }
    }
    let mark = inp.cst_mark();
    one(inp, CTok::Int)?;
    inp.cst_start_at(mark, K_ITEM);
    inp.cst_finish(K_ITEM);
  }
}

fn held_lhs<'a, C: Cx<'a>>(inp: &mut Input<'a, C>) -> PResult<'a, PrattLHS<(), (), i64>, C> {
  trivia(inp)?;
  one(inp, CTok::Int)?;
  Ok(PrattLHS::Operand(()))
}

fn held_rhs<'a, C: Cx<'a>>(
  inp: &mut Input<'a, C>,
) -> PResult<'a, PrattRHS<(), (), (), (), i64>, C> {
  trivia(inp)?;
  let plus = inp.next()?.is_some_and(|token| token.data == CTok::Plus);
  Ok(if plus {
    PrattRHS::Infix(Precedenced::new(PrattInfix::Left(()), 1))
  } else {
    PrattRHS::End
  })
}

fn held_kinds(op: PrattFoldOp<'_, (), (), (), (), ()>) -> Option<u16> {
  matches!(op, PrattFoldOp::Infix(_)).then_some(K_BIN)
}

/// Chains of sums, each of which holds its first mark until its last operand was read.
fn held_mark<'a, C: Cx<'a>>(inp: &mut Input<'a, C>) -> PResult<'a, u64, C> {
  loop {
    trivia(inp)?;
    if inp.is_end()? {
      return Ok(inp.cst_mark().era());
    }
    pratt(
      held_lhs,
      held_rhs,
      |_: &mut Input<'a, C>, _: (), _: Precedenced<(), i64>| Ok(()),
      |_: &mut Input<'a, C>, _: (), _: (), _: Precedenced<PrattInfix<(), (), ()>, i64>| Ok(()),
      |_: &mut Input<'a, C>, _: (), _: Precedenced<(), i64>| Ok(()),
    )
    .with_cst_kinds(held_kinds)
    .parse_input(inp)?;
    trivia(inp)?;
    one(inp, CTok::Semi)?;
  }
}

fn check_tree(row: &str, source: &CstSource, tree: &GreenNodeData) {
  assert_eq!(
    tree.to_string(),
    source.text,
    "{row}: the tree's text is its source"
  );
  let nodes = count_nodes(tree, source.kind);
  assert_eq!(
    nodes, source.nodes,
    "{row}: the nodes that its program makes"
  );
}

fn count_nodes(root: &GreenNodeData, kind: u16) -> usize {
  let mut stack = vec![root];
  let mut found = 0;
  while let Some(node) = stack.pop() {
    found += usize::from(node.kind().0 == kind);
    let nodes = node.children().filter_map(NodeOrToken::into_node);
    stack.extend(nodes);
  }
  found
}

macro_rules! rows {
  ($($name:literal => $program:ident($source:expr, $rollbacks:expr)),* $(,)?) => {
    pub const NAMES: &[&str] = &[$($name),*];

    pub fn run(name: &str, iters: u64) -> Option<usize> {
      match name {
        $($name => {
          let source = $source;
          let profile = cst_profile();
          let tree = |text: &str| {
            let (cst, out) =
              parse_lossless::<C<'_>, _, _>(text, (), Fatal, profile, Limits::DEFAULT, $program);
            assert_eq!(out, Ok($rollbacks), "{}: another program than its row says", $name);
            cst.finish(K_ROOT).0.expect("a tree")
          };
          check_tree($name, &source, &tree(&source.text));
          let mut acc = 0usize;
          for _ in 0..iters {
            let tree = tree(black_box(source.text.as_str()));
            acc = acc.wrapping_add(black_box(usize::from(tree.text_len())));
          }
          Some(acc)
        })*
        _ => None,
      }
    }
  };
}

rows! {
  "cst_no_rollback" => no_rollback(items_source(), NEVER),
  "cst_current_era" => current_era(items_source(), ONE_PER_OPERAND),
  "cst_held_mark" => held_mark(chains_source(), ONE_PER_OPERAND),
}
