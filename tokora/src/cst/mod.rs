//! Lossless trees.
//!
//! A grammar that builds a tree says two things more than another one: where a node begins and ends.
//! The tokens go into the tree by themselves, in the order in which they are taken.
//!
//! | | |
//! |---|---|
//! | [`node`](super::combinator::node()), [`node_at`](super::combinator::node_at), [`node_opt`](super::combinator::node_opt) | a parser whose tokens become one node |
//! | [`Marker`] | a node by hand, whose kind or whose beginning is known only later |
//! | [`CstEmitter`](super::emitter::CstEmitter) | the bound of a grammar that says where nodes are |
//! | `parse_lossless` | runs such a grammar, and gives a `Cst` (with the feature `rowan`) |
//! | `Cst::finish` | makes the tree: its text is the source, byte for byte |
//!
//! Over an emitter that builds no tree the same grammar runs, and its nodes cost nothing.

use super::{context::Context, emitter::CstEmitter, input::Input, parse::ParseState};

/// The children and the tokens of a node, as the types of a dialect.
///
/// [`child`](cast::child) and [`children`](cast::children) ask of a type that it is a [`CastNode`], and
/// nothing more, so a tree that is only read needs no [`Syntax`](crate::syntax::Syntax). Tokens are found
/// by their kinds: [`token`](cast::token), [`token_any`](cast::token_any), [`tokens`](cast::tokens).
#[cfg(feature = "rowan_0_17")]
#[cfg_attr(docsrs, doc(cfg(feature = "rowan_0_17")))]
pub mod cast;
#[cfg(all(test, feature = "rowan_0_17"))]
pub(crate) mod counted_mark;
#[cfg(feature = "rowan_0_17")]
mod error;
pub(crate) mod event;
#[cfg(feature = "rowan_0_17")]
pub(crate) mod finish;
#[cfg(feature = "rowan_0_17")]
mod handle;
pub mod kinds;
#[cfg(feature = "rowan_0_17")]
mod log;
mod profile;
#[cfg(all(feature = "rowan_0_17", any(test, feature = "fuzz")))]
pub(super) mod programs;
#[cfg(feature = "rowan_0_17")]
mod sink;
#[cfg(feature = "rowan_0_17")]
mod text;
#[cfg(feature = "rowan_0_17")]
mod tree;

#[cfg(feature = "rowan_0_17")]
#[cfg_attr(docsrs, doc(cfg(feature = "rowan_0_17")))]
pub use error::*;
pub use event::{EventMark, TOMBSTONE};
#[cfg(feature = "rowan_0_17")]
#[cfg_attr(docsrs, doc(cfg(feature = "rowan_0_17")))]
pub use finish::FinishError;
#[cfg(feature = "rowan_0_17")]
#[cfg_attr(docsrs, doc(cfg(feature = "rowan_0_17")))]
pub use handle::{Cst, LosslessContext, parse_lossless, parse_lossless_in};
pub use profile::{CstProfile, KindValidator};
#[cfg(feature = "rowan_0_17")]
#[cfg_attr(docsrs, doc(cfg(feature = "rowan_0_17")))]
pub use sink::{Sink, SinkMark, TriviaPolicy};
#[cfg(feature = "rowan_0_17")]
#[cfg_attr(docsrs, doc(cfg(feature = "rowan_0_17")))]
pub use text::CstText;
#[cfg(feature = "rowan_0_17")]
#[cfg_attr(docsrs, doc(cfg(feature = "rowan_0_17")))]
pub use tree::{
  CastNode, Element, MAX_TREE_DEPTH, MIN_SUPPORTED_STACK, Node, NodeChildren, SyntaxTreeBuilder,
  Token, TreeCheckpoint,
};

/// A place where a node may begin. Whether one does, and of which kind, is said later, with
/// [`complete`](Self::complete).
///
/// If a parser goes back behind the place, the marker is dead, and to complete it is a panic.
#[derive(Debug)]
#[must_use = "a marker is completed, or it leaves nothing"]
pub struct Marker {
  mark: EventMark,
}

