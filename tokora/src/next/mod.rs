//! The input layer of 0.14, beside the one it replaces.
//!
//! Hidden, and never released under this name: the step that deletes the old layer moves these
//! files to its place.

pub mod context;
pub mod emitter;
pub mod fail;
pub mod input;
pub mod lexer;
#[cfg(feature = "logos_0_16")]
pub mod logos;
pub mod many;
pub mod memory;
pub mod parse;

pub use context::{Context, FatalContext, ParserContext};
pub use emitter::{Emitter, Problem};
pub use fail::{Fail, Halt, PResult};
pub use input::{Ahead, Checkpoint, Input, Limits, Transaction};
pub use lexer::{Aside, KindOf, LexErrorOf, Lexer, Scan, SliceOf, Tokens};
pub use memory::{DefaultMemory, Memory, Ring, Slot};
pub use parse::{ParseInput, TryParseInput, parse, parse_with};

#[cfg(any(feature = "std", feature = "alloc"))]
pub use memory::Heap;

#[cfg(test)]
#[cfg(any(feature = "std", feature = "alloc"))]
mod tests;
