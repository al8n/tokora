#![doc = include_str!("../README.md")]
#![cfg_attr(not(feature = "std"), no_std)]
#![cfg_attr(docsrs, feature(doc_cfg))]
#![cfg_attr(docsrs, allow(unused_attributes))]
#![allow(clippy::double_parens, clippy::type_complexity)]
#![deny(missing_docs, warnings)]
// Without `unstable-raw` the raw checkpoints are not public, and the documentation of what they are part
// of links to them all the same. The links are live under the feature, and on docs.rs.
#![cfg_attr(not(feature = "unstable-raw"), allow(rustdoc::private_intra_doc_links))]

#[cfg(all(not(feature = "std"), feature = "alloc"))]
extern crate alloc as std;

#[cfg(feature = "std")]
extern crate std;

// The macro `trace!` of this module is in scope for all that come behind it.
#[cfg(feature = "trace")]
#[cfg_attr(docsrs, doc(cfg(feature = "trace")))]
#[macro_use]
pub mod trace;
#[cfg(not(feature = "trace"))]
#[macro_use]
mod trace;

// `tokora::logos` resolves to the one supported logos version, 0.16, so a derive written
// against this alias compiles under it. The plain `logos` feature enables `logos_0_16`, so
// `--features logos` keeps meaning exactly what it always meant.
//
// Same re-export as the adapter's in `lexer/logos/mod.rs`; keep the two in step, since a derive
// resolving to a different logos than the `LogosLexer` it is driven through will not compile.
#[cfg(feature = "logos_0_16")]
#[cfg_attr(docsrs, doc(cfg(feature = "logos_0_16")))]
pub use logos_0_16 as logos;

// The versioned name of the same crate: a versioned integration counts with its unversioned alias
// as one canonical path, and a consumer pinned to logos 0.16 keeps writing
// `#[logos(crate = tokora::logos_0_16)]` after a newer integration lands and the unversioned
// `tokora::logos` moves on to it.
#[cfg(feature = "logos_0_16")]
#[cfg_attr(docsrs, doc(cfg(feature = "logos_0_16")))]
pub use logos_0_16;

// `tokora::rowan` resolves to the one supported rowan version, 0.17, so a `rowan::Language`
// implementation written through it names the same rowan the `cst` types are built over. The plain
// `rowan` feature enables `rowan_0_17`, and the unversioned name follows the newest supported line
// when a second one lands. A crate-root `extern crate` also puts `rowan` in the extern prelude, so
// the `rowan::…` paths inside this crate resolve to the same version.
#[cfg(feature = "rowan_0_17")]
#[cfg_attr(docsrs, doc(cfg(feature = "rowan_0_17")))]
pub extern crate rowan_0_17 as rowan;

// The versioned name of the same crate, pinned: a consumer on rowan 0.17 keeps writing
// `tokora::rowan_0_17` after a newer integration lands and the unversioned `tokora::rowan` moves
// on to it.
#[cfg(feature = "rowan_0_17")]
#[cfg_attr(docsrs, doc(cfg(feature = "rowan_0_17")))]
pub use rowan_0_17;

// The crate root is an explicit list, by one criterion: a name that a grammar has to have in scope, the
// traits whose methods it calls, the types that its signatures spell, and what runs it. Each stands in
// the module of its concept, too, and nothing else is exported here.
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
pub use alloc::try_box_in;
pub use context::{Context, FatalContext, ParserContext};
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
pub use emitter::Verbose;
pub use emitter::{Answer, CstEmitter, Emitter, Ending, Fatal, Silent};
pub use failure::{Failure, FailureOf, Halt, PResult};
#[cfg(feature = "unstable-raw")]
#[cfg_attr(docsrs, doc(cfg(feature = "unstable-raw")))]
pub use input::Checkpoint;
pub use input::{Ahead, Input, Limits, Parts, Transaction};
pub use lexer::{
  Aside, KindOf, LexErrorOf, Lexer, OffsetOf, ReadFrontier, Scan, ScanLookahead, SliceOf, Tokens,
};
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
pub use memory::Heap;
pub use memory::{DefaultMemory, Memory, Ring, Slot};
pub use parse::{
  Action, ParseAttempt, ParseInput, ParseState, Parser, TryParseInput, parse, parse_with,
};
pub use problem::{BuiltIn, Problem, ProblemKind, ProblemView};
pub use slice::Slice;
pub use source::Source;
pub use span::{SimpleSpan, Span};
pub use token::Token;

// Each module is documented in one place, its own header or here: rustdoc resolves the links of a module
// that is documented from both sides differently on each toolchain.

// ── a parse ──

pub mod alloc;
pub mod combinator;
pub mod context;
pub mod cst;
pub mod emitter;
pub mod failure;
pub mod input;
pub mod keyword;
pub mod lexer;
pub mod memory;
pub mod parse;
#[cfg(feature = "pratt")]
#[cfg_attr(docsrs, doc(cfg(feature = "pratt")))]
pub mod pratt;
pub mod problem;
pub mod repetition;

// ── what it is made of ──

pub mod types;

pub mod syntax;

/// Utility types and helpers for lexing and parsing.
///
/// Contains common utilities including:
/// - Generic array deque and type-level numbers (re-exported from `hybrid-arraydeque`)
/// - Delimited and escaped sequence helpers
/// - Display traits for human-readable, SDL, and syntax tree output
/// - Positioned character iterators
/// - Message and knowledge types for error reporting
pub mod utils;

