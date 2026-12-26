//! Going on behind an error.
//!
//! What is recovered from is an error of the grammar. A stop passes through each of these: nothing
//! that a recovery could do lifts it.

use super::*;
use crate::{
  input::DelimClass,
  input::{Kind, Offset, Sp, Tok},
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
  pub(crate) parser: P,
  pub(crate) recovery: R,
}

/// See [`ParseInput::inplace_recover`].
#[derive(Debug, Clone, Copy)]
pub struct InplaceRecover<P, R> {
  pub(crate) parser: P,
  pub(crate) recovery: R,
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
  pub(crate) parser: P,
  pub(crate) classifier: D,
  pub(crate) stop: F,
}

/// `parser`, which goes back when it fails with an error, and that error. At a limit of the lexer's what
/// that says is the failure, whatever the parser has made of it.
///
/// It is handed out behind the way back: what a branch was handed waits again once that has gone back, and
/// each call would give the error anew and never the stop.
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
      let limit = branch.which_limit();
      branch.rollback();
      match limit {
        Some(_) => Err(inp.fail()),
        None => Ok(Err(error)),
      }
    }
    Err(halt) => {
      // One that the emitter has raised goes back with the branch, and what it was told goes with it: it
      // would not know why the parse was stopped, and the next read would go on.
      if branch.is_stopped_by_the_emitter() {
        branch.commit();
      }
      Err(halt)
    }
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
    let before = inp.which_limit();
    match self.parser.parse_input(inp) {
      // The parser began at this limit, so what that says was given to somebody outside.
      Err(Failure::Error(_)) if before.is_some() && inp.which_limit() == before => Err(inp.fail()),
      Err(Failure::Error(error)) => match inp.limit_met() {
        Some(limit) => Err(limit),
        None => self.recovery.inplace_recover_input(inp, start, error),
      },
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
    // How much the tries have read, and how much they may. A try that reads far is paid for by what is
    // passed over behind it, so that all of them together cost a multiple of the text and no more.
    let mut allowed = RETRY_READS_AT_FIRST;
    let before = inp.reads();
    let mut error = match or_error(&mut self.parser, inp)? {
      Ok(out) => return Ok(out),
      Err(error) => error,
    };
    let mut read = inp.reads().wrapping_sub(before);
    loop {
      // The place here is none, so its token is passed over: what that opens is open.
      let found = inp.sync_balanced_from(&mut self.classifier, &mut self.stop, false)?;
      let Ok(hole) = found else {
        return Err(Failure::Error(error));
      };
      allowed += RETRY_READS_PER_TOKEN * hole.skipped() as u64;
      if read < allowed {
        let before = inp.reads();
        match or_error(&mut self.parser, inp)? {
          Ok(out) => return Ok(out),
          Err(last) => error = last,
        }
        read += inp.reads().wrapping_sub(before);
      }
    }
  }
}
