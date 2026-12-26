use core::{fmt, marker::PhantomData, ops::AddAssign};

use crate::{
  span::{SimpleSpan, Span},
  syntax::{Language, Syntax},
};

/// Describes a missing syntax element between two anchors.
///
/// `Missing<T, S, Lang>` remembers the span immediately **before** the missing syntax and,
/// optionally, the span immediately **after** it. This allows diagnostics to highlight the
/// precise gap where the parser expected a `T` node. The generic `T` refers to a
/// [`Syntax`] implementation so the error can report the exact syntax kind via
/// [`Syntax::KIND`], while `Lang` ties the error to a specific [`Language`].
///
/// # When to Use
///
/// - A required AST/CST node is completely absent (e.g., missing identifier or block)
/// - Delimited structures contain consecutive items without the expected syntax between them
/// - Recovery wants to surface “something should be here” while pointing to the surrounding
///   context instead of fabricating bogus spans
///
/// # Anchors
///
/// - **`before`**: SimpleSpan of the last token confidently parsed before the missing node.
/// - **`after` (optional)**: SimpleSpan of the first token parsed after the missing node.
///   When `after` is `None` the gap is assumed to be at end-of-input or before an unknown
///   boundary.
///
/// The [`span`](Self::span) method derives a zero-width span when only `before` is known, or
/// the exclusive range between `before.end()` and `after.start()` when both anchors exist.
///
/// # Examples
///
/// ```rust,ignore
/// use tokora::{
///     error::Missing,
///     syntax::{Language, Syntax},
///     SimpleSpan,
/// };
///
/// // Suppose `ParameterListSyntax` implements `Syntax<KIND = SyntaxKind::ParameterList>`
/// let before = SimpleSpan::new(10, 11); // '('
/// let after = SimpleSpan::new(12, 13);  // ')'
/// let error = Missing::<ParameterListSyntax, SimpleSpan, MyLang>::between(before, after);
///
/// assert_eq!(error.kind(), SyntaxKind::ParameterList);
/// assert_eq!(error.span(), SimpleSpan::new(11, 12)); // gap between '(' and ')'
/// ```
#[derive(Copy, Clone, PartialEq, Eq, Hash)]
pub struct Missing<T, S = SimpleSpan, Lang = ()> {
  before: S,
  after: Option<S>,
  /// What lies between them, or the place behind the first.
  span: S,
  _syntax: PhantomData<T>,
  _lang: PhantomData<Lang>,
}

impl<T, S, Lang> Missing<T, S, Lang> {
  /// Creates a missing error that occurs **after** the provided span.
  ///
  /// Use this when the parser reached the end of a construct without finding the required
  /// syntax (e.g., missing trailing expression before `}` or end-of-input).
  #[inline]
  pub fn new(before: S) -> Self
  where
    S: Span,
  {
    Self::of(before, None)
  }

  fn of(before: S, after: Option<S>) -> Self
  where
    S: Span,
  {
    Self {
      span: Self::gap(&before, after.as_ref()),
      before,
      after,
      _syntax: PhantomData,
      _lang: PhantomData,
    }
  }

  /// From the end of `before` to the start of `after`. Where that is no way forward, or there is no
  /// `after`, it has no width.
  fn gap(before: &S, after: Option<&S>) -> S
  where
    S: Span,
  {
    let start = before.end_ref();
    let (start, end) = match after {
      Some(after) if after.start_ref() < start => (after.start_ref(), after.start_ref()),
      Some(after) => (start, after.start_ref()),
      None => (start, start),
    };
    S::new(start.clone(), end.clone())
  }

  /// Creates a missing error bounded by both a `before` and `after` span.
  ///
  /// The resulting [`span`](Self::span) covers the gap between `before.end()` and
  /// `after.start()`. When the anchors overlap, the gap collapses to a zero-width span at
  /// `after.start()`.
  #[inline]
  pub fn between(before: S, after: S) -> Self
  where
    S: Span,
  {
    Self::of(before, Some(after))
  }

  /// Updates the trailing anchor, returning `self` for chaining.
  #[inline]
  pub fn with_after(self, after: S) -> Self
  where
    S: Span,
  {
    Self::of(self.before, Some(after))
  }

  /// Sets/overwrites the trailing anchor in-place.
  #[inline]
  pub fn set_after(&mut self, after: S)
  where
    S: Span,
  {
    self.span = Self::gap(&self.before, Some(&after));
    self.after = Some(after);
  }

  /// Returns the span immediately preceding the missing syntax.
  #[inline]
  pub const fn before(&self) -> S
  where
    S: Copy,
  {
    self.before
  }

  /// Returns the optional span immediately following the missing syntax.
  #[inline]
  pub const fn after(&self) -> Option<S>
  where
    S: Copy,
  {
    self.after
  }

  /// Returns the span representing the gap where the syntax should have existed.
  #[inline]
  pub const fn span(&self) -> S
  where
    S: Copy,
  {
    self.span
  }

  /// Returns the span representing the gap where the syntax should have existed.
  #[inline]
  pub const fn span_ref(&self) -> &S {
    &self.span
  }

  /// Bumps the spans of the missing node by the specified offset.
  #[inline]
  pub fn bump(&mut self, offset: &S::Offset) -> &mut Self
  where
    S: Span,
    S::Offset: for<'a> AddAssign<&'a S::Offset>,
  {
    self.before.bump(offset);
    if let Some(after) = &mut self.after {
      after.bump(offset);
    }
    self.span = Self::gap(&self.before, self.after.as_ref());
    self
  }

  /// Returns the syntax kind of the missing node.
  #[inline]
  pub const fn kind(&self) -> <Lang as Language>::SyntaxKind
  where
    T: Syntax<Lang = Lang>,
    Lang: Language,
  {
    T::KIND
  }
}

impl<T, S, Lang> fmt::Display for Missing<T, S, Lang>
where
  T: Syntax<Lang = Lang>,
  Lang: Language,
  <Lang as Language>::SyntaxKind: fmt::Display,
  S: fmt::Display,
{
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match &self.after {
      Some(after) => write!(
        f,
        "missing {} between {} and {}",
        self.kind(),
        self.before,
        after
      ),
      None => write!(f, "missing {} after {}", self.kind(), self.before),
    }
  }
}

impl<T, S, Lang> fmt::Debug for Missing<T, S, Lang>
where
  S: fmt::Debug,
{
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Missing")
      .field("before", &self.before)
      .field("after", &self.after)
      .finish()
  }
}

impl<T, S, Lang> core::error::Error for Missing<T, S, Lang>
where
  T: Syntax<Lang = Lang>,
  Lang: Language,
  <Lang as Language>::SyntaxKind: fmt::Display + fmt::Debug,
  S: fmt::Debug + fmt::Display,
{
}
