//! Tests for the `RepeatedWhile` (condition-based repetition WITHOUT separator) combinator.
//!
//! Exercises `combinator/many/repeated_while/` (unbounded, at_least, at_most, bounded),
//! `combinator/many/delim/repeated_while.rs` via `.delimited()`, and
//! `combinator/many/handler/bounded.rs` via `.at_least()`, `.at_most()`, `.bounded()`.
//!
//! # Sentinel token
//!
//! `RepeatedWhile::parse` calls `peek_with_emitter` to decide whether to continue.
//! At EOF there is nothing to peek, which triggers a debug_assert.  We therefore
//! append `+` (a non-Num token) to every test string so the condition always sees
//! a stop token instead of hitting EOF.  The trailing `+` is left unconsumed;
//! `parse_str` does not require all tokens to be consumed.

use crate::support::*;

// -- Error type ---------------------------------------------------------------

#[derive(Debug)]
struct RWError;

impl From<()> for RWError {
  fn from(_: ()) -> Self {
    RWError
  }
}

impl<'a, T, Kind: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, Kind, S, Lang>> for RWError {
  fn from(_: UnexpectedToken<'a, T, Kind, S, Lang>) -> Self {
    RWError
  }
}

impl<S, Lang: ?Sized> From<FullContainer<S, Lang>> for RWError {
  fn from(_: FullContainer<S, Lang>) -> Self {
    RWError
  }
}

impl<S, Lang: ?Sized> From<TooFew<S, Lang>> for RWError {
  fn from(_: TooFew<S, Lang>) -> Self {
    RWError
  }
}

impl<S, Lang: ?Sized> From<TooMany<S, Lang>> for RWError {
  fn from(_: TooMany<S, Lang>) -> Self {
    RWError
  }
}

impl From<UnexpectedEot<usize, (), TokenKind>> for RWError {
  fn from(_: UnexpectedEot<usize, (), TokenKind>) -> Self {
    RWError
  }
}

impl<'a, T, Kind: Clone, S, At: Edge, Lang: ?Sized>
  From<UnexpectedSeparator<'a, T, Kind, S, At, Lang>> for RWError
{
  fn from(_: UnexpectedSeparator<'a, T, Kind, S, At, Lang>) -> Self {
    RWError
  }
}

impl<O, Lang: ?Sized> From<MissingSyntax<O, Lang>> for RWError {
  fn from(_: MissingSyntax<O, Lang>) -> Self {
    RWError
  }
}

impl<D, S, Lang: ?Sized> From<Unclosed<D, S, Lang>> for RWError {
  fn from(_: Unclosed<D, S, Lang>) -> Self {
    RWError
  }
}

// -- Custom emitter -----------------------------------------------------------

// -- Supertrait alias ---------------------------------------------------------

// -- Condition: continue iff next token is a Num ------------------------------

fn decide_num_rw<'inp, Ctx: AnyCx<'inp>>(
  peeked: &mut Ahead<'_, 'inp, Ctx>,
) -> PResult<'inp, Action, Ctx> {
  Ok(if peeked.next()? == Some(TokenKind::Num) {
    Action::Continue
  } else {
    Action::Stop
  })
}

// -- Element parser (ParseInput) ----------------------------------------------

fn parse_num_rw<'inp, Ctx: TestCx<'inp, RWError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, i64, Ctx> {
  match inp.next()? {
    None => Err(RWError.into()),
    Some(tok) => match tok.into_data() {
      Token::Num(n) => Ok(n),
      _ => Err(RWError.into()),
    },
  }
}

// == 1. Plain repeated_while (unbounded) ======================================

fn parse_rw_list<'inp, Ctx: TestCx<'inp, RWError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  parse_num_rw
    .repeated_while(decide_num_rw::<Ctx>)
    .collect()
    .parse_input(inp)
}

