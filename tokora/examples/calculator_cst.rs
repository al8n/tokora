//! The lossless-CST twin of `calculator.rs`.
//!
//! The twin evaluates arithmetic with the **token-level** Pratt API
//! ([`Input::pratt`](tokora::next::Input::pratt)), which folds into synthetic tokens and is
//! documented CST-unsupported. So this twin uses the **typed** Pratt driver
//! ([`pratt`](tokora::next::pratt::pratt)) and its CST seam,
//! [`with_cst_kinds`](tokora::next::pratt::Pratt::with_cst_kinds): the driver holds one mark per
//! expression and wraps each fold in a node whose kind a classifier picks from the operator.
//! No evaluation happens — the lossless tree is the whole product, and the fold functions do
//! nothing but satisfy the driver.
//!
//! `1 + 2 * 3` materializes as `BinExpr[1, +, BinExpr[2, *, 3]]`: precedence and
//! associativity fall out of the driver, and every byte (whitespace included) round-trips.
//!
//! Run: `cargo run --example calculator_cst --features "std,logos,rowan"`

use tokora::rowan::{Language, NodeOrToken, SyntaxNode};
use tokora::{
  Token as TokenT,
  error::UnexpectedToken,
  logos::{self, Logos},
  next::{
    Context, CstEmitter, Fatal, Input, Limits, PResult, ParseInput,
    cst::{CstProfile, KindValidator, LosslessContext, parse_lossless},
    lexer::logos::LogosLexer,
    pratt::{PrattFoldOp, PrattInfix, PrattLHS, PrattPower, PrattRHS, Precedenced, pratt},
  },
};

// ── Lossless lexer ──────────────────────────────────────────────────────────────
//
// No `skip` rule: whitespace is a real trivia token. Tokens are fieldless — the tree keeps
// each number's source text, so there is nothing to parse into an `f64` here.

#[derive(Clone, Debug, Default, PartialEq)]
struct LexError;

impl From<()> for LexError {
  fn from(_: ()) -> Self {
    LexError
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Logos)]
#[logos(crate = logos, error = LexError)]
enum Token {
  #[regex(r"[ \t\r\n]+")]
  Whitespace,
  #[regex(r"[0-9]+(\.[0-9]+)?")]
  Num,
  #[token("+")]
  Plus,
  #[token("-")]
  Minus,
  #[token("*")]
  Star,
  #[token("/")]
  Slash,
  #[token("^")]
  Caret,
  #[token("(")]
  LParen,
  #[token(")")]
  RParen,
}

impl core::fmt::Display for Token {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    f.write_str(match self {
      Token::Whitespace => "whitespace",
      Token::Num => "number",
      Token::Plus => "+",
      Token::Minus => "-",
      Token::Star => "*",
      Token::Slash => "/",
      Token::Caret => "^",
      Token::LParen => "(",
      Token::RParen => ")",
    })
  }
}

impl TokenT<'_> for Token {
  type Kind = Token;
  type Error = LexError;

  const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;

  const SURFACES_TRIVIA: bool = true;

  fn kind(&self) -> Token {
    *self
  }
  fn is_trivia(&self) -> bool {
    matches!(self, Token::Whitespace)
  }
}

type CalcLexer<'a> = LogosLexer<'a, Token>;

/// What the productions ask of their context: its lexer, its error, and an emitter that writes a
/// tree.
trait CalcCx<'inp, E>:
  Context<
    'inp,
    Lexer = CalcLexer<'inp>,
    Error = E,
    Lang = (),
    Emitter: CstEmitter<'inp, CalcLexer<'inp>, E>,
  >
{
}
impl<'inp, E, C> CalcCx<'inp, E> for C where
  C: Context<
      'inp,
      Lexer = CalcLexer<'inp>,
      Error = E,
      Lang = (),
      Emitter: CstEmitter<'inp, CalcLexer<'inp>, E>,
    >
{
}

type Cx<'inp> = LosslessContext<'inp, CalcLexer<'inp>, CalcError, Fatal>;

// ── Error ───────────────────────────────────────────────────────────────────────

#[derive(Debug)]
enum CalcError {
  Lex,
  UnexpectedToken,
  UnexpectedEot,
}

impl From<LexError> for CalcError {
  fn from(_: LexError) -> Self {
    CalcError::Lex
  }
}

