use core::fmt;

use super::*;
use crate::next::{
  cst::EventMark,
  emitter::CstEmitter,
  input::{Offset, Sp, State, Text},
  problem::Problem,
};

/// What a callback sees beside the output: the place where its parser began, the emitter, and the
/// lexer's state.
///
/// It takes no tokens. What it tells ends the parse if the emitter says so, by the `Err` that the
/// callback hands on. A callback that gives a plain value, as that of
/// [`map_with`](ParseInput::map_with), can hand none on, and is no place to tell from. If the emitter
/// [stops](crate::next::Halt) the parse, the next read gives the stop in any case.
///
/// A parser that is a function makes one with [`Input::parse_state`], for a helper that may read and
/// tell, and may not move the input.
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
  pub fn emit(&mut self, span: Sp<'inp, C>, error: C::Error) -> PResult<'inp, (), C> {
    self.inp.emit(span, error)
  }

  /// Tells what is wrong with `span`.
  #[inline]
  pub fn problem<P>(&mut self, span: Sp<'inp, C>, problem: P) -> PResult<'inp, (), C>
  where
    P: Problem<'inp, C::Lexer>,
    C::Error: From<P>,
  {
    self.inp.problem(span, problem)
  }

  /// Tells something that is no error.
  #[inline]
  pub fn warn(&mut self, span: Sp<'inp, C>, warning: C::Error) -> PResult<'inp, (), C> {
    self.inp.warn(span, warning)
  }

  /// Tells that `tokens` tokens in `span` were passed over: see [`Input::skipped`].
  #[inline]
  pub fn skipped(&mut self, span: Sp<'inp, C>, tokens: usize) -> PResult<'inp, (), C> {
    self.inp.skipped(span, tokens)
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

/// # Nodes of a tree
///
/// As for the [input](Input::cst_start).
impl<'inp, C> ParseState<'_, 'inp, C>
where
  C: Context<'inp>,
  C::Emitter: CstEmitter<'inp, C::Lexer, C::Error>,
{
  /// A node of `kind` begins.
  #[inline(always)]
  pub fn cst_start(&mut self, kind: u16) -> EventMark {
    self.inp.cst_start(kind)
  }

  /// The innermost node ends, which has this kind.
  #[inline(always)]
  pub fn cst_finish(&mut self, kind: u16) {
    self.inp.cst_finish(kind);
  }

  /// The node that began at `mark` was none.
  #[inline(always)]
  pub fn cst_demote(&mut self, mark: EventMark, kind: u16) {
    self.inp.cst_demote(mark, kind);
  }

  /// A node may begin here.
  #[inline(always)]
  pub fn cst_mark(&mut self) -> EventMark {
    self.inp.cst_mark()
  }

  /// A node of `kind` began at `mark`, around all that came since.
  #[inline(always)]
  pub fn cst_start_at(&mut self, mark: EventMark, kind: u16) {
    self.inp.cst_start_at(mark, kind);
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
