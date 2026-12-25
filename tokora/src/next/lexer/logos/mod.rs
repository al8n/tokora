//! A lexer made of a [`logos`](https://docs.rs/logos) enum.

use core::{fmt, marker::PhantomData};

use ::logos_0_16::Logos;

use super::{Aside, KindOf, LexErrorOf, Lexer, Scan, SliceOf};
use crate::{
  ScanLookahead, SimpleSpan, Source,
  next::lexer::{FromLogos, ReadFrontier},
  state::State,
};

type Extras<'inp, T> = <<T as FromLogos<'inp>>::Logos as Logos<'inp>>::Extras;
type Text<'inp, T> = <<T as FromLogos<'inp>>::Logos as Logos<'inp>>::Source;

/// The lexer of a Logos enum: `T` is that enum, or a token that is made from one.
///
/// The enum's `extras` are the lexer's state, and `T` needs nothing but its
/// [`Token`](crate::Token) impl.
///
/// - Logos builds the whole token, so each scan leaves it aside.
/// - Logos does not say how far it looked. [`Token::SCAN_LOOKAHEAD`](crate::Token::SCAN_LOOKAHEAD)
///   does, for all tokens; for a single one, a callback may record a
///   [`Probe`](crate::state::Probe) in the extras.
/// - When [`State::check`] fails after an item, the item is not given: that is a limit of the
///   lexer's own, and the parse stops in front of it.
pub struct LogosLexer<'inp, T>(PhantomData<fn(&'inp ()) -> T>);

impl<T> fmt::Debug for LogosLexer<'_, T> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("LogosLexer")
  }
}

impl<'inp, T> Lexer<'inp> for LogosLexer<'inp, T>
where
  T: FromLogos<'inp>,
  T::Error: From<<T::Logos as Logos<'inp>>::Error> + From<<Extras<'inp, T> as State>::Error>,
  Extras<'inp, T>: State,
  Text<'inp, T>: Source<usize>,
{
  type Offset = usize;
  type Source = Text<'inp, T>;
  type Token = T;
  type State = Extras<'inp, T>;
  type Scratch = ();
  type Span = SimpleSpan;

  // Always, and a lexer that hands its scan on to this one does well to say the same: where a program has
  // two loops over one lexer, `#[inline]` leaves the scan a call.
  #[inline(always)]
  fn scan(
    src: &'inp Self::Source,
    at: usize,
    state: &mut Self::State,
    out: &mut Aside<T, LexErrorOf<'inp, Self>>,
    (): &mut (),
  ) -> Scan<KindOf<'inp, Self>> {
    let mut logos = ::logos_0_16::Lexer::<T::Logos>::with_extras(src, state.clone());
    logos.bump(at);
    // A record from an earlier item says nothing about this one.
    let _ = logos.extras.take_probe();
    let item = logos.next();
    let span = logos.span();
    let probe = logos.extras.take_probe();
    let scan = if item.is_some()
      && let Err(limit) = logos.extras.check()
    {
      out.halt(limit.into(), span.start, span.end)
    } else {
      *state = logos.extras;
      match item {
        None => return Scan::End { at: span.end },
        Some(Ok(token)) => {
          let token = T::from_logos(token);
          let kind = token.kind();
          out.token(token);
          Scan::Token {
            kind,
            start: span.start,
            end: span.end,
          }
        }
        Some(Err(error)) => out.error(error.into(), span.start, span.end),
      }
    };
    match probe {
      // Logos itself looks at the byte behind the item, which no callback records.
      Some(probe) if probe.scanned_from() == span.start => {
        scan.looked(ReadFrontier::ReadTo(probe.probed_to().max(span.end)))
      }
      _ => match T::SCAN_LOOKAHEAD {
        ScanLookahead::WithinSpan => scan,
        _ => scan.looked(ReadFrontier::Unbounded),
      },
    }
  }

  fn token(_: KindOf<'inp, Self>, _: SliceOf<'inp, Self>) -> T {
    unreachable!("Logos builds each token, and the scan leaves it aside")
  }
}

#[cfg(all(test, any(feature = "std", feature = "alloc")))]
mod tests;
