//! Where errors go, and whether a parse goes on after one.

use super::{
  lexer::{KindOf, LexErrorOf, Lexer},
  problem::Problem,
};
use crate::{emitter::ReplaySafeEmitter, utils::Ignored};

/// Where the errors of a parse go, and whether it goes on after one.
///
/// `E` is the grammar's error. An emitter that answers `Ok` has taken the error and lets the parse
/// go on; one that answers `Err` ends the parse with it.
///
/// # Going back
///
/// A parser may try a branch and give it up. The input then hands back the mark that it took when
/// the branch began, and the emitter forgets what came after it. A branch that is kept drops its
/// mark. So a mark holds what the emitter needs to go back, and nothing has to be told when it is no
/// longer needed: `()` for an emitter that keeps nothing, a count for one that keeps a list, and the
/// inner emitter's mark in a wrapper.
///
/// An input takes and hands back marks as they nest. Only its raw checkpoints can hand back a mark
/// after an older one; an emitter for which that is an error has to notice it.
///
/// `mark`, `rewind` and the `Drop` of a mark run while a panic unwinds. They must not panic then.
///
/// # A wrapper
///
/// The methods with a body do nothing, or the usual thing. An emitter that wraps another one
/// forwards **each** of them: one that is left out keeps the inner emitter from hearing of it.
///
/// # A policy
///
/// An emitter that treats one class of problem in its own way looks at [`Problem::KIND`], a constant:
///
/// ```ignore
/// fn problem<P: Problem>(&mut self, span: L::Span, problem: P) -> Result<(), E>
/// where
///   E: From<P>,
/// {
///   if let Some(ProblemKind::MissingSeparator) = P::KIND {
///     return Ok(()); // tolerated
///   }
///   self.error(span, E::from(problem))
/// }
/// ```
///
/// What more a policy wants to know of a problem, it reads from the error that the grammar made of
/// it: a policy is written for one error type, or for each that says what it needs.
#[diagnostic::on_unimplemented(
  message = "`{Self}` is no emitter of `{E}` for lexer `{L}`",
  label = "this type has no `Emitter` impl for these",
  note = "the emitters of this crate need the grammar's error to be `From` the lexer's error"
)]
pub trait Emitter<'inp, L: Lexer<'inp>, E> {
  /// What the emitter needs to come back to a moment.
  type Mark;

  /// Marks this moment.
  fn mark(&mut self) -> Self::Mark;

  /// Forgets what came after `mark`. The input goes on at `to`.
  fn rewind(&mut self, to: &L::Offset, mark: Self::Mark);

  /// An error of the grammar that a parse can go on after. `Err` ends the parse with it.
  fn error(&mut self, span: L::Span, error: E) -> Result<(), E>;

