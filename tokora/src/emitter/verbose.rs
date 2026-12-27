//! An emitter that keeps what it is told.

use core::{fmt, iter::FusedIterator, slice};
use std::vec::Vec;

#[cfg(all(test, feature = "std"))]
mod tests;

use super::{Answer, Emitter, Ending};
use crate::{
  SimpleSpan,
  alloc::{Alloc, DefaultAlloc},
  emitter::{Diagnostic, DiagnosticKind, ReplaySafeEmitter},
  lexer::{LexErrorOf, Lexer},
};

/// Keeps every error, warning and hole that it is told, and lets the parse go on: for a compiler, or
/// an editor, that shows all that is wrong with a text at once.
///
/// ```ignore
/// let mut told = Verbose::new();
/// let document = Parser::new(document).with_emitter(&mut told).parse_str(text)?;
/// for (span, error) in told.errors() {
///   eprintln!("{span:?}: {error}");
/// }
/// ```
///
/// | what | in which order |
/// |---|---|
/// | [`errors`](Self::errors), [`warnings`](Self::warnings), [`skipped`](Self::skipped) | of their places in the text; what stands at one place, as it was told |
/// | [`by_place`](Self::by_place) | all of them, likewise |
/// | [`diagnostics`](Self::diagnostics) | all of them, as they were told |
///
/// Each remembers which [named parts](crate::combinator::labelled()) of the text were open when
/// it was told: see [`Diagnostic::labels`].
///
/// # A ceiling
///
/// A text full of errors makes it keep as many. [`with_max_diagnostics`](Self::with_max_diagnostics)
/// says how many it keeps at most, all three kinds together: the first ones stay, and later ones are
/// refused, while the parse goes on. How many errors were refused is
/// [counted](Self::refused_errors).
///
/// It bounds the time, too. What is told in the order of the text is only appended. What stands in front
/// of others is put in its place, past all of them: so a parser that tells from the end of the text to
/// its beginning spends the square of what it tells, which for 20,000 errors is some 20 milliseconds.
///
/// # Its memory
///
/// `A` is where it comes from: [`new_in`](Self::new_in). If there is none left for something that is
/// told, the parse stops with [`Halt::Memory`](crate::Halt::Memory).
pub struct Verbose<E, S = SimpleSpan, A: Alloc = DefaultAlloc> {
  /// In the order in which they were told.
  records: Vec<Record<E, S>, A>,
  /// The same by their numbers, in the order of their places.
  ///
  /// One that stands in front of others moves these numbers. Errors that point back are told where a
  /// named or enclosed part ends, so there are not many more in front than parts are nested.
  places: Vec<u32, A>,
  /// The names of the parts that were open, for one record behind the other.
  labels: Vec<&'static str, A>,
  /// The parts that are open now, the outermost first.
  open: Vec<&'static str, A>,
  /// So many more are open, and there was no memory for their names.
  unnamed: usize,
  /// `labels` ends with what is open now.
  is_written: bool,
  most: usize,
  refused: u64,
}

#[derive(Debug, Clone)]
struct Record<E, S> {
  span: S,
  what: What<E>,
  /// Which of the labels are its own.
  labels: (u32, u32),
  /// Where its number went in among the places. The newest one is still there.
  place: u32,
}

#[derive(Debug, Clone)]
enum What<E> {
  Error(E),
  Warning(E),
  Skipped(usize),
}

impl<E, S> Verbose<E, S> {
  /// Keeps everything.
  #[inline]
  #[must_use]
  pub const fn new() -> Self {
    Self::with_max_diagnostics(usize::MAX)
  }

  /// Keeps the first `most` diagnostics of all kinds together.
  #[inline]
  #[must_use]
  pub const fn with_max_diagnostics(most: usize) -> Self {
    Self {
      records: Vec::new(),
      places: Vec::new(),
      labels: Vec::new(),
      open: Vec::new(),
      unnamed: 0,
      is_written: false,
      most,
      refused: 0,
    }
  }
}

