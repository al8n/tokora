# Reference: combinators & atoms

The tutorial chapters build Calc with a slice of the combinator surface. This chapter is the
**catalog**: every combinator method and free function, the repetition builder, the error types and
the feature matrix — each with a small compiling use.

The two core traits are [`ParseInput`](crate::next::ParseInput) (gives a value or fails) and
[`TryParseInput`](crate::next::TryParseInput) (may also *decline*, having taken nothing); both are
introduced in [chapter 2](super::ch02_parsers) and [chapter 3](super::ch03_combinators). A function
`fn(&mut Input<'inp, C>) -> PResult<'inp, O, C>` is a `ParseInput`, and one whose output is a
`ParseAttempt<O>` is a `TryParseInput`. Every parser runs over a whole source and over one that may
go on alike ([chapter 9](super::ch09_streaming)).

A parser's output is a type of the parser (`ParseInput::Output`), and everything else that it needs
it reads from the context. A parser that is no function names its context: `expect(..)` on its own
is `Expect<_, C>`, and `C` is inferred from the input that it is run on.

## How to read this reference

- **Signatures** are trimmed in `text` blocks; the compiling ` ```rust ` blocks show minimal uses.
- Every example shares one hidden scaffold: a small lexer written by hand, `CharLexer`, over
  one-character tokens (`Digit`, `Ident`, and `,` `;` `+` `*` `(` `)` `[` `]`), an `Error` with a
  `From` for everything that a combinator can find, and `Ctx`, a
  [`FatalContext`](crate::next::FatalContext) over the two. `In<'a>` is `Input<'a, Ctx<'a>>`.
- The examples fix a concrete context for brevity. A parser that is to run under any emitter is
  generic over `C` ([chapter 2](super::ch02_parsers)).

---

## Atoms — parsers from nothing

| Atom | Gives | One-liner |
|------|-------|-----------|
| [`any()`](crate::next::combinator::any) | the token | take one token of any kind; fails at the end |
| [`expect(check)`](crate::next::combinator::expect) | the token | take one token that `check` accepts, else an `UnexpectedToken` |
| [`try_expect(check)`](crate::next::combinator::try_expect) | the token | the same, but *declines* |
| [`just(kind)`](crate::next::combinator::just) | the token's span | a token of this kind |
| [`punct::<P, _>()`](crate::next::combinator::punct) | the mark | a punctuation mark as a type |
| [`ident()`](crate::next::combinator::ident), [`keyword()`](crate::next::combinator::keyword), [`keyword_exact(w)`](crate::next::combinator::keyword_exact) | a name, a keyword | see the [vocabulary reference](super::ref_vocabulary_macros_features) |
| [`empty()`](crate::next::combinator::empty) | `()` | succeed, take nothing |
| [`todo()`](crate::next::combinator::todo) | `O` | type-checks as any parser, **panics** if run |
| [`fail(f)`](crate::next::combinator::fail) | `O` | always fail with `f()` |

**A wrong token stays** where it stands: `just`, `punct`, and the parsers of names and words name it in
the error and leave it to whoever recovers. `expect` alone takes the token either way.

[`expect`](crate::next::combinator::expect) is preferred over `any()` plus a filter because it
gives an [`expected …, found …`](crate::error::UnexpectedToken) error from the
[`Expected`](crate::utils::Expected) that the check returns.

When the token's **payload** is what you want, the input has it as one operation:
[`try_expect_take`](crate::next::Input::try_expect_take) tests the next token by reference, takes
it, and moves it *by value* into a function that lifts the payload out with no clone.

```rust
# use core::{convert::Infallible, fmt};
# use tokora::{
#   SimpleSpan, Token,
#   error::{FullContainer, MissingSyntax, TooFew, TooMany, Unclosed, UnexpectedEot, UnexpectedToken},
#   next::{
#     Aside, FatalContext, Input, Lexer, PResult, Scan,
#     problem::{MissingSeparator, UnexpectedSeparator},
#   },
#   punct::{CloseBracket, CloseParen, Comma, OpenBracket, OpenParen, Semicolon},
#   token::PunctuatorToken,
# };
# #[derive(Debug, PartialEq)]
# struct Error;
# impl From<Infallible> for Error { fn from(e: Infallible) -> Self { match e {} } }
# impl<'a, T, K: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, K, S, Lang>> for Error { fn from(_: UnexpectedToken<'a, T, K, S, Lang>) -> Self { Error } }
# impl<'a, K: Clone, O, At, Lang: ?Sized> From<MissingSeparator<'a, K, O, At, Lang>> for Error { fn from(_: MissingSeparator<'a, K, O, At, Lang>) -> Self { Error } }
# impl<'a, T, K: Clone, S, At, Lang: ?Sized> From<UnexpectedSeparator<'a, T, K, S, At, Lang>> for Error { fn from(_: UnexpectedSeparator<'a, T, K, S, At, Lang>) -> Self { Error } }
# impl<O, Lang: ?Sized, Set: Clone + 'static> From<UnexpectedEot<O, Lang, Set>> for Error { fn from(_: UnexpectedEot<O, Lang, Set>) -> Self { Error } }
# impl<D, S, Lang: ?Sized> From<Unclosed<D, S, Lang>> for Error { fn from(_: Unclosed<D, S, Lang>) -> Self { Error } }
# impl<O, Lang: ?Sized> From<MissingSyntax<O, Lang>> for Error { fn from(_: MissingSyntax<O, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<FullContainer<S, Lang>> for Error { fn from(_: FullContainer<S, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<TooFew<S, Lang>> for Error { fn from(_: TooFew<S, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<TooMany<S, Lang>> for Error { fn from(_: TooMany<S, Lang>) -> Self { Error } }
# #[derive(Debug, Clone, PartialEq)]
# enum Tok { Digit(u32), Ident(char), Comma, Semi, Plus, Star, LParen, RParen, LBracket, RBracket }
# #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
# enum Kind { Digit, Ident, Comma, Semi, Plus, Star, LParen, RParen, LBracket, RBracket }
# impl fmt::Display for Kind { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{self:?}") } }
# impl Token<'_> for Tok {
#   type Kind = Kind;
#   type Error = Infallible;
#   const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;
#   fn kind(&self) -> Kind { match self {
#     Tok::Digit(_) => Kind::Digit, Tok::Ident(_) => Kind::Ident, Tok::Comma => Kind::Comma,
#     Tok::Semi => Kind::Semi, Tok::Plus => Kind::Plus, Tok::Star => Kind::Star,
#     Tok::LParen => Kind::LParen, Tok::RParen => Kind::RParen,
#     Tok::LBracket => Kind::LBracket, Tok::RBracket => Kind::RBracket } }
#   fn is_trivia(&self) -> bool { false }
# }
# impl PunctuatorToken<'_> for Tok {
#   fn comma() -> Option<Kind> { Some(Kind::Comma) }
#   fn semicolon() -> Option<Kind> { Some(Kind::Semi) }
#   fn open_paren() -> Option<Kind> { Some(Kind::LParen) }
#   fn close_paren() -> Option<Kind> { Some(Kind::RParen) }
#   fn open_bracket() -> Option<Kind> { Some(Kind::LBracket) }
#   fn close_bracket() -> Option<Kind> { Some(Kind::RBracket) }
# }
# impl From<Comma<(), (), ()>> for Kind { fn from(_: Comma<(), (), ()>) -> Self { Kind::Comma } }
# impl From<Semicolon<(), (), ()>> for Kind { fn from(_: Semicolon<(), (), ()>) -> Self { Kind::Semi } }
# impl From<OpenParen<(), (), ()>> for Kind { fn from(_: OpenParen<(), (), ()>) -> Self { Kind::LParen } }
# impl From<CloseParen<(), (), ()>> for Kind { fn from(_: CloseParen<(), (), ()>) -> Self { Kind::RParen } }
# impl From<OpenBracket<(), (), ()>> for Kind { fn from(_: OpenBracket<(), (), ()>) -> Self { Kind::LBracket } }
# impl From<CloseBracket<(), (), ()>> for Kind { fn from(_: CloseBracket<(), (), ()>) -> Self { Kind::RBracket } }
# struct CharLexer;
# impl<'a> Lexer<'a> for CharLexer {
#   type Offset = usize; type Source = str; type Token = Tok; type State = (); type Scratch = (); type Span = SimpleSpan;
#   fn scan(src: &'a str, mut at: usize, _: &mut (), out: &mut Aside<Tok, Infallible>, _: &mut ()) -> Scan<Kind> {
#     let bytes = src.as_bytes();
#     while bytes.get(at) == Some(&b' ') { at += 1; }
#     let Some(&byte) = bytes.get(at) else { return Scan::End { at } };
#     let c = byte as char;
#     let kind = match c {
#       '0'..='9' => { out.token(Tok::Digit(c as u32 - '0' as u32)); Kind::Digit }
#       ',' => Kind::Comma, ';' => Kind::Semi, '+' => Kind::Plus, '*' => Kind::Star,
#       '(' => Kind::LParen, ')' => Kind::RParen, '[' => Kind::LBracket, ']' => Kind::RBracket,
#       _ => { out.token(Tok::Ident(c)); Kind::Ident }
#     };
#     Scan::Token { kind, start: at, end: at + 1 }
#   }
#   fn token(kind: Kind, _: &'a str) -> Tok {
#     match kind {
#       Kind::Comma => Tok::Comma, Kind::Semi => Tok::Semi, Kind::Plus => Tok::Plus,
#       Kind::Star => Tok::Star, Kind::LParen => Tok::LParen, Kind::RParen => Tok::RParen,
#       Kind::LBracket => Tok::LBracket, Kind::RBracket => Tok::RBracket,
#       Kind::Digit | Kind::Ident => unreachable!("left aside"),
#     }
#   }
# }
# type Ctx<'a> = FatalContext<'a, CharLexer, Error>;
# type In<'a> = Input<'a, Ctx<'a>>;
use tokora::{
  next::{ParseInput as _, combinator::{any, empty, expect, fail}, parse::parse},
  utils::Expected,
};

// `any()` — any one token.
fn first<'a>(inp: &mut In<'a>) -> PResult<'a, Tok, Ctx<'a>> {
  any().parse_input(inp)
}
assert_eq!(parse::<Ctx<'_>, _>(first, "+").unwrap(), Tok::Plus);

// `expect(check)` — a specific token, with a typed error otherwise.
fn a_plus<'a>(inp: &mut In<'a>) -> PResult<'a, Tok, Ctx<'a>> {
  expect(|t: &Tok| if matches!(t, Tok::Plus) { Ok(()) } else { Err(Expected::one(Kind::Plus)) })
    .parse_input(inp)
}
assert_eq!(parse::<Ctx<'_>, _>(a_plus, "+").unwrap(), Tok::Plus);
assert!(parse::<Ctx<'_>, _>(a_plus, "*").is_err());

// `empty()` — succeed, taking nothing; `fail(f)` — always fail.
fn nothing<'a>(inp: &mut In<'a>) -> PResult<'a, (), Ctx<'a>> {
  empty().parse_input(inp)
}
fn boom<'a>(inp: &mut In<'a>) -> PResult<'a, (), Ctx<'a>> {
  fail(|| Error).parse_input(inp)
}
assert!(parse::<Ctx<'_>, _>(nothing, "").is_ok());
assert!(parse::<Ctx<'_>, _>(boom, "+").is_err());

// `try_expect_take` — test by reference, then take the payload by value.
fn digit_value<'a>(inp: &mut In<'a>) -> PResult<'a, u32, Ctx<'a>> {
  let value = inp.try_expect_take(
    |t| matches!(t.data, Tok::Digit(_)),
    |token| match token.data {
      Tok::Digit(n) => Ok(n),
      _ => Err(Error.into()),
    },
  )?;
  value.ok_or_else(|| Error.into())
}
assert_eq!(parse::<Ctx<'_>, _>(digit_value, "7").unwrap(), 7);
assert!(parse::<Ctx<'_>, _>(digit_value, "+").is_err());
```

---

## Transforming output

All are methods on [`ParseInput`](crate::next::ParseInput). Each has a `_with` form that is also
handed a [`ParseState`](crate::next::ParseState): the span and text of what was taken, and the
emitter.

| Method | Shape | One-liner |
|--------|-------|-----------|
| [`map`](crate::next::ParseInput::map) | `FnMut(O) -> U` | transform the output |
| [`filter`](crate::next::ParseInput::filter) | `FnMut(&O) -> Result<(), E>` | keep the value, or fail |
| [`filter_map`](crate::next::ParseInput::filter_map) | `FnMut(O) -> Result<U, E>` | transform or fail in one step |
| [`and_then`](crate::next::ParseInput::and_then) | `FnMut(O) -> Result<U, E>` | the same, under the other name |
| [`validate`](crate::next::ParseInput::validate) | `FnMut(&O) -> Result<(), E>` | assert a rule, keep the value |
| [`unwrap`](crate::next::ParseInput::unwrap) | `Option<O>` → `O` | unwrap an `Option` output, **panic** on `None` |

