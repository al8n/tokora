//! Today's `shape_unclosed` tests over the next layer: an unclosed pair is told as [`Unclosed`] at its
//! opening mark, by `delimited` and the named pairs, and by their `try_` twins behind that mark.
//!
//! One thing is new: a place ends with the last token taken, so where a wrong token stands behind a
//! blank, the closing mark that is made up stands in front of the blank, not behind it.

use crate::support::*;

// ── A rich error type that preserves the `Unclosed` payload ────────────────────
//
// Unlike the shared unit `E`, this captures whether a diagnostic came from `Unclosed` (and
// the opener name + start offset it carries) so the assertions can prove *what* was emitted,
// not merely *that* something was.

#[derive(Debug, Clone, PartialEq)]
enum SE {
  Unclosed { name: String, start: usize },
  Other,
}

impl<D, Lang: ?Sized> From<Unclosed<D, SimpleSpan, Lang>> for SE {
  fn from(err: Unclosed<D, SimpleSpan, Lang>) -> Self {
    SE::Unclosed {
      name: err.name_ref().to_string(),
      start: err.span().start(),
    }
  }
}

impl From<()> for SE {
  fn from(_: ()) -> Self {
    SE::Other
  }
}
impl<'a, T, K: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, K, S, Lang>> for SE {
  fn from(_: UnexpectedToken<'a, T, K, S, Lang>) -> Self {
    SE::Other
  }
}
impl<S, Lang: ?Sized> From<FullContainer<S, Lang>> for SE {
  fn from(_: FullContainer<S, Lang>) -> Self {
    SE::Other
  }
}
impl<S, Lang: ?Sized> From<TooFew<S, Lang>> for SE {
  fn from(_: TooFew<S, Lang>) -> Self {
    SE::Other
  }
}
impl<S, Lang: ?Sized> From<TooMany<S, Lang>> for SE {
  fn from(_: TooMany<S, Lang>) -> Self {
    SE::Other
  }
}
impl<Set: Clone + 'static> From<UnexpectedEot<usize, (), Set>> for SE {
  fn from(_: UnexpectedEot<usize, (), Set>) -> Self {
    SE::Other
  }
}
impl<'a, K: Clone, O, At: Position, Lang: ?Sized> From<MissingSeparator<'a, K, O, At, Lang>>
  for SE
{
  fn from(_: MissingSeparator<'a, K, O, At, Lang>) -> Self {
    SE::Other
  }
}
impl<'a, T, K: Clone, S, At: Edge, Lang: ?Sized> From<UnexpectedSeparator<'a, T, K, S, At, Lang>>
  for SE
{
  fn from(_: UnexpectedSeparator<'a, T, K, S, At, Lang>) -> Self {
    SE::Other
  }
}
impl<O, Lang: ?Sized> From<MissingSyntax<O, Lang>> for SE {
  fn from(_: MissingSyntax<O, Lang>) -> Self {
    SE::Other
  }
}

type FatalCtx<'inp> = Cx<'inp, SE>;
type VerboseCtx<'inp> = ParserContext<'inp, TestLexer<'inp>, SE, Verbose<SE>>;
/// A memory that keeps nothing.
type NoCacheVerboseCtx<'inp> =
  ParserContext<'inp, TestLexer<'inp>, SE, Verbose<SE>, (), DefaultAlloc, ()>;

fn failed(failure: Failure<SE>) -> SE {
  failure.error().expect("no stop")
}

/// Runs `f` over `input` under `Fatal`.
fn drive_fatal<'inp, O>(
  f: impl FnOnce(&mut Input<'inp, FatalCtx<'inp>>) -> PResult<'inp, O, FatalCtx<'inp>>,
  input: &'inp str,
) -> Result<O, SE> {
  f(&mut Input::<FatalCtx<'inp>>::new(input, Fatal)).map_err(failed)
}

/// Runs `f` over `input` under `Verbose`.
fn drive_verbose<'inp, O>(
  f: impl FnOnce(&mut Input<'inp, VerboseCtx<'inp>>) -> PResult<'inp, O, VerboseCtx<'inp>>,
  input: &'inp str,
) -> Result<O, SE> {
  f(&mut Input::<VerboseCtx<'inp>>::new(input, Verbose::new())).map_err(failed)
}

/// [`drive_verbose`] over a memory that keeps nothing.
fn drive_no_cache<'inp, O>(
  f: impl FnOnce(&mut Input<'inp, NoCacheVerboseCtx<'inp>>) -> PResult<'inp, O, NoCacheVerboseCtx<'inp>>,
  input: &'inp str,
) -> Result<O, SE> {
  f(&mut Input::<NoCacheVerboseCtx<'inp>>::new(
    input,
    Verbose::new(),
  ))
  .map_err(failed)
}