impl<E, S, A: Alloc> Verbose<E, S, A> {
  /// Keeps everything, in memory from `alloc`.
  #[inline]
  #[must_use]
  pub fn new_in(alloc: A) -> Self {
    Self {
      records: Vec::new_in(alloc.clone()),
      places: Vec::new_in(alloc.clone()),
      labels: Vec::new_in(alloc.clone()),
      open: Vec::new_in(alloc),
      unnamed: 0,
      is_written: false,
      most: usize::MAX,
      refused: 0,
    }
  }

  /// Keeps no more than `most` diagnostics. If it has more already, they stay, and what comes is refused.
  #[inline]
  #[must_use]
  pub fn at_most(self, most: usize) -> Self {
    Self { most, ..self }
  }

  /// How many diagnostics it keeps at most. `usize::MAX` is no ceiling, but that never more than
  /// 2^32 - 1 are kept.
  #[inline]
  pub const fn max_diagnostics(&self) -> usize {
    self.most
  }

  /// How many errors were told once the ceiling was reached. They are not kept. What a parse takes
  /// back is not counted, as if it had never been told.
  #[inline]
  pub const fn refused_errors(&self) -> u64 {
    self.refused
  }

  /// Was an error told, whether it was kept or refused?
  #[inline]
  pub fn has_errors(&self) -> bool {
    self.refused != 0 || self.errors().next().is_some()
  }

  /// How many diagnostics are kept.
  #[inline]
  pub fn len(&self) -> usize {
    self.records.len()
  }

  /// Is there none? [`has_errors`](Self::has_errors) says whether anything was wrong.
  #[inline]
  pub fn is_empty(&self) -> bool {
    self.records.is_empty()
  }

  /// All that is kept, as it was told.
  #[inline]
  pub fn diagnostics(&self) -> Diagnostics<'_, E, S> {
    Diagnostics {
      records: &self.records,
      labels: &self.labels,
      next: Order::Told(0..self.records.len()),
    }
  }

  /// All that is kept, in the order of the places in the text.
  #[inline]
  pub fn by_place(&self) -> Diagnostics<'_, E, S> {
    Diagnostics {
      records: &self.records,
      labels: &self.labels,
      next: Order::Placed(self.places.iter()),
    }
  }

  /// The errors with their spans, in the order of the places in the text.
  #[inline]
  pub fn errors(&self) -> impl DoubleEndedIterator<Item = (&S, &E)> + Clone {
    self.by_place().filter_map(|told| match told.kind() {
      DiagnosticKind::Error(error) => Some((told.span(), error)),
      _ => None,
    })
  }

  /// The warnings with their spans, in the order of the places in the text.
  #[inline]
  pub fn warnings(&self) -> impl DoubleEndedIterator<Item = (&S, &E)> + Clone {
    self.by_place().filter_map(|told| match told.kind() {
      DiagnosticKind::Warning(warning) => Some((told.span(), warning)),
      _ => None,
    })
  }

  /// The holes that recoveries have left: the text that was passed over, and how many tokens that
  /// were. In the order of the places in the text.
  #[inline]
  pub fn skipped(&self) -> impl DoubleEndedIterator<Item = (&S, usize)> + Clone {
    self.by_place().filter_map(|told| match told.kind() {
      DiagnosticKind::SkippedRegion(tokens) => Some((told.span(), tokens)),
      _ => None,
    })
  }

  /// The errors by value, in the order of the places in the text.
  pub fn into_errors(mut self) -> impl DoubleEndedIterator<Item = (S, E)> {
    for (rank, number) in self.places.iter().enumerate() {
      // Not above the number of records, which is one.
      self.records[*number as usize].labels.0 = rank as u32;
    }
    self.records.sort_unstable_by_key(|record| record.labels.0);
    self
      .records
      .into_iter()
      .filter_map(|record| match record.what {
        What::Error(error) => Some((record.span, error)),
        _ => None,
      })
  }
}

/// Is one more kept beside so many? A [`VerboseMark`] has 32 bits for how many there are.
const fn is_kept(kept: usize, most: usize) -> bool {
  kept < most && kept < u32::MAX as usize
}

