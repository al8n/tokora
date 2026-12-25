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

/// See [`ParseInput::boxed`].
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
#[derive(Debug, Clone, Copy)]
pub struct Boxed<P>(pub(in crate::next) P);

/// See [`ParseInput::boxed_in`].
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
#[derive(Debug, Clone, Copy)]
pub struct BoxedIn<P, A> {
  pub(in crate::next) parser: P,
  pub(in crate::next) alloc: A,
}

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
    let start = inp.begins_at()?;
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
    let start = inp.begins_at()?;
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
  F: FnMut(P::Output, ParseState<'_, 'inp, C>) -> PResult<'inp, U, C>,
{
  type Output = U;

  #[inline(always)]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, U, C> {
    let start = inp.begins_at()?;
    let out = self.parser.parse_input(inp)?;
    (self.f)(out, ParseState::new(inp, start))
  }
}

impl<'inp, C, P, U, F> TryParseInput<'inp, C> for AndThenWith<P, F>
where
  C: Context<'inp>,
  P: TryParseInput<'inp, C>,
  F: FnMut(P::Output, ParseState<'_, 'inp, C>) -> PResult<'inp, U, C>,
{
  type Output = U;

  #[inline(always)]
  fn try_parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, ParseAttempt<U>, C> {
    let start = inp.begins_at()?;
    let out = self.parser.try_parse_input(inp)?;
    out.and_then(|out| (self.f)(out, ParseState::new(inp, start)))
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
  F: FnMut(&P::Output, ParseState<'_, 'inp, C>) -> PResult<'inp, (), C>,
{
  type Output = P::Output;

  #[inline(always)]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, P::Output, C> {
    let start = inp.begins_at()?;
    let out = self.parser.parse_input(inp)?;
    (self.f)(&out, ParseState::new(inp, start))?;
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

#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<'inp, C, P> ParseInput<'inp, C> for Boxed<P>
where
  C: Context<'inp>,
  P: ParseInput<'inp, C>,
{
  type Output = std::boxed::Box<P::Output, C::Alloc>;

  #[inline(always)]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Self::Output, C> {
    let out = self.0.parse_input(inp)?;
    inp.boxed(out)
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<'inp, C, P> TryParseInput<'inp, C> for Boxed<P>
where
  C: Context<'inp>,
  P: TryParseInput<'inp, C>,
{
  type Output = std::boxed::Box<P::Output, C::Alloc>;

  #[inline(always)]
  fn try_parse_input(
    &mut self,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, ParseAttempt<Self::Output>, C> {
    Ok(match self.0.try_parse_input(inp)? {
      ParseAttempt::Accept(out) => ParseAttempt::Accept(inp.boxed(out)?),
      ParseAttempt::Decline => ParseAttempt::Decline,
    })
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<'inp, C, P, A> ParseInput<'inp, C> for BoxedIn<P, A>
where
  C: Context<'inp>,
  P: ParseInput<'inp, C>,
  A: core::alloc::Allocator + Clone,
{
  type Output = std::boxed::Box<P::Output, A>;

  #[inline(always)]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Self::Output, C> {
    let out = self.parser.parse_input(inp)?;
    inp.boxed_in(out, self.alloc.clone())
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<'inp, C, P, A> TryParseInput<'inp, C> for BoxedIn<P, A>
where
  C: Context<'inp>,
  P: TryParseInput<'inp, C>,
  A: core::alloc::Allocator + Clone,
{
  type Output = std::boxed::Box<P::Output, A>;

  #[inline(always)]
  fn try_parse_input(
    &mut self,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, ParseAttempt<Self::Output>, C> {
    Ok(match self.parser.try_parse_input(inp)? {
      ParseAttempt::Accept(out) => ParseAttempt::Accept(inp.boxed_in(out, self.alloc.clone())?),
      ParseAttempt::Decline => ParseAttempt::Decline,
    })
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
