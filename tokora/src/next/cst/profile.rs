//! What a dialect says of its tree.

use core::fmt;

use super::KindValidator;

/// What a dialect says of its tree: the kind of each token in it, which kinds there are, and the two
/// that a tree of a broken text needs.
///
/// The kinds of tokens and nodes are one space of `u16`s, for which
/// [`syntax_kinds!`](crate::syntax_kinds) writes an enum.
#[non_exhaustive]
pub struct CstProfile<K> {
  mapper: fn(K, &str) -> u16,
  validator: KindValidator,
  error_kind: u16,
  gap_kind: u16,
}

impl<K> CstProfile<K> {
  /// - `mapper` gives a token's kind in the tree, from the lexer's kind and the token's text. It is
  ///   asked when the tree is made, once for each token in it.
  /// - `validator` knows the kinds of the dialect.
  /// - `error_kind` is the node around tokens that a recovery passed over.
  /// - `gap_kind` is the token for a text that no token covers, since the lexer refused it.
  ///
  /// # Panics
  ///
  /// If `error_kind` or `gap_kind` is no kind of the dialect, or is the reserved `u16::MAX`.
  pub fn new(
    mapper: fn(K, &str) -> u16,
    validator: KindValidator,
    error_kind: u16,
    gap_kind: u16,
  ) -> Self {
    assert!(
      validator.admits(error_kind),
      "CstProfile.error_kind is rejected by this profile's own validator, or is the reserved TOMBSTONE"
    );
    assert!(
      validator.admits(gap_kind),
      "CstProfile.gap_kind is rejected by this profile's own validator, or is the reserved TOMBSTONE"
    );
    Self {
      mapper,
      validator,
      error_kind,
      gap_kind,
    }
  }

  /// The node around tokens that a recovery passed over.
  #[inline(always)]
  pub const fn error_kind(&self) -> u16 {
    self.error_kind
  }

  /// The token for a text that no token covers.
  #[inline(always)]
  pub const fn gap_kind(&self) -> u16 {
    self.gap_kind
  }

  /// Which kinds there are.
  #[inline(always)]
  pub const fn validator(&self) -> KindValidator {
    self.validator
  }

  /// What gives a token's kind.
  #[inline(always)]
  pub const fn mapper(&self) -> fn(K, &str) -> u16 {
    self.mapper
  }
}

impl<K> Clone for CstProfile<K> {
  #[inline(always)]
  fn clone(&self) -> Self {
    *self
  }
}

impl<K> Copy for CstProfile<K> {}

impl<K> fmt::Debug for CstProfile<K> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("CstProfile")
      .field("error_kind", &self.error_kind)
      .field("gap_kind", &self.gap_kind)
      .finish_non_exhaustive()
  }
}
