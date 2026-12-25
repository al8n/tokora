# Reference: errors, emitters & context

Three things stand behind every parser signature in this book: the **error model** (what a failure
*is*), the **emitter** (what happens to a diagnostic that a parse can go on after), and the
**context** (which names them, with the lexer). The tutorial treatments are
[chapter 7 (diagnostics)](super::ch07_diagnostics), [chapter 8 (recovery)](super::ch08_recovery)
and [chapter 9 (partial input)](super::ch09_streaming).

## How to read this reference

- **Signatures** are trimmed in `text` blocks; the compiling ` ```rust ` blocks show minimal real
  uses.
- The examples share one hidden scaffold — a small lexer written by hand, `CharLexer`, over
  one-character tokens (`Digit`, `Ident`, and `,` `;` `+` `*` `(` `)` `[` `]`), the same as in the
  [combinator reference](super::ref_combinators).
- The `Lang: ?Sized = ()` marker rides the error types; a crate with one language leaves it at `()`.

---

## A failure has two shapes

```text
type PResult<'inp, O, C> = Result<O, Failure<C::Error, Offset>>;

enum Failure<E, O = usize> {
    Error(E),        // the text is wrong: your error type
    Halt(Halt<O>),   // the parse stopped
}

enum Halt<O = usize> {
    Budget { at, limit },     // the budget of items is spent
    Depth { at, limit },      // nested too deeply
    Operators { at, limit },  // more operators wait than may
    Bytes { at, limit },      // a session has used up its budget
    Memory { at },            // the allocator has nothing more
    Incomplete { at },        // the source may go on
    Lexer { at },             // a limit of the lexer's own
    Stuck { at },             // nothing moves: a lexer or a parser that takes nothing for ever
    Stopped { at, reason },   // the caller's own: a cancelled editor, a deadline
}
```

`?` turns your error into a [`Failure`](crate::next::Failure). A [stop](crate::next::Halt) is no
error: no recovery takes it, no look or choice reads it as "not here", and it stays — every read
from then on gives it again, until a parser that knows of it lifts it with
[`Input::lift_stop`](crate::next::Input::lift_stop). A stop may come to say more, so a pattern ends
with `..`, as in `Halt::Depth { at, .. }`; one to compare with is made by a function of its name,
`Halt::depth(3, 128)`. Where one type has to hold both,
`Failure::into_error` turns a stop into your error, which then needs `From<Halt>`.

---

## The error model

A parser never dictates your error type. Each combinator asks for the **leaf** error of its
failure, by std's `From`, so your error type covers what your grammar uses — and the compiler
checks that: a missing `From` is an error at the call that needs it.

| What goes wrong | Leaf type | Asked for by |
|---|---|---|
| bytes that are no token | your `Token::Error` | the emitter (`Fatal` needs `From` of it) |
| a token in the wrong place | [`UnexpectedToken`](crate::error::UnexpectedToken) | `expect`, punctuation, names, dispatch, lists |
| the source ends too early | [`UnexpectedEot`](crate::error::UnexpectedEot) | the same |
| an opener without its closer | [`Unclosed`](crate::error::Unclosed) | `delimited`, `parens`, lists between a pair |
| two items with nothing between them | [`MissingSeparator`](crate::next::problem::MissingSeparator) | separated lists |
| a separator that may not stand there | [`UnexpectedSeparator`](crate::next::problem::UnexpectedSeparator) | separated lists |
| a separator with no item beside it | [`MissingSyntax`](crate::error::MissingSyntax) | separated lists |
| too few, too many items | [`TooFew`](crate::error::TooFew), [`TooMany`](crate::error::TooMany) | a list with `at_least`, `at_most`, `bounded` |
| a container out of room | [`FullContainer`](crate::error::FullContainer) | a list into a bounded container |
| an operator without an operand | [`UnexpectedEoLhs`](crate::error::UnexpectedEoLhs), [`UnexpectedEoRhs`](crate::error::UnexpectedEoRhs) | the Pratt engines |
| two operators that do not associate | [`NonAssociativeChain`](crate::error::NonAssociativeChain) | the Pratt engines |

A rule of a list asks only when it is used: a list without a maximum does not ask for
`From<TooMany>`, and a list into a `Vec` does not ask for `FullContainer`.

Each problem type has the small trait [`Problem`](crate::next::Problem), with a constant
[`KIND`](crate::next::ProblemKind) that an emitter can look at. The separator problems carry their
position as a type ([`Between`](crate::next::problem::Between),
[`Leading`](crate::next::problem::Leading), [`Trailing`](crate::next::problem::Trailing)); an error
that does not care is generic over it.

- **The expected set.** A mismatch says what was wanted:
  [`UnexpectedToken`](crate::error::UnexpectedToken) carries an
  [`Expected<Kind>`](crate::utils::Expected) (`One(kind)` or `OneOf(set)`), and
  [`dispatch_on_kind`](crate::next::parse::ParseChoice::dispatch_on_kind) gives its whole table on
  a miss. The end-of-source errors are generic over the set's type, so write their `From` for each
  `Set: Clone + 'static`.

