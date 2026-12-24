# 2. First parsers

A tokora parser is a **plain function** over an [`Input`](crate::next::Input): take a token,
decide, take the next. Nothing lexes the whole source first. The input asks the lexer for a token
when the parser asks for one, and keeps what may be asked for again. That is why every signature in
this guide carries the input's lifetime `'inp`.

The two calls this chapter leans on:

- [`next`](crate::next::Input::next) — take the next token, whatever it is (`Ok(None)` at the end
  of the source);
- [`try_expect`](crate::next::Input::try_expect) — show the next token to a test and **take** it if
  the test says yes (you get the token), or leave it (`Ok(None)`). This one-token look-or-take is
  the workhorse of hand-written parsers.

## A typed error and the two ways to fail

A parser returns [`PResult`](crate::next::PResult): its output, or a
[`Failure`](crate::next::Failure). There are two:

- `Failure::Error(e)` — the text is wrong. `e` is *your* error type.
- `Failure::Halt(h)` — the parse **stopped**: a budget is spent, the nesting is too deep, or the
  source may still go on. No rule of your grammar can answer that, so no look or choice takes it
  for "not here".

`?` turns your error into a `Failure`. What tokora finds wrong is a type of its own —
[`UnexpectedToken`](crate::error::UnexpectedToken) for a token in the wrong place,
[`UnexpectedEot`](crate::error::UnexpectedEot) for a source that ends too early — and your error
type needs a `From` for each one your grammar can meet. The compiler checks exactly that: a missing
`From` is an error at the call that needs it. The lexer's error has its `From` too.

## A first parser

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
use tokora::{
  error::{Unclosed, UnexpectedEot, UnexpectedToken},
  next::{Context, Failure, FatalContext, Input, PResult, parse::parse},
};

// Calc's parse error. One variant per failure family; the `From` impls are
// what let tokora's own findings become it.
#[derive(Debug, Clone, PartialEq)]
enum CalcError {
  Lex,           // bytes that are no token at all
  Unexpected,    // a wrong token in a right place
  UnexpectedEnd, // input ended mid-statement
}

impl From<LexError> for CalcError {
  fn from(_: LexError) -> Self {
    CalcError::Lex
  }
}
impl<'a, T, K: Clone, S, G: ?Sized> From<UnexpectedToken<'a, T, K, S, G>> for CalcError {
  fn from(_: UnexpectedToken<'a, T, K, S, G>) -> Self {
    CalcError::Unexpected
  }
}
impl<O, G: ?Sized, K: Clone + 'static> From<UnexpectedEot<O, G, K>> for CalcError {
  fn from(_: UnexpectedEot<O, G, K>) -> Self {
    CalcError::UnexpectedEnd
  }
}
impl<D, S, G: ?Sized> From<Unclosed<D, S, G>> for CalcError {
  fn from(_: Unclosed<D, S, G>) -> Self {
    CalcError::UnexpectedEnd
  }
}

// What every production of Calc asks of its context, said once.
trait Calc<'inp>: Context<'inp, Lexer = CalcLexer<'inp>, Error = CalcError> {}
impl<'inp, C> Calc<'inp> for C where C: Context<'inp, Lexer = CalcLexer<'inp>, Error = CalcError> {}

/// Parses `let <ident> = <int> ;` and returns the binding.
fn parse_let<'inp, C: Calc<'inp>>(
  inp: &mut Input<'inp, C>,
) -> PResult<'inp, (&'inp str, i64), C> {
  if inp.try_expect(|t| matches!(t.data, Tok::Let))?.is_none() {
    return Err(CalcError::Unexpected.into());
  }
  let Some(name) = inp.try_expect(|t| matches!(t.data, Tok::Ident))? else {
    return Err(CalcError::Unexpected.into());
  };
  // No copy: the text is borrowed from the source.
  let name = inp.text(&name.span);
  if inp.try_expect(|t| matches!(t.data, Tok::Assign))?.is_none() {
    return Err(CalcError::Unexpected.into());
  }
  let value = match inp.next()? {
    Some(tok) => match tok.data {
      Tok::Int(n) => n,
      _ => return Err(CalcError::Unexpected.into()),
    },
    None => return Err(CalcError::UnexpectedEnd.into()),
  };
  if inp.try_expect(|t| matches!(t.data, Tok::Semi))?.is_none() {
    return Err(CalcError::Unexpected.into());
  }
  Ok((name, value))
}

// The context: which lexer, and which error.
type Cx<'inp> = FatalContext<'inp, CalcLexer<'inp>, CalcError>;

// Run it over a source.
let binding = parse::<Cx<'_>, _>(parse_let::<Cx<'_>>, "let answer = 42 ;");
assert_eq!(binding, Ok(("answer", 42)));

// A wrong text comes back as the grammar's error.
let missing_eq = parse::<Cx<'_>, _>(parse_let::<Cx<'_>>, "let answer 42 ;");
assert_eq!(missing_eq, Err(Failure::Error(CalcError::Unexpected)));
```

