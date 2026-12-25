# The atomic emitter

The [engine chapter](super::arch_parsing_engine) said that the emitter is a part of the input, and
the [checkpoint chapter](super::arch_checkpoint_rewind) that a rollback takes back what it was
told. This chapter takes the emitter on its own terms: what it is, why it is one small trait, and
how it goes back. The tutorial side is [chapter 7](super::ch07_diagnostics); the flat catalog is
the [errors, emitters & context reference](super::ref_errors_emitters_context).

## Diagnostics are an effect, and effects are pluggable

A parser discovers a problem while it reads: a token that does not fit, a source that ends early, a
text that is no token. What happens *next* — stop the parse, record the problem and go on, drop it —
is no property of the grammar. It is a policy, and one policy for the whole parse. So tokora puts
it in one replaceable object, the **emitter**, and the parser writes the same line either way:

```text
inp.emit(span, err)?;
```

The protocol is a `Result`. `Ok(())` means that the parse goes on; `Err` means that it ends, with an
error of the grammar or with a stop. *The emitter returns that verdict, not the call site.*
[`Fatal`](crate::next::Fatal) answers `Err`, so the `?` ends the parse;
[`Verbose`](crate::next::Verbose) records and answers `Ok`, so the loop goes on. The parser cannot
tell which it runs under.

Why an object beside the parser rather than a richer return type? Because the choice is the same
over a whole parse and has nothing to do with any one combinator. In a return type it would thread
through every signature. So you do not write a "collecting parser" and a "fail-fast parser" — you
write *a* parser and choose an emitter.

Because the emitter goes back with the input, a branch that is abandoned drops its diagnostics
with its tokens. That — *whatever an emitter records must be able to be taken back* — is the shape
of the rest of the trait.

## One trait

<!-- api-digest: Emitter @ next/emitter/mod.rs; complete -->
```text
pub trait Emitter<'inp, L: Lexer<'inp>, E> {
    // What this emitter needs to go back: `()`, a count, a struct, or the inner emitter's.
    type Mark;

    fn mark(&mut self) -> Self::Mark;
    fn rewind(&mut self, to: &L::Offset, mark: Self::Mark);
    fn error(&mut self, span: L::Span, error: E) -> Answer<E>;
    fn lexer_error(&mut self, span: L::Span, error: LexErrorOf<'inp, L>) -> Answer<E>;

    // Each of these has a body.
    fn problem<P: Problem>(&mut self, span: L::Span, problem: P) -> Answer<E>
    where E: From<P> { … }
    fn warning(&mut self, span: L::Span, warning: E) -> Answer<E> { … }
    fn skipped(&mut self, span: L::Span, tokens: usize) -> Answer<E> { … }
    fn enter_label(&mut self, label: &'static str) { … }
    fn exit_label(&mut self) { … }
    fn bind(&mut self, src: &'inp L::Source) { … }
    fn token(&mut self, kind: KindOf<'inp, L>, start: &L::Offset, end: &L::Offset) { … }
}
```

The error type `E` is the context's, not the emitter's: one emitter serves every grammar.

An [`Answer`](crate::next::Answer) is `Result<(), Ending<E>>`. `Err(error.into())` ends the parse with
an error of the grammar, and a recovery may still pick that up. The two other
[endings](crate::next::Ending) stop it, and nothing picks that up: every read from there on
gives the same [`Halt`](crate::next::Halt). An emitter that has seen a hundred errors, and has enough,
answers `Err(Ending::Stopped(reason))`; `Verbose` answers `Err(Ending::Memory)` when there is no
memory for what it is told. The input fills in the place. If the branch in which the emitter said so
goes back, the stop goes with what was told there: the emitter says it again when it is so again.

**What tokora itself finds wrong** is one type for each mistake — an unexpected token, an unclosed
pair, a list that is too short, an operator without an operand — and each has the small trait
[`Problem`](crate::next::Problem). A combinator asks your error type for what it can meet, by
`From`, so the compiler checks that the error covers the grammar and no more. An emitter hears all
of them through the one method [`problem`](crate::next::Emitter::problem). One that treats a class
of them in its own way looks at [`Problem::KIND`](crate::next::Problem), a constant, so the test
is decided when the code is compiled.

