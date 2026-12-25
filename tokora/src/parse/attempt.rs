//! What a parser that may decline gives.

use derive_more::{IsVariant, TryUnwrap, Unwrap};

/// What a parser that may decline gives.
#[derive(Debug, Clone, PartialEq, Eq, IsVariant, TryUnwrap, Unwrap)]
#[unwrap(ref, ref_mut)]
#[try_unwrap(ref, ref_mut)]
pub enum ParseAttempt<O> {
  /// Parser successfully matched and produced a value.
  Accept(O),
  /// Parser declined to match without consuming any valid tokens.
  #[unwrap(ignore)]
  #[try_unwrap(ignore)]
  Decline,
}

impl<O> From<Option<O>> for ParseAttempt<O> {
  #[inline(always)]
  fn from(opt: Option<O>) -> Self {
    match opt {
      Some(value) => Self::Accept(value),
      None => Self::Decline,
    }
  }
}

impl<O> From<ParseAttempt<O>> for Option<O> {
  #[inline(always)]
  fn from(result: ParseAttempt<O>) -> Self {
    match result {
      ParseAttempt::Accept(value) => Some(value),
      ParseAttempt::Decline => None,
    }
  }
}

impl<O> ParseAttempt<O> {
  /// Converts to a `ParseAttempt` with a reference to the inner value.
  #[inline(always)]
  pub const fn as_ref(&self) -> ParseAttempt<&O> {
    match self {
      Self::Accept(value) => ParseAttempt::Accept(value),
      Self::Decline => ParseAttempt::Decline,
    }
  }

  /// Converts to a `ParseAttempt` with a mutable reference to the inner value.
  #[inline(always)]
  pub const fn as_mut(&mut self) -> ParseAttempt<&mut O> {
    match self {
      Self::Accept(value) => ParseAttempt::Accept(value),
      Self::Decline => ParseAttempt::Decline,
    }
  }

  /// Maps the inner value using the given function.
  #[inline(always)]
  pub fn map<U, F>(self, f: F) -> ParseAttempt<U>
  where
    F: FnOnce(O) -> U,
  {
    match self {
      Self::Accept(value) => ParseAttempt::Accept(f(value)),
      Self::Decline => ParseAttempt::Decline,
    }
  }

  /// Maps the inner value using the given fallible function.
  #[inline(always)]
  pub fn and_then<U, F, E>(self, f: F) -> Result<ParseAttempt<U>, E>
  where
    F: FnOnce(O) -> Result<U, E>,
  {
    match self {
      Self::Accept(value) => Ok(ParseAttempt::Accept(f(value)?)),
      Self::Decline => Ok(ParseAttempt::Decline),
    }
  }

  /// The named `Option` projection: `Accept(v)` → `Some(v)`, `Decline` → `None`.
  ///
  /// The `From<ParseAttempt<O>> for Option<O>` conversion already existed; nothing named
  /// it, so call sites reached for a `match` instead. This is that conversion with a name
  /// that can be found — and the composition point for the rest of `Option`'s vocabulary
  /// (`ok_or`, `unwrap_or_default`, `filter`, …), which is why no aliases for those ship
  /// beside it.
  #[inline(always)]
  pub fn into_option(self) -> Option<O> {
    match self {
      Self::Accept(value) => Some(value),
      Self::Decline => None,
    }
  }
}

/// Decline-propagation for hand-sequenced `try_*` productions — `?` for the three-way
/// vocabulary.
///
/// `let v = attempt!(try_x(inp));` applies `?` to the expression, unwraps an `Accept`, and
/// early-returns `Ok(ParseAttempt::Decline)` on a decline. Without it, a production that
/// sequences several tentative parses writes the same four-line `match` at every step, and
/// the enclosing function's decline arm is exactly where a hand-written one gets it wrong.
///
/// The enclosing function must return
/// `Result<ParseAttempt<_>, _>`; that is what the early return produces.
///
/// ```ignore
/// fn try_pair<'inp, Ctx>(inp: &mut InputRef<'inp, '_, L, Ctx>) -> Result<ParseAttempt<(A, B)>, E> {
///   let a = tokora::attempt!(try_a(inp));
///   let b = tokora::attempt!(try_b(inp));
///   Ok(ParseAttempt::Accept((a, b)))
/// }
/// ```
#[macro_export]
macro_rules! attempt {
  ($expr:expr) => {
    match $expr? {
      $crate::ParseAttempt::Accept(value) => value,
      $crate::ParseAttempt::Decline => {
        return ::core::result::Result::Ok($crate::ParseAttempt::Decline);
      }
    }
  };
}
