mod by_ref;

pub use by_ref::ByRef;

/// A trait for checking
pub trait Check<T: ?Sized, O = bool> {
  /// Check against the target.
  ///
  /// Not to be confused with [`State::check`](crate::state::State::check) (probes the lexer for a
  /// deferred error) or [`State::check`](crate::state::State::check) (probes a lexer state for
  /// validity): this is the parser-side predicate the combinators run against a value.
  fn check(&self, target: &T) -> O;

  /// Create a reference check wrapper.
  #[inline(always)]
  fn by_ref(&self) -> &ByRef<Self> {
    ByRef::from_ref(self)
  }
}

impl<F, T, O> Check<T, O> for F
where
  F: ?Sized + Fn(&T) -> O,
  T: ?Sized,
{
  #[inline(always)]
  fn check(&self, target: &T) -> O {
    (self)(target)
  }
}

impl<T: ?Sized, Target: ?Sized, O> Check<Target, O> for &ByRef<T>
where
  T: Check<Target, O>,
{
  #[inline(always)]
  fn check(&self, target: &Target) -> O {
    (**self).check(target)
  }
}

#[cfg(test)]
#[allow(warnings)]
mod tests;
