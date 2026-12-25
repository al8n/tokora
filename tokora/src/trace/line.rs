//! The wrapper that names a parser, and where its lines go.

/// Wraps `parser` so its run prints an indented enter / exit / rollback event tree to stderr,
/// interleaved with the crate's own instrumented combinators as they fire — the tracing DX
/// that turns an opaque parse into a readable transcript.
///
/// Each `enter` shows a short preview of the source at the cursor; each `exit` reports the
/// outcome — `ok` with the span the parser consumed, `decline` (for a
/// [`TryParseInput`](crate::TryParseInput) that backed out without consuming), or `err`.
/// Nesting one `traced` parser inside another indents the child, so the printed tree mirrors
/// the grammar. Output is out of band (stderr), so a speculative rollback never eats it.
///
/// ```
/// # #[cfg(all(feature = "trace", feature = "logos_0_16", feature = "std"))]
/// # fn demo<'inp, P>(inner: P) -> tokora::combinator::Traced<P> {
/// // `expr` will print `> expr … / < expr = ok …` around `inner`'s run.
/// tokora::combinator::traced("expr", inner)
/// # }
/// ```
///
/// With the `trace` feature off this is the identity — `traced(name, parser)` is exactly
/// `parser`, with no wrapper type and no runtime cost.
///

#[cfg(feature = "trace")]
#[cfg_attr(docsrs, doc(cfg(feature = "trace")))]
#[inline]
pub fn traced<P>(name: &'static str, parser: P) -> Traced<P> {
  Traced { name, parser }
}

/// Identity when the `trace` feature is off: `traced(name, parser)` is exactly `parser`, so
/// the wrapper and all of its tracing vanish from the build.
#[cfg(not(feature = "trace"))]
#[inline(always)]
pub fn traced<P>(_name: &'static str, parser: P) -> P {
  parser
}

/// The parser wrapper produced by [`traced`] (only when the `trace` feature is on).
///
/// Delegates to the inner parser, bracketing its run with an `enter`/`exit` trace event pair
/// at the input's current depth. Implements both [`ParseInput`](crate::ParseInput) and
/// [`TryParseInput`](crate::TryParseInput), so it can wrap either kind of parser — including
/// the element of a `repeated`/`separated` driver.
#[cfg(feature = "trace")]
#[cfg_attr(docsrs, doc(cfg(feature = "trace")))]
#[derive(Debug, Clone, Copy)]
pub struct Traced<P> {
  pub(crate) name: &'static str,
  pub(crate) parser: P,
}

/// Routes a finished trace line out of band: to the `cfg(test)` capture buffer when one is
/// installed, otherwise to stderr. Never touches the emitter, and never ends the parse: a line that
/// cannot be written is dropped.
#[cfg(feature = "trace")]
pub(crate) fn write_line(line: core::fmt::Arguments<'_>) {
  #[cfg(test)]
  {
    let captured = SINK.with_borrow_mut(|slot| match slot.as_mut() {
      Some(buf) => {
        buf.push(std::format!("{line}"));
        true
      }
      None => false,
    });
    if captured {
      return;
    }
  }
  // `eprintln!` alone is captured by a test harness, and it panics where stderr is gone: a pipe that
  // nobody reads any more, a full disk. A line may be written while another panic unwinds, too.
  #[cfg(panic = "unwind")]
  {
    use core::sync::atomic::{AtomicBool, Ordering::Relaxed};
    static IS_GONE: AtomicBool = AtomicBool::new(false);
    if !IS_GONE.load(Relaxed) {
      let write = core::panic::AssertUnwindSafe(|| std::eprintln!("{line}"));
      if std::panic::catch_unwind(write).is_err() {
        IS_GONE.store(true, Relaxed);
      }
    }
  }
  // No harness, and nothing to catch.
  #[cfg(not(panic = "unwind"))]
  {
    use std::io::Write;
    let _ = writeln!(std::io::stderr(), "{line}");
  }
}

// Thread-local capture buffer used only by the crate's own tests to assert the trace event
// sequence without racing on the process-wide stderr. Not part of the public surface.
#[cfg(all(feature = "trace", test))]
thread_local! {
  static SINK: core::cell::RefCell<Option<std::vec::Vec<std::string::String>>> =
    const { core::cell::RefCell::new(None) };
}

/// Runs `f` with trace output captured into a buffer instead of stderr, returning `f`'s
/// value alongside the lines it emitted, in order.
#[cfg(all(test, feature = "trace"))]
pub(crate) fn capture<R>(f: impl FnOnce() -> R) -> (R, std::vec::Vec<std::string::String>) {
  SINK.with_borrow_mut(|slot| *slot = Some(std::vec::Vec::new()));
  let value = f();
  let lines = SINK.with_borrow_mut(|slot| slot.take().unwrap_or_default());
  (value, lines)
}