  /// The lexer refused `span`, or met a limit of its own there. `Err` ends the parse.
  fn lexer_error(&mut self, span: L::Span, error: LexErrorOf<'inp, L>) -> Result<(), E>;

  /// What a combinator found wrong with `span`. `Err` ends the parse.
  #[inline]
  fn problem<P: Problem>(&mut self, span: L::Span, problem: P) -> Result<(), E>
  where
    E: From<P>,
  {
    self.error(span, E::from(problem))
  }

  /// Something to say that is no error.
  #[inline]
  fn warning(&mut self, _: L::Span, _: E) -> Result<(), E> {
    Ok(())
  }

  /// A recovery passed over `tokens` tokens in `span`.
  #[inline]
  fn skipped(&mut self, _: L::Span, _tokens: usize) -> Result<(), E> {
    Ok(())
  }

  /// The parser is inside of a named part of the text, until [`exit_label`](Self::exit_label).
  #[inline(always)]
  fn enter_label(&mut self, _: &'static str) {}

  /// The innermost named part ends.
  #[inline(always)]
  fn exit_label(&mut self) {}

  /// The source of the parse. Told once, before the first item.
  #[inline(always)]
  fn bind(&mut self, _: &'inp L::Source) {}

  /// The token from `start` to `end` was taken.
  #[inline(always)]
  fn token(&mut self, _kind: KindOf<'inp, L>, _start: &L::Offset, _end: &L::Offset) {}

  /// The text from `start` to `end`, which the lexer refused, was passed after its error was told.
  #[inline(always)]
  fn refused(&mut self, _start: &L::Offset, _end: &L::Offset) {}
}

// What they are told is no part of a tree, so a text that is read again does no harm.
impl ReplaySafeEmitter for Fatal {}
impl ReplaySafeEmitter for Silent {}

impl<'inp, L, E, U> Emitter<'inp, L, E> for &mut U
where
  L: Lexer<'inp>,
  U: Emitter<'inp, L, E>,
{
  type Mark = U::Mark;

  #[inline(always)]
  fn mark(&mut self) -> U::Mark {
    (**self).mark()
  }

  #[inline(always)]
  fn rewind(&mut self, to: &L::Offset, mark: U::Mark) {
    (**self).rewind(to, mark);
  }

  #[inline(always)]
  fn error(&mut self, span: L::Span, error: E) -> Result<(), E> {
    (**self).error(span, error)
  }

  #[inline(always)]
  fn lexer_error(&mut self, span: L::Span, error: LexErrorOf<'inp, L>) -> Result<(), E> {
    (**self).lexer_error(span, error)
  }

  #[inline(always)]
  fn problem<P: Problem>(&mut self, span: L::Span, problem: P) -> Result<(), E>
  where
    E: From<P>,
  {
    (**self).problem(span, problem)
  }

  #[inline(always)]
  fn warning(&mut self, span: L::Span, warning: E) -> Result<(), E> {
    (**self).warning(span, warning)
  }

  #[inline(always)]
  fn skipped(&mut self, span: L::Span, tokens: usize) -> Result<(), E> {
    (**self).skipped(span, tokens)
  }

  #[inline(always)]
  fn enter_label(&mut self, label: &'static str) {
    (**self).enter_label(label);
  }

  #[inline(always)]
  fn exit_label(&mut self) {
    (**self).exit_label();
  }

  #[inline(always)]
  fn bind(&mut self, src: &'inp L::Source) {
    (**self).bind(src);
  }

  #[inline(always)]
  fn token(&mut self, kind: KindOf<'inp, L>, start: &L::Offset, end: &L::Offset) {
    (**self).token(kind, start, end);
  }

  #[inline(always)]
  fn refused(&mut self, start: &L::Offset, end: &L::Offset) {
    (**self).refused(start, end);
  }
}

/// Ends the parse at the first error.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Fatal;

impl<'inp, L, E> Emitter<'inp, L, E> for Fatal
where
  L: Lexer<'inp>,
  E: From<LexErrorOf<'inp, L>>,
{
  type Mark = ();

  #[inline(always)]
  fn mark(&mut self) {}

  #[inline(always)]
  fn rewind(&mut self, _: &L::Offset, (): ()) {}

  #[inline(always)]
  fn error(&mut self, _: L::Span, error: E) -> Result<(), E> {
    Err(error)
  }

  #[inline(always)]
  fn lexer_error(&mut self, _: L::Span, error: LexErrorOf<'inp, L>) -> Result<(), E> {
    Err(E::from(error))
  }
}

/// Passes over every error, and makes none of what the lexer and the combinators find.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Silent;

impl<'inp, L: Lexer<'inp>, E> Emitter<'inp, L, E> for Silent {
  type Mark = ();

  #[inline(always)]
  fn mark(&mut self) {}

  #[inline(always)]
  fn rewind(&mut self, _: &L::Offset, (): ()) {}

  #[inline(always)]
  fn error(&mut self, _: L::Span, _: E) -> Result<(), E> {
    Ok(())
  }

  #[inline(always)]
  fn lexer_error(&mut self, _: L::Span, _: LexErrorOf<'inp, L>) -> Result<(), E> {
    Ok(())
  }

  /// Not even converted.
  #[inline(always)]
  fn problem<P: Problem>(&mut self, _: L::Span, _: P) -> Result<(), E>
  where
    E: From<P>,
  {
    Ok(())
  }
}

/// Passes over every error, as [`Silent`] does.
impl<'inp, L: Lexer<'inp>, E> Emitter<'inp, L, E> for Ignored<()> {
  type Mark = ();

  #[inline(always)]
  fn mark(&mut self) {}

  #[inline(always)]
  fn rewind(&mut self, _: &L::Offset, (): ()) {}

  #[inline(always)]
  fn error(&mut self, _: L::Span, _: E) -> Result<(), E> {
    Ok(())
  }

  #[inline(always)]
  fn lexer_error(&mut self, _: L::Span, _: LexErrorOf<'inp, L>) -> Result<(), E> {
    Ok(())
  }

  /// Not even converted.
  #[inline(always)]
  fn problem<P: Problem>(&mut self, _: L::Span, _: P) -> Result<(), E>
  where
    E: From<P>,
  {
    Ok(())
  }
}

#[cfg(all(test, any(feature = "std", feature = "alloc")))]
mod tests;
