//! Parsers: a function over the input, or a value made of others.
//!
//! ```ignore
//! fn pair<'inp, C: MyLang<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, (Name, Value), C> {
//!   name.then_ignore(expect(Colon)).then(value).parse_input(inp)
//! }
//! ```

mod run;
mod state;

pub use run::{parse, parse_with};
pub use state::ParseState;

pub use crate::parse::ParseAttempt;

use super::{
  combinator::{
    Accepted, AndThen, AndThenWith, ByRef, IgnoreThen, Ignored, InPlace, InSpan, InText, Labelled,
    Map, MapWith, Opt, Padded, PaddedLeft, PaddedRight, Then, ThenIgnore, ThenValue, Unwrapped,
    Validate, ValidateWith,
  },
  context::Context,
  failure::PResult,
  input::Input,
};

/// A parser over context `C`.
///
/// A function or a closure from `&mut Input<'inp, C>` to [`PResult`] is one, and so is each value
/// that the methods here make. The output is a type of the parser's, so nothing has to say it.
///
/// # A failure
///
/// An error and a stop leave the input where the parser stood then. Who wants to try something else
/// from the beginning puts the parser into [`Input::attempt_parse`].
pub trait ParseInput<'inp, C: Context<'inp>> {
  /// What it gives.
  type Output;

  /// Parses at the input's place.
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Self::Output, C>;

  /// Uses the parser and keeps it: `parser.by_ref().map(..)`.
  #[inline(always)]
  fn by_ref(&mut self) -> ByRef<'_, Self> {
    ByRef(self)
  }

  // ── the output ────────────────────────────────────────────────────────────────────────────────

  /// Changes the output.
  #[inline(always)]
  fn map<U, F>(self, f: F) -> Map<Self, F>
  where
    Self: Sized,
    F: FnMut(Self::Output) -> U,
  {
    Map { parser: self, f }
  }

  /// Changes the output, with a view of the place where the parser began: its span, its text, the
  /// emitter and the lexer's state.
  #[inline(always)]
  fn map_with<U, F>(self, f: F) -> MapWith<Self, F>
  where
    Self: Sized,
    F: FnMut(Self::Output, ParseState<'_, 'inp, C>) -> U,
  {
    MapWith { parser: self, f }
  }

  /// Changes the output, or fails with an error of the grammar.
  #[inline(always)]
  fn and_then<U, F>(self, f: F) -> AndThen<Self, F>
  where
    Self: Sized,
    F: FnMut(Self::Output) -> Result<U, C::Error>,
  {
    AndThen { parser: self, f }
  }

  /// [`and_then`](Self::and_then) with the view of [`map_with`](Self::map_with).
  #[inline(always)]
  fn and_then_with<U, F>(self, f: F) -> AndThenWith<Self, F>
  where
    Self: Sized,
    F: FnMut(Self::Output, ParseState<'_, 'inp, C>) -> Result<U, C::Error>,
  {
    AndThenWith { parser: self, f }
  }

  /// Changes the output, or fails: [`and_then`](Self::and_then) under the name that says why.
  #[inline(always)]
  fn filter_map<U, F>(self, f: F) -> AndThen<Self, F>
  where
    Self: Sized,
    F: FnMut(Self::Output) -> Result<U, C::Error>,
  {
    AndThen { parser: self, f }
  }

  /// [`filter_map`](Self::filter_map) with the view of [`map_with`](Self::map_with).
  #[inline(always)]
  fn filter_map_with<U, F>(self, f: F) -> AndThenWith<Self, F>
  where
    Self: Sized,
    F: FnMut(Self::Output, ParseState<'_, 'inp, C>) -> Result<U, C::Error>,
  {
    AndThenWith { parser: self, f }
  }

  /// Looks at the output, and fails if it is not right.
  #[inline(always)]
  fn validate<F>(self, f: F) -> Validate<Self, F>
  where
    Self: Sized,
    F: FnMut(&Self::Output) -> Result<(), C::Error>,
  {
    Validate { parser: self, f }
  }

  /// [`validate`](Self::validate) with the view of [`map_with`](Self::map_with).
  #[inline(always)]
  fn validate_with<F>(self, f: F) -> ValidateWith<Self, F>
  where
    Self: Sized,
    F: FnMut(&Self::Output, ParseState<'_, 'inp, C>) -> Result<(), C::Error>,
  {
    ValidateWith { parser: self, f }
  }

  /// [`validate`](Self::validate) under the name that says what for.
  #[inline(always)]
  fn filter<F>(self, f: F) -> Validate<Self, F>
  where
    Self: Sized,
    F: FnMut(&Self::Output) -> Result<(), C::Error>,
  {
    Validate { parser: self, f }
  }

  /// [`filter`](Self::filter) with the view of [`map_with`](Self::map_with).
  #[inline(always)]
  fn filter_with<F>(self, f: F) -> ValidateWith<Self, F>
  where
    Self: Sized,
    F: FnMut(&Self::Output, ParseState<'_, 'inp, C>) -> Result<(), C::Error>,
  {
    ValidateWith { parser: self, f }
  }

  /// Drops the output.
  #[inline(always)]
  fn ignored(self) -> Ignored<Self>
  where
    Self: Sized,
  {
    Ignored(self)
  }

  /// Unwraps an output that is always `Some`.
  ///
  /// # Panics
  ///
  /// The parser that this makes panics when the output is `None`.
  #[inline(always)]
  fn unwrap<T>(self) -> Unwrapped<Self>
  where
    Self: Sized + ParseInput<'inp, C, Output = Option<T>>,
  {
    Unwrapped(self)
  }

  // ── one after the other ───────────────────────────────────────────────────────────────────────

  /// Both, one after the other.
  #[inline(always)]
  fn then<P>(self, then: P) -> Then<Self, P>
  where
    Self: Sized,
    P: ParseInput<'inp, C>,
  {
    Then { first: self, then }
  }

  /// Both; keeps the first.
  #[inline(always)]
  fn then_ignore<P>(self, then: P) -> ThenIgnore<Self, P>
  where
    Self: Sized,
    P: ParseInput<'inp, C>,
  {
    ThenIgnore { first: self, then }
  }

  /// Both; keeps the second.
  #[inline(always)]
  fn ignore_then<P>(self, then: P) -> IgnoreThen<Self, P>
  where
    Self: Sized,
    P: ParseInput<'inp, C>,
  {
    IgnoreThen { first: self, then }
  }

  /// Gives what `value` gives in place of the output.
  #[inline(always)]
  fn then_value<U, F>(self, value: F) -> ThenValue<Self, F>
  where
    Self: Sized,
    F: FnMut() -> U,
  {
    ThenValue {
      parser: self,
      value,
    }
  }

  // ── the place ─────────────────────────────────────────────────────────────────────────────────

  /// The output with its span, from the first token that was taken to the last.
  #[inline(always)]
  fn spanned(self) -> InSpan<Self>
  where
    Self: Sized,
  {
    InSpan(self)
  }

  /// The output with its text, from the first token that was taken to the last.
  #[inline(always)]
  fn sliced(self) -> InText<Self>
  where
    Self: Sized,
  {
    InText(self)
  }

  /// The output with both.
  #[inline(always)]
  fn located(self) -> InPlace<Self>
  where
    Self: Sized,
  {
    InPlace(self)
  }

  /// Passes over trivia before and behind.
  #[inline(always)]
  fn padded(self) -> Padded<Self>
  where
    Self: Sized,
  {
    Padded(self)
  }

  /// Passes over trivia before.
  #[inline(always)]
  fn padded_left(self) -> PaddedLeft<Self>
  where
    Self: Sized,
  {
    PaddedLeft(self)
  }

  /// Passes over trivia behind.
  #[inline(always)]
  fn padded_right(self) -> PaddedRight<Self>
  where
    Self: Sized,
  {
    PaddedRight(self)
  }

  /// What is told while the parser runs is told inside of a part named `name`.
  #[inline(always)]
  fn labelled(self, name: &'static str) -> Labelled<Self>
  where
    Self: Sized,
  {
    Labelled { name, parser: self }
  }
}