impl<'a, T, K: Clone, S, G: ?Sized> From<UnexpectedToken<'a, T, K, S, G>> for CalcError {
  fn from(_: UnexpectedToken<'a, T, K, S, G>) -> Self {
    CalcError::UnexpectedToken
  }
}

// The typed pratt driver's stalled-report exits: a report the driver acted on that consumed
// nothing is a grammar bug, surfaced as the terminal end-of-expression error for the channel
// that broke the contract — the LHS one for a prefix report, the RHS one for an infix/postfix
// report — rather than ending the expression with a silent `Ok`.
impl<O, Lang: ?Sized, Set: Clone + 'static> From<tokora::error::UnexpectedEoLhs<O, Lang, Set>>
  for CalcError
{
  fn from(_: tokora::error::UnexpectedEoLhs<O, Lang, Set>) -> Self {
    CalcError::UnexpectedEot
  }
}

impl<O, Lang: ?Sized, Set: Clone + 'static> From<tokora::error::UnexpectedEoRhs<O, Lang, Set>>
  for CalcError
{
  fn from(_: tokora::error::UnexpectedEoRhs<O, Lang, Set>) -> Self {
    CalcError::UnexpectedEot
  }
}

impl<O, Lang: ?Sized> From<tokora::error::NonAssociativeChain<O, Lang>> for CalcError {
  fn from(_: tokora::error::NonAssociativeChain<O, Lang>) -> Self {
    CalcError::UnexpectedEot
  }
}

// ── Unified syntax-kind space ─────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u16)]
enum SyntaxKind {
  // Token images.
  Whitespace,
  Num,
  Plus,
  Minus,
  Star,
  Slash,
  Caret,
  LParen,
  RParen,
  // Node kinds.
  BinExpr,
  PrefixExpr,
  // Bookkeeping.
  Error,
  Gap,
  Root,
}
type K = SyntaxKind;

impl SyntaxKind {
  const fn raw(self) -> u16 {
    self as u16
  }
}

fn map_token(tok: <Token as TokenT<'_>>::Kind, _: &str) -> u16 {
  (match tok {
    Token::Whitespace => K::Whitespace,
    Token::Num => K::Num,
    Token::Plus => K::Plus,
    Token::Minus => K::Minus,
    Token::Star => K::Star,
    Token::Slash => K::Slash,
    Token::Caret => K::Caret,
    Token::LParen => K::LParen,
    Token::RParen => K::RParen,
  }) as u16
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum CalcLang {}

impl Language for CalcLang {
  type Kind = SyntaxKind;

  fn kind_from_raw(raw: tokora::rowan::SyntaxKind) -> SyntaxKind {
    const KINDS: [SyntaxKind; 14] = [
      K::Whitespace,
      K::Num,
      K::Plus,
      K::Minus,
      K::Star,
      K::Slash,
      K::Caret,
      K::LParen,
      K::RParen,
      K::BinExpr,
      K::PrefixExpr,
      K::Error,
      K::Gap,
      K::Root,
    ];
    KINDS[raw.0 as usize]
  }

  fn kind_to_raw(kind: SyntaxKind) -> tokora::rowan::SyntaxKind {
    tokora::rowan::SyntaxKind(kind as u16)
  }
}

// ── Binding powers ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Power(i32);

impl PrattPower for Power {}

const PREC_SUM: Power = Power(1); // + -
const PREC_PROD: Power = Power(2); // * /
const PREC_NEG: Power = Power(3); // unary -
const PREC_EXP: Power = Power(4); // ^ (right-assoc)

// ── Pratt parse functions ─────────────────────────────────────────────────────────
//
// Named functions (not closures) satisfy the higher-rank lifetime bounds the driver
// requires. `O = ()` throughout: no value is computed, so operands and folds carry the unit
// type and the tree — built by the driver's CST seam — is the sole result.

type CalcIn<'inp, Ctx> = Input<'inp, Ctx>;

/// Left-hand side: an operand (number, or a parenthesized sub-expression) or a prefix `-`.
/// Skips leading trivia first, so the whitespace is committed and kept.
fn parse_lhs<'inp, Ctx: CalcCx<'inp, CalcError>>(
  inp: &mut CalcIn<'inp, Ctx>,
) -> PResult<'inp, PrattLHS<(), (), Power>, Ctx> {
  inp.skip_while(|t| t.is_trivia())?;
  match inp.next()? {
    None => Err(CalcError::UnexpectedEot.into()),
    Some(tok) => match tok.data {
      Token::Num => Ok(PrattLHS::Operand(())),
      Token::Minus => Ok(PrattLHS::Prefix(Precedenced::new((), PREC_NEG))),
      // Grouping: `(` expr `)`. The parens land as bare tokens inside whatever node later
      // wraps this operand; the inner expression parses with a fresh precedence floor.
      Token::LParen => {
        parse_expr(inp)?;
        inp.skip_while(|t| t.is_trivia())?;
        match inp.try_expect(|t| matches!(t.data.kind(), Token::RParen))? {
          Some(_) => Ok(PrattLHS::Operand(())),
          None => Err(CalcError::UnexpectedToken.into()),
        }
      }
      _ => Err(CalcError::UnexpectedToken.into()),
    },
  }
}

