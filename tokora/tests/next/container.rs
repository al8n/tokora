//! Today's `container` tests over the next layer: what a repetition collects into, and the same
//! parses over each memory: the default one, a ring of one item, and none.

use std::collections::VecDeque;

use tokora::next::{Answer, DefaultMemory};

use crate::support::*;

// ── Error type ────────────────────────────────────────────────────────────────

#[derive(Debug)]
struct ContainerTestError;

impl From<()> for ContainerTestError {
  fn from(_: ()) -> Self {
    ContainerTestError
  }
}

impl<'a, T, Kind: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, Kind, S, Lang>>
  for ContainerTestError
{
  fn from(_: UnexpectedToken<'a, T, Kind, S, Lang>) -> Self {
    ContainerTestError
  }
}

impl<S, Lang: ?Sized> From<FullContainer<S, Lang>> for ContainerTestError {
  fn from(_: FullContainer<S, Lang>) -> Self {
    ContainerTestError
  }
}

impl<S, Lang: ?Sized> From<TooFew<S, Lang>> for ContainerTestError {
  fn from(_: TooFew<S, Lang>) -> Self {
    ContainerTestError
  }
}

impl<S, Lang: ?Sized> From<TooMany<S, Lang>> for ContainerTestError {
  fn from(_: TooMany<S, Lang>) -> Self {
    ContainerTestError
  }
}

impl From<UnexpectedEot<usize, (), TokenKind>> for ContainerTestError {
  fn from(_: UnexpectedEot<usize, (), TokenKind>) -> Self {
    ContainerTestError
  }
}

impl<'a, T, Kind: Clone, S, At: Edge, Lang: ?Sized>
  From<UnexpectedSeparator<'a, T, Kind, S, At, Lang>> for ContainerTestError
{
  fn from(_: UnexpectedSeparator<'a, T, Kind, S, At, Lang>) -> Self {
    ContainerTestError
  }
}

impl<O, Lang: ?Sized> From<MissingSyntax<O, Lang>> for ContainerTestError {
  fn from(_: MissingSyntax<O, Lang>) -> Self {
    ContainerTestError
  }
}

impl<'a, K: Clone, O, At: Position, Lang: ?Sized> From<MissingSeparator<'a, K, O, At, Lang>>
  for ContainerTestError
{
  fn from(_: MissingSeparator<'a, K, O, At, Lang>) -> Self {
    ContainerTestError
  }
}

// ── Custom emitter ────────────────────────────────────────────────────────────

/// Ends the parse at each error.
struct ContainerEmitter;

impl<'inp> Emitter<'inp, TestLexer<'inp>, ContainerTestError> for ContainerEmitter {
  type Mark = ();

  fn mark(&mut self) {}

  fn rewind(&mut self, _: &usize, (): ()) {}

  fn error(
    &mut self,
    _: SimpleSpan,
    error: ContainerTestError,
  ) -> Answer<'inp, TestLexer<'inp>, ContainerTestError> {
    Err(Failure::Error(error))
  }

  fn lexer_error(
    &mut self,
    _: SimpleSpan,
    (): (),
  ) -> Answer<'inp, TestLexer<'inp>, ContainerTestError> {
    Err(Failure::Error(ContainerTestError))
  }
}

type Over<'inp, W> =
  ParserContext<'inp, TestLexer<'inp>, ContainerTestError, ContainerEmitter, (), DefaultAlloc, W>;
type Retaining<'inp> = DefaultMemory<'inp, TestLexer<'inp>, DefaultAlloc>;
/// A memory of one item.
type One<'inp> = Ring<Slot<'inp, TestLexer<'inp>>, 1>;