```text
enum Expected<'a, T: Clone> { One(T), OneOf(CowSlice<'a, T>) }
```

The example wires an error enum for two of these and drives both:

```rust
# use core::{convert::Infallible, fmt};
# use tokora::{
#   SimpleSpan, Token,
#   next::{Aside, Lexer, Scan},
#   punct::{CloseBracket, CloseParen, Comma, OpenBracket, OpenParen, Semicolon},
#   token::PunctuatorToken,
# };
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
use tokora::{
  error::{UnexpectedEot, UnexpectedToken},
  next::{Failure, FatalContext, Input, PResult, ParseInput, combinator::expect, parse::parse},
  utils::Expected,
};

// Your error type is an ordinary enum, and each `From` wires one leaf to one variant.
#[derive(Debug, PartialEq)]
enum Error {
  Lex,        // the lexer's own error
  Unexpected, // a wrong token
  Eot,        // the source ended where a token was required
}
impl From<Infallible> for Error {
  fn from(e: Infallible) -> Self { match e {} }
}
impl<'a, T, K: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, K, S, Lang>> for Error {
  fn from(_: UnexpectedToken<'a, T, K, S, Lang>) -> Self { Error::Unexpected }
}
impl<O, Lang: ?Sized, Set: Clone + 'static> From<UnexpectedEot<O, Lang, Set>> for Error {
  fn from(_: UnexpectedEot<O, Lang, Set>) -> Self { Error::Eot }
}

type Ctx<'a> = FatalContext<'a, CharLexer, Error>;

fn a_plus<'a>(inp: &mut Input<'a, Ctx<'a>>) -> PResult<'a, Tok, Ctx<'a>> {
  expect(|t: &Tok| if matches!(t, Tok::Plus) { Ok(()) } else { Err(Expected::one(Kind::Plus)) })
    .parse_input(inp)
}
// a wrong token → `UnexpectedToken` → `Error::Unexpected`
assert_eq!(parse::<Ctx<'_>, _>(a_plus, "*"), Err(Failure::Error(Error::Unexpected)));
// the source ended where a token was required → `UnexpectedEot` → `Error::Eot`
assert_eq!(parse::<Ctx<'_>, _>(a_plus, ""), Err(Failure::Error(Error::Eot)));
```

---

## Emitters

The emitter decides *what happens to a diagnostic*. A parser calls
[`emit`](crate::next::Input::emit) (or [`warn`](crate::next::Input::warn), or a combinator does so
for it) and carries on with `?`; the emitter's answer is what the `?` sees. Same parser code,
opposite behavior, chosen by the context.

### The trait

<!-- api-digest: Emitter @ next/emitter/mod.rs; complete; names-only -->
```text
trait Emitter<'inp, L, E> {
    type Mark;                                  // what you need to go back
    fn mark(..);                                // required
    fn rewind(.., Mark);                        // required: how does your record go back?
    fn error(.., E)          -> Answer;         // required: an error a parse can go on after
    fn lexer_error(.., ..)   -> Answer;         // required: a text the lexer refused
    fn problem(..)           // what a combinator found; makes an E of it unless you say otherwise
    fn warning(..)           // never ends a parse unless you say otherwise
    fn skipped(..)           // one note for each region a recovery passed over
    fn enter_label(..)                           // "while parsing X", until
    fn exit_label(..)                            // the name ends
    fn bind(..)              // the source of the parse
    fn token(..)             // each token that is taken
}
```

An [`Answer`](crate::next::Answer) is `Result<(), `[`Ending<E>`](crate::next::Ending)`>`. `Ok(())` means that the parse goes on,
`Err(error.into())` that it ends with an error of the grammar, and `Err(Ending::Stopped(reason))` or
`Err(Ending::Memory)` that it stops, whoever would recover. `mark` and `rewind` have no body: an
emitter that records must say how its record goes back. An emitter that wraps another one forwards
each method.

A grammar that builds a tree asks for [`CstEmitter`](crate::next::CstEmitter) as well; the built-in
diagnostics emitters are `CstEmitter`s that build nothing.