```rust
# use core::{convert::Infallible, fmt};
# use tokora::{
#   SimpleSpan, Token,
#   error::{FullContainer, MissingSyntax, TooFew, TooMany, Unclosed, UnexpectedEot, UnexpectedToken},
#   next::{
#     Aside, FatalContext, Input, Lexer, PResult, Scan,
#     problem::{MissingSeparator, UnexpectedSeparator},
#   },
#   punct::{CloseBracket, CloseParen, Comma, OpenBracket, OpenParen, Semicolon},
#   token::PunctuatorToken,
# };
# #[derive(Debug, PartialEq)]
# struct Error;
# impl From<Infallible> for Error { fn from(e: Infallible) -> Self { match e {} } }
# impl<'a, T, K: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, K, S, Lang>> for Error { fn from(_: UnexpectedToken<'a, T, K, S, Lang>) -> Self { Error } }
# impl<'a, K: Clone, O, At, Lang: ?Sized> From<MissingSeparator<'a, K, O, At, Lang>> for Error { fn from(_: MissingSeparator<'a, K, O, At, Lang>) -> Self { Error } }
# impl<'a, T, K: Clone, S, At, Lang: ?Sized> From<UnexpectedSeparator<'a, T, K, S, At, Lang>> for Error { fn from(_: UnexpectedSeparator<'a, T, K, S, At, Lang>) -> Self { Error } }
# impl<O, Lang: ?Sized, Set: Clone + 'static> From<UnexpectedEot<O, Lang, Set>> for Error { fn from(_: UnexpectedEot<O, Lang, Set>) -> Self { Error } }
# impl<D, S, Lang: ?Sized> From<Unclosed<D, S, Lang>> for Error { fn from(_: Unclosed<D, S, Lang>) -> Self { Error } }
# impl<O, Lang: ?Sized> From<MissingSyntax<O, Lang>> for Error { fn from(_: MissingSyntax<O, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<FullContainer<S, Lang>> for Error { fn from(_: FullContainer<S, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<TooFew<S, Lang>> for Error { fn from(_: TooFew<S, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<TooMany<S, Lang>> for Error { fn from(_: TooMany<S, Lang>) -> Self { Error } }
# #[derive(Debug, Clone, PartialEq)]
# enum Tok { Digit(u32), Ident(char), Comma, Semi, Plus, Star, LParen, RParen, LBracket, RBracket }
# #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
# enum Kind { Digit, Ident, Comma, Semi, Plus, Star, LParen, RParen, LBracket, RBracket }
# impl fmt::Display for Kind { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{self:?}") } }
# impl Token<'_> for Tok {
#   type Kind = Kind;
#   type Error = Infallible;
#   const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;
#   fn kind(&self) -> Kind { match self {
#     Tok::Digit(_) => Kind::Digit, Tok::Ident(_) => Kind::Ident, Tok::Comma => Kind::Comma,
#     Tok::Semi => Kind::Semi, Tok::Plus => Kind::Plus, Tok::Star => Kind::Star,
#     Tok::LParen => Kind::LParen, Tok::RParen => Kind::RParen,
#     Tok::LBracket => Kind::LBracket, Tok::RBracket => Kind::RBracket } }
#   fn is_trivia(&self) -> bool { false }
# }
# impl PunctuatorToken<'_> for Tok {
#   fn comma() -> Option<Kind> { Some(Kind::Comma) }
#   fn semicolon() -> Option<Kind> { Some(Kind::Semi) }
#   fn open_paren() -> Option<Kind> { Some(Kind::LParen) }
#   fn close_paren() -> Option<Kind> { Some(Kind::RParen) }
#   fn open_bracket() -> Option<Kind> { Some(Kind::LBracket) }
#   fn close_bracket() -> Option<Kind> { Some(Kind::RBracket) }
# }
# impl From<Comma<(), (), ()>> for Kind { fn from(_: Comma<(), (), ()>) -> Self { Kind::Comma } }
# impl From<Semicolon<(), (), ()>> for Kind { fn from(_: Semicolon<(), (), ()>) -> Self { Kind::Semi } }
# impl From<OpenParen<(), (), ()>> for Kind { fn from(_: OpenParen<(), (), ()>) -> Self { Kind::LParen } }
# impl From<CloseParen<(), (), ()>> for Kind { fn from(_: CloseParen<(), (), ()>) -> Self { Kind::RParen } }
# impl From<OpenBracket<(), (), ()>> for Kind { fn from(_: OpenBracket<(), (), ()>) -> Self { Kind::LBracket } }
# impl From<CloseBracket<(), (), ()>> for Kind { fn from(_: CloseBracket<(), (), ()>) -> Self { Kind::RBracket } }
# struct CharLexer;
# impl<'a> Lexer<'a> for CharLexer {
#   type Offset = usize; type Source = str; type Token = Tok; type State = (); type Scratch = (); type Span = SimpleSpan;
#   fn scan(src: &'a str, mut at: usize, _: &mut (), out: &mut Aside<Tok, Infallible>, _: &mut ()) -> Scan<Kind> {
#     let bytes = src.as_bytes();
#     while bytes.get(at) == Some(&b' ') { at += 1; }
#     let Some(&byte) = bytes.get(at) else { return Scan::End { at } };
#     let c = byte as char;
#     let kind = match c {
#       '0'..='9' => { out.token(Tok::Digit(c as u32 - '0' as u32)); Kind::Digit }
#       ',' => Kind::Comma, ';' => Kind::Semi, '+' => Kind::Plus, '*' => Kind::Star,
#       '(' => Kind::LParen, ')' => Kind::RParen, '[' => Kind::LBracket, ']' => Kind::RBracket,
#       _ => { out.token(Tok::Ident(c)); Kind::Ident }
#     };
#     Scan::Token { kind, start: at, end: at + 1 }
#   }
#   fn token(kind: Kind, _: &'a str) -> Tok {
#     match kind {
#       Kind::Comma => Tok::Comma, Kind::Semi => Tok::Semi, Kind::Plus => Tok::Plus,
#       Kind::Star => Tok::Star, Kind::LParen => Tok::LParen, Kind::RParen => Tok::RParen,
#       Kind::LBracket => Tok::LBracket, Kind::RBracket => Tok::RBracket,
#       Kind::Digit | Kind::Ident => unreachable!("left aside"),
#     }
#   }
# }
# type Ctx<'a> = FatalContext<'a, CharLexer, Error>;
# type In<'a> = Input<'a, Ctx<'a>>;
use tokora::{
  next::{ParseAttempt, ParseInput as _, combinator::{expect, opt}, parse::parse},
  utils::Expected,
};

fn a_digit<'a>(inp: &mut In<'a>) -> PResult<'a, Tok, Ctx<'a>> {
  expect(|t: &Tok| if matches!(t, Tok::Digit(_)) { Ok(()) } else { Err(Expected::one(Kind::Digit)) })
    .parse_input(inp)
}
fn try_digit<'a>(inp: &mut In<'a>) -> PResult<'a, ParseAttempt<u32>, Ctx<'a>> {
  Ok(match inp.try_expect(|t| matches!(t.data, Tok::Digit(_)))? {
    Some(token) => match token.data { Tok::Digit(n) => ParseAttempt::Accept(n), _ => unreachable!() },
    None => ParseAttempt::Decline,
  })
}

// filter_map: token → value, or fail
fn value<'a>(inp: &mut In<'a>) -> PResult<'a, u32, Ctx<'a>> {
  a_digit.filter_map(|t| match t { Tok::Digit(n) => Ok(n), _ => Err(Error) }).parse_input(inp)
}
assert_eq!(parse::<Ctx<'_>, _>(value, "7").unwrap(), 7);

// map + validate: the value, which has to be even
fn even<'a>(inp: &mut In<'a>) -> PResult<'a, u32, Ctx<'a>> {
  a_digit
    .map(|t| match t { Tok::Digit(n) => n, _ => 0 })
    .validate(|n: &u32| if n % 2 == 0 { Ok(()) } else { Err(Error) })
    .parse_input(inp)
}
assert_eq!(parse::<Ctx<'_>, _>(even, "4").unwrap(), 4);
assert!(parse::<Ctx<'_>, _>(even, "5").is_err());

// unwrap: an `opt` output, unwrapped
fn required<'a>(inp: &mut In<'a>) -> PResult<'a, u32, Ctx<'a>> {
  opt(try_digit).unwrap().parse_input(inp)
}
assert_eq!(parse::<Ctx<'_>, _>(required, "9").unwrap(), 9);
```

---

## Shaping — spans, texts, ignoring

| Method | Gives |
|--------|-------|
| [`spanned`](crate::next::ParseInput::spanned) | `Spanned<O, Span>` — output + its span |
| [`sliced`](crate::next::ParseInput::sliced) | `Sliced<O, Slice>` — output + its text |
| [`located`](crate::next::ParseInput::located) | `Located<O, Span, Slice>` — both |
| [`ignored`](crate::next::ParseInput::ignored) | `()` — drop the output, keep what was taken |
| [`by_ref`](crate::next::ParseInput::by_ref) | use a parser without moving it |

The place of a parser is from the first token that it took to the last: blanks that the lexer
skips around it are no part of it.

```rust
# use core::{convert::Infallible, fmt};
# use tokora::{
#   SimpleSpan, Token,
#   error::{FullContainer, MissingSyntax, TooFew, TooMany, Unclosed, UnexpectedEot, UnexpectedToken},
#   next::{
#     Aside, FatalContext, Input, Lexer, PResult, Scan,
#     problem::{MissingSeparator, UnexpectedSeparator},
#   },
#   punct::{CloseBracket, CloseParen, Comma, OpenBracket, OpenParen, Semicolon},
#   token::PunctuatorToken,
# };
# #[derive(Debug, PartialEq)]
# struct Error;
# impl From<Infallible> for Error { fn from(e: Infallible) -> Self { match e {} } }
# impl<'a, T, K: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, K, S, Lang>> for Error { fn from(_: UnexpectedToken<'a, T, K, S, Lang>) -> Self { Error } }
# impl<'a, K: Clone, O, At, Lang: ?Sized> From<MissingSeparator<'a, K, O, At, Lang>> for Error { fn from(_: MissingSeparator<'a, K, O, At, Lang>) -> Self { Error } }
# impl<'a, T, K: Clone, S, At, Lang: ?Sized> From<UnexpectedSeparator<'a, T, K, S, At, Lang>> for Error { fn from(_: UnexpectedSeparator<'a, T, K, S, At, Lang>) -> Self { Error } }
# impl<O, Lang: ?Sized, Set: Clone + 'static> From<UnexpectedEot<O, Lang, Set>> for Error { fn from(_: UnexpectedEot<O, Lang, Set>) -> Self { Error } }
# impl<D, S, Lang: ?Sized> From<Unclosed<D, S, Lang>> for Error { fn from(_: Unclosed<D, S, Lang>) -> Self { Error } }
# impl<O, Lang: ?Sized> From<MissingSyntax<O, Lang>> for Error { fn from(_: MissingSyntax<O, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<FullContainer<S, Lang>> for Error { fn from(_: FullContainer<S, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<TooFew<S, Lang>> for Error { fn from(_: TooFew<S, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<TooMany<S, Lang>> for Error { fn from(_: TooMany<S, Lang>) -> Self { Error } }
# #[derive(Debug, Clone, PartialEq)]
# enum Tok { Digit(u32), Ident(char), Comma, Semi, Plus, Star, LParen, RParen, LBracket, RBracket }
# #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
# enum Kind { Digit, Ident, Comma, Semi, Plus, Star, LParen, RParen, LBracket, RBracket }
# impl fmt::Display for Kind { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{self:?}") } }
# impl Token<'_> for Tok {
#   type Kind = Kind;
#   type Error = Infallible;
#   const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;
#   fn kind(&self) -> Kind { match self {
#     Tok::Digit(_) => Kind::Digit, Tok::Ident(_) => Kind::Ident, Tok::Comma => Kind::Comma,
#     Tok::Semi => Kind::Semi, Tok::Plus => Kind::Plus, Tok::Star => Kind::Star,
#     Tok::LParen => Kind::LParen, Tok::RParen => Kind::RParen,
#     Tok::LBracket => Kind::LBracket, Tok::RBracket => Kind::RBracket } }
#   fn is_trivia(&self) -> bool { false }
# }
# impl PunctuatorToken<'_> for Tok {
#   fn comma() -> Option<Kind> { Some(Kind::Comma) }
#   fn semicolon() -> Option<Kind> { Some(Kind::Semi) }
#   fn open_paren() -> Option<Kind> { Some(Kind::LParen) }
#   fn close_paren() -> Option<Kind> { Some(Kind::RParen) }
#   fn open_bracket() -> Option<Kind> { Some(Kind::LBracket) }
#   fn close_bracket() -> Option<Kind> { Some(Kind::RBracket) }
# }
# impl From<Comma<(), (), ()>> for Kind { fn from(_: Comma<(), (), ()>) -> Self { Kind::Comma } }
# impl From<Semicolon<(), (), ()>> for Kind { fn from(_: Semicolon<(), (), ()>) -> Self { Kind::Semi } }
# impl From<OpenParen<(), (), ()>> for Kind { fn from(_: OpenParen<(), (), ()>) -> Self { Kind::LParen } }
# impl From<CloseParen<(), (), ()>> for Kind { fn from(_: CloseParen<(), (), ()>) -> Self { Kind::RParen } }
# impl From<OpenBracket<(), (), ()>> for Kind { fn from(_: OpenBracket<(), (), ()>) -> Self { Kind::LBracket } }
# impl From<CloseBracket<(), (), ()>> for Kind { fn from(_: CloseBracket<(), (), ()>) -> Self { Kind::RBracket } }
# struct CharLexer;
# impl<'a> Lexer<'a> for CharLexer {
#   type Offset = usize; type Source = str; type Token = Tok; type State = (); type Scratch = (); type Span = SimpleSpan;
#   fn scan(src: &'a str, mut at: usize, _: &mut (), out: &mut Aside<Tok, Infallible>, _: &mut ()) -> Scan<Kind> {
#     let bytes = src.as_bytes();
#     while bytes.get(at) == Some(&b' ') { at += 1; }
#     let Some(&byte) = bytes.get(at) else { return Scan::End { at } };
#     let c = byte as char;
#     let kind = match c {
#       '0'..='9' => { out.token(Tok::Digit(c as u32 - '0' as u32)); Kind::Digit }
#       ',' => Kind::Comma, ';' => Kind::Semi, '+' => Kind::Plus, '*' => Kind::Star,
#       '(' => Kind::LParen, ')' => Kind::RParen, '[' => Kind::LBracket, ']' => Kind::RBracket,
#       _ => { out.token(Tok::Ident(c)); Kind::Ident }
#     };
#     Scan::Token { kind, start: at, end: at + 1 }
#   }
#   fn token(kind: Kind, _: &'a str) -> Tok {
#     match kind {
#       Kind::Comma => Tok::Comma, Kind::Semi => Tok::Semi, Kind::Plus => Tok::Plus,
#       Kind::Star => Tok::Star, Kind::LParen => Tok::LParen, Kind::RParen => Tok::RParen,
#       Kind::LBracket => Tok::LBracket, Kind::RBracket => Tok::RBracket,
#       Kind::Digit | Kind::Ident => unreachable!("left aside"),
#     }
#   }
# }
# type Ctx<'a> = FatalContext<'a, CharLexer, Error>;
# type In<'a> = Input<'a, Ctx<'a>>;
use tokora::{next::{ParseInput as _, combinator::any, parse::parse}, span::Spanned};

// `.spanned()` wraps the output with the span that it covers.
fn spanned<'a>(inp: &mut In<'a>) -> PResult<'a, Spanned<Tok, SimpleSpan>, Ctx<'a>> {
  any().spanned().parse_input(inp)
}
let token = parse::<Ctx<'_>, _>(spanned, " + ").unwrap();
assert_eq!(token.data, Tok::Plus);
assert_eq!((token.span.start(), token.span.end()), (1, 2));

// `.ignored()` keeps what was taken, drops the value.
fn ignored<'a>(inp: &mut In<'a>) -> PResult<'a, (), Ctx<'a>> {
  any().ignored().parse_input(inp)
}
assert!(parse::<Ctx<'_>, _>(ignored, "+").is_ok());
```

