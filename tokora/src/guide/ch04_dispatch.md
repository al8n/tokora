# 4. Deterministic choice

A Calc statement starts with `let`, `print`, or an integer. Choosing between alternatives
is where many combinator libraries reach for speculative "try each in order" choice; tokora
deliberately does not. Its choice shapes are **deterministic**: look at the next token's
[`Kind`](crate::Token::Kind) once, decide, and run exactly one branch. No branch is ever
half-run and taken back, so a dispatch failure is *committed* — the error cannot be lost to
backtracking, and its expected set is exact.

Three forms, one rule of decision:

- [`peek_then_choice`](crate::next::parse::ParseChoice::peek_then_choice) — you write the decision
  yourself as a function of a look ahead (any number of kinds to a branch, your own error);
- [`dispatch_on_kind`](crate::next::parse::ParseChoice::dispatch_on_kind) — the decision **is a
  static table**: `table[i]` is the first-token kind of branch `i`. On a miss, the
  [`UnexpectedToken`](crate::error::UnexpectedToken) carries the whole table as an
  `expected one of …` set ([`Expected::OneOf`](crate::utils::Expected)); at the end of the source
  it is [`UnexpectedEnd`](crate::error::UnexpectedEnd) instead. Use `peek_then_choice` when
  several kinds lead to one branch; the table is one kind per branch;
- [`next_select!`](crate::next_select) — the table is written **beside the patterns**, one arm per
  kind, and the token moves into its arm *by value*. It runs
  [`dispatch_take`](crate::next::combinator::dispatch_take), and the declining form
  [`next_try_select!`](crate::next_try_select) /
  [`try_dispatch_take`](crate::next::combinator::try_dispatch_take) returns
  [`Decline`](crate::next::ParseAttempt::Decline) for a token outside the table instead of
  failing.

## Who takes the token

[`dispatch_on_kind`](crate::next::parse::ParseChoice::dispatch_on_kind) looks at the token and
leaves it: the chosen branch is any [`ParseInput`](crate::next::ParseInput) and takes the token
itself. [`fused_dispatch_on_kind`](crate::next::parse::ParseTokenChoice::fused_dispatch_on_kind)
takes the token and hands it to the chosen arm, a function of the token and the input. Both fail in
the same way. Use the fused form where the arm wants the token it was chosen by, and the other one
where the branches are parsers of their own, used elsewhere too.

[`next_select!`](crate::next_select) is the fused form with the table moved next to the patterns.
Each arm is `kind => (span, pattern) => value`: the kinds *are* the table, so it is written once
instead of twice and cannot drift out of step with the arms; the token is taken and handed to the
arm **moved**, so an arm binds its payload (`Tok::Int(n)`) instead of matching it again. An arm
whose pattern is narrower than its kind gives the token back. That is a miss like any other: the
token stays, and the one form fails where the other declines. The kind expressions must be **const-promotable** (a unit variant or a `const`), because the
table is a `&'static [Kind]`; anything else fails at the call with `E0716`.

All three appear below, and the loop at the end asserts that they agree.

