//! The view of one diagnostic that a collector holds.
//!
//! It borrows from the collector and formats nothing, so an adapter to a renderer can map each entry
//! onto its own kind of report without tokora taking a dependency.

use derive_more::{IsVariant, TryUnwrap, Unwrap};

use super::Severity;

/// What one collected [`Diagnostic`] carries — the record kind and its payload.
///
/// The two payload channels carry a borrowed error value ([`Error`](Self::Error) /
/// [`Warning`](Self::Warning)); the recovery-hole channel carries only the skipped-token count
/// ([`SkippedRegion`](Self::SkippedRegion)), since a hole has no error value. The span and the
/// captured label snapshot are common to every kind and live on the outer [`Diagnostic`] rather
/// than being duplicated into each variant.
#[derive(Debug, IsVariant, Unwrap, TryUnwrap)]
pub enum DiagnosticKind<'a, E> {
  /// A hard error payload — the [`Severity::Error`] channel.
  Error(&'a E),
  /// A soft warning payload — the [`Severity::Warning`] channel.
  Warning(&'a E),
  /// A recovery hole recorded by [`emit_skipped_region`](crate::Emitter::emit_skipped_region):
  /// the count of tokens a balanced skip discarded. Payload-less — the span it covers is on the
  /// outer [`Diagnostic`].
  SkippedRegion(usize),
}

// Hand-written `Copy`/`Clone` (not derived): the variants hold only `&'a E` and `usize`, both of
// which are `Copy` for *every* `E`, so the type is unconditionally `Copy`. `#[derive(Copy,
// Clone)]` would instead emit a spurious `E: Copy`/`E: Clone` bound (the classic derive-adds-a-
// bound-it-does-not-need trap), which would in turn force that bound onto [`Diagnostic::kind`].
impl<E> Clone for DiagnosticKind<'_, E> {
  #[inline(always)]
  fn clone(&self) -> Self {
    *self
  }
}

impl<E> Copy for DiagnosticKind<'_, E> {}

/// A borrowing, read-side view of a single collected diagnostic.
///
/// Yielded by [`Verbose::diagnostics`](crate::emitter::Verbose::diagnostics), a `Diagnostic` bundles the
/// facts a renderer needs about one entry — its source [`span`](Self::span), the *"while parsing
/// X"* [`labels`](Self::labels) that were open when it was emitted, and its
/// [`kind`](Self::kind) (the record kind plus payload) — all as borrows into the emitter, so
/// building the view allocates nothing. [`severity`](Self::severity) and
/// [`payload`](Self::payload) are convenience projections of [`kind`](Self::kind).
#[derive(Debug)]
pub struct Diagnostic<'a, S, E> {
  span: &'a S,
  labels: &'a [&'static str],
  kind: DiagnosticKind<'a, E>,
}

// Hand-written `Copy`/`Clone` for the same reason as [`DiagnosticKind`]: every field is `Copy`
// for all `S`/`E` (`&S`, `&[..]`, and the `Copy` `DiagnosticKind`), so deriving would attach
// spurious `S: Copy`/`E: Copy` bounds.
impl<S, E> Clone for Diagnostic<'_, S, E> {
  #[inline(always)]
  fn clone(&self) -> Self {
    *self
  }
}

impl<S, E> Copy for Diagnostic<'_, S, E> {}

impl<'a, S, E> Diagnostic<'a, S, E> {
  /// Bundles the borrowed facts of one collected diagnostic.
  #[inline(always)]
  pub(crate) const fn new(
    span: &'a S,
    labels: &'a [&'static str],
    kind: DiagnosticKind<'a, E>,
  ) -> Self {
    Self { span, labels, kind }
  }

  /// The source span of this diagnostic.
  #[inline(always)]
  pub const fn span(&self) -> &'a S {
    self.span
  }

  /// The open-label snapshot captured when this diagnostic was emitted, outermost
  /// [`labelled`](crate::combinator::labelled) context first. Empty when the emission was unlabelled.
  #[inline(always)]
  pub const fn labels(&self) -> &'a [&'static str] {
    self.labels
  }

  /// The record kind and payload — the primary way to tell an error, a warning, and a recovery
  /// hole apart and read each one's data.
  #[inline(always)]
  pub const fn kind(&self) -> DiagnosticKind<'a, E> {
    self.kind
  }

  /// The [`Severity`] tier of this diagnostic.
  ///
  /// An error reports [`Severity::Error`]; a warning reports [`Severity::Warning`]. A
  /// [`SkippedRegion`](DiagnosticKind::SkippedRegion) is a soft, non-fatal recovery event and so
  /// also reports [`Severity::Warning`] — use [`kind`](Self::kind) to distinguish a hole from a
  /// genuine warning payload.
  #[inline(always)]
  pub const fn severity(&self) -> Severity {
    match self.kind {
      DiagnosticKind::Error(_) => Severity::Error,
      DiagnosticKind::Warning(_) | DiagnosticKind::SkippedRegion(_) => Severity::Warning,
    }
  }

  /// The collected error/warning payload, or `None` for a
  /// [`SkippedRegion`](DiagnosticKind::SkippedRegion) hole (which carries a skipped-token count,
  /// not an error value — read it via [`kind`](Self::kind)).
  #[inline(always)]
  pub const fn payload(&self) -> Option<&'a E> {
    match self.kind {
      DiagnosticKind::Error(e) | DiagnosticKind::Warning(e) => Some(e),
      DiagnosticKind::SkippedRegion(_) => None,
    }
  }
}
