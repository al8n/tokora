# The parsing engine: parse while lexing

Every parser you wrote in Part II — the plain functions over an [`Input`](crate::next::Input) from
[chapter 2](super::ch02_parsers), the speculative guards of
[chapter 6](super::ch06_backtracking), the partial sources of
[chapter 9](super::ch09_streaming) — ran on one small engine, and never had to name it. This
chapter names it. It opens Part III, so it sets the register the rest of the part keeps: less *here
is how to call it*, more *here is why it is shaped this way*.

The engine turns a source and a lexer into tokens that a parser takes one at a time, without ever
building a list of them.

## Lex, then parse — and why tokora does neither in that order

The textbook pipeline runs in two phases: the lexer reads the whole source into a `Vec<Token>`, and
then the parser reads the vector. The phases are clean to reason about and they cost a full copy of
the token stream — an allocation proportional to the input, touched twice, with the parser starting
only after the lexer has finished.

```text
Two-phase:   Source ──▶ Lexer ──▶ [ Vec<Token> ] ──▶ Parser
                                   ↑ one allocation, sized to the whole input
```

Tokora runs the two *interleaved*. The parser asks for a token; the input lexes exactly one and
hands it over; the parser decides and asks for the next.

```text
Parse-while-lexing:   Source ──▶ Lexer ◀──▶ Input ◀──▶ Parser
                                  └── on demand, one item at a time
```

What this buys:

- **No list of tokens.** Memory does not grow with the source. Items are kept only while something
  may ask for them again, and then in a memory of a size you choose.
- **One pass.** A token is lexed and read in the same breath.
- **A source that grows falls out.** The parser pulls, so a source that is only the beginning of a
  stream works with the same machinery: the rules of [chapter 9](super::ch09_streaming) stand at
  the one place where an item is read.

What it costs: going back cannot be "read the vector from an earlier index". The input has to keep
a place and come back to it, which is [chapter 6](super::ch06_backtracking) and the
[next but one chapter](super::arch_checkpoint_rewind).

## The lexer is a function

A lexer holds nothing. Where a parse is, and in which mode, is the input's to know, and it hands
both to each scan:

<!-- api-digest: Lexer @ next/lexer/mod.rs -->
```rust,ignore
fn scan(
    src: &'inp Self::Source,
    at: Self::Offset,
    state: &mut Self::State,
    out: &mut Aside<Self::Token, LexErrorOf<'inp, Self>>,
    scratch: &mut Self::Scratch,
) -> Scan<KindOf<'inp, Self>, Self::Offset>;
fn token(kind: KindOf<'inp, Self>, text: SliceOf<'inp, Self>) -> Self::Token;
```

The answer, a [`Scan`](crate::next::Scan), is small: a kind and two borders, or the end of the
source. What is more than that — a parsed value, the lexer's error — the scan leaves in the
[`Aside`](crate::next::Aside). A look compares kinds only, so a token is made (from its kind and
its text, or moved out of the aside) only when somebody takes it or asks to see it.

Nothing is built anew for a scan, and so nothing is forgotten by building it: a limit of the
lexer's own is an answer ([`Scan::Halt`](crate::next::Scan)), and the state from before it is kept,
so the same place stops again.

## The input is one value

[`Input`](crate::next::Input) owns everything that a parse changes: the place, the lexer's state,
the emitter, the budgets. It borrows nothing but the source, so a parse that is kept open is an
input that is kept. Every parser is handed `&mut Input`. Abbreviated:

```text
struct Input<'inp, C> {
    src,        // the source, borrowed
    head,       // the next item, if it was read: a kind, or the end, or "something stopped"
    start, end, // its borders; the next scan starts at `end`
    taken,      // the end of the last token taken
    fuel,       // scans until the rare things have to be looked at
    levels,     // how much deeper the parse may go
    state,      // the lexer's state behind the head
    before,     // where the head was read from, and the state there
    aside,      // the head's token or error, where a kind does not say all
    emitter,
    cold,       // the stop, the window, the budget, what is open
}
```

**The head.** The next item lies ready once it was looked at. A look compares its kind; a take
moves two offsets. There is no queue on this way.