```rust
# use tokora::{Token as TokenT, logos::{self, Logos}};
# #[derive(Clone, Debug, Default, PartialEq)]
# struct LexError;
# impl From<()> for LexError { fn from(_: ()) -> Self { LexError } }
# #[derive(Debug, Clone, PartialEq, Logos)]
# #[logos(crate = logos, skip r"[ \t\r\n]+", error = LexError)]
# enum Tok {
#   #[regex(r"[0-9]+", |lex| lex.slice().parse::<i64>().map_err(|_| LexError))]
#   Int(i64),
#   #[token("let")] Let,
#   #[token("print")] Print,
#   #[regex(r"[A-Za-z_][A-Za-z0-9_]*")] Ident,
#   #[token("+")] Plus,
#   #[token("-")] Minus,
#   #[token("*")] Star,
#   #[token("/")] Slash,
#   #[token("^")] Caret,
#   #[token("=")] Assign,
#   #[token(";")] Semi,
#   #[token(",")] Comma,
#   #[token("(")] LParen,
#   #[token(")")] RParen,
# }
# #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
# enum TokKind { Int, Let, Print, Ident, Plus, Minus, Star, Slash, Caret, Assign, Semi, Comma, LParen, RParen }
# impl core::fmt::Display for TokKind {
#   fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
#     f.write_str(match self {
#       Self::Int => "integer", Self::Let => "`let`", Self::Print => "`print`",
#       Self::Ident => "identifier", Self::Plus => "`+`", Self::Minus => "`-`",
#       Self::Star => "`*`", Self::Slash => "`/`", Self::Caret => "`^`",
#       Self::Assign => "`=`", Self::Semi => "`;`", Self::Comma => "`,`",
#       Self::LParen => "`(`", Self::RParen => "`)`",
#     })
#   }
# }
# impl core::fmt::Display for Tok {
#   fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
#     match self {
#       Tok::Int(n) => write!(f, "{n}"),
#       other => core::fmt::Display::fmt(&other.kind(), f),
#     }
#   }
# }
# impl TokenT<'_> for Tok {
#   type Kind = TokKind;
#   type Error = LexError;
#   const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;
#   fn kind(&self) -> TokKind {
#     match self {
#       Tok::Int(_) => TokKind::Int, Tok::Let => TokKind::Let, Tok::Print => TokKind::Print,
#       Tok::Ident => TokKind::Ident, Tok::Plus => TokKind::Plus, Tok::Minus => TokKind::Minus,
#       Tok::Star => TokKind::Star, Tok::Slash => TokKind::Slash, Tok::Caret => TokKind::Caret,
#       Tok::Assign => TokKind::Assign, Tok::Semi => TokKind::Semi, Tok::Comma => TokKind::Comma,
#       Tok::LParen => TokKind::LParen, Tok::RParen => TokKind::RParen,
#     }
#   }
#   fn is_trivia(&self) -> bool { false }
# }
# type CalcLexer<'a> = tokora::next::lexer::logos::LogosLexer<'a, Tok>;
# use tokora::{
#   error::{Unclosed, UnexpectedEot, UnexpectedToken},
#   next::{Context, Fatal, FatalContext, Input, PResult},
# };
# #[derive(Debug, Clone, PartialEq)]
# enum CalcError { Lex, Unexpected, UnexpectedEnd }
# impl From<LexError> for CalcError { fn from(_: LexError) -> Self { CalcError::Lex } }
# impl<'a, T, K: Clone, S, G: ?Sized> From<UnexpectedToken<'a, T, K, S, G>> for CalcError {
#   fn from(_: UnexpectedToken<'a, T, K, S, G>) -> Self { CalcError::Unexpected }
# }
# impl<O, G: ?Sized, K: Clone + 'static> From<UnexpectedEot<O, G, K>> for CalcError {
#   fn from(_: UnexpectedEot<O, G, K>) -> Self { CalcError::UnexpectedEnd }
# }
# impl<D, S, G: ?Sized> From<Unclosed<D, S, G>> for CalcError {
#   fn from(_: Unclosed<D, S, G>) -> Self { CalcError::UnexpectedEnd }
# }
# trait Calc<'inp>: Context<'inp, Lexer = CalcLexer<'inp>, Error = CalcError> {}
# impl<'inp, C> Calc<'inp> for C where C: Context<'inp, Lexer = CalcLexer<'inp>, Error = CalcError> {}
# type Cx<'inp> = FatalContext<'inp, CalcLexer<'inp>, CalcError>;
use tokora::{
  SimpleSpan,
  next::{ParseInput, parse::{ParseChoice, ParseTokenChoice, parse}},
  span::Spanned,
};

/// Calc's statement AST (expressions stay integers until chapter 5).
#[derive(Debug, Clone, PartialEq)]
enum Stmt<'a> {
  Let(&'a str, i64),
  Print(Vec<i64>),
  Bare(i64),
}

# fn expect_int<'inp, C: Calc<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, i64, C> {
#   match inp.next()? {
#     Some(tok) => match tok.data {
#       Tok::Int(n) => Ok(n),
#       _ => Err(CalcError::Unexpected.into()),
#     },
#     None => Err(CalcError::UnexpectedEnd.into()),
#   }
# }
# fn expect_tok<'inp, C: Calc<'inp>>(
#   inp: &mut Input<'inp, C>,
#   pred: impl Fn(&Tok) -> bool,
# ) -> PResult<'inp, SimpleSpan, C> {
#   match inp.next()? {
#     Some(tok) if pred(&tok.data) => Ok(tok.span),
#     Some(_) => Err(CalcError::Unexpected.into()),
#     None => Err(CalcError::UnexpectedEnd.into()),
#   }
# }
// (Hidden here: `expect_int` and `expect_tok`, small helpers in chapter 2's style.
// `expect_tok` answers with the token's span.)

// ── The three branch parsers: the first token is still on the input. ──

fn stmt_let<'inp, C: Calc<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, Stmt<'inp>, C> {
  expect_tok(inp, |t| matches!(t, Tok::Let))?;
  let name = expect_tok(inp, |t| matches!(t, Tok::Ident))?;
  let name = inp.text(&name);
  expect_tok(inp, |t| matches!(t, Tok::Assign))?;
  let value = expect_int(inp)?;
  expect_tok(inp, |t| matches!(t, Tok::Semi))?;
  Ok(Stmt::Let(name, value))
}

fn stmt_print<'inp, C: Calc<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, Stmt<'inp>, C> {
  expect_tok(inp, |t| matches!(t, Tok::Print))?;
  let mut args = vec![expect_int(inp)?];
  while inp.try_expect(|t| matches!(t.data, Tok::Comma))?.is_some() {
    args.push(expect_int(inp)?);
  }
  expect_tok(inp, |t| matches!(t, Tok::Semi))?;
  Ok(Stmt::Print(args))
}

fn stmt_bare<'inp, C: Calc<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, Stmt<'inp>, C> {
  let value = expect_int(inp)?;
  expect_tok(inp, |t| matches!(t, Tok::Semi))?;
  Ok(Stmt::Bare(value))
}

/// `table[i]` names the first token of branch `i`.
fn parse_stmt<'inp, C: Calc<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, Stmt<'inp>, C> {
  static TABLE: [TokKind; 3] = [TokKind::Let, TokKind::Print, TokKind::Int];
  (stmt_let, stmt_print, stmt_bare)
    .dispatch_on_kind(&TABLE)
    .parse_input(inp)
}

let run = |src| parse::<Cx<'_>, _>(parse_stmt::<Cx<'_>>, src);
assert_eq!(run("print 1 , 2 ;"), Ok(Stmt::Print(vec![1, 2])));

// A committed failure: `;` is in no slot of the table, so the error carries the
// whole table as its expected set — `let`, `print`, or an integer.
assert!(run("; 1").is_err());

// ── The fused form: an arm is handed the token. ──

fn let_arm<'inp, C: Calc<'inp>>(
  _head: Spanned<Tok, SimpleSpan>, // the `let` keyword, already taken
  inp: &mut Input<'inp, C>,
) -> PResult<'inp, Stmt<'inp>, C> {
  let name = expect_tok(inp, |t| matches!(t, Tok::Ident))?;
  let name = inp.text(&name);
  expect_tok(inp, |t| matches!(t, Tok::Assign))?;
  let value = expect_int(inp)?;
  expect_tok(inp, |t| matches!(t, Tok::Semi))?;
  Ok(Stmt::Let(name, value))
}

fn print_arm<'inp, C: Calc<'inp>>(
  _head: Spanned<Tok, SimpleSpan>, // the `print` keyword
  inp: &mut Input<'inp, C>,
) -> PResult<'inp, Stmt<'inp>, C> {
  let mut args = vec![expect_int(inp)?];
  while inp.try_expect(|t| matches!(t.data, Tok::Comma))?.is_some() {
    args.push(expect_int(inp)?);
  }
  expect_tok(inp, |t| matches!(t, Tok::Semi))?;
  Ok(Stmt::Print(args))
}

fn bare_arm<'inp, C: Calc<'inp>>(
  head: Spanned<Tok, SimpleSpan>, // the integer itself — nothing to take again
  inp: &mut Input<'inp, C>,
) -> PResult<'inp, Stmt<'inp>, C> {
  let value = match head.data {
    Tok::Int(n) => n,
    _ => unreachable!("the table leads only integers here"),
  };
  expect_tok(inp, |t| matches!(t, Tok::Semi))?;
  Ok(Stmt::Bare(value))
}

fn parse_stmt_fused<'inp, C: Calc<'inp>>(
  inp: &mut Input<'inp, C>,
) -> PResult<'inp, Stmt<'inp>, C> {
  static TABLE: [TokKind; 3] = [TokKind::Let, TokKind::Print, TokKind::Int];
  (let_arm, print_arm, bare_arm)
    .fused_dispatch_on_kind(&TABLE)
    .parse_input(inp)
}

// ── The table beside the patterns. ──

/// What the token decided, with the span the arm was handed. `Tok::Int(n)` binds `n` **by
/// value** — the arm gets the token itself, not a borrow of it.
enum Head {
  Let(SimpleSpan),
  Print(SimpleSpan),
  Int(SimpleSpan, i64),
}

fn parse_stmt_select<'inp, C: Calc<'inp>>(
  inp: &mut Input<'inp, C>,
) -> PResult<'inp, Stmt<'inp>, C> {
  // No `static TABLE` beside this one: the three kinds in the first column *are* the
  // table, so it cannot fall out of step with the arms.
  let head = tokora::next_select!(inp, {
    TokKind::Let => (span, Tok::Let) => Head::Let(span),
    TokKind::Print => (span, Tok::Print) => Head::Print(span),
    TokKind::Int => (span, Tok::Int(n)) => Head::Int(span, n),
  })?;
  // The fused arms are used again, unchanged.
  match head {
    Head::Let(span) => let_arm(Spanned::new(span, Tok::Let), inp),
    Head::Print(span) => print_arm(Spanned::new(span, Tok::Print), inp),
    Head::Int(span, n) => bare_arm(Spanned::new(span, Tok::Int(n)), inp),
  }
}

// All three agree — on hits and on misses.
for src in ["let x = 7 ;", "print 1 , 2 ;", "42 ;", "; nope"] {
  let looked = run(src);
  let fused = parse::<Cx<'_>, _>(parse_stmt_fused::<Cx<'_>>, src);
  let selected = parse::<Cx<'_>, _>(parse_stmt_select::<Cx<'_>>, src);
  assert_eq!(looked, fused, "the forms differ on {src:?}");
  assert_eq!(looked, selected, "the forms differ on {src:?}");
}
```

Calc still evaluates nothing but bare integers. Chapter 5 replaces them with real
expressions. Next: [chapter 5](super::ch05_pratt).
