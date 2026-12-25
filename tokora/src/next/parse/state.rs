use core::fmt;

use super::*;
use crate::next::{
  cst::EventMark,
  emitter::CstEmitter,
  failure::FailureOf,
  input::{Offset, Sp, State, Text},
  lexer::LexErrorOf,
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

  /// Tells an error of the lexer's type about `span`: see [`Input::lexer_error`].
  #[inline]
  pub fn lexer_error(
    &mut self,
    span: Sp<'inp, C>,
    error: LexErrorOf<'inp, C::Lexer>,
  ) -> PResult<'inp, (), C> {
    self.inp.lexer_error(span, error)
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

/// # Memory
///
/// As for the [input](Input::alloc).
impl<'inp, C: Context<'inp>> ParseState<'_, 'inp, C> {
  /// Where the parse takes its memory from.
  #[inline(always)]
  pub fn alloc(&self) -> C::Alloc {
    self.inp.alloc()
  }

  /// `value` in a box, or the parse stops: see [`Input::boxed`].
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  #[inline]
  pub fn boxed<T>(&mut self, value: T) -> PResult<'inp, std::boxed::Box<T, C::Alloc>, C> {
    self.inp.boxed(value)
  }

  /// A list with room for `n` items, or the parse stops: see [`Input::list_with_capacity`].
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  #[inline]
  pub fn list_with_capacity<T>(
    &mut self,
    n: usize,
  ) -> PResult<'inp, std::vec::Vec<T, C::Alloc>, C> {
    self.inp.list_with_capacity(n)
  }

  /// `item` behind the `items`, or the parse stops: see [`Input::push_into`].
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  #[inline]
  pub fn push_into<T, A>(
    &mut self,
    items: &mut std::vec::Vec<T, A>,
    item: T,
  ) -> PResult<'inp, (), C>
  where
    A: core::alloc::Allocator,
  {
    self.inp.push_into(items, item)
  }

  /// Stops the parse, since there is no memory for something: see [`Input::out_of_memory`].
  #[inline]
  pub fn out_of_memory(&mut self) -> FailureOf<'inp, C> {
    self.inp.out_of_memory()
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
