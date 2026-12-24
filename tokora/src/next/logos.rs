use core::marker::PhantomData;

use logos_0_16::Logos;

use super::lexer::{Aside, KindOf, LexErrorOf, Lexer, Scan, SliceOf};
use crate::{ScanLookahead, SimpleSpan, Source, lexer::FromLogos, state::State};

/// A lexer made of a Logos enum: `T` says how it becomes a token.
///
/// The enum's `extras` are the state. Logos builds the whole token, so the scan leaves each one
/// aside.
pub struct LogosLexer<'inp, T>(PhantomData<(&'inp (), fn() -> T)>);

type Extras<'inp, T> = <<T as FromLogos<'inp>>::Logos as Logos<'inp>>::Extras;
type Src<'inp, T> = <<T as FromLogos<'inp>>::Logos as Logos<'inp>>::Source;

impl<'inp, T> Lexer<'inp> for LogosLexer<'inp, T>
where
  T: FromLogos<'inp>,
  T::Error: From<<T::Logos as Logos<'inp>>::Error> + From<<Extras<'inp, T> as State>::Error>,
  Extras<'inp, T>: State,
  Src<'inp, T>: Source<usize>,
{
  type Source = Src<'inp, T>;
  type Token = T;
  type State = Extras<'inp, T>;
  type Scratch = ();
  type Span = SimpleSpan;

  #[inline]
  fn scan(
    src: &'inp Self::Source,
    at: usize,
    state: &mut Self::State,
    out: &mut Aside<T, LexErrorOf<'inp, Self>>,
    _: &mut (),
  ) -> Scan<KindOf<'inp, Self>> {
    let mut logos = logos_0_16::Lexer::<T::Logos>::with_extras(src, state.clone());
    logos.bump(at);
    let _ = logos.extras.take_probe();
    let item = logos.next();
    let span = logos.span();
    let probe = logos.extras.take_probe();
    let scan = match item {
      None => {
        *state = logos.extras;
        return Scan::End { at: span.end };
      }
      Some(Ok(token)) => {
        let token = T::from_logos(token);
        let kind = token.kind();
        out.token(token);
        Scan::Token { kind, start: span.start, end: span.end }
      }
      Some(Err(error)) => out.error(error.into(), span.start, span.end),
    };
    if let Err(limit) = logos.extras.check() {
      return out.halt(limit.into(), span.start);
    }
    *state = logos.extras;
    // What a callback recorded for this very item answers before the vocabulary's claim.
    match probe {
      Some(probe) if probe.scanned_from() == span.start => scan.far(probe.probed_to()),
      _ => match T::SCAN_LOOKAHEAD {
        ScanLookahead::WithinSpan => scan,
        _ => scan.far(usize::MAX),
      },
    }
  }

  fn token(_: KindOf<'inp, Self>, _: SliceOf<'inp, Self>) -> T {
    unreachable!("Logos leaves every token aside")
  }
}
