use super::*;
use crate::next::{
  emitter::Emitter,
  lexer::{LexErrorOf, Lexer},
};

impl<'inp, L, S, Error, Lang> Emitter<'inp, L, Error> for Verbose<Error, S, Lang>
where
  L: Lexer<'inp, Span = S>,
  Lang: ?Sized,
  S: Ord + Clone,
  Error: From<LexErrorOf<'inp, L>>,
{
  /// How many records are kept, plus how many errors were refused past the ceiling.
  type Mark = u64;

  #[inline(always)]
  fn mark(&mut self) -> u64 {
    self.store.mark()
  }

  /// Drops the records made after `mark`, newest first. It goes by their order and not by places, so
  /// an error that stands at the same offset and was told before the mark stays.
  #[inline(always)]
  fn rewind(&mut self, _: &L::Offset, mark: u64) {
    self.store.rewind_to(mark);
  }

  #[inline(always)]
  fn error(&mut self, span: S, error: Error) -> Result<(), Error> {
    self.record(span, error);
    Ok(())
  }

  #[inline(always)]
  fn lexer_error(&mut self, span: S, error: LexErrorOf<'inp, L>) -> Result<(), Error> {
    self.record(span, Error::from(error));
    Ok(())
  }

  #[inline(always)]
  fn warning(&mut self, span: S, warning: Error) -> Result<(), Error> {
    self.record_warning(span, warning);
    Ok(())
  }

  #[inline(always)]
  fn skipped(&mut self, span: S, tokens: usize) -> Result<(), Error> {
    self.record_hole(span, tokens);
    Ok(())
  }

  #[inline(always)]
  fn enter_label(&mut self, label: &'static str) {
    self.store.enter_label(label);
  }

  #[inline(always)]
  fn exit_label(&mut self) {
    self.store.exit_label();
  }
}
