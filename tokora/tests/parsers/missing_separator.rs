//! Tests that the shipped emitters implement `Missing{Leading,Trailing}SeparatorEmitter`,
//! making the `require_*` separator families usable without a hand-rolled emitter.

use crate::support::*;

// ── Error type ────────────────────────────────────────────────────────────────

#[derive(Debug)]
struct ReqError;

impl From<()> for ReqError {
  fn from(_: ()) -> Self {
    ReqError
  }
}

impl<'a, T, Kind: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, Kind, S, Lang>> for ReqError {
  fn from(_: UnexpectedToken<'a, T, Kind, S, Lang>) -> Self {
    ReqError
  }
}

impl<'a, Kind: Clone, O, At: Position, Lang: ?Sized> From<MissingSeparator<'a, Kind, O, At, Lang>>
  for ReqError
{
  fn from(_: MissingSeparator<'a, Kind, O, At, Lang>) -> Self {
    ReqError
  }
}

impl From<UnexpectedEot<usize, (), TokenKind>> for ReqError {
  fn from(_: UnexpectedEot<usize, (), TokenKind>) -> Self {
    ReqError
  }
}

impl<S, Lang: ?Sized> From<FullContainer<S, Lang>> for ReqError {
  fn from(_: FullContainer<S, Lang>) -> Self {
    ReqError
  }
}

impl<'a, T, Kind: Clone, S, At: Edge, Lang: ?Sized>
  From<UnexpectedSeparator<'a, T, Kind, S, At, Lang>> for ReqError
{
  fn from(_: UnexpectedSeparator<'a, T, Kind, S, At, Lang>) -> Self {
    ReqError
  }
}

impl<O, Lang: ?Sized> From<MissingSyntax<O, Lang>> for ReqError {
  fn from(_: MissingSyntax<O, Lang>) -> Self {
    ReqError
  }
}

// ── Context constructors ──────────────────────────────────────────────────────

// ── Element parser ────────────────────────────────────────────────────────────

fn try_num<'inp, Ctx: TestCx<'inp, ReqError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, ParseAttempt<i64>, Ctx> {
  inp
    .try_expect(|t| matches!(t.data(), Token::Num(_)))
    .map(|opt| match opt {
      None => ParseAttempt::Decline,
      Some(tok) => ParseAttempt::Accept(match tok.into_data() {
        Token::Num(n) => n,
        _ => unreachable!(),
      }),
    })
}

fn parse_require_trailing<'inp, Ctx: TestCx<'inp, ReqError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .require_trailing()
    .collect()
    .parse_input(inp)
}

// ── Fatal: a missing required trailing separator is fatal ─────────────────────

#[test]
fn require_trailing_fatal_missing_is_err() {
  let r: Result<Vec<i64>, _> = run(parse_require_trailing, "1,2,3");
  assert!(r.is_err());
}