#[test]
fn test_repeated_while_basic() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_list, "1 2 3+");
  assert_eq!(r.unwrap(), vec![1, 2, 3]);
}

#[test]
fn test_repeated_while_single() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_list, "42+");
  assert_eq!(r.unwrap(), vec![42]);
}

// == 2. at_least ==============================================================

fn parse_rw_at_least_2<'inp, Ctx: TestCx<'inp, RWError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  parse_num_rw
    .repeated_while(decide_num_rw::<Ctx>)
    .at_least(2)
    .collect()
    .parse_input(inp)
}

#[test]
fn test_repeated_while_at_least_ok() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_at_least_2, "1 2 3+");
  assert_eq!(r.unwrap(), vec![1, 2, 3]);
}

#[test]
fn test_repeated_while_at_least_fail() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_at_least_2, "1+");
  assert!(r.is_err());
}

// == 3. at_most ===============================================================

fn parse_rw_at_most_2<'inp, Ctx: TestCx<'inp, RWError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  parse_num_rw
    .repeated_while(decide_num_rw::<Ctx>)
    .at_most(2)
    .collect()
    .parse_input(inp)
}

#[test]
fn test_repeated_while_at_most_ok() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_at_most_2, "1 2+");
  assert_eq!(r.unwrap(), vec![1, 2]);
}

#[test]
fn test_repeated_while_at_most_single() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_at_most_2, "7+");
  assert_eq!(r.unwrap(), vec![7]);
}

// == 4. bounded ===============================================================

fn parse_rw_bounded<'inp, Ctx: TestCx<'inp, RWError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  parse_num_rw
    .repeated_while(decide_num_rw::<Ctx>)
    .bounded(2, 4)
    .collect()
    .parse_input(inp)
}

#[test]
fn test_repeated_while_bounded_ok() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_bounded, "1 2 3+");
  assert_eq!(r.unwrap(), vec![1, 2, 3]);
}

#[test]
fn test_repeated_while_bounded_too_few() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_bounded, "1+");
  assert!(r.is_err());
}

// == 5. Delimited repeated_while (unbounded) ==================================

fn parse_rw_delimited<'inp, Ctx: TestCx<'inp, RWError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  parse_num_rw
    .repeated_while(decide_num_rw::<Ctx>)
    .delimited_by_brackets()
    .collect()
    .parse_input(inp)
}

#[test]
fn test_repeated_while_delimited() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_delimited, "[1 2 3]+");
  assert_eq!(r.unwrap(), vec![1, 2, 3]);
}

#[test]
fn test_repeated_while_delimited_empty() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_delimited, "[]+");
  assert_eq!(r.unwrap(), Vec::<i64>::new());
}

// == 6. Delimited at_least ====================================================

fn parse_rw_delimited_at_least_2<'inp, Ctx: TestCx<'inp, RWError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  parse_num_rw
    .repeated_while(decide_num_rw::<Ctx>)
    .at_least(2)
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn test_repeated_while_delimited_at_least_ok() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_delimited_at_least_2, "[1 2 3]+");
  assert_eq!(r.unwrap(), vec![1, 2, 3]);
}

#[test]
fn test_repeated_while_delimited_at_least_fail() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_delimited_at_least_2, "[1]+");
  assert!(r.is_err());
}

// == 7. Delimited at_most =====================================================

fn parse_rw_delimited_at_most_2<'inp, Ctx: TestCx<'inp, RWError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  parse_num_rw
    .repeated_while(decide_num_rw::<Ctx>)
    .at_most(2)
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn test_repeated_while_delimited_at_most_ok() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_delimited_at_most_2, "[1 2]+");
  assert_eq!(r.unwrap(), vec![1, 2]);
}

// == 8. Delimited bounded =====================================================

fn parse_rw_delimited_bounded<'inp, Ctx: TestCx<'inp, RWError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  parse_num_rw
    .repeated_while(decide_num_rw::<Ctx>)
    .bounded(2, 4)
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn test_repeated_while_delimited_bounded_ok() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_delimited_bounded, "[1 2 3]+");
  assert_eq!(r.unwrap(), vec![1, 2, 3]);
}

