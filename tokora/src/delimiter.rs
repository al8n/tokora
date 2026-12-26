/// Which pair of delimiters it is, for an error that tells pairs apart.
///
/// It is not the pair's name. A name is shown to a person, and two pairs may have the same one. This is
/// what a program asks:
///
/// ```
/// use tokora::{SimpleSpan, delimiter::DelimiterKind, error::Unclosed};
///
/// fn message<D>(error: &Unclosed<D>) -> &'static str {
///   match error.kind() {
///     DelimiterKind::Bracket => "this list is never closed",
///     DelimiterKind::Custom("my_crate::DocComment") => "this comment is never closed",
///     _ => "something is never closed",
///   }
/// }
///
/// let open = SimpleSpan::new(3, 4);
/// assert_eq!(message(&Unclosed::bracket(open)), "this list is never closed");
/// let mine = Unclosed::<()>::new(open, DelimiterKind::Custom("my_crate::DocComment"), "/**".into());
/// assert_eq!(message(&mine), "this comment is never closed");
/// ```
///
/// # A pair of one's own
///
/// One that is written with the marks of a pair below, such as `{` and `}` made by the
/// [`punctuator!`](crate::punctuator) of a grammar, is that pair, and says so. Any other one is
/// [`Custom`](Self::Custom), with a key that nobody else has: the path of its type is a safe one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DelimiterKind {
  /// `(` and `)`.
  Paren,
  /// `<` and `>`.
  Angle,
  /// `[` and `]`.
  Bracket,
  /// `{` and `}`.
  Brace,
  /// Any other pair, by a key of its own.
  Custom(&'static str),
}
