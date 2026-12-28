//! The lines themselves, and the sink that receives them.

use core::{
  fmt::{self, Write as _},
  panic::RefUnwindSafe,
};

use crate::{
  context::Context,
  failure::{Failure, PResult},
  input::{Input, Offset},
  parse::{ParseAttempt, ParseInput, TryParseInput},
  source::Source as _,
  trace::line::{Traced, write_line},
};

/// Receives what a parse does, line by line.
///
/// Attach one to an [`Input`] with [`Input::with_tracer`]. The `Sync` and [`RefUnwindSafe`] bounds
/// keep [`Input`] `Send` and [`UnwindSafe`](core::panic::UnwindSafe) when the `trace` feature is
/// turned on.
pub trait Tracer: Sync + RefUnwindSafe {
  /// Called for each event of the parse, in order.
  fn trace(&self, event: &TraceEvent<'_>);
}

/// Which kind of line a [`TraceEvent`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TraceKind {
  /// A [`traced`](crate::combinator::traced) parser began.
  Enter,
  /// A [`traced`](crate::combinator::traced) parser returned `Ok` (or accepted an attempt).
  Ok,
  /// A [`traced`](crate::combinator::traced) [`TryParseInput`] declined.
  Decline,
  /// A [`traced`](crate::combinator::traced) parser returned a parse error.
  Error,
  /// A [`traced`](crate::combinator::traced) parser returned a [`Halt`](crate::Halt).
  Stop,
  /// Something happened at the input's place (a read, take, look-ahead, mark, diagnostic, or stop).
  Step,
}

/// One line. [`Display`](fmt::Display) writes it as it is printed to stderr, with its indent and
/// without an end of line.
#[non_exhaustive]
pub struct TraceEvent<'a> {
  depth: usize,
  kind: TraceKind,
  name: Option<&'a str>,
  line: fmt::Arguments<'a>,
}

impl TraceEvent<'_> {
  /// The nesting depth of active [`traced`](crate::combinator::traced) parsers when this event
  /// occurred.
  #[inline]
  pub const fn depth(&self) -> usize {
    self.depth
  }

  /// What kind of event this is.
  #[inline]
  pub const fn kind(&self) -> TraceKind {
    self.kind
  }

  /// The parser's name, where one begins or ends.
  #[inline]
  pub const fn name(&self) -> Option<&str> {
    self.name
  }
}

impl fmt::Display for TraceEvent<'_> {
  #[inline]
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::Display::fmt(&self.line, f)
  }
}

impl fmt::Debug for TraceEvent<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("TraceEvent")
      .field("depth", &self.depth)
      .field("kind", &self.kind)
      .field("name", &self.name)
      .field("line", &self.line)
      .finish()
  }
}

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
  /// Delivers one trace event to the installed [`Tracer`], or to stderr when none is installed.
  #[inline]
  fn emit_trace(&self, kind: TraceKind, name: Option<&str>, line: fmt::Arguments<'_>) {
    match self.tracer() {
      Some(tracer) => {
        let event = TraceEvent {
          depth: self.trace_depth(),
          kind,
          name,
          line,
        };
        tracer.trace(&event);
      }
      None => write_line(line),
    }
  }

  /// Something happened at this place.
  #[cold]
  #[inline(never)]
  pub(crate) fn trace(&self, what: fmt::Arguments<'_>) {
    let indent = Indent(self.trace_depth());
    self.emit_trace(TraceKind::Step, None, format_args!("{indent}· {what}"));
  }

  #[cold]
  #[inline(never)]
  fn trace_enter(&mut self, name: &str) {
    let (indent, at) = (Indent(self.trace_depth()), self.offset());
    match self.source().slice(at.clone()..) {
      Some(rest) => self.emit_trace(
        TraceKind::Enter,
        Some(name),
        format_args!("{indent}> {name}  @{at:?} {}", Preview(rest)),
      ),
      None => self.emit_trace(
        TraceKind::Enter,
        Some(name),
        format_args!("{indent}> {name}  @{at:?}"),
      ),
    }
  }

  #[cold]
  #[inline(never)]
  fn trace_exit(&self, name: &str, how: How<'_, Offset<'inp, C>>) {
    let indent = Indent(self.trace_depth());
    match how {
      How::Ok(start) => {
        let end = self.offset();
        self.emit_trace(
          TraceKind::Ok,
          Some(name),
          format_args!("{indent}< {name}  ok  {start:?}..{end:?}"),
        );
      }
      How::Decline => self.emit_trace(
        TraceKind::Decline,
        Some(name),
        format_args!("{indent}< {name}  decline"),
      ),
      How::Failure(Failure::Error(())) => self.emit_trace(
        TraceKind::Error,
        Some(name),
        format_args!("{indent}< {name}  err"),
      ),
      How::Failure(Failure::Halt(halt)) => self.emit_trace(
        TraceKind::Stop,
        Some(name),
        format_args!("{indent}< {name}  stop: {halt}"),
      ),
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