### Built-in emitters

| Emitter | Behavior | Reach for it when |
|---------|----------|-------------------|
| [`Fatal`](crate::next::Fatal) | returns the error, so `?` ends the parse; stores nothing | the first error ends the job (config, query, protocol frame) |
| [`Verbose<E, S = SimpleSpan, A = DefaultAlloc>`](crate::next::Verbose) | records every diagnostic, and goes on; `with_max_diagnostics(n)` keeps the first `n` and counts the errors past them | a person reads the output (compiler, IDE) — needs `std`/`alloc` |
| [`Silent`](crate::next::Silent) | drops every diagnostic, and never converts one | a best-effort parse |
| [`Ignored`](crate::emitter::Ignored) | the same | |
| [`Sink`](crate::next::cst::Sink) (`rowan`) | writes down tokens and nodes, and forwards to the emitter inside | a lossless tree |

A policy of your own — say, one that only counts missing separators — overrides
[`problem`](crate::next::Emitter::problem) and looks at `P::KIND`.

### Reading a collected harvest

[`Verbose`](crate::next::Verbose) gives `errors()`, `warnings()` and `skipped()` with their spans, in
the order of the places in the text; [`by_place()`](crate::next::Verbose::by_place), all of them in
that order, and [`diagnostics()`](crate::next::Verbose::diagnostics), all of them in the order in which
they were told, as [`Diagnostic`](crate::next::emitter::Diagnostic) values; `into_errors()` by value;
and `has_errors()`.

| Read-side type | What it is |
|----------------|-----------|
| [`Severity`](crate::emitter::Severity) | the two tiers — `Error` / `Warning`; a classification, not a decision |
| [`Diagnostic<'a, S, E>`](crate::next::emitter::Diagnostic) | one borrowed record: `.span()`, `.labels()`, `.kind()`, `.severity()`, `.payload()` |
| [`DiagnosticKind<'a, E>`](crate::next::emitter::DiagnosticKind) | `Error(&E)` / `Warning(&E)` / `SkippedRegion(usize)` |
| [`Diagnostics<'a, E, S>`](crate::next::emitter::Diagnostics) | the iterator, from `diagnostics()` and `by_place()` |

One parser under two emitters:

```rust
# use core::{convert::Infallible, fmt};
# use tokora::{
#   SimpleSpan, Token,
#   next::{Aside, Lexer, Scan},
#   punct::{CloseBracket, CloseParen, Comma, OpenBracket, OpenParen, Semicolon},
#   token::PunctuatorToken,
# };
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
use tokora::{
  emitter::Severity,
  next::{Context, Failure, FatalContext, Input, PResult, ParserContext, Verbose, parse::parse},
};

#[derive(Debug, PartialEq)]
struct Error;
impl From<Infallible> for Error {
  fn from(e: Infallible) -> Self { match e {} }
}

// One parser, generic over the context, so the *same* code runs fail-fast or collecting.
fn line<'a, C>(inp: &mut Input<'a, C>) -> PResult<'a, u32, C>
where
  C: Context<'a, Lexer = CharLexer, Error = Error>,
{
  match inp.try_expect(|t| matches!(t.data, Tok::Digit(_)))? {
    Some(token) => Ok(match token.data { Tok::Digit(n) => n, _ => unreachable!() }),
    None => {
      // The one line that the emitter answers: under `Fatal` this `?` ends the parse;
      // under `Verbose` the diagnostic is filed and we return a recovered value.
      let at = inp.offset();
      inp.emit(SimpleSpan::new(at, at), Error)?;
      Ok(0)
    }
  }
}

type Failing<'a> = FatalContext<'a, CharLexer, Error>;
assert_eq!(parse::<Failing<'_>, _>(line, "*"), Err(Failure::Error(Error)));

type Collecting<'a> = ParserContext<'a, CharLexer, Error, Verbose<Error>>;
let mut inp = Input::<Collecting<'_>>::new("*", Verbose::new());
let value = line(&mut inp).unwrap();
assert_eq!(value, 0); // the recovered value; the parse did not fail
let errors = inp.emitter();
assert_eq!(errors.errors().count(), 1);
let tiers: Vec<Severity> = errors.diagnostics().map(|d| d.severity()).collect();
assert_eq!(tiers, [Severity::Error]);
```

---

## The context

A **context** ([`Context`](crate::next::Context)) names everything that a parse needs besides the
source. Signatures are generic over it, so one parser runs under any choice.