/// Right-hand side: an infix operator, or the end of the expression.
fn parse_rhs<'inp, Ctx: CalcCx<'inp, CalcError>>(
  inp: &mut CalcIn<'inp, Ctx>,
) -> PResult<'inp, PrattRHS<(), (), (), (), Power>, Ctx> {
  inp.skip_while(|t| t.is_trivia())?;
  match inp.next()? {
    None => Ok(PrattRHS::End),
    Some(tok) => Ok(match tok.data {
      Token::Plus | Token::Minus => {
        PrattRHS::Infix(Precedenced::new(PrattInfix::Left(()), PREC_SUM))
      }
      Token::Star | Token::Slash => {
        PrattRHS::Infix(Precedenced::new(PrattInfix::Left(()), PREC_PROD))
      }
      Token::Caret => PrattRHS::Infix(Precedenced::new(PrattInfix::Right(()), PREC_EXP)),
      // Not an operator (a `)`, or an operand): end here; the driver rolls it back.
      _ => PrattRHS::End,
    }),
  }
}

fn fold_prefix<'inp, Ctx: CalcCx<'inp, CalcError>>(
  _inp: &mut CalcIn<'inp, Ctx>,
  _operand: (),
  _op: Precedenced<(), Power>,
) -> PResult<'inp, (), Ctx> {
  Ok(()) // the tree records the fold; there is no value to build
}

fn fold_infix<'inp, Ctx: CalcCx<'inp, CalcError>>(
  _inp: &mut CalcIn<'inp, Ctx>,
  _left: (),
  _right: (),
  _op: Precedenced<PrattInfix<(), (), ()>, Power>,
) -> PResult<'inp, (), Ctx> {
  Ok(())
}

fn fold_postfix<'inp, Ctx: CalcCx<'inp, CalcError>>(
  _inp: &mut CalcIn<'inp, Ctx>,
  _operand: (),
  _op: Precedenced<(), Power>,
) -> PResult<'inp, (), Ctx> {
  Ok(()) // this grammar declares no postfix operator, so nothing folds here
}

/// The CST seam: each fold's operator picks the node kind that wraps the folded region. This
/// grammar has no postfix operator, so that arm records nothing.
fn calc_kinds(op: PrattFoldOp<'_, (), (), (), (), ()>) -> Option<u16> {
  match op {
    PrattFoldOp::Prefix(_) => Some(K::PrefixExpr.raw()),
    PrattFoldOp::Infix(_) => Some(K::BinExpr.raw()),
    PrattFoldOp::Postfix(_) => None,
  }
}

/// One full expression through the typed Pratt driver, with the CST seam configured.
fn parse_expr<'inp, Ctx: CalcCx<'inp, CalcError>>(
  inp: &mut CalcIn<'inp, Ctx>,
) -> PResult<'inp, (), Ctx> {
  pratt(parse_lhs, parse_rhs, fold_prefix, fold_infix, fold_postfix)
    .with_cst_kinds(calc_kinds)
    .parse_input(inp)
}

/// Top-level: leading trivia, one expression, trailing trivia — every byte committed, so the
/// round trip holds. The trivia at the edges commits at depth 0, under the synthetic `Root`.
fn program<'inp, Ctx: CalcCx<'inp, CalcError>>(
  inp: &mut CalcIn<'inp, Ctx>,
) -> PResult<'inp, (), Ctx> {
  inp.skip_while(|t| t.is_trivia())?;
  parse_expr(inp)?;
  inp.skip_while(|t| t.is_trivia())?;
  Ok(())
}

