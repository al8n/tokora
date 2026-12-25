# 5. Expressions: Pratt parsing

Calc's statements are done; its expressions are still bare integers. Expression grammars are
the one place where plain recursive descent gets ugly: the textbook shape is one function per
precedence level (`expr → term → factor → atom`), so every new operator level costs another
function and another layer of calls, and right-associativity and prefix operators need
hand-written special cases at each rung.

**Pratt parsing** (precedence climbing) replaces the ladder of functions with a single loop
plus a table: each operator carries a *binding power*, and the loop keeps consuming operators
while their power clears the current floor. One loop, any number of levels, and a new operator
is a new table row rather than new code.

tokora has three Pratt drivers:

- **token-level** — [`Input::pratt`](crate::next::Input::pratt), used first in this chapter.
  The *token type itself* says what each token is, via [`PrattToken`](crate::token::PrattToken),
  and the folds turn tokens into tokens. This is the one to reach for when the expression's value
  is itself expressible as a token — a calculator that folds `1 + 2` into `Int(3)`.
- **AST-level** — the [`pratt`](crate::next::pratt::pratt) combinator. You give the parsers of the
  two sides and folds over *your own node type*, so the result is a tree. That is what a full
  Calc — whose expressions include variables, and so cannot fold to a number during the parse —
  would use.
- **flat** — [`flat`](crate::next::pratt::flat), in *The flat driver* below. One loop over the
  precedence machine, [`PrattResolver`](crate::next::pratt::PrattResolver), with operands from an
  operand parser of yours.

The first two recurse once for each pending operator, and differ only in what their folds are
handed. The flat driver keeps its pending operators on a stack of its own instead.

## The power ladder

| Syntax  | Position         | Associativity | Power |
|---------|------------------|---------------|-------|
| `+` `-` | infix            | left          | `1`   |
| `*` `/` | infix            | left          | `2`   |
| `-`     | prefix           | —             | `3`   |
| `^`     | infix            | **right**     | `4`   |

One rule carries the chapter's whole design, and one idiom is missing from it.

**Associativity is how strict the floor is, not a special case.** After a left-associative
operator the engine recurses with a floor that admits only powers *strictly greater* than the
operator's own, so an equal-power operator to the right does *not* clear the inner floor and
folds into the outer call instead — `10 / 2 / 5` groups as `(10 / 2) / 5`. A right-associative
operator recurses with a floor that admits its own power too, so the equal-power operator
*does* clear it and is consumed by the inner call: `2 ^ 3 ^ 2` groups as `2 ^ (3 ^ 2)` = 512.
You write [`PrattInfix::Left`](crate::next::pratt::PrattInfix) or `PrattInfix::Right`; picking the
strictness is the engine's job. Note what it never does: step to a neighbouring level. A
[`PrattPower`](crate::next::pratt::PrattPower) is only ever compared, so the rule holds at the ends
of the ladder, where `power ± 1` would have run out of room and silently swapped the two
behaviours.

**This surface has no grouping idiom.** The natural try is `(` as a *prefix* operator below the
floor and `)` as a *postfix* operator at the same power, so that a stray `)` is below the
top-level floor while one inside a group clears the group's. It does not close the group: a
static floor cannot say that a frame ends at its `)`, so the frame `(` opened goes on past it.
`2 * (1 + 2) + 3` would read as `2 * ((1 + 2) + 3)` and `-(1) + 2` as `-((1) + 2)`, and `(1))` and
`(1` would be accepted. Brackets belong in an operand parser, which the flat driver takes: see
*Grouping, in an operand parser* below.

## Binding powers are plain integers

`Power` defaults to `i64`, and tokora implements [`PrattPower`](crate::next::pratt::PrattPower) for
every standard integer type. Write `1`, `2`, `-1` and move on. A newtype is still welcome when
you want *named* levels and a type-checked ladder — the trait is public, and it asks for
nothing beyond `Default + Clone + Ord` — but nothing forces one on you.

## The shape of the folds

A fold is handed what it folds and the input, and answers with a `PResult`: an `Err` out of a fold
ends the expression. Mind the order of the arguments — the operator comes *last* for infix and
postfix but *first* for prefix:

```text
fn fold_prefix (operator, operand,                  inp) -> PResult<Spanned<Tok, Span>>
fn fold_infix  (left,     right,    infix_operator, inp) -> PResult<Spanned<Tok, Span>>
fn fold_postfix(operand,  operator,                 inp) -> PResult<Spanned<Tok, Span>>
```