/// Whatever is told where a node begins and ends: an [`Input`], or the [`ParseState`] of a callback.
pub trait Nodes {
  /// A node may begin here.
  fn mark(&mut self) -> EventMark;

  /// All that came since `mark` is a node of `kind`.
  fn wrap(&mut self, mark: EventMark, kind: u16);
}

impl<'inp, C> Nodes for Input<'inp, C>
where
  C: Context<'inp>,
  C::Emitter: CstEmitter<'inp, C::Lexer, C::Error>,
{
  #[inline(always)]
  fn mark(&mut self) -> EventMark {
    self.cst_mark()
  }

  #[inline(always)]
  fn wrap(&mut self, mark: EventMark, kind: u16) {
    self.cst_start_at(mark, kind);
    self.cst_finish(kind);
  }
}

impl<'inp, C> Nodes for ParseState<'_, 'inp, C>
where
  C: Context<'inp>,
  C::Emitter: CstEmitter<'inp, C::Lexer, C::Error>,
{
  #[inline(always)]
  fn mark(&mut self) -> EventMark {
    self.cst_mark()
  }

  #[inline(always)]
  fn wrap(&mut self, mark: EventMark, kind: u16) {
    self.cst_start_at(mark, kind);
    self.cst_finish(kind);
  }
}

impl Marker {
  /// A node may begin here.
  #[inline(always)]
  pub fn begin<N: Nodes>(nodes: &mut N) -> Self {
    Self::new(nodes.mark())
  }

  /// A node may begin at `mark`.
  #[inline(always)]
  pub const fn new(mark: EventMark) -> Self {
    Self { mark }
  }

  /// The place.
  #[inline(always)]
  pub const fn mark(&self) -> EventMark {
    self.mark
  }

  /// All that was taken since then is a node of `kind`.
  #[inline(always)]
  pub fn complete<N: Nodes>(self, nodes: &mut N, kind: u16) -> CompletedMarker {
    nodes.wrap(self.mark, kind);
    CompletedMarker { mark: self.mark }
  }

  /// There is no node here.
  #[inline(always)]
  pub fn abandon(self) {}
}

/// A node that was completed.
#[derive(Debug)]
pub struct CompletedMarker {
  mark: EventMark,
}

impl CompletedMarker {
  /// The place where it begins.
  #[inline(always)]
  pub const fn mark(&self) -> EventMark {
    self.mark
  }

  /// Another node may begin where this one does, and hold it: `a + b` is known to be a sum only
  /// after `a` was a node.
  #[inline(always)]
  pub const fn precede(&self) -> Marker {
    Marker { mark: self.mark }
  }
}

/// # Nodes of a tree
///
/// By hand: [`node`](super::combinator::node()) and [`Marker`] settle them on every way out.
impl<'inp, C> Input<'inp, C>
where
  C: Context<'inp>,
  C::Emitter: CstEmitter<'inp, C::Lexer, C::Error>,
{
  /// A node of `kind` begins. It ends with [`cst_finish`](Self::cst_finish), or was none, with
  /// [`cst_demote`](Self::cst_demote).
  #[inline(always)]
  pub fn cst_start(&mut self, kind: u16) -> EventMark {
    self.emitter_mut().cst_start(kind)
  }

  /// The innermost node ends. `kind` is the one that it began with.
  #[inline(always)]
  pub fn cst_finish(&mut self, kind: u16) {
    self.emitter_mut().cst_finish(kind);
  }

  /// The node that began at `mark` was none: what it held is its parent's.
  #[inline(always)]
  pub fn cst_demote(&mut self, mark: EventMark, kind: u16) {
    self.emitter_mut().cst_demote(mark, kind);
  }

  /// A node may begin here.
  #[inline(always)]
  pub fn cst_mark(&mut self) -> EventMark {
    self.emitter_mut().cst_mark()
  }

  /// A node of `kind` began at `mark`, around all that came since. It ends with
  /// [`cst_finish`](Self::cst_finish).
  #[inline(always)]
  pub fn cst_start_at(&mut self, mark: EventMark, kind: u16) {
    self.emitter_mut().cst_start_at(mark, kind);
  }
}

#[cfg(all(test, feature = "rowan_0_17"))]
mod tests;