**One test on the hot path.** Everything rare — a spent budget, a source that may go on, an open
checkpoint, items to give again, a lexer that stands still — is behind `fuel`. While it is not
zero, a read is a scan and nothing else. When it is zero the read takes the long way, which looks
at each of those in turn. So a parse that needs none of them pays for none.

**The window.** While a checkpoint is open, and when a parser looks further than the head
([`ahead`](crate::next::Input::ahead), [`kinds`](crate::next::Input::kinds)), the input keeps what
it lexes in a queue: the context's [`Memory`](crate::next::Memory). After a rollback the items
come from there, so nothing is lexed twice while the memory holds it. What it does not hold is
lexed again: a memory changes how often a place is read, never an answer. `()` holds nothing,
[`Ring<T, N>`](crate::next::Ring) holds `N` items in place, and the default with a heap holds up to
4,096.

**`before`.** The input keeps the state from in front of the head. So the state can be asked for and
changed right after a look (the head is given back and read again under the new state), a token
that was given away can be made again after a rollback, and a lexer that panics leaves the state
as it was.

## A failure has two shapes

A read answers [`PResult`](crate::next::PResult): `Ok(None)` is the end of the source and nothing
else. A stop — a budget, a depth, a lexer's limit, a source that may go on — is
`Err(Failure::Halt(..))`, and it stays: every read from then on gives it, so that no loop and no
look can take it for the text not being there. A lexer's error is told to the emitter when it
reaches the head; if the emitter goes on, the stream goes on behind it.

## A parser is a function over the input

There is one trait that every combinator implements, and it has one method to speak of:

<!-- api-digest: ParseInput @ next/parse/mod.rs -->
```rust,ignore
pub trait ParseInput<'inp, C: Context<'inp>> {
    type Output;
    fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Self::Output, C>;
}
```

A function of this shape is a parser. Composition is threading the same `&mut Input` through each
in turn: `then` runs one parser and then the next; `repeated` runs its inner parser until it
declines; a function written by hand calls `next` and `try_expect`. The output is a type of the
parser's own, so a parser cannot be ambiguous. Its sibling
[`TryParseInput`](crate::next::TryParseInput) is for parsers that may decline.

[`Context`](crate::next::Context) names the rest: the lexer, the error, the emitter, the language
and the memory. A dialect says them once, as a trait over `Context`, and every production has one
bound.

## Emission goes with the takes

The emitter is a part of the input. What a parser tells ([`emit`](crate::next::Input::emit)), what
the lexer refuses, and every token that is taken ([`Emitter::token`](crate::next::Emitter::token))
go to the same object, in the order in which they happen. A recorder of trees is such an emitter:
it writes down the tokens it is told, so every parser that takes tokens builds a tree without a
line of its own ([the event-stream chapter](super::arch_event_stream_cst)).

## Going back, at a glance

A rollback restores the place, the lexer's state and the emitter — what it was told since is taken
back. A speculative branch that told an error and backed out leaves no diagnostic, as it leaves no
movement. The one thing it does not undo by itself is a stop. How a place is kept and restored is
the [checkpoint chapter](super::arch_checkpoint_rewind); how an emitter marks and takes back its
own record is the [emitter chapter](super::arch_atomic_emitter).

## The engine, end to end

One parse shows the claims above: a look moves nothing, `next` takes, a combinator runs on the
same input, and a declined `attempt` gives the place back. The lexer here is written by hand, over
one-character tokens.

