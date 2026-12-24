use core::ops::Range;

use super::lexer::{KindOf, LexErrorOf, Lexer};
use crate::{
  emitter::{Fatal, Silent},
  error::{TooFew, TooMany, UnexpectedEot, UnexpectedToken},
  span::Spanned,
  utils::Ignored,
};

/// What tokora itself has to say about a text.
///
/// A grammar's error is made from it by one conversion, `From<Problem<'inp, L, Lang>>`, and an
/// emitter may look at the variant before the conversion.
#[non_exhaustive]
pub enum Problem<'inp, L: Lexer<'inp>, Lang: ?Sized = ()> {
  /// The lexer refused a piece of the text.
  Lexer(Spanned<LexErrorOf<'inp, L>, L::Span>),
  /// A token that the grammar does not want here.
  UnexpectedToken(UnexpectedToken<'inp, L::Token, KindOf<'inp, L>, L::Span, Lang>),
  /// The text ended where the grammar wants more.
  UnexpectedEnd(UnexpectedEot<usize, Lang>),
  /// A list with less items than it needs.
  TooFew(TooFew<L::Span, Lang>),
  /// A list with more items than it may have.
  TooMany(TooMany<L::Span, Lang>),
}

impl<'inp, L: Lexer<'inp>, Lang: ?Sized> From<Problem<'inp, L, Lang>> for () {
  #[inline]
  fn from(_: Problem<'inp, L, Lang>) {}
}

/// Where diagnostics go, and whether a parse goes on after one.
pub trait Emitter<'inp, L: Lexer<'inp>, E, Lang: ?Sized = ()> {
  /// What the emitter needs to go back: `()` where there is nothing to undo.
  type Mark;

  /// Marks this moment.
  fn mark(&mut self) -> Self::Mark;

  /// Forgets what came after `mark`.
  fn rewind(&mut self, mark: Self::Mark);

  /// An error that a parse can go on after. `Err` ends the parse with it.
  fn error(&mut self, span: L::Span, error: E) -> Result<(), E>;

  /// What tokora itself has to say. An emitter that treats one class of problem in its own way
  /// looks at the variant here.
  #[inline]
  fn problem(&mut self, span: L::Span, problem: Problem<'inp, L, Lang>) -> Result<(), E>
  where
    E: From<Problem<'inp, L, Lang>>,
  {
    self.error(span, problem.into())
  }

  /// The parse's own source, once, before the first item. For a recorder of trees.
  #[inline(always)]
  fn bind(&mut self, _: &'inp L::Source) {}

  /// A token was taken. For a recorder of trees.
  #[inline(always)]
  fn token(&mut self, _: KindOf<'inp, L>, _: Range<usize>) {}

  /// A refused text was passed. For a recorder of trees.
  #[inline(always)]
  fn refused(&mut self, _: Range<usize>) {}
}

impl<'inp, L, E, Lang, U> Emitter<'inp, L, E, Lang> for &mut U
where
  L: Lexer<'inp>,
  Lang: ?Sized,
  U: Emitter<'inp, L, E, Lang>,
{
  type Mark = U::Mark;

  #[inline]
  fn mark(&mut self) -> U::Mark {
    (**self).mark()
  }
  #[inline]
  fn rewind(&mut self, mark: U::Mark) {
    (**self).rewind(mark);
  }
  #[inline]
  fn error(&mut self, span: L::Span, error: E) -> Result<(), E> {
    (**self).error(span, error)
  }
  #[inline]
  fn problem(&mut self, span: L::Span, problem: Problem<'inp, L, Lang>) -> Result<(), E>
  where
    E: From<Problem<'inp, L, Lang>>,
  {
    (**self).problem(span, problem)
  }
  #[inline]
  fn bind(&mut self, src: &'inp L::Source) {
    (**self).bind(src);
  }
  #[inline(always)]
  fn token(&mut self, kind: KindOf<'inp, L>, at: Range<usize>) {
    (**self).token(kind, at);
  }
  #[inline]
  fn refused(&mut self, at: Range<usize>) {
    (**self).refused(at);
  }
}

/// The first error ends the parse.
impl<'inp, L: Lexer<'inp>, E, Lang: ?Sized> Emitter<'inp, L, E, Lang> for Fatal<E, Lang> {
  type Mark = ();

  #[inline(always)]
  fn mark(&mut self) {}
  #[inline(always)]
  fn rewind(&mut self, (): ()) {}
  #[inline(always)]
  fn error(&mut self, _: L::Span, error: E) -> Result<(), E> {
    Err(error)
  }
}

/// Every error is passed over.
impl<'inp, L: Lexer<'inp>, E, Lang: ?Sized> Emitter<'inp, L, E, Lang> for Silent<E, Lang> {
  type Mark = ();

  #[inline(always)]
  fn mark(&mut self) {}
  #[inline(always)]
  fn rewind(&mut self, (): ()) {}
  #[inline(always)]
  fn error(&mut self, _: L::Span, _: E) -> Result<(), E> {
    Ok(())
  }
}

/// Every error is passed over, whatever its type.
impl<'inp, L: Lexer<'inp>, E, Lang: ?Sized> Emitter<'inp, L, E, Lang> for Ignored<()> {
  type Mark = ();

  #[inline(always)]
  fn mark(&mut self) {}
  #[inline(always)]
  fn rewind(&mut self, (): ()) {}
  #[inline(always)]
  fn error(&mut self, _: L::Span, _: E) -> Result<(), E> {
    Ok(())
  }
}

/// Keeps every error with its span, in the order in which they were told.
#[cfg(any(feature = "std", feature = "alloc"))]
impl<'inp, L: Lexer<'inp>, E, Lang: ?Sized> Emitter<'inp, L, E, Lang> for std::vec::Vec<(L::Span, E)> {
  type Mark = usize;

  #[inline]
  fn mark(&mut self) -> usize {
    self.len()
  }
  #[inline]
  fn rewind(&mut self, mark: usize) {
    self.truncate(mark);
  }
  #[inline]
  fn error(&mut self, span: L::Span, error: E) -> Result<(), E> {
    self.push((span, error));
    Ok(())
  }
}