---

## Sequencing

A **delimited** shape is sequencing with the marks ignored — `open.ignore_then(body).then_ignore(close)`
— packaged ready-made as [`delimited`](crate::next::combinator::delimited) and
[`parens`](crate::next::combinator::parens) and its sisters ([Delimited shapes](#delimited-shapes)).

| Method | Keeps |
|--------|-------|
| [`then`](crate::next::ParseInput::then) | `(O, U)` |
| [`then_ignore`](crate::next::ParseInput::then_ignore) | `O` |
| [`ignore_then`](crate::next::ParseInput::ignore_then) | `U` |
| [`then_value`](crate::next::ParseInput::then_value) | `f()`, after `self` |

```rust
# use core::{convert::Infallible, fmt};
# use tokora::{
#   SimpleSpan, Token,
#   error::{FullContainer, MissingSyntax, TooFew, TooMany, Unclosed, UnexpectedEot, UnexpectedToken},
#   next::{
#     Aside, FatalContext, Input, Lexer, PResult, Scan,
#     problem::{MissingSeparator, UnexpectedSeparator},
#   },
#   punct::{CloseBracket, CloseParen, Comma, OpenBracket, OpenParen, Semicolon},
#   token::PunctuatorToken,
# };
# #[derive(Debug, PartialEq)]
# struct Error;
# impl From<Infallible> for Error { fn from(e: Infallible) -> Self { match e {} } }
# impl<'a, T, K: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, K, S, Lang>> for Error { fn from(_: UnexpectedToken<'a, T, K, S, Lang>) -> Self { Error } }
# impl<'a, K: Clone, O, At, Lang: ?Sized> From<MissingSeparator<'a, K, O, At, Lang>> for Error { fn from(_: MissingSeparator<'a, K, O, At, Lang>) -> Self { Error } }
# impl<'a, T, K: Clone, S, At, Lang: ?Sized> From<UnexpectedSeparator<'a, T, K, S, At, Lang>> for Error { fn from(_: UnexpectedSeparator<'a, T, K, S, At, Lang>) -> Self { Error } }
# impl<O, Lang: ?Sized, Set: Clone + 'static> From<UnexpectedEot<O, Lang, Set>> for Error { fn from(_: UnexpectedEot<O, Lang, Set>) -> Self { Error } }
# impl<D, S, Lang: ?Sized> From<Unclosed<D, S, Lang>> for Error { fn from(_: Unclosed<D, S, Lang>) -> Self { Error } }
# impl<O, Lang: ?Sized> From<MissingSyntax<O, Lang>> for Error { fn from(_: MissingSyntax<O, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<FullContainer<S, Lang>> for Error { fn from(_: FullContainer<S, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<TooFew<S, Lang>> for Error { fn from(_: TooFew<S, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<TooMany<S, Lang>> for Error { fn from(_: TooMany<S, Lang>) -> Self { Error } }
# #[derive(Debug, Clone, PartialEq)]
# enum Tok { Digit(u32), Ident(char), Comma, Semi, Plus, Star, LParen, RParen, LBracket, RBracket }
# #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
# enum Kind { Digit, Ident, Comma, Semi, Plus, Star, LParen, RParen, LBracket, RBracket }
# impl fmt::Display for Kind { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{self:?}") } }
# impl Token<'_> for Tok {
#   type Kind = Kind;
#   type Error = Infallible;
#   const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;
#   fn kind(&self) -> Kind { match self {
#     Tok::Digit(_) => Kind::Digit, Tok::Ident(_) => Kind::Ident, Tok::Comma => Kind::Comma,
#     Tok::Semi => Kind::Semi, Tok::Plus => Kind::Plus, Tok::Star => Kind::Star,
#     Tok::LParen => Kind::LParen, Tok::RParen => Kind::RParen,
#     Tok::LBracket => Kind::LBracket, Tok::RBracket => Kind::RBracket } }
#   fn is_trivia(&self) -> bool { false }
# }
# impl PunctuatorToken<'_> for Tok {
#   fn comma() -> Option<Kind> { Some(Kind::Comma) }
#   fn semicolon() -> Option<Kind> { Some(Kind::Semi) }
#   fn open_paren() -> Option<Kind> { Some(Kind::LParen) }
#   fn close_paren() -> Option<Kind> { Some(Kind::RParen) }
#   fn open_bracket() -> Option<Kind> { Some(Kind::LBracket) }
#   fn close_bracket() -> Option<Kind> { Some(Kind::RBracket) }
# }
# impl From<Comma<(), (), ()>> for Kind { fn from(_: Comma<(), (), ()>) -> Self { Kind::Comma } }
# impl From<Semicolon<(), (), ()>> for Kind { fn from(_: Semicolon<(), (), ()>) -> Self { Kind::Semi } }
# impl From<OpenParen<(), (), ()>> for Kind { fn from(_: OpenParen<(), (), ()>) -> Self { Kind::LParen } }
# impl From<CloseParen<(), (), ()>> for Kind { fn from(_: CloseParen<(), (), ()>) -> Self { Kind::RParen } }
# impl From<OpenBracket<(), (), ()>> for Kind { fn from(_: OpenBracket<(), (), ()>) -> Self { Kind::LBracket } }
# impl From<CloseBracket<(), (), ()>> for Kind { fn from(_: CloseBracket<(), (), ()>) -> Self { Kind::RBracket } }
# struct CharLexer;
# impl<'a> Lexer<'a> for CharLexer {
#   type Offset = usize; type Source = str; type Token = Tok; type State = (); type Scratch = (); type Span = SimpleSpan;
#   fn scan(src: &'a str, mut at: usize, _: &mut (), out: &mut Aside<Tok, Infallible>, _: &mut ()) -> Scan<Kind> {
#     let bytes = src.as_bytes();
#     while bytes.get(at) == Some(&b' ') { at += 1; }
#     let Some(&byte) = bytes.get(at) else { return Scan::End { at } };
#     let c = byte as char;
#     let kind = match c {
#       '0'..='9' => { out.token(Tok::Digit(c as u32 - '0' as u32)); Kind::Digit }
#       ',' => Kind::Comma, ';' => Kind::Semi, '+' => Kind::Plus, '*' => Kind::Star,
#       '(' => Kind::LParen, ')' => Kind::RParen, '[' => Kind::LBracket, ']' => Kind::RBracket,
#       _ => { out.token(Tok::Ident(c)); Kind::Ident }
#     };
#     Scan::Token { kind, start: at, end: at + 1 }
#   }
#   fn token(kind: Kind, _: &'a str) -> Tok {
#     match kind {
#       Kind::Comma => Tok::Comma, Kind::Semi => Tok::Semi, Kind::Plus => Tok::Plus,
#       Kind::Star => Tok::Star, Kind::LParen => Tok::LParen, Kind::RParen => Tok::RParen,
#       Kind::LBracket => Tok::LBracket, Kind::RBracket => Tok::RBracket,
#       Kind::Digit | Kind::Ident => unreachable!("left aside"),
#     }
#   }
# }
# type Ctx<'a> = FatalContext<'a, CharLexer, Error>;
# type In<'a> = Input<'a, Ctx<'a>>;
use tokora::next::{ParseInput as _, parse::parse};

fn digit<'a>(inp: &mut In<'a>) -> PResult<'a, u32, Ctx<'a>> {
  match inp.next()?.map(|t| t.data) { Some(Tok::Digit(n)) => Ok(n), _ => Err(Error.into()) }
}
fn plus<'a>(inp: &mut In<'a>) -> PResult<'a, (), Ctx<'a>> {
  match inp.next()?.map(|t| t.data) { Some(Tok::Plus) => Ok(()), _ => Err(Error.into()) }
}

fn pair<'a>(inp: &mut In<'a>) -> PResult<'a, (u32, u32), Ctx<'a>> {
  digit.then(digit).parse_input(inp) // both outputs
}
fn lhs<'a>(inp: &mut In<'a>) -> PResult<'a, u32, Ctx<'a>> {
  digit.then_ignore(plus).parse_input(inp) // keep the digit, drop the `+`
}
fn rhs<'a>(inp: &mut In<'a>) -> PResult<'a, u32, Ctx<'a>> {
  plus.ignore_then(digit).parse_input(inp) // drop the `+`, keep the digit
}
fn tagged<'a>(inp: &mut In<'a>) -> PResult<'a, &'static str, Ctx<'a>> {
  plus.then_value(|| "op").parse_input(inp) // take `+`, give a fixed value
}

assert_eq!(parse::<Ctx<'_>, _>(pair, "12").unwrap(), (1, 2));
assert_eq!(parse::<Ctx<'_>, _>(lhs, "1+").unwrap(), 1);
assert_eq!(parse::<Ctx<'_>, _>(rhs, "+1").unwrap(), 1);
assert_eq!(parse::<Ctx<'_>, _>(tagged, "+").unwrap(), "op");
```

---

## Optional & choice

[`opt(p)`](crate::next::combinator::opt) turns a parser that may decline into one that gives
`Option`. [`accepted()`](crate::next::TryParseInput::accepted) keeps the
[`ParseAttempt`](crate::next::ParseAttempt). A choice is a **tuple** of parsers, driven by one of
the deterministic selectors of [chapter 4](super::ch04_dispatch):

| Selector | On | One-liner |
|----------|----|-----------|
| [`dispatch_on_kind(table)`](crate::next::parse::ParseChoice::dispatch_on_kind) | `(P0, …)` | branch `i` when the next token's kind is `table[i]`; a miss names the whole table |
| [`peek_then_choice(f)`](crate::next::parse::ParseChoice::peek_then_choice) | `(P0, …)` | you decide from a look ahead, and give the branch |
| [`peek_then_try_choice(f)`](crate::next::parse::ParseChoice::peek_then_try_choice) | `(P0, …)` | the same; `None` declines |
| [`fused_dispatch_on_kind(table)`](crate::next::parse::ParseTokenChoice::fused_dispatch_on_kind) | `(F0, …)` | as `dispatch_on_kind`, but the arm is handed the token |
| [`next_select!(inp, { … })`](crate::next_select) | the input | the kinds are the arms' own first column, and the token moves into its arm |
| [`next_try_select!(inp, { … })`](crate::next_try_select) | the input | the same, and declines on a miss |
| [`peek_then(look)`](crate::next::ParseInput::peek_then) | a parser | let a function look ahead before the parser runs |

A look ahead is an [`Ahead`](crate::next::Ahead): it gives the kinds of the tokens that come, as
far as one likes, and takes nothing.

```text
next_select!(inp,     { Kind::A => (span, Tok::A(x)) => expr, … }) -> PResult<O>
next_try_select!(inp, { Kind::A => (span, Tok::A(x)) => expr, … }) -> PResult<ParseAttempt<O>>
// The kind expressions must be const-promotable (a unit variant or a `const`).
```

```rust
# use core::{convert::Infallible, fmt};
# use tokora::{
#   SimpleSpan, Token,
#   error::{FullContainer, MissingSyntax, TooFew, TooMany, Unclosed, UnexpectedEot, UnexpectedToken},
#   next::{
#     Aside, FatalContext, Input, Lexer, PResult, Scan,
#     problem::{MissingSeparator, UnexpectedSeparator},
#   },
#   punct::{CloseBracket, CloseParen, Comma, OpenBracket, OpenParen, Semicolon},
#   token::PunctuatorToken,
# };
# #[derive(Debug, PartialEq)]
# struct Error;
# impl From<Infallible> for Error { fn from(e: Infallible) -> Self { match e {} } }
# impl<'a, T, K: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, K, S, Lang>> for Error { fn from(_: UnexpectedToken<'a, T, K, S, Lang>) -> Self { Error } }
# impl<'a, K: Clone, O, At, Lang: ?Sized> From<MissingSeparator<'a, K, O, At, Lang>> for Error { fn from(_: MissingSeparator<'a, K, O, At, Lang>) -> Self { Error } }
# impl<'a, T, K: Clone, S, At, Lang: ?Sized> From<UnexpectedSeparator<'a, T, K, S, At, Lang>> for Error { fn from(_: UnexpectedSeparator<'a, T, K, S, At, Lang>) -> Self { Error } }
# impl<O, Lang: ?Sized, Set: Clone + 'static> From<UnexpectedEot<O, Lang, Set>> for Error { fn from(_: UnexpectedEot<O, Lang, Set>) -> Self { Error } }
# impl<D, S, Lang: ?Sized> From<Unclosed<D, S, Lang>> for Error { fn from(_: Unclosed<D, S, Lang>) -> Self { Error } }
# impl<O, Lang: ?Sized> From<MissingSyntax<O, Lang>> for Error { fn from(_: MissingSyntax<O, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<FullContainer<S, Lang>> for Error { fn from(_: FullContainer<S, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<TooFew<S, Lang>> for Error { fn from(_: TooFew<S, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<TooMany<S, Lang>> for Error { fn from(_: TooMany<S, Lang>) -> Self { Error } }
# #[derive(Debug, Clone, PartialEq)]
# enum Tok { Digit(u32), Ident(char), Comma, Semi, Plus, Star, LParen, RParen, LBracket, RBracket }
# #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
# enum Kind { Digit, Ident, Comma, Semi, Plus, Star, LParen, RParen, LBracket, RBracket }
# impl fmt::Display for Kind { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{self:?}") } }
# impl Token<'_> for Tok {
#   type Kind = Kind;
#   type Error = Infallible;
#   const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;
#   fn kind(&self) -> Kind { match self {
#     Tok::Digit(_) => Kind::Digit, Tok::Ident(_) => Kind::Ident, Tok::Comma => Kind::Comma,
#     Tok::Semi => Kind::Semi, Tok::Plus => Kind::Plus, Tok::Star => Kind::Star,
#     Tok::LParen => Kind::LParen, Tok::RParen => Kind::RParen,
#     Tok::LBracket => Kind::LBracket, Tok::RBracket => Kind::RBracket } }
#   fn is_trivia(&self) -> bool { false }
# }
# impl PunctuatorToken<'_> for Tok {
#   fn comma() -> Option<Kind> { Some(Kind::Comma) }
#   fn semicolon() -> Option<Kind> { Some(Kind::Semi) }
#   fn open_paren() -> Option<Kind> { Some(Kind::LParen) }
#   fn close_paren() -> Option<Kind> { Some(Kind::RParen) }
#   fn open_bracket() -> Option<Kind> { Some(Kind::LBracket) }
#   fn close_bracket() -> Option<Kind> { Some(Kind::RBracket) }
# }
# impl From<Comma<(), (), ()>> for Kind { fn from(_: Comma<(), (), ()>) -> Self { Kind::Comma } }
# impl From<Semicolon<(), (), ()>> for Kind { fn from(_: Semicolon<(), (), ()>) -> Self { Kind::Semi } }
# impl From<OpenParen<(), (), ()>> for Kind { fn from(_: OpenParen<(), (), ()>) -> Self { Kind::LParen } }
# impl From<CloseParen<(), (), ()>> for Kind { fn from(_: CloseParen<(), (), ()>) -> Self { Kind::RParen } }
# impl From<OpenBracket<(), (), ()>> for Kind { fn from(_: OpenBracket<(), (), ()>) -> Self { Kind::LBracket } }
# impl From<CloseBracket<(), (), ()>> for Kind { fn from(_: CloseBracket<(), (), ()>) -> Self { Kind::RBracket } }
# struct CharLexer;
# impl<'a> Lexer<'a> for CharLexer {
#   type Offset = usize; type Source = str; type Token = Tok; type State = (); type Scratch = (); type Span = SimpleSpan;
#   fn scan(src: &'a str, mut at: usize, _: &mut (), out: &mut Aside<Tok, Infallible>, _: &mut ()) -> Scan<Kind> {
#     let bytes = src.as_bytes();
#     while bytes.get(at) == Some(&b' ') { at += 1; }
#     let Some(&byte) = bytes.get(at) else { return Scan::End { at } };
#     let c = byte as char;
#     let kind = match c {
#       '0'..='9' => { out.token(Tok::Digit(c as u32 - '0' as u32)); Kind::Digit }
#       ',' => Kind::Comma, ';' => Kind::Semi, '+' => Kind::Plus, '*' => Kind::Star,
#       '(' => Kind::LParen, ')' => Kind::RParen, '[' => Kind::LBracket, ']' => Kind::RBracket,
#       _ => { out.token(Tok::Ident(c)); Kind::Ident }
#     };
#     Scan::Token { kind, start: at, end: at + 1 }
#   }
#   fn token(kind: Kind, _: &'a str) -> Tok {
#     match kind {
#       Kind::Comma => Tok::Comma, Kind::Semi => Tok::Semi, Kind::Plus => Tok::Plus,
#       Kind::Star => Tok::Star, Kind::LParen => Tok::LParen, Kind::RParen => Tok::RParen,
#       Kind::LBracket => Tok::LBracket, Kind::RBracket => Tok::RBracket,
#       Kind::Digit | Kind::Ident => unreachable!("left aside"),
#     }
#   }
# }
# type Ctx<'a> = FatalContext<'a, CharLexer, Error>;
# type In<'a> = Input<'a, Ctx<'a>>;
use tokora::next::{
  ParseAttempt, ParseInput as _, combinator::opt, parse::{ParseChoice as _, parse},
};

fn try_digit<'a>(inp: &mut In<'a>) -> PResult<'a, ParseAttempt<u32>, Ctx<'a>> {
  Ok(match inp.try_expect(|t| matches!(t.data, Tok::Digit(_)))? {
    Some(token) => match token.data { Tok::Digit(n) => ParseAttempt::Accept(n), _ => unreachable!() },
    None => ParseAttempt::Decline,
  })
}

// `opt`: Some on a digit, None (nothing taken) otherwise.
fn maybe_digit<'a>(inp: &mut In<'a>) -> PResult<'a, Option<u32>, Ctx<'a>> {
  opt(try_digit).parse_input(inp)
}
assert_eq!(parse::<Ctx<'_>, _>(maybe_digit, "3").unwrap(), Some(3));
assert_eq!(parse::<Ctx<'_>, _>(maybe_digit, "+").unwrap(), None);

// `dispatch_on_kind`: a static table names each branch's first token.
fn digit_branch<'a>(inp: &mut In<'a>) -> PResult<'a, u32, Ctx<'a>> {
  match inp.next()?.map(|t| t.data) { Some(Tok::Digit(n)) => Ok(n), _ => Err(Error.into()) }
}
fn plus_branch<'a>(inp: &mut In<'a>) -> PResult<'a, u32, Ctx<'a>> {
  inp.next()?;
  Ok(0)
}
fn choose<'a>(inp: &mut In<'a>) -> PResult<'a, u32, Ctx<'a>> {
  static TABLE: [Kind; 2] = [Kind::Digit, Kind::Plus];
  (digit_branch, plus_branch).dispatch_on_kind(&TABLE).parse_input(inp)
}
assert_eq!(parse::<Ctx<'_>, _>(choose, "8").unwrap(), 8);
assert_eq!(parse::<Ctx<'_>, _>(choose, "+").unwrap(), 0);
assert!(parse::<Ctx<'_>, _>(choose, ";").is_err()); // `;` is in no slot of the table

// `next_select!`: the same decision with the table beside the patterns.
fn select_value<'a>(inp: &mut In<'a>) -> PResult<'a, u32, Ctx<'a>> {
  tokora::next_select!(inp, {
    Kind::Digit => (_span, Tok::Digit(n)) => n,
    Kind::Plus  => (_span, Tok::Plus)     => 0,
  })
}
assert_eq!(parse::<Ctx<'_>, _>(select_value, "8").unwrap(), 8);
assert!(parse::<Ctx<'_>, _>(select_value, ";").is_err()); // a committed miss

// `next_try_select!`: the same table, declining instead of failing.
fn try_select_value<'a>(inp: &mut In<'a>) -> PResult<'a, Option<u32>, Ctx<'a>> {
  Ok(tokora::next_try_select!(inp, {
    Kind::Digit => (_span, Tok::Digit(n)) => n,
    Kind::Plus  => (_span, Tok::Plus)     => 0,
  })?
  .into_option())
}
assert_eq!(parse::<Ctx<'_>, _>(try_select_value, "8").unwrap(), Some(8));
assert_eq!(parse::<Ctx<'_>, _>(try_select_value, ";").unwrap(), None);
```

---

## Repetition & folding

[`repeated`](crate::next::TryParseInput::repeated) runs a `TryParseInput` element until it
declines; [`repeated_while`](crate::next::ParseInput::repeated_while) runs a `ParseInput` element
while *your* look says [`Continue`](crate::next::combinator::Action). `collect` gathers the values
into any [`Container`](crate::container::Container). The **fold** family combines elements without
a container.

| Combinator | On | One-liner |
|------------|----|-----------|
| [`repeated()`](crate::next::TryParseInput::repeated) | `TryParseInput` | until the element declines |
| [`repeated_while(decide)`](crate::next::ParseInput::repeated_while) | `ParseInput` | while the decision says go on |
| [`while_head(pred)`](crate::next::combinator::while_head), [`until_head`](crate::next::combinator::until_head) | a decision | by the next token |
| [`while_kind(kind)`](crate::next::combinator::while_kind), [`until`](crate::next::combinator::until) | a decision | by the next token's kind |
| [`fold(init, f)`](crate::next::TryParseInput::fold), [`try_fold`](crate::next::TryParseInput::try_fold) | `TryParseInput` | left fold, plain or fallible |
| [`rfold(init, f)`](crate::next::TryParseInput::rfold) | `TryParseInput` | right fold (buffers, `alloc`) |
| [`fold_while(decide, init, f)`](crate::next::ParseInput::fold_while) | `ParseInput` | left fold while a decision says go on (also `try_fold_while`, `rfold_while`) |

A decision of your own is a function `fn(&mut Ahead<'_, 'inp, C>) -> PResult<'inp, Action, C>`. A
closure written inline for `while_head` needs its parameter's type (`|t: &Tok| …`); a named
function and `while_kind` do not.

```rust
# use core::{convert::Infallible, fmt};
# use tokora::{
#   SimpleSpan, Token,
#   error::{FullContainer, MissingSyntax, TooFew, TooMany, Unclosed, UnexpectedEot, UnexpectedToken},
#   next::{
#     Aside, FatalContext, Input, Lexer, PResult, Scan,
#     problem::{MissingSeparator, UnexpectedSeparator},
#   },
#   punct::{CloseBracket, CloseParen, Comma, OpenBracket, OpenParen, Semicolon},
#   token::PunctuatorToken,
# };
# #[derive(Debug, PartialEq)]
# struct Error;
# impl From<Infallible> for Error { fn from(e: Infallible) -> Self { match e {} } }
# impl<'a, T, K: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, K, S, Lang>> for Error { fn from(_: UnexpectedToken<'a, T, K, S, Lang>) -> Self { Error } }
# impl<'a, K: Clone, O, At, Lang: ?Sized> From<MissingSeparator<'a, K, O, At, Lang>> for Error { fn from(_: MissingSeparator<'a, K, O, At, Lang>) -> Self { Error } }
# impl<'a, T, K: Clone, S, At, Lang: ?Sized> From<UnexpectedSeparator<'a, T, K, S, At, Lang>> for Error { fn from(_: UnexpectedSeparator<'a, T, K, S, At, Lang>) -> Self { Error } }
# impl<O, Lang: ?Sized, Set: Clone + 'static> From<UnexpectedEot<O, Lang, Set>> for Error { fn from(_: UnexpectedEot<O, Lang, Set>) -> Self { Error } }
# impl<D, S, Lang: ?Sized> From<Unclosed<D, S, Lang>> for Error { fn from(_: Unclosed<D, S, Lang>) -> Self { Error } }
# impl<O, Lang: ?Sized> From<MissingSyntax<O, Lang>> for Error { fn from(_: MissingSyntax<O, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<FullContainer<S, Lang>> for Error { fn from(_: FullContainer<S, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<TooFew<S, Lang>> for Error { fn from(_: TooFew<S, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<TooMany<S, Lang>> for Error { fn from(_: TooMany<S, Lang>) -> Self { Error } }
# #[derive(Debug, Clone, PartialEq)]
# enum Tok { Digit(u32), Ident(char), Comma, Semi, Plus, Star, LParen, RParen, LBracket, RBracket }
# #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
# enum Kind { Digit, Ident, Comma, Semi, Plus, Star, LParen, RParen, LBracket, RBracket }
# impl fmt::Display for Kind { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{self:?}") } }
# impl Token<'_> for Tok {
#   type Kind = Kind;
#   type Error = Infallible;
#   const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;
#   fn kind(&self) -> Kind { match self {
#     Tok::Digit(_) => Kind::Digit, Tok::Ident(_) => Kind::Ident, Tok::Comma => Kind::Comma,
#     Tok::Semi => Kind::Semi, Tok::Plus => Kind::Plus, Tok::Star => Kind::Star,
#     Tok::LParen => Kind::LParen, Tok::RParen => Kind::RParen,
#     Tok::LBracket => Kind::LBracket, Tok::RBracket => Kind::RBracket } }
#   fn is_trivia(&self) -> bool { false }
# }
# impl PunctuatorToken<'_> for Tok {
#   fn comma() -> Option<Kind> { Some(Kind::Comma) }
#   fn semicolon() -> Option<Kind> { Some(Kind::Semi) }
#   fn open_paren() -> Option<Kind> { Some(Kind::LParen) }
#   fn close_paren() -> Option<Kind> { Some(Kind::RParen) }
#   fn open_bracket() -> Option<Kind> { Some(Kind::LBracket) }
#   fn close_bracket() -> Option<Kind> { Some(Kind::RBracket) }
# }
# impl From<Comma<(), (), ()>> for Kind { fn from(_: Comma<(), (), ()>) -> Self { Kind::Comma } }
# impl From<Semicolon<(), (), ()>> for Kind { fn from(_: Semicolon<(), (), ()>) -> Self { Kind::Semi } }
# impl From<OpenParen<(), (), ()>> for Kind { fn from(_: OpenParen<(), (), ()>) -> Self { Kind::LParen } }
# impl From<CloseParen<(), (), ()>> for Kind { fn from(_: CloseParen<(), (), ()>) -> Self { Kind::RParen } }
# impl From<OpenBracket<(), (), ()>> for Kind { fn from(_: OpenBracket<(), (), ()>) -> Self { Kind::LBracket } }
# impl From<CloseBracket<(), (), ()>> for Kind { fn from(_: CloseBracket<(), (), ()>) -> Self { Kind::RBracket } }
# struct CharLexer;
# impl<'a> Lexer<'a> for CharLexer {
#   type Offset = usize; type Source = str; type Token = Tok; type State = (); type Scratch = (); type Span = SimpleSpan;
#   fn scan(src: &'a str, mut at: usize, _: &mut (), out: &mut Aside<Tok, Infallible>, _: &mut ()) -> Scan<Kind> {
#     let bytes = src.as_bytes();
#     while bytes.get(at) == Some(&b' ') { at += 1; }
#     let Some(&byte) = bytes.get(at) else { return Scan::End { at } };
#     let c = byte as char;
#     let kind = match c {
#       '0'..='9' => { out.token(Tok::Digit(c as u32 - '0' as u32)); Kind::Digit }
#       ',' => Kind::Comma, ';' => Kind::Semi, '+' => Kind::Plus, '*' => Kind::Star,
#       '(' => Kind::LParen, ')' => Kind::RParen, '[' => Kind::LBracket, ']' => Kind::RBracket,
#       _ => { out.token(Tok::Ident(c)); Kind::Ident }
#     };
#     Scan::Token { kind, start: at, end: at + 1 }
#   }
#   fn token(kind: Kind, _: &'a str) -> Tok {
#     match kind {
#       Kind::Comma => Tok::Comma, Kind::Semi => Tok::Semi, Kind::Plus => Tok::Plus,
#       Kind::Star => Tok::Star, Kind::LParen => Tok::LParen, Kind::RParen => Tok::RParen,
#       Kind::LBracket => Tok::LBracket, Kind::RBracket => Tok::RBracket,
#       Kind::Digit | Kind::Ident => unreachable!("left aside"),
#     }
#   }
# }
# type Ctx<'a> = FatalContext<'a, CharLexer, Error>;
# type In<'a> = Input<'a, Ctx<'a>>;
use tokora::next::{
  ParseAttempt, ParseInput as _, TryParseInput as _,
  combinator::{while_head, while_kind}, parse::parse,
};

fn try_digit<'a>(inp: &mut In<'a>) -> PResult<'a, ParseAttempt<u32>, Ctx<'a>> {
  Ok(match inp.try_expect(|t| matches!(t.data, Tok::Digit(_)))? {
    Some(token) => match token.data { Tok::Digit(n) => ParseAttempt::Accept(n), _ => unreachable!() },
    None => ParseAttempt::Decline,
  })
}

// `repeated().collect()`: zero or more digits into a `Vec`.
fn digits<'a>(inp: &mut In<'a>) -> PResult<'a, Vec<u32>, Ctx<'a>> {
  try_digit.repeated().collect().parse_input(inp)
}
assert_eq!(parse::<Ctx<'_>, _>(digits, "123").unwrap(), vec![1, 2, 3]);

// `fold`: sum the digits without a container.
fn sum<'a>(inp: &mut In<'a>) -> PResult<'a, u32, Ctx<'a>> {
  try_digit.fold(|| 0, |acc, n| acc + n).parse_input(inp)
}
assert_eq!(parse::<Ctx<'_>, _>(sum, "123").unwrap(), 6);

// `repeated_while` + `while_head`: an element that cannot decline, stopped by the next token.
fn digit<'a>(inp: &mut In<'a>) -> PResult<'a, u32, Ctx<'a>> {
  match inp.next()?.map(|t| t.data) { Some(Tok::Digit(n)) => Ok(n), _ => Err(Error.into()) }
}
fn digits_until_semi<'a>(inp: &mut In<'a>) -> PResult<'a, Vec<u32>, Ctx<'a>> {
  digit.repeated_while(while_head(|t: &Tok| !matches!(t, Tok::Semi))).collect().parse_input(inp)
}
assert_eq!(parse::<Ctx<'_>, _>(digits_until_semi, "123;").unwrap(), vec![1, 2, 3]);

// `while_kind` decides by the next token's kind.
fn digit_run<'a>(inp: &mut In<'a>) -> PResult<'a, Vec<u32>, Ctx<'a>> {
  digit.repeated_while(while_kind(Kind::Digit)).collect().parse_input(inp)
}
assert_eq!(parse::<Ctx<'_>, _>(digit_run, "12+").unwrap(), vec![1, 2]);
```

---

## Separation — comma-separated and friends

[`separated`](crate::next::TryParseInput::separated) runs a declining element between a separator
mark; [`separated_by_comma`](crate::next::TryParseInput::separated_by_comma) and its family
(`_semicolon`, `_colon`, `_pipe`, …) name the separator. Your token says which kind is the comma
([`PunctuatorToken`](crate::token::PunctuatorToken)), and your kind type is made from the mark
(`From<Comma<(), (), ()>>`). For an element that cannot decline there is
[`separated_while`](crate::next::ParseInput::separated_while) (and the `separated_by_*_while`
forms).

```rust
# use core::{convert::Infallible, fmt};
# use tokora::{
#   SimpleSpan, Token,
#   error::{FullContainer, MissingSyntax, TooFew, TooMany, Unclosed, UnexpectedEot, UnexpectedToken},
#   next::{
#     Aside, FatalContext, Input, Lexer, PResult, Scan,
#     problem::{MissingSeparator, UnexpectedSeparator},
#   },
#   punct::{CloseBracket, CloseParen, Comma, OpenBracket, OpenParen, Semicolon},
#   token::PunctuatorToken,
# };
# #[derive(Debug, PartialEq)]
# struct Error;
# impl From<Infallible> for Error { fn from(e: Infallible) -> Self { match e {} } }
# impl<'a, T, K: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, K, S, Lang>> for Error { fn from(_: UnexpectedToken<'a, T, K, S, Lang>) -> Self { Error } }
# impl<'a, K: Clone, O, At, Lang: ?Sized> From<MissingSeparator<'a, K, O, At, Lang>> for Error { fn from(_: MissingSeparator<'a, K, O, At, Lang>) -> Self { Error } }
# impl<'a, T, K: Clone, S, At, Lang: ?Sized> From<UnexpectedSeparator<'a, T, K, S, At, Lang>> for Error { fn from(_: UnexpectedSeparator<'a, T, K, S, At, Lang>) -> Self { Error } }
# impl<O, Lang: ?Sized, Set: Clone + 'static> From<UnexpectedEot<O, Lang, Set>> for Error { fn from(_: UnexpectedEot<O, Lang, Set>) -> Self { Error } }
# impl<D, S, Lang: ?Sized> From<Unclosed<D, S, Lang>> for Error { fn from(_: Unclosed<D, S, Lang>) -> Self { Error } }
# impl<O, Lang: ?Sized> From<MissingSyntax<O, Lang>> for Error { fn from(_: MissingSyntax<O, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<FullContainer<S, Lang>> for Error { fn from(_: FullContainer<S, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<TooFew<S, Lang>> for Error { fn from(_: TooFew<S, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<TooMany<S, Lang>> for Error { fn from(_: TooMany<S, Lang>) -> Self { Error } }
# #[derive(Debug, Clone, PartialEq)]
# enum Tok { Digit(u32), Ident(char), Comma, Semi, Plus, Star, LParen, RParen, LBracket, RBracket }
# #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
# enum Kind { Digit, Ident, Comma, Semi, Plus, Star, LParen, RParen, LBracket, RBracket }
# impl fmt::Display for Kind { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{self:?}") } }
# impl Token<'_> for Tok {
#   type Kind = Kind;
#   type Error = Infallible;
#   const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;
#   fn kind(&self) -> Kind { match self {
#     Tok::Digit(_) => Kind::Digit, Tok::Ident(_) => Kind::Ident, Tok::Comma => Kind::Comma,
#     Tok::Semi => Kind::Semi, Tok::Plus => Kind::Plus, Tok::Star => Kind::Star,
#     Tok::LParen => Kind::LParen, Tok::RParen => Kind::RParen,
#     Tok::LBracket => Kind::LBracket, Tok::RBracket => Kind::RBracket } }
#   fn is_trivia(&self) -> bool { false }
# }
# impl PunctuatorToken<'_> for Tok {
#   fn comma() -> Option<Kind> { Some(Kind::Comma) }
#   fn semicolon() -> Option<Kind> { Some(Kind::Semi) }
#   fn open_paren() -> Option<Kind> { Some(Kind::LParen) }
#   fn close_paren() -> Option<Kind> { Some(Kind::RParen) }
#   fn open_bracket() -> Option<Kind> { Some(Kind::LBracket) }
#   fn close_bracket() -> Option<Kind> { Some(Kind::RBracket) }
# }
# impl From<Comma<(), (), ()>> for Kind { fn from(_: Comma<(), (), ()>) -> Self { Kind::Comma } }
# impl From<Semicolon<(), (), ()>> for Kind { fn from(_: Semicolon<(), (), ()>) -> Self { Kind::Semi } }
# impl From<OpenParen<(), (), ()>> for Kind { fn from(_: OpenParen<(), (), ()>) -> Self { Kind::LParen } }
# impl From<CloseParen<(), (), ()>> for Kind { fn from(_: CloseParen<(), (), ()>) -> Self { Kind::RParen } }
# impl From<OpenBracket<(), (), ()>> for Kind { fn from(_: OpenBracket<(), (), ()>) -> Self { Kind::LBracket } }
# impl From<CloseBracket<(), (), ()>> for Kind { fn from(_: CloseBracket<(), (), ()>) -> Self { Kind::RBracket } }
# struct CharLexer;
# impl<'a> Lexer<'a> for CharLexer {
#   type Offset = usize; type Source = str; type Token = Tok; type State = (); type Scratch = (); type Span = SimpleSpan;
#   fn scan(src: &'a str, mut at: usize, _: &mut (), out: &mut Aside<Tok, Infallible>, _: &mut ()) -> Scan<Kind> {
#     let bytes = src.as_bytes();
#     while bytes.get(at) == Some(&b' ') { at += 1; }
#     let Some(&byte) = bytes.get(at) else { return Scan::End { at } };
#     let c = byte as char;
#     let kind = match c {
#       '0'..='9' => { out.token(Tok::Digit(c as u32 - '0' as u32)); Kind::Digit }
#       ',' => Kind::Comma, ';' => Kind::Semi, '+' => Kind::Plus, '*' => Kind::Star,
#       '(' => Kind::LParen, ')' => Kind::RParen, '[' => Kind::LBracket, ']' => Kind::RBracket,
#       _ => { out.token(Tok::Ident(c)); Kind::Ident }
#     };
#     Scan::Token { kind, start: at, end: at + 1 }
#   }
#   fn token(kind: Kind, _: &'a str) -> Tok {
#     match kind {
#       Kind::Comma => Tok::Comma, Kind::Semi => Tok::Semi, Kind::Plus => Tok::Plus,
#       Kind::Star => Tok::Star, Kind::LParen => Tok::LParen, Kind::RParen => Tok::RParen,
#       Kind::LBracket => Tok::LBracket, Kind::RBracket => Tok::RBracket,
#       Kind::Digit | Kind::Ident => unreachable!("left aside"),
#     }
#   }
# }
# type Ctx<'a> = FatalContext<'a, CharLexer, Error>;
# type In<'a> = Input<'a, Ctx<'a>>;
use tokora::next::{ParseAttempt, ParseInput as _, TryParseInput as _, parse::parse};

fn try_digit<'a>(inp: &mut In<'a>) -> PResult<'a, ParseAttempt<u32>, Ctx<'a>> {
  Ok(match inp.try_expect(|t| matches!(t.data, Tok::Digit(_)))? {
    Some(token) => match token.data { Tok::Digit(n) => ParseAttempt::Accept(n), _ => unreachable!() },
    None => ParseAttempt::Decline,
  })
}

// `separated_by_comma`: a comma list of digits.
fn csv<'a>(inp: &mut In<'a>) -> PResult<'a, Vec<u32>, Ctx<'a>> {
  try_digit.separated_by_comma().collect().parse_input(inp)
}
assert_eq!(parse::<Ctx<'_>, _>(csv, "1,2,3").unwrap(), vec![1, 2, 3]);
assert!(parse::<Ctx<'_>, _>(csv, "1,,2").is_err()); // two separators in a row
```

---

## The repetition builder

Every repetition is one type, [`Repetition`](crate::next::combinator::repetition::Repetition), with
its rules as type parameters, set before `collect`. The rules may come in any order; a rule that is
said twice does not compile.

| Rule | On | Effect |
|------|----|--------|
| `at_least(n)` | both | fewer is a [`TooFew`](crate::error::TooFew) |
| `at_most(n)` | both | more is a [`TooMany`](crate::error::TooMany) |
| `bounded(min, max)` | both | both at once |
| `allow_trailing()`, `require_trailing()` | separated | a trailing separator is taken, or has to be there |
| `allow_leading()`, `require_leading()` | separated | the same for a leading one |
| `delimited_by_parens()`, `_brackets`, `_braces`, `_angles`, `delimited::<D>()` | both | between a pair; an opener without its closer is [`Unclosed`](crate::error::Unclosed) |
| `collect()` | both | into a container, made with the allocator of the context |
| `collect_in(alloc)`, `collect_with(\|inp\| ..)` | both | with another allocator, or by a function that makes any container |
| `collect_into(&mut c)` | both | into a container that stays yours |

Each rule asks your error type for its `From` only when it is used.

```rust
# use core::{convert::Infallible, fmt};
# use tokora::{
#   SimpleSpan, Token,
#   error::{FullContainer, MissingSyntax, TooFew, TooMany, Unclosed, UnexpectedEot, UnexpectedToken},
#   next::{
#     Aside, FatalContext, Input, Lexer, PResult, Scan,
#     problem::{MissingSeparator, UnexpectedSeparator},
#   },
#   punct::{CloseBracket, CloseParen, Comma, OpenBracket, OpenParen, Semicolon},
#   token::PunctuatorToken,
# };
# #[derive(Debug, PartialEq)]
# struct Error;
# impl From<Infallible> for Error { fn from(e: Infallible) -> Self { match e {} } }
# impl<'a, T, K: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, K, S, Lang>> for Error { fn from(_: UnexpectedToken<'a, T, K, S, Lang>) -> Self { Error } }
# impl<'a, K: Clone, O, At, Lang: ?Sized> From<MissingSeparator<'a, K, O, At, Lang>> for Error { fn from(_: MissingSeparator<'a, K, O, At, Lang>) -> Self { Error } }
# impl<'a, T, K: Clone, S, At, Lang: ?Sized> From<UnexpectedSeparator<'a, T, K, S, At, Lang>> for Error { fn from(_: UnexpectedSeparator<'a, T, K, S, At, Lang>) -> Self { Error } }
# impl<O, Lang: ?Sized, Set: Clone + 'static> From<UnexpectedEot<O, Lang, Set>> for Error { fn from(_: UnexpectedEot<O, Lang, Set>) -> Self { Error } }
# impl<D, S, Lang: ?Sized> From<Unclosed<D, S, Lang>> for Error { fn from(_: Unclosed<D, S, Lang>) -> Self { Error } }
# impl<O, Lang: ?Sized> From<MissingSyntax<O, Lang>> for Error { fn from(_: MissingSyntax<O, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<FullContainer<S, Lang>> for Error { fn from(_: FullContainer<S, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<TooFew<S, Lang>> for Error { fn from(_: TooFew<S, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<TooMany<S, Lang>> for Error { fn from(_: TooMany<S, Lang>) -> Self { Error } }
# #[derive(Debug, Clone, PartialEq)]
# enum Tok { Digit(u32), Ident(char), Comma, Semi, Plus, Star, LParen, RParen, LBracket, RBracket }
# #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
# enum Kind { Digit, Ident, Comma, Semi, Plus, Star, LParen, RParen, LBracket, RBracket }
# impl fmt::Display for Kind { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{self:?}") } }
# impl Token<'_> for Tok {
#   type Kind = Kind;
#   type Error = Infallible;
#   const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;
#   fn kind(&self) -> Kind { match self {
#     Tok::Digit(_) => Kind::Digit, Tok::Ident(_) => Kind::Ident, Tok::Comma => Kind::Comma,
#     Tok::Semi => Kind::Semi, Tok::Plus => Kind::Plus, Tok::Star => Kind::Star,
#     Tok::LParen => Kind::LParen, Tok::RParen => Kind::RParen,
#     Tok::LBracket => Kind::LBracket, Tok::RBracket => Kind::RBracket } }
#   fn is_trivia(&self) -> bool { false }
# }
# impl PunctuatorToken<'_> for Tok {
#   fn comma() -> Option<Kind> { Some(Kind::Comma) }
#   fn semicolon() -> Option<Kind> { Some(Kind::Semi) }
#   fn open_paren() -> Option<Kind> { Some(Kind::LParen) }
#   fn close_paren() -> Option<Kind> { Some(Kind::RParen) }
#   fn open_bracket() -> Option<Kind> { Some(Kind::LBracket) }
#   fn close_bracket() -> Option<Kind> { Some(Kind::RBracket) }
# }
# impl From<Comma<(), (), ()>> for Kind { fn from(_: Comma<(), (), ()>) -> Self { Kind::Comma } }
# impl From<Semicolon<(), (), ()>> for Kind { fn from(_: Semicolon<(), (), ()>) -> Self { Kind::Semi } }
# impl From<OpenParen<(), (), ()>> for Kind { fn from(_: OpenParen<(), (), ()>) -> Self { Kind::LParen } }
# impl From<CloseParen<(), (), ()>> for Kind { fn from(_: CloseParen<(), (), ()>) -> Self { Kind::RParen } }
# impl From<OpenBracket<(), (), ()>> for Kind { fn from(_: OpenBracket<(), (), ()>) -> Self { Kind::LBracket } }
# impl From<CloseBracket<(), (), ()>> for Kind { fn from(_: CloseBracket<(), (), ()>) -> Self { Kind::RBracket } }
# struct CharLexer;
# impl<'a> Lexer<'a> for CharLexer {
#   type Offset = usize; type Source = str; type Token = Tok; type State = (); type Scratch = (); type Span = SimpleSpan;
#   fn scan(src: &'a str, mut at: usize, _: &mut (), out: &mut Aside<Tok, Infallible>, _: &mut ()) -> Scan<Kind> {
#     let bytes = src.as_bytes();
#     while bytes.get(at) == Some(&b' ') { at += 1; }
#     let Some(&byte) = bytes.get(at) else { return Scan::End { at } };
#     let c = byte as char;
#     let kind = match c {
#       '0'..='9' => { out.token(Tok::Digit(c as u32 - '0' as u32)); Kind::Digit }
#       ',' => Kind::Comma, ';' => Kind::Semi, '+' => Kind::Plus, '*' => Kind::Star,
#       '(' => Kind::LParen, ')' => Kind::RParen, '[' => Kind::LBracket, ']' => Kind::RBracket,
#       _ => { out.token(Tok::Ident(c)); Kind::Ident }
#     };
#     Scan::Token { kind, start: at, end: at + 1 }
#   }
#   fn token(kind: Kind, _: &'a str) -> Tok {
#     match kind {
#       Kind::Comma => Tok::Comma, Kind::Semi => Tok::Semi, Kind::Plus => Tok::Plus,
#       Kind::Star => Tok::Star, Kind::LParen => Tok::LParen, Kind::RParen => Tok::RParen,
#       Kind::LBracket => Tok::LBracket, Kind::RBracket => Tok::RBracket,
#       Kind::Digit | Kind::Ident => unreachable!("left aside"),
#     }
#   }
# }
# type Ctx<'a> = FatalContext<'a, CharLexer, Error>;
# type In<'a> = Input<'a, Ctx<'a>>;
use tokora::next::{ParseAttempt, ParseInput as _, TryParseInput as _, parse::parse};

fn try_digit<'a>(inp: &mut In<'a>) -> PResult<'a, ParseAttempt<u32>, Ctx<'a>> {
  Ok(match inp.try_expect(|t| matches!(t.data, Tok::Digit(_)))? {
    Some(token) => match token.data { Tok::Digit(n) => ParseAttempt::Accept(n), _ => unreachable!() },
    None => ParseAttempt::Decline,
  })
}

// bounds and a trailing separator, on a comma list
fn bounded_csv<'a>(inp: &mut In<'a>) -> PResult<'a, Vec<u32>, Ctx<'a>> {
  try_digit.separated_by_comma().allow_trailing().at_least(1).collect().parse_input(inp)
}
assert_eq!(parse::<Ctx<'_>, _>(bounded_csv, "1,2,").unwrap(), vec![1, 2]);

// a `[ … ]`-wrapped run of elements
fn bracketed<'a>(inp: &mut In<'a>) -> PResult<'a, Vec<u32>, Ctx<'a>> {
  try_digit.repeated().delimited_by_brackets().collect().parse_input(inp)
}
assert_eq!(parse::<Ctx<'_>, _>(bracketed, "[1 2 3]").unwrap(), vec![1, 2, 3]);
// An opener without its closer is `Unclosed`, told to the emitter: an error under `Fatal`; a
// collecting emitter records it and gives what was collected.
assert!(parse::<Ctx<'_>, _>(bracketed, "[1 2").is_err());
```

---

## Ready-made lists

| Function | Method form | One-liner |
|----------|-------------|-----------|
| [`separated1::<Sep, _, _, _>(item, peek)`](crate::next::combinator::separated1) | [`item.separated1_by::<Sep, _>(peek)`](crate::next::ParseInput::separated1_by) | one or more, separated by `Sep`, a leading one allowed |
| [`list(item, until)`](crate::next::combinator::list) | [`item.list_until(until)`](crate::next::ParseInput::list_until) | zero or more, until `until` accepts the next token, which stays |
| [`try_ident_list`](crate::next::combinator::try_ident_list) | — | a separated list of identifiers, as an [`IdentList`](crate::types::IdentList) |

`peek` and `until` look at a token and answer `bool`: plain functions, not parsers.

```rust
# use core::{convert::Infallible, fmt};
# use tokora::{
#   SimpleSpan, Token,
#   error::{FullContainer, MissingSyntax, TooFew, TooMany, Unclosed, UnexpectedEot, UnexpectedToken},
#   next::{
#     Aside, FatalContext, Input, Lexer, PResult, Scan,
#     problem::{MissingSeparator, UnexpectedSeparator},
#   },
#   punct::{CloseBracket, CloseParen, Comma, OpenBracket, OpenParen, Semicolon},
#   token::PunctuatorToken,
# };
# #[derive(Debug, PartialEq)]
# struct Error;
# impl From<Infallible> for Error { fn from(e: Infallible) -> Self { match e {} } }
# impl<'a, T, K: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, K, S, Lang>> for Error { fn from(_: UnexpectedToken<'a, T, K, S, Lang>) -> Self { Error } }
# impl<'a, K: Clone, O, At, Lang: ?Sized> From<MissingSeparator<'a, K, O, At, Lang>> for Error { fn from(_: MissingSeparator<'a, K, O, At, Lang>) -> Self { Error } }
# impl<'a, T, K: Clone, S, At, Lang: ?Sized> From<UnexpectedSeparator<'a, T, K, S, At, Lang>> for Error { fn from(_: UnexpectedSeparator<'a, T, K, S, At, Lang>) -> Self { Error } }
# impl<O, Lang: ?Sized, Set: Clone + 'static> From<UnexpectedEot<O, Lang, Set>> for Error { fn from(_: UnexpectedEot<O, Lang, Set>) -> Self { Error } }
# impl<D, S, Lang: ?Sized> From<Unclosed<D, S, Lang>> for Error { fn from(_: Unclosed<D, S, Lang>) -> Self { Error } }
# impl<O, Lang: ?Sized> From<MissingSyntax<O, Lang>> for Error { fn from(_: MissingSyntax<O, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<FullContainer<S, Lang>> for Error { fn from(_: FullContainer<S, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<TooFew<S, Lang>> for Error { fn from(_: TooFew<S, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<TooMany<S, Lang>> for Error { fn from(_: TooMany<S, Lang>) -> Self { Error } }
# #[derive(Debug, Clone, PartialEq)]
# enum Tok { Digit(u32), Ident(char), Comma, Semi, Plus, Star, LParen, RParen, LBracket, RBracket }
# #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
# enum Kind { Digit, Ident, Comma, Semi, Plus, Star, LParen, RParen, LBracket, RBracket }
# impl fmt::Display for Kind { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{self:?}") } }
# impl Token<'_> for Tok {
#   type Kind = Kind;
#   type Error = Infallible;
#   const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;
#   fn kind(&self) -> Kind { match self {
#     Tok::Digit(_) => Kind::Digit, Tok::Ident(_) => Kind::Ident, Tok::Comma => Kind::Comma,
#     Tok::Semi => Kind::Semi, Tok::Plus => Kind::Plus, Tok::Star => Kind::Star,
#     Tok::LParen => Kind::LParen, Tok::RParen => Kind::RParen,
#     Tok::LBracket => Kind::LBracket, Tok::RBracket => Kind::RBracket } }
#   fn is_trivia(&self) -> bool { false }
# }
# impl PunctuatorToken<'_> for Tok {
#   fn comma() -> Option<Kind> { Some(Kind::Comma) }
#   fn semicolon() -> Option<Kind> { Some(Kind::Semi) }
#   fn open_paren() -> Option<Kind> { Some(Kind::LParen) }
#   fn close_paren() -> Option<Kind> { Some(Kind::RParen) }
#   fn open_bracket() -> Option<Kind> { Some(Kind::LBracket) }
#   fn close_bracket() -> Option<Kind> { Some(Kind::RBracket) }
# }
# impl From<Comma<(), (), ()>> for Kind { fn from(_: Comma<(), (), ()>) -> Self { Kind::Comma } }
# impl From<Semicolon<(), (), ()>> for Kind { fn from(_: Semicolon<(), (), ()>) -> Self { Kind::Semi } }
# impl From<OpenParen<(), (), ()>> for Kind { fn from(_: OpenParen<(), (), ()>) -> Self { Kind::LParen } }
# impl From<CloseParen<(), (), ()>> for Kind { fn from(_: CloseParen<(), (), ()>) -> Self { Kind::RParen } }
# impl From<OpenBracket<(), (), ()>> for Kind { fn from(_: OpenBracket<(), (), ()>) -> Self { Kind::LBracket } }
# impl From<CloseBracket<(), (), ()>> for Kind { fn from(_: CloseBracket<(), (), ()>) -> Self { Kind::RBracket } }
# struct CharLexer;
# impl<'a> Lexer<'a> for CharLexer {
#   type Offset = usize; type Source = str; type Token = Tok; type State = (); type Scratch = (); type Span = SimpleSpan;
#   fn scan(src: &'a str, mut at: usize, _: &mut (), out: &mut Aside<Tok, Infallible>, _: &mut ()) -> Scan<Kind> {
#     let bytes = src.as_bytes();
#     while bytes.get(at) == Some(&b' ') { at += 1; }
#     let Some(&byte) = bytes.get(at) else { return Scan::End { at } };
#     let c = byte as char;
#     let kind = match c {
#       '0'..='9' => { out.token(Tok::Digit(c as u32 - '0' as u32)); Kind::Digit }
#       ',' => Kind::Comma, ';' => Kind::Semi, '+' => Kind::Plus, '*' => Kind::Star,
#       '(' => Kind::LParen, ')' => Kind::RParen, '[' => Kind::LBracket, ']' => Kind::RBracket,
#       _ => { out.token(Tok::Ident(c)); Kind::Ident }
#     };
#     Scan::Token { kind, start: at, end: at + 1 }
#   }
#   fn token(kind: Kind, _: &'a str) -> Tok {
#     match kind {
#       Kind::Comma => Tok::Comma, Kind::Semi => Tok::Semi, Kind::Plus => Tok::Plus,
#       Kind::Star => Tok::Star, Kind::LParen => Tok::LParen, Kind::RParen => Tok::RParen,
#       Kind::LBracket => Tok::LBracket, Kind::RBracket => Tok::RBracket,
#       Kind::Digit | Kind::Ident => unreachable!("left aside"),
#     }
#   }
# }
# type Ctx<'a> = FatalContext<'a, CharLexer, Error>;
# type In<'a> = Input<'a, Ctx<'a>>;
use tokora::next::{ParseInput as _, combinator::{list, separated1}, parse::parse};

fn digit<'a>(inp: &mut In<'a>) -> PResult<'a, u32, Ctx<'a>> {
  match inp.next()?.map(|t| t.data) { Some(Tok::Digit(n)) => Ok(n), _ => Err(Error.into()) }
}

// `separated1`: one or more comma-separated digits.
fn sep_digits<'a>(inp: &mut In<'a>) -> PResult<'a, Vec<u32>, Ctx<'a>> {
  separated1::<Comma, _, _, _>(digit, |t: &Tok| matches!(t, Tok::Digit(_))).parse_input(inp)
}
assert_eq!(parse::<Ctx<'_>, _>(sep_digits, ",1,2,3").unwrap(), vec![1, 2, 3]);

// `list`: zero or more digits until the `]`, which stays.
fn run<'a>(inp: &mut In<'a>) -> PResult<'a, Vec<u32>, Ctx<'a>> {
  let digits = list(digit, |t: &Tok| matches!(t, Tok::RBracket)).parse_input(inp)?;
  inp.next()?;
  Ok(digits)
}
assert_eq!(parse::<Ctx<'_>, _>(run, "123]").unwrap(), vec![1, 2, 3]);
```

---

## Delimited shapes

[`delimited::<D, _>(inner)`](crate::next::combinator::delimited) takes the opening mark, runs the
inner parser, takes the closing one, and gives a [`Delimited`](crate::utils::Delimited) — both
marks with their spans, the inner output, and the span of the whole.
[`parens`](crate::next::combinator::parens), [`braces`](crate::next::combinator::braces),
[`brackets`](crate::next::combinator::brackets) and [`angles`](crate::next::combinator::angles) fix
the pair. A pair of your own implements [`Pair`](crate::next::punct::Pair).

- The opening mark is not there: an error. As a parser that may decline, it declines.
- Another token stands where the closing mark is wanted: an
  [`UnexpectedToken`](crate::error::UnexpectedToken) is told, and if the emitter goes on, so does
  the parse.
- The source ends there: an [`Unclosed`](crate::error::Unclosed) at the opening mark is told, and
  the same holds.

[`try_delimited`](crate::next::combinator::try_delimited) (and `try_parens` and its sisters) give
`None` if the opening mark is not there. Behind it they are committed: an unclosed group is told,
never a silent decline.

```rust
# use core::{convert::Infallible, fmt};
# use tokora::{
#   SimpleSpan, Token,
#   error::{FullContainer, MissingSyntax, TooFew, TooMany, Unclosed, UnexpectedEot, UnexpectedToken},
#   next::{
#     Aside, FatalContext, Input, Lexer, PResult, Scan,
#     problem::{MissingSeparator, UnexpectedSeparator},
#   },
#   punct::{CloseBracket, CloseParen, Comma, OpenBracket, OpenParen, Semicolon},
#   token::PunctuatorToken,
# };
# #[derive(Debug, PartialEq)]
# struct Error;
# impl From<Infallible> for Error { fn from(e: Infallible) -> Self { match e {} } }
# impl<'a, T, K: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, K, S, Lang>> for Error { fn from(_: UnexpectedToken<'a, T, K, S, Lang>) -> Self { Error } }
# impl<'a, K: Clone, O, At, Lang: ?Sized> From<MissingSeparator<'a, K, O, At, Lang>> for Error { fn from(_: MissingSeparator<'a, K, O, At, Lang>) -> Self { Error } }
# impl<'a, T, K: Clone, S, At, Lang: ?Sized> From<UnexpectedSeparator<'a, T, K, S, At, Lang>> for Error { fn from(_: UnexpectedSeparator<'a, T, K, S, At, Lang>) -> Self { Error } }
# impl<O, Lang: ?Sized, Set: Clone + 'static> From<UnexpectedEot<O, Lang, Set>> for Error { fn from(_: UnexpectedEot<O, Lang, Set>) -> Self { Error } }
# impl<D, S, Lang: ?Sized> From<Unclosed<D, S, Lang>> for Error { fn from(_: Unclosed<D, S, Lang>) -> Self { Error } }
# impl<O, Lang: ?Sized> From<MissingSyntax<O, Lang>> for Error { fn from(_: MissingSyntax<O, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<FullContainer<S, Lang>> for Error { fn from(_: FullContainer<S, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<TooFew<S, Lang>> for Error { fn from(_: TooFew<S, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<TooMany<S, Lang>> for Error { fn from(_: TooMany<S, Lang>) -> Self { Error } }
# #[derive(Debug, Clone, PartialEq)]
# enum Tok { Digit(u32), Ident(char), Comma, Semi, Plus, Star, LParen, RParen, LBracket, RBracket }
# #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
# enum Kind { Digit, Ident, Comma, Semi, Plus, Star, LParen, RParen, LBracket, RBracket }
# impl fmt::Display for Kind { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{self:?}") } }
# impl Token<'_> for Tok {
#   type Kind = Kind;
#   type Error = Infallible;
#   const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;
#   fn kind(&self) -> Kind { match self {
#     Tok::Digit(_) => Kind::Digit, Tok::Ident(_) => Kind::Ident, Tok::Comma => Kind::Comma,
#     Tok::Semi => Kind::Semi, Tok::Plus => Kind::Plus, Tok::Star => Kind::Star,
#     Tok::LParen => Kind::LParen, Tok::RParen => Kind::RParen,
#     Tok::LBracket => Kind::LBracket, Tok::RBracket => Kind::RBracket } }
#   fn is_trivia(&self) -> bool { false }
# }
# impl PunctuatorToken<'_> for Tok {
#   fn comma() -> Option<Kind> { Some(Kind::Comma) }
#   fn semicolon() -> Option<Kind> { Some(Kind::Semi) }
#   fn open_paren() -> Option<Kind> { Some(Kind::LParen) }
#   fn close_paren() -> Option<Kind> { Some(Kind::RParen) }
#   fn open_bracket() -> Option<Kind> { Some(Kind::LBracket) }
#   fn close_bracket() -> Option<Kind> { Some(Kind::RBracket) }
# }
# impl From<Comma<(), (), ()>> for Kind { fn from(_: Comma<(), (), ()>) -> Self { Kind::Comma } }
# impl From<Semicolon<(), (), ()>> for Kind { fn from(_: Semicolon<(), (), ()>) -> Self { Kind::Semi } }
# impl From<OpenParen<(), (), ()>> for Kind { fn from(_: OpenParen<(), (), ()>) -> Self { Kind::LParen } }
# impl From<CloseParen<(), (), ()>> for Kind { fn from(_: CloseParen<(), (), ()>) -> Self { Kind::RParen } }
# impl From<OpenBracket<(), (), ()>> for Kind { fn from(_: OpenBracket<(), (), ()>) -> Self { Kind::LBracket } }
# impl From<CloseBracket<(), (), ()>> for Kind { fn from(_: CloseBracket<(), (), ()>) -> Self { Kind::RBracket } }
# struct CharLexer;
# impl<'a> Lexer<'a> for CharLexer {
#   type Offset = usize; type Source = str; type Token = Tok; type State = (); type Scratch = (); type Span = SimpleSpan;
#   fn scan(src: &'a str, mut at: usize, _: &mut (), out: &mut Aside<Tok, Infallible>, _: &mut ()) -> Scan<Kind> {
#     let bytes = src.as_bytes();
#     while bytes.get(at) == Some(&b' ') { at += 1; }
#     let Some(&byte) = bytes.get(at) else { return Scan::End { at } };
#     let c = byte as char;
#     let kind = match c {
#       '0'..='9' => { out.token(Tok::Digit(c as u32 - '0' as u32)); Kind::Digit }
#       ',' => Kind::Comma, ';' => Kind::Semi, '+' => Kind::Plus, '*' => Kind::Star,
#       '(' => Kind::LParen, ')' => Kind::RParen, '[' => Kind::LBracket, ']' => Kind::RBracket,
#       _ => { out.token(Tok::Ident(c)); Kind::Ident }
#     };
#     Scan::Token { kind, start: at, end: at + 1 }
#   }
#   fn token(kind: Kind, _: &'a str) -> Tok {
#     match kind {
#       Kind::Comma => Tok::Comma, Kind::Semi => Tok::Semi, Kind::Plus => Tok::Plus,
#       Kind::Star => Tok::Star, Kind::LParen => Tok::LParen, Kind::RParen => Tok::RParen,
#       Kind::LBracket => Tok::LBracket, Kind::RBracket => Tok::RBracket,
#       Kind::Digit | Kind::Ident => unreachable!("left aside"),
#     }
#   }
# }
# type Ctx<'a> = FatalContext<'a, CharLexer, Error>;
# type In<'a> = Input<'a, Ctx<'a>>;
use tokora::next::{
  ParseInput as _, combinator::{delimited, parens, try_parens}, parse::parse,
};
use tokora::punct::Paren;

fn digit<'a>(inp: &mut In<'a>) -> PResult<'a, u32, Ctx<'a>> {
  match inp.next()?.map(|t| t.data) { Some(Tok::Digit(n)) => Ok(n), _ => Err(Error.into()) }
}

// `parens` keeps the marks and the span of the whole.
fn in_parens<'a>(inp: &mut In<'a>) -> PResult<'a, (u32, SimpleSpan), Ctx<'a>> {
  let group = parens(digit).parse_input(inp)?;
  Ok((*group.data(), group.span()))
}
let (value, span) = parse::<Ctx<'_>, _>(in_parens, "(1)").unwrap();
assert_eq!(value, 1);
assert_eq!(span, SimpleSpan::new(0, 3));

// `parens(inner)` is `delimited::<Paren, _>(inner)`.
fn via_generic<'a>(inp: &mut In<'a>) -> PResult<'a, u32, Ctx<'a>> {
  delimited::<Paren, _>(digit).parse_input(inp).map(|group| *group.data())
}
assert_eq!(parse::<Ctx<'_>, _>(via_generic, "(1)").unwrap(), 1);

// The attempt takes nothing when the opening mark is not there…
fn attempt<'a>(inp: &mut In<'a>) -> PResult<'a, Option<u32>, Ctx<'a>> {
  try_parens(digit).parse_input(inp).map(|group| group.map(|group| *group.data()))
}
assert_eq!(parse::<Ctx<'_>, _>(attempt, "1").unwrap(), None);
// …but behind `(` it is committed: an unclosed group is an error.
assert!(parse::<Ctx<'_>, _>(attempt, "(1").is_err());
```

---

## Nodes of a tree

[`node(kind, p)`](crate::next::combinator::node) puts everything that `p` takes into one node of a
tree ([chapter 16](super::ch16_lossless_cst)). The diagnostics emitters build no tree, so the same
parser runs under them and gives the inner value alone.

| Combinator | One-liner |
|------------|-----------|
| [`node(kind, p)`](crate::next::combinator::node) | a node around what `p` takes; none if it declines or fails |
| [`node_opt(kind, p)`](crate::next::combinator::node_opt) | the same over a declining `p`, giving `Option` |
| [`node_at(mark, kind, p)`](crate::next::combinator::node_at) | a node from a mark that was taken before |

```rust
# use core::{convert::Infallible, fmt};
# use tokora::{
#   SimpleSpan, Token,
#   error::{FullContainer, MissingSyntax, TooFew, TooMany, Unclosed, UnexpectedEot, UnexpectedToken},
#   next::{
#     Aside, FatalContext, Input, Lexer, PResult, Scan,
#     problem::{MissingSeparator, UnexpectedSeparator},
#   },
#   punct::{CloseBracket, CloseParen, Comma, OpenBracket, OpenParen, Semicolon},
#   token::PunctuatorToken,
# };
# #[derive(Debug, PartialEq)]
# struct Error;
# impl From<Infallible> for Error { fn from(e: Infallible) -> Self { match e {} } }
# impl<'a, T, K: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, K, S, Lang>> for Error { fn from(_: UnexpectedToken<'a, T, K, S, Lang>) -> Self { Error } }
# impl<'a, K: Clone, O, At, Lang: ?Sized> From<MissingSeparator<'a, K, O, At, Lang>> for Error { fn from(_: MissingSeparator<'a, K, O, At, Lang>) -> Self { Error } }
# impl<'a, T, K: Clone, S, At, Lang: ?Sized> From<UnexpectedSeparator<'a, T, K, S, At, Lang>> for Error { fn from(_: UnexpectedSeparator<'a, T, K, S, At, Lang>) -> Self { Error } }
# impl<O, Lang: ?Sized, Set: Clone + 'static> From<UnexpectedEot<O, Lang, Set>> for Error { fn from(_: UnexpectedEot<O, Lang, Set>) -> Self { Error } }
# impl<D, S, Lang: ?Sized> From<Unclosed<D, S, Lang>> for Error { fn from(_: Unclosed<D, S, Lang>) -> Self { Error } }
# impl<O, Lang: ?Sized> From<MissingSyntax<O, Lang>> for Error { fn from(_: MissingSyntax<O, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<FullContainer<S, Lang>> for Error { fn from(_: FullContainer<S, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<TooFew<S, Lang>> for Error { fn from(_: TooFew<S, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<TooMany<S, Lang>> for Error { fn from(_: TooMany<S, Lang>) -> Self { Error } }
# #[derive(Debug, Clone, PartialEq)]
# enum Tok { Digit(u32), Ident(char), Comma, Semi, Plus, Star, LParen, RParen, LBracket, RBracket }
# #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
# enum Kind { Digit, Ident, Comma, Semi, Plus, Star, LParen, RParen, LBracket, RBracket }
# impl fmt::Display for Kind { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{self:?}") } }
# impl Token<'_> for Tok {
#   type Kind = Kind;
#   type Error = Infallible;
#   const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;
#   fn kind(&self) -> Kind { match self {
#     Tok::Digit(_) => Kind::Digit, Tok::Ident(_) => Kind::Ident, Tok::Comma => Kind::Comma,
#     Tok::Semi => Kind::Semi, Tok::Plus => Kind::Plus, Tok::Star => Kind::Star,
#     Tok::LParen => Kind::LParen, Tok::RParen => Kind::RParen,
#     Tok::LBracket => Kind::LBracket, Tok::RBracket => Kind::RBracket } }
#   fn is_trivia(&self) -> bool { false }
# }
# impl PunctuatorToken<'_> for Tok {
#   fn comma() -> Option<Kind> { Some(Kind::Comma) }
#   fn semicolon() -> Option<Kind> { Some(Kind::Semi) }
#   fn open_paren() -> Option<Kind> { Some(Kind::LParen) }
#   fn close_paren() -> Option<Kind> { Some(Kind::RParen) }
#   fn open_bracket() -> Option<Kind> { Some(Kind::LBracket) }
#   fn close_bracket() -> Option<Kind> { Some(Kind::RBracket) }
# }
# impl From<Comma<(), (), ()>> for Kind { fn from(_: Comma<(), (), ()>) -> Self { Kind::Comma } }
# impl From<Semicolon<(), (), ()>> for Kind { fn from(_: Semicolon<(), (), ()>) -> Self { Kind::Semi } }
# impl From<OpenParen<(), (), ()>> for Kind { fn from(_: OpenParen<(), (), ()>) -> Self { Kind::LParen } }
# impl From<CloseParen<(), (), ()>> for Kind { fn from(_: CloseParen<(), (), ()>) -> Self { Kind::RParen } }
# impl From<OpenBracket<(), (), ()>> for Kind { fn from(_: OpenBracket<(), (), ()>) -> Self { Kind::LBracket } }
# impl From<CloseBracket<(), (), ()>> for Kind { fn from(_: CloseBracket<(), (), ()>) -> Self { Kind::RBracket } }
# struct CharLexer;
# impl<'a> Lexer<'a> for CharLexer {
#   type Offset = usize; type Source = str; type Token = Tok; type State = (); type Scratch = (); type Span = SimpleSpan;
#   fn scan(src: &'a str, mut at: usize, _: &mut (), out: &mut Aside<Tok, Infallible>, _: &mut ()) -> Scan<Kind> {
#     let bytes = src.as_bytes();
#     while bytes.get(at) == Some(&b' ') { at += 1; }
#     let Some(&byte) = bytes.get(at) else { return Scan::End { at } };
#     let c = byte as char;
#     let kind = match c {
#       '0'..='9' => { out.token(Tok::Digit(c as u32 - '0' as u32)); Kind::Digit }
#       ',' => Kind::Comma, ';' => Kind::Semi, '+' => Kind::Plus, '*' => Kind::Star,
#       '(' => Kind::LParen, ')' => Kind::RParen, '[' => Kind::LBracket, ']' => Kind::RBracket,
#       _ => { out.token(Tok::Ident(c)); Kind::Ident }
#     };
#     Scan::Token { kind, start: at, end: at + 1 }
#   }
#   fn token(kind: Kind, _: &'a str) -> Tok {
#     match kind {
#       Kind::Comma => Tok::Comma, Kind::Semi => Tok::Semi, Kind::Plus => Tok::Plus,
#       Kind::Star => Tok::Star, Kind::LParen => Tok::LParen, Kind::RParen => Tok::RParen,
#       Kind::LBracket => Tok::LBracket, Kind::RBracket => Tok::RBracket,
#       Kind::Digit | Kind::Ident => unreachable!("left aside"),
#     }
#   }
# }
# type Ctx<'a> = FatalContext<'a, CharLexer, Error>;
# type In<'a> = Input<'a, Ctx<'a>>;
use tokora::next::{
  ParseAttempt, ParseInput as _, combinator::{node, node_opt}, parse::parse,
};

const NUMBER: u16 = 1;

fn digit<'a>(inp: &mut In<'a>) -> PResult<'a, u32, Ctx<'a>> {
  match inp.next()?.map(|t| t.data) { Some(Tok::Digit(n)) => Ok(n), _ => Err(Error.into()) }
}
fn try_digit<'a>(inp: &mut In<'a>) -> PResult<'a, ParseAttempt<u32>, Ctx<'a>> {
  Ok(match inp.try_expect(|t| matches!(t.data, Tok::Digit(_)))? {
    Some(token) => match token.data { Tok::Digit(n) => ParseAttempt::Accept(n), _ => unreachable!() },
    None => ParseAttempt::Decline,
  })
}

// Under `Fatal` no tree is built, and the value comes through.
fn number<'a>(inp: &mut In<'a>) -> PResult<'a, u32, Ctx<'a>> {
  node(NUMBER, digit).parse_input(inp)
}
fn opt_number<'a>(inp: &mut In<'a>) -> PResult<'a, Option<u32>, Ctx<'a>> {
  node_opt(NUMBER, try_digit).parse_input(inp)
}
assert_eq!(parse::<Ctx<'_>, _>(number, "5").unwrap(), 5);
assert_eq!(parse::<Ctx<'_>, _>(opt_number, "+").unwrap(), None);
```

---

## Wrapping parsers

| Wrapper | One-liner |
|---------|-----------|
| [`recover(r)`](crate::next::ParseInput::recover) | on an error, go back and run `r(inp, error)` |
| [`inplace_recover(r)`](crate::next::ParseInput::inplace_recover) | on an error, run `r(inp, start, error)` where the parser stopped |
| [`skip_then_retry(class, pred)`](crate::next::ParseInput::skip_then_retry) | on an error, [`sync_balanced`](crate::next::Input::sync_balanced) and try again |
| [`padded()`](crate::next::ParseInput::padded) | pass trivia around (also `padded_left`, `padded_right`) |
| [`labelled(name, p)`](crate::next::combinator::labelled) | what `p` tells is told *"while parsing name"* |

The three recoveries take errors only: a [stop](crate::next::Failure) passes through them
([chapter 8](super::ch08_recovery)).

```rust
# use core::{convert::Infallible, fmt};
# use tokora::{
#   SimpleSpan, Token,
#   error::{FullContainer, MissingSyntax, TooFew, TooMany, Unclosed, UnexpectedEot, UnexpectedToken},
#   next::{
#     Aside, FatalContext, Input, Lexer, PResult, Scan,
#     problem::{MissingSeparator, UnexpectedSeparator},
#   },
#   punct::{CloseBracket, CloseParen, Comma, OpenBracket, OpenParen, Semicolon},
#   token::PunctuatorToken,
# };
# #[derive(Debug, PartialEq)]
# struct Error;
# impl From<Infallible> for Error { fn from(e: Infallible) -> Self { match e {} } }
# impl<'a, T, K: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, K, S, Lang>> for Error { fn from(_: UnexpectedToken<'a, T, K, S, Lang>) -> Self { Error } }
# impl<'a, K: Clone, O, At, Lang: ?Sized> From<MissingSeparator<'a, K, O, At, Lang>> for Error { fn from(_: MissingSeparator<'a, K, O, At, Lang>) -> Self { Error } }
# impl<'a, T, K: Clone, S, At, Lang: ?Sized> From<UnexpectedSeparator<'a, T, K, S, At, Lang>> for Error { fn from(_: UnexpectedSeparator<'a, T, K, S, At, Lang>) -> Self { Error } }
# impl<O, Lang: ?Sized, Set: Clone + 'static> From<UnexpectedEot<O, Lang, Set>> for Error { fn from(_: UnexpectedEot<O, Lang, Set>) -> Self { Error } }
# impl<D, S, Lang: ?Sized> From<Unclosed<D, S, Lang>> for Error { fn from(_: Unclosed<D, S, Lang>) -> Self { Error } }
# impl<O, Lang: ?Sized> From<MissingSyntax<O, Lang>> for Error { fn from(_: MissingSyntax<O, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<FullContainer<S, Lang>> for Error { fn from(_: FullContainer<S, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<TooFew<S, Lang>> for Error { fn from(_: TooFew<S, Lang>) -> Self { Error } }
# impl<S, Lang: ?Sized> From<TooMany<S, Lang>> for Error { fn from(_: TooMany<S, Lang>) -> Self { Error } }
# #[derive(Debug, Clone, PartialEq)]
# enum Tok { Digit(u32), Ident(char), Comma, Semi, Plus, Star, LParen, RParen, LBracket, RBracket }
# #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
# enum Kind { Digit, Ident, Comma, Semi, Plus, Star, LParen, RParen, LBracket, RBracket }
# impl fmt::Display for Kind { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{self:?}") } }
# impl Token<'_> for Tok {
#   type Kind = Kind;
#   type Error = Infallible;
#   const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;
#   fn kind(&self) -> Kind { match self {
#     Tok::Digit(_) => Kind::Digit, Tok::Ident(_) => Kind::Ident, Tok::Comma => Kind::Comma,
#     Tok::Semi => Kind::Semi, Tok::Plus => Kind::Plus, Tok::Star => Kind::Star,
#     Tok::LParen => Kind::LParen, Tok::RParen => Kind::RParen,
#     Tok::LBracket => Kind::LBracket, Tok::RBracket => Kind::RBracket } }
#   fn is_trivia(&self) -> bool { false }
# }
# impl PunctuatorToken<'_> for Tok {
#   fn comma() -> Option<Kind> { Some(Kind::Comma) }
#   fn semicolon() -> Option<Kind> { Some(Kind::Semi) }
#   fn open_paren() -> Option<Kind> { Some(Kind::LParen) }
#   fn close_paren() -> Option<Kind> { Some(Kind::RParen) }
#   fn open_bracket() -> Option<Kind> { Some(Kind::LBracket) }
#   fn close_bracket() -> Option<Kind> { Some(Kind::RBracket) }
# }
# impl From<Comma<(), (), ()>> for Kind { fn from(_: Comma<(), (), ()>) -> Self { Kind::Comma } }
# impl From<Semicolon<(), (), ()>> for Kind { fn from(_: Semicolon<(), (), ()>) -> Self { Kind::Semi } }
# impl From<OpenParen<(), (), ()>> for Kind { fn from(_: OpenParen<(), (), ()>) -> Self { Kind::LParen } }
# impl From<CloseParen<(), (), ()>> for Kind { fn from(_: CloseParen<(), (), ()>) -> Self { Kind::RParen } }
# impl From<OpenBracket<(), (), ()>> for Kind { fn from(_: OpenBracket<(), (), ()>) -> Self { Kind::LBracket } }
# impl From<CloseBracket<(), (), ()>> for Kind { fn from(_: CloseBracket<(), (), ()>) -> Self { Kind::RBracket } }
# struct CharLexer;
# impl<'a> Lexer<'a> for CharLexer {
#   type Offset = usize; type Source = str; type Token = Tok; type State = (); type Scratch = (); type Span = SimpleSpan;
#   fn scan(src: &'a str, mut at: usize, _: &mut (), out: &mut Aside<Tok, Infallible>, _: &mut ()) -> Scan<Kind> {
#     let bytes = src.as_bytes();
#     while bytes.get(at) == Some(&b' ') { at += 1; }
#     let Some(&byte) = bytes.get(at) else { return Scan::End { at } };
#     let c = byte as char;
#     let kind = match c {
#       '0'..='9' => { out.token(Tok::Digit(c as u32 - '0' as u32)); Kind::Digit }
#       ',' => Kind::Comma, ';' => Kind::Semi, '+' => Kind::Plus, '*' => Kind::Star,
#       '(' => Kind::LParen, ')' => Kind::RParen, '[' => Kind::LBracket, ']' => Kind::RBracket,
#       _ => { out.token(Tok::Ident(c)); Kind::Ident }
#     };
#     Scan::Token { kind, start: at, end: at + 1 }
#   }
#   fn token(kind: Kind, _: &'a str) -> Tok {
#     match kind {
#       Kind::Comma => Tok::Comma, Kind::Semi => Tok::Semi, Kind::Plus => Tok::Plus,
#       Kind::Star => Tok::Star, Kind::LParen => Tok::LParen, Kind::RParen => Tok::RParen,
#       Kind::LBracket => Tok::LBracket, Kind::RBracket => Tok::RBracket,
#       Kind::Digit | Kind::Ident => unreachable!("left aside"),
#     }
#   }
# }
# type Ctx<'a> = FatalContext<'a, CharLexer, Error>;
# type In<'a> = Input<'a, Ctx<'a>>;
use tokora::next::{ParseInput as _, combinator::labelled, parse::parse};

fn digit<'a>(inp: &mut In<'a>) -> PResult<'a, u32, Ctx<'a>> {
  match inp.next()?.map(|t| t.data) { Some(Tok::Digit(n)) => Ok(n), _ => Err(Error.into()) }
}

// `recover`: on an error, go back and give a default.
fn digit_or_zero<'a>(inp: &mut In<'a>) -> PResult<'a, u32, Ctx<'a>> {
  digit.recover(|_: &mut In<'a>, _: Error| Ok(0u32)).parse_input(inp)
}
assert_eq!(parse::<Ctx<'_>, _>(digit_or_zero, "7").unwrap(), 7);
assert_eq!(parse::<Ctx<'_>, _>(digit_or_zero, "+").unwrap(), 0);

// `labelled`: a name for what is told inside (nothing under `Fatal`).
fn labelled_digit<'a>(inp: &mut In<'a>) -> PResult<'a, u32, Ctx<'a>> {
  labelled("a digit", digit).parse_input(inp)
}
assert_eq!(parse::<Ctx<'_>, _>(labelled_digit, "4").unwrap(), 4);
```

---

## Error types

The types are under [`crate::error`] and [`next::problem`](crate::next::problem); your error enum
takes the ones that its grammar can meet, by `From`. The
[errors reference](super::ref_errors_emitters_context) says which combinator asks for which.

| Category | Types |
|----------|-------|
| **Token** | [`UnexpectedToken`](crate::error::UnexpectedToken), [`MissingSeparator`](crate::next::problem::MissingSeparator), [`UnexpectedSeparator`](crate::next::problem::UnexpectedSeparator) |
| **End of source** | [`UnexpectedEnd`](crate::error::UnexpectedEnd) with the aliases `UnexpectedEot` / `UnexpectedEof` / `UnexpectedEos` |
| **Lexer** | [`UnknownLexeme`](crate::error::UnknownLexeme), [`Malformed`](crate::error::Malformed), [`Invalid`](crate::error::Invalid), escape errors — for a lexer's own error type |
| **Syntax** | [`TooFew`](crate::error::TooFew), [`TooMany`](crate::error::TooMany), [`FullContainer`](crate::error::FullContainer), [`MissingSyntax`](crate::error::MissingSyntax), [`IncompleteSyntax`](crate::error::IncompleteSyntax) |
| **Delimiter** | [`Unclosed`](crate::error::Unclosed), [`Unopened`](crate::error::Unopened), [`Undelimited`](crate::error::Undelimited), [`Unterminated`](crate::error::Unterminated) |
| **Pratt** | [`UnexpectedEoLhs`](crate::error::UnexpectedEoLhs), [`UnexpectedEoRhs`](crate::error::UnexpectedEoRhs), [`NonAssociativeChain`](crate::error::NonAssociativeChain) |

---

## Feature matrix

The default is `std` **and `combinators`** — a plain dependency line sees every family below. This
is the combinator half of the table; the
[vocabulary reference](super::ref_vocabulary_macros_features) has the full one.

| Feature | Enables | Notes |
|---------|---------|-------|
| `std` *(default)* | the `std` library, all std-only backends | with `combinators`, the whole of `default` |
| `alloc` | `Vec`/`String` drivers without `std` | no-std with an allocator |
| *(neither)* | core-only parsing | bounded containers only |
| `logos` / `logos_0_16` | the [`LogosLexer`](crate::next::lexer::logos::LogosLexer) adapter | 0.16 is the only supported major |
| `rowan` / `rowan_0_17` | the recording [`Sink`](crate::next::cst::Sink) and typed tree views | implies `std` |
| `unstable-raw` | the raw checkpoint triple | otherwise the guards are the surface |
| `conformance` | the lexer test kit | implies `alloc` |
| `fuzz` | the operation-script harness | implies `std` |
| `trace` | `traced`, and what each input does: see [`trace`](crate::next::trace) | implies `std` |
| `stacker` | a fresh stack segment under each Pratt frame when the native stack is nearly used up | implies `std` and `pratt`; it does not raise the depth budget |
| `bytes` / `bstr` / `hipstr` / `packvec` | more [`Source`](crate::Source)/[`Slice`](crate::Slice) backends | none implies `std` |
| `smallvec` / `heapless` / `tinyvec` | more [`Container`](crate::container::Container) backends | `smallvec` needs `alloc` or `std` beside it |

### The combinator gates

`combinators` is an umbrella over thirteen family gates, each settable on its own. What the
families sit on stays unconditional: `parse`, the parser traits, `expect`, `delimited`, the
recoveries, `opt`, `padded`, `node` and `labelled`.

| Feature | Enables |
|---------|---------|
| `combinators` *(default)* | every family below |
| `any` | `any()` and its `spanned`/`sliced`/`located` forms |
| `fail` | `fail` / `fail_with` |
| `filter` | `filter`, `filter_with`, `filter_map`, `filter_map_with` |
| `fold` | the fold drivers (`fold_while`, `try_fold*`, `rfold*`); implies `many` |
| `ident` | `ident()` and `ident_except` |
| `keyword` | `keyword()` and `keyword_exact` |
| `many` | `repeated*`, `separated*`, the rules of a repetition, `list` and `separated1` |
| `map` | `map` / `map_with` |
| `peek` | `peek_then*`, `peek_then_choice`, `dispatch_on_kind` and its fused form |
| `pratt` | the Pratt drivers and `PrattToken` |
| `punct` | the punctuation parsers and `parens`/`braces`/`brackets`/`angles` |
| `then` | `then`, `then_ignore`, `ignore_then`, `then_value`, `and_then`, `and_then_with` |
| `validate` | `validate` / `validate_with` |