#[test]
fn require_trailing_fatal_present_is_ok() {
  let r: Vec<i64> = run(parse_require_trailing, "1,2,3,").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

// ── Verbose: a missing required trailing separator is recorded, not fatal ─────

#[test]
fn require_trailing_verbose_records_zero_width_span() {
  fn parse<'inp>(
    inp: &mut Input<'inp, ParserContext<'inp, TestLexer<'inp>, ReqError, Verbose<ReqError>>>,
  ) -> Result<Vec<i64>, Failure<ReqError>> {
    let out = try_num
      .separated_by_comma()
      .require_trailing()
      .collect()
      .parse_input(inp)?;
    let errs: Vec<_> = inp.emitter().errors().map(|(span, _)| *span).collect();
    assert_eq!(errs.len(), 1, "one missing-trailing-separator error");
    // "1,2,3" ends at offset 5; the error is recorded at the zero-width span there.
    assert!(
      errs.contains(&SimpleSpan::new(5usize, 5usize)),
      "missing trailing separator recorded at the zero-width span at end of input"
    );
    Ok(out)
  }

  let r: Vec<i64> = run_verbose(parse, "1,2,3").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

// ── Verbose: require_surrounded records both leading and trailing at zero-width ─

#[test]
fn require_surrounded_verbose_records_both_zero_width_spans() {
  fn parse<'inp>(
    inp: &mut Input<'inp, ParserContext<'inp, TestLexer<'inp>, ReqError, Verbose<ReqError>>>,
  ) -> Result<Vec<i64>, Failure<ReqError>> {
    let out = try_num
      .separated_by_comma()
      .require_trailing()
      .require_leading()
      .collect()
      .parse_input(inp)?;
    let errs: Vec<_> = inp.emitter().errors().map(|(span, _)| *span).collect();
    assert_eq!(errs.len(), 2, "missing leading and trailing separators");
    // Leading missing at the start (offset 0), trailing missing at the end (offset 5).
    assert!(errs.contains(&SimpleSpan::new(0usize, 0usize)));
    assert!(errs.contains(&SimpleSpan::new(5usize, 5usize)));
    Ok(out)
  }

  let r: Vec<i64> = run_verbose(parse, "1,2,3").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

// ── Verbose: same-offset missing-element + missing-separator both retained ─────

// The zero-width fixtures above sit at distinct offsets (0 and 5), so their span keys
// never collide. This exercises the collision directly: a missing separator and a
// missing element reported at the SAME zero-width offset must BOTH be retained under
// Verbose (span-keyed storage groups them instead of overwriting).
// ── The separator's name reaches the collected diagnostic ─────────────────────
//
// The driver knows the separator's name and hands it to the emitter; the emitter hands it to
// the conversion; the conversion is a blanket a downstream error type cannot override. This
// pins the whole pipeline rather than the conversion in isolation: the fixtures above discard
// the payload, so a name that never left the driver would look identical to one that arrived.

/// A downstream error type that keeps the separator name the conversions stamp.
#[derive(Debug, Clone, PartialEq, Eq)]
enum NamedError {
  MissingSeparator(Option<String>),
  Other,
}

impl From<()> for NamedError {
  fn from(_: ()) -> Self {
    NamedError::Other
  }
}

impl<'a, T, Kind: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, Kind, S, Lang>>
  for NamedError
{
  fn from(_: UnexpectedToken<'a, T, Kind, S, Lang>) -> Self {
    NamedError::Other
  }
}

impl<'a, T, Kind: Clone, S, At: Edge, Lang: ?Sized>
  From<UnexpectedSeparator<'a, T, Kind, S, At, Lang>> for NamedError
{
  fn from(_: UnexpectedSeparator<'a, T, Kind, S, At, Lang>) -> Self {
    NamedError::Other
  }
}

impl<O, Lang: ?Sized> From<MissingSyntax<O, Lang>> for NamedError {
  fn from(_: MissingSyntax<O, Lang>) -> Self {
    NamedError::Other
  }
}

impl<S, Lang: ?Sized> From<FullContainer<S, Lang>> for NamedError {
  fn from(_: FullContainer<S, Lang>) -> Self {
    NamedError::Other
  }
}

impl From<UnexpectedEot<usize, (), TokenKind>> for NamedError {
  fn from(_: UnexpectedEot<usize, (), TokenKind>) -> Self {
    NamedError::Other
  }
}

impl<'a, Kind: Clone, O, At: Position, Lang: ?Sized> From<MissingSeparator<'a, Kind, O, At, Lang>>
  for NamedError
{
  fn from(err: MissingSeparator<'a, Kind, O, At, Lang>) -> Self {
    NamedError::MissingSeparator(Some(err.name().as_str().to_string()))
  }
}

#[test]
fn driver_end_to_end_names_the_separator() {
  fn parse<'inp>(
    inp: &mut Input<'inp, ParserContext<'inp, TestLexer<'inp>, NamedError, Verbose<NamedError>>>,
  ) -> Result<Vec<i64>, Failure<NamedError>> {
    let out = try_named
      .separated_by_comma()
      .require_trailing()
      .collect()
      .parse_input(inp)?;

    let collected: Vec<&NamedError> = inp.emitter().errors().map(|(_, error)| error).collect();
    assert_eq!(
      collected,
      vec![&NamedError::MissingSeparator(Some("COMMA".to_string()))],
      "the separator's own name must reach the collected diagnostic"
    );
    Ok(out)
  }

  fn try_named<'inp, Ctx: TestCx<'inp, NamedError>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, ParseAttempt<i64>, Ctx> {
    inp
      .try_expect(|t| matches!(t.data(), Token::Num(_)))
      .map(|opt| match opt {
        None => ParseAttempt::Decline,
        Some(tok) => ParseAttempt::Accept(match tok.into_data() {
          Token::Num(n) => n,
          _ => unreachable!(),
        }),
      })
  }

  let out: Vec<i64> = run_verbose(parse, "1,2,3").unwrap();
  assert_eq!(out, vec![1, 2, 3]);
}

/// Both of two problems at one place are kept.
#[test]
fn verbose_missing_element_and_separator_same_offset_both_recorded() {
  let at = SimpleSpan::new(3usize, 3usize);
  let mut told = Verbose::<E>::new();
  let missing: MissingSeparator<'_, TokenKind> = MissingSeparator::new(
    CowStr::from_static("comma"),
    tokora::error::MissingToken::new(3usize),
  );
  <Verbose<E> as Emitter<'_, TestLexer<'_>, E>>::problem(&mut told, at, missing)
    .expect("it goes on");
  <Verbose<E> as Emitter<'_, TestLexer<'_>, E>>::problem(&mut told, at, MissingSyntax::new(3usize))
    .expect("it goes on");

  assert_eq!(told.errors().count(), 2);
  assert!(told.errors().all(|(span, _)| *span == at));
}
