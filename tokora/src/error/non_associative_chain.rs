use core::marker::PhantomData;

/// A non-associative operator stands a second time at its own power in one chain: `a == b == c`, where
/// `==` is [`PrattInfix::Neither`](crate::pratt::PrattInfix::Neither).
///
/// All three engines raise it, and leave the second operator on the input.
///
/// # Why it is an error, and not the end of the expression
///
/// Only the frame that folded the first operator knows that there is a chain. If the expression ended
/// there, the frame around it would see an operator like any other and fold it by its own rules: with `;`
/// non-associative and `=` weaker, `a = b ; c ; d` would come out as `((a = (b ; c)) ; d)`, and nobody
/// could tell.
///
/// It is an error of the text and no [`Halt`](crate::Halt), so a recovery may take it. A grammar that
/// wants to fold once and stop says so, with a recovery around the expression or with
/// [`Left`](crate::pratt::PrattInfix::Left).
///
/// The rule is for one power and one step: any other power in between lifts it. `a == b < c`, with `==`
/// non-associative and `<` left-associative at the same power, is refused, and `a < b == c` is
/// `(a < b) == c`.
///
/// # The offset is where the input stands
///
/// [`offset`](Self::offset) is what [`Input::offset`](crate::Input::offset) says when the error comes
/// back: the end of the last token taken. The operator itself may begin later, behind blanks or behind a
/// piece of text that is no token:
///
/// ```text
///   1 ; 2 ; 3          offset 5, the second `;` at 6
///   0 2 4 6 8
///
///   1 ; 2 @ ; 3        offset 5, the second `;` at 8: `@` is no token
///   0 2 4 6 8 10
/// ```
///
/// So whatever stands from the offset on is still in front of the caller. What a recovery finds there
/// depends on whether it goes back first:
///
/// | Recovery | The input stands at |
/// |---|---|
/// | [`inplace_recover`](crate::ParseInput::inplace_recover), or your own `match` | the offset |
/// | [`recover`](crate::ParseInput::recover) | the start of the expression |
/// | [`skip_then_retry`](crate::ParseInput::skip_then_retry) | the start of the expression, and it skips from there |
///
/// # Example
///
/// ```rust
/// use tokora::error::NonAssociativeChain;
///
/// let error: NonAssociativeChain = NonAssociativeChain::of(5);
/// assert_eq!(error.offset(), 5);
/// assert_eq!(
///   error.to_string(),
///   "non-associative operator cannot be chained at its own power; input handed back at 5, at \
///    or before the operator",
/// );
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, thiserror::Error)]
#[error(
  "non-associative operator cannot be chained at its own power; input handed back at {at}, at \
   or before the operator"
)]
pub struct NonAssociativeChain<O = usize, Lang: ?Sized = ()> {
  /// Where the input stands: the end of the last token taken.
  at: O,
  _lang: PhantomData<Lang>,
}

impl<O, Lang: ?Sized> NonAssociativeChain<O, Lang> {
  /// The error of an input that stands at `at`.
  #[inline]
  pub const fn of(at: O) -> Self {
    Self {
      at,
      _lang: PhantomData,
    }
  }

  /// Where the input stands: at the operator that repeats, or in front of it. See
  /// [the type](Self#the-offset-is-where-the-input-stands).
  #[inline]
  pub const fn offset(&self) -> O
  where
    O: Copy,
  {
    self.at
  }

  /// [`offset`](Self::offset), by reference.
  #[inline]
  pub const fn offset_ref(&self) -> &O {
    &self.at
  }

  /// Rewrites the offset — the shape a nested parse uses to lift an inner offset into its
  /// enclosing document's coordinates.
  #[inline]
  pub fn map_offset<U, F>(self, f: F) -> NonAssociativeChain<U, Lang>
  where
    F: FnOnce(O) -> U,
  {
    NonAssociativeChain {
      at: f(self.at),
      _lang: PhantomData,
    }
  }
}

/// For a grammar whose error is `()`. A recovery takes it all the same; only the offset is lost.
impl<O, Lang: ?Sized> From<NonAssociativeChain<O, Lang>> for () {
  #[inline]
  fn from(_: NonAssociativeChain<O, Lang>) -> Self {}
}