#[test]
fn test_repeated_while_delimited_bounded_too_few() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_delimited_bounded, "[1]+");
  assert!(r.is_err());
}

// == 9. at_most exceeded (too many) ===========================================

#[test]
fn test_repeated_while_at_most_exceeded() {
  // 3 elements with at_most(2) should trigger too_many error
  let r: Result<Vec<i64>, RWError> = run(parse_rw_at_most_2, "1 2 3+");
  assert!(r.is_err());
}

#[test]
fn test_repeated_while_at_most_exact_max() {
  // Exactly 2 elements with at_most(2) should succeed
  let r: Result<Vec<i64>, RWError> = run(parse_rw_at_most_2, "1 2+");
  assert_eq!(r.unwrap(), vec![1, 2]);
}

#[test]
fn test_repeated_while_at_most_empty() {
  // 0 elements with at_most(2) should succeed (zero is fine)
  let r: Result<Vec<i64>, RWError> = run(parse_rw_at_most_2, "+");
  assert_eq!(r.unwrap(), Vec::<i64>::new());
}

// == 10. bounded too many =====================================================

#[test]
fn test_repeated_while_bounded_too_many() {
  // 5 elements with bounded(2, 4) should fail
  let r: Result<Vec<i64>, RWError> = run(parse_rw_bounded, "1 2 3 4 5+");
  assert!(r.is_err());
}

#[test]
fn test_repeated_while_bounded_exact_min() {
  // Exactly 2 elements with bounded(2, 4) should succeed
  let r: Result<Vec<i64>, RWError> = run(parse_rw_bounded, "1 2+");
  assert_eq!(r.unwrap(), vec![1, 2]);
}

#[test]
fn test_repeated_while_bounded_exact_max() {
  // Exactly 4 elements with bounded(2, 4) should succeed
  let r: Result<Vec<i64>, RWError> = run(parse_rw_bounded, "1 2 3 4+");
  assert_eq!(r.unwrap(), vec![1, 2, 3, 4]);
}

#[test]
fn test_repeated_while_bounded_zero_fail() {
  // 0 elements with bounded(2, 4) should fail
  let r: Result<Vec<i64>, RWError> = run(parse_rw_bounded, "+");
  assert!(r.is_err());
}

// == 11. at_least exact boundary ==============================================

#[test]
fn test_repeated_while_at_least_exact_min() {
  // Exactly 2 elements with at_least(2) should succeed
  let r: Result<Vec<i64>, RWError> = run(parse_rw_at_least_2, "1 2+");
  assert_eq!(r.unwrap(), vec![1, 2]);
}

#[test]
fn test_repeated_while_at_least_zero_fail() {
  // 0 elements with at_least(2) should fail
  let r: Result<Vec<i64>, RWError> = run(parse_rw_at_least_2, "+");
  assert!(r.is_err());
}

// == 12. at_most via at_most().at_least() chain ===============================

fn parse_rw_at_most_then_at_least<'inp, Ctx: TestCx<'inp, RWError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  parse_num_rw
    .repeated_while(decide_num_rw::<Ctx>)
    .at_most(4)
    .at_least(2)
    .collect()
    .parse_input(inp)
}

#[test]
fn test_repeated_while_at_most_then_at_least_ok() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_at_most_then_at_least, "1 2 3+");
  assert_eq!(r.unwrap(), vec![1, 2, 3]);
}

#[test]
fn test_repeated_while_at_most_then_at_least_too_few() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_at_most_then_at_least, "1+");
  assert!(r.is_err());
}

#[test]
fn test_repeated_while_at_most_then_at_least_too_many() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_at_most_then_at_least, "1 2 3 4 5+");
  assert!(r.is_err());
}