## Calc's expression engine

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
# #[derive(Debug, Clone, PartialEq)]
# enum CalcError { Lex, Unexpected, UnexpectedEnd }
# use tokora::{
#   error::{NonAssociativeChain, UnexpectedEoLhs, UnexpectedEoRhs, UnexpectedEot, UnexpectedToken},
#   next::{Context, Failure, FatalContext, Input, PResult},
# };
# impl From<LexError> for CalcError { fn from(_: LexError) -> Self { CalcError::Lex } }
# impl<'a, T, K: Clone, S, G: ?Sized> From<UnexpectedToken<'a, T, K, S, G>> for CalcError {
#   fn from(_: UnexpectedToken<'a, T, K, S, G>) -> Self { CalcError::Unexpected }
# }
# impl<O, G: ?Sized, K: Clone + 'static> From<UnexpectedEot<O, G, K>> for CalcError {
#   fn from(_: UnexpectedEot<O, G, K>) -> Self { CalcError::UnexpectedEnd }
# }
# impl<O, G: ?Sized> From<UnexpectedEoLhs<O, G>> for CalcError {
#   fn from(_: UnexpectedEoLhs<O, G>) -> Self { CalcError::UnexpectedEnd }
# }
# impl<O, G: ?Sized> From<UnexpectedEoRhs<O, G>> for CalcError {
#   fn from(_: UnexpectedEoRhs<O, G>) -> Self { CalcError::UnexpectedEnd }
# }
# impl<O, G: ?Sized> From<NonAssociativeChain<O, G>> for CalcError {
#   fn from(_: NonAssociativeChain<O, G>) -> Self { CalcError::Unexpected }
# }
use tokora::{
  SimpleSpan,
  next::{
    parse::parse,
    pratt::{PrattInfix, PrattLHS, PrattRHS, PrattTable, Precedenced},
  },
  span::Spanned,
  token::PrattToken,
};

// ── The ladder. Plain `i64`s — no newtype, because `PrattPower` is implemented for the
//    integers. The default floor is `i64::default()` = 0, below every row.

const PREC_SUM: i64 = 1; //    + -
const PREC_PROD: i64 = 2; //   * /
const PREC_NEG: i64 = 3; //    unary -
const PREC_EXP: i64 = 4; //    ^

/// The table's marker.
struct Arith;
const ARITH: PrattTable<Arith, i64> = PrattTable::new();

// ── The table, written as an impl on the token: each token says what it is at each
//    position. `None` means "not part of an expression here", so the token is left on the
//    input — which is exactly how the engine knows to stop at `;` or `,`.

impl PrattToken<'_, Arith, i64> for Tok {
  fn try_pratt_lhs(&self) -> Option<PrattLHS<(), (), i64>> {
    Some(match self {
      Tok::Int(_) => PrattLHS::Operand(()),
      Tok::Minus => PrattLHS::Prefix(Precedenced::new((), PREC_NEG)),
      _ => return None,
    })
  }

  fn try_pratt_rhs(&self) -> Option<PrattRHS<(), (), (), (), i64>> {
    Some(match self {
      Tok::Plus => PrattRHS::Infix(Precedenced::new(PrattInfix::Left(()), PREC_SUM)),
      Tok::Minus => PrattRHS::Infix(Precedenced::new(PrattInfix::Left(()), PREC_SUM)),
      Tok::Star => PrattRHS::Infix(Precedenced::new(PrattInfix::Left(()), PREC_PROD)),
      Tok::Slash => PrattRHS::Infix(Precedenced::new(PrattInfix::Left(()), PREC_PROD)),
      // The one right-associative row in the table.
      Tok::Caret => PrattRHS::Infix(Precedenced::new(PrattInfix::Right(()), PREC_EXP)),
      _ => return None,
    })
  }
}

// ── The folds. The token-level driver folds tokens into tokens, so a computed value goes
//    back in as a `Tok::Int`.

type Cx<'inp> = FatalContext<'inp, CalcLexer<'inp>, CalcError>;
type Ir<'inp> = Input<'inp, Cx<'inp>>;
type Item = Spanned<Tok, SimpleSpan>;

fn fold_prefix<'inp>(op: Item, operand: Item, _: &mut Ir<'inp>) -> PResult<'inp, Item, Cx<'inp>> {
  match op.data {
    Tok::Minus => Ok(Spanned::new(op.span, Tok::Int(-int(operand)?))),
    _ => unreachable!("the table admits only `-` as a prefix"),
  }
}

