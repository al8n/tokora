use core::marker::PhantomData;

use super::{
  context::{Context, Kind, Sp, Src, State, Text, Tok},
  emitter::Problem,
  fail::{Fail, PResult},
  input::{Input, Limits},
};
use crate::{
  error::{UnexpectedEot, UnexpectedToken},
  parse::{Check, ParseAttempt},
  slice::Sliced,
  span::{Located, Spanned},
  utils::Expected,
};

/// A parser: a function over the input, or a value made of others.
pub trait ParseInput<'inp, C: Context<'inp>> {
  /// What it gives.
  type Output;

  /// Parses at the input's place.
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Self::Output, C>;

  /// Changes the output.
  #[inline(always)]
  fn map<O, F: FnMut(Self::Output) -> O>(self, f: F) -> Map<Self, F>
  where
    Self: Sized,
  {
    Map { parser: self, f }
  }
  /// Both, one after the other.
  #[inline(always)]
  fn then<P: ParseInput<'inp, C>>(self, then: P) -> Then<Self, P>
  where
    Self: Sized,
  {
    Then { first: self, then }
  }
  /// Both; keeps the first.
  #[inline(always)]
  fn then_ignore<P: ParseInput<'inp, C>>(self, then: P) -> ThenIgnore<Self, P>
  where
    Self: Sized,
  {
    ThenIgnore { first: self, then }
  }
  /// With the span from its first token to its last.
  #[inline(always)]
  fn spanned(self) -> InSpan<Self>
  where
    Self: Sized,
  {
    InSpan(self)
  }
  /// With the text from its first token to its last.
  #[inline(always)]
  fn sliced(self) -> InText<Self>
  where
    Self: Sized,
  {
    InText(self)
  }
  /// With both.
  #[inline(always)]
  fn located(self) -> InPlace<Self>
  where
    Self: Sized,
  {
    InPlace(self)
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

/// A parser that may decline without taking anything.
pub trait TryParseInput<'inp, C: Context<'inp>> {
  /// What it gives.
  type Output;

  /// Parses at the input's place, or declines and leaves it there.
  fn try_parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, ParseAttempt<Self::Output>, C>;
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

/// See [`ParseInput::map`].
#[derive(Debug, Clone, Copy)]
pub struct Map<P, F> {
  parser: P,
  f: F,
}
/// See [`ParseInput::then`].
#[derive(Debug, Clone, Copy)]
pub struct Then<A, B> {
  first: A,
  then: B,
}
/// See [`ParseInput::then_ignore`].
#[derive(Debug, Clone, Copy)]
pub struct ThenIgnore<A, B> {
  first: A,
  then: B,
}
/// See [`ParseInput::spanned`].
#[derive(Debug, Clone, Copy)]
pub struct InSpan<P>(P);
/// See [`ParseInput::sliced`].
#[derive(Debug, Clone, Copy)]
pub struct InText<P>(P);
/// See [`ParseInput::located`].
#[derive(Debug, Clone, Copy)]
pub struct InPlace<P>(P);

impl<'inp, C, P, O, F> ParseInput<'inp, C> for Map<P, F>
where
  C: Context<'inp>,
  P: ParseInput<'inp, C>,
  F: FnMut(P::Output) -> O,
{
  type Output = O;
  #[inline(always)]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, O, C> {
    let out = self.parser.parse_input(inp)?;
    Ok((self.f)(out))
  }
}
impl<'inp, C, P, O, F> TryParseInput<'inp, C> for Map<P, F>
where
  C: Context<'inp>,
  P: TryParseInput<'inp, C>,
  F: FnMut(P::Output) -> O,
{
  type Output = O;
  #[inline(always)]
  fn try_parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, ParseAttempt<O>, C> {
    let out = self.parser.try_parse_input(inp)?;
    Ok(out.map(&mut self.f))
  }
}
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
    Ok((first, self.then.parse_input(inp)?))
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
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Self::Output, C> {
    let first = self.first.parse_input(inp)?;
    self.then.parse_input(inp)?;
    Ok(first)
  }
}
impl<'inp, C: Context<'inp>, P: ParseInput<'inp, C>> ParseInput<'inp, C> for InSpan<P> {
  type Output = Spanned<P::Output, Sp<'inp, C>>;
  #[inline(always)]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Self::Output, C> {
    let start = inp.here()?;
    let out = self.0.parse_input(inp)?;
    Ok(Spanned::new(inp.since(start), out))
  }
}
impl<'inp, C: Context<'inp>, P: ParseInput<'inp, C>> ParseInput<'inp, C> for InText<P> {
  type Output = Sliced<P::Output, Text<'inp, C>>;
  #[inline(always)]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Self::Output, C> {
    let start = inp.here()?;
    let out = self.0.parse_input(inp)?;
    Ok(Sliced::new(inp.text_since(start), out))
  }
}
impl<'inp, C: Context<'inp>, P: ParseInput<'inp, C>> ParseInput<'inp, C> for InPlace<P> {
  type Output = Located<P::Output, Sp<'inp, C>, Text<'inp, C>>;
  #[inline(always)]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Self::Output, C> {
    let start = inp.here()?;
    let out = self.0.parse_input(inp)?;
    Ok(Located::new(inp.text_since(start), inp.since(start), out))
  }
}

