//! Several outputs of one parser made one, with no container between.
//!
//! An element that takes no token is folded once and ends the loop: it would come again for ever.

#[cfg(any(feature = "std", feature = "alloc"))]
use std::vec::Vec;

use super::*;
use crate::next::combinator::peek::{Action, Decide};

/// See [`TryParseInput::fold`].
#[derive(Debug, Clone, Copy)]
pub struct Fold<P, I, F> {
  pub(in crate::next) parser: P,
  pub(in crate::next) init: I,
  pub(in crate::next) f: F,
}

/// See [`TryParseInput::try_fold`].
#[derive(Debug, Clone, Copy)]
pub struct TryFold<P, I, F> {
  pub(in crate::next) parser: P,
  pub(in crate::next) init: I,
  pub(in crate::next) f: F,
}

/// See [`TryParseInput::try_fold_with`].
#[derive(Debug, Clone, Copy)]
pub struct TryFoldWith<P, I, F> {
  pub(in crate::next) parser: P,
  pub(in crate::next) init: I,
  pub(in crate::next) f: F,
}

/// See [`TryParseInput::rfold`].
#[cfg(any(feature = "std", feature = "alloc"))]
#[derive(Debug, Clone, Copy)]
pub struct RFold<P, I, F> {
  pub(in crate::next) parser: P,
  pub(in crate::next) init: I,
  pub(in crate::next) f: F,
}

/// A parser that runs as long as a look says so, as one that may decline: what the `*_while` folds
/// fold over.
#[derive(Debug, Clone, Copy)]
pub struct AsLong<P, D> {
  pub(in crate::next) parser: P,
  pub(in crate::next) decide: D,
}

impl<'inp, C, P, D> TryParseInput<'inp, C> for AsLong<P, D>
where
  C: Context<'inp>,
  P: ParseInput<'inp, C>,
  D: Decide<'inp, C>,
{
  type Output = P::Output;

  #[inline(always)]
  fn try_parse_input(
    &mut self,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, ParseAttempt<P::Output>, C> {
    match self.decide.decide(inp)? {
      Action::Continue => self.parser.parse_input(inp).map(ParseAttempt::Accept),
      Action::Stop => Ok(ParseAttempt::Decline),
    }
  }
}

/// Hands each output of `parser` to `f`, until the parser declines or takes nothing.
#[inline(always)]
fn each<'inp, C, P>(
  parser: &mut P,
  inp: &mut Input<'inp, C>,
  mut f: impl FnMut(P::Output, &mut Input<'inp, C>) -> PResult<'inp, (), C>,
) -> PResult<'inp, (), C>
where
  C: Context<'inp>,
  P: TryParseInput<'inp, C>,
{
  loop {
    let before = inp.step()?;
    let ParseAttempt::Accept(out) = parser.try_parse_input(inp)? else {
      inp.has_declined::<P>(&before);
      return Ok(());
    };
    let moved = inp.moved(&before);
    f(out, inp)?;
    if !moved {
      return Ok(());
    }
  }
}

impl<'inp, C, P, A, I, F> ParseInput<'inp, C> for Fold<P, I, F>
where
  C: Context<'inp>,
  P: TryParseInput<'inp, C>,
  I: FnMut() -> A,
  F: FnMut(A, P::Output) -> A,
{
  type Output = A;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, A, C> {
    let mut all = Some((self.init)());
    each(&mut self.parser, inp, |out, _| {
      all = all.take().map(|all| (self.f)(all, out));
      Ok(())
    })?;
    Ok(all.expect("put back each time"))
  }
}

impl<'inp, C, P, A, I, F> ParseInput<'inp, C> for TryFold<P, I, F>
where
  C: Context<'inp>,
  P: TryParseInput<'inp, C>,
  I: FnMut() -> A,
  F: FnMut(A, P::Output) -> Result<A, C::Error>,
{
  type Output = A;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, A, C> {
    let mut all = Some((self.init)());
    each(&mut self.parser, inp, |out, _| {
      if let Some(before) = all.take() {
        all = Some((self.f)(before, out).map_err(Failure::Error)?);
      }
      Ok(())
    })?;
    Ok(all.expect("put back each time"))
  }
}

impl<'inp, C, P, A, I, F> ParseInput<'inp, C> for TryFoldWith<P, I, F>
where
  C: Context<'inp>,
  P: TryParseInput<'inp, C>,
  I: FnMut() -> A,
  F: FnMut(A, P::Output, ParseState<'_, 'inp, C>) -> PResult<'inp, A, C>,
{
  type Output = A;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, A, C> {
    let mut all = (self.init)();
    loop {
      let (start, before) = inp.stand()?;
      let ParseAttempt::Accept(out) = self.parser.try_parse_input(inp)? else {
        inp.has_declined::<P>(&before);
        return Ok(all);
      };
      let moved = inp.moved(&before);
      all = (self.f)(all, out, ParseState::new(inp, start))?;
      if !moved {
        return Ok(all);
      }
    }
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl<'inp, C, P, A, I, F> ParseInput<'inp, C> for RFold<P, I, F>
where
  C: Context<'inp>,
  P: TryParseInput<'inp, C>,
  I: FnMut() -> A,
  F: FnMut(A, P::Output) -> A,
{
  type Output = A;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, A, C> {
    let mut outs = Vec::new_in(inp.alloc());
    each(&mut self.parser, inp, |out, inp| {
      inp.push_into(&mut outs, out)
    })?;
    Ok(outs.into_iter().rfold((self.init)(), &mut self.f))
  }
}