### Going back

[`mark`](crate::next::Emitter::mark) is taken when a place is kept, and
[`rewind`](crate::next::Emitter::rewind) is handed it when the input goes back. `rewind` has no
body: a recording emitter that inherited one that does nothing would keep the diagnostics of
branches that were abandoned, and nothing could notice. So every emitter says how its record goes
back; for one that records nothing the mark is `()` and the body empty.

`mark`, `rewind` and the `Drop` of a mark run while a panic unwinds, so they must not panic then. An
emitter that can see that a mark is no longer good may panic at other times, before it writes
anything. There is no call for a branch that is *kept*: its mark is dropped.

### The methods with a body

A diagnostics emitter needs none of them. The one that matters for a wrapper is that each of them
**does nothing, or the usual thing**: an emitter that wraps another one forwards each, or the inner
one does not hear of it.

- [`skipped`](crate::next::Emitter::skipped) — a recovery passed over a region. It is told once for
  the region, not for each token.
- [`token`](crate::next::Emitter::token) — a token was taken. It is told once for each, everywhere
  a token is taken, which is why every parser that takes tokens can build a tree.
- [`bind`](crate::next::Emitter::bind) — the input hands over its own source before the first item.
  An emitter that reads the text, as a recorder of trees does, needs no one to name the source to
  it.

## The one capability beside it

[`CstEmitter`](crate::next::CstEmitter) hears where the nodes of a tree begin and end. It is a
trait of its own, because it is the bound of a grammar that says so. `Fatal`, `Silent`, `Ignored`
and `Verbose` are `CstEmitter`s that build no tree: they do nothing in each method, so one grammar
serves with and without a tree.

One method, [`cst_demote`](crate::next::CstEmitter::cst_demote) — the failing exit of a node — has
no body, for the same reason as `rewind`: a wrapper that forwarded the others and left this one out
would keep nodes in the tree that were none, and only on the paths of errors. And a grammar that
builds a tree asks for `CstEmitter` although most of its methods have bodies, so that a wrapper
which forwards the diagnostics and forgets the structure is a compile error and not an empty tree.

## The built-ins as design points

| Emitter | Effect | State |
|---|---|---|
| [`Fatal`](crate::next::Fatal) | returns the error, so the first diagnostic ends the parse | none |
| [`Verbose<E, S, A>`](crate::next::Verbose) | records every diagnostic, or the first `n`, and goes on | one log in the order of telling, and its order by places |
| [`Silent`](crate::next::Silent) | drops every diagnostic, and never converts one | none |
| [`Ignored`](crate::emitter::Ignored) | the same | none |
| [`Sink`](crate::next::cst::Sink) | writes down tokens and nodes, and forwards to the emitter inside | events and the inner emitter (`rowan`) |

`Verbose` is the reference for an emitter that records. Its mark counts what it was told, and its
`rewind` takes back every entry past the mark, newest first. That it goes by the **order** of the
entries, and not by places in the source, is what lets it drop a speculative diagnostic of no width
and keep an earlier one at the *same* place.

## One assembly, three policies

One parser, run under three emitters that answer its single `emit` line differently. The lexer is
the one-character lexer of the [engine chapter](super::arch_parsing_engine).

