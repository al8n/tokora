# Checkpoint, rewind, and what a place is

The [engine chapter](super::arch_parsing_engine) closed on a claim: a rollback restores the place,
the lexer's state and the emitter together. This chapter makes it precise. It keeps the part's
register: less *how to call it*, more *why it is shaped this way*.

[Chapter 6](super::ch06_backtracking) walked the whole public vocabulary —
[`attempt`](crate::next::Input::attempt) / `try_attempt`, the
[`Transaction`](crate::next::Transaction) guard, savepoints, session points. All of it is one
mechanism: keep a place, and maybe come back to it.

## What a checkpoint is

A [`Checkpoint`](crate::next::Checkpoint) is a value: what the input needs to stand again where it
stood. Abbreviated:

```text
struct Checkpoint<'inp, C> {
    head, start, end, taken,   // the next item, if it was read, and the borders
    state, before,             // the lexer's state behind the head, and in front of it
    halt,                      // a stop that had already happened
    number, branch,            // which item comes next, on which course of states
    open,                      // what was open with this one
    mark,                      // the emitter's own mark
}
```

It borrows nothing but the source's lifetime, and saving costs a clone of the lexer's state and a
few copies. It never touches the source: the source does not change, so a place in it needs no
journal to come back to.

## Going back

[`restore`](crate::next::Input::restore) puts the place back from the value, and then hands the
emitter its own mark ([`Emitter::rewind`](crate::next::Emitter::rewind)), which takes back what it
was told since. The order matters where a caller's code can fail: the input's place is installed
first, so when a `rewind`, or the `Drop` of something that falls out, panics, the input stands at
the place where the operation began, or where it was going, and nothing is left half done.

A checkpoint in any order, or dropped without a word, is harmless for the input: a place is a
place. What a record of the parse makes of a mark that is no longer good is the emitter's to say.

### What comes back, and what does not

| | on a rollback |
|---|---|
| the place in the source, the lexer's state | restored |
| what the emitter was told | taken back, by its mark |
| items that were lexed | kept in the window, and given again from there |
| the budget of items that is spent | **not** given back |
| the depth of descent | not a matter of a place: [`descend`](crate::next::Input::descend) puts it back on the way out |
| that the source is whole ([`seal`](crate::next::Input::seal)) | not undone: a stream does not un-end |
| a stop | **kept**, however the parse goes back; [`lift_stop`](crate::next::Input::lift_stop) takes it back |

**The budget** counts items. A rollback does not give it back, for that would make a loop of attempts
free. But an item is paid for once: it is given again from the window, also when the budget is spent.
Read anew, and charged again, is what a small window did not keep, and what was read in another state
of the lexer.

**A stop** is no part of a place. A speculative closure that meets a spent budget, and makes nothing
of it, has not learned that the text is not there. So whoever goes back keeps the stop, and the next
read gives it. A parser that knows what it met, and goes on all the same, says so with
[`lift_stop`](crate::next::Input::lift_stop) before it goes back. One stop does go with its branch:
the emitter's own, since what was told there goes, too.

**The items** are kept by number. A new lexer state set by
[`set_state`](crate::next::Input::set_state) starts another course: a checkpoint of another course
drops what was kept and lexes again from its place. A token that was given away, and is wanted
again after a rollback, is scanned again from the place in front of it; all others are replayed.

## The guards are the surface

Beneath the guards sit [`save`](crate::next::Input::save),
[`restore`](crate::next::Input::restore) and [`commit`](crate::next::Input::commit). The guards are
the way to use them: each settles its own checkpoint exactly once.

- [`Transaction`](crate::next::Transaction), from [`begin`](crate::next::Input::begin). Parse
  *through* it, then [`commit`](crate::next::Transaction::commit) or
  [`rollback`](crate::next::Transaction::rollback). Say nothing and the drop decides; the default
  is to go back, so every early exit — a `break`, a `?`, a return — goes back on the way out.
  [`begin_with::<Commit>`](crate::next::Input::begin_with) flips the
  [policy](crate::next::input::DropPolicy) for loops whose common path is success — except when a
  panic drops the guard, which goes back whatever the policy says (with `std`), since what the
  branch did was not finished. A guard that is nested borrows its parent, so deciding the parent
  while the child is open does not compile.
- [`StackedTransaction`](crate::next::input::StackedTransaction), from
  [`begin_stacked`](crate::next::Input::begin_stacked), for several places to fall back to.
  [`rollback_to`](crate::next::input::StackedTransaction::rollback_to) an older savepoint destroys
  every younger one and keeps the target;
  [`release`](crate::next::input::StackedTransaction::release) forgets savepoints and keeps the
  progress.
- [Session points](crate::next::Input::begin_point), for a driver whose steps are separate calls:
  the input keeps the checkpoint, and the caller holds a name. Points settle newest first. Going
  back to a point is refused while a guard that was begun after it is not over.

`attempt` and `try_attempt` are the same thing as a closure.

## A recorder of trees goes back too

A [`Sink`](crate::next::cst::Sink) keeps a record of its own besides what its inner emitter keeps,
and its mark holds both: the length of its events and the inner emitter's mark. On `rewind` it cuts
its events to that length, undoes the links that were written into older events, and hands the inner
emitter its mark, so the two go back to one moment. A commit-heavy loop leaves nothing behind.

A mark is good as long as the record still holds what it names. The guards cannot hand in another
one; a raw `restore` of an older checkpoint and then of a younger one can, and the sink **panics**
then, in every build, before it writes anything. When a panic is already on its way it does not add
one: it remembers that its record is wrong, and no tree is made of it
(`FinishError::UnpairedSettle`).

## The rewind, end to end

A speculative branch takes a token **and** tells a diagnostic, then declines — and both go back
together. The emitter is [`Verbose`](crate::next::Verbose), so that the diagnostic that was
taken back can be counted; the lexer is the one-character lexer of the
[engine chapter](super::arch_parsing_engine).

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
use tokora::next::{Input, PResult, ParserContext, Verbose};

type Cx<'a> = ParserContext<'a, CharLexer, Error, Verbose<Error>>;

fn rewind_demo<'a>(inp: &mut Input<'a, Cx<'a>>) -> PResult<'a, Vec<Kind>, Cx<'a>> {
  let start = inp.offset();

  let declined = inp.attempt(|inp| {
    let token = inp.next().ok().flatten()?; // take: the place moves forward
    // Tell a diagnostic. `Verbose` records it, and the branch is about to decline.
    let _ = inp.emit(token.span, Error);
    None::<()> // decline: the whole branch goes back
  });
  assert!(declined.is_none());
  assert_eq!(inp.offset(), start, "the place is where it was");

  // The real parse sees every token that the branch had taken.
  let mut kinds = Vec::new();
  while let Some(kind) = inp.peek()? {
    kinds.push(kind);
    inp.next()?;
  }
  Ok(kinds)
}

let mut inp = Input::<Cx<'_>>::new("1+2", Verbose::new());
let kinds = rewind_demo(&mut inp).expect("Verbose records, and ends nothing");

// The place went back: the real parse saw all three tokens.
assert_eq!(kinds, vec![Kind::Digit, Kind::Plus, Kind::Digit]);
// The diagnostic went back with it.
assert_eq!(inp.emitter().errors().count(), 0);
```

## Where to go next

- **How the emitter marks and takes back its own record** — the
  [emitter chapter](super::arch_atomic_emitter).
- **How taken tokens become a lossless tree** — the
  [event-stream chapter](super::arch_event_stream_cst).
- **How the input is stored** — the [source and slice chapter](super::arch_source_slice).