/// Container traits for accumulating parsed results.
///
/// Defines the [`Container`](container::Container) trait for types that can accumulate
/// parsing results. Implemented for `Vec` and `VecDeque` (with `alloc`), the fixed-capacity
/// `ArrayDeque`, and `Option`, which holds one; the `smallvec` (with `alloc` or `std`),
/// `heapless` and `tinyvec` features add their vectors. Parsers collect multiple elements into
/// any of them.
///
/// [`Stack`](container::Stack) is a `Container` that also gives back the item pushed last. The
/// types above are stacks too, but for `Option` and tinyvec's vectors.
pub mod container;

/// Comprehensive error types for lexer and parser diagnostics.
///
/// Contains detailed error types organized by category:
/// - **Token errors**: Unexpected tokens, missing/extra separators
/// - **Lexer errors**: Unknown lexemes, malformed literals, invalid escape sequences
/// - **Syntax errors**: Incomplete syntax, too few/many elements, container overflow
/// - **Delimiter errors**: Unclosed/unopened/undelimited constructs
///
/// All errors carry span information for precise diagnostic reporting.
pub mod error;

pub mod diagnostic;

/// Macro for defining punctuator types.
///
/// Provides the [`punctuator!`] macro for generating zero-sized punctuator types with
/// span tracking. Punctuators are generic over span and source types, enabling both
/// phantom (zero-size) and concrete instances for use in ASTs.
pub mod punct;

/// Delimiter types and utilities.
///
/// Defines common delimiter types (brackets, braces, parentheses) and utilities
/// for working with delimited constructs in parsing.
pub mod delimiter;

/// Source text abstraction for lexers.
///
/// Defines the [`Source`] trait for accessing source text during lexing.
/// Supports both string (`&str`) and byte (`&[u8]`) sources with proper boundary
/// checking. Handles UTF-8 character boundaries for string sources and byte boundaries
/// for binary sources.
pub mod source;

/// Places in a source: the [`Span`] trait, and [`SimpleSpan`].
///
/// A span runs from one offset to another. What a parser took has one from the start of the first token
/// that it took to the end of the last: see [`ParseInput::spanned`]. With the blanks around it, it is
/// [`ParseInput::spanned_padded`].
pub mod span;

/// Slice abstractions for different string types.
///
/// Defines the [`Slice`] trait for working with string slices in a
/// generic way. `str` and `[u8]` implement it in every build, and so does a shared
/// reference to any implementor, so `&str` and `&[u8]` need no feature. Feature flags
/// add more:
/// - `bytes`: `bytes::Bytes`
/// - `bstr`: `bstr::BStr` (byte strings)
/// - `hipstr`: `hipstr::HipStr` and `hipstr::HipByt` (inline/heap strings)
/// - `packvec`: packvec's byte and UTF-8 vectors, for every inline budget and allocator
pub mod slice;

/// State management for lexers.
///
/// Provides state tracking types for lexers:
/// - [`State`](state::State): Base trait for lexer state
/// - [`RecursionLimiter`](state::RecursionLimiter) / [`RecursionTracker`](state::RecursionTracker):
///   Prevent infinite recursion
/// - [`TokenLimiter`](state::TokenLimiter) / [`TokenTracker`](state::TokenTracker): Track token
///   occurrences
/// - [`Limiter`](state::Limiter) / [`Tracker`](state::Tracker): Combined recursion and token
///   tracking
pub mod state;

/// Token trait and related types.
///
/// Defines the [`Token`] trait that bridges lexical analysis (Logos) and
/// structured token representation for parsing. Separates raw lexer output from the
/// token type used in parsing, allowing custom data and behavior beyond what Logos
/// provides.
pub mod token;

// ── what checks and shows it ──

#[cfg(feature = "conformance")]
#[cfg_attr(docsrs, doc(cfg(feature = "conformance")))]
pub mod conformance;

#[cfg(feature = "fuzz")]
#[cfg_attr(docsrs, doc(cfg(feature = "fuzz")))]
pub mod fuzz;
#[cfg(all(test, feature = "std", not(feature = "fuzz")))]
mod fuzz;

#[cfg(all(feature = "std", feature = "logos_0_16", feature = "pratt"))]
#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "std", feature = "logos_0_16", feature = "pratt")))
)]
pub mod guide;

/// API_DIGEST_CENSUS — the guide's re-declarations of public items, read against the items.
///
/// It walks `src/` with `std::fs` and needs no other feature, so it runs in every build that has `std`,
/// and not only where the guide is.
#[cfg(all(test, feature = "std"))]
mod api_digest_census;
mod check;
mod integration;
mod located;
#[cfg(feature = "pratt")]
mod native_stack;

mod require;

#[doc(hidden)]
pub mod __private {
  pub use super::{check::Check, error, lexer::*, require::Require, span, syntax, token, utils};

  // Same re-export as the crate-level `tokora::logos` alias above; the macro expansions that
  // name `$crate::__private::logos` must resolve to the same version a user derive does.
  #[cfg(feature = "logos_0_16")]
  pub use ::logos_0_16 as logos;
  pub use paste;

  #[cfg(any(feature = "std", feature = "alloc"))]
  pub use std::{boxed::Box, string::String, vec::Vec};
}