#[test]
fn test_repeated_while_at_most_then_at_least_exact_min() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_at_most_then_at_least, "1 2+");
  assert_eq!(r.unwrap(), vec![1, 2]);
}

#[test]
fn test_repeated_while_at_most_then_at_least_exact_max() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_at_most_then_at_least, "1 2 3 4+");
  assert_eq!(r.unwrap(), vec![1, 2, 3, 4]);
}

// == 13. at_least().at_most() chain ===========================================

fn parse_rw_at_least_then_at_most<'inp, Ctx: TestCx<'inp, RWError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  parse_num_rw
    .repeated_while(decide_num_rw::<Ctx>)
    .at_least(2)
    .at_most(4)
    .collect()
    .parse_input(inp)
}

#[test]
fn test_repeated_while_at_least_then_at_most_ok() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_at_least_then_at_most, "1 2 3+");
  assert_eq!(r.unwrap(), vec![1, 2, 3]);
}

#[test]
fn test_repeated_while_at_least_then_at_most_too_few() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_at_least_then_at_most, "1+");
  assert!(r.is_err());
}

#[test]
fn test_repeated_while_at_least_then_at_most_too_many() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_at_least_then_at_most, "1 2 3 4 5+");
  assert!(r.is_err());
}

// == 14. bounded with tight range (same min and max) ==========================

fn parse_rw_bounded_exact_3<'inp, Ctx: TestCx<'inp, RWError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  parse_num_rw
    .repeated_while(decide_num_rw::<Ctx>)
    .bounded(3, 3)
    .collect()
    .parse_input(inp)
}

#[test]
fn test_repeated_while_bounded_exact_ok() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_bounded_exact_3, "1 2 3+");
  assert_eq!(r.unwrap(), vec![1, 2, 3]);
}

#[test]
fn test_repeated_while_bounded_exact_too_few() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_bounded_exact_3, "1 2+");
  assert!(r.is_err());
}

#[test]
fn test_repeated_while_bounded_exact_too_many() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_bounded_exact_3, "1 2 3 4+");
  assert!(r.is_err());
}

// == 15. Delimited at_most exceeded ===========================================

#[test]
fn test_repeated_while_delimited_at_most_exceeded() {
  // 3 elements with at_most(2) inside brackets should trigger error
  let r: Result<Vec<i64>, RWError> = run(parse_rw_delimited_at_most_2, "[1 2 3]+");
  assert!(r.is_err());
}

#[test]
fn test_repeated_while_delimited_at_most_single() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_delimited_at_most_2, "[7]+");
  assert_eq!(r.unwrap(), vec![7]);
}

#[test]
fn test_repeated_while_delimited_at_most_empty() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_delimited_at_most_2, "[]+");
  assert_eq!(r.unwrap(), Vec::<i64>::new());
}

// == 16. Delimited bounded too many ===========================================

#[test]
fn test_repeated_while_delimited_bounded_too_many() {
  // 5 elements with bounded(2, 4) inside brackets should fail
  let r: Result<Vec<i64>, RWError> = run(parse_rw_delimited_bounded, "[1 2 3 4 5]+");
  assert!(r.is_err());
}

#[test]
fn test_repeated_while_delimited_bounded_exact_min() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_delimited_bounded, "[1 2]+");
  assert_eq!(r.unwrap(), vec![1, 2]);
}

#[test]
fn test_repeated_while_delimited_bounded_exact_max() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_delimited_bounded, "[1 2 3 4]+");
  assert_eq!(r.unwrap(), vec![1, 2, 3, 4]);
}

// == 17. Spanned output variants ==============================================

fn parse_rw_bounded_spanned<'inp, Ctx: TestCx<'inp, RWError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Spanned<Vec<i64>, SimpleSpan>, Ctx> {
  parse_num_rw
    .repeated_while(decide_num_rw::<Ctx>)
    .bounded(1, 3)
    .collect()
    .spanned()
    .parse_input(inp)
}