impl<E, S: Ord, A: Alloc> Verbose<E, S, A> {
  /// Keeps one more. `false` if there is no memory for it.
  fn keep(&mut self, span: S, what: What<E>) -> bool {
    if !is_kept(self.records.len(), self.most) {
      // It counts when it is gone, so that one whose `Drop` panics was not told.
      let is_error = matches!(what, What::Error(_));
      drop((span, what));
      self.refused += u64::from(is_error);
      return true;
    }
    let number = self.records.len() as u32;
    if self.unnamed != 0
      || self.records.try_reserve(1).is_err()
      || self.places.try_reserve(1).is_err()
    {
      return false;
    }
    // Behind all that stand at the same place. Mostly it is the last one. Whatever may panic comes
    // before the first change.
    let records = &self.records;
    let is_before = |other: &u32| records[*other as usize].span <= span;
    let place = match self.places.last() {
      Some(last) if !is_before(last) => self.places.partition_point(is_before),
      _ => self.places.len(),
    };
    let Some(labels) = self.write_labels() else {
      return false;
    };
    self.places.insert(place, number);
    self.records.push(Record {
      span,
      what,
      labels,
      // Not above the number of records, which is one.
      place: place as u32,
    });
    true
  }

  /// The names of the parts that are open now, as a piece of `labels`.
  fn write_labels(&mut self) -> Option<(u32, u32)> {
    let end = u32::try_from(self.labels.len()).ok()?;
    if self.is_written || self.open.is_empty() {
      return Some((end - self.open.len() as u32, end));
    }
    self.labels.try_reserve(self.open.len()).ok()?;
    let new_end = u32::try_from(self.labels.len() + self.open.len()).ok()?;
    self.labels.extend_from_slice(&self.open);
    self.is_written = true;
    Some((end, new_end))
  }

  /// Forgets what came after `mark`, the newest first.
  fn forget(&mut self, mark: VerboseMark) {
    self.refused = self.refused.min(mark.refused);
    while self.records.len() > mark.records as usize {
      // The spans are not asked: a panic of theirs may be on its way.
      let gone = self.records.pop();
      if let Some(gone) = &gone {
        self.places.remove(gone.place as usize);
      }
      let labels = self.records.last().map_or(0, |record| record.labels.1);
      self.labels.truncate(labels as usize);
      self.is_written = false;
      drop(gone);
    }
  }

  #[inline]
  fn now(&self) -> VerboseMark {
    VerboseMark {
      // No more are kept than such a number can say.
      records: self.records.len() as u32,
      refused: self.refused,
    }
  }
}

/// What a moment of a [`Verbose`] is known by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VerboseMark {
  /// How many records were kept.
  records: u32,
  /// How many errors were refused.
  refused: u64,
}

impl<'inp, L, E, A> Emitter<'inp, L, E> for Verbose<E, L::Span, A>
where
  L: Lexer<'inp, Span: Ord>,
  E: From<LexErrorOf<'inp, L>>,
  A: Alloc,
{
  type Mark = VerboseMark;

  #[inline]
  fn mark(&mut self) -> VerboseMark {
    self.now()
  }

  #[inline]
  fn rewind(&mut self, _: &L::Offset, mark: VerboseMark) {
    self.forget(mark);
  }

  #[inline]
  fn error(&mut self, span: L::Span, error: E) -> Answer<E> {
    told::<L, E>(self, span, What::Error(error))
  }

  #[inline]
  fn lexer_error(&mut self, span: L::Span, error: LexErrorOf<'inp, L>) -> Answer<E> {
    told::<L, E>(self, span, What::Error(E::from(error)))
  }

  #[inline]
  fn warning(&mut self, span: L::Span, warning: E) -> Answer<E> {
    told::<L, E>(self, span, What::Warning(warning))
  }

  #[inline]
  fn skipped(&mut self, span: L::Span, tokens: usize) -> Answer<E> {
    told::<L, E>(self, span, What::Skipped(tokens))
  }

  fn enter_label(&mut self, label: &'static str) {
    self.is_written = false;
    if self.unnamed != 0 || self.open.try_reserve(1).is_err() {
      // The next one that would be kept has no name for its place, and stops the parse. One that the
      // ceiling refuses needs none.
      self.unnamed += 1;
      return;
    }
    self.open.push(label);
  }

  fn exit_label(&mut self) {
    self.is_written = false;
    if self.unnamed != 0 {
      self.unnamed -= 1;
      return;
    }
    self.open.pop();
  }
}

