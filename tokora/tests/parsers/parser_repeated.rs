//! Tests for plain `Repeated` (TryParseInput::repeated()) WITHOUT delimiters.
//!
//! Covers `combinator/many/repeated/` (unbounded, at_least, at_most, bounded)
//! and `combinator/many/handler/` (maximum, minimum, bounded) via the
//! RepeatedHandler trait.

use crate::support::*;

// -- Error type ---------------------------------------------------------------

#[derive(Debug)]
struct RPError;

impl From<()> for RPError {
  fn from(_: ()) -> Self {
    RPError
  }
}

impl<'a, T, Kind: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, Kind, S, Lang>> for RPError {
  fn from(_: UnexpectedToken<'a, T, Kind, S, Lang>) -> Self {
    RPError
  }
}

impl<S, Lang: ?Sized> From<FullContainer<S, Lang>> for RPError {
  fn from(_: FullContainer<S, Lang>) -> Self {
    RPError
  }
}

impl<S, Lang: ?Sized> From<TooFew<S, Lang>> for RPError {
  fn from(_: TooFew<S, Lang>) -> Self {
    RPError
  }
}

impl<S, Lang: ?Sized> From<TooMany<S, Lang>> for RPError {
  fn from(_: TooMany<S, Lang>) -> Self {
    RPError
  }
}

impl From<UnexpectedEot<usize, (), TokenKind>> for RPError {
  fn from(_: UnexpectedEot<usize, (), TokenKind>) -> Self {
    RPError
  }
}

// -- Custom emitter -----------------------------------------------------------

// -- Element parser (TryParseInput) -------------------------------------------

fn try_num_rp<'inp, Ctx: TestCx<'inp, RPError>>(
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

// == 1. Plain repeated (unbounded) ============================================

fn parse_rp_list<'inp, Ctx: TestCx<'inp, RPError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num_rp.repeated().collect().parse_input(inp)
}

#[test]
fn test_repeated_unbounded_basic() {
  let r: Result<Vec<i64>, RPError> = run(parse_rp_list, "1 2 3");
  assert_eq!(r.unwrap(), vec![1, 2, 3]);
}

#[test]
fn test_repeated_unbounded_single() {
  let r: Result<Vec<i64>, RPError> = run(parse_rp_list, "42");
  assert_eq!(r.unwrap(), vec![42]);
}

#[test]
fn test_repeated_unbounded_empty() {
  // No matching tokens: should produce empty vec
  let r: Result<Vec<i64>, RPError> = run(parse_rp_list, "+");
  assert_eq!(r.unwrap(), Vec::<i64>::new());
}

#[test]
fn test_repeated_unbounded_five_elements() {
  let r: Result<Vec<i64>, RPError> = run(parse_rp_list, "10 20 30 40 50");
  assert_eq!(r.unwrap(), vec![10, 20, 30, 40, 50]);
}

// == 2. at_least ==============================================================

fn parse_rp_at_least_2<'inp, Ctx: TestCx<'inp, RPError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num_rp.repeated().at_least(2).collect().parse_input(inp)
}

#[test]
fn test_repeated_at_least_ok() {
  let r: Result<Vec<i64>, RPError> = run(parse_rp_at_least_2, "1 2 3");
  assert_eq!(r.unwrap(), vec![1, 2, 3]);
}

#[test]
fn test_repeated_at_least_exact_min() {
  // Exactly 2 elements with at_least(2) should succeed
  let r: Result<Vec<i64>, RPError> = run(parse_rp_at_least_2, "1 2");
  assert_eq!(r.unwrap(), vec![1, 2]);
}

#[test]
fn test_repeated_at_least_fail() {
  // Only 1 element with at_least(2) should fail
  let r: Result<Vec<i64>, RPError> = run(parse_rp_at_least_2, "1");
  assert!(r.is_err());
}

#[test]
fn test_repeated_at_least_zero_elements_fail() {
  // 0 elements with at_least(2) should fail
  let r: Result<Vec<i64>, RPError> = run(parse_rp_at_least_2, "+");
  assert!(r.is_err());
}

fn parse_rp_at_least_1<'inp, Ctx: TestCx<'inp, RPError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num_rp.repeated().at_least(1).collect().parse_input(inp)
}

#[test]
fn test_repeated_at_least_1_single() {
  let r: Result<Vec<i64>, RPError> = run(parse_rp_at_least_1, "99");
  assert_eq!(r.unwrap(), vec![99]);
}

#[test]
fn test_repeated_at_least_1_zero_fail() {
  let r: Result<Vec<i64>, RPError> = run(parse_rp_at_least_1, "+");
  assert!(r.is_err());
}

// == 3. at_most ===============================================================

fn parse_rp_at_most_3<'inp, Ctx: TestCx<'inp, RPError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num_rp.repeated().at_most(3).collect().parse_input(inp)
}

#[test]
fn test_repeated_at_most_ok() {
  let r: Result<Vec<i64>, RPError> = run(parse_rp_at_most_3, "1 2");
  assert_eq!(r.unwrap(), vec![1, 2]);
}

