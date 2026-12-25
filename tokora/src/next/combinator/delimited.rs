//! What stands between two marks.

use core::marker::PhantomData;

use super::*;
use crate::{
  error::Unclosed,
  next::{
    input::{Offset, Sp, Tok},
    problem::{UnclosedOf, UnexpectedEndOf, UnexpectedTokenOf},
    punct::{Pair, Punct},
  },
  punct::{Angle, Brace, Bracket, Paren},
  span::Spanned,
  utils::Delimited,
};

/// See [`delimited()`].
#[derive(Debug)]
pub struct Between<D, P> {
  inner: P,
  _pair: PhantomData<fn(D)>,
}

copied! { [D, P] Between<D, P> { _pair, inner: P } }

/// `inner` between the marks of pair `D`: `delimited::<Paren, _>(value)`. Gives both marks with
/// their spans, the output between them, and the span of the whole.
///
/// - The opening mark is not there: an error. As a parser that may decline, it declines.
/// - Another token stands where the closing mark is wanted: an [`UnexpectedToken`](crate::error::UnexpectedToken) is told, and if
///   the emitter goes on, so does the parse: the token stays, and the closing mark has an empty span
///   in front of it.
/// - The text ends there: an [`Unclosed`] at the opening mark is told, and the same holds.
///
/// A grammar whose `inner` comes back here calls itself as deeply as the text says. It counts the level
/// itself, with [`Input::descend`]: `delimited::<Paren, _>(|inp: &mut _| inp.descend(value))`.
#[inline]
pub const fn delimited<D, P>(inner: P) -> Between<D, P> {
  Between {
    inner,
    _pair: PhantomData,
  }
}

/// [`delimited()`] if its opening mark is there: `Some` of it, or `None`. Behind the opening mark it
/// does not decline any more.
#[inline]
pub const fn try_delimited<D, P>(inner: P) -> Opt<Between<D, P>> {
  Opt(delimited(inner))
}

macro_rules! named {
  ($($open:literal $close:literal: $name:ident $try_name:ident $pair:ident;)+) => {$(
    #[doc = concat!("`inner` between `", $open, "` and `", $close, "`: see [`delimited()`].")]
    #[inline]
    pub const fn $name<P>(inner: P) -> Between<$pair, P> {
      delimited(inner)
    }

    #[doc = concat!("`inner` between `", $open, "` and `", $close, "`, if the first is there: see [`try_delimited()`].")]
    #[inline]
    pub const fn $try_name<P>(inner: P) -> Opt<Between<$pair, P>> {
      try_delimited(inner)
    }
  )+};
}

named! {
  "(" ")": parens try_parens Paren;
  "[" "]": brackets try_brackets Bracket;
  "{" "}": braces try_braces Brace;
  "<" ">": angles try_angles Angle;
}

type Mark<'inp, C, P> =
  <P as Punct<'inp, Tok<'inp, C>>>::At<Sp<'inp, C>, <C as Context<'inp>>::Lang>;
type OpenOf<'inp, C, D> = Mark<'inp, C, <D as Pair<'inp, Tok<'inp, C>>>::Open>;
type CloseOf<'inp, C, D> = Mark<'inp, C, <D as Pair<'inp, Tok<'inp, C>>>::Close>;

/// What stands between the marks of `D`, with them and its span.
pub type DelimitedOf<'inp, C, D, T> =
  Delimited<OpenOf<'inp, C, D>, CloseOf<'inp, C, D>, T, Sp<'inp, C>>;

impl<D, P> Between<D, P> {
  /// Goes on behind the opening mark.
  #[inline]
  fn finish<'inp, C>(
    &mut self,
    inp: &mut Input<'inp, C>,
    start: Offset<'inp, C>,
    open: Sp<'inp, C>,
  ) -> PResult<'inp, DelimitedOf<'inp, C, D, P::Output>, C>
  where
    C: Context<'inp>,
    C::Error: From<UnexpectedTokenOf<'inp, C>> + From<UnclosedOf<'inp, C>>,
    D: Pair<'inp, Tok<'inp, C>>,
    P: ParseInput<'inp, C>,
  {
    let out = self.inner.parse_input(inp)?;
    let close = match inp.eat_if(D::is_close)? {
      Some(close) => close,
      None => unclosed::<C, D>(inp, &open)?,
    };
    let (open, close) = (D::Open::at(open), D::Close::at(close));
    Ok(Delimited::new(open, close, out, inp.since(start)))
  }
}

/// The closing mark is not there. If the emitter goes on, an empty span stands for it.
#[cold]
#[inline(never)]
fn unclosed<'inp, C, D>(
  inp: &mut Input<'inp, C>,
  open: &Sp<'inp, C>,
) -> PResult<'inp, Sp<'inp, C>, C>
where
  C: Context<'inp>,
  C::Error: From<UnexpectedTokenOf<'inp, C>> + From<UnclosedOf<'inp, C>>,
  D: Pair<'inp, Tok<'inp, C>>,
{
  match inp.peek()? {
    Some(kind) => {
      let found = inp.show(kind, |token| {
        Spanned::new(token.span.clone(), token.data.clone())
      });
      let span = found.span.clone();
      inp.problem::<UnexpectedTokenOf<'inp, C>>(span, D::unexpected_close_token(found))?;
    }
    None => {
      let problem = Unclosed::of(open.clone(), D::KIND, D::name());
      inp.problem::<UnclosedOf<'inp, C>>(open.clone(), problem)?;
    }
  }
  Ok(inp.since(inp.offset()))
}

impl<'inp, C, D, P> ParseInput<'inp, C> for Between<D, P>
where
  C: Context<'inp>,
  C::Error:
    From<UnexpectedTokenOf<'inp, C>> + From<UnexpectedEndOf<'inp, C>> + From<UnclosedOf<'inp, C>>,
  D: Pair<'inp, Tok<'inp, C>>,
  P: ParseInput<'inp, C>,
{
  type Output = DelimitedOf<'inp, C, D, P::Output>;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Self::Output, C> {
    let start = inp.begins_at()?;
    let open = match inp.eat_if(D::is_open)? {
      Some(open) => open,
      None => return Err(inp.unexpected_by(D::Open::kind(), D::unexpected_open_token)),
    };
    self.finish(inp, start, open)
  }
}

impl<'inp, C, D, P> TryParseInput<'inp, C> for Between<D, P>
where
  C: Context<'inp>,
  C::Error: From<UnexpectedTokenOf<'inp, C>> + From<UnclosedOf<'inp, C>>,
  D: Pair<'inp, Tok<'inp, C>>,
  P: ParseInput<'inp, C>,
{
  type Output = DelimitedOf<'inp, C, D, P::Output>;

  #[inline]
  fn try_parse_input(
    &mut self,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, ParseAttempt<Self::Output>, C> {
    let start = inp.begins_at()?;
    match inp.eat_if(D::is_open)? {
      Some(open) => self.finish(inp, start, open).map(ParseAttempt::Accept),
      None => Ok(ParseAttempt::Decline),
    }
  }
}