// ── Tree building + dump ────────────────────────────────────────────────────────

fn parse_to_tree(src: &str) -> SyntaxNode<CalcLang> {
  // The dialect's kind space, stated once: the mapper, the predicate that decides which raw
  // u16s this language can name (every discriminant up to and including `Root`), and the two
  // kinds the sink synthesizes on its own behalf.
  let profile = CstProfile::new(
    map_token,
    KindValidator::new(|kind| kind <= K::Root.raw()),
    K::Error.raw(),
    K::Gap.raw(),
  );

  // `parse_lossless` mints the sink from `src` itself: the buffer the parse reads and the
  // buffer the tree's text is sliced out of are the same argument of the same call. The second
  // argument is the lexer's `State`: `LogosLexer` inherits logos' `Extras`, which this grammar
  // leaves at `()`. Spell the unit literal rather than `Default::default()` — the latter is a
  // `clippy::unit_arg` and reads as though a state were being configured.
  let (cst, parsed) =
    parse_lossless::<Cx<'_>, _, _>(src, (), Fatal, profile, Limits::DEFAULT, program);
  parsed.expect("parse succeeds");
  let (green, _emitter) = cst.finish(K::Root.raw());
  SyntaxNode::<CalcLang>::new_root(green.expect("well-formed tree"))
}

fn dump(node: &SyntaxNode<CalcLang>, depth: usize, out: &mut String) {
  use core::fmt::Write as _;
  let _ = writeln!(out, "{:indent$}{:?}", "", node.kind(), indent = depth * 2);
  for child in node.children_with_tokens() {
    match child {
      NodeOrToken::Node(n) => dump(&n, depth + 1, out),
      NodeOrToken::Token(t) => {
        let _ = writeln!(
          out,
          "{:indent$}{:?} {:?}",
          "",
          t.kind(),
          t.text(),
          indent = (depth + 1) * 2
        );
      }
    }
  }
}

// ── Main ────────────────────────────────────────────────────────────────────────

fn main() {
  // The same inputs as the twin — parsed to a tree, not evaluated. Each round-trips.
  let cases = [
    "1 + 2 * 3",
    "(1 + 2) * 3",
    "2 ^ 3 ^ 2",
    "-2 ^ 2",
    "10 / 2 / 5",
  ];
  for src in cases {
    let tree = parse_to_tree(src);
    assert_eq!(tree.text().to_string(), src, "round trip for `{src}`");
    println!(
      "round-trip ok: {src:12} -> {} bin/prefix nodes",
      tree.descendants().filter(is_expr_node).count()
    );
  }

  // A detailed look at one input: the precedence nesting is the tree's shape.
  let src = "1 + 2 * 3";
  let tree = parse_to_tree(src);
  println!("\n{src}\n");
  let mut out = String::new();
  dump(&tree, 0, &mut out);
  print!("{out}");

  // One typed traversal: the outermost BinExpr and its operator token; then a node count.
  let outer = tree
    .children()
    .find(|n| n.kind() == SyntaxKind::BinExpr)
    .expect("a top-level binary expression");
  let op = outer
    .children_with_tokens()
    .filter_map(|el| el.into_token())
    .find(|t| {
      matches!(
        t.kind(),
        SyntaxKind::Plus
          | SyntaxKind::Minus
          | SyntaxKind::Star
          | SyntaxKind::Slash
          | SyntaxKind::Caret
      )
    })
    .expect("the operator token");
  let bins = tree
    .descendants()
    .filter(|n| n.kind() == SyntaxKind::BinExpr)
    .count();
  println!(
    "\noutermost operator: {:?};  {bins} BinExpr node(s)",
    op.text()
  );

  assert_eq!(op.text(), "+");
  assert_eq!(bins, 2); // (1 + …) and (2 * 3)
  println!("All assertions passed.");
}

fn is_expr_node(n: &SyntaxNode<CalcLang>) -> bool {
  matches!(n.kind(), SyntaxKind::BinExpr | SyntaxKind::PrefixExpr)
}

#[cfg(test)]
mod tests {
  #[test]
  fn test_example() {
    super::main();
  }
}