#[test]
fn test_repeated_at_most_exact_max() {
  // Exactly 3 elements with at_most(3) should succeed
  let r: Result<Vec<i64>, RPError> = run(parse_rp_at_most_3, "1 2 3");
  assert_eq!(r.unwrap(), vec![1, 2, 3]);
}

#[test]
fn test_repeated_at_most_exceeded() {
  // 4 elements with at_most(3) should trigger too_many error
  let r: Result<Vec<i64>, RPError> = run(parse_rp_at_most_3, "1 2 3 4");
  assert!(r.is_err());
}

#[test]
fn test_repeated_at_most_single() {
  let r: Result<Vec<i64>, RPError> = run(parse_rp_at_most_3, "5");
  assert_eq!(r.unwrap(), vec![5]);
}

#[test]
fn test_repeated_at_most_empty() {
  let r: Result<Vec<i64>, RPError> = run(parse_rp_at_most_3, "+");
  assert_eq!(r.unwrap(), Vec::<i64>::new());
}

fn parse_rp_at_most_1<'inp, Ctx: TestCx<'inp, RPError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num_rp.repeated().at_most(1).collect().parse_input(inp)
}

#[test]
fn test_repeated_at_most_1_single() {
  let r: Result<Vec<i64>, RPError> = run(parse_rp_at_most_1, "7");
  assert_eq!(r.unwrap(), vec![7]);
}

#[test]
fn test_repeated_at_most_1_exceeded() {
  let r: Result<Vec<i64>, RPError> = run(parse_rp_at_most_1, "7 8");
  assert!(r.is_err());
}

// == 4. bounded ===============================================================

fn parse_rp_bounded_2_4<'inp, Ctx: TestCx<'inp, RPError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num_rp
    .repeated()
    .bounded(2, 4)
    .collect()
    .parse_input(inp)
}

#[test]
fn test_repeated_bounded_ok_middle() {
  let r: Result<Vec<i64>, RPError> = run(parse_rp_bounded_2_4, "1 2 3");
  assert_eq!(r.unwrap(), vec![1, 2, 3]);
}

#[test]
fn test_repeated_bounded_exact_min() {
  let r: Result<Vec<i64>, RPError> = run(parse_rp_bounded_2_4, "1 2");
  assert_eq!(r.unwrap(), vec![1, 2]);
}

#[test]
fn test_repeated_bounded_exact_max() {
  let r: Result<Vec<i64>, RPError> = run(parse_rp_bounded_2_4, "1 2 3 4");
  assert_eq!(r.unwrap(), vec![1, 2, 3, 4]);
}

#[test]
fn test_repeated_bounded_too_few() {
  let r: Result<Vec<i64>, RPError> = run(parse_rp_bounded_2_4, "1");
  assert!(r.is_err());
}

#[test]
fn test_repeated_bounded_too_many() {
  let r: Result<Vec<i64>, RPError> = run(parse_rp_bounded_2_4, "1 2 3 4 5");
  assert!(r.is_err());
}

#[test]
fn test_repeated_bounded_zero_elements_fail() {
  let r: Result<Vec<i64>, RPError> = run(parse_rp_bounded_2_4, "+");
  assert!(r.is_err());
}

// == 5. bounded via at_most().at_least() chain ================================

fn parse_rp_at_most_then_at_least<'inp, Ctx: TestCx<'inp, RPError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num_rp
    .repeated()
    .at_most(4)
    .at_least(2)
    .collect()
    .parse_input(inp)
}

#[test]
fn test_repeated_at_most_then_at_least_ok() {
  let r: Result<Vec<i64>, RPError> = run(parse_rp_at_most_then_at_least, "1 2 3");
  assert_eq!(r.unwrap(), vec![1, 2, 3]);
}

#[test]
fn test_repeated_at_most_then_at_least_too_few() {
  let r: Result<Vec<i64>, RPError> = run(parse_rp_at_most_then_at_least, "1");
  assert!(r.is_err());
}

#[test]
fn test_repeated_at_most_then_at_least_too_many() {
  let r: Result<Vec<i64>, RPError> = run(parse_rp_at_most_then_at_least, "1 2 3 4 5");
  assert!(r.is_err());
}

// == 6. bounded via at_least().at_most() chain ================================

fn parse_rp_at_least_then_at_most<'inp, Ctx: TestCx<'inp, RPError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num_rp
    .repeated()
    .at_least(2)
    .at_most(4)
    .collect()
    .parse_input(inp)
}

#[test]
fn test_repeated_at_least_then_at_most_ok() {
  let r: Result<Vec<i64>, RPError> = run(parse_rp_at_least_then_at_most, "1 2 3");
  assert_eq!(r.unwrap(), vec![1, 2, 3]);
}

#[test]
fn test_repeated_at_least_then_at_most_too_few() {
  let r: Result<Vec<i64>, RPError> = run(parse_rp_at_least_then_at_most, "1");
  assert!(r.is_err());
}

