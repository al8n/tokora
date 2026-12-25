//! The lines themselves.

use core::fmt::{self, Write as _};

use crate::{
  next::trace::{Traced, write_line},
  next::{
    context::Context,
    failure::{Failure, PResult},
    input::{Input, Offset},
    parse::{ParseAttempt, ParseInput, TryParseInput},
  },
  source::Source as _,
};

/// How much of the text that comes a line shows.
const WINDOW: usize = 24;

/// The beginning of what `Debug` writes of a text, and `…` if there is more.
///
/// A text that writes piece by piece is asked for no more than is shown.
struct Preview<T>(T);

/// Lets so many characters through, and refuses the rest.
struct Window<'a, 'f> {
  out: &'a mut fmt::Formatter<'f>,
  left: usize,
  is_cut: bool,
}

impl fmt::Write for Window<'_, '_> {
  fn write_str(&mut self, text: &str) -> fmt::Result {
    for char in text.chars() {
      if self.left == 0 {
        self.is_cut = true;
        return Err(fmt::Error);
      }
      self.out.write_char(char)?;
      self.left -= 1;
    }
    Ok(())
  }
}

impl<T: fmt::Debug> fmt::Display for Preview<T> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let mut window = Window {
      out: f,
      left: WINDOW,
      is_cut: false,
    };
    let written = write!(window, "{:?}", self.0);
    match (window.is_cut, written) {
      (true, _) => f.write_char('…'),
      (false, Ok(())) => Ok(()),
      // The text's own `Debug` failed.
      (false, Err(_)) => f.write_str(" <fmt error>"),
    }
  }
}

/// Two blanks a level.
struct Indent(usize);

impl fmt::Display for Indent {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    (0..self.0).try_for_each(|_| f.write_str("  "))
  }
}

impl<'inp, C: Context<'inp>> Input<'inp, C> {
  /// Something happened at this place.
  #[cold]
  #[inline(never)]
  pub(in crate::next) fn trace(&self, what: fmt::Arguments<'_>) {
    write_line(format_args!("{}· {what}", Indent(self.trace_depth())));
  }

  #[cold]
  #[inline(never)]
  fn trace_enter(&mut self, name: &str) {
    let (indent, at) = (Indent(self.trace_depth()), self.offset());
    match self.source().slice(at.clone()..) {
      Some(rest) => write_line(format_args!("{indent}> {name}  @{at:?} {}", Preview(rest))),
      None => write_line(format_args!("{indent}> {name}  @{at:?}")),
    }
  }

  #[cold]
  #[inline(never)]
  fn trace_exit(&self, name: &str, how: How<'_, Offset<'inp, C>>) {
    let indent = Indent(self.trace_depth());
    match how {
      How::Ok(start) => {
        let end = self.offset();
        write_line(format_args!("{indent}< {name}  ok  {start:?}..{end:?}"));
      }
      How::Decline => write_line(format_args!("{indent}< {name}  decline")),
      How::Failure(Failure::Error(())) => write_line(format_args!("{indent}< {name}  err")),
      How::Failure(Failure::Halt(halt)) => {
        write_line(format_args!("{indent}< {name}  stop: {halt}"));
      }
    }
  }
}

/// How a parser ended.
enum How<'a, O> {
  Ok(&'a O),
  Decline,
  Failure(Failure<(), O>),
}

impl<O: Clone> How<'_, O> {
  fn failure<E>(failure: &Failure<E, O>) -> Self {
    How::Failure(match failure {
      Failure::Error(_) => Failure::Error(()),
      Failure::Halt(halt) => Failure::Halt(halt.clone()),
    })
  }
}

/// What happens in here is one level deeper. A panic leaves it too.
struct Deeper<'a, 'inp, C: Context<'inp>>(&'a mut Input<'inp, C>);

impl<'a, 'inp, C: Context<'inp>> Deeper<'a, 'inp, C> {
  fn enter(inp: &'a mut Input<'inp, C>, name: &str) -> Self {
    inp.trace_enter(name);
    *inp.trace_depth_mut() += 1;
    Self(inp)
  }
}

impl<'inp, C: Context<'inp>> Drop for Deeper<'_, 'inp, C> {
  fn drop(&mut self) {
    *self.0.trace_depth_mut() -= 1;
  }
}

impl<'inp, C: Context<'inp>, P: ParseInput<'inp, C>> ParseInput<'inp, C> for Traced<P> {
  type Output = P::Output;

  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, P::Output, C> {
    let start = inp.offset();
    let out = self.parser.parse_input(Deeper::enter(inp, self.name).0);
    let how = match &out {
      Ok(_) => How::Ok(&start),
      Err(failure) => How::failure(failure),
    };
    inp.trace_exit(self.name, how);
    out
  }
}

impl<'inp, C: Context<'inp>, P: TryParseInput<'inp, C>> TryParseInput<'inp, C> for Traced<P> {
  type Output = P::Output;

  fn try_parse_input(
    &mut self,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, ParseAttempt<P::Output>, C> {
    let start = inp.offset();
    let out = self.parser.try_parse_input(Deeper::enter(inp, self.name).0);
    let how = match &out {
      Ok(ParseAttempt::Accept(_)) => How::Ok(&start),
      Ok(ParseAttempt::Decline) => How::Decline,
      Err(failure) => How::failure(failure),
    };
    inp.trace_exit(self.name, how);
    out
  }
}

#[cfg(test)]
mod old;
