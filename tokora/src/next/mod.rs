//! The input layer of the next release, beside the one that it replaces.
//!
//! Hidden: nothing here belongs to the crate's public interface yet.
//!
//! | module | what it holds |
//! |---|---|
//! | [`lexer`] | a lexer as a function of source, offset and state |
//! | [`failure`] | why a parser gave no output: an error of the grammar, or a stop |
//! | [`problem`] | what tokora itself can find wrong with a text, one type for each |
//! | [`emitter`] | where errors go, and whether a parse goes on after one |
//! | [`context`] | all of that under one name |
//! | [`alloc`] | where the parse takes its memory from |
//! | [`memory`] | where lexed items stay while something may ask for them again |
//! | [`input`] | the next token, looks and takes, going back, looking further |
//! | [`parse`] | what a parser is, and how to run one |
//! | [`punct`] | punctuation marks and pairs of them, as types |
//! | [`keyword`] | reserved words, as types |
//! | [`combinator`] | parsers made of others |
//! | [`cst`] | a tree that holds the source byte for byte |
//! | [`trace`] | what a parse does, line by line |
//! | `fuzz` | the input under random programs, against an oracle (with the feature) |
//! | `conformance` | kits that check a lexer, an emitter or a memory of one's own (with the feature) |

#[macro_use]
pub mod trace;

pub mod alloc;
pub mod combinator;
#[cfg(feature = "conformance")]
#[cfg_attr(docsrs, doc(cfg(feature = "conformance")))]
pub mod conformance;
pub mod context;
pub mod cst;
pub mod emitter;
pub mod failure;
#[cfg(feature = "fuzz")]
#[cfg_attr(docsrs, doc(cfg(feature = "fuzz")))]
pub mod fuzz;
#[cfg(all(test, feature = "std", not(feature = "fuzz")))]
mod fuzz;
pub mod input;
pub mod keyword;
pub mod lexer;
pub mod memory;
pub mod parse;
#[cfg(feature = "pratt")]
#[cfg_attr(docsrs, doc(cfg(feature = "pratt")))]
pub mod pratt;
pub mod problem;
pub mod punct;

pub use context::{Context, FatalContext, ParserContext};
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
pub use emitter::Verbose;
pub use emitter::{Answer, CstEmitter, Emitter, Ending, Fatal, Silent};
pub use failure::{Failure, FailureOf, Halt, PResult};
pub use input::{Ahead, Input, Limits, Parts, Transaction};
pub use lexer::{Aside, KindOf, LexErrorOf, Lexer, OffsetOf, Scan, SliceOf, Tokens};
pub use memory::{DefaultMemory, Memory, Ring, Slot};
pub use parse::{ParseAttempt, ParseInput, ParseState, Parser, TryParseInput};
pub use problem::{BuiltIn, Problem, ProblemKind, ProblemView};

#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
pub use alloc::try_box_in;
#[cfg(any(feature = "std", feature = "alloc"))]
pub use memory::Heap;

#[cfg(feature = "unstable-raw")]
#[cfg_attr(docsrs, doc(cfg(feature = "unstable-raw")))]
pub use input::Checkpoint;
