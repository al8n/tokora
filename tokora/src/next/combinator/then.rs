//! One parser after the other, and one that is borrowed.

use super::*;

/// See [`ParseInput::then`].
#[derive(Debug, Clone, Copy)]
pub struct Then<A, B> {
  pub(in crate::next) first: A,
  pub(in crate::next) then: B,
}

/// See [`ParseInput::then_ignore`].
#[derive(Debug, Clone, Copy)]
pub struct ThenIgnore<A, B> {
  pub(in crate::next) first: A,
  pub(in crate::next) then: B,
}

/// See [`ParseInput::ignore_then`].
#[derive(Debug, Clone, Copy)]
pub struct IgnoreThen<A, B> {
  pub(in crate::next) first: A,
  pub(in crate::next) then: B,
}

/// See [`ParseInput::then_value`].
#[derive(Debug, Clone, Copy)]
pub struct ThenValue<P, F> {
  pub(in crate::next) parser: P,
  pub(in crate::next) value: F,
}

/// See [`ParseInput::by_ref`].
#[derive(Debug)]
pub struct ByRef<'p, P: ?Sized>(pub(in crate::next) &'p mut P);

impl<'inp, C, A, B> ParseInput<'inp, C> for Then<A, B>
where
  C: Context<'inp>,
  A: ParseInput<'inp, C>,
  B: ParseInput<'inp, C>,
{
  type Output = (A::Output, B::Output);

  #[inline(always)]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Self::Output, C> {
    let first = self.first.parse_input(inp)?;
    let then = self.then.parse_input(inp)?;
    Ok((first, then))
  }
}

impl<'inp, C, A, B> ParseInput<'inp, C> for ThenIgnore<A, B>
where
  C: Context<'inp>,
  A: ParseInput<'inp, C>,
  B: ParseInput<'inp, C>,
{
  type Output = A::Output;

  #[inline(always)]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, A::Output, C> {
    let first = self.first.parse_input(inp)?;
    self.then.parse_input(inp)?;
    Ok(first)
  }
}

impl<'inp, C, A, B> ParseInput<'inp, C> for IgnoreThen<A, B>
where
  C: Context<'inp>,
  A: ParseInput<'inp, C>,
  B: ParseInput<'inp, C>,
{
  type Output = B::Output;

  #[inline(always)]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, B::Output, C> {
    self.first.parse_input(inp)?;
    self.then.parse_input(inp)
  }
}

impl<'inp, C, P, U, F> ParseInput<'inp, C> for ThenValue<P, F>
where
  C: Context<'inp>,
  P: ParseInput<'inp, C>,
  F: FnMut() -> U,
{
  type Output = U;

  #[inline(always)]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, U, C> {
    self.parser.parse_input(inp)?;
    Ok((self.value)())
  }
}

impl<'inp, C, P, U, F> TryParseInput<'inp, C> for ThenValue<P, F>
where
  C: Context<'inp>,
  P: TryParseInput<'inp, C>,
  F: FnMut() -> U,
{
  type Output = U;

  #[inline(always)]
  fn try_parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, ParseAttempt<U>, C> {
    let out = self.parser.try_parse_input(inp)?;
    Ok(out.map(|_| (self.value)()))
  }
}

impl<'inp, C, P> ParseInput<'inp, C> for ByRef<'_, P>
where
  C: Context<'inp>,
  P: ParseInput<'inp, C> + ?Sized,
{
  type Output = P::Output;

  #[inline(always)]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, P::Output, C> {
    self.0.parse_input(inp)
  }
}

impl<'inp, C, P> TryParseInput<'inp, C> for ByRef<'_, P>
where
  C: Context<'inp>,
  P: TryParseInput<'inp, C> + ?Sized,
{
  type Output = P::Output;

  #[inline(always)]
  fn try_parse_input(
    &mut self,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, ParseAttempt<P::Output>, C> {
    self.0.try_parse_input(inp)
  }
}