<!-- api-digest: Context @ next/context/mod.rs; complete; names-only -->
```text
trait Context<'inp> {
    type Lexer:   Lexer<'inp>;
    type Lang:    ?Sized;
    type Error;                                       // your error model
    type Emitter: Emitter<'inp, Lexer, Error>;        // the policy
    type Memory:  Memory<Slot<'inp, Lexer>> + NewIn<Alloc>;  // where lexed items are kept
    type Alloc:   Alloc;                              // where all memory comes from
}
```

```text
struct ParserContext<'inp, L, E, M = Fatal, Lang = (), A = DefaultAlloc, W = DefaultMemory<'inp, L, A>>;
type FatalContext<'inp, L, E, Lang = (), A = DefaultAlloc> = ParserContext<'inp, L, E, Fatal, Lang, A>;
```

The budgets are not part of it: they are [`Limits`](crate::next::Limits), given where the input is
made (`items`, `levels`, `is_final`).

### Where the memory comes from

`Alloc` is the heap of the program unless the context names another allocator: any
[`Allocator`](core::alloc::Allocator) that can be cloned, such as a reference to an arena. Then
everything that tokora takes comes from there: what is kept for going back, the operators of a long
expression, the containers of lists, what `Verbose` keeps, and the log of a tree (the tree itself is
rowan's). A server that takes one block when it starts asks the heap for nothing while it parses.

```rust,ignore
type Cx<'inp, 'a> = FatalContext<'inp, MyLexer, MyError, (), &'a Arena>;

let mut inp = Input::<Cx<'_, '_>>::new_in(src, Fatal, &arena);
let document = document(&mut inp)?;
```

- The grammar is the same. `collect()` makes its list with the context's allocator, so what a
  production gives is a `Vec<Item, C::Alloc>` there. A parser that builds something of its own has
  [`inp.alloc()`](crate::next::Input::alloc) for it, and
  [`inp.push_into(&mut list, item)?`](crate::next::Input::push_into).
- A list that is long enough from the beginning is made with
  [`inp.list_with_capacity(n)?`](crate::next::Input::list_with_capacity):
  `row.repeated().collect_with(|inp| inp.list_with_capacity(8))`. `Vec::with_capacity_in` would end the
  program when there is no memory.
- A tree that holds itself needs a box: `expr.boxed()`, or [`inp.boxed(expr)?`](crate::next::Input::boxed)
  in a parser that is a function, gives a `Box<Expr, C::Alloc>`. `Box::new_in` would end the program
  when there is no memory; this one stops the parse.
- One list may lie elsewhere: `collect_in(&scratch)`, or `collect_with(|inp| ..)` for any container.
  So may the operators of one expression, with [`stack_in`](crate::next::pratt::Flat::stack_in).
- **Memory that runs out stops the parse** with [`Halt::Memory`](crate::next::Halt). It does not end
  the program, and no recovery takes it for an error of the text.
- The window alone does without. An item that it cannot keep is lexed again if it is wanted again, so
  the answer is the same and comes later. Under a budget of items it is paid for again, too, and the
  parse may be stopped sooner. [`inp.refused_items()`](crate::next::Input::refused_items), and the
  [`Parts`](crate::next::Parts) that [`parse_in`](crate::next::parse::parse_in) gives back, say how often that
  was.

### A dialect is one trait

A grammar says what it asks of its context once, as a trait over `Context`, and each production has
one bound. The error's `From`s can stand in it too, so that a mistake is told at the dialect and
not at a production:

```rust
use tokora::{
  error::{UnexpectedEot, UnexpectedToken},
  next::{Context, Lexer},
};

trait Grammar<'inp>:
  Context<
    'inp,
    Lang = (),
    Error: From<UnexpectedToken<'inp, <Self::Lexer as Lexer<'inp>>::Token, Self::Kind>>
             + From<UnexpectedEot<usize, (), Self::Kind>>,
  >
{
  type Kind: Clone + 'static;
}
```

With fixed types it is shorter still, as `trait Calc<'inp>: Context<'inp, Lexer = CalcLexer<'inp>,
Error = CalcError> {}` in [chapter 2](super::ch02_parsers).

### Naming it in your own parser

| Idiom | Signature shape | Use when |
|-------|-----------------|----------|
| **Concrete** | `fn p<'a>(inp: &mut Input<'a, FatalContext<'a, MyLexer, MyError>>)` | one fixed choice |
| **Generic** | `fn p<'inp, C: MyDialect<'inp>>(inp: &mut Input<'inp, C>)` | one grammar under any emitter and memory |
