//! A token that is made from one of a `logos` enum.

use ::logos_0_16::Logos;

use crate::Token;

/// A trait for token types that can be created from `logos::Logos` types.
pub trait FromLogos<'inp>: Token<'inp> {
  /// The type which implements `logos::Logos`.
  type Logos: Logos<'inp>;

  /// Converts a `logos::Logos` token into this token type.
  fn from_logos(logos_token: Self::Logos) -> Self;
}

impl<'inp, T> FromLogos<'inp> for T
where
  T: Token<'inp> + Logos<'inp>,
{
  type Logos = T;

  #[inline(always)]
  fn from_logos(t: Self::Logos) -> Self {
    t
  }
}
