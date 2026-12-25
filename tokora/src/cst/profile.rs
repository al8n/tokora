//! What a dialect says of its tree.

use core::fmt;

use super::TOMBSTONE;

/// A named predicate over the dialect's `u16` kind space: the authority that decides which
/// raw kinds this dialect can actually name.
///
/// Materialization runs it over the root kind and over every node and token kind in the
/// recorded stream, so a kind outside the dialect's own space is refused with a typed error
/// instead of reaching `rowan` — where the only remaining wall is a `kind_from_raw` panic at
/// query time, arbitrarily far from the parse that produced it.
///
/// # Why a plain `fn(u16) -> bool` and not a `Lang` bound
///
/// The obvious-looking alternative is to hang the kind authority on the [`Dialect`] brand, or
/// to require `Lang: rowan::Language` and let `kind_from_raw` be the judge. Neither works, and
/// the reason is structural rather than stylistic:
///
/// - a dialect's brand is *not* a kind authority. [`Dialect::Lang`] is a **grammar brand** —
///   declared `type Lang: ?Sized`, a marker whose whole job is to keep two grammars'
///   vocabularies from unifying. A kind authority would instead have to be a
///   `rowan::Language`, a strictly stronger and differently-shaped requirement, so the brand
///   parameter cannot carry the predicate;
/// - and `rowan::Language` could not produce the error even if it were required here:
///   `kind_from_raw` has no fallible form. It returns a kind or panics, so a `Lang` parameter
///   alone can never yield a *typed* rejection — which is exactly what this wall is for.
///
/// Hence the predicate travels as data. [`accept_all`](Self::accept_all) is the written-down
/// opt-out for a caller who really does accept every kind.
///
/// [`Dialect`]: crate::dialect::Dialect
/// [`Dialect::Lang`]: crate::dialect::Dialect::Lang
#[derive(Clone, Copy)]
pub struct KindValidator(fn(u16) -> bool);

impl core::fmt::Debug for KindValidator {
  /// Renders no function pointer: a derived `Debug` would print a code address, which changes
  /// from build to build and would make every `Debug` render of a [`CstProfile`]-carrying type
  /// unstable.
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    f.write_str("KindValidator(..)")
  }
}

impl KindValidator {
  /// Wraps a dialect predicate: `true` for every kind the dialect can name, `false`
  /// otherwise.
  #[inline(always)]
  pub const fn new(f: fn(u16) -> bool) -> Self {
    Self(f)
  }

  /// The explicit opt-out: every kind is admitted (except the reserved
  /// [`TOMBSTONE`] band, which no validator can re-admit).
  ///
  /// Written out rather than defaulted, so a caller who accepts the whole `u16` space has
  /// said so in the source instead of inheriting it by omission.
  #[inline(always)]
  pub const fn accept_all() -> Self {
    Self(|_| true)
  }

  /// The effective predicate: the dialect's own answer, with the [`TOMBSTONE`] floor ANDed in
  /// unconditionally.
  ///
  /// The floor is not the dialect's to lift — the reserved value is what marks an inert
  /// tombstone slot in the event log — so [`accept_all`](Self::accept_all) does not re-admit
  /// it either.
  #[inline(always)]
  pub(crate) fn admits(&self, kind: u16) -> bool {
    kind != TOMBSTONE && (self.0)(kind)
  }
}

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