/// Keeps it, or stops the parse if there is no memory.
#[inline]
fn told<'inp, L, E>(
  verbose: &mut Verbose<E, L::Span, impl Alloc>,
  span: L::Span,
  what: What<E>,
) -> Answer<E>
where
  L: Lexer<'inp, Span: Ord>,
{
  if verbose.keep(span, what) {
    Ok(())
  } else {
    Err(Ending::Memory)
  }
}

// What it keeps is no part of a tree, so a text that is read again does no harm.
impl<E, S, A: Alloc> ReplaySafeEmitter for Verbose<E, S, A> {}

impl<E, S, A: Alloc + Default> Default for Verbose<E, S, A> {
  #[inline]
  fn default() -> Self {
    Self::new_in(A::default())
  }
}

impl<E: Clone, S: Clone, A: Alloc> Clone for Verbose<E, S, A> {
  fn clone(&self) -> Self {
    Self {
      records: self.records.clone(),
      places: self.places.clone(),
      labels: self.labels.clone(),
      open: self.open.clone(),
      ..*self
    }
  }
}

impl<E: fmt::Debug, S: fmt::Debug, A: Alloc> fmt::Debug for Verbose<E, S, A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Verbose")
      .field("diagnostics", &self.diagnostics())
      .field("refused_errors", &self.refused)
      .finish_non_exhaustive()
  }
}

/// What a [`Verbose`] keeps, one [`Diagnostic`] behind the other: see [`Verbose::diagnostics`] and
/// [`Verbose::by_place`].
pub struct Diagnostics<'a, E, S = SimpleSpan> {
  records: &'a [Record<E, S>],
  labels: &'a [&'static str],
  next: Order<'a>,
}

#[derive(Clone)]
enum Order<'a> {
  Told(core::ops::Range<usize>),
  Placed(slice::Iter<'a, u32>),
}

impl<'a, E, S> Diagnostics<'a, E, S> {
  fn show(&self, number: usize) -> Diagnostic<'a, S, E> {
    let record = &self.records[number];
    let (from, to) = record.labels;
    let kind = match &record.what {
      What::Error(error) => DiagnosticKind::Error(error),
      What::Warning(warning) => DiagnosticKind::Warning(warning),
      What::Skipped(tokens) => DiagnosticKind::SkippedRegion(*tokens),
    };
    Diagnostic::new(&record.span, &self.labels[from as usize..to as usize], kind)
  }
}

impl<'a, E, S> Iterator for Diagnostics<'a, E, S> {
  type Item = Diagnostic<'a, S, E>;

  #[inline]
  fn next(&mut self) -> Option<Self::Item> {
    let number = match &mut self.next {
      Order::Told(told) => told.next(),
      Order::Placed(places) => places.next().map(|number| *number as usize),
    };
    number.map(|number| self.show(number))
  }

  #[inline]
  fn size_hint(&self) -> (usize, Option<usize>) {
    match &self.next {
      Order::Told(told) => told.size_hint(),
      Order::Placed(places) => places.size_hint(),
    }
  }
}

impl<E, S> DoubleEndedIterator for Diagnostics<'_, E, S> {
  #[inline]
  fn next_back(&mut self) -> Option<Self::Item> {
    let number = match &mut self.next {
      Order::Told(told) => told.next_back(),
      Order::Placed(places) => places.next_back().map(|number| *number as usize),
    };
    number.map(|number| self.show(number))
  }
}

impl<E, S> ExactSizeIterator for Diagnostics<'_, E, S> {}
impl<E, S> FusedIterator for Diagnostics<'_, E, S> {}

impl<E, S> Clone for Diagnostics<'_, E, S> {
  #[inline]
  fn clone(&self) -> Self {
    Self {
      records: self.records,
      labels: self.labels,
      next: self.next.clone(),
    }
  }
}

impl<E: fmt::Debug, S: fmt::Debug> fmt::Debug for Diagnostics<'_, E, S> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_list().entries(self.clone()).finish()
  }
}
