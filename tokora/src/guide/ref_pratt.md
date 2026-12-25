# Reference: Pratt (precedence) parsing

[Chapter 5](super::ch05_pratt) *teaches* Pratt parsing — one loop plus a precedence table in
place of the recursive-descent ladder — and works a calculator end to end. This chapter is the
**catalog**: every type, trait, method, and error in the Pratt surface, each with its real
signature and a compact compiling use. Reach here to look an item up; reach for
[chapter 5](super::ch05_pratt) (token-level) and [chapter 15](super::ch15_c_expression_example)
(AST-level) for the guided builds.

## Two surfaces, one engine

tokora has Pratt parsing at two altitudes. Both run the same precedence-climbing loop; they differ
only in what the folds are handed.

| | **Token-level** | **AST-level** |
|---|---|---|
| Entry | [`Input::pratt`](crate::next::Input::pratt) / [`pratt_with_min_precedence`](crate::next::Input::pratt_with_min_precedence) | [`pratt`](crate::next::pratt::pratt) → [`Pratt`](crate::next::pratt::Pratt) |
| Classifier | [`PrattToken`](crate::token::PrattToken) on the token type | the parsers of the two sides |
| Fold currency | `Spanned<Token, Span>` | your node type `O` |
| Result | `Option<Spanned<Token, Span>>` | `O` |
| CST | unsupported (tokens of its own) | [`with_cst_kinds`](crate::next::pratt::Pratt::with_cst_kinds) |
| Worked example | [ch05](super::ch05_pratt) | [ch15](super::ch15_c_expression_example) |

Reach for the token-level one when an expression's value is itself a token — a calculator that
folds `1 + 2` into `Int(3)`. Reach for the AST-level one when the result is a tree of your own.