/// The `Unclosed` that were kept, (name, start), in the order of their places.
fn recorded_unclosed(em: &Verbose<SE>) -> Vec<(String, usize)> {
  em.errors()
    .filter_map(|(_, e)| match e {
      SE::Unclosed { name, start } => Some((name.clone(), *start)),
      SE::Other => None,
    })
    .collect()
}

/// The shapes' inner parser: a single `Num`.
fn parse_num<'inp, C: TestCx<'inp, SE>>(inp: &mut Input<'inp, C>) -> PResult<'inp, i64, C> {
  match inp.next()? {
    None => Err(Failure::Error(SE::Other)),
    Some(tok) => match tok.into_data() {
      Token::Num(n) => Ok(n),
      _ => Err(Failure::Error(SE::Other)),
    },
  }
}

// ═══════════════════════════════════════════════════════════════════════════════
// The full pair × emitter matrix, generated per named shape. `$open`/`$close`/`$wrong`
// are single ASCII chars; the inner is one digit, so the terminated construct spans
// `[0,3)`, the unterminated one `[0,2)`, and the synthesized closer sits zero-width at
// offset 2 (the insertion point).
// ═══════════════════════════════════════════════════════════════════════════════

macro_rules! shape_matrix {
  ($shape:ident, $name:literal, $open:literal, $close:literal, $wrong:literal) => {
    mod $shape {
      use super::*;

      // Unterminated committed shape under a fail-fast emitter ⇒ Err carrying `Unclosed`
      // anchored at the opener (assert the VARIANT, not `is_err`).
      #[test]
      fn fatal_unterminated_is_unclosed() {
        let r = drive_fatal(
          |inp| $shape(parse_num).parse_input(inp),
          concat!($open, "1"),
        );
        assert_eq!(
          r.map(|d| *d.data()),
          Err(SE::Unclosed {
            name: $name.to_string(),
            start: 0
          }),
          "fatal: unterminated shape must Err with Unclosed at the opener"
        );
      }

      // Unterminated committed shape under a recovering emitter ⇒ the diagnostic is recorded
      // and the shape recovers with the inner data and a synthesized closer.
      #[test]
      fn verbose_unterminated_records_and_recovers() {
        fn go<'inp>(
          inp: &mut Input<'inp, VerboseCtx<'inp>>,
        ) -> PResult<'inp, (i64, SimpleSpan, SimpleSpan, Vec<(String, usize)>), VerboseCtx<'inp>>
        {
          let d = $shape(parse_num).parse_input(inp)?;
          Ok((
            *d.data(),
            d.span(),
            *d.close_ref().span(),
            recorded_unclosed(inp.emitter()),
          ))
        }
        let (data, span, close_span, diags) = drive_verbose(go, concat!($open, "1")).unwrap();
        assert_eq!(data, 1, "verbose: recovery yields the inner data");
        assert_eq!(
          span,
          SimpleSpan::new(0, 2),
          "the construct spans the opener + inner"
        );
        assert_eq!(
          close_span,
          SimpleSpan::new(2, 2),
          "the synthesized closer is zero-width at the insertion point"
        );
        assert_eq!(
          diags,
          vec![($name.to_string(), 0)],
          "verbose: records exactly one Unclosed at the opener"
        );
      }

      // A wrong token where the closer belongs is the unexpected-token (expected-close) diagnostic,
      // NOT Unclosed.
      #[test]
      fn wrong_close_is_unexpected_token_not_unclosed() {
        let r = drive_fatal(
          |inp| $shape(parse_num).parse_input(inp),
          concat!($open, "1", $wrong),
        );
        assert_eq!(
          r.map(|d| *d.data()),
          Err(SE::Other),
          "wrong closer must be unexpected-token, not Unclosed"
        );
      }

      // A terminated construct is unaffected.
      #[test]
      fn terminated_is_ok() {
        let r = drive_fatal(
          |inp| $shape(parse_num).parse_input(inp),
          concat!($open, "1", $close),
        );
        assert_eq!(r.map(|d| *d.data()), Ok(1));
      }

      // A blank before the wrong closer: the closer that is made up and the shape end together, with
      // the last token taken. (Today's both ended behind the blank: a span closed where a look stood.)
      #[test]
      fn verbose_wrong_close_with_trivia_span_invariant() {
        fn go<'inp>(
          inp: &mut Input<'inp, VerboseCtx<'inp>>,
        ) -> PResult<'inp, (SimpleSpan, SimpleSpan), VerboseCtx<'inp>> {
          let d = $shape(parse_num).parse_input(inp)?;
          Ok((d.span(), *d.close_ref().span()))
        }
        let (span, close_span) = drive_verbose(go, concat!($open, "1 ", $wrong)).unwrap();
        assert!(
          span.start() <= span.end(),
          "overall span is well-formed (not reversed)"
        );
        assert_eq!(
          close_span.end(),
          span.end(),
          "synthesized closer must end where the recovered shape ends"
        );
        assert_eq!(span.end(), 2, "the shape ends with its last token");
        assert_eq!(
          close_span,
          SimpleSpan::new(2, 2),
          "zero-width closer at the insertion point"
        );
      }

      // The same under a memory that keeps nothing: the two capacities agree.
      #[test]
      fn no_cache_verbose_wrong_close_span_invariant() {
        fn go<'inp>(
          inp: &mut Input<'inp, NoCacheVerboseCtx<'inp>>,
        ) -> PResult<'inp, (SimpleSpan, SimpleSpan), NoCacheVerboseCtx<'inp>> {
          let d = $shape(parse_num).parse_input(inp)?;
          Ok((d.span(), *d.close_ref().span()))
        }
        let (span, close_span) = drive_no_cache(go, concat!($open, "1 ", $wrong)).unwrap();
        assert_eq!(
          close_span.end(),
          span.end(),
          "close ends where the shape ends"
        );
        assert_eq!(span.end(), 2, "the same as any other capacity");
        assert_eq!(close_span, SimpleSpan::new(2, 2));
      }
    }
  };
}

