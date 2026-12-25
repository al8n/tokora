//! The read-side rendering bridge for [`Verbose`](super::Verbose): a borrowing
//! [`Diagnostic`] view, its [`DiagnosticKind`] payload tag, and the [`Diagnostics`] iterator
//! that replays every recorded channel — errors, warnings, and recovery holes — in emission
//! order.
//!
//! These types are deliberately renderer-agnostic — they borrow straight out of the emitter's
//! storage and carry no formatting policy — so a downstream adapter (ariadne, miette, a bespoke
//! reporter) can map each entry onto its own report kind without tokora taking on any dependency.

use core::iter::FusedIterator;
use std::{collections::BTreeMap, vec::Vec};

use super::{Channel, store::LogEntry};
use crate::emitter::Severity;

#[doc(inline)]
pub use crate::next::emitter::{Diagnostic, DiagnosticKind};

/// An iterator over every collected diagnostic of a [`Verbose`](super::Verbose) emitter — the
/// error and warning channels **and** the recovery-hole channel — in true emission order.
///
/// Constructed by [`Verbose::diagnostics`](super::Verbose::diagnostics). It walks the emitter's
/// shared emission `log`; each log entry names a channel, a span, and the slot the record took
/// in that span's group when it was emitted, so the iterator hands back the matching payload and
/// label snapshot by direct index. The result is the three span-keyed maps *interleaved* on one
/// timeline — the ordering a renderer wants and that no single map can express alone.
///
/// Because the walk is one log entry per step with no per-span bookkeeping, the iterator is
/// **exact-size**: [`len`](ExactSizeIterator::len) and
/// [`size_hint`](Iterator::size_hint) report the true number of remaining diagnostics at every
/// point, including after partial consumption, and it is [`FusedIterator`] — once exhausted it
/// keeps returning `None`. Building one allocates nothing.
#[derive(Debug)]
pub struct Diagnostics<'a, S, E> {
  log: &'a [LogEntry<S>],
  errs: &'a BTreeMap<S, Vec<E>>,
  err_labels: &'a BTreeMap<S, Vec<Vec<&'static str>>>,
  warns: &'a BTreeMap<S, Vec<E>>,
  warn_labels: &'a BTreeMap<S, Vec<Vec<&'static str>>>,
  holes: &'a BTreeMap<S, Vec<usize>>,
  hole_labels: &'a BTreeMap<S, Vec<Vec<&'static str>>>,
  index: usize,
}

impl<'a, S, E> Diagnostics<'a, S, E> {
  /// Builds the iterator from the emitter's channels and shared log.
  ///
  /// Scoped to the `verbose` subtree: the sole caller is the store's own
  /// `diagnostics()`, and the parameters name the store's internal log
  /// representation, which no wider visibility should be able to spell.
  #[inline(always)]
  #[allow(clippy::too_many_arguments)]
  pub(super) const fn new(
    log: &'a [LogEntry<S>],
    errs: &'a BTreeMap<S, Vec<E>>,
    err_labels: &'a BTreeMap<S, Vec<Vec<&'static str>>>,
    warns: &'a BTreeMap<S, Vec<E>>,
    warn_labels: &'a BTreeMap<S, Vec<Vec<&'static str>>>,
    holes: &'a BTreeMap<S, Vec<usize>>,
    hole_labels: &'a BTreeMap<S, Vec<Vec<&'static str>>>,
  ) -> Self {
    Self {
      log,
      errs,
      err_labels,
      warns,
      warn_labels,
      holes,
      hole_labels,
      index: 0,
    }
  }
}

impl<'a, S, E> Iterator for Diagnostics<'a, S, E>
where
  S: Ord,
{
  type Item = Diagnostic<'a, S, E>;

  #[inline]
  fn next(&mut self) -> Option<Self::Item> {
    let LogEntry {
      channel,
      span,
      slot,
    } = self.log.get(self.index)?;
    self.index += 1;
    let slot = *slot;

    // The `Channel` tag routes to the maps this entry was recorded in, and the slot recorded
    // at emit time indexes straight into this span's group — no per-walk cursor state, so the
    // three timelines interleave exactly as they were emitted for the cost of one lookup.
    match *channel {
      Channel::Diagnostic(severity) => {
        let (groups, labels) = match severity {
          Severity::Error => (self.errs, self.err_labels),
          Severity::Warning => (self.warns, self.warn_labels),
        };
        let payload = &groups[span][slot];
        let labels = labels[span][slot].as_slice();
        let kind = match severity {
          Severity::Error => DiagnosticKind::Error(payload),
          Severity::Warning => DiagnosticKind::Warning(payload),
        };
        Some(Diagnostic::new(span, labels, kind))
      }
      Channel::SkippedRegion => {
        let skipped = self.holes[span][slot];
        let labels = self.hole_labels[span][slot].as_slice();
        Some(Diagnostic::new(
          span,
          labels,
          DiagnosticKind::SkippedRegion(skipped),
        ))
      }
    }
  }

  /// Exact on every step: one log entry is one diagnostic, and `index` never passes the log's
  /// length.
  #[inline]
  fn size_hint(&self) -> (usize, Option<usize>) {
    let rest = self.log.len() - self.index;
    (rest, Some(rest))
  }
}

impl<S, E> ExactSizeIterator for Diagnostics<'_, S, E> where S: Ord {}

impl<S, E> FusedIterator for Diagnostics<'_, S, E> where S: Ord {}
