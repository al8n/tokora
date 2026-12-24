use core::fmt;

use super::*;
use crate::next::{
  emitter::Emitter,
  input::{Offset, Sp, State, Text},
  problem::Problem,
};

/// What a callback sees beside the output: the place where its parser began, the emitter, and the
/// lexer's state.
///
/// It takes no tokens. What it tells ends the parse if the emitter says so, by the `Err` that the
/// callback hands on.
pub struct ParseState<'a, 'inp, C: Context<'inp>> {
  inp: &'a mut Input<'inp, C>,
  start: Offset<'inp, C>,
}

impl<'a, 'inp, C: Context<'inp>> ParseState<'a, 'inp, C> {
  #[inline(always)]
  pub(in crate::next) const fn new(inp: &'a mut Input<'inp, C>, start: Offset<'inp, C>) -> Self {
    Self { inp, start }
  }

  /// From the first token that the parser took to the last. An empty one where it began, if it took
  /// none.
  #[inline]
  pub fn span(&self) -> Sp<'inp, C> {
    self.inp.since(self.start.clone())
  }

  /// The text of [`span`](Self::span).
  #[inline]
  pub fn text(&self) -> Text<'inp, C> {
    self.inp.text_since(&self.start)
  }

  /// What the emitter holds.
  #[inline]
  pub const fn emitter(&self) -> &C::Emitter {
    self.inp.emitter()
  }

  /// Tells an error that the parse can go on after.
  #[inline]
  pub fn emit(&mut self, span: Sp<'inp, C>, error: C::Error) -> Result<(), C::Error> {
    self.inp.emitter_mut().error(span, error)
  }

  /// Tells what is wrong with `span`.
  #[inline]
  pub fn problem<P: Problem>(&mut self, span: Sp<'inp, C>, problem: P) -> Result<(), C::Error>
  where
    C::Error: From<P>,
  {
    self.inp.emitter_mut().problem(span, problem)
  }

  /// Tells something that is no error.
  #[inline]
  pub fn warn(&mut self, span: Sp<'inp, C>, warning: C::Error) -> Result<(), C::Error> {
    self.inp.emitter_mut().warning(span, warning)
  }

  /// What is told from here on is told inside of a named part of the text.
  #[inline]
  pub fn enter_label(&mut self, label: &'static str) {
    self.inp.enter_label(label);
  }

  /// The innermost named part ends.
  #[inline]
  pub fn exit_label(&mut self) {
    self.inp.exit_label();
  }

  /// The lexer's state behind the last token taken.
  #[inline]
  pub const fn state(&self) -> &State<'inp, C> {
    self.inp.state()
  }

  /// That state, to be changed: see [`Input::set_state`].
  #[inline]
  pub fn state_mut(&mut self) -> &mut State<'inp, C> {
    self.inp.state_mut()
  }
}

impl<'inp, C: Context<'inp>> fmt::Debug for ParseState<'_, 'inp, C> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("ParseState")
      .field("input", &self.inp)
      .field("start", &self.start)
      .finish()
  }
}
