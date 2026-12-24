//! Named parts of a text.

use super::*;

/// See [`ParseInput::labelled`].
#[derive(Debug, Clone, Copy)]
pub struct Labelled<P> {
  pub(in crate::next) name: &'static str,
  pub(in crate::next) parser: P,
}

/// What is told while `parser` runs is told inside of a part named `name`.
#[inline]
pub const fn labelled<P>(name: &'static str, parser: P) -> Labelled<P> {
  Labelled { name, parser }
}

/// The part ends on every way out.
struct Part<'a, 'inp, C: Context<'inp>>(&'a mut Input<'inp, C>);

impl<'a, 'inp, C: Context<'inp>> Part<'a, 'inp, C> {
  #[inline(always)]
  fn enter(inp: &'a mut Input<'inp, C>, name: &'static str) -> Self {
    inp.enter_label(name);
    Self(inp)
  }
}

impl<'inp, C: Context<'inp>> Drop for Part<'_, 'inp, C> {
  #[inline(always)]
  fn drop(&mut self) {
    self.0.exit_label();
  }
}

impl<'inp, C: Context<'inp>, P: ParseInput<'inp, C>> ParseInput<'inp, C> for Labelled<P> {
  type Output = P::Output;

  #[inline(always)]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, P::Output, C> {
    self.parser.parse_input(Part::enter(inp, self.name).0)
  }
}

impl<'inp, C: Context<'inp>, P: TryParseInput<'inp, C>> TryParseInput<'inp, C> for Labelled<P> {
  type Output = P::Output;

  #[inline(always)]
  fn try_parse_input(
    &mut self,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, ParseAttempt<P::Output>, C> {
    self.parser.try_parse_input(Part::enter(inp, self.name).0)
  }
}