shape_matrix!(parens, "()", "(", ")", "]");
shape_matrix!(braces, "{}", "{", "}", ")");
shape_matrix!(brackets, "[]", "[", "]", ")");
shape_matrix!(angles, "<>", "<", ">", ")");

// ═══════════════════════════════════════════════════════════════════════════════
// The generic `delimited::<Paren>` form — same law through the `TypedDelimiter` capability.
// ═══════════════════════════════════════════════════════════════════════════════

#[test]
fn generic_delimited_fatal_unterminated_is_unclosed() {
  let r = drive_fatal(
    |inp| delimited::<Paren, _>(parse_num).parse_input(inp),
    "(1",
  );
  assert_eq!(
    r.map(|d| *d.data()),
    Err(SE::Unclosed {
      name: "()".to_string(),
      start: 0
    })
  );
}

#[test]
fn generic_delimited_verbose_records_and_recovers() {
  fn go<'inp>(
    inp: &mut Input<'inp, VerboseCtx<'inp>>,
  ) -> PResult<'inp, (i64, Vec<(String, usize)>), VerboseCtx<'inp>> {
    let d = delimited::<Paren, _>(parse_num).parse_input(inp)?;
    Ok((*d.data(), recorded_unclosed(inp.emitter())))
  }
  let (data, diags) = drive_verbose(go, "(1").unwrap();
  assert_eq!(data, 1);
  assert_eq!(diags, vec![("()".to_string(), 0)]);
}

#[test]
fn generic_delimited_wrong_close_is_unexpected_token() {
  let r = drive_fatal(
    |inp| delimited::<Paren, _>(parse_num).parse_input(inp),
    "(1]",
  );
  assert_eq!(r.map(|d| *d.data()), Err(SE::Other));
}

