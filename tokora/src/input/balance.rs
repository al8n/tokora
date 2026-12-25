//! How a kind nests, and what a balanced skip has passed over.

use derive_more::IsVariant;

use crate::span::SimpleSpan;

/// How a token kind participates in delimiter nesting: it opens a pair, closes a pair, or is
/// neutral.
///
/// This is the classification [`DelimClass`] produces and
/// [`sync_balanced`](crate::InputRef::sync_balanced) consumes for its depth counting. `P` is the
/// caller's pair identity type (`'('`-vs-`'['` style), compared with `PartialEq` where a
/// consumer needs to pair an opener with its closer; the balanced scan itself counts depth
/// without enforcing pair correspondence (see the contract on
/// [`sync_balanced`](crate::InputRef::sync_balanced)). Downstream dialects supply the pair tables
/// from their own token kinds; tokora ships only the vocabulary.
///
/// ```
/// use tokora::input::Balance;
///
/// let open = Balance::Open('(');
/// let close = Balance::Close('(');
/// assert!(open.is_open() && close.is_close());
/// assert_eq!(open.pair(), close.pair());
/// assert_eq!(Balance::<char>::Neutral.pair(), None);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, IsVariant)]
pub enum Balance<P> {
  /// The kind opens a `P` pair (`(`, `[`, `{`, …): nesting depth increases past it.
  Open(P),
  /// The kind closes a `P` pair (`)`, `]`, `}`, …): nesting depth decreases past it
  /// (saturating at zero — a stray closer never drives the depth negative).
  Close(P),
  /// The kind takes no part in nesting.
  Neutral,
}

impl<P> Balance<P> {
  /// Returns the pair identity this kind opens or closes, or `None` for a neutral kind.
  #[inline(always)]
  pub const fn pair(&self) -> Option<&P> {
    match self {
      Self::Open(p) | Self::Close(p) => Some(p),
      Self::Neutral => None,
    }
  }
}

/// Classifies token kinds as delimiters for balanced synchronization: the caller-supplied side
/// of [`sync_balanced`](crate::InputRef::sync_balanced)'s nesting awareness.
///
/// Implemented automatically for closures of shape `FnMut(&Kind) -> Balance<P>`, so a match
/// over the dialect's kind enum is a classifier:
///
/// ```
/// use tokora::input::{Balance, DelimClass};
///
/// #[derive(Clone, Copy)]
/// enum Kind {
///   LParen,
///   RParen,
///   Ident,
/// }
///
/// let mut classify = |kind: &Kind| match kind {
///   Kind::LParen => Balance::Open('('),
///   Kind::RParen => Balance::Close('('),
///   Kind::Ident => Balance::Neutral,
/// };
/// assert!(DelimClass::classify(&mut classify, &Kind::LParen).is_open());
/// assert!(DelimClass::classify(&mut classify, &Kind::Ident).is_neutral());
/// ```
pub trait DelimClass<Kind> {
  /// The pair identity type carried by [`Balance::Open`]/[`Balance::Close`].
  type Pair;

  /// Classifies `kind` as opening a pair, closing a pair, or neutral.
  fn classify(&mut self, kind: &Kind) -> Balance<Self::Pair>;
}

impl<F, Kind, P> DelimClass<Kind> for F
where
  F: FnMut(&Kind) -> Balance<P>,
{
  type Pair = P;

  #[inline(always)]
  fn classify(&mut self, kind: &Kind) -> Balance<P> {
    (self)(kind)
  }
}

/// The region a successful [`sync_balanced`](crate::InputRef::sync_balanced) skipped: its source
/// span and how many tokens it dropped.
///
/// This is tokora's entire output for a balanced skip — consumers decide what it means (an
/// error node's extent, a "skipped N tokens" note, nothing). The same two facts reach the
/// emitter once per hole through
/// [`Emitter::emit_skipped_region`](crate::Emitter::emit_skipped_region).
///
/// A zero-skip hole (`skipped == 0`, a zero-width span at the resume position) records that
/// the sync point was already at hand; no skipped-region diagnostic is emitted for it.
///
/// ```
/// use tokora::{SimpleSpan, input::Hole};
///
/// let hole = Hole::new(SimpleSpan::new(2, 7), 3);
/// assert_eq!(hole.span(), SimpleSpan::new(2, 7));
/// assert_eq!(hole.skipped(), 3);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Hole<S = SimpleSpan> {
  span: S,
  skipped: usize,
}

impl<S> Hole<S> {
  /// Bundles the span of a skipped region with its token count.
  #[inline(always)]
  pub const fn new(span: S, skipped: usize) -> Self {
    Self { span, skipped }
  }

  /// Returns the span covering the skipped region.
  #[inline(always)]
  pub const fn span(&self) -> S
  where
    S: Copy,
  {
    self.span
  }

  /// Returns a reference to the span covering the skipped region.
  #[inline(always)]
  pub const fn span_ref(&self) -> &S {
    &self.span
  }

  /// Returns the number of tokens the skip dropped.
  #[inline(always)]
  pub const fn skipped(&self) -> usize {
    self.skipped
  }

  /// Consumes the hole and returns the span of the skipped region.
  #[inline(always)]
  pub fn into_span(self) -> S {
    self.span
  }
}