fn fold_infix<'inp>(
  left: Item,
  right: Item,
  infix: Spanned<PrattInfix<Tok, Tok, Tok>, SimpleSpan>,
  _: &mut Ir<'inp>,
) -> PResult<'inp, Item, Cx<'inp>> {
  let span = left.span;
  let (l, r) = (int(left)?, int(right)?);
  // The associativity has already done its job in the engine; the fold just wants the token.
  let (PrattInfix::Left(op) | PrattInfix::Right(op) | PrattInfix::Neither(op)) = infix.data;
  let value = match op {
    Tok::Plus => l + r,
    Tok::Minus => l - r,
    Tok::Star => l * r,
    // The folds are fallible on purpose. A grown-up Calc would add a `DivByZero` variant
    // rather than reuse `Unexpected`, but the shape is the same.
    Tok::Slash => l.checked_div(r).ok_or(CalcError::Unexpected)?,
    Tok::Caret => u32::try_from(r)
      .ok()
      .and_then(|e| l.checked_pow(e))
      .ok_or(CalcError::Unexpected)?,
    _ => unreachable!("the table admits only the five arithmetic infixes"),
  };
  Ok(Spanned::new(span, Tok::Int(value)))
}

fn fold_postfix<'inp>(
  operand: Item,
  _close: Item,
  _: &mut Ir<'inp>,
) -> PResult<'inp, Item, Cx<'inp>> {
  Ok(operand) // The table has no postfix row, so this fold never runs.
}

/// Unwrap a folded operand back to its integer.
fn int(tok: Item) -> Result<i64, CalcError> {
  match tok.data {
    Tok::Int(n) => Ok(n),
    _ => Err(CalcError::Unexpected),
  }
}

// ── The entry point: one call, the whole expression grammar.

fn calc_expr<'inp>(inp: &mut Ir<'inp>) -> PResult<'inp, i64, Cx<'inp>> {
  let folded = inp.pratt(ARITH, fold_prefix, fold_infix, fold_postfix)?;
  // `Ok(None)` means the next token begins no expression at all.
  match folded {
    Some(tok) => Ok(int(tok)?),
    None => Err(CalcError::UnexpectedEnd.into()),
  }
}

let eval = |src| parse::<Cx<'_>, _>(calc_expr, src);

assert_eq!(eval("1 + 2 * 3"), Ok(7)); //     `*` outranks `+`       → 1 + (2 * 3)
assert_eq!(eval("10 / 2 / 5"), Ok(1)); //    `/` is left-assoc      → (10 / 2) / 5
assert_eq!(eval("2 ^ 3 ^ 2"), Ok(512)); //   `^` is RIGHT-assoc     → 2 ^ (3 ^ 2)
assert_eq!(eval("-1 + 2"), Ok(1)); //        unary `-` outranks `+` → (-1) + 2
assert_eq!(eval("-2 ^ 2"), Ok(-4)); //       `^` outranks unary `-` → -(2 ^ 2)

// Nothing here is expression-shaped: the engine takes nothing and says so.
assert_eq!(eval(";"), Err(Failure::Error(CalcError::UnexpectedEnd)));

// ── And it slots straight into the statement grammar. ──
# fn expect_tok<'inp>(inp: &mut Ir<'inp>, pred: impl Fn(&Tok) -> bool) -> PResult<'inp, SimpleSpan, Cx<'inp>> {
#   match inp.next()? {
#     Some(tok) if pred(&tok.data) => Ok(tok.span),
#     Some(_) => Err(CalcError::Unexpected.into()),
#     None => Err(CalcError::UnexpectedEnd.into()),
#   }
# }
// (Hidden here: `expect_tok`, chapter 2's one-token helper.)

fn parse_let<'inp>(inp: &mut Ir<'inp>) -> PResult<'inp, (&'inp str, i64), Cx<'inp>> {
  expect_tok(inp, |t| matches!(t, Tok::Let))?;
  let name = expect_tok(inp, |t| matches!(t, Tok::Ident))?;
  let name = inp.text(&name);
  expect_tok(inp, |t| matches!(t, Tok::Assign))?;
  // The engine stops at `;` by itself: `Semi` has no row, so `try_pratt_rhs` answers `None`
  // and the loop ends with the token still on the input.
  let value = calc_expr(inp)?;
  expect_tok(inp, |t| matches!(t, Tok::Semi))?;
  Ok((name, value))
}