#[test]
fn generic_delimited_verbose_wrong_close_with_trivia_span_invariant() {
  fn go<'inp>(
    inp: &mut Input<'inp, VerboseCtx<'inp>>,
  ) -> PResult<'inp, (SimpleSpan, SimpleSpan), VerboseCtx<'inp>> {
    let d = delimited::<Paren, _>(parse_num).parse_input(inp)?;
    Ok((d.span(), *d.close_ref().span()))
  }
  let (span, close_span) = drive_verbose(go, "(1 ]").unwrap();
  assert_eq!(
    close_span.end(),
    span.end(),
    "synthesized closer must end where the recovered shape ends"
  );
  assert_eq!(close_span, SimpleSpan::new(2, 2));
}

// The generic form under a memory that keeps nothing.
#[test]
fn generic_delimited_no_cache_wrong_close_span_invariant() {
  fn go<'inp>(
    inp: &mut Input<'inp, NoCacheVerboseCtx<'inp>>,
  ) -> PResult<'inp, (SimpleSpan, SimpleSpan), NoCacheVerboseCtx<'inp>> {
    let d = delimited::<Paren, _>(parse_num).parse_input(inp)?;
    Ok((d.span(), *d.close_ref().span()))
  }
  let (span, close_span) = drive_no_cache(go, "(1 ]").unwrap();
  assert_eq!(close_span.end(), span.end());
  assert_eq!(close_span, SimpleSpan::new(2, 2));
}

// The same at the end of the text, under a memory that keeps nothing.
#[test]
fn parens_no_cache_eof_recovers_zero_width_close() {
  fn go<'inp>(
    inp: &mut Input<'inp, NoCacheVerboseCtx<'inp>>,
  ) -> PResult<'inp, (SimpleSpan, SimpleSpan), NoCacheVerboseCtx<'inp>> {
    let d = parens(parse_num).parse_input(inp)?;
    Ok((d.span(), *d.close_ref().span()))
  }
  let (span, close_span) = drive_no_cache(go, "(1").unwrap();
  assert_eq!(close_span.end(), span.end());
  assert_eq!(span, SimpleSpan::new(0, 2));
  assert_eq!(close_span, SimpleSpan::new(2, 2));
}

// The same through the twin that may decline, behind its opening mark.
#[test]
fn try_parens_no_cache_committed_wrong_close_span_invariant() {
  fn go<'inp>(
    inp: &mut Input<'inp, NoCacheVerboseCtx<'inp>>,
  ) -> PResult<'inp, (SimpleSpan, SimpleSpan), NoCacheVerboseCtx<'inp>> {
    let d = try_parens(parse_num)
      .parse_input(inp)?
      .expect("committed shape recovers, not a decline");
    Ok((d.span(), *d.close_ref().span()))
  }
  let (span, close_span) = drive_no_cache(go, "(1 ]").unwrap();
  assert_eq!(close_span.end(), span.end());
  assert_eq!(close_span, SimpleSpan::new(2, 2));
}

// ═══════════════════════════════════════════════════════════════════════════════
// A recovered shape inside of an enclosing place, under a memory that keeps nothing: the place
// around holds it, and neither runs past the last token taken.
// ═══════════════════════════════════════════════════════════════════════════════

#[test]
fn generic_delimited_no_cache_enclosing_parent_contains_recovered_shape() {
  fn go<'inp>(
    inp: &mut Input<'inp, NoCacheVerboseCtx<'inp>>,
  ) -> PResult<'inp, (SimpleSpan, SimpleSpan, SimpleSpan), NoCacheVerboseCtx<'inp>> {
    let outer = inp.here()?;
    let d = delimited::<Paren, _>(parse_num).parse_input(inp)?;
    let child = d.span();
    let close = *d.close_ref().span();
    let parent = inp.since(outer);
    Ok((child, close, parent))
  }
  let (child, close, parent) = drive_no_cache(go, "(1 ]").unwrap();
  assert!(
    parent.end() >= child.end(),
    "enclosing parent must contain the recovered child shape"
  );
  assert_eq!(child.end(), parent.end(), "both end with the last token");
  assert_eq!(close.end(), child.end(), "close ends where the shape ends");
  assert_eq!(child.end(), 2, "the shape ends with its last token");
  assert_eq!(close, SimpleSpan::new(2, 2));
}