#[test]
fn test_repeated_while_bounded_spanned_ok() {
  let r = run(parse_rw_bounded_spanned, "10 20+");
  let spanned = r.unwrap();
  assert_eq!(*spanned.data(), vec![10, 20]);
}

fn parse_rw_at_least_spanned<'inp, Ctx: TestCx<'inp, RWError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Spanned<Vec<i64>, SimpleSpan>, Ctx> {
  parse_num_rw
    .repeated_while(decide_num_rw::<Ctx>)
    .at_least(1)
    .collect()
    .spanned()
    .parse_input(inp)
}

#[test]
fn test_repeated_while_at_least_spanned_ok() {
  let r = run(parse_rw_at_least_spanned, "5 6 7+");
  let spanned = r.unwrap();
  assert_eq!(*spanned.data(), vec![5, 6, 7]);
}

fn parse_rw_at_most_spanned<'inp, Ctx: TestCx<'inp, RWError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Spanned<Vec<i64>, SimpleSpan>, Ctx> {
  parse_num_rw
    .repeated_while(decide_num_rw::<Ctx>)
    .at_most(3)
    .collect()
    .spanned()
    .parse_input(inp)
}

#[test]
fn test_repeated_while_at_most_spanned_ok() {
  let r = run(parse_rw_at_most_spanned, "8 9+");
  let spanned = r.unwrap();
  assert_eq!(*spanned.data(), vec![8, 9]);
}

fn parse_rw_unbounded_spanned<'inp, Ctx: TestCx<'inp, RWError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Spanned<Vec<i64>, SimpleSpan>, Ctx> {
  parse_num_rw
    .repeated_while(decide_num_rw::<Ctx>)
    .collect()
    .spanned()
    .parse_input(inp)
}

#[test]
fn test_repeated_while_unbounded_spanned_ok() {
  let r = run(parse_rw_unbounded_spanned, "1 2 3+");
  let spanned = r.unwrap();
  assert_eq!(*spanned.data(), vec![1, 2, 3]);
}

// == 18. Unbounded edge cases =================================================

#[test]
fn test_repeated_while_unbounded_empty() {
  // No matching tokens -> empty vec (stop immediately)
  let r: Result<Vec<i64>, RWError> = run(parse_rw_list, "+");
  assert_eq!(r.unwrap(), Vec::<i64>::new());
}

#[test]
fn test_repeated_while_unbounded_five() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_list, "10 20 30 40 50+");
  assert_eq!(r.unwrap(), vec![10, 20, 30, 40, 50]);
}

// == 19. at_least(1) boundary =================================================

fn parse_rw_at_least_1<'inp, Ctx: TestCx<'inp, RWError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  parse_num_rw
    .repeated_while(decide_num_rw::<Ctx>)
    .at_least(1)
    .collect()
    .parse_input(inp)
}

#[test]
fn test_repeated_while_at_least_1_ok() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_at_least_1, "99+");
  assert_eq!(r.unwrap(), vec![99]);
}

#[test]
fn test_repeated_while_at_least_1_zero_fail() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_at_least_1, "+");
  assert!(r.is_err());
}

// == 20. at_most(1) boundary ==================================================

fn parse_rw_at_most_1<'inp, Ctx: TestCx<'inp, RWError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  parse_num_rw
    .repeated_while(decide_num_rw::<Ctx>)
    .at_most(1)
    .collect()
    .parse_input(inp)
}

#[test]
fn test_repeated_while_at_most_1_single() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_at_most_1, "7+");
  assert_eq!(r.unwrap(), vec![7]);
}

#[test]
fn test_repeated_while_at_most_1_exceeded() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_at_most_1, "7 8+");
  assert!(r.is_err());
}

// == 21. Delimited at_least exact boundary ====================================