let binding = parse::<Cx<'_>, _>(parse_let, "let x = -2 + 3 * 5 ;").unwrap();
assert_eq!(binding, ("x", 13));
```

## The flat driver

[`flat`](crate::next::pratt::flat) takes a [`PrattTable`](crate::next::pratt::PrattTable), which
reads the token's own [`PrattToken`](crate::token::PrattToken) rows, and an operand parser, any
[`TryParseInput`](crate::next::TryParseInput). The operand parser is asked first at every term, so
the table's left-hand rows need only the prefix operators. The driver is one loop over the machine,
so it takes no level of the nesting budget. With an allocator it recurses nowhere; with none,
`folding` over its default storage recurses on the native stack once for each four pending
operators. A grammar whose operand parser re-enters an expression bounds that itself, with
[`descend`](crate::next::Input::descend).

It has two adapters, and the rule for choosing between them is the one thing to know first:

- **[`parse_into`](crate::next::pratt::Flat::parse_into) to collect, and resolve later.** It tells a
  [`PrattHandler`](crate::next::pratt::PrattHandler) each operand and operator in written order and
  resolves nothing, so the expression is kept as it is written. A later pass, with the machine
  driven by hand, gives it its tree, and errors of meaning wait for that pass.
- **[`folding`](crate::next::pratt::Flat::folding) to evaluate as you parse.** Its reductions arrive
  in precedence order while the input is still being read, and a fold's `Err` ends the parse there.
  An evaluator fails early, at the operator, with no second pass, and nothing is stored to be
  walked again.
- **Driving the machine yourself** does what `folding` does, for an operator a table cannot
  classify.

A calculator over `i64` on `folding`, whose infix fold checks its arithmetic, refuses an overflow
at its operator:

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
# #[derive(Debug, Clone, PartialEq)]
# enum CalcError { Lex, Unexpected, UnexpectedEnd, Overflow(tokora::SimpleSpan) }
# use tokora::{
#   error::{NonAssociativeChain, UnexpectedEoLhs, UnexpectedEoRhs, UnexpectedEot, UnexpectedToken},
#   next::{Context, Failure, FatalContext, Input, PResult},
# };
# impl From<LexError> for CalcError { fn from(_: LexError) -> Self { CalcError::Lex } }
# impl<'a, T, K: Clone, S, G: ?Sized> From<UnexpectedToken<'a, T, K, S, G>> for CalcError {
#   fn from(_: UnexpectedToken<'a, T, K, S, G>) -> Self { CalcError::Unexpected }
# }
# impl<O, G: ?Sized, K: Clone + 'static> From<UnexpectedEot<O, G, K>> for CalcError {
#   fn from(_: UnexpectedEot<O, G, K>) -> Self { CalcError::UnexpectedEnd }
# }
# impl<O, G: ?Sized> From<UnexpectedEoLhs<O, G>> for CalcError {
#   fn from(_: UnexpectedEoLhs<O, G>) -> Self { CalcError::UnexpectedEnd }
# }
# impl<O, G: ?Sized> From<UnexpectedEoRhs<O, G>> for CalcError {
#   fn from(_: UnexpectedEoRhs<O, G>) -> Self { CalcError::UnexpectedEnd }
# }
# impl<O, G: ?Sized> From<NonAssociativeChain<O, G>> for CalcError {
#   fn from(_: NonAssociativeChain<O, G>) -> Self { CalcError::Unexpected }
# }
use tokora::{
  SimpleSpan,
  next::{
    ParseAttempt, ParseInput as _,
    parse::parse,
    pratt::{PrattInfix, PrattLHS, PrattRHS, PrattTable, Precedenced, flat},
  },
  span::Spanned,
  token::PrattToken,
};

type Cx<'a> = FatalContext<'a, CalcLexer<'a>, CalcError>;
type Ir<'a> = Input<'a, Cx<'a>>;
type Op = Spanned<Tok, SimpleSpan>;

/// The table's marker.
struct Arith;
const ARITH: PrattTable<Arith, i64> = PrattTable::new();

impl PrattToken<'_, Arith, i64> for Tok {
  fn try_pratt_lhs(&self) -> Option<PrattLHS<(), (), i64>> {
    match self {
      Tok::Minus => Some(PrattLHS::Prefix(Precedenced::new((), 3))),
      _ => None,
    }
  }

  fn try_pratt_rhs(&self) -> Option<PrattRHS<(), (), (), (), i64>> {
    Some(match self {
      Tok::Plus | Tok::Minus => PrattRHS::Infix(Precedenced::new(PrattInfix::Left(()), 1)),
      Tok::Star | Tok::Slash => PrattRHS::Infix(Precedenced::new(PrattInfix::Left(()), 2)),
      _ => return None,
    })
  }
}

// The operand parser: an integer literal, or a decline.
fn number<'a>(inp: &mut Ir<'a>) -> PResult<'a, ParseAttempt<i64>, Cx<'a>> {
  let literal = inp.try_expect(|t| matches!(t.data, Tok::Int(_)))?;
  Ok(match literal.map(|t| t.data) {
    Some(Tok::Int(n)) => ParseAttempt::Accept(n),
    _ => ParseAttempt::Decline,
  })
}

// Each fold is handed its operator's token, with the token's span.
fn negate<'a>(
  _: &mut Ir<'a>,
  operand: i64,
  operator: Precedenced<Op, i64>,
) -> PResult<'a, i64, Cx<'a>> {
  let span = operator.into_data().span;
  Ok(operand.checked_neg().ok_or(CalcError::Overflow(span))?)
}

fn arithmetic<'a>(
  _: &mut Ir<'a>,
  left: i64,
  right: i64,
  operator: Precedenced<PrattInfix<Op, Op, Op>, i64>,
) -> PResult<'a, i64, Cx<'a>> {
  let (PrattInfix::Left(op) | PrattInfix::Right(op) | PrattInfix::Neither(op)) =
    operator.into_data();
  let value = match op.data {
    Tok::Plus => left.checked_add(right),
    Tok::Minus => left.checked_sub(right),
    Tok::Star => left.checked_mul(right),
    // A division by zero is refused at its operator the same way.
    Tok::Slash => left.checked_div(right),
    _ => unreachable!("the table has no other infix row"),
  };
  Ok(value.ok_or(CalcError::Overflow(op.span))?)
}

// The table has no postfix row, so this fold never runs.
fn keep<'a>(_: &mut Ir<'a>, operand: i64, _: Precedenced<Op, i64>) -> PResult<'a, i64, Cx<'a>> {
  Ok(operand)
}

// The result, the token on the input after it, and how many items were lexed.
type Seen<'a> = (PResult<'a, i64, Cx<'a>>, Option<Tok>, usize);

fn evaluate<'a>(inp: &mut Ir<'a>) -> PResult<'a, Seen<'a>, Cx<'a>> {
  let value = flat(ARITH, number).folding(negate, arithmetic, keep).parse_input(inp);
  let lexed = inp.spent();
  let next = inp.try_expect(|_| true)?.map(|t| t.data);
  Ok((value, next, lexed))
}

let eval = |src| parse::<Cx<'_>, _>(evaluate, src).unwrap().0;
assert_eq!(eval("2 * 3 + 4"), Ok(10));
assert_eq!(eval("-2 * 3"), Ok(-6));

let source = "9223372036854775807 + 1 + )";
let (value, next, lexed) = parse::<Cx<'_>, _>(evaluate, source).unwrap();
// The overflow, at the first `+`, which spans 20..21.
assert_eq!(value, Err(Failure::Error(CalcError::Overflow(SimpleSpan::new(20, 21)))));
// The second `+` was read, which is how the driver learned that the first one's fold was due,
// and it was left on the input.
assert_eq!(next, Some(Tok::Plus));
// Four items were lexed, the number, `+`, `1` and `+`: the `)` never was.
assert_eq!(lexed, 4);

// The same source through `parse_into`, with `()` for a handler, which keeps nothing. The driver
// resolves no arithmetic, so it reads on to the `)` and reports the operand missing there: the
// overflow would wait for the pass that lowers the expression.
fn collect<'a>(inp: &mut Ir<'a>) -> PResult<'a, (), Cx<'a>> {
  flat(ARITH, number).parse_into(inp, &mut ())
}
assert_eq!(
  parse::<Cx<'_>, _>(collect, source),
  Err(Failure::Error(CalcError::UnexpectedEnd))
);
```

