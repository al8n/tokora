# 9. Partial input

Every parse so far started with the whole source in hand. A network socket does not work that
way: bytes arrive in chunks, and a parser that must wait for the last one is a parser that
cannot stream. But the naive fix is a bug factory. Given the bytes `1 + 2`, is the final token
the integer `2`? Or is it the first digit of `23`, whose second digit is still in flight? A
parser that guesses will, sooner or later, guess wrong.

tokora's answer is that the *question* has an answer of its own: the parse **stops**, and says that
the source may go on.

## One fact about the source

[`Limits::is_final`](crate::Limits) says whether the source is whole. It is `true` unless you
say otherwise, and then nothing in this chapter happens: chapters 1-8 were all of that kind.

With `is_final: false` the source is a **prefix of a stream that may still grow**, and three rules
hold. In each the parse gets [`Halt::Incomplete`](crate::Halt) instead of an answer that
later bytes could contradict:

1. **A token that more bytes could change is held back.** One that ends at the end of what is there
   might be the beginning of a longer one.
2. **A text that the lexer refuses at the end** is held back the same way: garbage there might be
   the beginning of something valid.
3. **The end of what is there is not the end of the source.** It is a request for more bytes.

How far a token was decided is the lexer's to say. A scan answers
[`Scan::Token`](crate::Scan) for a token that it decided within its own end, with at most one
look behind it, and says with [`Scan::looked`](crate::Scan::looked) when it looked further — an
integer beside a float, `1` of `1.`, is such a case. So a token may be held back although it ends
before the end of the buffer. A lexer that cannot say how far it looked holds every token back
until the source is whole.

This costs something: a token at the end of a buffer becomes visible only when more bytes arrive
*or* the source is said to be whole. That is the only sound answer. The sole proof that `2` is not
the start of `23` is another byte, or a promise that there will not be one.

## Who says that the source is whole

`is_final` is not a fact about the *grammar*. It is a fact about the **world**: nothing more is
coming. Only the code that holds the socket can know it, so it is stated where the input is made,
in its [`Limits`](crate::Limits), or later with [`seal`](crate::Input::seal).

It only goes one way. There is no call that makes a whole source partial again, and going back
(chapter 6) does not: a rollback that un-ended a stream would ask for a refill that can never come.
`seal` is a call on the input, so a parser can reach it too. Leave it to the driver: a parser that
seals a stream throws away rule 1, and accepts a `2` that may be a `23`.

## A stop, not an error

`Halt::Incomplete` is a [stop](crate::Failure), like a spent budget. So it is not in your
error type, and your error type needs nothing for partial input. No recovery takes it
(chapter 8), no look or choice takes it for "not here", and a repetition does not take it for its
end. A parser that was written for a whole source runs on a partial one unchanged.

## No source that grows: the caller owns the buffer

tokora has **no growable source**, and that is a deliberate line. An input borrows one immutable
source for its whole life — which is what makes slices free and going back cheap: the source cannot
move under it.

So going on lives with the caller. It owns the byte buffer; on a stop for more input it appends the
next chunk to *its own* buffer and runs the parser again over the larger slice. tokora never reads,
never waits, never owns a socket. It parses what you hand it and tells you when it needs more.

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
# type CalcLexer<'a> = tokora::lexer::LogosLexer<'a, Tok>;
# use tokora::{
#   error::{Unclosed, UnexpectedEot, UnexpectedToken},
#   Context, Fatal, FatalContext, Input, PResult,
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
use tokora::{Failure, Halt, Limits, parse::parse_with};

/// Sum every integer in the chunk. Nothing here knows about partial input.
fn sum<'inp, C: Calc<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, i64, C> {
  let mut total = 0i64;
  while let Some(tok) = inp.next()? {
    // ↑ a token that is held back comes out here as `Halt::Incomplete`, and `?` hands it on.
    match tok.data {
      Tok::Int(n) => total += n,
      Tok::Plus => {}
      _ => return Err(CalcError::Unexpected.into()),
    }
  }
  Ok(total)
}

/// One attempt over what has arrived.
fn attempt(src: &str, is_final: bool) -> Result<i64, Failure<CalcError>> {
  let limits = Limits::DEFAULT.with_is_final(is_final);
  parse_with::<Cx<'_>, _>(sum::<Cx<'_>>, src, (), Fatal, limits).0
}

