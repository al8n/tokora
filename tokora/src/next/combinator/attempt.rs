//! Parsers that may decline as parsers that do not, and those that take nothing.

use core::marker::PhantomData;

use super::*;

/// See [`TryParseInput::opt`].
#[derive(Debug, Clone, Copy)]
pub struct Opt<P>(pub(in crate::next) P);

/// See [`TryParseInput::accepted`].
#[derive(Debug, Clone, Copy)]
pub struct Accepted<P>(pub(in crate::next) P);

/// `Some` output of `parser`, or `None` where it declines.
#[inline]
pub const fn opt<P>(parser: P) -> Opt<P> {
  Opt(parser)
}

impl<'inp, C: Context<'inp>, P: TryParseInput<'inp, C>> ParseInput<'inp, C> for Opt<P> {
  type Output = Option<P::Output>;

  #[inline(always)]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Self::Output, C> {
    self.0.try_parse_input(inp).map(ParseAttempt::into_option)
  }
}

impl<'inp, C: Context<'inp>, P: TryParseInput<'inp, C>> ParseInput<'inp, C> for Accepted<P> {
  type Output = ParseAttempt<P::Output>;

  #[inline(always)]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Self::Output, C> {
    self.0.try_parse_input(inp)
  }
}

impl<'inp, C: Context<'inp>, P: TryParseInput<'inp, C>> TryParseInput<'inp, C> for Accepted<P> {
  type Output = P::Output;

  #[inline(always)]
  fn try_parse_input(
    &mut self,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, ParseAttempt<P::Output>, C> {
    self.0.try_parse_input(inp)
  }
}

/// See [`empty`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Empty;

/// Takes nothing, and gives `()`.
#[inline]
pub const fn empty() -> Empty {
  Empty
}

impl<'inp, C: Context<'inp>> ParseInput<'inp, C> for Empty {
  type Output = ();

  #[inline(always)]
  fn parse_input(&mut self, _: &mut Input<'inp, C>) -> PResult<'inp, (), C> {
    Ok(())
  }
}

/// See [`todo`].
#[derive(Debug, Clone, Copy)]
pub struct Todo<T>(PhantomData<fn() -> T>);

/// Stands for a parser that is not written yet.
///
/// # Panics
///
/// When it is asked to parse.
#[inline]
pub const fn todo<T>() -> Todo<T> {
  Todo(PhantomData)
}

impl<'inp, C: Context<'inp>, T> ParseInput<'inp, C> for Todo<T> {
  type Output = T;

  #[track_caller]
  fn parse_input(&mut self, _: &mut Input<'inp, C>) -> PResult<'inp, T, C> {
    todo!("this parser is not written yet")
  }
}

/// See [`fail`].
#[derive(Debug, Clone, Copy)]
pub struct Fail<F, T> {
  error: F,
  _out: PhantomData<fn() -> T>,
}

/// See [`fail_with`].
#[derive(Debug, Clone, Copy)]
pub struct FailWith<F, T> {
  error: F,
  _out: PhantomData<fn() -> T>,
}

/// Fails with what `error` gives.
#[inline]
pub const fn fail<F, T>(error: F) -> Fail<F, T> {
  Fail {
    error,
    _out: PhantomData,
  }
}

/// Fails with what `error` makes of the place.
#[inline]
pub const fn fail_with<F, T>(error: F) -> FailWith<F, T> {
  FailWith {
    error,
    _out: PhantomData,
  }
}

impl<'inp, C, F, T> ParseInput<'inp, C> for Fail<F, T>
where
  C: Context<'inp>,
  F: FnMut() -> C::Error,
{
  type Output = T;

  #[inline]
  fn parse_input(&mut self, _: &mut Input<'inp, C>) -> PResult<'inp, T, C> {
    Err(Failure::Error((self.error)()))
  }
}

impl<'inp, C, F, T> TryParseInput<'inp, C> for Fail<F, T>
where
  C: Context<'inp>,
  F: FnMut() -> C::Error,
{
  type Output = T;

  #[inline]
  fn try_parse_input(&mut self, _: &mut Input<'inp, C>) -> PResult<'inp, ParseAttempt<T>, C> {
    Err(Failure::Error((self.error)()))
  }
}

impl<'inp, C, F, T> ParseInput<'inp, C> for FailWith<F, T>
where
  C: Context<'inp>,
  F: FnMut(ParseState<'_, 'inp, C>) -> C::Error,
{
  type Output = T;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, T, C> {
    let start = inp.here()?;
    Err(Failure::Error((self.error)(ParseState::new(inp, start))))
  }
}

impl<'inp, C, F, T> TryParseInput<'inp, C> for FailWith<F, T>
where
  C: Context<'inp>,
  F: FnMut(ParseState<'_, 'inp, C>) -> C::Error,
{
  type Output = T;

  #[inline]
  fn try_parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, ParseAttempt<T>, C> {
    self.parse_input(inp).map(ParseAttempt::Accept)
  }
}