### Grouping, in an operand parser

A group is an operand. The operand parser takes the `(`, parses one expression, and takes the `)`
that closes it, so each group closes exactly its own. The driver recurses nowhere, so the operand
parser bounds the nesting itself, one level of the budget for each group, with
[`descend`](crate::next::Input::descend).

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
# #[derive(Debug, Clone, PartialEq)]
# enum CalcError { Lex, Unexpected, UnexpectedEnd }
# use tokora::{
#   error::{NonAssociativeChain, UnexpectedEoLhs, UnexpectedEoRhs, UnexpectedEot, UnexpectedToken},
#   next::{Context, Failure, FatalContext, Input, PResult},
# };
# impl From<LexError> for CalcError { fn from(_: LexError) -> Self { CalcError::Lex } }
# impl<'a, T, K: Clone, S, G: ?Sized> From<UnexpectedToken<'a, T, K, S, G>> for CalcError {
#   fn from(_: UnexpectedToken<'a, T, K, S, G>) -> Self { CalcError::Unexpected }
# }
# impl<O, G: ?Sized, K: Clone + 'static> From<UnexpectedEot<O, G, K>> for CalcError {
#   fn from(_: UnexpectedEot<O, G, K>) -> Self { CalcError::UnexpectedEnd }
# }
# impl<O, G: ?Sized> From<UnexpectedEoLhs<O, G>> for CalcError {
#   fn from(_: UnexpectedEoLhs<O, G>) -> Self { CalcError::UnexpectedEnd }
# }
# impl<O, G: ?Sized> From<UnexpectedEoRhs<O, G>> for CalcError {
#   fn from(_: UnexpectedEoRhs<O, G>) -> Self { CalcError::UnexpectedEnd }
# }
# impl<O, G: ?Sized> From<NonAssociativeChain<O, G>> for CalcError {
#   fn from(_: NonAssociativeChain<O, G>) -> Self { CalcError::Unexpected }
# }
# impl From<tokora::next::Halt> for CalcError { fn from(_: tokora::next::Halt) -> Self { CalcError::Unexpected } }
use tokora::{
  SimpleSpan,
  next::{
    ParseAttempt, ParseInput as _,
    parse::parse,
    pratt::{PrattInfix, PrattLHS, PrattRHS, PrattTable, Precedenced, flat},
  },
  span::Spanned,
  token::PrattToken,
};