// ── The same bytes, one fact of difference. ──

// Not whole: the `2` ends at the end of the buffer, so it is held back. It might yet be a
// `23`, and nothing in these bytes can show otherwise.
assert!(matches!(
  attempt("1 + 2", false),
  Err(Failure::Halt(Halt::Incomplete { .. }))
));

// Whole: the promise that no more bytes are coming. The token is given, and the parse ends.
assert_eq!(attempt("1 + 2", true), Ok(3));

// ── And the loop that falls out of it: the caller owns the buffer. ──

let chunks = ["1 +", " 2", " + 30"];
let mut buffer = String::new();
let mut refills = 0;
let mut answer = None;

for (i, chunk) in chunks.iter().enumerate() {
  buffer.push_str(chunk); // the growable thing is *yours*, not tokora's
  let is_final = i + 1 == chunks.len();
  match attempt(&buffer, is_final) {
    Ok(total) => {
      answer = Some(total);
      break;
    }
    // Not a failure — a request. Append the next chunk and run again over the longer slice.
    Err(Failure::Halt(halt)) if halt.is_incomplete() => refills += 1,
    Err(other) => panic!("a real failure: {other:?}"),
  }
}

assert_eq!(answer, Some(33));
assert_eq!(refills, 2);
```

## A session that keeps count

A loop like the one above reads the buffer from its beginning each time, so a stream that comes a
byte at a time costs the square of its length. [`PartialSession`](crate::input::PartialSession)
is that loop with a bound: you give it a [`Budget`](crate::input::Budget) over all attempts
together, it refuses a buffer that became shorter, and after a stop that more input cannot lift
(a spent budget, a refused level) every further attempt answers that stop at once. Its attempts run
with an emitter of their own each, so it takes only an emitter that can be told the same thing
twice.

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
# type CalcLexer<'a> = tokora::lexer::LogosLexer<'a, Tok>;
# use tokora::{
#   error::{Unclosed, UnexpectedEot, UnexpectedToken},
#   Context, Fatal, FatalContext, Input, PResult,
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
  Failure, Halt,
  input::{Budget, PartialSession},
};

fn sum<'inp, C: Calc<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, i64, C> {
  let mut total = 0i64;
  while let Some(tok) = inp.next()? {
    match tok.data {
      Tok::Int(n) => total += n,
      Tok::Plus => {}
      _ => return Err(CalcError::Unexpected.into()),
    }
  }
  Ok(total)
}

let mut session = PartialSession::new((), Budget::Bytes(1024));

let mut buffer = String::from("1 +");
let first = session.parse::<Cx<'_>, _>(&buffer, false, Fatal, sum);
assert!(matches!(
  first,
  Err(Failure::Halt(Halt::Incomplete { .. }))
));

buffer.push_str(" 2 + 30");
assert_eq!(session.parse::<Cx<'_>, _>(&buffer, true, Fatal, sum), Ok(33));
```

### Lossless trees in a session

