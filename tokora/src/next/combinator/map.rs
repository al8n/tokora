//! What changes an output or looks at it.

use super::*;

/// See [`ParseInput::map`].
#[derive(Debug, Clone, Copy)]
pub struct Map<P, F> {
  pub(in crate::next) parser: P,
  pub(in crate::next) f: F,
}

/// See [`ParseInput::map_with`].
#[derive(Debug, Clone, Copy)]
pub struct MapWith<P, F> {
  pub(in crate::next) parser: P,
  pub(in crate::next) f: F,
}

/// See [`ParseInput::and_then`] and [`ParseInput::filter_map`].
#[derive(Debug, Clone, Copy)]
pub struct AndThen<P, F> {
  pub(in crate::next) parser: P,
  pub(in crate::next) f: F,
}

/// See [`ParseInput::and_then_with`] and [`ParseInput::filter_map_with`].
#[derive(Debug, Clone, Copy)]
pub struct AndThenWith<P, F> {
  pub(in crate::next) parser: P,
  pub(in crate::next) f: F,
}

/// See [`ParseInput::validate`] and [`ParseInput::filter`].
#[derive(Debug, Clone, Copy)]
pub struct Validate<P, F> {
  pub(in crate::next) parser: P,
  pub(in crate::next) f: F,
}

/// See [`ParseInput::validate_with`] and [`ParseInput::filter_with`].
#[derive(Debug, Clone, Copy)]
pub struct ValidateWith<P, F> {
  pub(in crate::next) parser: P,
  pub(in crate::next) f: F,
}

/// See [`ParseInput::ignored`].
#[derive(Debug, Clone, Copy)]
pub struct Ignored<P>(pub(in crate::next) P);

/// See [`ParseInput::unwrap`].
#[derive(Debug, Clone, Copy)]
pub struct Unwrapped<P>(pub(in crate::next) P);

impl<'inp, C, P, U, F> ParseInput<'inp, C> for Map<P, F>
where
  C: Context<'inp>,
  P: ParseInput<'inp, C>,
  F: FnMut(P::Output) -> U,
{
  type Output = U;

  #[inline(always)]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, U, C> {
    let out = self.parser.parse_input(inp)?;
    Ok((self.f)(out))
  }
}

impl<'inp, C, P, U, F> TryParseInput<'inp, C> for Map<P, F>
where
  C: Context<'inp>,
  P: TryParseInput<'inp, C>,
  F: FnMut(P::Output) -> U,
{
  type Output = U;

  #[inline(always)]
  fn try_parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, ParseAttempt<U>, C> {
    let out = self.parser.try_parse_input(inp)?;
    Ok(out.map(&mut self.f))
  }
}

impl<'inp, C, P, U, F> ParseInput<'inp, C> for MapWith<P, F>
where
  C: Context<'inp>,
  P: ParseInput<'inp, C>,
  F: FnMut(P::Output, ParseState<'_, 'inp, C>) -> U,
{
  type Output = U;

  #[inline(always)]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, U, C> {
    let start = inp.here()?;
    let out = self.parser.parse_input(inp)?;
    Ok((self.f)(out, ParseState::new(inp, start)))
  }
}

impl<'inp, C, P, U, F> TryParseInput<'inp, C> for MapWith<P, F>
where
  C: Context<'inp>,
  P: TryParseInput<'inp, C>,
  F: FnMut(P::Output, ParseState<'_, 'inp, C>) -> U,
{
  type Output = U;

  #[inline(always)]
  fn try_parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, ParseAttempt<U>, C> {
    let start = inp.here()?;
    let out = self.parser.try_parse_input(inp)?;
    Ok(out.map(|out| (self.f)(out, ParseState::new(inp, start))))
  }
}

impl<'inp, C, P, U, F> ParseInput<'inp, C> for AndThen<P, F>
where
  C: Context<'inp>,
  P: ParseInput<'inp, C>,
  F: FnMut(P::Output) -> Result<U, C::Error>,
{
  type Output = U;

  #[inline(always)]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, U, C> {
    let out = self.parser.parse_input(inp)?;
    (self.f)(out).map_err(Failure::Error)
  }
}

impl<'inp, C, P, U, F> TryParseInput<'inp, C> for AndThen<P, F>
where
  C: Context<'inp>,
  P: TryParseInput<'inp, C>,
  F: FnMut(P::Output) -> Result<U, C::Error>,
{
  type Output = U;

  #[inline(always)]
  fn try_parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, ParseAttempt<U>, C> {
    let out = self.parser.try_parse_input(inp)?;
    out.and_then(&mut self.f).map_err(Failure::Error)
  }
}

impl<'inp, C, P, U, F> ParseInput<'inp, C> for AndThenWith<P, F>
where
  C: Context<'inp>,
  P: ParseInput<'inp, C>,
  F: FnMut(P::Output, ParseState<'_, 'inp, C>) -> Result<U, C::Error>,
{
  type Output = U;

  #[inline(always)]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, U, C> {
    let start = inp.here()?;
    let out = self.parser.parse_input(inp)?;
    (self.f)(out, ParseState::new(inp, start)).map_err(Failure::Error)
  }
}

impl<'inp, C, P, U, F> TryParseInput<'inp, C> for AndThenWith<P, F>
where
  C: Context<'inp>,
  P: TryParseInput<'inp, C>,
  F: FnMut(P::Output, ParseState<'_, 'inp, C>) -> Result<U, C::Error>,
{
  type Output = U;

  #[inline(always)]
  fn try_parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, ParseAttempt<U>, C> {
    let start = inp.here()?;
    let out = self.parser.try_parse_input(inp)?;
    let out = out.and_then(|out| (self.f)(out, ParseState::new(inp, start)));
    out.map_err(Failure::Error)
  }
}

impl<'inp, C, P, F> ParseInput<'inp, C> for Validate<P, F>
where
  C: Context<'inp>,
  P: ParseInput<'inp, C>,
  F: FnMut(&P::Output) -> Result<(), C::Error>,
{
  type Output = P::Output;

  #[inline(always)]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, P::Output, C> {
    let out = self.parser.parse_input(inp)?;
    (self.f)(&out).map_err(Failure::Error)?;
    Ok(out)
  }
}

impl<'inp, C, P, F> ParseInput<'inp, C> for ValidateWith<P, F>
where
  C: Context<'inp>,
  P: ParseInput<'inp, C>,
  F: FnMut(&P::Output, ParseState<'_, 'inp, C>) -> Result<(), C::Error>,
{
  type Output = P::Output;

  #[inline(always)]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, P::Output, C> {
    let start = inp.here()?;
    let out = self.parser.parse_input(inp)?;
    (self.f)(&out, ParseState::new(inp, start)).map_err(Failure::Error)?;
    Ok(out)
  }
}

impl<'inp, C: Context<'inp>, P: ParseInput<'inp, C>> ParseInput<'inp, C> for Ignored<P> {
  type Output = ();

  #[inline(always)]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, (), C> {
    self.0.parse_input(inp).map(drop)
  }
}

impl<'inp, C, P, T> ParseInput<'inp, C> for Unwrapped<P>
where
  C: Context<'inp>,
  P: ParseInput<'inp, C, Output = Option<T>>,
{
  type Output = T;

  #[inline(always)]
  #[track_caller]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, T, C> {
    let out = self.0.parse_input(inp)?;
    Ok(out.expect("`unwrap` over a parser that gave `None`"))
  }
}
