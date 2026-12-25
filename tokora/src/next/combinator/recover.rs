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

/// So many items may the tries of a [`skip_then_retry`](ParseInput::skip_then_retry) read together for
/// each token that was passed over, beside [`RETRY_READS_AT_FIRST`].
pub const RETRY_READS_PER_TOKEN: u64 = 8;

/// So many items may the tries of a [`skip_then_retry`](ParseInput::skip_then_retry) read together
/// before anything was passed over.
pub const RETRY_READS_AT_FIRST: u64 = 1024;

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
    let start = inp.begins_at()?;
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
    // How much the tries have read, and how much they may. A try that reads far is paid for by what is
    // passed over behind it, so that all of them together cost a multiple of the text and no more.
    let (mut read, mut allowed) = (0_u64, RETRY_READS_AT_FIRST);
    let mut was_tried_here = true;
    loop {
      let found = inp.sync_balanced(|kind: &_| self.classifier.classify(kind), &mut self.stop)?;
      let Ok(hole) = found else {
        return Err(Failure::Error(error));
      };
      allowed += RETRY_READS_PER_TOKEN * hole.skipped() as u64;
      was_tried_here &= hole.skipped() == 0;
      if !was_tried_here && read < allowed {
        let before = inp.reads();
        match or_error(&mut self.parser, inp)? {
          Ok(out) => return Ok(out),
          Err(last) => error = last,
        }
        read += inp.reads().wrapping_sub(before);
      }
      // The place to go on at is none: it goes too.
      if inp.next()?.is_none() {
        return Err(Failure::Error(error));
      }
      allowed += RETRY_READS_PER_TOKEN;
      was_tried_here = false;
    }
  }
}
