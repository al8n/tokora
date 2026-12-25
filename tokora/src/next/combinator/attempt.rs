//! Parsers that may decline as parsers that do not, and those that take nothing.

use core::marker::PhantomData;

use super::*;

/// See [`TryParseInput::opt`].
#[derive(Debug, Clone, Copy)]
pub struct Opt<P>(pub(in crate::next) P);

/// See [`TryParseInput::accepted`].
#[derive(Debug, Clone, Copy)]
pub struct Accepted<P>(pub(in crate::next) P);

/// What it gives is changed inside of the attempt: a parser that only may decline has no
/// [`ParseInput::map`].
impl<P> Accepted<P> {
  /// Changes the output, if there is one.
  #[inline(always)]
  pub fn map<'inp, C, U, F>(self, f: F) -> Accepted<Map<P, F>>
  where
    C: Context<'inp>,
    P: TryParseInput<'inp, C>,
    F: FnMut(P::Output) -> U,
  {
    Accepted(Map { parser: self.0, f })
  }

  /// [`map`](Self::map) with the view of [`ParseInput::map_with`].
  #[inline(always)]
  pub fn map_with<'inp, C, U, F>(self, f: F) -> Accepted<MapWith<P, F>>
  where
    C: Context<'inp>,
    P: TryParseInput<'inp, C>,
    F: FnMut(P::Output, ParseState<'_, 'inp, C>) -> U,
  {
    Accepted(MapWith { parser: self.0, f })
  }

  /// Changes the output, if there is one, or fails.
  #[inline(always)]
  pub fn and_then<'inp, C, U, F>(self, f: F) -> Accepted<AndThen<P, F>>
  where
    C: Context<'inp>,
    P: TryParseInput<'inp, C>,
    F: FnMut(P::Output) -> Result<U, C::Error>,
  {
    Accepted(AndThen { parser: self.0, f })
  }

  /// The output in a box, if there is one: see [`ParseInput::boxed`].
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  #[inline(always)]
  pub fn boxed(self) -> Accepted<Boxed<P>> {
    Accepted(Boxed(self.0))
  }

  /// The output with its span.
  #[inline(always)]
  pub fn spanned(self) -> Accepted<InSpan<P>> {
    Accepted(InSpan(self.0))
  }

  /// The output with its text.
  #[inline(always)]
  pub fn sliced(self) -> Accepted<InText<P>> {
    Accepted(InText(self.0))
  }

  /// The output with both.
  #[inline(always)]
  pub fn located(self) -> Accepted<InPlace<P>> {
    Accepted(InPlace(self.0))
  }
}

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
#[derive(Debug)]
pub struct Empty<C>(PhantomData<fn(C)>);

copied! {
  [C] Empty<C> { 0 }
  [T, C] Todo<T, C> { 0 }
  [F, T, C] Fail<F, T, C> { _types, error: F }
  [F, T, C] FailWith<F, T, C> { _types, error: F }
}

/// Takes nothing, and gives `()`.
#[inline]
pub const fn empty<C>() -> Empty<C> {
  Empty(PhantomData)
}

impl<'inp, C: Context<'inp>> ParseInput<'inp, C> for Empty<C> {
  type Output = ();

  #[inline(always)]
  fn parse_input(&mut self, _: &mut Input<'inp, C>) -> PResult<'inp, (), C> {
    Ok(())
  }
}

/// See [`todo`].
#[derive(Debug)]
pub struct Todo<T, C>(PhantomData<fn(C) -> T>);

/// Stands for a parser that is not written yet.
///
/// # Panics
///
/// When it is asked to parse.
#[inline]
pub const fn todo<T, C>() -> Todo<T, C> {
  Todo(PhantomData)
}

impl<'inp, C: Context<'inp>, T> ParseInput<'inp, C> for Todo<T, C> {
  type Output = T;

  #[track_caller]
  fn parse_input(&mut self, _: &mut Input<'inp, C>) -> PResult<'inp, T, C> {
    todo!("this parser is not written yet")
  }
}

/// See [`fail`].
#[derive(Debug)]
pub struct Fail<F, T, C> {
  error: F,
  _types: PhantomData<fn(C) -> T>,
}

/// See [`fail_with`].
#[derive(Debug)]
pub struct FailWith<F, T, C> {
  error: F,
  _types: PhantomData<fn(C) -> T>,
}

/// Fails with what `error` gives.
#[inline]
pub const fn fail<'inp, F, T, C>(error: F) -> Fail<F, T, C>
where
  C: Context<'inp>,
  F: FnMut() -> C::Error,
{
  Fail {
    error,
    _types: PhantomData,
  }
}

/// Fails with what `error` makes of the place.
#[inline]
pub const fn fail_with<'inp, F, T, C>(error: F) -> FailWith<F, T, C>
where
  C: Context<'inp>,
  F: FnMut(ParseState<'_, 'inp, C>) -> C::Error,
{
  FailWith {
    error,
    _types: PhantomData,
  }
}

impl<'inp, C, F, T> ParseInput<'inp, C> for Fail<F, T, C>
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

impl<'inp, C, F, T> TryParseInput<'inp, C> for Fail<F, T, C>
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

impl<'inp, C, F, T> ParseInput<'inp, C> for FailWith<F, T, C>
where
  C: Context<'inp>,
  F: FnMut(ParseState<'_, 'inp, C>) -> C::Error,
{
  type Output = T;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, T, C> {
    // It says what is wrong with what stands here: so that has to be known.
    let start = inp.here()?;
    Err(Failure::Error((self.error)(ParseState::new(inp, start))))
  }
}

impl<'inp, C, F, T> TryParseInput<'inp, C> for FailWith<F, T, C>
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
