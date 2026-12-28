//! What a parse does, line by line: see [`traced`](crate::combinator::traced).
//!
//! [`traced`](crate::combinator::traced) names a parser. Each run of it reports where it begins, what the input did meanwhile,
//! and how it ended:
//!
//! ```text
//! > sum  @0 "1 + 2"
//!   > term  @0 "1 + 2"
//!     · next Num 0..1
//!     · take Num 0..1
//!   < term  ok  0..1
//!   · next Plus 2..3
//! ..
//! < sum  ok  0..5
//! ```
//!
//! | line | what happened |
//! |---|---|
//! | `next` | the next token was read. A parser that declines has seen this one |
//! | `look` | a look went further than the next token |
//! | `take` | the next token was taken |
//! | `begin`, `keep`, `back to` | a place was marked, and settled |
//! | `problem`, `error`, `warning`, `skipped` | the emitter was told something |
//! | `stop` | the parse was stopped |
//! | `label` | a [named part](super::combinator::labelled()) of the text begins |
//!
//! # Where the lines go
//!
//! By default each line is written to stderr (when the `std` feature is enabled; without `std`,
//! nothing is written). Parsing through [`Parser`](crate::Parser),
//! [`parse_in`](crate::parse::parse_in), or a [`PartialSession`](crate::input::PartialSession)
//! uses that default: stderr with `std`, or nothing without it.
//!
//! To receive the lines yourself — in a test, a language server, or a `no_std` build — implement
//! [`Tracer`] and attach it to an [`Input`](crate::Input) with
//! [`Input::with_tracer`](crate::Input::with_tracer):
//!
//! ```
//! # #[cfg(all(feature = "trace", feature = "std"))]
//! # {
//! # use std::sync::Mutex;
//! # use tokora::{
//! #   Aside, Fatal, FatalContext, Input, Lexer, PResult, ParseInput, Scan, ScanLookahead,
//! #   SimpleSpan, Token, combinator::traced,
//! #   trace::{TraceEvent, Tracer},
//! # };
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq)]
//! # struct Tok(char);
//! # impl Token<'_> for Tok {
//! #   type Kind = char;
//! #   type Error = ();
//! #   const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;
//! #   fn kind(&self) -> char { self.0 }
//! #   fn is_trivia(&self) -> bool { false }
//! # }
//! # struct Lex;
//! # impl<'inp> Lexer<'inp> for Lex {
//! #   type Offset = usize;
//! #   type Source = str;
//! #   type Token = Tok;
//! #   type State = ();
//! #   type Scratch = ();
//! #   type Span = SimpleSpan;
//! #   fn scan(src: &'inp str, at: usize, (): &mut (), _: &mut Aside<Tok, ()>, (): &mut ()) -> Scan<char> {
//! #     match src[at..].chars().next() {
//! #       Some(c) => Scan::Token { kind: c, start: at, end: at + c.len_utf8() },
//! #       None => Scan::End { at },
//! #     }
//! #   }
//! #   fn token(kind: char, _: &'inp str) -> Tok { Tok(kind) }
//! # }
//! # type Cx<'a> = FatalContext<'a, Lex, ()>;
//! # fn digit<'a>(inp: &mut Input<'a, Cx<'a>>) -> PResult<'a, Option<char>, Cx<'a>> {
//! #   Ok(inp.try_expect(|t| t.data.0.is_ascii_digit())?.map(|t| t.data.0))
//! # }
//! struct Collect(Mutex<Vec<String>>);
//!
//! impl Tracer for Collect {
//!   fn trace(&self, event: &TraceEvent<'_>) {
//!     self.0.lock().unwrap().push(event.to_string());
//!   }
//! }
//!
//! let sink = Collect(Mutex::new(Vec::new()));
//! let mut input = Input::<Cx<'_>>::new("1", Fatal).with_tracer(&sink);
//! let out = traced("digit", digit).parse_input(&mut input);
//! assert_eq!(out, Ok(Some('1')));
//! assert_eq!(
//!   *sink.0.lock().unwrap(),
//!   [
//!     "> digit  @0 \"1\"",
//!     "  · next '1' 0..1",
//!     "  · take '1' 0..1",
//!     "< digit  ok  0..1",
//!   ],
//! );
//! # }
//! ```
//!
//! The lines are no part of what an emitter holds, so a branch that is taken back leaves them.
//! Without the feature nothing of this is in the program: `traced(name, parser)` is `parser`.

/// Something happened at the input's place. Without the feature it is nothing at all.
#[cfg(feature = "trace")]
macro_rules! trace {
  ($input:expr, $($what:tt)+) => {
    $input.trace(format_args!($($what)+))
  };
}

#[cfg(not(feature = "trace"))]
macro_rules! trace {
  ($($what:tt)+) => {};
}

pub(crate) mod line;

#[cfg(feature = "trace")]
mod on;

#[cfg(feature = "trace")]
pub use on::{TraceEvent, TraceKind, Tracer};

#[cfg(all(test, feature = "trace"))]
mod tests;