## The context

`parse_let` is generic over one type, `C`. It is the **context** of a parse
([`Context`](crate::next::Context)): everything a parse needs besides the source.

| part | what it is |
|---|---|
| `Lexer` | the lexer |
| `Error` | your error type |
| `Emitter` | what becomes of an error that a parse can go on after |
| `Lang` | a marker for a crate with more than one language |
| `Memory` | where lexed tokens stay while something may ask for them again |

A production asks of `C` what its body depends on — here the lexer and the error type — and leaves
the rest open. Say it once as a trait, as `Calc` above does, and every production has one bound.
The same function then runs under any emitter and any memory.

[`FatalContext`](crate::next::FatalContext) is the context to begin with: the
[`Fatal`](crate::next::Fatal) emitter, which ends the parse at the first error it is told.
[`ParserContext`](crate::next::ParserContext) names each part.

## Three ways to run a parser

- [`parse`](crate::next::parse::parse)`(parser, src)` — the context says which emitter, and it
  starts with a new one.
- [`parse_with`](crate::next::parse::parse_with)`(parser, src, state, emitter, limits)` — you give
  the lexer's state, the emitter and the [`Limits`](crate::next::Limits), and get the emitter back.
- [`Input::new`](crate::next::Input::new)`(src, emitter)` — make the input yourself and call the
  parser on it. An input lives as long as its source, so a parse that is kept open is a value.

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
fn one_int<'inp, C: Calc<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, i64, C> {
  match inp.next()? {
    Some(tok) => match tok.data {
      Tok::Int(n) => Ok(n),
      _ => Err(CalcError::Unexpected.into()),
    },
    None => Err(CalcError::UnexpectedEnd.into()),
  }
}

let mut inp = Input::<Cx<'_>>::new("42 7", Fatal);
assert_eq!(one_int(&mut inp), Ok(42));
assert_eq!(one_int(&mut inp), Ok(7));
assert!(one_int(&mut inp).is_err());
```

[Chapter 7](super::ch07_diagnostics) is where the context earns its keep: the very same parsers,
with a *collecting* emitter, gather every diagnostic instead of stopping at the first. The full
catalog is the [errors, emitters & context reference](super::ref_errors_emitters_context).

## `expect`: mismatches with a name

The manual `try_expect`-then-`Err` above works, but the error says nothing about *what* was
expected. The [`expect`](crate::next::combinator::expect) parser takes one token and, when it is
the wrong one, fails with an [`UnexpectedToken`](crate::error::UnexpectedToken) that carries an
[`Expected`](crate::utils::Expected) — the machine-readable "expected integer, found `;`" half of a
diagnostic (chapter 7 renders it). At the end of the source it fails with
[`UnexpectedEot`](crate::error::UnexpectedEot):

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
  next::{Failure, ParseInput, combinator::expect, parse::parse},
  utils::Expected,
};

fn parse_int<'inp, C: Calc<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, i64, C> {
  // The test names what it wants; a mismatch becomes a structured error.
  let tok = expect(|t: &Tok| {
    if matches!(t, Tok::Int(_)) {
      Ok(())
    } else {
      Err(Expected::one(TokKind::Int))
    }
  })
  .parse_input(inp)?;
  match tok {
    Tok::Int(n) => Ok(n),
    _ => unreachable!("the test admits only integers"),
  }
}

let int = |src| parse::<Cx<'_>, _>(parse_int::<Cx<'_>>, src);
assert_eq!(int("7"), Ok(7));
// Mismatch: an UnexpectedToken, turned into your error by its `From`.
assert_eq!(int(";"), Err(Failure::Error(CalcError::Unexpected)));
// The source ends too early: UnexpectedEot.
assert_eq!(int(""), Err(Failure::Error(CalcError::UnexpectedEnd)));
```

Where a kind says all you need, the input has it without a test:
[`eat`](crate::next::Input::eat)`(kind)` takes a token of that kind if it is next, and
[`expect`](crate::next::Input::expect)`(kind)` asks for it.

`parse_let` and `parse_int` compose by ordinary function calls — that is most of tokora's
composition story already. The next chapter adds the combinator layer for the repetitive
shapes. Next: [chapter 3](super::ch03_combinators).
