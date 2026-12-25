//! Words of a language, as types.

/// A reserved word as a type: `True`, `If`.
///
/// What [`keyword!`](crate::keyword) makes are ones, and
/// [`reserved::<True, _>()`](super::combinator::reserved) is the parser that gives them. A token says
/// by [`KeywordToken::keyword`](crate::token::KeywordToken::keyword) which word it is.
pub trait Reserved {
  /// The word with its span: `True<Span, (), Lang>`.
  type At<S, Lang: ?Sized>;

  /// How it is spelled.
  const WORD: &'static str;

  /// The word at a place.
  fn at<S, Lang: ?Sized>(span: S) -> Self::At<S, Lang>;
}