#[test]
fn parens_no_cache_enclosing_parent_contains_recovered_shape() {
  fn go<'inp>(
    inp: &mut Input<'inp, NoCacheVerboseCtx<'inp>>,
  ) -> PResult<'inp, (SimpleSpan, SimpleSpan, SimpleSpan), NoCacheVerboseCtx<'inp>> {
    let outer = inp.here()?;
    let d = parens(parse_num).parse_input(inp)?;
    let child = d.span();
    let close = *d.close_ref().span();
    let parent = inp.since(outer);
    Ok((child, close, parent))
  }
  let (child, close, parent) = drive_no_cache(go, "(1 ]").unwrap();
  assert!(
    parent.end() >= child.end(),
    "enclosing parent must contain the recovered child shape"
  );
  assert_eq!(child.end(), parent.end(), "both end with the last token");
  assert_eq!(close.end(), child.end(), "close ends where the shape ends");
  assert_eq!(child.end(), 2, "the shape ends with its last token");
  assert_eq!(close, SimpleSpan::new(2, 2));
}

#[test]
fn try_parens_no_cache_enclosing_parent_contains_recovered_shape() {
  fn go<'inp>(
    inp: &mut Input<'inp, NoCacheVerboseCtx<'inp>>,
  ) -> PResult<'inp, (SimpleSpan, SimpleSpan, SimpleSpan), NoCacheVerboseCtx<'inp>> {
    let outer = inp.here()?;
    let d = try_parens(parse_num)
      .parse_input(inp)?
      .expect("committed shape recovers, not a decline");
    let child = d.span();
    let close = *d.close_ref().span();
    let parent = inp.since(outer);
    Ok((child, close, parent))
  }
  let (child, close, parent) = drive_no_cache(go, "(1 ]").unwrap();
  assert!(
    parent.end() >= child.end(),
    "enclosing parent must contain the recovered child shape"
  );
  assert_eq!(child.end(), parent.end(), "both end with the last token");
  assert_eq!(close.end(), child.end(), "close ends where the shape ends");
  assert_eq!(child.end(), 2, "the shape ends with its last token");
  assert_eq!(close, SimpleSpan::new(2, 2));
}

// ═══════════════════════════════════════════════════════════════════════════════
// The `try_` twins: the decline law is unchanged (absent opener ⇒ `Ok(None)`, zero
// consumption); once the opener is committed they inherit the close-miss law
// (committed-then-unterminated ⇒ Unclosed, never a silent decline).
// ═══════════════════════════════════════════════════════════════════════════════

#[test]
fn try_parens_declines_on_absent_opener_and_leaves_it() {
  // No `(` opener: decline, and the `1` is left for the next parse.
  let (declined, leftover) = drive_fatal(
    |inp| {
      let declined = try_parens(parse_num).parse_input(inp)?.is_none();
      let leftover = parse_num(inp)?;
      Ok((declined, leftover))
    },
    "1",
  )
  .unwrap();
  assert!(declined, "absent opener ⇒ decline");
  assert_eq!(leftover, 1, "the token stays unconsumed for the next parse");
}

#[test]
fn try_parens_committed_unterminated_fatal_is_unclosed() {
  let r = drive_fatal(|inp| try_parens(parse_num).parse_input(inp), "(1");
  assert_eq!(
    r.map(|o| o.map(|d| *d.data())),
    Err(SE::Unclosed {
      name: "()".to_string(),
      start: 0
    }),
    "committed-then-unterminated must Err with Unclosed, never decline"
  );
}

#[test]
fn try_parens_committed_unterminated_verbose_records_and_recovers() {
  fn go<'inp>(
    inp: &mut Input<'inp, VerboseCtx<'inp>>,
  ) -> PResult<'inp, (Option<i64>, Vec<(String, usize)>), VerboseCtx<'inp>> {
    let d = try_parens(parse_num).parse_input(inp)?;
    Ok((d.map(|d| *d.data()), recorded_unclosed(inp.emitter())))
  }
  let (data, diags) = drive_verbose(go, "(1").unwrap();
  assert_eq!(
    data,
    Some(1),
    "verbose: committed shape recovers, not a decline"
  );
  assert_eq!(diags, vec![("()".to_string(), 0)]);
}