type Cx<'a> = FatalContext<'a, CalcLexer<'a>, CalcError>;
type Ir<'a> = Input<'a, Cx<'a>>;
type Op = Spanned<Tok, SimpleSpan>;

/// The table's marker.
struct Calc;
const CALC: PrattTable<Calc, i64> = PrattTable::new();

impl PrattToken<'_, Calc, i64> for Tok {
  fn try_pratt_lhs(&self) -> Option<PrattLHS<(), (), i64>> {
    match self {
      Tok::Minus => Some(PrattLHS::Prefix(Precedenced::new((), 3))),
      _ => None,
    }
  }

  fn try_pratt_rhs(&self) -> Option<PrattRHS<(), (), (), (), i64>> {
    Some(match self {
      Tok::Plus | Tok::Minus => PrattRHS::Infix(Precedenced::new(PrattInfix::Left(()), 1)),
      Tok::Star => PrattRHS::Infix(Precedenced::new(PrattInfix::Left(()), 2)),
      _ => return None,
    })
  }
}

// An integer, or a group: `(`, one expression, and the `)` that closes it.
fn operand<'a>(inp: &mut Ir<'a>) -> PResult<'a, ParseAttempt<i64>, Cx<'a>> {
  if inp.try_expect(|t| matches!(t.data, Tok::LParen))?.is_some() {
    let value = inp.descend(expr)?;
    return match inp.try_expect(|t| matches!(t.data, Tok::RParen))? {
      Some(_) => Ok(ParseAttempt::Accept(value)),
      None => Err(CalcError::Unexpected.into()),
    };
  }
  let literal = inp.try_expect(|t| matches!(t.data, Tok::Int(_)))?;
  Ok(match literal.map(|t| t.data) {
    Some(Tok::Int(n)) => ParseAttempt::Accept(n),
    _ => ParseAttempt::Decline,
  })
}

fn negate<'a>(_: &mut Ir<'a>, operand: i64, _: Precedenced<Op, i64>) -> PResult<'a, i64, Cx<'a>> {
  Ok(-operand)
}

fn arithmetic<'a>(
  _: &mut Ir<'a>,
  left: i64,
  right: i64,
  operator: Precedenced<PrattInfix<Op, Op, Op>, i64>,
) -> PResult<'a, i64, Cx<'a>> {
  let (PrattInfix::Left(op) | PrattInfix::Right(op) | PrattInfix::Neither(op)) =
    operator.into_data();
  Ok(match op.data {
    Tok::Plus => left + right,
    Tok::Minus => left - right,
    Tok::Star => left * right,
    _ => unreachable!("the table has no other infix row"),
  })
}