/// One token that a classifier judges.
///
/// It names its context. A parser that is no function and holds none has to: `expect(..).spanned()`
/// would leave open which context is meant. What wraps another parser takes it from that one.
pub struct Expect<Is, C>(Is, PhantomData<fn(C)>);

/// The next token, if `is` accepts it; else an error that says what was expected.
#[inline]
pub const fn expect<Is, C>(is: Is) -> Expect<Is, C> {
  Expect(is, PhantomData)
}
impl<'inp, C, Is> ParseInput<'inp, C> for Expect<Is, C>
where
  C: Context<'inp>,
  Is: Check<Tok<'inp, C>, Result<(), Expected<'inp, Kind<'inp, C>>>>,
{
  type Output = Tok<'inp, C>;
  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Self::Output, C> {
    match inp.next()? {
      None => Err(Fail::new(Problem::UnexpectedEnd(UnexpectedEot::eot_of(inp.offset())))),
      Some(token) => match self.0.check(&token.data) {
        Ok(()) => Ok(token.data),
        Err(expected) => Err(Fail::new(Problem::UnexpectedToken(
          UnexpectedToken::with_expected_of(token.span, expected).with_found(token.data),
        ))),
      },
    }
  }
}

/// One token that a classifier takes or leaves.
pub struct TryExpect<Is, C>(Is, PhantomData<fn(C)>);

/// The next token, if `is` accepts it.
#[inline]
pub const fn try_expect<Is, C>(is: Is) -> TryExpect<Is, C> {
  TryExpect(is, PhantomData)
}
impl<'inp, C, Is> TryParseInput<'inp, C> for TryExpect<Is, C>
where
  C: Context<'inp>,
  Is: Check<Tok<'inp, C>>,
{
  type Output = Tok<'inp, C>;
  #[inline]
  fn try_parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, ParseAttempt<Self::Output>, C> {
    Ok(inp.try_expect(|token| self.0.check(token.data))?.map(|token| token.data).into())
  }
}

/// Runs `parser` over `src` in the context `C`, whose emitter needs no setting up.
#[inline]
pub fn parse<'inp, C, P>(mut parser: P, src: &'inp Src<'inp, C>) -> PResult<'inp, P::Output, C>
where
  C: Context<'inp, Emitter: Default>,
  State<'inp, C>: Default,
  P: ParseInput<'inp, C>,
{
  parser.parse_input(&mut Input::new(src, C::Emitter::default()))
}

/// Runs `parser` over `src` from a state, with an emitter and within limits.
#[inline]
pub fn parse_with<'inp, C, P>(
  mut parser: P,
  src: &'inp Src<'inp, C>,
  state: State<'inp, C>,
  emitter: C::Emitter,
  limits: Limits,
) -> (PResult<'inp, P::Output, C>, C::Emitter)
where
  C: Context<'inp>,
  P: ParseInput<'inp, C>,
{
  let mut input = Input::with(src, state, emitter, limits);
  let out = parser.parse_input(&mut input);
  (out, input.into_emitter())
}

/// Changes what a parser that may decline gives.
#[inline]
pub const fn try_map<P, F>(parser: P, f: F) -> Map<P, F> {
  Map { parser, f }
}