impl<'inp, C, O, F> ParseInput<'inp, C> for F
where
  C: Context<'inp>,
  F: FnMut(&mut Input<'inp, C>) -> PResult<'inp, O, C>,
{
  type Output = O;

  #[inline(always)]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, O, C> {
    self(inp)
  }
}

/// A parser that may decline: then it took nothing, and something else may be tried.
///
/// A function or a closure that gives a [`ParseAttempt`] is one.
///
/// # What it means to decline
///
/// [`ParseAttempt::Decline`] says that what the parser is for is not here, and that the input stands
/// where it stood. It is no failure: an error says that it is here and is broken, and a stop says
/// that nobody can tell.
pub trait TryParseInput<'inp, C: Context<'inp>> {
  /// What it gives.
  type Output;

  /// Parses at the input's place, or declines and leaves it there.
  fn try_parse_input(
    &mut self,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, ParseAttempt<Self::Output>, C>;

  /// A parser that always gives something: `Some` output, or `None` where this one declines.
  #[inline(always)]
  fn opt(self) -> Opt<Self>
  where
    Self: Sized,
  {
    Opt(self)
  }

  /// A parser that always gives something: the [`ParseAttempt`] itself.
  #[inline(always)]
  fn accepted(self) -> Accepted<Self>
  where
    Self: Sized,
  {
    Accepted(self)
  }
}

impl<'inp, C, O, F> TryParseInput<'inp, C> for F
where
  C: Context<'inp>,
  F: FnMut(&mut Input<'inp, C>) -> PResult<'inp, ParseAttempt<O>, C>,
{
  type Output = O;

  #[inline(always)]
  fn try_parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, ParseAttempt<O>, C> {
    self(inp)
  }
}
