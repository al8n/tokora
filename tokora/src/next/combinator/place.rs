//! The place of an output, and the trivia around it.

use super::*;
use crate::{
  Token as _,
  next::input::{Sp, Text},
  slice::Sliced,
  span::{Located, Spanned},
};

/// See [`ParseInput::spanned`].
#[derive(Debug, Clone, Copy)]
pub struct InSpan<P>(pub(in crate::next) P);

/// See [`ParseInput::sliced`].
#[derive(Debug, Clone, Copy)]
pub struct InText<P>(pub(in crate::next) P);

/// See [`ParseInput::located`].
#[derive(Debug, Clone, Copy)]
pub struct InPlace<P>(pub(in crate::next) P);

/// See [`ParseInput::padded`].
#[derive(Debug, Clone, Copy)]
pub struct Padded<P>(pub(in crate::next) P);

/// See [`ParseInput::padded_left`].
#[derive(Debug, Clone, Copy)]
pub struct PaddedLeft<P>(pub(in crate::next) P);

/// See [`ParseInput::padded_right`].
#[derive(Debug, Clone, Copy)]
pub struct PaddedRight<P>(pub(in crate::next) P);

macro_rules! places {
  ($($name:ident: $ty:ident<$($part:ident),+>, |$inp:ident, $start:ident| ($($make:expr),+);)+) => {$(
    impl<'inp, C: Context<'inp>, P: ParseInput<'inp, C>> ParseInput<'inp, C> for $name<P> {
      type Output = $ty<P::Output, $($part<'inp, C>),+>;

      #[inline(always)]
      fn parse_input(&mut self, $inp: &mut Input<'inp, C>) -> PResult<'inp, Self::Output, C> {
        let $start = $inp.here()?;
        let out = self.0.parse_input($inp)?;
        Ok($ty::new($($make),+, out))
      }
    }

    impl<'inp, C: Context<'inp>, P: TryParseInput<'inp, C>> TryParseInput<'inp, C> for $name<P> {
      type Output = $ty<P::Output, $($part<'inp, C>),+>;

      #[inline(always)]
      fn try_parse_input(
        &mut self,
        $inp: &mut Input<'inp, C>,
      ) -> PResult<'inp, ParseAttempt<Self::Output>, C> {
        let $start = $inp.here()?;
        let out = self.0.try_parse_input($inp)?;
        Ok(out.map(|out| $ty::new($($make),+, out)))
      }
    }
  )+};
}

places! {
  InSpan: Spanned<Sp>, |inp, start| (inp.since(start));
  InText: Sliced<Text>, |inp, start| (inp.text_since(&start));
  InPlace: Located<Sp, Text>, |inp, start| (inp.text_since(&start), inp.since(start));
}

#[inline]
fn pass_trivia<'inp, C: Context<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, (), C> {
  inp.skip_while(|token| token.data.is_trivia()).map(drop)
}

impl<'inp, C: Context<'inp>, P: ParseInput<'inp, C>> ParseInput<'inp, C> for Padded<P> {
  type Output = P::Output;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, P::Output, C> {
    pass_trivia(inp)?;
    let out = self.0.parse_input(inp)?;
    pass_trivia(inp)?;
    Ok(out)
  }
}

impl<'inp, C: Context<'inp>, P: ParseInput<'inp, C>> ParseInput<'inp, C> for PaddedLeft<P> {
  type Output = P::Output;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, P::Output, C> {
    pass_trivia(inp)?;
    self.0.parse_input(inp)
  }
}

impl<'inp, C: Context<'inp>, P: ParseInput<'inp, C>> ParseInput<'inp, C> for PaddedRight<P> {
  type Output = P::Output;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, P::Output, C> {
    let out = self.0.parse_input(inp)?;
    pass_trivia(inp)?;
    Ok(out)
  }
}