```rust
# use tokora::{
#   SimpleSpan, Token,
#   error::{UnexpectedEot, UnexpectedToken},
#   next::{Aside, Lexer, Scan},
# };
# #[derive(Debug, PartialEq)]
# struct Error;
# impl From<core::convert::Infallible> for Error {
#   fn from(e: core::convert::Infallible) -> Self { match e {} }
# }
# impl<'a, T, K: Clone, S, G: ?Sized> From<UnexpectedToken<'a, T, K, S, G>> for Error {
#   fn from(_: UnexpectedToken<'a, T, K, S, G>) -> Self { Error }
# }
# impl<O, G: ?Sized, K: Clone + 'static> From<UnexpectedEot<O, G, K>> for Error {
#   fn from(_: UnexpectedEot<O, G, K>) -> Self { Error }
# }
#
# #[derive(Debug, Clone, PartialEq)]
# enum Tok { Digit(u32), Plus }
# #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
# enum Kind { Digit, Plus }
# impl core::fmt::Display for Kind {
#   fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result { write!(f, "{self:?}") }
# }
# impl Token<'_> for Tok {
#   type Kind = Kind;
#   type Error = core::convert::Infallible;
#   const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;
#   fn kind(&self) -> Kind {
#     match self { Tok::Digit(_) => Kind::Digit, Tok::Plus => Kind::Plus }
#   }
#   fn is_trivia(&self) -> bool { false }
# }
#
# /// A lexer is a type without a value.
# struct CharLexer;
#
# impl<'a> Lexer<'a> for CharLexer {
#   type Offset = usize;
#   type Source = str;
#   type Token = Tok;
#   type State = ();
#   type Scratch = ();
#   type Span = SimpleSpan;
#
#   fn scan(
#     src: &'a str,
#     mut at: usize,
#     _: &mut (),
#     out: &mut Aside<Tok, core::convert::Infallible>,
#     _: &mut (),
#   ) -> Scan<Kind> {
#     let bytes = src.as_bytes();
#     while bytes.get(at) == Some(&b' ') { at += 1; }
#     let Some(&c) = bytes.get(at) else { return Scan::End { at } };
#     let kind = if c == b'+' {
#       Kind::Plus
#     } else {
#       // A digit is more than its kind: the token itself is left aside.
#       out.token(Tok::Digit(u32::from(c - b'0')));
#       Kind::Digit
#     };
#     Scan::Token { kind, start: at, end: at + 1 }
#   }
#
#   // Only `+` leaves nothing aside.
#   fn token(_: Kind, _: &'a str) -> Tok { Tok::Plus }
# }
#
use tokora::{
  emitter::Severity,
  next::{
    Context, FatalContext, Input, Limits, PResult, ParserContext, Silent, Verbose,
    parse::{parse, parse_with},
  },
};

fn digits<'a, C>(inp: &mut Input<'a, C>) -> PResult<'a, Vec<u32>, C>
where
  C: Context<'a, Lexer = CharLexer, Error = Error>,
{
  let mut out = Vec::new();
  while let Some(tok) = inp.next()? {
    match tok.data {
      Tok::Digit(n) => out.push(n),
      // A `+` where a digit belongs. THE line that the emitter answers.
      Tok::Plus => inp.emit(tok.span, Error)?,
    }
  }
  Ok(out)
}

// ── Fatal: the first diagnostic is the `Err` that the caller has. ──
type Failing<'a> = FatalContext<'a, CharLexer, Error>;
assert!(parse::<Failing<'_>, _>(digits, "1+2").is_err());

// ── Verbose: the same `digits`, to the end of the source. ──
type Collecting<'a> = ParserContext<'a, CharLexer, Error, Verbose<Error>>;
let (out, emitter) =
  parse_with::<Collecting<'_>, _>(digits, "1+2", (), Verbose::new(), Limits::DEFAULT);
assert_eq!(out.expect("Verbose records, and ends nothing"), vec![1, 2]);
assert_eq!(emitter.errors().count(), 1);
let tiers: Vec<Severity> = emitter.diagnostics().map(|d| d.severity()).collect();
assert_eq!(tiers, [Severity::Error]);

// ── Silent: the same values, and nothing kept. ──
type Quiet<'a> = ParserContext<'a, CharLexer, Error, Silent>;
assert_eq!(parse::<Quiet<'_>, _>(digits, "1+2").expect("never fails"), vec![1, 2]);
```

Three runs, one `digits`. The grammar never asked which emitter it has.

## Where to go next

- **How the input keeps a place and comes back** — the
  [checkpoint chapter](super::arch_checkpoint_rewind).
- **How taken tokens become a lossless tree** — the
  [event-stream chapter](super::arch_event_stream_cst).
- **The flat catalog** — every emitter and error type as terse entries: the
  [errors, emitters & context reference](super::ref_errors_emitters_context).