#[test]
fn test_repeated_while_delimited_at_least_exact_min() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_delimited_at_least_2, "[1 2]+");
  assert_eq!(r.unwrap(), vec![1, 2]);
}

// == 22. Delimited bounded via chains =========================================

fn parse_rw_delimited_at_most_then_at_least<'inp, Ctx: TestCx<'inp, RWError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  parse_num_rw
    .repeated_while(decide_num_rw::<Ctx>)
    .at_most(4)
    .at_least(2)
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn test_repeated_while_delimited_at_most_then_at_least_ok() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_delimited_at_most_then_at_least, "[1 2 3]+");
  assert_eq!(r.unwrap(), vec![1, 2, 3]);
}

#[test]
fn test_repeated_while_delimited_at_most_then_at_least_too_few() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_delimited_at_most_then_at_least, "[1]+");
  assert!(r.is_err());
}

#[test]
fn test_repeated_while_delimited_at_most_then_at_least_too_many() {
  let r: Result<Vec<i64>, RWError> = run(parse_rw_delimited_at_most_then_at_least, "[1 2 3 4 5]+");
  assert!(r.is_err());
}

// == full container under Verbose: continues, records, and terminates =========

// With a capacity-1 container fed more elements than it can hold, the `repeated_while` loop
// reports the refusal ONCE — a container that refuses one push refuses every later one, so
// re-emitting per dropped element produced a count that climbed past the capacity it named.
// Under `Verbose` that call records the error and returns `Ok`, so the loop no longer
// short-circuits on the first overflow. It must still terminate: the loop's other exits (the
// condition returning `Stop`, or the element parser failing) are reached on any bounded input.
// The trailing `+` sentinel makes the condition return `Stop`, so the parse halts and returns.
//
// This pins the once-per-construct latch on the repeated wing; the payload it carries
// (`FullContainer(2, 1)`) is pinned across all eight drivers by `tests/end_state_parity.rs`
// case D, which this file's payload-free `RWError` cannot observe.
#[test]
fn test_repeated_while_full_container_verbose_records_and_terminates() {
  fn parse<'inp>(
    inp: &mut Input<'inp, ParserContext<'inp, TestLexer<'inp>, RWError, Verbose<RWError>>>,
  ) -> Result<Option<i64>, Failure<RWError>> {
    let out: Option<i64> = parse_num_rw
      .repeated_while(
        decide_num_rw::<ParserContext<'inp, TestLexer<'inp>, RWError, Verbose<RWError>>>,
      )
      .collect_with(None::<i64>)
      .parse_input(inp)?;
    // Only the first element fit into the capacity-1 container.
    assert_eq!(out, Some(1));
    // The overflow was recorded rather than aborting the parse — and recorded exactly once,
    // however many later pushes the full container went on to refuse.
    let recorded: usize = inp.emitter().errors().values().map(|v| v.len()).sum();
    assert_eq!(
      recorded, 1,
      "a full container reports its refusal once per construct, not once per dropped element"
    );
    Ok(out)
  }

  let r: Result<Option<i64>, RWError> = run_verbose(parse, "1 2 3+");
  assert_eq!(r.unwrap(), Some(1));
}

// == 12. Progress guard: a zero-consumption Continue cycle must terminate =====
//
// Regression tests for the `repeated_while` progress-guard parity: a condition
// that keeps answering `Continue` paired with an element parser that consumes nothing used to
// loop forever — `Repeated` had the cursor-compare guard, `RepeatedWhile` did not. The guard
// treats a no-progress cycle as end of elements, exactly as the `Repeated` family does.

/// "Parses" an element without consuming any input — the pathological pair for a `Continue`
/// condition, which sees the same lookahead on every cycle.
fn parse_consume_nothing_rw<'inp, Ctx: TestCx<'inp, RWError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, i64, Ctx> {
  let _ = inp;
  Ok(0)
}