#[test]
fn test_repeated_at_least_then_at_most_too_many() {
  let r: Result<Vec<i64>, RPError> = run(parse_rp_at_least_then_at_most, "1 2 3 4 5");
  assert!(r.is_err());
}

#[test]
fn test_repeated_at_least_then_at_most_exact_min() {
  let r: Result<Vec<i64>, RPError> = run(parse_rp_at_least_then_at_most, "1 2");
  assert_eq!(r.unwrap(), vec![1, 2]);
}

#[test]
fn test_repeated_at_least_then_at_most_exact_max() {
  let r: Result<Vec<i64>, RPError> = run(parse_rp_at_least_then_at_most, "1 2 3 4");
  assert_eq!(r.unwrap(), vec![1, 2, 3, 4]);
}

// == 7. bounded with tight range (same min and max) ===========================

fn parse_rp_bounded_exact_3<'inp, Ctx: TestCx<'inp, RPError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num_rp
    .repeated()
    .bounded(3, 3)
    .collect()
    .parse_input(inp)
}

#[test]
fn test_repeated_bounded_exact_ok() {
  let r: Result<Vec<i64>, RPError> = run(parse_rp_bounded_exact_3, "1 2 3");
  assert_eq!(r.unwrap(), vec![1, 2, 3]);
}

#[test]
fn test_repeated_bounded_exact_too_few() {
  let r: Result<Vec<i64>, RPError> = run(parse_rp_bounded_exact_3, "1 2");
  assert!(r.is_err());
}

#[test]
fn test_repeated_bounded_exact_too_many() {
  let r: Result<Vec<i64>, RPError> = run(parse_rp_bounded_exact_3, "1 2 3 4");
  assert!(r.is_err());
}

// == 8. Spanned output variants ===============================================

fn parse_rp_bounded_spanned<'inp, Ctx: TestCx<'inp, RPError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Spanned<Vec<i64>, SimpleSpan>, Ctx> {
  try_num_rp
    .repeated()
    .bounded(1, 3)
    .collect()
    .spanned()
    .parse_input(inp)
}

#[test]
fn test_repeated_bounded_spanned_ok() {
  let r = run(parse_rp_bounded_spanned, "10 20");
  let spanned = r.unwrap();
  assert_eq!(*spanned.data(), vec![10, 20]);
}

fn parse_rp_at_least_spanned<'inp, Ctx: TestCx<'inp, RPError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Spanned<Vec<i64>, SimpleSpan>, Ctx> {
  try_num_rp
    .repeated()
    .at_least(1)
    .collect()
    .spanned()
    .parse_input(inp)
}

#[test]
fn test_repeated_at_least_spanned_ok() {
  let r = run(parse_rp_at_least_spanned, "5 6 7");
  let spanned = r.unwrap();
  assert_eq!(*spanned.data(), vec![5, 6, 7]);
}

fn parse_rp_at_most_spanned<'inp, Ctx: TestCx<'inp, RPError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Spanned<Vec<i64>, SimpleSpan>, Ctx> {
  try_num_rp
    .repeated()
    .at_most(3)
    .collect()
    .spanned()
    .parse_input(inp)
}

#[test]
fn test_repeated_at_most_spanned_ok() {
  let r = run(parse_rp_at_most_spanned, "8 9");
  let spanned = r.unwrap();
  assert_eq!(*spanned.data(), vec![8, 9]);
}

fn parse_rp_unbounded_spanned<'inp, Ctx: TestCx<'inp, RPError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Spanned<Vec<i64>, SimpleSpan>, Ctx> {
  try_num_rp.repeated().collect().spanned().parse_input(inp)
}

#[test]
fn test_repeated_unbounded_spanned_ok() {
  let r = run(parse_rp_unbounded_spanned, "1 2 3");
  let spanned = r.unwrap();
  assert_eq!(*spanned.data(), vec![1, 2, 3]);
}

#[test]
fn zero_width_peeking_element_with_leading_trivia_stops_after_one_push() {
  // Trivia-gap twin for the plain `repeated` no-progress guard: the element peeks the frontier
  // (moving the cache-front cursor across the leading trivia in `" 1"`) but consumes nothing, then
  // accepts. A cursor-keyed guard reads that jump as progress and pushes a phantom second element;
  // the committed-consumption metric stops after the first push.
  fn parse<'inp, Ctx: TestCx<'inp, RPError>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, Vec<i64>, Ctx> {
    let elem = |inp: &mut Input<'inp, Ctx>| -> PResult<'inp, ParseAttempt<i64>, Ctx> {
      let _ = inp.peek()?;
      Ok(ParseAttempt::Accept(1))
    };
    elem.repeated().collect().parse_input(inp)
  }
  let r: Vec<i64> = run(parse, " 1").unwrap();
  assert_eq!(
    r.len(),
    1,
    "the committed-progress guard must stop after one push despite the leading trivia gap"
  );
}
