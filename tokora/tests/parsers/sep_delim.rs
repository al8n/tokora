//! Comprehensive tests for all separator policies combined with delimited
//! parsing and count modifiers (unbounded, at_least, at_most, bounded).
//!
//! Covers 8 policies x 4 count variants with multiple test types (success + error).

use crate::support::*;

// ── Element parser ────────────────────────────────────────────────────────────

fn try_num<'inp, Ctx: TestCx<'inp, E>>(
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
// 1. allow_leading
// ═══════════════════════════════════════════════════════════════════════════════

// ── 1a. allow_leading unbounded ───────────────────────────────────────────────

fn parse_al<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .allow_leading()
    .delimited_by_brackets()
    .collect()
    .parse_input(inp)
}

#[test]
fn allow_leading_unbounded_ok() {
  let r: Vec<i64> = run(parse_al, "[,1,2,3]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn allow_leading_unbounded_no_leading_ok() {
  let r: Vec<i64> = run(parse_al, "[1,2]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

// ── 1b. allow_leading at_least ────────────────────────────────────────────────

fn parse_al_at_least<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .allow_leading()
    .at_least(2)
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn allow_leading_at_least_ok() {
  let r: Vec<i64> = run(parse_al_at_least, "[,1,2,3]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn allow_leading_at_least_exact_min() {
  let r: Vec<i64> = run(parse_al_at_least, "[,1,2]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

// ── 1c. allow_leading at_most ─────────────────────────────────────────────────

fn parse_al_at_most<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .allow_leading()
    .at_most(3)
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn allow_leading_at_most_ok() {
  let r: Vec<i64> = run(parse_al_at_most, "[,1,2]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

#[test]
fn allow_leading_at_most_single() {
  let r: Vec<i64> = run(parse_al_at_most, "[,7]").unwrap();
  assert_eq!(r, vec![7]);
}

// ── 1d. allow_leading bounded ─────────────────────────────────────────────────

fn parse_al_bounded<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .allow_leading()
    .bounded(2, 4)
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn allow_leading_bounded_ok() {
  let r: Vec<i64> = run(parse_al_bounded, "[,1,2,3]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn allow_leading_bounded_at_max() {
  let r: Vec<i64> = run(parse_al_bounded, "[,1,2,3,4]").unwrap();
  assert_eq!(r, vec![1, 2, 3, 4]);
}

// ═══════════════════════════════════════════════════════════════════════════════
// 2. allow_trailing
// ═══════════════════════════════════════════════════════════════════════════════

// ── 2a. allow_trailing unbounded ──────────────────────────────────────────────

fn parse_at<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .allow_trailing()
    .delimited_by_brackets()
    .collect()
    .parse_input(inp)
}

#[test]
fn allow_trailing_unbounded_ok() {
  let r: Vec<i64> = run(parse_at, "[1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn allow_trailing_unbounded_no_trailing_ok() {
  let r: Vec<i64> = run(parse_at, "[1,2]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

// ── 2b. allow_trailing at_least ───────────────────────────────────────────────

fn parse_at_at_least<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .allow_trailing()
    .at_least(2)
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn allow_trailing_at_least_ok() {
  let r: Vec<i64> = run(parse_at_at_least, "[1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn allow_trailing_at_least_exact_min() {
  let r: Vec<i64> = run(parse_at_at_least, "[1,2,]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

// ── 2c. allow_trailing at_most ────────────────────────────────────────────────

fn parse_at_at_most<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .allow_trailing()
    .at_most(3)
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn allow_trailing_at_most_ok() {
  let r: Vec<i64> = run(parse_at_at_most, "[1,2,]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

#[test]
fn allow_trailing_at_most_at_max() {
  let r: Vec<i64> = run(parse_at_at_most, "[1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

// ── 2d. allow_trailing bounded ────────────────────────────────────────────────

fn parse_at_bounded<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .allow_trailing()
    .bounded(2, 4)
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn allow_trailing_bounded_ok() {
  let r: Vec<i64> = run(parse_at_bounded, "[1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn allow_trailing_bounded_at_max() {
  let r: Vec<i64> = run(parse_at_bounded, "[1,2,3,4,]").unwrap();
  assert_eq!(r, vec![1, 2, 3, 4]);
}

// ═══════════════════════════════════════════════════════════════════════════════
// 3. require_leading
// ═══════════════════════════════════════════════════════════════════════════════

// ── 3a. require_leading unbounded ─────────────────────────────────────────────

fn parse_rl<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .require_leading()
    .delimited_by_brackets()
    .collect()
    .parse_input(inp)
}

#[test]
fn require_leading_unbounded_ok() {
  let r: Vec<i64> = run(parse_rl, "[,1,2,3]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn require_leading_unbounded_missing_leading_err() {
  let r: Result<Vec<i64>, _> = run(parse_rl, "[1,2,3]");
  assert!(r.is_err());
}

// ── 3b. require_leading at_least ──────────────────────────────────────────────

fn parse_rl_at_least<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .require_leading()
    .at_least(2)
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn require_leading_at_least_ok() {
  let r: Vec<i64> = run(parse_rl_at_least, "[,1,2,3]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn require_leading_at_least_missing_leading_err() {
  let r: Result<Vec<i64>, _> = run(parse_rl_at_least, "[1,2,3]");
  assert!(r.is_err());
}

// ── 3c. require_leading at_most ───────────────────────────────────────────────

fn parse_rl_at_most<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .require_leading()
    .at_most(3)
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn require_leading_at_most_ok() {
  let r: Vec<i64> = run(parse_rl_at_most, "[,1,2]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

#[test]
fn require_leading_at_most_missing_leading_err() {
  let r: Result<Vec<i64>, _> = run(parse_rl_at_most, "[1,2]");
  assert!(r.is_err());
}

// ── 3d. require_leading bounded ───────────────────────────────────────────────

fn parse_rl_bounded<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .require_leading()
    .bounded(2, 4)
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn require_leading_bounded_ok() {
  let r: Vec<i64> = run(parse_rl_bounded, "[,1,2,3]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn require_leading_bounded_missing_leading_err() {
  let r: Result<Vec<i64>, _> = run(parse_rl_bounded, "[1,2,3]");
  assert!(r.is_err());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 4. require_trailing
// ═══════════════════════════════════════════════════════════════════════════════

// ── 4a. require_trailing unbounded ────────────────────────────────────────────

fn parse_rt<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .require_trailing()
    .delimited_by_brackets()
    .collect()
    .parse_input(inp)
}

#[test]
fn require_trailing_unbounded_ok() {
  let r: Vec<i64> = run(parse_rt, "[1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn require_trailing_unbounded_empty_ok() {
  // Empty brackets should succeed (no elements, no trailing needed)
  let r: Vec<i64> = run(parse_rt, "[]").unwrap();
  assert_eq!(r, Vec::<i64>::new());
}

// ── 4b. require_trailing at_least ─────────────────────────────────────────────

fn parse_rt_at_least<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .require_trailing()
    .at_least(2)
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn require_trailing_at_least_ok() {
  let r: Vec<i64> = run(parse_rt_at_least, "[1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn require_trailing_at_least_exact_min() {
  let r: Vec<i64> = run(parse_rt_at_least, "[1,2,]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

// ── 4c. require_trailing at_most ──────────────────────────────────────────────

fn parse_rt_at_most<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .require_trailing()
    .at_most(3)
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn require_trailing_at_most_ok() {
  let r: Vec<i64> = run(parse_rt_at_most, "[1,2,]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

#[test]
fn require_trailing_at_most_at_max() {
  let r: Vec<i64> = run(parse_rt_at_most, "[1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

// ── 4d. require_trailing bounded ──────────────────────────────────────────────

fn parse_rt_bounded<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .require_trailing()
    .bounded(2, 4)
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn require_trailing_bounded_ok() {
  let r: Vec<i64> = run(parse_rt_bounded, "[1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn require_trailing_bounded_at_max() {
  let r: Vec<i64> = run(parse_rt_bounded, "[1,2,3,4,]").unwrap();
  assert_eq!(r, vec![1, 2, 3, 4]);
}

// ═══════════════════════════════════════════════════════════════════════════════
// 5. allow_surrounded (allow_trailing + allow_leading)
// ═══════════════════════════════════════════════════════════════════════════════

// ── 5a. allow_surrounded unbounded ────────────────────────────────────────────

fn parse_as<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .allow_trailing()
    .allow_leading()
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn allow_surrounded_unbounded_both_ok() {
  let r: Vec<i64> = run(parse_as, "[,1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn allow_surrounded_unbounded_neither_ok() {
  let r: Vec<i64> = run(parse_as, "[1,2,3]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

// ── 5b. allow_surrounded at_least ─────────────────────────────────────────────

fn parse_as_at_least<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .allow_trailing()
    .at_least(2)
    .allow_leading()
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn allow_surrounded_at_least_ok() {
  let r: Vec<i64> = run(parse_as_at_least, "[,1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn allow_surrounded_at_least_exact_min() {
  let r: Vec<i64> = run(parse_as_at_least, "[,1,2,]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

// ── 5c. allow_surrounded at_most ──────────────────────────────────────────────

fn parse_as_at_most<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .allow_trailing()
    .at_most(3)
    .allow_leading()
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn allow_surrounded_at_most_ok() {
  let r: Vec<i64> = run(parse_as_at_most, "[,1,2,]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

#[test]
fn allow_surrounded_at_most_at_max() {
  let r: Vec<i64> = run(parse_as_at_most, "[,1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

// ── 5d. allow_surrounded bounded ──────────────────────────────────────────────

fn parse_as_bounded<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .allow_trailing()
    .bounded(2, 4)
    .allow_leading()
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn allow_surrounded_bounded_ok() {
  let r: Vec<i64> = run(parse_as_bounded, "[,1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn allow_surrounded_bounded_at_max() {
  let r: Vec<i64> = run(parse_as_bounded, "[,1,2,3,4,]").unwrap();
  assert_eq!(r, vec![1, 2, 3, 4]);
}

// ═══════════════════════════════════════════════════════════════════════════════
// 6. require_surrounded (require_trailing + require_leading)
// ═══════════════════════════════════════════════════════════════════════════════

// ── 6a. require_surrounded unbounded ──────────────────────────────────────────

fn parse_rs<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .require_trailing()
    .require_leading()
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn require_surrounded_unbounded_ok() {
  let r: Vec<i64> = run(parse_rs, "[,1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn require_surrounded_unbounded_missing_leading_err() {
  let r: Result<Vec<i64>, _> = run(parse_rs, "[1,2,3,]");
  assert!(r.is_err());
}

// ── 6b. require_surrounded at_least ───────────────────────────────────────────

fn parse_rs_at_least<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .require_trailing()
    .at_least(2)
    .require_leading()
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn require_surrounded_at_least_ok() {
  let r: Vec<i64> = run(parse_rs_at_least, "[,1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn require_surrounded_at_least_missing_leading_err() {
  let r: Result<Vec<i64>, _> = run(parse_rs_at_least, "[1,2,3,]");
  assert!(r.is_err());
}

// ── 6c. require_surrounded at_most ────────────────────────────────────────────

fn parse_rs_at_most<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .require_trailing()
    .at_most(3)
    .require_leading()
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn require_surrounded_at_most_ok() {
  let r: Vec<i64> = run(parse_rs_at_most, "[,1,2,]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

#[test]
fn require_surrounded_at_most_missing_leading_err() {
  let r: Result<Vec<i64>, _> = run(parse_rs_at_most, "[1,2,]");
  assert!(r.is_err());
}

// ── 6d. require_surrounded bounded ────────────────────────────────────────────

fn parse_rs_bounded<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .require_trailing()
    .bounded(2, 4)
    .require_leading()
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn require_surrounded_bounded_ok() {
  let r: Vec<i64> = run(parse_rs_bounded, "[,1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn require_surrounded_bounded_missing_leading_err() {
  let r: Result<Vec<i64>, _> = run(parse_rs_bounded, "[1,2,3,]");
  assert!(r.is_err());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 7. allow_leading_require_trailing (require_trailing + allow_leading)
// ═══════════════════════════════════════════════════════════════════════════════

// ── 7a. allow_leading_require_trailing unbounded ──────────────────────────────

fn parse_alrt<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .require_trailing()
    .allow_leading()
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn allow_leading_require_trailing_unbounded_ok() {
  let r: Vec<i64> = run(parse_alrt, "[,1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn allow_leading_require_trailing_unbounded_no_leading_ok() {
  let r: Vec<i64> = run(parse_alrt, "[1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

// ── 7b. allow_leading_require_trailing at_least ───────────────────────────────

fn parse_alrt_at_least<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .require_trailing()
    .at_least(2)
    .allow_leading()
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn allow_leading_require_trailing_at_least_ok() {
  let r: Vec<i64> = run(parse_alrt_at_least, "[,1,2,]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

#[test]
fn allow_leading_require_trailing_at_least_three() {
  let r: Vec<i64> = run(parse_alrt_at_least, "[,1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

// ── 7c. allow_leading_require_trailing at_most ────────────────────────────────

fn parse_alrt_at_most<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .require_trailing()
    .at_most(3)
    .allow_leading()
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn allow_leading_require_trailing_at_most_ok() {
  let r: Vec<i64> = run(parse_alrt_at_most, "[,1,2,]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

#[test]
fn allow_leading_require_trailing_at_most_at_max() {
  let r: Vec<i64> = run(parse_alrt_at_most, "[,1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

// ── 7d. allow_leading_require_trailing bounded ────────────────────────────────

fn parse_alrt_bounded<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .require_trailing()
    .bounded(2, 4)
    .allow_leading()
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn allow_leading_require_trailing_bounded_ok() {
  let r: Vec<i64> = run(parse_alrt_bounded, "[,1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn allow_leading_require_trailing_bounded_at_max() {
  let r: Vec<i64> = run(parse_alrt_bounded, "[,1,2,3,4,]").unwrap();
  assert_eq!(r, vec![1, 2, 3, 4]);
}

// ═══════════════════════════════════════════════════════════════════════════════
// 8. require_leading_allow_trailing (allow_trailing + require_leading)
// ═══════════════════════════════════════════════════════════════════════════════

// ── 8a. require_leading_allow_trailing unbounded ──────────────────────────────

fn parse_rlat<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .allow_trailing()
    .require_leading()
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn require_leading_allow_trailing_unbounded_ok() {
  let r: Vec<i64> = run(parse_rlat, "[,1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn require_leading_allow_trailing_unbounded_missing_leading_err() {
  let r: Result<Vec<i64>, _> = run(parse_rlat, "[1,2,3,]");
  assert!(r.is_err());
}

// ── 8b. require_leading_allow_trailing at_least ───────────────────────────────

fn parse_rlat_at_least<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .allow_trailing()
    .at_least(2)
    .require_leading()
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn require_leading_allow_trailing_at_least_ok() {
  let r: Vec<i64> = run(parse_rlat_at_least, "[,1,2,]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

#[test]
fn require_leading_allow_trailing_at_least_missing_leading_err() {
  let r: Result<Vec<i64>, _> = run(parse_rlat_at_least, "[1,2,]");
  assert!(r.is_err());
}

// ── 8c. require_leading_allow_trailing at_most ────────────────────────────────

fn parse_rlat_at_most<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .allow_trailing()
    .at_most(3)
    .require_leading()
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn require_leading_allow_trailing_at_most_ok() {
  let r: Vec<i64> = run(parse_rlat_at_most, "[,1,2,]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

#[test]
fn require_leading_allow_trailing_at_most_missing_leading_err() {
  let r: Result<Vec<i64>, _> = run(parse_rlat_at_most, "[1,2,]");
  assert!(r.is_err());
}

// ── 8d. require_leading_allow_trailing bounded ────────────────────────────────

fn parse_rlat_bounded<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .allow_trailing()
    .bounded(2, 4)
    .require_leading()
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn require_leading_allow_trailing_bounded_ok() {
  let r: Vec<i64> = run(parse_rlat_bounded, "[,1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn require_leading_allow_trailing_bounded_missing_leading_err() {
  let r: Result<Vec<i64>, _> = run(parse_rlat_bounded, "[1,2,3,]");
  assert!(r.is_err());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 9. Additional edge-case and success-path tests
// ═══════════════════════════════════════════════════════════════════════════════

// ── 1. allow_leading: extra success-path coverage ────────────────────────────

#[test]
fn allow_leading_unbounded_empty_ok() {
  let r: Vec<i64> = run(parse_al, "[]").unwrap();
  assert_eq!(r, Vec::<i64>::new());
}

#[test]
fn allow_leading_unbounded_single_ok() {
  let r: Vec<i64> = run(parse_al, "[1]").unwrap();
  assert_eq!(r, vec![1]);
}

#[test]
fn allow_leading_unbounded_leading_single_ok() {
  let r: Vec<i64> = run(parse_al, "[,1]").unwrap();
  assert_eq!(r, vec![1]);
}

#[test]
fn allow_leading_at_least_no_leading_ok() {
  let r: Vec<i64> = run(parse_al_at_least, "[1,2]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

#[test]
fn allow_leading_at_least_three_elements() {
  let r: Vec<i64> = run(parse_al_at_least, "[,1,2,3]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn allow_leading_at_most_exact_max() {
  let r: Vec<i64> = run(parse_al_at_most, "[,1,2,3]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn allow_leading_at_most_no_leading_ok() {
  let r: Vec<i64> = run(parse_al_at_most, "[1,2]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

#[test]
fn allow_leading_at_most_empty_ok() {
  let r: Vec<i64> = run(parse_al_at_most, "[]").unwrap();
  assert_eq!(r, Vec::<i64>::new());
}

#[test]
fn allow_leading_bounded_at_min() {
  let r: Vec<i64> = run(parse_al_bounded, "[,1,2]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

#[test]
fn allow_leading_bounded_no_leading_ok() {
  let r: Vec<i64> = run(parse_al_bounded, "[1,2,3]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

// ── 2. allow_trailing: extra success-path coverage ───────────────────────────

#[test]
fn allow_trailing_unbounded_empty_ok() {
  let r: Vec<i64> = run(parse_at, "[]").unwrap();
  assert_eq!(r, Vec::<i64>::new());
}

#[test]
fn allow_trailing_unbounded_single_ok() {
  let r: Vec<i64> = run(parse_at, "[1]").unwrap();
  assert_eq!(r, vec![1]);
}

#[test]
fn allow_trailing_unbounded_single_trailing_ok() {
  let r: Vec<i64> = run(parse_at, "[1,]").unwrap();
  assert_eq!(r, vec![1]);
}

#[test]
fn allow_trailing_at_least_no_trailing_ok() {
  let r: Vec<i64> = run(parse_at_at_least, "[1,2]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

#[test]
fn allow_trailing_at_least_three_elements() {
  let r: Vec<i64> = run(parse_at_at_least, "[1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn allow_trailing_at_most_exact_max() {
  let r: Vec<i64> = run(parse_at_at_most, "[1,2,3]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn allow_trailing_at_most_no_trailing_ok() {
  let r: Vec<i64> = run(parse_at_at_most, "[1,2]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

#[test]
fn allow_trailing_at_most_empty_ok() {
  let r: Vec<i64> = run(parse_at_at_most, "[]").unwrap();
  assert_eq!(r, Vec::<i64>::new());
}

#[test]
fn allow_trailing_bounded_at_min() {
  let r: Vec<i64> = run(parse_at_bounded, "[1,2,]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

#[test]
fn allow_trailing_bounded_no_trailing_ok() {
  let r: Vec<i64> = run(parse_at_bounded, "[1,2,3]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

// ── 3. require_leading: extra edge cases ─────────────────────────────────────

#[test]
fn require_leading_unbounded_empty_ok() {
  let r: Vec<i64> = run(parse_rl, "[]").unwrap();
  assert_eq!(r, Vec::<i64>::new());
}

#[test]
fn require_leading_unbounded_single_ok() {
  let r: Vec<i64> = run(parse_rl, "[,1]").unwrap();
  assert_eq!(r, vec![1]);
}

#[test]
fn require_leading_unbounded_many_ok() {
  let r: Vec<i64> = run(parse_rl, "[,1,2,3,4,5]").unwrap();
  assert_eq!(r, vec![1, 2, 3, 4, 5]);
}

#[test]
fn require_leading_at_least_exact_min() {
  let r: Vec<i64> = run(parse_rl_at_least, "[,1,2]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

#[test]
fn require_leading_at_least_above_min() {
  let r: Vec<i64> = run(parse_rl_at_least, "[,1,2,3,4]").unwrap();
  assert_eq!(r, vec![1, 2, 3, 4]);
}

#[test]
fn require_leading_at_most_at_max() {
  let r: Vec<i64> = run(parse_rl_at_most, "[,1,2,3]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn require_leading_at_most_single_ok() {
  let r: Vec<i64> = run(parse_rl_at_most, "[,1]").unwrap();
  assert_eq!(r, vec![1]);
}

#[test]
fn require_leading_bounded_at_min() {
  let r: Vec<i64> = run(parse_rl_bounded, "[,1,2]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

#[test]
fn require_leading_bounded_at_max() {
  let r: Vec<i64> = run(parse_rl_bounded, "[,1,2,3,4]").unwrap();
  assert_eq!(r, vec![1, 2, 3, 4]);
}

#[test]
fn require_leading_bounded_mid_range() {
  let r: Vec<i64> = run(parse_rl_bounded, "[,1,2,3]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

// ── 4. require_trailing: extra edge cases ────────────────────────────────────

#[test]
fn require_trailing_unbounded_single_trailing_ok() {
  let r: Vec<i64> = run(parse_rt, "[1,]").unwrap();
  assert_eq!(r, vec![1]);
}

#[test]
fn require_trailing_unbounded_many_ok() {
  let r: Vec<i64> = run(parse_rt, "[1,2,3,4,5,]").unwrap();
  assert_eq!(r, vec![1, 2, 3, 4, 5]);
}

#[test]
fn require_trailing_at_least_three_elements() {
  let r: Vec<i64> = run(parse_rt_at_least, "[1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn require_trailing_at_most_single_ok() {
  let r: Vec<i64> = run(parse_rt_at_most, "[1,]").unwrap();
  assert_eq!(r, vec![1]);
}

#[test]
fn require_trailing_bounded_at_min() {
  let r: Vec<i64> = run(parse_rt_bounded, "[1,2,]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

#[test]
fn require_trailing_bounded_mid_range() {
  let r: Vec<i64> = run(parse_rt_bounded, "[1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

// ── 5. allow_surrounded: extra edge cases ────────────────────────────────────

#[test]
fn allow_surrounded_unbounded_empty_ok() {
  let r: Vec<i64> = run(parse_as, "[]").unwrap();
  assert_eq!(r, Vec::<i64>::new());
}

#[test]
fn allow_surrounded_unbounded_single_ok() {
  let r: Vec<i64> = run(parse_as, "[1]").unwrap();
  assert_eq!(r, vec![1]);
}

#[test]
fn allow_surrounded_unbounded_only_leading_ok() {
  let r: Vec<i64> = run(parse_as, "[,1,2,3]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn allow_surrounded_unbounded_only_trailing_ok() {
  let r: Vec<i64> = run(parse_as, "[1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn allow_surrounded_unbounded_single_both_ok() {
  let r: Vec<i64> = run(parse_as, "[,1,]").unwrap();
  assert_eq!(r, vec![1]);
}

#[test]
fn allow_surrounded_at_least_only_leading_ok() {
  let r: Vec<i64> = run(parse_as_at_least, "[,1,2]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

#[test]
fn allow_surrounded_at_least_only_trailing_ok() {
  let r: Vec<i64> = run(parse_as_at_least, "[1,2,]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

#[test]
fn allow_surrounded_at_least_neither_ok() {
  let r: Vec<i64> = run(parse_as_at_least, "[1,2,3]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn allow_surrounded_at_most_single_ok() {
  let r: Vec<i64> = run(parse_as_at_most, "[,1,]").unwrap();
  assert_eq!(r, vec![1]);
}

#[test]
fn allow_surrounded_at_most_empty_ok() {
  let r: Vec<i64> = run(parse_as_at_most, "[]").unwrap();
  assert_eq!(r, Vec::<i64>::new());
}

#[test]
fn allow_surrounded_at_most_neither_ok() {
  let r: Vec<i64> = run(parse_as_at_most, "[1,2]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

#[test]
fn allow_surrounded_bounded_at_min() {
  let r: Vec<i64> = run(parse_as_bounded, "[,1,2,]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

#[test]
fn allow_surrounded_bounded_neither_ok() {
  let r: Vec<i64> = run(parse_as_bounded, "[1,2,3]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn allow_surrounded_bounded_only_leading_ok() {
  let r: Vec<i64> = run(parse_as_bounded, "[,1,2,3]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn allow_surrounded_bounded_only_trailing_ok() {
  let r: Vec<i64> = run(parse_as_bounded, "[1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

// ── 6. require_surrounded: extra edge cases ──────────────────────────────────

#[test]
fn require_surrounded_unbounded_empty_ok() {
  let r: Vec<i64> = run(parse_rs, "[]").unwrap();
  assert_eq!(r, Vec::<i64>::new());
}

#[test]
fn require_surrounded_unbounded_single_ok() {
  let r: Vec<i64> = run(parse_rs, "[,1,]").unwrap();
  assert_eq!(r, vec![1]);
}

#[test]
fn require_surrounded_unbounded_many_ok() {
  let r: Vec<i64> = run(parse_rs, "[,1,2,3,4,5,]").unwrap();
  assert_eq!(r, vec![1, 2, 3, 4, 5]);
}

#[test]
fn require_surrounded_unbounded_missing_leading_and_trailing_err() {
  let r: Result<Vec<i64>, _> = run(parse_rs, "[1,2,3]");
  assert!(r.is_err());
}

#[test]
fn require_surrounded_at_least_exact_min() {
  let r: Vec<i64> = run(parse_rs_at_least, "[,1,2,]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

#[test]
fn require_surrounded_at_least_above_min() {
  let r: Vec<i64> = run(parse_rs_at_least, "[,1,2,3,4,]").unwrap();
  assert_eq!(r, vec![1, 2, 3, 4]);
}

#[test]
fn require_surrounded_at_most_at_max() {
  let r: Vec<i64> = run(parse_rs_at_most, "[,1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn require_surrounded_at_most_single_ok() {
  let r: Vec<i64> = run(parse_rs_at_most, "[,1,]").unwrap();
  assert_eq!(r, vec![1]);
}

#[test]
fn require_surrounded_bounded_at_min() {
  let r: Vec<i64> = run(parse_rs_bounded, "[,1,2,]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

#[test]
fn require_surrounded_bounded_at_max() {
  let r: Vec<i64> = run(parse_rs_bounded, "[,1,2,3,4,]").unwrap();
  assert_eq!(r, vec![1, 2, 3, 4]);
}

#[test]
fn require_surrounded_bounded_mid_range() {
  let r: Vec<i64> = run(parse_rs_bounded, "[,1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

// ── 7. allow_leading_require_trailing: extra edge cases ──────────────────────

#[test]
fn allow_leading_require_trailing_unbounded_empty_ok() {
  let r: Vec<i64> = run(parse_alrt, "[]").unwrap();
  assert_eq!(r, Vec::<i64>::new());
}

#[test]
fn allow_leading_require_trailing_unbounded_single_trailing_ok() {
  let r: Vec<i64> = run(parse_alrt, "[1,]").unwrap();
  assert_eq!(r, vec![1]);
}

#[test]
fn allow_leading_require_trailing_unbounded_many_ok() {
  let r: Vec<i64> = run(parse_alrt, "[,1,2,3,4,5,]").unwrap();
  assert_eq!(r, vec![1, 2, 3, 4, 5]);
}

#[test]
fn allow_leading_require_trailing_unbounded_single_both_ok() {
  let r: Vec<i64> = run(parse_alrt, "[,1,]").unwrap();
  assert_eq!(r, vec![1]);
}

#[test]
fn allow_leading_require_trailing_at_least_no_leading_ok() {
  let r: Vec<i64> = run(parse_alrt_at_least, "[1,2,]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

#[test]
fn allow_leading_require_trailing_at_least_above_min() {
  let r: Vec<i64> = run(parse_alrt_at_least, "[,1,2,3,4,]").unwrap();
  assert_eq!(r, vec![1, 2, 3, 4]);
}

#[test]
fn allow_leading_require_trailing_at_most_no_leading_ok() {
  let r: Vec<i64> = run(parse_alrt_at_most, "[1,2,]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

#[test]
fn allow_leading_require_trailing_at_most_single_ok() {
  let r: Vec<i64> = run(parse_alrt_at_most, "[,1,]").unwrap();
  assert_eq!(r, vec![1]);
}

#[test]
fn allow_leading_require_trailing_bounded_at_min() {
  let r: Vec<i64> = run(parse_alrt_bounded, "[,1,2,]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

#[test]
fn allow_leading_require_trailing_bounded_no_leading_ok() {
  let r: Vec<i64> = run(parse_alrt_bounded, "[1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn allow_leading_require_trailing_bounded_mid_range() {
  let r: Vec<i64> = run(parse_alrt_bounded, "[,1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

// ── 8. require_leading_allow_trailing: extra edge cases ──────────────────────

#[test]
fn require_leading_allow_trailing_unbounded_empty_ok() {
  let r: Vec<i64> = run(parse_rlat, "[]").unwrap();
  assert_eq!(r, Vec::<i64>::new());
}

#[test]
fn require_leading_allow_trailing_unbounded_single_ok() {
  let r: Vec<i64> = run(parse_rlat, "[,1]").unwrap();
  assert_eq!(r, vec![1]);
}

#[test]
fn require_leading_allow_trailing_unbounded_with_trailing_ok() {
  let r: Vec<i64> = run(parse_rlat, "[,1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn require_leading_allow_trailing_unbounded_no_trailing_ok() {
  let r: Vec<i64> = run(parse_rlat, "[,1,2,3]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn require_leading_allow_trailing_unbounded_many_ok() {
  let r: Vec<i64> = run(parse_rlat, "[,1,2,3,4,5]").unwrap();
  assert_eq!(r, vec![1, 2, 3, 4, 5]);
}

#[test]
fn require_leading_allow_trailing_at_least_exact_min() {
  let r: Vec<i64> = run(parse_rlat_at_least, "[,1,2]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

#[test]
fn require_leading_allow_trailing_at_least_with_trailing_ok() {
  let r: Vec<i64> = run(parse_rlat_at_least, "[,1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn require_leading_allow_trailing_at_most_at_max() {
  let r: Vec<i64> = run(parse_rlat_at_most, "[,1,2,3]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn require_leading_allow_trailing_at_most_with_trailing_ok() {
  let r: Vec<i64> = run(parse_rlat_at_most, "[,1,2,]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

#[test]
fn require_leading_allow_trailing_at_most_single_ok() {
  let r: Vec<i64> = run(parse_rlat_at_most, "[,1]").unwrap();
  assert_eq!(r, vec![1]);
}

#[test]
fn require_leading_allow_trailing_bounded_at_min() {
  let r: Vec<i64> = run(parse_rlat_bounded, "[,1,2]").unwrap();
  assert_eq!(r, vec![1, 2]);
}

#[test]
fn require_leading_allow_trailing_bounded_at_max() {
  let r: Vec<i64> = run(parse_rlat_bounded, "[,1,2,3,4]").unwrap();
  assert_eq!(r, vec![1, 2, 3, 4]);
}

#[test]
fn require_leading_allow_trailing_bounded_with_trailing_ok() {
  let r: Vec<i64> = run(parse_rlat_bounded, "[,1,2,3,]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn require_leading_allow_trailing_bounded_mid_range() {
  let r: Vec<i64> = run(parse_rlat_bounded, "[,1,2,3]").unwrap();
  assert_eq!(r, vec![1, 2, 3]);
}

#[test]
fn zero_width_element_with_leading_trivia_stops_after_one_element() {
  // The space after the opener in `"[ 1]"` is the trivia gap: the separator-slot scan jumps the
  // cache-front cursor to the token start without consuming anything. A cursor-keyed guard reads
  // that as progress and runs one extra cycle, pushing a phantom second element (and a spurious
  // missing separator); the committed metric stops after the first. A `Verbose` emitter keeps the
  // drive past the epilogue's close-position diagnostic so the element count is observable.
  fn parse<'inp>(
    inp: &mut Input<'inp, ParserContext<'inp, TestLexer<'inp>, E, Verbose<E>>>,
  ) -> Result<Vec<i64>, Failure<E>> {
    let elem = |inp: &mut Input<'inp, ParserContext<'inp, TestLexer<'inp>, E, Verbose<E>>>|
     -> Result<ParseAttempt<i64>, Failure<E>> {
      let _ = inp.peek()?;
      Ok(ParseAttempt::Accept(0))
    };
    elem
      .separated_by_comma()
      .delimited_by_brackets()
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
