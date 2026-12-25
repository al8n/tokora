//! Going on behind an error.
//!
//! What is recovered from is an error of the grammar. A stop passes through each of these: nothing
//! that a recovery could do lifts it.

use super::*;
use crate::{
  next::input::DelimClass,
  next::input::{Kind, Offset, Sp, Tok},
  span::Spanned,
};

/// What to do about an error, back where the parser began: see [`ParseInput::recover_with`].
///
/// A function `(&mut Input, error)` is one. A type of one's own can have a name and fields: a
/// strategy that a grammar keeps, and hands to many of its parsers.
pub trait RecoverInput<'inp, C: Context<'inp>, O> {
  /// Goes on, or fails for good.
  fn recover_input(&mut self, inp: &mut Input<'inp, C>, error: C::Error) -> PResult<'inp, O, C>;
}

impl<'inp, C, O, F> RecoverInput<'inp, C, O> for F
where
  C: Context<'inp>,
  F: FnMut(&mut Input<'inp, C>, C::Error) -> PResult<'inp, O, C>,
{
  #[inline(always)]
  fn recover_input(&mut self, inp: &mut Input<'inp, C>, error: C::Error) -> PResult<'inp, O, C> {
    self(inp, error)
  }
}

/// What to do about an error where the parser failed: see [`ParseInput::inplace_recover_with`].
///
/// A function `(&mut Input, start, error)` is one, where `start` is the place where the parser began.
pub trait InplaceRecoverInput<'inp, C: Context<'inp>, O> {
  /// Goes on, or fails for good.
  fn inplace_recover_input(
    &mut self,
    inp: &mut Input<'inp, C>,
    start: Offset<'inp, C>,
    error: C::Error,
  ) -> PResult<'inp, O, C>;
}

impl<'inp, C, O, F> InplaceRecoverInput<'inp, C, O> for F
where
  C: Context<'inp>,
  F: FnMut(&mut Input<'inp, C>, Offset<'inp, C>, C::Error) -> PResult<'inp, O, C>,
{
  #[inline(always)]
  fn inplace_recover_input(
    &mut self,
    inp: &mut Input<'inp, C>,
    start: Offset<'inp, C>,
    error: C::Error,
  ) -> PResult<'inp, O, C> {
    self(inp, start, error)
  }
}

/// See [`ParseInput::recover`].
#[derive(Debug, Clone, Copy)]
pub struct Recover<P, R> {
  pub(in crate::next) parser: P,
  pub(in crate::next) recovery: R,
}

/// See [`ParseInput::inplace_recover`].
#[derive(Debug, Clone, Copy)]
pub struct InplaceRecover<P, R> {
  pub(in crate::next) parser: P,
  pub(in crate::next) recovery: R,
}

/// See [`ParseInput::skip_then_retry`].
#[derive(Debug, Clone, Copy)]
pub struct SkipThenRetry<P, D, F> {
  pub(in crate::next) parser: P,
  pub(in crate::next) classifier: D,
  pub(in crate::next) stop: F,
}

/// `parser`, which goes back when it fails, and its error.
#[inline]
fn or_error<'inp, C, P>(
  parser: &mut P,
  inp: &mut Input<'inp, C>,
) -> PResult<'inp, Result<P::Output, C::Error>, C>
where
  C: Context<'inp>,
  P: ParseInput<'inp, C>,
{
  let mut branch = inp.begin();
  match parser.parse_input(&mut branch) {
    Ok(out) => {
      branch.commit();
      Ok(Ok(out))
    }
    Err(Failure::Error(error)) => {
      branch.rollback();
      Ok(Err(error))
    }
    Err(halt) => Err(halt),
  }
}

impl<'inp, C, P, R> ParseInput<'inp, C> for Recover<P, R>
where
  C: Context<'inp>,
  P: ParseInput<'inp, C>,
  R: RecoverInput<'inp, C, P::Output>,
{
  type Output = P::Output;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, P::Output, C> {
    match or_error(&mut self.parser, inp)? {
      Ok(out) => Ok(out),
      Err(error) => self.recovery.recover_input(inp, error),
    }
  }
}

impl<'inp, C, P, R> ParseInput<'inp, C> for InplaceRecover<P, R>
where
  C: Context<'inp>,
  P: ParseInput<'inp, C>,
  R: InplaceRecoverInput<'inp, C, P::Output>,
{
  type Output = P::Output;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, P::Output, C> {
    let start = inp.here()?;
    match self.parser.parse_input(inp) {
      Err(Failure::Error(error)) => self.recovery.inplace_recover_input(inp, start, error),
      out => out,
    }
  }
}

impl<'inp, C, P, D, F> ParseInput<'inp, C> for SkipThenRetry<P, D, F>
where
  C: Context<'inp>,
  P: ParseInput<'inp, C>,
  D: DelimClass<Kind<'inp, C>>,
  F: FnMut(Spanned<&Tok<'inp, C>, &Sp<'inp, C>>) -> bool,
{
  type Output = P::Output;

  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, P::Output, C> {
    let mut error = match or_error(&mut self.parser, inp)? {
      Ok(out) => return Ok(out),
      Err(error) => error,
    };
    loop {
      let before = inp.offset();
      let found = inp.sync_balanced(|kind: &_| self.classifier.classify(kind), &mut self.stop)?;
      if found.is_err() {
        return Err(Failure::Error(error));
      }
      let last = match or_error(&mut self.parser, inp)? {
        Ok(out) => return Ok(out),
        Err(last) => last,
      };
      if inp.offset() == before {
        // Nothing was passed over, so this was the same try at the same place.
        return Err(Failure::Error(error));
      }
      error = last;
      // The place to go on at is none: it goes too.
      if inp.next()?.is_none() {
        return Err(Failure::Error(error));
      }
    }
  }
}