/// Runs a parser with the emitter above, over the memory `W`.
fn over<'inp, W, O>(
  mut parser: impl ParseInput<'inp, Over<'inp, W>, Output = O>,
  src: &'inp str,
) -> Result<O, ContainerTestError>
where
  Over<'inp, W>: Context<
      'inp,
      Lexer = TestLexer<'inp>,
      Error = ContainerTestError,
      Emitter = ContainerEmitter,
      Alloc = DefaultAlloc,
    >,
{
  parser
    .parse_input(&mut Input::<Over<'inp, W>>::new(src, ContainerEmitter))
    .map_err(|failure| failure.error().expect("no stop"))
}

// ── Element parsers ───────────────────────────────────────────────────────────

fn try_num<'inp, Ctx: TestCx<'inp, ContainerTestError>>(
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

// ═══════════════════════════════════════════════════════════════════════════════
// Container tests - Vec<T>
// ═══════════════════════════════════════════════════════════════════════════════

fn collect_into_vec<'inp, Ctx: TestCx<'inp, ContainerTestError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num.separated_by_comma().collect().parse_input(inp)
}

#[test]
fn test_collect_into_vec_empty() {
  let r: Vec<i64> = over::<Retaining<'_>, _>(collect_into_vec, "").unwrap();
  assert!(r.is_empty());
}

#[test]
fn test_collect_into_vec_single() {
  let r: Vec<i64> = over::<Retaining<'_>, _>(collect_into_vec, "42").unwrap();
  assert_eq!(r, vec![42]);
}

#[test]
fn test_collect_into_vec_multiple() {
  let r: Vec<i64> = over::<Retaining<'_>, _>(collect_into_vec, "1,2,3,4,5").unwrap();
  assert_eq!(r, vec![1, 2, 3, 4, 5]);
}

// ═══════════════════════════════════════════════════════════════════════════════
// Container tests - VecDeque<T>
// ═══════════════════════════════════════════════════════════════════════════════

fn collect_into_vecdeque<'inp, Ctx: TestCx<'inp, ContainerTestError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, VecDeque<i64>, Ctx> {
  try_num.separated_by_comma().collect().parse_input(inp)
}

#[test]
fn test_collect_into_vecdeque_empty() {
  let r: VecDeque<i64> = over::<Retaining<'_>, _>(collect_into_vecdeque, "").unwrap();
  assert!(r.is_empty());
}

#[test]
fn test_collect_into_vecdeque_multiple() {
  let r: VecDeque<i64> = over::<Retaining<'_>, _>(collect_into_vecdeque, "10,20,30").unwrap();
  assert_eq!(r, VecDeque::from([10, 20, 30]));
}

// ═══════════════════════════════════════════════════════════════════════════════
// Container tests - () blackhole container
// ═══════════════════════════════════════════════════════════════════════════════

fn collect_into_unit<'inp, Ctx: TestCx<'inp, ContainerTestError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, (), Ctx> {
  try_num
    .separated_by_comma()
    .collect::<()>()
    .parse_input(inp)
}

#[test]
fn test_collect_into_unit_empty() {
  let r: () = over::<Retaining<'_>, _>(collect_into_unit, "").unwrap();
  assert_eq!(r, ());
}

#[test]
fn test_collect_into_unit_multiple() {
  // Blackhole container just discards elements - useful for validation/counting
  let r: () = over::<Retaining<'_>, _>(collect_into_unit, "1,2,3").unwrap();
  assert_eq!(r, ());
}

// ═══════════════════════════════════════════════════════════════════════════════
// Container tests - fold combinator on TryParseInput
// ═══════════════════════════════════════════════════════════════════════════════

fn fold_sum<'inp, Ctx: TestCx<'inp, ContainerTestError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, i64, Ctx> {
  try_num.fold(|| 0i64, |acc, n| acc + n).parse_input(inp)
}

#[test]
fn test_fold_sum_empty() {
  let r: i64 = over::<Retaining<'_>, _>(fold_sum, "").unwrap();
  assert_eq!(r, 0);
}

#[test]
fn test_fold_sum_values() {
  let r: i64 = over::<Retaining<'_>, _>(fold_sum, "10 20 30").unwrap();
  assert_eq!(r, 60);
}

#[test]
fn test_fold_sum_single() {
  let r: i64 = over::<Retaining<'_>, _>(fold_sum, "42").unwrap();
  assert_eq!(r, 42);
}

#[test]
fn test_fold_stops_on_non_num() {
  // fold stops when try_num declines (on "+"), returning sum of what was parsed
  let r: i64 = over::<Retaining<'_>, _>(fold_sum, "1 2 +").unwrap();
  assert_eq!(r, 3);
}

// ═══════════════════════════════════════════════════════════════════════════════
// The same parses over each memory
// ═══════════════════════════════════════════════════════════════════════════════

// The default memory is what the tests above run over. Here a memory of one item.

fn parse_single_num<'inp, Ctx: TestCx<'inp, ContainerTestError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, i64, Ctx> {
  expect(|t: &Token| {
    if matches!(t, Token::Num(_)) {
      Ok(())
    } else {
      Err(Expected::one(TokenKind::Num))
    }
  })
  .map(|t| match t {
    Token::Num(n) => n,
    _ => unreachable!(),
  })
  .parse_input(inp)
}

#[test]
fn test_option_cache_single_token() {
  let r: i64 = over::<One<'_>, _>(parse_single_num, "99").unwrap();
  assert_eq!(r, 99);
}

#[test]
fn test_option_cache_error() {
  let r: Result<i64, _> = over::<One<'_>, _>(parse_single_num, "+");
  assert!(r.is_err());
}

// ── No memory at all ─────────────────────────────────────────────────────────

#[test]
fn test_blackhole_cache_single_token() {
  let r: i64 = run_with_no_memory(parse_single_num, "77").unwrap();
  assert_eq!(r, 77);
}

#[test]
fn test_blackhole_cache_error() {
  let r: Result<i64, _> = run_with_no_memory(parse_single_num, "+");
  assert!(r.is_err());
}

// ── The default memory, with many tokens ─────────────────────────────────────

#[test]
fn test_default_cache_collect_vec() {
  // Many tokens through the default memory.
  let r: Vec<i64> = over::<Retaining<'_>, _>(collect_into_vec, "1,2,3,4,5,6,7,8,9,10").unwrap();
  assert_eq!(r, vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
}

// ═══════════════════════════════════════════════════════════════════════════════
// Silent emitter + container combinations
// ═══════════════════════════════════════════════════════════════════════════════

fn silent_collect_vec<'inp, Ctx: TestCx<'inp, ContainerTestError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .at_least(10)
    .collect()
    .parse_input(inp)
}

#[test]
fn test_silent_collect_vec_too_few() {
  // Silent emitter ignores too_few error, so collect succeeds with fewer elements
  let r: Result<Vec<i64>, _> = run_silent(silent_collect_vec, "1,2,3");
  assert!(r.is_ok());
  assert_eq!(r.unwrap(), vec![1, 2, 3]);
}

fn silent_collect_vecdeque<'inp, Ctx: TestCx<'inp, ContainerTestError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, VecDeque<i64>, Ctx> {
  try_num.separated_by_comma().collect().parse_input(inp)
}

#[test]
fn test_silent_collect_vecdeque() {
  let r: VecDeque<i64> = run_silent(silent_collect_vecdeque, "5,10,15").unwrap();
  assert_eq!(r, VecDeque::from([5, 10, 15]));
}