Both recurse once for each pending operator. A third driver, [`flat`](crate::next::pratt::flat),
keeps them on a stack of its own instead: see [Flat driver](#flat-driver).

A fold is handed what it folds and the input, and answers a `PResult`; an `Err` out of a fold ends
the expression. An error type covers what an expression can find wrong: an operator without an
operand ([`UnexpectedEoLhs`](crate::error::UnexpectedEoLhs),
[`UnexpectedEoRhs`](crate::error::UnexpectedEoRhs)) and two operators that do not associate
([`NonAssociativeChain`](crate::error::NonAssociativeChain)).

---

## Binding power: `PrattPower`

The precedence of an operator: an ordered level, and nothing else. The engine only ever *compares*
two powers, so anything `Default + Clone + Ord` can be a ladder. tokora implements it for every
standard integer type, so a plain `i64` — the default — works with no newtype. Implement it
yourself when you want *named* levels and a type-checked ladder.

<!-- api-digest: PrattPower @ next/pratt/types.rs; complete -->
```text
trait PrattPower: Default + Clone + Ord {}
```

```rust
use tokora::next::pratt::PrattPower;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Prec(i32);
impl PrattPower for Prec {}

const PREC_SUM: Prec = Prec(1);
const PREC_PROD: Prec = Prec(2);
// Only the relative order carries meaning; the numbers themselves never get arithmetic done
// to them, so gaps in the ladder are free and its extremes are not special.
assert!(PREC_PROD > PREC_SUM);
assert_eq!(Prec::default(), Prec(0));
```

### Associativity is how strict the floor is

Associativity is not a special case in the loop — it is how strictly the engine compares the
next operator's power against the current one when it recurses into the right operand. This
table is the whole rule:

| Written | Right operand admits | Effect |
|---|---|---|
| [`PrattInfix::Left`](crate::next::pratt::PrattInfix) | powers `> power` | equal-power operator to the right folds into the *outer* call → `a - b - c` = `(a - b) - c` |
| [`PrattInfix::Right`](crate::next::pratt::PrattInfix) | powers `>= power` | equal-power operator to the right is consumed by the *inner* call → `a ^ b ^ c` = `a ^ (b ^ c)` |
| [`PrattInfix::Neither`](crate::next::pratt::PrattInfix) | powers `> power`, then refuses a second **infix** operator of the same power | `a == b == c` fails with [`NonAssociativeChain`](crate::error::NonAssociativeChain) |

**What "refuses" means.** The second operator is left on the input, not taken, and
[`NonAssociativeChain`](crate::error::NonAssociativeChain) is **returned** — never told to the
emitter, so a recording emitter cannot turn it into a truncated success. It is an error of the
grammar, not a stop, so a grammar that wants the tolerant reading asks for it, with
[`recover`](crate::next::ParseInput::recover) or
[`skip_then_retry`](crate::next::ParseInput::skip_then_retry) around the parser, or by declaring
the operator `Left`. Those two go back to where their attempt began before they go on;
[`inplace_recover`](crate::next::ParseInput::inplace_recover) goes on where the expression stopped.

**Known limit: the rule is per operator, not of whole chains.** `a == b < c` with `==`
non-associative and `<` left-associative at the same power is **refused**, while `a < b == c` is
**accepted** as `(a < b) == c`. Haskell and Rust refuse both.

- **A floor.** A parse runs against a *minimum* binding power (`Power::default()` at the top).
  Operators below it are left on the input for the surrounding grammar. A token that is no operator
  is not a power: an AST-level classifier says [`PrattRHS::End`](crate::next::pratt::PrattRHS) and
  a token-level one `None`.
- **Grouping is not an operator pair.** A `(` prefix and a `)` postfix below the floor do not close
  a group: a static floor cannot say that a frame ends at its `)`. Brackets belong in an operand
  parser.

---

## Recursion limits

**The engines bound their own descent, and the bound is on by default.** Each operand is one level
of [`Input::descend`](crate::next::Input::descend), on the levels that
[`Limits::levels`](crate::next::Limits) gives the input. One level too many is
[`Halt::Depth`](crate::next::Halt): a stop, not an error of the grammar, so no recovery takes it
and no `From` is asked for it. [`Input::levels_left`](crate::next::Input::levels_left) says how
much there is.

The default is
[`RecursionLimiter::PARSE_DEFAULT_DEPTH`](crate::state::RecursionLimiter::PARSE_DEFAULT_DEPTH),
so a deeply nested expression stops cleanly instead of risking the native stack. It is deliberately
conservative: too low is a stop that says to raise it, too high aborts the process. A grammar that
parses deep untrusted input should pick a limit against the stack that it will run on.

### The published depths

Read them, do not memorise them. Each is derived from measured frame prices against a **2 MiB**
stack. This block is a doctest, so the numbers cannot go stale quietly:

```rust
use tokora::state::RecursionLimiter;

// Installed by default, in EVERY build including a release one.
assert_eq!(RecursionLimiter::PARSE_DEFAULT_DEPTH, 32);

// Published for a caller to pass; nothing installs it. A release build justifies it, and
// a caller taking it takes responsibility for its own frame prices with it.
assert_eq!(RecursionLimiter::OPTIMIZED_PARSE_DEPTH, 256);

// `SEGMENTED_PRATT_DEPTH` is `stacker` only, defensible only when EVERY level of the
// descent is a segmented Pratt frame, and nothing installs it either. It is absent from
// this fence on purpose, not by oversight: a doctest is its own crate, so nothing here can
// be conditioned on a dependency's feature, and the constant does not exist in a build
// without `stacker`. Its 1024 is pinned in the crate's own `state::recursion_tracker`
// tests, which CAN be gated on the feature. Do not re-add it here.

// The trap: the type's own general-purpose constructor is NOT the parse default. It
// assumes nothing about what one level costs, and tokora's wiring does not inherit it.
assert_eq!(RecursionLimiter::new().limitation(), 500);
```

`SEGMENTED_PRATT_DEPTH` (with the `stacker` feature) is 1024, and so is
[`cst::MAX_TREE_DEPTH`](crate::cst::MAX_TREE_DEPTH): a caller who takes the full segmented budget
and builds a tree with a node at every level lands one past the tree ceiling once the root is
counted — see [the lossless-CST chapter](super::ch16_lossless_cst#tree-depth-has-its-own-ceiling).

### Bounding your own recursion

A recursive parser of your own draws on the same levels with
[`descend`](crate::next::Input::descend) — the level is the closure, and is given back on every way
out, a panic included:

```rust,ignore
fn nested<'inp, C: Context<'inp>>(inp: &mut Input<'inp, C>, n: usize) -> PResult<'inp, usize, C> {
  inp.descend(|inp| match n {   // one level, for exactly this body
    0 => Ok(inp.levels_left()),
    n => nested(inp, n - 1),
  })
}
```

---

## `Precedenced<T, Power>`

The carrier that pairs a value with its binding power.

```text
Precedenced::new(token: T, precedence: Power) -> Precedenced<T, Power>
    .token_ref(&self) -> &T           .precedence(&self) -> &Power
    .into_data(self) -> T             .into_precedence(self) -> Power
    .into_components(self) -> (T, Power)
```

```rust
use tokora::next::pratt::Precedenced;

let p = Precedenced::new("*", 2i64);
assert_eq!(*p.token_ref(), "*");
assert_eq!(*p.precedence(), 2);
let (tok, power) = p.into_components();
assert_eq!((tok, power), ("*", 2));
```

## Classifying operands & operators

Three enums describe what a token/parser contributes at a position. The unit type `()` fills the
payload slots you do not use (the token-level classifier uses `()` throughout; an AST classifier
carries your operator tags).

```text
enum PrattLHS<Op, Pre, Power = i64> {          // left edge of a (sub-)expression
    Operand(Op),                                //   a value
    Prefix(Precedenced<Pre, Power>),            //   a prefix operator + its power
}
enum PrattInfix<LeftAssoc, RightAssoc, NeitherAssoc> {   // associativity + operator
    Left(LeftAssoc),
    Right(RightAssoc),
    Neither(NeitherAssoc),
}
enum PrattRHS<LeftAssoc, RightAssoc, NeitherAssoc, Post, Power = i64> {   // what follows an operand
    Infix(Precedenced<PrattInfix<LeftAssoc, RightAssoc, NeitherAssoc>, Power>),
    Adjacent(Precedenced<LeftAssoc, Power>),    //   an infix spelled with NO token
    Postfix(Precedenced<Post, Power>),
    End,                                        //   the expression stops here
}
```

A token-level classifier returning `None`, and an AST-level one returning `PrattRHS::End`, are
how the loop learns a token is *not* part of the expression here and stops — at exhaustion just
the same. Do **not** spell that as a below-floor `Postfix` "sentinel": a sentinel is a real
operator report, so whether it binds depends on the floor the loop happens to be running at, and
over an unsigned `Power` there is no value below the default floor to give it.

### `Adjacent`: juxtaposition as an operator

`Adjacent` is for two operands side by side where *that* is the operator — LogQL's
`labelFilter labelFilter`. Reach for it only when the juxtaposition has to compete on the ladder
with spellings that have tokens. A plain repetition is a loop at the production.

- **It is left-associative.** The fold sees `PrattInfix::Left`.
- **The report takes nothing**, which is the point. Trivia taken before deciding is fine.
- **The right operand has to take something.** One that takes nothing stops the parse
  ([`Halt::Stuck`](crate::next::Halt)), and so does a second unwritten operator with no token in
  between.

The token-level driver does not serve this report: it has no token to hand the fold.

---

## Token-level surface

The token type classifies *itself*. The `Expr` marker tells grammars over one token type apart, and
is what the [`PrattTable`](crate::next::pratt::PrattTable) value names.

<!-- api-digest: PrattToken; complete -->
```text
trait PrattToken<'a, Expr: ?Sized, Power = i64>: Token<'a> {
    fn try_pratt_lhs(&self) -> Option<PrattLHS<(), (), Power>>;
    fn try_pratt_rhs(&self) -> Option<PrattRHS<(), (), (), (), Power>>;
}
```

```text
Input::pratt(table, fold_prefix, fold_infix, fold_postfix) -> PResult<Option<Spanned<Token, Span>>>
Input::pratt_with_min_precedence(table, fold_prefix, fold_infix, fold_postfix, min_precedence)
```

`Ok(None)` means that the next token is neither an operand nor a prefix operator; it stays.

The folds, with the operator **first** for prefix and **last** for infix and postfix:

```text
fn fold_prefix (operator, operand,                          input) -> PResult<Spanned<Token, Span>>
fn fold_infix  (left,     right,   Spanned<PrattInfix<…>>,  input) -> PResult<Spanned<Token, Span>>
fn fold_postfix(operand,  operator,                         input) -> PResult<Spanned<Token, Span>>
```

### End to end

A one-character arithmetic grammar. `+ -` bind loosest (left), `*` tighter (left), `^` tightest
(**right**), and unary `-` is a prefix.

```rust
# use core::{convert::Infallible, fmt};
# use tokora::{
#   SimpleSpan, Token,
#   next::{Aside, FatalContext, Input, Lexer, PResult, Scan},
#   span::Spanned,
# };
# #[derive(Debug, PartialEq)]
# struct Error;
# impl From<Infallible> for Error { fn from(e: Infallible) -> Self { match e {} } }
# impl<O, G: ?Sized> From<tokora::error::UnexpectedEoLhs<O, G>> for Error { fn from(_: tokora::error::UnexpectedEoLhs<O, G>) -> Self { Error } }
# impl<O, G: ?Sized> From<tokora::error::UnexpectedEoRhs<O, G>> for Error { fn from(_: tokora::error::UnexpectedEoRhs<O, G>) -> Self { Error } }
# impl<O, G: ?Sized> From<tokora::error::NonAssociativeChain<O, G>> for Error { fn from(_: tokora::error::NonAssociativeChain<O, G>) -> Self { Error } }
# #[derive(Debug, Clone, PartialEq)]
# enum Tok { Digit(i64), Plus, Minus, Star, Caret, LParen, RParen }
# #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
# enum Kind { Digit, Plus, Minus, Star, Caret, LParen, RParen }
# impl fmt::Display for Kind { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{self:?}") } }
# impl Token<'_> for Tok {
#   type Kind = Kind;
#   type Error = Infallible;
#   const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;
#   fn kind(&self) -> Kind { match self {
#     Tok::Digit(_) => Kind::Digit, Tok::Plus => Kind::Plus, Tok::Minus => Kind::Minus, Tok::Star => Kind::Star,
#     Tok::Caret => Kind::Caret, Tok::LParen => Kind::LParen, Tok::RParen => Kind::RParen } }
#   fn is_trivia(&self) -> bool { false }
# }
# struct CharLexer;
# impl<'a> Lexer<'a> for CharLexer {
#   type Offset = usize; type Source = str; type Token = Tok; type State = (); type Scratch = (); type Span = SimpleSpan;
#   fn scan(src: &'a str, mut at: usize, _: &mut (), out: &mut Aside<Tok, Infallible>, _: &mut ()) -> Scan<Kind> {
#     let bytes = src.as_bytes();
#     while bytes.get(at) == Some(&b' ') { at += 1; }
#     let Some(&byte) = bytes.get(at) else { return Scan::End { at } };
#     let kind = match byte {
#       b'+' => Kind::Plus, b'-' => Kind::Minus, b'*' => Kind::Star, b'^' => Kind::Caret,
#       b'(' => Kind::LParen, b')' => Kind::RParen,
#       digit => { out.token(Tok::Digit(i64::from(digit - b'0'))); Kind::Digit }
#     };
#     Scan::Token { kind, start: at, end: at + 1 }
#   }
#   fn token(kind: Kind, _: &'a str) -> Tok {
#     match kind {
#       Kind::Plus => Tok::Plus, Kind::Minus => Tok::Minus, Kind::Star => Tok::Star, Kind::Caret => Tok::Caret,
#       Kind::LParen => Tok::LParen, Kind::RParen => Tok::RParen,
#       Kind::Digit => unreachable!("left aside"),
#     }
#   }
# }
# type Ctx<'a> = FatalContext<'a, CharLexer, Error>;
# type In<'a> = Input<'a, Ctx<'a>>;
use tokora::{
  next::{parse::parse, pratt::{PrattInfix, PrattLHS, PrattRHS, PrattTable, Precedenced}},
  token::PrattToken,
};

/// The table's marker.
struct Arith;
const ARITH: PrattTable<Arith, i64> = PrattTable::new();

// The table: each token says what it is at each position. `None` = "not part of an
// expression here" — the loop leaves the token on the input and stops.
impl PrattToken<'_, Arith, i64> for Tok {
  fn try_pratt_lhs(&self) -> Option<PrattLHS<(), (), i64>> {
    Some(match self {
      Tok::Digit(_) => PrattLHS::Operand(()),
      Tok::Minus => PrattLHS::Prefix(Precedenced::new((), 3)), //   unary minus
      _ => return None,
    })
  }
  fn try_pratt_rhs(&self) -> Option<PrattRHS<(), (), (), (), i64>> {
    Some(match self {
      Tok::Plus | Tok::Minus => PrattRHS::Infix(Precedenced::new(PrattInfix::Left(()), 1)),
      Tok::Star => PrattRHS::Infix(Precedenced::new(PrattInfix::Left(()), 2)),
      Tok::Caret => PrattRHS::Infix(Precedenced::new(PrattInfix::Right(()), 4)), // right-assoc
      _ => return None,
    })
  }
}

// The folds: the token-level driver trades in `Spanned<Tok, Span>`.
type Item = Spanned<Tok, SimpleSpan>;

fn fold_prefix<'a>(op: Item, operand: Item, _: &mut In<'a>) -> PResult<'a, Item, Ctx<'a>> {
  Ok(match op.data {
    Tok::Minus => Spanned::new(op.span, Tok::Digit(-int(operand))),
    _ => operand,
  })
}
fn fold_infix<'a>(
  left: Item,
  right: Item,
  op: Spanned<PrattInfix<Tok, Tok, Tok>, SimpleSpan>,
  _: &mut In<'a>,
) -> PResult<'a, Item, Ctx<'a>> {
  let span = left.span;
  let (a, b) = (int(left), int(right));
  // Associativity already did its job in the engine; the fold just wants the operator.
  let (PrattInfix::Left(o) | PrattInfix::Right(o) | PrattInfix::Neither(o)) = op.data;
  let v = match o {
    Tok::Plus => a + b,
    Tok::Minus => a - b,
    Tok::Star => a * b,
    Tok::Caret => a.pow(b as u32),
    _ => a,
  };
  Ok(Spanned::new(span, Tok::Digit(v)))
}
fn fold_postfix<'a>(operand: Item, _close: Item, _: &mut In<'a>) -> PResult<'a, Item, Ctx<'a>> {
  Ok(operand) // the table has no postfix row, so this fold never runs
}
fn int(t: Item) -> i64 {
  match t.data {
    Tok::Digit(n) => n,
    _ => 0,
  }
}

// The entry point — one call, the whole expression grammar.
fn expression<'a>(inp: &mut In<'a>) -> PResult<'a, i64, Ctx<'a>> {
  match inp.pratt(ARITH, fold_prefix, fold_infix, fold_postfix)? {
    Some(tok) => Ok(int(tok)),
    None => Err(Error.into()),
  }
}

let eval = |src| parse::<Ctx<'_>, _>(expression, src);
assert_eq!(eval("1 + 2 * 3"), Ok(7)); //   `*` outranks `+`        → 1 + (2 * 3)
assert_eq!(eval("2 ^ 3 ^ 2"), Ok(512)); // `^` is RIGHT-assoc      → 2 ^ (3 ^ 2)
assert_eq!(eval("-2 ^ 2"), Ok(-4)); //     `^` outranks unary `-`  → -(2 ^ 2)
```

---

## AST-level surface

```text
pratt(parse_lhs, parse_rhs, fold_prefix, fold_infix, fold_postfix) -> Pratt<…>   // a ParseInput
// parse_lhs: any parser that gives a PrattLHS<O, PreOp, Power>
// parse_rhs: any parser that gives a PrattRHS<LeftAssoc, RightAssoc, NeitherAssoc, PostOp, Power>

Pratt::prefix(self, folder)      Pratt::infix(self, folder)      Pratt::postfix(self, folder)
Pratt::min_precedence(self, p: Power)              // start above Power::default()
Pratt::with_cst_kinds(self, kinds)

fn fold_prefix (input, operand: O,           operator: Precedenced<PreOp, Power>)         -> PResult<O>
fn fold_infix  (input, left: O,   right: O,  operator: Precedenced<PrattInfix<…>, Power>) -> PResult<O>
fn fold_postfix(input, operand: O,           operator: Precedenced<PostOp, Power>)        -> PResult<O>
```

A fold may take further tokens: that is how a postfix `[` reads an index and its `]`.

### End to end

The same arithmetic folded into a tree. A token that is no operator answers `PrattRHS::End`, and
the engine gives back what was read for it.

```rust
# use core::{convert::Infallible, fmt};
# use tokora::{
#   SimpleSpan, Token,
#   next::{Aside, FatalContext, Input, Lexer, PResult, Scan},
#   span::Spanned,
# };
# #[derive(Debug, PartialEq)]
# struct Error;
# impl From<Infallible> for Error { fn from(e: Infallible) -> Self { match e {} } }
# impl<O, G: ?Sized> From<tokora::error::UnexpectedEoLhs<O, G>> for Error { fn from(_: tokora::error::UnexpectedEoLhs<O, G>) -> Self { Error } }
# impl<O, G: ?Sized> From<tokora::error::UnexpectedEoRhs<O, G>> for Error { fn from(_: tokora::error::UnexpectedEoRhs<O, G>) -> Self { Error } }
# impl<O, G: ?Sized> From<tokora::error::NonAssociativeChain<O, G>> for Error { fn from(_: tokora::error::NonAssociativeChain<O, G>) -> Self { Error } }
# #[derive(Debug, Clone, PartialEq)]
# enum Tok { Digit(i64), Plus, Minus, Star, Caret, LParen, RParen }
# #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
# enum Kind { Digit, Plus, Minus, Star, Caret, LParen, RParen }
# impl fmt::Display for Kind { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{self:?}") } }
# impl Token<'_> for Tok {
#   type Kind = Kind;
#   type Error = Infallible;
#   const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;
#   fn kind(&self) -> Kind { match self {
#     Tok::Digit(_) => Kind::Digit, Tok::Plus => Kind::Plus, Tok::Minus => Kind::Minus, Tok::Star => Kind::Star,
#     Tok::Caret => Kind::Caret, Tok::LParen => Kind::LParen, Tok::RParen => Kind::RParen } }
#   fn is_trivia(&self) -> bool { false }
# }
# struct CharLexer;
# impl<'a> Lexer<'a> for CharLexer {
#   type Offset = usize; type Source = str; type Token = Tok; type State = (); type Scratch = (); type Span = SimpleSpan;
#   fn scan(src: &'a str, mut at: usize, _: &mut (), out: &mut Aside<Tok, Infallible>, _: &mut ()) -> Scan<Kind> {
#     let bytes = src.as_bytes();
#     while bytes.get(at) == Some(&b' ') { at += 1; }
#     let Some(&byte) = bytes.get(at) else { return Scan::End { at } };
#     let kind = match byte {
#       b'+' => Kind::Plus, b'-' => Kind::Minus, b'*' => Kind::Star, b'^' => Kind::Caret,
#       b'(' => Kind::LParen, b')' => Kind::RParen,
#       digit => { out.token(Tok::Digit(i64::from(digit - b'0'))); Kind::Digit }
#     };
#     Scan::Token { kind, start: at, end: at + 1 }
#   }
#   fn token(kind: Kind, _: &'a str) -> Tok {
#     match kind {
#       Kind::Plus => Tok::Plus, Kind::Minus => Tok::Minus, Kind::Star => Tok::Star, Kind::Caret => Tok::Caret,
#       Kind::LParen => Tok::LParen, Kind::RParen => Tok::RParen,
#       Kind::Digit => unreachable!("left aside"),
#     }
#   }
# }
# type Ctx<'a> = FatalContext<'a, CharLexer, Error>;
# type In<'a> = Input<'a, Ctx<'a>>;
use tokora::next::{
  ParseInput as _, parse::parse,
  pratt::{PrattFoldOp, PrattInfix, PrattLHS, PrattRHS, Precedenced, pratt},
};

#[derive(Debug, PartialEq)]
enum Expr {
  Num(i64),
  Neg(Box<Expr>),
  Bin(char, Box<Expr>, Box<Expr>),
}

const SUM: i64 = 1;
const PROD: i64 = 2;
const NEG: i64 = 3;
const EXP: i64 = 4;

// lhs — an operand, a prefix operator, or a parenthesised sub-expression.
fn parse_lhs<'a>(inp: &mut In<'a>) -> PResult<'a, PrattLHS<Expr, char, i64>, Ctx<'a>> {
  match inp.next()? {
    None => Err(Error.into()),
    Some(tok) => match tok.data {
      Tok::Digit(n) => Ok(PrattLHS::Operand(Expr::Num(n))),
      Tok::Minus => Ok(PrattLHS::Prefix(Precedenced::new('-', NEG))),
      Tok::LParen => {
        let inner = parse_expr(inp)?; // recurse; the inner call stops before `)`
        if inp.try_expect(|t| matches!(t.data, Tok::RParen))?.is_none() {
          return Err(Error.into());
        }
        Ok(PrattLHS::Operand(inner))
      }
      _ => Err(Error.into()),
    },
  }
}

// rhs — an infix operator, else `End`; the engine gives the token back.
fn parse_rhs<'a>(inp: &mut In<'a>) -> PResult<'a, PrattRHS<char, char, char, char, i64>, Ctx<'a>> {
  match inp.next()? {
    None => Ok(PrattRHS::End),
    Some(tok) => Ok(match tok.data {
      Tok::Plus => PrattRHS::Infix(Precedenced::new(PrattInfix::Left('+'), SUM)),
      Tok::Minus => PrattRHS::Infix(Precedenced::new(PrattInfix::Left('-'), SUM)),
      Tok::Star => PrattRHS::Infix(Precedenced::new(PrattInfix::Left('*'), PROD)),
      Tok::Caret => PrattRHS::Infix(Precedenced::new(PrattInfix::Right('^'), EXP)),
      _ => PrattRHS::End,
    }),
  }
}

// The folds build tree nodes; the input comes first.
fn fold_prefix<'a>(
  _: &mut In<'a>,
  operand: Expr,
  _op: Precedenced<char, i64>,
) -> PResult<'a, Expr, Ctx<'a>> {
  Ok(Expr::Neg(Box::new(operand)))
}
fn fold_infix<'a>(
  _: &mut In<'a>,
  left: Expr,
  right: Expr,
  op: Precedenced<PrattInfix<char, char, char>, i64>,
) -> PResult<'a, Expr, Ctx<'a>> {
  let (PrattInfix::Left(c) | PrattInfix::Right(c) | PrattInfix::Neither(c)) = op.into_data();
  Ok(Expr::Bin(c, Box::new(left), Box::new(right)))
}
fn fold_postfix<'a>(
  _: &mut In<'a>,
  operand: Expr,
  _op: Precedenced<char, i64>,
) -> PResult<'a, Expr, Ctx<'a>> {
  Ok(operand)
}

fn parse_expr<'a>(inp: &mut In<'a>) -> PResult<'a, Expr, Ctx<'a>> {
  pratt(parse_lhs, parse_rhs, fold_prefix, fold_infix, fold_postfix).parse_input(inp)
}

let tree = parse::<Ctx<'_>, _>(parse_expr, "1 + 2 * 3").unwrap();
assert_eq!(
  tree,
  Expr::Bin(
    '+',
    Box::new(Expr::Num(1)),
    Box::new(Expr::Bin('*', Box::new(Expr::Num(2)), Box::new(Expr::Num(3)))),
  ),
);

// `with_cst_kinds` wraps each fold in a node of the classifier's kind. Over a `Fatal`
// emitter, which builds no tree, the value is unchanged.
fn classify(op: PrattFoldOp<'_, char, char, char, char, char>) -> Option<u16> {
  match op {
    PrattFoldOp::Prefix(_) => Some(1),
    PrattFoldOp::Infix(_) => Some(2),
    PrattFoldOp::Postfix(_) => Some(3),
  }
}
fn parse_expr_cst<'a>(inp: &mut In<'a>) -> PResult<'a, Expr, Ctx<'a>> {
  pratt(parse_lhs, parse_rhs, fold_prefix, fold_infix, fold_postfix)
    .with_cst_kinds(classify)
    .parse_input(inp)
}
assert_eq!(parse::<Ctx<'_>, _>(parse_expr_cst, "1 + 2 * 3").unwrap(), tree);
```

---

## Flat driver

[`flat`](crate::next::pratt::flat) makes a [`Flat`](crate::next::pratt::Flat): one loop over the machine,
[`PrattResolver`](crate::next::pratt::PrattResolver), so it takes no level of the depth budget. With
an allocator it has no recursion of its own; with none, `folding` over its default storage recurses
once for each four pending operators. A [`PrattTable`](crate::next::pratt::PrattTable) reads the token's
own [`PrattToken`](crate::token::PrattToken) rows, and the operand parser, any
[`TryParseInput`](crate::next::TryParseInput), is asked first at every term, so the left-hand rows need
only the prefix operators. [Chapter 5](super::ch05_pratt) works a calculator on it.

**Which adapter.** [`parse_into`](crate::next::pratt::Flat::parse_into) to collect, and resolve
later: it tells a [`PrattHandler`](crate::next::pratt::PrattHandler) each item in written order and
resolves nothing. [`folding`](crate::next::pratt::Flat::folding) to evaluate as you parse: the
reductions arrive in precedence order, and a fold's `Err` ends the parse at its operator.

```text
flat(table: PrattTable<Expr, Power>, operand) -> Flat<…>
Flat::min_precedence(self, floor: Power)     // inclusive
Flat::max_depth(self, cap: usize)            // pending operators
Flat::with_stack(self, stack)                // a storage of your own, kept from parse to parse
Flat::stack_in(self, alloc)                  // a new one for each parse, from this allocator
Flat::bare(self)                             // no machine; only with neither bound set
Flat::with_cst_kind(self, kind: u16)         // one node around each expression
Flat::parse_into(&mut self, input, handler: &mut H) -> PResult<()>
Flat::folding(self, fold_prefix, fold_infix, fold_postfix) -> FlatFold<…>   // a ParseInput
```

| | `Checked`, the default | `Bare`, by `bare()` |
|---|---|---|
| A floor | `min_precedence`, inclusive | none: every operator the table names is taken |
| A repeated non-associative operator | [`NonAssociativeChain`](crate::error::NonAssociativeChain) | told to the handler |
| A cap | `max_depth`: one operator too many is [`Halt::Operators`](crate::next::Halt) | none |

`folding` always runs the machine, with the floor and the cap set on the driver. Its folds are the
AST driver's three, each handed the operator's token with its span. The handler is told each item
once, after its token is taken:

<!-- api-digest: PrattHandler @ next/pratt/flat.rs; complete; names-only -->
```text
fn on_prefix (&mut self, input, operator: Precedenced<Spanned<Token, Span>, Power>) -> PResult<()>
fn on_operand(&mut self, input, operand: O)                                        -> PResult<()>
fn on_infix  (&mut self, input, operator: Precedenced<PrattInfix<…>, Power>)        -> PResult<()>
fn on_postfix(&mut self, input, operator: Precedenced<Spanned<Token, Span>, Power>) -> PResult<()>
```

`()` keeps nothing, and `&mut H` tells `H`. [Chapter 5](super::ch05_pratt#what-the-flat-driver-promises)
lists what the driver promises.

---

## Trees

[`with_cst_kinds`](crate::next::pratt::Pratt::with_cst_kinds) takes a function from a fold's
operator to a node kind (`None` records no node); the driver takes one mark before the expression
and spends it once for each fold, so `1 + 2 * 3` becomes `Bin[1, +, Bin[2, *, 3]]`. The folds do
not change.

```text
enum PrattFoldOp<'op, PreOp, LeftAssoc, RightAssoc, NeitherAssoc, PostOp> {
    Prefix(&'op PreOp), Infix(&'op PrattInfix<…>), Postfix(&'op PostOp),
}
```

A driver with kinds asks its context for a [`CstEmitter`](crate::next::CstEmitter). The token-level
driver folds into tokens of its own and has no such hook.

---

## The errors of an operator without an operand

Both are aliases of [`UnexpectedEnd`](crate::error::UnexpectedEnd); the base constructor fixes
`Lang = ()` and the `_of` twin ([`eolhs_of`](crate::error::UnexpectedEnd::eolhs_of) /
[`eorhs_of`](crate::error::UnexpectedEnd::eorhs_of)) is generic over the language.

```rust
use tokora::error::{UnexpectedEoLhs, UnexpectedEoRhs};

let lhs = UnexpectedEoLhs::eolhs(7usize);
assert_eq!(lhs.offset(), 7);
assert_eq!(lhs.name(), Some("expression (left hand side)"));

let rhs = UnexpectedEoRhs::eorhs(7usize);
assert_eq!(rhs.name(), Some("expression (right hand side)"));
```

## See also

- [Chapter 5 — Pratt parsing](super::ch05_pratt): the token-level driver on the full calculator
  ladder, and the flat driver with grouping in its operand parser.
- [Chapter 15 — C expressions](super::ch15_c_expression_example): the AST-level driver with folds
  that take further input.
- [Errors, emitters & context reference](super::ref_errors_emitters_context).