#[test]
fn test_repeated_while_zero_consumption_terminates() {
  fn parse<'inp, Ctx: TestCx<'inp, RWError>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, Vec<i64>, Ctx> {
    parse_consume_nothing_rw
      .repeated_while(decide_num_rw::<Ctx>)
      .collect()
      .parse_input(inp)
  }

  // The lookahead is a `Num`, so the condition answers `Continue`; the element parser consumes
  // nothing. Without the guard this loops forever; with it, the first no-progress cycle stops
  // the repetition after its single pushed element.
  let r: Result<Vec<i64>, RWError> = run(parse, "1 2 3+");
  assert_eq!(
    r.unwrap(),
    vec![0],
    "the no-progress cycle stops after one element instead of looping"
  );
}

#[test]
fn test_repeated_while_delimited_zero_consumption_terminates() {
  fn parse<'inp, Ctx: TestCx<'inp, RWError>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, Vec<i64>, Ctx> {
    parse_consume_nothing_rw
      .repeated_while(decide_num_rw::<Ctx>)
      .delimited::<Bracket<(), (), ()>>()
      .collect()
      .parse_input(inp)
  }

  // Same pathological pair inside delimiters: the close-delimiter check keeps failing on `1`
  // and the condition keeps answering `Continue`. The guard breaks to the close-delimiter
  // epilogue, which reports the unclosed bracket through the fail-fast test emitter — the
  // parse terminates with an error instead of looping.
  let r: Result<Vec<i64>, RWError> = run(parse, "[1 2]+");
  assert!(
    r.is_err(),
    "the no-progress cycle terminates through the close-delimiter epilogue"
  );
}

// == 13. Committed-progress guard: leading-trivia twins =======================

#[test]
fn zero_width_element_with_leading_trivia_stops_after_one_element() {
  // The leading space in `" 1"` is skipped trivia, so the driver's decision peek jumps the
  // cache-front cursor to the token start without consuming anything. A cursor-keyed guard reads
  // that as progress and runs one extra cycle, pushing a phantom element; the committed-consumption
  // metric stops after the first.
  fn parse<'inp, Ctx: TestCx<'inp, RWError>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, Vec<i64>, Ctx> {
    let elem = |_inp: &mut Input<'inp, Ctx>| -> PResult<'inp, i64, Ctx> { Ok(0) };
    elem
      .repeated_while(decide_num_rw::<Ctx>)
      .collect()
      .parse_input(inp)
  }
  let r: Vec<i64> = run(parse, " 1").unwrap();
  assert_eq!(
    r.len(),
    1,
    "the committed-progress guard must stop after one element despite the leading trivia gap"
  );
}

#[test]
fn delimited_zero_width_element_with_leading_trivia_stops_after_one_element() {
  // The delimited twin: the space after the opener in `"[ 1]"` is the trivia gap. A `Verbose`
  // emitter keeps the drive going past the epilogue's close-position diagnostic so the element
  // count is observable — a cursor-keyed guard pushes two, the committed metric one.
  fn parse<'inp>(
    inp: &mut Input<'inp, ParserContext<'inp, TestLexer<'inp>, RWError, Verbose<RWError>>>,
  ) -> Result<Vec<i64>, Failure<RWError>> {
    let elem = |_inp: &mut Input<
      'inp,
      ParserContext<'inp, TestLexer<'inp>, RWError, Verbose<RWError>>,
    >|
     -> Result<i64, Failure<RWError>> { Ok(0) };
    elem
      .repeated_while(
        decide_num_rw::<ParserContext<'inp, TestLexer<'inp>, RWError, Verbose<RWError>>>,
      )
      .delimited::<Bracket<(), (), ()>>()
      .collect()
      .parse_input(inp)
  }
  let r: Vec<i64> = run_verbose(parse, "[ 1]").unwrap();
  assert_eq!(
    r.len(),
    1,
    "the committed-progress guard must stop after one element inside delimiters despite the trivia gap"
  );
}
