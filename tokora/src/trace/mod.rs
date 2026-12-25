//! Parser tracing — the `trace` feature.
//!
//! Wrap any parser in [`traced`] and its execution prints to stderr as an indented event
//! tree: an `enter` line as the parser starts, the crate's own instrumented combinators
//! (`try_expect`, `peek`, the `sync` family, the transaction guards' begin/commit/rollback,
//! `attempt`/`try_attempt`, and the separated/repeated drivers) firing beneath it at the
//! current depth, and an `exit` line carrying the consumed span (`ok`), a `decline`, or an
//! `err`. Each line shows a short preview of the source at the cursor.
//!
//! Tracing is strictly **out of band**: events go to stderr (or, under `cfg(test)`, an
//! internal capture buffer), never through the [`Emitter`](crate::Emitter). A speculative
//! branch that rewinds its emissions therefore never rewinds its trace — the debug output
//! survives the rollback that erased the diagnostics.
//!
//! # Zero-cost when off
//!
//! With the `trace` feature disabled, [`traced`] is compiled as the identity
//! (`traced(name, p)` *is* `p`), the [depth counter](crate::InputRef) field disappears, and
//! every internal hook site — written `trace_event!(input, "name")` — expands to nothing.
//! The instrumentation is not a runtime branch that is skipped; it is absent from the
//! generated code entirely.

#[cfg(all(test, feature = "trace", feature = "logos_0_16", feature = "std"))]
mod tests;

/// Internal hook: emit a leaf trace event naming an instrumented combinator, at the input's
/// current depth. Expands to nothing when the `trace` feature is off, so the call site is
/// compiled away rather than guarded at runtime.
#[cfg(feature = "trace")]
macro_rules! trace_event {
  ($input:expr, $name:expr $(,)?) => {{
    $input.trace_leaf($name);
  }};
}

/// Feature-off form: the hook site expands to nothing at all.
#[cfg(not(feature = "trace"))]
macro_rules! trace_event {
  ($($tt:tt)*) => {};
}

#[doc(inline)]
pub use crate::next::trace::traced;

#[cfg(feature = "trace")]
#[cfg_attr(docsrs, doc(cfg(feature = "trace")))]
#[doc(inline)]
pub use crate::next::trace::Traced;

#[cfg(all(test, feature = "trace"))]
pub(crate) use crate::next::trace::capture;
#[cfg(feature = "trace")]
pub(crate) use crate::next::trace::write_line;

#[cfg(feature = "trace")]
mod on {
  use super::Traced;
  use crate::{
    Emitter, InputRef, Lexer, ParseContext, ParseInput, TryParseInput, input::Completeness,
    parse::try_parse::input::ParseAttempt,
  };

  /// The disarm half of a [`traced`] scope's depth bracket.
  ///
  /// `trace_enter` bumps the depth and the exit arms drop it again — but only on a *return*
  /// exit, so an unwind through the sub-parse left the depth raised for the input's whole life
  /// and every later trace line indented one level too deep. This guard closes that edge
  /// **without touching the arms**: it is disarmed the moment the sub-parse returns, so the
  /// arms still decrement-then-emit exactly as before (which is what keeps the exit line at the
  /// enter line's indentation), and it fires only when no arm ran.
  struct DepthScope<'g, 'inp, 'closure, L, Ctx, Lang: ?Sized, Cmpl>
  where
    L: Lexer<'inp>,
    Ctx: ParseContext<'inp, L, Lang>,
    Cmpl: Completeness,
  {
    input: &'g mut InputRef<'inp, 'closure, L, Ctx, Lang, Cmpl>,
    armed: bool,
  }

  impl<'inp, L, Ctx, Lang: ?Sized, Cmpl> Drop for DepthScope<'_, 'inp, '_, L, Ctx, Lang, Cmpl>
  where
    L: Lexer<'inp>,
    Ctx: ParseContext<'inp, L, Lang>,
    Cmpl: Completeness,
  {
    fn drop(&mut self) {
      if self.armed {
        self.input.trace_unwind_pop();
      }
    }
  }

  impl<'inp, L, O, Ctx, Lang, P, Cmpl> ParseInput<'inp, L, O, Ctx, Lang, Cmpl> for Traced<P>
  where
    Lang: ?Sized,
    P: ParseInput<'inp, L, O, Ctx, Lang, Cmpl>,
    L: Lexer<'inp>,
    Ctx: ParseContext<'inp, L, Lang>,
    Cmpl: Completeness,
  {
    #[inline]
    fn parse_input(
      &mut self,
      input: &mut InputRef<'inp, '_, L, Ctx, Lang, Cmpl>,
    ) -> Result<O, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error> {
      let start = input.offset().clone();
      input.trace_enter(self.name);
      let mut scope = DepthScope { input, armed: true };
      let res = self.parser.parse_input(scope.input);
      scope.armed = false;
      match &res {
        Ok(_) => scope.input.trace_exit_ok(self.name, &start),
        Err(_) => scope.input.trace_exit(self.name, "err"),
      }
      res
    }
  }

  impl<'inp, L, O, Ctx, Lang, P, Cmpl> TryParseInput<'inp, L, O, Ctx, Lang, Cmpl> for Traced<P>
  where
    Lang: ?Sized,
    P: TryParseInput<'inp, L, O, Ctx, Lang, Cmpl>,
    L: Lexer<'inp>,
    Ctx: ParseContext<'inp, L, Lang>,
    Cmpl: Completeness,
  {
    #[inline]
    fn try_parse_input(
      &mut self,
      input: &mut InputRef<'inp, '_, L, Ctx, Lang, Cmpl>,
    ) -> Result<ParseAttempt<O>, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error> {
      let start = input.offset().clone();
      input.trace_enter(self.name);
      let mut scope = DepthScope { input, armed: true };
      let res = self.parser.try_parse_input(scope.input);
      scope.armed = false;
      match &res {
        Ok(ParseAttempt::Accept(_)) => scope.input.trace_exit_ok(self.name, &start),
        Ok(ParseAttempt::Decline) => scope.input.trace_exit(self.name, "decline"),
        Err(_) => scope.input.trace_exit(self.name, "err"),
      }
      res
    }
  }
}
