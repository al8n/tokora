# 12. Walkthrough: calculator

Prerequisites: chapters 5, 10, and 11.

This walkthrough builds the maintained
[`calculator.rs`](https://github.com/al8n/tokora/blob/main/tokora/examples/calculator.rs)
end to end, inline. It is a token-level Pratt evaluator: the parser classifies tokens, then folds
directly to an `f64` rather than allocating an expression AST.

[Chapter 5](super::ch05_pratt) *taught* the token-level Pratt engine with a plain-`i64` ladder;
this chapter is the maintained instantiation of that same engine, with two deliberate differences
worth watching for as they appear below: a **named `Power` newtype** for the precedence ladder
(instead of a bare integer) and **`f64`** arithmetic (so `^` is `powf` and folds can produce
fractional results). Every part — lexer, self-classifying token, folds, and the one-call entry
point — is shown as a compiling doctest, so you can follow the whole calculator without leaving
the page.

| Maintained program | Symbols to follow |
| --- | --- |
| [`calculator.rs`](https://github.com/al8n/tokora/blob/main/tokora/examples/calculator.rs) | `Token`, `TokenKind`, `Power`, `PrattToken`, `fold_prefix`, `fold_infix`, `fold_postfix`, `calc_expr` |

## Define token, kind, lexer alias, and `CalcError`

The enum carries numeric payloads in `Token::Num(f64)` and leaves classification to a separate
`TokenKind` (a fieldless enum, so it can be `Copy + Eq + Hash` as the [`Token`](crate::Token)
trait requires of its `Kind`). The program derives the Logos lexer, aliases it as `CalcLexer`, and
has one `CalcError` family for lexical errors, an unexpected token, and an unexpected end. The
`From` conversions are what let tokora's own errors become the application's — among them the two
ends of an expression, [`UnexpectedEoLhs`](crate::error::UnexpectedEoLhs) and
[`UnexpectedEoRhs`](crate::error::UnexpectedEoRhs), that the token-level engine tells when an
operator has no operand.

```rust
use tokora::{Token as TokenT, logos::{self, Logos}};

#[derive(Clone, Debug, Default, PartialEq)]
struct LexError;
impl From<()> for LexError { fn from(_: ()) -> Self { Self } }

#[derive(Debug, Clone, Logos)]
#[logos(crate = logos, skip r"[ \t\r\n]+", error = LexError)]
enum Token {
  #[regex(r"[0-9]+(\.[0-9]+)?", |lex| lex.slice().parse::<f64>().map_err(|_| LexError))]
  Num(f64),
  #[token("+")] Plus,
  #[token("-")] Minus,
  #[token("*")] Star,
  #[token("/")] Slash,
  #[token("^")] Caret,
  #[token("(")] LParen,
  #[token(")")] RParen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum TokenKind { Num, Plus, Minus, Star, Slash, Caret, LParen, RParen }

impl core::fmt::Display for TokenKind {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    f.write_str(match self {
      Self::Num => "number", Self::Plus => "+", Self::Minus => "-", Self::Star => "*",
      Self::Slash => "/", Self::Caret => "^", Self::LParen => "(", Self::RParen => ")",
    })
  }
}
impl core::fmt::Display for Token {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    core::fmt::Display::fmt(&self.kind(), f)
  }
}

// Classification lives on a separate type; `kind()` just projects into it.
impl From<&Token> for TokenKind {
  fn from(t: &Token) -> Self {
    match t {
      Token::Num(_) => Self::Num, Token::Plus => Self::Plus, Token::Minus => Self::Minus,
      Token::Star => Self::Star, Token::Slash => Self::Slash, Token::Caret => Self::Caret,
      Token::LParen => Self::LParen, Token::RParen => Self::RParen,
    }
  }
}
impl TokenT<'_> for Token {
  type Kind = TokenKind;
  type Error = LexError;
  const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;
  fn kind(&self) -> TokenKind { TokenKind::from(self) }
  fn is_trivia(&self) -> bool { false }
}

type CalcLexer<'a> = tokora::next::lexer::logos::LogosLexer<'a, Token>;

#[derive(Debug)]
enum CalcError { Lex(LexError), UnexpectedToken, UnexpectedEot }

impl From<LexError> for CalcError { fn from(e: LexError) -> Self { Self::Lex(e) } }
impl<'a, T, K: Clone, S, G: ?Sized> From<tokora::error::UnexpectedToken<'a, T, K, S, G>> for CalcError {
  fn from(_: tokora::error::UnexpectedToken<'a, T, K, S, G>) -> Self { Self::UnexpectedToken }
}
// The ends of an expression collapse to the same "ran out of input" variant.
impl From<tokora::error::UnexpectedEot> for CalcError { fn from(_: tokora::error::UnexpectedEot) -> Self { Self::UnexpectedEot } }
impl From<tokora::error::UnexpectedEoLhs> for CalcError { fn from(_: tokora::error::UnexpectedEoLhs) -> Self { Self::UnexpectedEot } }
impl From<tokora::error::UnexpectedEoRhs> for CalcError { fn from(_: tokora::error::UnexpectedEoRhs) -> Self { Self::UnexpectedEot } }
impl<O, Lang: ?Sized> From<tokora::error::NonAssociativeChain<O, Lang>> for CalcError { fn from(_: tokora::error::NonAssociativeChain<O, Lang>) -> Self { Self::UnexpectedEot } }

assert_eq!(Token::Star.kind(), TokenKind::Star);
assert_eq!(Token::Num(1.5).kind(), TokenKind::Num);
```

The relevant public APIs are `Token`, [`token::PrattToken`](crate::token::PrattToken),
[`PrattPower`](crate::next::pratt::PrattPower),
[`PrattLHS`](crate::next::pratt::PrattLHS),
[`PrattRHS`](crate::next::pratt::PrattRHS),
[`Precedenced`](crate::next::pratt::Precedenced),
[`PrattInfix`](crate::next::pratt::PrattInfix), [`PrattTable`](crate::next::pratt::PrattTable),
[`Input::pratt`](crate::next::Input::pratt), `Spanned` and [`parse`](crate::next::parse::parse).

## Define the precedence constants

`Power(i32)` names this language's ladder. It is useful for making the domain explicit, not for
orphan-rule reasons: Tokora implements [`PrattPower`](crate::next::pratt::PrattPower) for the standard
integer types too, so a bare `i64` (chapter 5's choice) would also work. The ladder has no row
for parentheses: the token-level surface has no grouping idiom, as
[chapter 5](super::ch05_pratt) explains, and the flat driver there takes brackets in an operand
parser instead. The lexer still knows `(` and `)`; the engine leaves them on the input.

```rust
use tokora::next::pratt::PrattPower;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Power(i32);

// Nothing to implement: a binding power is only ever compared, never stepped.
impl PrattPower for Power {}

const PREC_SUM: Power = Power(1);    // + -
const PREC_PROD: Power = Power(2);   // * /
const PREC_NEG: Power = Power(3);    // unary -
const PREC_EXP: Power = Power(4);    // ^

// A top-level parse starts at the default floor.
assert_eq!(Power::default(), Power(0));
// Associativity is how strictly the engine compares against a level, not a move along the
// ladder: after a left-associative `+` the recursion admits only powers strictly above
// PREC_SUM, so `*` gets in and another `+` does not.
assert!(PREC_PROD > PREC_SUM);
assert!(PREC_NEG < PREC_EXP);
```

## Implement `try_pratt_lhs` and `try_pratt_rhs`

The [`PrattToken`](crate::token::PrattToken) implementation turns that ladder into the engine's
classifier: the token type describes *itself* at each position. `try_pratt_lhs` accepts a number
(an operand) or a prefix minus; `try_pratt_rhs` accepts the infix operators. Returning `None`
tells the engine that the
token is not part of this expression here, so it is left on the input and the loop stops. `^` is
the one [`Right`](crate::next::pratt::PrattInfix)-associative row.

```rust
# use tokora::{Token as TokenT, logos::{self, Logos}};
#
# #[derive(Clone, Debug, Default, PartialEq)]
# struct LexError;
# impl From<()> for LexError { fn from(_: ()) -> Self { Self } }
#
# #[derive(Debug, Clone, Logos)]
# #[logos(crate = logos, skip r"[ \t\r\n]+", error = LexError)]
# enum Token {
#   #[regex(r"[0-9]+(\.[0-9]+)?", |lex| lex.slice().parse::<f64>().map_err(|_| LexError))]
#   Num(f64),
#   #[token("+")] Plus,
#   #[token("-")] Minus,
#   #[token("*")] Star,
#   #[token("/")] Slash,
#   #[token("^")] Caret,
#   #[token("(")] LParen,
#   #[token(")")] RParen,
# }
#
# #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
# enum TokenKind { Num, Plus, Minus, Star, Slash, Caret, LParen, RParen }
#
# impl core::fmt::Display for TokenKind {
#   fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
#     f.write_str(match self {
#       Self::Num => "number", Self::Plus => "+", Self::Minus => "-", Self::Star => "*",
#       Self::Slash => "/", Self::Caret => "^", Self::LParen => "(", Self::RParen => ")",
#     })
#   }
# }
# impl core::fmt::Display for Token {
#   fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
#     core::fmt::Display::fmt(&self.kind(), f)
#   }
# }
#
# // Classification lives on a separate type; `kind()` just projects into it.
# impl From<&Token> for TokenKind {
#   fn from(t: &Token) -> Self {
#     match t {
#       Token::Num(_) => Self::Num, Token::Plus => Self::Plus, Token::Minus => Self::Minus,
#       Token::Star => Self::Star, Token::Slash => Self::Slash, Token::Caret => Self::Caret,
#       Token::LParen => Self::LParen, Token::RParen => Self::RParen,
#     }
#   }
# }
# impl TokenT<'_> for Token {
#   type Kind = TokenKind;
#   type Error = LexError;
#   const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;
#   fn kind(&self) -> TokenKind { TokenKind::from(self) }
#   fn is_trivia(&self) -> bool { false }
# }
#
# type CalcLexer<'a> = tokora::next::lexer::logos::LogosLexer<'a, Token>;
#
# #[derive(Debug)]
# enum CalcError { Lex(LexError), UnexpectedToken, UnexpectedEot }
#
# impl From<LexError> for CalcError { fn from(e: LexError) -> Self { Self::Lex(e) } }
# impl<'a, T, K: Clone, S, G: ?Sized> From<tokora::error::UnexpectedToken<'a, T, K, S, G>> for CalcError {
#   fn from(_: tokora::error::UnexpectedToken<'a, T, K, S, G>) -> Self { Self::UnexpectedToken }
# }
# // The ends of an expression collapse to the same "ran out of input" variant.
# impl From<tokora::error::UnexpectedEot> for CalcError { fn from(_: tokora::error::UnexpectedEot) -> Self { Self::UnexpectedEot } }
# impl From<tokora::error::UnexpectedEoLhs> for CalcError { fn from(_: tokora::error::UnexpectedEoLhs) -> Self { Self::UnexpectedEot } }
# impl From<tokora::error::UnexpectedEoRhs> for CalcError { fn from(_: tokora::error::UnexpectedEoRhs) -> Self { Self::UnexpectedEot } }
# impl<O, Lang: ?Sized> From<tokora::error::NonAssociativeChain<O, Lang>> for CalcError { fn from(_: tokora::error::NonAssociativeChain<O, Lang>) -> Self { Self::UnexpectedEot } }
#
# use tokora::next::pratt::PrattPower;
#
# #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
# struct Power(i32);
#
# // Nothing to implement: a binding power is only ever compared, never stepped.
# impl PrattPower for Power {}
#
# const PREC_SUM: Power = Power(1);    // + -
# const PREC_PROD: Power = Power(2);   // * /
# const PREC_NEG: Power = Power(3);    // unary -
# const PREC_EXP: Power = Power(4);    // ^
use tokora::next::pratt::{PrattInfix, PrattLHS, PrattRHS, Precedenced};
use tokora::token::PrattToken;

impl PrattToken<'_, f64, Power> for Token {
  fn try_pratt_lhs(&self) -> Option<PrattLHS<(), (), Power>> {
    Some(match self {
      Token::Num(_) => PrattLHS::Operand(()),
      Token::Minus => PrattLHS::Prefix(Precedenced::new((), PREC_NEG)),
      _ => return None,
    })
  }

  fn try_pratt_rhs(&self) -> Option<PrattRHS<(), (), (), (), Power>> {
    Some(match self {
      Token::Plus => PrattRHS::Infix(Precedenced::new(PrattInfix::Left(()), PREC_SUM)),
      Token::Minus => PrattRHS::Infix(Precedenced::new(PrattInfix::Left(()), PREC_SUM)),
      Token::Star => PrattRHS::Infix(Precedenced::new(PrattInfix::Left(()), PREC_PROD)),
      Token::Slash => PrattRHS::Infix(Precedenced::new(PrattInfix::Left(()), PREC_PROD)),
      // The one right-associative row: `2 ^ 3 ^ 2` groups as `2 ^ (3 ^ 2)`.
      Token::Caret => PrattRHS::Infix(Precedenced::new(PrattInfix::Right(()), PREC_EXP)),
      _ => return None,
    })
  }
}

// A number is an operand; `-` opens the left edge; everything else declines.
assert!(matches!(Token::Num(1.0).try_pratt_lhs(), Some(PrattLHS::Operand(()))));
assert!(matches!(Token::Minus.try_pratt_lhs(), Some(PrattLHS::Prefix(_))));
assert!(Token::Plus.try_pratt_lhs().is_none());
// `^` is an infix; a bare number has no right-hand-side role.
assert!(matches!(Token::Caret.try_pratt_rhs(), Some(PrattRHS::Infix(_))));
// No grouping row: the engine leaves a `)` on the input.
assert!(Token::RParen.try_pratt_rhs().is_none());
assert!(Token::Num(1.0).try_pratt_rhs().is_none());
```

## Implement the named prefix, infix, and postfix folds

A fold is handed what it folds and the input. `fold_prefix` negates a number; `fold_infix` takes
the operator out of [`PrattInfix`](crate::next::pratt::PrattInfix) and computes the next `f64`
(here `^` is `powf`); `fold_postfix` returns its operand, and never runs, since the table has no
postfix row. Each fold trades in [`Spanned`](crate::span::Spanned)`<Token>`, so the evaluated value
goes back in as a `Token::Num`. The folds do not touch the input here, so they can be called
directly over an empty one:

```rust
# use tokora::{Token as TokenT, logos::{self, Logos}};
#
# #[derive(Clone, Debug, Default, PartialEq)]
# struct LexError;
# impl From<()> for LexError { fn from(_: ()) -> Self { Self } }
#
# #[derive(Debug, Clone, Logos)]
# #[logos(crate = logos, skip r"[ \t\r\n]+", error = LexError)]
# enum Token {
#   #[regex(r"[0-9]+(\.[0-9]+)?", |lex| lex.slice().parse::<f64>().map_err(|_| LexError))]
#   Num(f64),
#   #[token("+")] Plus,
#   #[token("-")] Minus,
#   #[token("*")] Star,
#   #[token("/")] Slash,
#   #[token("^")] Caret,
#   #[token("(")] LParen,
#   #[token(")")] RParen,
# }
#
# #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
# enum TokenKind { Num, Plus, Minus, Star, Slash, Caret, LParen, RParen }
#
# impl core::fmt::Display for TokenKind {
#   fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
#     f.write_str(match self {
#       Self::Num => "number", Self::Plus => "+", Self::Minus => "-", Self::Star => "*",
#       Self::Slash => "/", Self::Caret => "^", Self::LParen => "(", Self::RParen => ")",
#     })
#   }
# }
# impl core::fmt::Display for Token {
#   fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
#     core::fmt::Display::fmt(&self.kind(), f)
#   }
# }
#
# // Classification lives on a separate type; `kind()` just projects into it.
# impl From<&Token> for TokenKind {
#   fn from(t: &Token) -> Self {
#     match t {
#       Token::Num(_) => Self::Num, Token::Plus => Self::Plus, Token::Minus => Self::Minus,
#       Token::Star => Self::Star, Token::Slash => Self::Slash, Token::Caret => Self::Caret,
#       Token::LParen => Self::LParen, Token::RParen => Self::RParen,
#     }
#   }
# }
# impl TokenT<'_> for Token {
#   type Kind = TokenKind;
#   type Error = LexError;
#   const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;
#   fn kind(&self) -> TokenKind { TokenKind::from(self) }
#   fn is_trivia(&self) -> bool { false }
# }
#
# type CalcLexer<'a> = tokora::next::lexer::logos::LogosLexer<'a, Token>;
#
# #[derive(Debug)]
# enum CalcError { Lex(LexError), UnexpectedToken, UnexpectedEot }
#
# impl From<LexError> for CalcError { fn from(e: LexError) -> Self { Self::Lex(e) } }
# impl<'a, T, K: Clone, S, G: ?Sized> From<tokora::error::UnexpectedToken<'a, T, K, S, G>> for CalcError {
#   fn from(_: tokora::error::UnexpectedToken<'a, T, K, S, G>) -> Self { Self::UnexpectedToken }
# }
# // The ends of an expression collapse to the same "ran out of input" variant.
# impl From<tokora::error::UnexpectedEot> for CalcError { fn from(_: tokora::error::UnexpectedEot) -> Self { Self::UnexpectedEot } }
# impl From<tokora::error::UnexpectedEoLhs> for CalcError { fn from(_: tokora::error::UnexpectedEoLhs) -> Self { Self::UnexpectedEot } }
# impl From<tokora::error::UnexpectedEoRhs> for CalcError { fn from(_: tokora::error::UnexpectedEoRhs) -> Self { Self::UnexpectedEot } }
# impl<O, Lang: ?Sized> From<tokora::error::NonAssociativeChain<O, Lang>> for CalcError { fn from(_: tokora::error::NonAssociativeChain<O, Lang>) -> Self { Self::UnexpectedEot } }
#
# use tokora::next::pratt::PrattPower;
#
# #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
# struct Power(i32);
#
# // Nothing to implement: a binding power is only ever compared, never stepped.
# impl PrattPower for Power {}
#
# const PREC_SUM: Power = Power(1);    // + -
# const PREC_PROD: Power = Power(2);   // * /
# const PREC_NEG: Power = Power(3);    // unary -
# const PREC_EXP: Power = Power(4);    // ^
#
# use tokora::next::pratt::{PrattInfix, PrattLHS, PrattRHS, Precedenced};
# use tokora::token::PrattToken;
#
# impl PrattToken<'_, f64, Power> for Token {
#   fn try_pratt_lhs(&self) -> Option<PrattLHS<(), (), Power>> {
#     Some(match self {
#       Token::Num(_) => PrattLHS::Operand(()),
#       Token::Minus => PrattLHS::Prefix(Precedenced::new((), PREC_NEG)),
#       _ => return None,
#     })
#   }
#
#   fn try_pratt_rhs(&self) -> Option<PrattRHS<(), (), (), (), Power>> {
#     Some(match self {
#       Token::Plus => PrattRHS::Infix(Precedenced::new(PrattInfix::Left(()), PREC_SUM)),
#       Token::Minus => PrattRHS::Infix(Precedenced::new(PrattInfix::Left(()), PREC_SUM)),
#       Token::Star => PrattRHS::Infix(Precedenced::new(PrattInfix::Left(()), PREC_PROD)),
#       Token::Slash => PrattRHS::Infix(Precedenced::new(PrattInfix::Left(()), PREC_PROD)),
#       // The one right-associative row: `2 ^ 3 ^ 2` groups as `2 ^ (3 ^ 2)`.
#       Token::Caret => PrattRHS::Infix(Precedenced::new(PrattInfix::Right(()), PREC_EXP)),
#       _ => return None,
#     })
#   }
# }
use tokora::{
  SimpleSpan,
  next::{FatalContext, Input, PResult},
  span::Spanned,
};

type Cx<'inp> = FatalContext<'inp, CalcLexer<'inp>, CalcError>;
type Ir<'inp> = Input<'inp, Cx<'inp>>;
type Item = Spanned<Token, SimpleSpan>;

fn fold_prefix<'inp>(op: Item, operand: Item, _: &mut Ir<'inp>) -> PResult<'inp, Item, Cx<'inp>> {
  match op.data {
    Token::Minus => {
      let n = match operand.data { Token::Num(n) => n, _ => unreachable!() };
      Ok(Spanned::new(op.span, Token::Num(-n)))
    }
    _ => unreachable!("the table admits only `-` as a prefix"),
  }
}

fn fold_infix<'inp>(
  left: Item,
  right: Item,
  infix: Spanned<PrattInfix<Token, Token, Token>, SimpleSpan>,
  _: &mut Ir<'inp>,
) -> PResult<'inp, Item, Cx<'inp>> {
  let l = match left.data { Token::Num(n) => n, _ => unreachable!() };
  let r = match right.data { Token::Num(n) => n, _ => unreachable!() };
  // Associativity has already done its job in the engine; the fold just wants the operator.
  let (PrattInfix::Left(op) | PrattInfix::Right(op) | PrattInfix::Neither(op)) = infix.data;
  let value = match op {
    Token::Plus => l + r,
    Token::Minus => l - r,
    Token::Star => l * r,
    Token::Slash => l / r,
    Token::Caret => l.powf(r),
    _ => unreachable!("the table admits only the five arithmetic infixes"),
  };
  Ok(Spanned::new(left.span, Token::Num(value)))
}

fn fold_postfix<'inp>(operand: Item, _close: Item, _: &mut Ir<'inp>) -> PResult<'inp, Item, Cx<'inp>> {
  Ok(operand) // the table has no postfix row, so this fold never runs
}

// The folds are arithmetic over `Spanned<Token>`: an input over nothing is enough to call them.
let mut inp = Ir::new("", tokora::next::Fatal);
let span = SimpleSpan::new(0, 0);
let sum = fold_infix(
  Spanned::new(span, Token::Num(2.0)),
  Spanned::new(span, Token::Num(3.0)),
  Spanned::new(span, PrattInfix::Left(Token::Star)),
  &mut inp,
).unwrap();
assert!(matches!(sum.data, Token::Num(n) if n == 6.0));

let neg = fold_prefix(
  Spanned::new(span, Token::Minus),
  Spanned::new(span, Token::Num(2.0)),
  &mut inp,
).unwrap();
assert!(matches!(neg.data, Token::Num(n) if n == -2.0));
```

## Build `calc_expr`

`calc_expr` calls [`Input::pratt`](crate::next::Input::pratt) with a table and the three folds,
then unwraps the final `Token::Num`. The table's type says the two things the engine cannot infer:
`f64`, which `PrattToken` rows are meant, and `Power`, how tightly things bind. The assertions
below are the maintained evaluator's behavior contract:

```rust
# use tokora::{Token as TokenT, logos::{self, Logos}};
#
# #[derive(Clone, Debug, Default, PartialEq)]
# struct LexError;
# impl From<()> for LexError { fn from(_: ()) -> Self { Self } }
#
# #[derive(Debug, Clone, Logos)]
# #[logos(crate = logos, skip r"[ \t\r\n]+", error = LexError)]
# enum Token {
#   #[regex(r"[0-9]+(\.[0-9]+)?", |lex| lex.slice().parse::<f64>().map_err(|_| LexError))]
#   Num(f64),
#   #[token("+")] Plus,
#   #[token("-")] Minus,
#   #[token("*")] Star,
#   #[token("/")] Slash,
#   #[token("^")] Caret,
#   #[token("(")] LParen,
#   #[token(")")] RParen,
# }
#
# #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
# enum TokenKind { Num, Plus, Minus, Star, Slash, Caret, LParen, RParen }
#
# impl core::fmt::Display for TokenKind {
#   fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
#     f.write_str(match self {
#       Self::Num => "number", Self::Plus => "+", Self::Minus => "-", Self::Star => "*",
#       Self::Slash => "/", Self::Caret => "^", Self::LParen => "(", Self::RParen => ")",
#     })
#   }
# }
# impl core::fmt::Display for Token {
#   fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
#     core::fmt::Display::fmt(&self.kind(), f)
#   }
# }
#
# // Classification lives on a separate type; `kind()` just projects into it.
# impl From<&Token> for TokenKind {
#   fn from(t: &Token) -> Self {
#     match t {
#       Token::Num(_) => Self::Num, Token::Plus => Self::Plus, Token::Minus => Self::Minus,
#       Token::Star => Self::Star, Token::Slash => Self::Slash, Token::Caret => Self::Caret,
#       Token::LParen => Self::LParen, Token::RParen => Self::RParen,
#     }
#   }
# }
# impl TokenT<'_> for Token {
#   type Kind = TokenKind;
#   type Error = LexError;
#   const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;
#   fn kind(&self) -> TokenKind { TokenKind::from(self) }
#   fn is_trivia(&self) -> bool { false }
# }
#
# type CalcLexer<'a> = tokora::next::lexer::logos::LogosLexer<'a, Token>;
#
# #[derive(Debug)]
# enum CalcError { Lex(LexError), UnexpectedToken, UnexpectedEot }
#
# impl From<LexError> for CalcError { fn from(e: LexError) -> Self { Self::Lex(e) } }
# impl<'a, T, K: Clone, S, G: ?Sized> From<tokora::error::UnexpectedToken<'a, T, K, S, G>> for CalcError {
#   fn from(_: tokora::error::UnexpectedToken<'a, T, K, S, G>) -> Self { Self::UnexpectedToken }
# }
# // The ends of an expression collapse to the same "ran out of input" variant.
# impl From<tokora::error::UnexpectedEot> for CalcError { fn from(_: tokora::error::UnexpectedEot) -> Self { Self::UnexpectedEot } }
# impl From<tokora::error::UnexpectedEoLhs> for CalcError { fn from(_: tokora::error::UnexpectedEoLhs) -> Self { Self::UnexpectedEot } }
# impl From<tokora::error::UnexpectedEoRhs> for CalcError { fn from(_: tokora::error::UnexpectedEoRhs) -> Self { Self::UnexpectedEot } }
# impl<O, Lang: ?Sized> From<tokora::error::NonAssociativeChain<O, Lang>> for CalcError { fn from(_: tokora::error::NonAssociativeChain<O, Lang>) -> Self { Self::UnexpectedEot } }
#
# use tokora::next::pratt::PrattPower;
#
# #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
# struct Power(i32);
#
# // Nothing to implement: a binding power is only ever compared, never stepped.
# impl PrattPower for Power {}
#
# const PREC_SUM: Power = Power(1);    // + -
# const PREC_PROD: Power = Power(2);   // * /
# const PREC_NEG: Power = Power(3);    // unary -
# const PREC_EXP: Power = Power(4);    // ^
#
# use tokora::next::pratt::{PrattInfix, PrattLHS, PrattRHS, Precedenced};
# use tokora::token::PrattToken;
#
# impl PrattToken<'_, f64, Power> for Token {
#   fn try_pratt_lhs(&self) -> Option<PrattLHS<(), (), Power>> {
#     Some(match self {
#       Token::Num(_) => PrattLHS::Operand(()),
#       Token::Minus => PrattLHS::Prefix(Precedenced::new((), PREC_NEG)),
#       _ => return None,
#     })
#   }
#
#   fn try_pratt_rhs(&self) -> Option<PrattRHS<(), (), (), (), Power>> {
#     Some(match self {
#       Token::Plus => PrattRHS::Infix(Precedenced::new(PrattInfix::Left(()), PREC_SUM)),
#       Token::Minus => PrattRHS::Infix(Precedenced::new(PrattInfix::Left(()), PREC_SUM)),
#       Token::Star => PrattRHS::Infix(Precedenced::new(PrattInfix::Left(()), PREC_PROD)),
#       Token::Slash => PrattRHS::Infix(Precedenced::new(PrattInfix::Left(()), PREC_PROD)),
#       // The one right-associative row: `2 ^ 3 ^ 2` groups as `2 ^ (3 ^ 2)`.
#       Token::Caret => PrattRHS::Infix(Precedenced::new(PrattInfix::Right(()), PREC_EXP)),
#       _ => return None,
#     })
#   }
# }
#
# use tokora::{
#   SimpleSpan,
#   next::{FatalContext, Input, PResult},
#   span::Spanned,
# };
#
# type Cx<'inp> = FatalContext<'inp, CalcLexer<'inp>, CalcError>;
# type Ir<'inp> = Input<'inp, Cx<'inp>>;
# type Item = Spanned<Token, SimpleSpan>;
#
# fn fold_prefix<'inp>(op: Item, operand: Item, _: &mut Ir<'inp>) -> PResult<'inp, Item, Cx<'inp>> {
#   match op.data {
#     Token::Minus => {
#       let n = match operand.data { Token::Num(n) => n, _ => unreachable!() };
#       Ok(Spanned::new(op.span, Token::Num(-n)))
#     }
#     _ => unreachable!("the table admits only `-` as a prefix"),
#   }
# }
#
# fn fold_infix<'inp>(
#   left: Item,
#   right: Item,
#   infix: Spanned<PrattInfix<Token, Token, Token>, SimpleSpan>,
#   _: &mut Ir<'inp>,
# ) -> PResult<'inp, Item, Cx<'inp>> {
#   let l = match left.data { Token::Num(n) => n, _ => unreachable!() };
#   let r = match right.data { Token::Num(n) => n, _ => unreachable!() };
#   // Associativity has already done its job in the engine; the fold just wants the operator.
#   let (PrattInfix::Left(op) | PrattInfix::Right(op) | PrattInfix::Neither(op)) = infix.data;
#   let value = match op {
#     Token::Plus => l + r,
#     Token::Minus => l - r,
#     Token::Star => l * r,
#     Token::Slash => l / r,
#     Token::Caret => l.powf(r),
#     _ => unreachable!("the table admits only the five arithmetic infixes"),
#   };
#   Ok(Spanned::new(left.span, Token::Num(value)))
# }
#
# fn fold_postfix<'inp>(operand: Item, _close: Item, _: &mut Ir<'inp>) -> PResult<'inp, Item, Cx<'inp>> {
#   Ok(operand) // the table has no postfix row, so this fold never runs
# }
use tokora::next::{parse::parse, pratt::PrattTable};

fn calc_expr<'inp>(inp: &mut Ir<'inp>) -> PResult<'inp, f64, Cx<'inp>> {
  // The table's `f64` says which `PrattToken` rows are meant; `Power` how tightly they bind.
  let table = PrattTable::<f64, Power>::new();
  // `Ok(None)` means the next token begins no expression at all.
  match inp.pratt(table, fold_prefix, fold_infix, fold_postfix)? {
    Some(tok) => match tok.data {
      Token::Num(n) => Ok(n),
      _ => unreachable!(),
    },
    None => Err(CalcError::UnexpectedEot.into()),
  }
}

let eval = |src| parse::<Cx<'_>, _>(calc_expr, src);

# // `^` folds through `f64::powf`, and Miri intentionally perturbs transcendental floats to catch
# // code that assumes bit-exact results across platforms — so this table compares with a small
# // epsilon instead of `assert_eq!`. The taught values themselves are unchanged.
# fn assert_close(got: f64, want: f64) {
#   assert!((got - want).abs() < 1e-9, "{got} != {want}");
# }
assert_close(eval("1 + 2 * 3").unwrap(), 7.0);   // `*` binds tighter than `+`  → 1 + (2 * 3)
assert_close(eval("2 ^ 3 ^ 2").unwrap(), 512.0); // `^` is RIGHT-assoc          → 2 ^ (3 ^ 2)
assert_close(eval("-2 ^ 2").unwrap(), -4.0);     // `^` outranks unary `-`      → -(2 ^ 2)
assert_close(eval("10 / 2 / 5").unwrap(), 1.0);  // `/` is left-assoc           → (10 / 2) / 5
```

## Reproduce the maintained assertion table

The assertions above *are* the maintained binary's assertion table: precedence (`1 + 2 * 3`),
right-associative `2 ^ 3 ^ 2`, unary minus versus exponentiation, and left-associative division. They are the behavior contract for the evaluator. For the full runnable
program — the same code driven from a `main` that prints each result — run:

```sh
cargo run -p tokora --example calculator --features logos
```

You have now followed the complete calculator inline: a Logos lexer, a self-classifying
`PrattToken`, three named folds, and a one-call `calc_expr`, evaluating real expressions to `f64`
with no AST allocated. Next: [chapter 13](super::ch13_s_expression_example).
