//! The place of an output, and the trivia around it.

use super::*;
use crate::{
  Token as _,
  next::{
    input::{Offset, Sp, Text},
    lexer::Lexer,
  },
  slice::Sliced,
  span::{Located, Spanned},
};

/// See [`ParseInput::spanned`].
#[derive(Debug, Clone, Copy)]
pub struct InSpan<P>(pub(in crate::next) P);

/// See [`ParseInput::spanned_padded`].
#[derive(Debug, Clone, Copy)]
pub struct InPadding<P>(pub(in crate::next) P);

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
        let $start = $inp.begins_at()?;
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
        let $start = $inp.begins_at()?;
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

/// The span from `start`, where the last token before the parser ended, to where the next token
/// starts, or the source ends.
#[inline]
fn with_blanks<'inp, C: Context<'inp>, O>(
  inp: &mut Input<'inp, C>,
  start: Offset<'inp, C>,
  out: O,
) -> PResult<'inp, Spanned<O, Sp<'inp, C>>, C> {
  // A look at the next token: it starts at the head's start, and so does the end of the source.
  inp.peek()?;
  let end = inp.end_of_source();
  let span = <C::Lexer as Lexer<'inp>>::span(inp.source(), start, end);
  Ok(Spanned::new(span, out))
}

impl<'inp, C: Context<'inp>, P: ParseInput<'inp, C>> ParseInput<'inp, C> for InPadding<P> {
  type Output = Spanned<P::Output, Sp<'inp, C>>;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Self::Output, C> {
    let start = inp.offset();
    let out = self.0.parse_input(inp)?;
    with_blanks(inp, start, out)
  }
}

impl<'inp, C: Context<'inp>, P: TryParseInput<'inp, C>> TryParseInput<'inp, C> for InPadding<P> {
  type Output = Spanned<P::Output, Sp<'inp, C>>;

  #[inline]
  fn try_parse_input(
    &mut self,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, ParseAttempt<Self::Output>, C> {
    let start = inp.offset();
    Ok(match self.0.try_parse_input(inp)? {
      ParseAttempt::Accept(out) => ParseAttempt::Accept(with_blanks(inp, start, out)?),
      ParseAttempt::Decline => ParseAttempt::Decline,
    })
  }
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