// The table has no postfix row, so this fold never runs.
fn keep<'a>(_: &mut Ir<'a>, operand: i64, _: Precedenced<Op, i64>) -> PResult<'a, i64, Cx<'a>> {
  Ok(operand)
}

// One expression, for the whole input and for each group.
fn expr<'a>(inp: &mut Ir<'a>) -> PResult<'a, i64, Cx<'a>> {
  flat(CALC, operand).folding(negate, arithmetic, keep).parse_input(inp)
}

// The whole input: one expression, and nothing after it.
fn calc<'a>(inp: &mut Ir<'a>) -> PResult<'a, i64, Cx<'a>> {
  let value = expr(inp)?;
  match inp.try_expect(|_| true)? {
    Some(_) => Err(CalcError::Unexpected.into()),
    None => Ok(value),
  }
}

let eval = |src| parse::<Cx<'_>, _>(calc, src);
let wrong = Err(Failure::Error(CalcError::Unexpected));
assert_eq!(eval("2 * (1 + 2) + 3"), Ok(9));
assert_eq!(eval("-(1) + 2"), Ok(1));
// A `)` after a closed group closes nothing, and a group with no `)` is not closed.
assert_eq!(eval("(1))"), wrong);
assert_eq!(eval("(1"), wrong);
```

### What the flat driver promises

- **Each token is lexed once**, as far as the context's memory holds what was looked at: a token
  that the driver does not take is the next one that is read.
- **A stop ends the expression.** A budget, a lexer's own limit, a source that may go on, or a
  refused level comes back as [`Failure::Halt`](crate::next::Failure), never as a shorter
  expression.
- **More pending operators than there is room for is a stop too**,
  [`Halt::Operators`](crate::next::Halt), not an error of the grammar.
- **[`with_cst_kind`](crate::next::pratt::Flat::with_cst_kind) wraps each expression in one node.**
- **Each parse has a new stack for its pending operators.** Four lie on it without an allocation, and
  the memory for more comes from the context.
  [`with_stack`](crate::next::pratt::Flat::with_stack) gives the driver a storage of yours to keep,
  [`stack_in`](crate::next::pratt::Flat::stack_in) another allocator, and
  [`max_depth`](crate::next::pratt::Flat::max_depth) caps the pending operators.
  [`bare`](crate::next::pratt::Flat::bare) gives the machine up: `parse_into` then takes every
  operator the table names, with no floor, no refusal of a non-associative chain and no cap.
- **With an allocator, `folding` has no bound on depth of its own.** A caller whose value is dropped
  or walked by recursion sets one with `max_depth`.

## Recovery: an error node is a legal operand

Everything above stops at the first bad token. An editor cannot: it needs a tree for
`1 + ` — a line the user is halfway through typing — not an error message. The posture that
produces one is rust-analyzer's, and the typed driver supports it.

The rule that makes it work is a rule about the parser of the left side: **only a
[`Prefix`](crate::next::pratt::PrattLHS::Prefix) has to take what it names.** A prefix makes the
driver enter the expression again at the same place, so one that takes nothing would descend for
ever, and the driver stops it ([`Halt::Stuck`](crate::next::Halt)). An
[`Operand`](crate::next::pratt::PrattLHS::Operand) causes no recursion and no fold, so an operand
of no width costs nothing — and *that* is the licence an error node needs. Name an operand you did
not take, and the driver folds it like any other.

So the LHS channel, when no operand is there, reports the problem and hands back a hole:

```rust,ignore
// The recovery arm of the LHS channel. `other` is the head token kind, or `None` at end of
// input. Compiled and pinned in full — see the links below.
other => {
  let here = inp.here()?;
  inp.emit(SimpleSpan::new(here, here), Diag::ExpectedExpression)?;
  let mark = inp.cst_mark();
  if !in_recovery_set(other) {
    // Nothing can consume this token, so leaving it would hand the next cycle the same
    // input. Swallow exactly one — r-a's `err_and_bump`.
    inp.next()?;
  }
  inp.cst_start_at(mark, ERROR_EXPR);
  inp.cst_finish(ERROR_EXPR);
  Ok(PrattLHS::Operand(Expr::Error))
}
```

Two branches, and the *recovery set* chooses between them. A token some enclosing construct can
still use — `)`, an infix operator, end of input — is left in place, so the error node is
zero-width and the enclosing frame is handed the token it was waiting for. Anything else is
swallowed into a one-token error node, which is what guarantees the parse moves.

Deciding that by a look is safe because of the right side's own rule:
[`End`](crate::next::pratt::PrattRHS::End) gives back what the deciding read took, so a token this
expression declines is handed back untouched.

The same licence covers a case that has nothing to do with a *missing* operand. A token your
lexer accepts can still be one your AST cannot hold — a digit run whose value overflows the
integer type is the usual one, and no lexer regex rules it out, since the regex bounds a
literal's shape and not its magnitude. That conversion is the one step in an operand parser that
can fail on input nothing upstream is able to reject, and the answer is the same one: report,
return an error-node `Operand`, and let the fold complete. Here the node is as wide as the
offending text rather than zero or one token, because the text is real and the tree owes the
source every byte. An operand arm that panics instead gives back a parser that fails on input a
user can type, which is the property this whole posture exists to avoid.

The rest follows from the driver:

- **the fold completes over the hole.** `fold_infix` is called with `Expr::Error` on one side
  and returns a node like any other, so `1 + ` becomes `Bin(Add, Num(1), Error)` rather than an
  absence.
- **the loop continues.** After that fold the RHS loop takes another cycle, so `1 + + 2` parses
  to `((1 + <error>) + 2)` with **one** diagnostic — the second `+` is folded, not reported.
  This is where r-a and rustc part company: rustc propagates a `PResult` upward and abandons
  the enclosing production instead.
- **several diagnostics survive one parse.** Under a collecting emitter (`Verbose`),
  [`emit`](crate::next::Input::emit) answers `Ok` and the grammar keeps going; and when a
  production does have to give up, the ordinary `Err` that it returns leaves every diagnostic the
  expression had already made where it is.

That last point is what lets the two halves of the posture coexist. Recover in the parser of the
side that knows what to do; return `Err` where it does not — an unclosed group, say, whose extent
an operand parser cannot guess — and catch it at the nearest enclosing recovery point with
[`inplace_recover`](crate::next::ParseInput::inplace_recover), which goes on where the failed
parser stopped, not at the place where it began as
[`recover`](crate::next::ParseInput::recover) does.

### Where this posture stops

One class of failure stays outside it, and a grammar that recovers should know where the line is.
A **grammar** error becomes a hole and the parse goes on. A **stop** —
[`Failure::Halt`](crate::next::Failure): a budget, the depth of nesting, a lexer's limit, a source
that may go on — ends it. No recovery takes a stop, because a recovery takes errors, and a stop is
not one; a budget that a recovery point could swallow would not bound anything. A stop stays: every
read from then on gives it again, also after an `attempt` or a `look_ahead` that made nothing of
it. Only a parser that goes back by hand (a rollback, a restore, a session point) takes it back.

What a recovering entry point owes there is therefore not recovery but **not panicking**: hand
back what it has, and let the caller tell "this is your program" from "this is how far we got". The
result of the parse says which. If you build a tree alongside, a stopped parse leaves its tail
uncovered, so the tree has to come out through
[`finish_partial`](crate::next::cst::Cst::finish_partial), which covers that tail;
[`finish`](crate::next::cst::Cst::finish) refuses it, since for a parse that ran to the end an
uncovered gap is a bug in the grammar.

The whole grammar — with a lossless tree whose holes are real, sometimes zero-width, error
nodes — is
[`examples/expr_recovery.rs`](https://github.com/al8n/tokora/blob/main/tokora/examples/expr_recovery.rs),
pinned input by input in `tokora/tests/next/pratt_recovery.rs`. For recovery *between* constructs —
skipping to a sync point, counting holes — see [chapter 8](super::ch08_recovery).

## A floor of your own

[`pratt`](crate::next::Input::pratt) starts at `Power::default()`.
[`pratt_with_min_precedence`](crate::next::Input::pratt_with_min_precedence) lets you name the
floor instead — parse only what binds at least as tightly as some level and leave the rest to the
caller's loop.

Calc parses and evaluates real expressions now. Everything so far has been *deterministic*:
one look at the next token decides everything, and no parser ever un-does work. The next
chapter is about the cases where you genuinely must try something and be able to take it back.
Next: [chapter 6](super::ch06_backtracking).