With the `rowan` feature, [`PartialSession::parse_lossless`](crate::input::PartialSession::parse_lossless)
(and [`PartialSession::parse_lossless_in`](crate::input::PartialSession::parse_lossless_in) with
a caller's allocator) builds a fresh [`Sink`](crate::cst::Sink) for each attempt and hands back a
[`Cst`](crate::cst::Cst) beside the parse result. The session's [`Budget`](crate::input::Budget)
bounds the sum of both tokens and tree events across all attempts, while
[`Limits::items`](crate::Limits::items) and the allocator bound the memory live during one attempt.
Passing an owned inner emitter per attempt keeps only the last attempt's diagnostics; a refused
attempt reads nothing and returns an unbound [`Cst`](crate::cst::Cst) whose
[`finish`](crate::cst::Cst::finish) and [`finish_partial`](crate::cst::Cst::finish_partial) answer
[`FinishError::NoSource`](crate::cst::FinishError::NoSource).

```rust
# #[cfg(feature = "rowan_0_17")] {
# use tokora::{Token as TokenT, logos::{self, Logos}};
# #[derive(Clone, Debug, Default, PartialEq)]
# struct LexError;
# impl From<()> for LexError { fn from(_: ()) -> Self { LexError } }
# #[derive(Debug, Clone, PartialEq, Logos)]
# #[logos(crate = logos, error = LexError)]
# enum Tok {
#   #[regex(r"[ \t\r\n]+")] Space,
#   #[regex(r"[0-9]+", |lex| lex.slice().parse::<i64>().map_err(|_| LexError))]
#   Int(i64),
#   #[token("+")] Plus,
# }
# #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
# enum TokKind { Space, Int, Plus }
# impl core::fmt::Display for TokKind {
#   fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
#     core::fmt::Debug::fmt(self, f)
#   }
# }
# impl TokenT<'_> for Tok {
#   type Kind = TokKind;
#   type Error = LexError;
#   const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;
#   const SURFACES_TRIVIA: bool = true;
#   fn kind(&self) -> TokKind {
#     match self { Tok::Space => TokKind::Space, Tok::Int(_) => TokKind::Int, Tok::Plus => TokKind::Plus }
#   }
#   fn is_trivia(&self) -> bool { matches!(self, Tok::Space) }
# }
# type SumLexer<'a> = tokora::lexer::LogosLexer<'a, Tok>;
# use tokora::{
#   Context, CstEmitter, Failure, Fatal, Halt, Input, PResult, ParseInput as _,
#   combinator::node,
#   cst::{CstProfile, KindValidator, LosslessContext},
#   input::{Budget, PartialSession},
# };
# type Cx<'inp> = LosslessContext<'inp, SumLexer<'inp>, LexError, Fatal>;
const ROOT: u16 = 0;
const EXPR: u16 = 1;
const SPACE: u16 = 2;
const INT: u16 = 3;
const PLUS: u16 = 4;
const ERROR: u16 = 5;
const GAP: u16 = 6;

let profile = CstProfile::new(
  |kind: TokKind, _: &str| match kind {
    TokKind::Space => SPACE,
    TokKind::Int => INT,
    TokKind::Plus => PLUS,
  },
  KindValidator::new(|kind| kind <= GAP),
  ERROR,
  GAP,
);

fn sum<'inp, C>(inp: &mut Input<'inp, C>) -> PResult<'inp, i64, C>
where
  C: Context<'inp, Lexer = SumLexer<'inp>, Error = LexError>,
  C::Emitter: CstEmitter<'inp, SumLexer<'inp>, LexError>,
{
  node(EXPR, |inp: &mut Input<'inp, C>| {
    let mut total = 0i64;
    while let Some(tok) = inp.next()? {
      if let Tok::Int(n) = tok.data {
        total += n;
      }
    }
    Ok(total)
  })
  .parse_input(inp)
}

let mut session = PartialSession::new((), Budget::Bytes(1024));
let mut buffer = String::from("1 +");

let (partial_cst, first) = session.parse_lossless::<Cx<'_>, _, _>(&buffer, false, Fatal, profile, sum);
assert!(matches!(first, Err(Failure::Halt(Halt::Incomplete { .. }))));
assert_eq!(partial_cst.finish_partial(ROOT).0.unwrap().to_string(), "1 +");

buffer.push_str(" 2 + 30");
let (cst, out) = session.parse_lossless::<Cx<'_>, _, _>(&buffer, true, Fatal, profile, sum);
assert_eq!(out, Ok(33));
assert_eq!(cst.finish(ROOT).0.unwrap().to_string(), "1 + 2 + 30");
# }
```

A grammar whose text is a row of items need not start over at all:
[`resume`](crate::Input::resume) gives the place and the lexer's state between two items, and
[`resume_at`](crate::Input::resume_at) makes an input that goes on from there when more has
arrived.

## Why chapter 8 came first

Recovery skips input on the theory that the input is **wrong**. At the end of a stream that may
still grow the input is not wrong — it is merely **unfinished**, and skipping it would silently
throw away bytes that have not arrived yet, turning a request for more into data loss. A stop is
not an error, so recovery never sees it. A streaming parser can use recovery, and recovery will
never eat the end of what has arrived.

Calc's implementation is complete: it lexes, parses, dispatches, computes expressions,
speculates, reports, recovers, and streams. Chapter 10, Testing, finishes the fundamentals by
showing how to verify a lexer and parser.