```rust
use tokora::{
  SimpleSpan, Token,
  error::{UnexpectedEot, UnexpectedToken},
  next::{
    Aside, Failure, FatalContext, Input, Lexer, PResult, ParseInput, Scan, combinator::expect,
    parse::parse,
  },
  utils::Expected,
};

#[derive(Debug, PartialEq)]
struct Error;
impl From<core::convert::Infallible> for Error {
  fn from(e: core::convert::Infallible) -> Self { match e {} }
}
impl<'a, T, K: Clone, S, G: ?Sized> From<UnexpectedToken<'a, T, K, S, G>> for Error {
  fn from(_: UnexpectedToken<'a, T, K, S, G>) -> Self { Error }
}
impl<O, G: ?Sized, K: Clone + 'static> From<UnexpectedEot<O, G, K>> for Error {
  fn from(_: UnexpectedEot<O, G, K>) -> Self { Error }
}

#[derive(Debug, Clone, PartialEq)]
enum Tok { Digit(u32), Plus }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Kind { Digit, Plus }
impl core::fmt::Display for Kind {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result { write!(f, "{self:?}") }
}
impl Token<'_> for Tok {
  type Kind = Kind;
  type Error = core::convert::Infallible;
  const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;
  fn kind(&self) -> Kind {
    match self { Tok::Digit(_) => Kind::Digit, Tok::Plus => Kind::Plus }
  }
  fn is_trivia(&self) -> bool { false }
}

/// A lexer is a type without a value.
struct CharLexer;

impl<'a> Lexer<'a> for CharLexer {
  type Offset = usize;
  type Source = str;
  type Token = Tok;
  type State = ();
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    src: &'a str,
    mut at: usize,
    _: &mut (),
    out: &mut Aside<Tok, core::convert::Infallible>,
    _: &mut (),
  ) -> Scan<Kind> {
    let bytes = src.as_bytes();
    while bytes.get(at) == Some(&b' ') { at += 1; }
    let Some(&c) = bytes.get(at) else { return Scan::End { at } };
    let kind = if c == b'+' {
      Kind::Plus
    } else {
      // A digit is more than its kind: the token itself is left aside.
      out.token(Tok::Digit(u32::from(c - b'0')));
      Kind::Digit
    };
    Scan::Token { kind, start: at, end: at + 1 }
  }

  // Only `+` leaves nothing aside.
  fn token(_: Kind, _: &'a str) -> Tok { Tok::Plus }
}

type Cx<'a> = FatalContext<'a, CharLexer, Error>;

fn engine_demo<'a>(inp: &mut Input<'a, Cx<'a>>) -> PResult<'a, Vec<(Kind, usize)>, Cx<'a>> {
  // Nothing has been lexed yet.
  assert_eq!(inp.offset(), 0);

  // A look lexes one item, and moves nothing.
  assert_eq!(inp.peek()?, Some(Kind::Digit));
  assert_eq!(inp.offset(), 0, "a look takes nothing");

  // `next` takes what was looked at, and nothing is lexed again.
  let first = inp.next()?.expect("a first token");
  assert_eq!(first.data, Tok::Digit(1));
  assert_eq!(first.span.end(), 1);
  assert_eq!(inp.offset(), 1);

  // A combinator runs on the same input.
  let plus = expect(|t: &Tok| if matches!(t, Tok::Plus) { Ok(()) }
                    else { Err(Expected::one(Kind::Plus)) })
    .parse_input(inp)?;
  assert_eq!(plus, Tok::Plus);

  // Take inside `attempt`, then decline: the input goes back.
  let before = inp.offset();
  let declined = inp.attempt(|inp| { let _ = inp.next(); None::<()> });
  assert!(declined.is_none());
  assert_eq!(inp.offset(), before);

  let mut rest = Vec::new();
  while let Some(tok) = inp.next()? {
    rest.push((if tok.data == Tok::Plus { Kind::Plus } else { Kind::Digit }, tok.span.end()));
  }
  Ok(rest)
}

let rest: Result<_, Failure<Error>> = parse::<Cx<'_>, _>(engine_demo, "1+2");
assert_eq!(rest, Ok(vec![(Kind::Digit, 3)])); // only the final `2` was left
```

## Where to go next

- **How the input is stored** — the `Source`/`Slice` seam that lets one engine read `&str`,
  `&[u8]` or a shared buffer without the grammar changing: the
  [source and slice chapter](super::arch_source_slice).
- **How a place is kept and restored** — the [checkpoint chapter](super::arch_checkpoint_rewind).
- **How the emitter marks and takes back its record** — the
  [emitter chapter](super::arch_atomic_emitter).
- **How taken tokens become a lossless tree** — the
  [event-stream chapter](super::arch_event_stream_cst).
