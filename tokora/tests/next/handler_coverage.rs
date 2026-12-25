use crate::support::*;
// Integration tests using a **recovering** emitter (returns Ok(()) for all errors)
// to exercise handler code paths that are unreachable with a fatal emitter.
// Covers: handle_leading_state, handle_separator_state, handle_element_state,
// handle_too_many_element, and handle_start_state across all handler combinations.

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
// 1. allow_trailing + unbounded
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_at_unbounded<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .allow_trailing()
    .collect()
    .parse_input(inp)
}

#[test]
fn at_unbounded_leading_sep_only() {
  // Input "," — hits handle_leading_state
  let r = run_silent(parse_at_unbounded, ",");
  assert!(r.is_ok());
}

#[test]
fn at_unbounded_trailing_sep() {
  // Input "1," — hits handle_separator_state
  let r = run_silent(parse_at_unbounded, "1,");
  assert!(r.is_ok());
}

#[test]
fn at_unbounded_leading_sep_recovery() {
  // Input ",1" — hits SeparatorStateHandler::handle_start_state with recovery
  let r = run_silent(parse_at_unbounded, ",1");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 2. allow_trailing + at_most
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_at_at_most_2<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .allow_trailing()
    .at_most(2)
    .collect()
    .parse_input(inp)
}

#[test]
fn at_at_most_leading_sep_only() {
  let r = run_silent(parse_at_at_most_2, ",");
  assert!(r.is_ok());
}

#[test]
fn at_at_most_trailing_sep() {
  let r = run_silent(parse_at_at_most_2, "1,");
  assert!(r.is_ok());
}

#[test]
fn at_at_most_overflow() {
  // Input "1, 2, 3" with at_most(2) — hits handle_too_many_element
  let r = run_silent(parse_at_at_most_2, "1,2,3");
  assert!(r.is_ok());
}

#[test]
fn at_at_most_overflow_trailing() {
  let r = run_silent(parse_at_at_most_2, "1,2,3,");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 3. allow_trailing + at_least
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_at_at_least_2<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .allow_trailing()
    .at_least(2)
    .collect()
    .parse_input(inp)
}

#[test]
fn at_at_least_leading_sep_only() {
  let r = run_silent(parse_at_at_least_2, ",");
  assert!(r.is_ok());
}

#[test]
fn at_at_least_trailing_sep() {
  let r = run_silent(parse_at_at_least_2, "1,");
  assert!(r.is_ok());
}

#[test]
fn at_at_least_too_few_recovery() {
  // Input "1" with at_least(2) — too few, but recovering
  let r = run_silent(parse_at_at_least_2, "1");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 4. allow_trailing + bounded
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_at_bounded_1_3<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .allow_trailing()
    .bounded(1, 3)
    .collect()
    .parse_input(inp)
}

#[test]
fn at_bounded_leading_sep_only() {
  let r = run_silent(parse_at_bounded_1_3, ",");
  assert!(r.is_ok());
}

#[test]
fn at_bounded_trailing_sep() {
  let r = run_silent(parse_at_bounded_1_3, "1,");
  assert!(r.is_ok());
}

#[test]
fn at_bounded_overflow() {
  let r = run_silent(parse_at_bounded_1_3, "1,2,3,4");
  assert!(r.is_ok());
}

#[test]
fn at_bounded_too_few_recovery() {
  let r = run_silent(parse_at_bounded_1_3, "");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 5. allow_leading + at_most
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_al_at_most_2<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .allow_leading()
    .at_most(2)
    .collect()
    .parse_input(inp)
}

#[test]
fn al_at_most_trailing_sep() {
  // Trailing sep with allow_leading — hits handle_separator_state
  let r = run_silent(parse_al_at_most_2, "1,");
  assert!(r.is_ok());
}

#[test]
fn al_at_most_overflow() {
  let r = run_silent(parse_al_at_most_2, ",1,2,3");
  assert!(r.is_ok());
}

#[test]
fn al_at_most_overflow_no_leading() {
  let r = run_silent(parse_al_at_most_2, "1,2,3");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 6. allow_leading + at_least
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_al_at_least_2<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .allow_leading()
    .at_least(2)
    .collect()
    .parse_input(inp)
}

#[test]
fn al_at_least_trailing_sep() {
  let r = run_silent(parse_al_at_least_2, "1,2,");
  assert!(r.is_ok());
}

#[test]
fn al_at_least_too_few_recovery() {
  let r = run_silent(parse_al_at_least_2, ",1");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 7. allow_leading + bounded
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_al_bounded_1_3<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .allow_leading()
    .bounded(1, 3)
    .collect()
    .parse_input(inp)
}

#[test]
fn al_bounded_trailing_sep() {
  let r = run_silent(parse_al_bounded_1_3, "1,");
  assert!(r.is_ok());
}

#[test]
fn al_bounded_overflow() {
  let r = run_silent(parse_al_bounded_1_3, ",1,2,3,4");
  assert!(r.is_ok());
}

#[test]
fn al_bounded_too_few_recovery() {
  let r = run_silent(parse_al_bounded_1_3, "");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 8. require_trailing + unbounded
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_rt_unbounded<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .require_trailing()
    .collect()
    .parse_input(inp)
}

#[test]
fn rt_unbounded_missing_trailing_recovery() {
  // Input "1" — hits handle_element_state (missing trailing sep)
  let r = run_silent(parse_rt_unbounded, "1");
  assert!(r.is_ok());
}

#[test]
fn rt_unbounded_leading_sep_only_recovery() {
  // Input "," — hits handle_leading_state
  let r = run_silent(parse_rt_unbounded, ",");
  assert!(r.is_ok());
}

#[test]
fn rt_unbounded_missing_trailing_multi_recovery() {
  // Input "1,2" — hits handle_element_state
  let r = run_silent(parse_rt_unbounded, "1,2");
  assert!(r.is_ok());
}

#[test]
fn rt_unbounded_leading_sep_recovery() {
  // Input ",1," — hits SeparatorStateHandler::handle_start_state with recovery
  let r = run_silent(parse_rt_unbounded, ",1,");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 9. require_trailing + at_most
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_rt_at_most_2<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .require_trailing()
    .at_most(2)
    .collect()
    .parse_input(inp)
}

#[test]
fn rt_at_most_missing_trailing_recovery() {
  let r = run_silent(parse_rt_at_most_2, "1");
  assert!(r.is_ok());
}

#[test]
fn rt_at_most_overflow_recovery() {
  let r = run_silent(parse_rt_at_most_2, "1,2,3,");
  assert!(r.is_ok());
}

#[test]
fn rt_at_most_overflow_no_trailing_recovery() {
  let r = run_silent(parse_rt_at_most_2, "1,2,3");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 10. require_trailing + at_least
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_rt_at_least_2<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .require_trailing()
    .at_least(2)
    .collect()
    .parse_input(inp)
}

#[test]
fn rt_at_least_missing_trailing_recovery() {
  let r = run_silent(parse_rt_at_least_2, "1,2");
  assert!(r.is_ok());
}

#[test]
fn rt_at_least_too_few_recovery() {
  let r = run_silent(parse_rt_at_least_2, "1,");
  assert!(r.is_ok());
}

#[test]
fn rt_at_least_too_few_no_trailing_recovery() {
  let r = run_silent(parse_rt_at_least_2, "1");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 11. require_trailing + bounded
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_rt_bounded_1_3<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .require_trailing()
    .bounded(1, 3)
    .collect()
    .parse_input(inp)
}

#[test]
fn rt_bounded_missing_trailing_recovery() {
  let r = run_silent(parse_rt_bounded_1_3, "1");
  assert!(r.is_ok());
}

#[test]
fn rt_bounded_overflow_recovery() {
  let r = run_silent(parse_rt_bounded_1_3, "1,2,3,4,");
  assert!(r.is_ok());
}

#[test]
fn rt_bounded_overflow_no_trailing_recovery() {
  let r = run_silent(parse_rt_bounded_1_3, "1,2,3,4");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 12. require_leading + unbounded
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_rl_unbounded<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .require_leading()
    .collect()
    .parse_input(inp)
}

#[test]
fn rl_unbounded_missing_leading_recovery() {
  // Input "1" — hits ContinueStateHandler::handle_start_state (missing leading)
  let r = run_silent(parse_rl_unbounded, "1");
  assert!(r.is_ok());
}

#[test]
fn rl_unbounded_trailing_sep_recovery() {
  // Input ",1," — hits handle_separator_state (unexpected trailing)
  let r = run_silent(parse_rl_unbounded, ",1,");
  assert!(r.is_ok());
}

#[test]
fn rl_unbounded_leading_only_recovery() {
  // Input "," — hits handle_leading_state
  let r = run_silent(parse_rl_unbounded, ",");
  assert!(r.is_ok());
}

#[test]
fn rl_unbounded_missing_leading_multi_recovery() {
  // Input "1,2" — missing leading, recovery continues
  let r = run_silent(parse_rl_unbounded, "1,2");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 13. require_leading + at_most
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_rl_at_most_2<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .require_leading()
    .at_most(2)
    .collect()
    .parse_input(inp)
}

#[test]
fn rl_at_most_trailing_sep_recovery() {
  let r = run_silent(parse_rl_at_most_2, ",1,");
  assert!(r.is_ok());
}

#[test]
fn rl_at_most_overflow_recovery() {
  let r = run_silent(parse_rl_at_most_2, ",1,2,3");
  assert!(r.is_ok());
}

#[test]
fn rl_at_most_missing_leading_recovery() {
  let r = run_silent(parse_rl_at_most_2, "1,2");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 14. require_leading + at_least
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_rl_at_least_2<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .require_leading()
    .at_least(2)
    .collect()
    .parse_input(inp)
}

#[test]
fn rl_at_least_missing_leading_recovery() {
  // Input "1,2" — missing leading, recovery
  let r = run_silent(parse_rl_at_least_2, "1,2");
  assert!(r.is_ok());
}

#[test]
fn rl_at_least_trailing_sep_recovery() {
  let r = run_silent(parse_rl_at_least_2, ",1,2,");
  assert!(r.is_ok());
}

#[test]
fn rl_at_least_too_few_recovery() {
  let r = run_silent(parse_rl_at_least_2, ",1");
  assert!(r.is_ok());
}

#[test]
fn rl_at_least_leading_only_recovery() {
  let r = run_silent(parse_rl_at_least_2, ",");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 15. require_leading + bounded
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_rl_bounded_1_3<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .require_leading()
    .bounded(1, 3)
    .collect()
    .parse_input(inp)
}

#[test]
fn rl_bounded_trailing_sep_recovery() {
  let r = run_silent(parse_rl_bounded_1_3, ",1,");
  assert!(r.is_ok());
}

#[test]
fn rl_bounded_overflow_recovery() {
  let r = run_silent(parse_rl_bounded_1_3, ",1,2,3,4");
  assert!(r.is_ok());
}

#[test]
fn rl_bounded_missing_leading_recovery() {
  let r = run_silent(parse_rl_bounded_1_3, "1,2");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 16. allow_leading_require_trailing + unbounded
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_alrt_unbounded<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .require_trailing()
    .allow_leading()
    .collect()
    .parse_input(inp)
}

#[test]
fn alrt_unbounded_missing_trailing_recovery() {
  let r = run_silent(parse_alrt_unbounded, "1");
  assert!(r.is_ok());
}

#[test]
fn alrt_unbounded_leading_sep_only_recovery() {
  let r = run_silent(parse_alrt_unbounded, ",");
  assert!(r.is_ok());
}

#[test]
fn alrt_unbounded_missing_trailing_multi_recovery() {
  let r = run_silent(parse_alrt_unbounded, "1,2");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 17. allow_leading_require_trailing + at_most
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_alrt_at_most_2<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .require_trailing()
    .at_most(2)
    .allow_leading()
    .collect()
    .parse_input(inp)
}

#[test]
fn alrt_at_most_overflow_recovery() {
  let r = run_silent(parse_alrt_at_most_2, "1,2,3,");
  assert!(r.is_ok());
}

#[test]
fn alrt_at_most_missing_trailing_recovery() {
  let r = run_silent(parse_alrt_at_most_2, "1,2");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 18. allow_leading_require_trailing + at_least
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_alrt_at_least_2<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .require_trailing()
    .at_least(2)
    .allow_leading()
    .collect()
    .parse_input(inp)
}

#[test]
fn alrt_at_least_missing_trailing_recovery() {
  let r = run_silent(parse_alrt_at_least_2, "1,2");
  assert!(r.is_ok());
}

#[test]
fn alrt_at_least_too_few_recovery() {
  let r = run_silent(parse_alrt_at_least_2, "1,");
  assert!(r.is_ok());
}

#[test]
fn alrt_at_least_leading_sep_only_recovery() {
  let r = run_silent(parse_alrt_at_least_2, ",");
  assert!(r.is_ok());
}

#[test]
fn alrt_at_least_missing_trailing_single_recovery() {
  let r = run_silent(parse_alrt_at_least_2, "1");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 19. allow_leading_require_trailing + bounded
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_alrt_bounded_1_3<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .require_trailing()
    .bounded(1, 3)
    .allow_leading()
    .collect()
    .parse_input(inp)
}

#[test]
fn alrt_bounded_overflow_recovery() {
  let r = run_silent(parse_alrt_bounded_1_3, ",1,2,3,4,");
  assert!(r.is_ok());
}

#[test]
fn alrt_bounded_missing_trailing_recovery() {
  let r = run_silent(parse_alrt_bounded_1_3, "1,2");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 20. require_leading_allow_trailing + unbounded
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_rlat_unbounded<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .allow_trailing()
    .require_leading()
    .collect()
    .parse_input(inp)
}

#[test]
fn rlat_unbounded_missing_leading_recovery() {
  let r = run_silent(parse_rlat_unbounded, "1");
  assert!(r.is_ok());
}

#[test]
fn rlat_unbounded_leading_only_recovery() {
  let r = run_silent(parse_rlat_unbounded, ",");
  assert!(r.is_ok());
}

#[test]
fn rlat_unbounded_missing_leading_multi_recovery() {
  let r = run_silent(parse_rlat_unbounded, "1,2");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 21. require_leading_allow_trailing + at_most
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_rlat_at_most_2<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .allow_trailing()
    .at_most(2)
    .require_leading()
    .collect()
    .parse_input(inp)
}

#[test]
fn rlat_at_most_overflow_recovery() {
  let r = run_silent(parse_rlat_at_most_2, ",1,2,3");
  assert!(r.is_ok());
}

#[test]
fn rlat_at_most_missing_leading_recovery() {
  let r = run_silent(parse_rlat_at_most_2, "1,2");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 22. require_leading_allow_trailing + at_least
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_rlat_at_least_2<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .allow_trailing()
    .at_least(2)
    .require_leading()
    .collect()
    .parse_input(inp)
}

#[test]
fn rlat_at_least_missing_leading_recovery() {
  let r = run_silent(parse_rlat_at_least_2, "1,2");
  assert!(r.is_ok());
}

#[test]
fn rlat_at_least_too_few_recovery() {
  let r = run_silent(parse_rlat_at_least_2, ",1");
  assert!(r.is_ok());
}

#[test]
fn rlat_at_least_leading_only_recovery() {
  let r = run_silent(parse_rlat_at_least_2, ",");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 23. require_leading_allow_trailing + bounded
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_rlat_bounded_1_3<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .allow_trailing()
    .bounded(1, 3)
    .require_leading()
    .collect()
    .parse_input(inp)
}

#[test]
fn rlat_bounded_overflow_recovery() {
  let r = run_silent(parse_rlat_bounded_1_3, ",1,2,3,4");
  assert!(r.is_ok());
}

#[test]
fn rlat_bounded_missing_leading_recovery() {
  let r = run_silent(parse_rlat_bounded_1_3, "1,2");
  assert!(r.is_ok());
}

#[test]
fn rlat_bounded_too_few_recovery() {
  let r = run_silent(parse_rlat_bounded_1_3, "");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 24. allow_surrounded + at_most (allow_trailing + allow_leading)
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_as_at_most_2<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .allow_trailing()
    .at_most(2)
    .allow_leading()
    .collect()
    .parse_input(inp)
}

#[test]
fn as_at_most_overflow_recovery() {
  let r = run_silent(parse_as_at_most_2, ",1,2,3,");
  assert!(r.is_ok());
}

#[test]
fn as_at_most_overflow_no_leading_recovery() {
  let r = run_silent(parse_as_at_most_2, "1,2,3");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 25. allow_surrounded + bounded (allow_trailing + allow_leading)
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_as_bounded_1_3<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .allow_trailing()
    .bounded(1, 3)
    .allow_leading()
    .collect()
    .parse_input(inp)
}

#[test]
fn as_bounded_overflow_recovery() {
  let r = run_silent(parse_as_bounded_1_3, ",1,2,3,4,");
  assert!(r.is_ok());
}

#[test]
fn as_bounded_too_few_recovery() {
  let r = run_silent(parse_as_bounded_1_3, "");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 26. require_surrounded + unbounded (require_trailing + require_leading)
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_rs_unbounded<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .require_trailing()
    .require_leading()
    .collect()
    .parse_input(inp)
}

#[test]
fn rs_unbounded_missing_trailing_recovery() {
  // Input ",1" — missing trailing sep
  let r = run_silent(parse_rs_unbounded, ",1");
  assert!(r.is_ok());
}

#[test]
fn rs_unbounded_missing_leading_recovery() {
  // Input "1," — missing leading sep
  let r = run_silent(parse_rs_unbounded, "1,");
  assert!(r.is_ok());
}

#[test]
fn rs_unbounded_leading_only_recovery() {
  // Input "," — hits handle_leading_state
  let r = run_silent(parse_rs_unbounded, ",");
  assert!(r.is_ok());
}

#[test]
fn rs_unbounded_missing_both_recovery() {
  // Input "1" — missing both leading and trailing
  let r = run_silent(parse_rs_unbounded, "1");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 27. require_surrounded + at_most
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_rs_at_most_2<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .require_trailing()
    .at_most(2)
    .require_leading()
    .collect()
    .parse_input(inp)
}

#[test]
fn rs_at_most_overflow_recovery() {
  let r = run_silent(parse_rs_at_most_2, ",1,2,3,");
  assert!(r.is_ok());
}

#[test]
fn rs_at_most_missing_both_recovery() {
  let r = run_silent(parse_rs_at_most_2, "1,2");
  assert!(r.is_ok());
}

#[test]
fn rs_at_most_missing_trailing_recovery() {
  let r = run_silent(parse_rs_at_most_2, ",1,2");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 28. require_surrounded + bounded
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_rs_bounded_1_3<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .require_trailing()
    .bounded(1, 3)
    .require_leading()
    .collect()
    .parse_input(inp)
}

#[test]
fn rs_bounded_missing_trailing_recovery() {
  let r = run_silent(parse_rs_bounded_1_3, ",1,2");
  assert!(r.is_ok());
}

#[test]
fn rs_bounded_missing_leading_recovery() {
  let r = run_silent(parse_rs_bounded_1_3, "1,2,");
  assert!(r.is_ok());
}

#[test]
fn rs_bounded_overflow_recovery() {
  let r = run_silent(parse_rs_bounded_1_3, ",1,2,3,4,");
  assert!(r.is_ok());
}

#[test]
fn rs_bounded_leading_only_recovery() {
  let r = run_silent(parse_rs_bounded_1_3, ",");
  assert!(r.is_ok());
}

#[test]
fn rs_bounded_missing_both_recovery() {
  let r = run_silent(parse_rs_bounded_1_3, "1");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 29. Plain bounded (handler/bounded.rs)
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_plain_bounded_2_4<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .bounded(2, 4)
    .collect()
    .parse_input(inp)
}

#[test]
fn plain_bounded_trailing_sep_recovery() {
  let r = run_silent(parse_plain_bounded_2_4, "1,2,");
  assert!(r.is_ok());
}

#[test]
fn plain_bounded_leading_sep_recovery() {
  let r = run_silent(parse_plain_bounded_2_4, ",1,2");
  assert!(r.is_ok());
}

#[test]
fn plain_bounded_too_few_recovery() {
  let r = run_silent(parse_plain_bounded_2_4, "1");
  assert!(r.is_ok());
}

#[test]
fn plain_bounded_overflow_recovery() {
  let r = run_silent(parse_plain_bounded_2_4, "1,2,3,4,5");
  assert!(r.is_ok());
}

#[test]
fn plain_bounded_empty_recovery() {
  let r = run_silent(parse_plain_bounded_2_4, "");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 30. Plain maximum (handler/maximum.rs)
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_plain_at_most_2<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .at_most(2)
    .collect()
    .parse_input(inp)
}

#[test]
fn plain_at_most_trailing_sep_recovery() {
  let r = run_silent(parse_plain_at_most_2, "1,2,");
  assert!(r.is_ok());
}

#[test]
fn plain_at_most_leading_sep_recovery() {
  let r = run_silent(parse_plain_at_most_2, ",1");
  assert!(r.is_ok());
}

#[test]
fn plain_at_most_overflow_recovery() {
  let r = run_silent(parse_plain_at_most_2, "1,2,3");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 31. Plain minimum (handler/minimum.rs)
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_plain_at_least_2<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .at_least(2)
    .collect()
    .parse_input(inp)
}

#[test]
fn plain_at_least_trailing_sep_recovery() {
  let r = run_silent(parse_plain_at_least_2, "1,2,");
  assert!(r.is_ok());
}

#[test]
fn plain_at_least_leading_sep_recovery() {
  let r = run_silent(parse_plain_at_least_2, ",1,2");
  assert!(r.is_ok());
}

#[test]
fn plain_at_least_too_few_recovery() {
  let r = run_silent(parse_plain_at_least_2, "1");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 32. Repeated (non-separated) handler coverage
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_repeated_at_most_2<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num.repeated().at_most(2).collect().parse_input(inp)
}

#[test]
fn repeated_at_most_overflow_recovery() {
  let r = run_silent(parse_repeated_at_most_2, "1 2 3");
  assert!(r.is_ok());
}

fn parse_repeated_bounded_2_4<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .repeated()
    .at_most(4)
    .at_least(2)
    .collect()
    .parse_input(inp)
}

#[test]
fn repeated_bounded_too_few_recovery() {
  let r = run_silent(parse_repeated_bounded_2_4, "1");
  assert!(r.is_ok());
}

#[test]
fn repeated_bounded_overflow_recovery() {
  let r = run_silent(parse_repeated_bounded_2_4, "1 2 3 4 5");
  assert!(r.is_ok());
}

fn parse_repeated_at_least_2<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num.repeated().at_least(2).collect().parse_input(inp)
}

#[test]
fn repeated_at_least_too_few_recovery() {
  let r = run_silent(parse_repeated_at_least_2, "1");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 33. handler/mod.rs — SeparatorHandler coverage for blackhole impls
// ═══════════════════════════════════════════════════════════════════════════════

// The PhantomData and ArrayDeque SeparatorHandler impls (lines 47-49, 57-59, 75)
// are covered transitively via the separated parser collecting into Vec (which
// uses Vec's SeparatorHandler). These are no-op impls invoked during parsing.

// ═══════════════════════════════════════════════════════════════════════════════
// 34. Additional edge cases: leading-only for combinations with bounded checks
// ═══════════════════════════════════════════════════════════════════════════════

#[test]
fn at_at_most_leading_sep_with_elem() {
  // ",1" with allow_trailing at_most — leading sep error then element
  let r = run_silent(parse_at_at_most_2, ",1");
  assert!(r.is_ok());
}

#[test]
fn rt_at_most_leading_sep_only_recovery() {
  let r = run_silent(parse_rt_at_most_2, ",");
  assert!(r.is_ok());
}

#[test]
fn rt_bounded_leading_sep_only_recovery() {
  let r = run_silent(parse_rt_bounded_1_3, ",");
  assert!(r.is_ok());
}

#[test]
fn rt_at_least_leading_sep_only_recovery() {
  let r = run_silent(parse_rt_at_least_2, ",");
  assert!(r.is_ok());
}

#[test]
fn rs_at_most_leading_only_recovery() {
  let r = run_silent(parse_rs_at_most_2, ",");
  assert!(r.is_ok());
}

#[test]
fn al_at_most_leading_only_recovery() {
  let r = run_silent(parse_al_at_most_2, ",1");
  assert!(r.is_ok());
}

#[test]
fn al_bounded_leading_only_recovery() {
  let r = run_silent(parse_al_bounded_1_3, ",1");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 35. Missing element after leading sep for require_leading variants
// ═══════════════════════════════════════════════════════════════════════════════

#[test]
fn rl_at_most_leading_only_recovery() {
  let r = run_silent(parse_rl_at_most_2, ",");
  assert!(r.is_ok());
}

#[test]
fn rl_bounded_leading_only_recovery() {
  let r = run_silent(parse_rl_bounded_1_3, ",");
  assert!(r.is_ok());
}

#[test]
fn rlat_at_most_leading_only_recovery() {
  let r = run_silent(parse_rlat_at_most_2, ",");
  assert!(r.is_ok());
}

#[test]
fn rlat_bounded_leading_only_recovery() {
  let r = run_silent(parse_rlat_bounded_1_3, ",");
  assert!(r.is_ok());
}

#[test]
fn alrt_at_most_leading_only_recovery() {
  let r = run_silent(parse_alrt_at_most_2, ",");
  assert!(r.is_ok());
}

#[test]
fn alrt_bounded_leading_only_recovery() {
  let r = run_silent(parse_alrt_bounded_1_3, ",");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 36. Missing separator tests (consecutive elements without commas)
//     These reach the `State::Element` arm of `handle_continue`, which reports the missing
//     separator and keeps parsing. The count bound is NOT checked here: it is checked once,
//     by the end-state pass, on the true parsed count. The mid-loop `handle_too_many_element`
//     hook these rows once exercised was deleted — it duplicated the end check with an
//     understated payload, and its only callers were these malformed-input arms, so it was
//     never a resource guard. Its coverage is retired, not lost: the end check owns the
//     maximum, and `end_state_parity.rs` case A pins one `TooMany` per construct across all
//     eight drivers.
// ═══════════════════════════════════════════════════════════════════════════════

// -- allow_trailing + at_most --
#[test]
fn at_at_most_missing_sep_recovery() {
  // "1 2 3" with at_most(2): parse 1 (Element), see 2 (no comma) → missing-separator report
  let r = run_silent(parse_at_at_most_2, "1 2 3");
  assert!(r.is_ok());
}

// -- allow_trailing + bounded --
#[test]
fn at_bounded_missing_sep_recovery() {
  let r = run_silent(parse_at_bounded_1_3, "1 2 3 4");
  assert!(r.is_ok());
}

// -- allow_leading + at_most --
#[test]
fn al_at_most_missing_sep_recovery() {
  let r = run_silent(parse_al_at_most_2, "1 2 3");
  assert!(r.is_ok());
}

// -- allow_leading + bounded --
#[test]
fn al_bounded_missing_sep_recovery() {
  let r = run_silent(parse_al_bounded_1_3, "1 2 3 4");
  assert!(r.is_ok());
}

// -- allow_leading_require_trailing + at_most --
#[test]
fn alrt_at_most_missing_sep_recovery() {
  let r = run_silent(parse_alrt_at_most_2, "1 2 3");
  assert!(r.is_ok());
}

// -- allow_leading_require_trailing + bounded --
#[test]
fn alrt_bounded_missing_sep_recovery() {
  let r = run_silent(parse_alrt_bounded_1_3, "1 2 3 4");
  assert!(r.is_ok());
}

// -- allow_surrounded + at_most --
#[test]
fn as_at_most_missing_sep_recovery() {
  let r = run_silent(parse_as_at_most_2, "1 2 3");
  assert!(r.is_ok());
}

// -- allow_surrounded + bounded --
#[test]
fn as_bounded_missing_sep_recovery() {
  let r = run_silent(parse_as_bounded_1_3, "1 2 3 4");
  assert!(r.is_ok());
}

// -- require_trailing + at_most --
#[test]
fn rt_at_most_missing_sep_recovery() {
  let r = run_silent(parse_rt_at_most_2, "1 2 3");
  assert!(r.is_ok());
}

// -- require_trailing + bounded --
#[test]
fn rt_bounded_missing_sep_recovery() {
  let r = run_silent(parse_rt_bounded_1_3, "1 2 3 4");
  assert!(r.is_ok());
}

// -- require_leading + at_most --
#[test]
fn rl_at_most_missing_sep_recovery() {
  let r = run_silent(parse_rl_at_most_2, "1 2 3");
  assert!(r.is_ok());
}

// -- require_leading + bounded --
#[test]
fn rl_bounded_missing_sep_recovery() {
  let r = run_silent(parse_rl_bounded_1_3, "1 2 3 4");
  assert!(r.is_ok());
}

// -- require_leading_allow_trailing + at_most --
#[test]
fn rlat_at_most_missing_sep_recovery() {
  let r = run_silent(parse_rlat_at_most_2, "1 2 3");
  assert!(r.is_ok());
}

// -- require_leading_allow_trailing + bounded --
#[test]
fn rlat_bounded_missing_sep_recovery() {
  let r = run_silent(parse_rlat_bounded_1_3, "1 2 3 4");
  assert!(r.is_ok());
}

// -- require_surrounded + at_most --
#[test]
fn rs_at_most_missing_sep_recovery() {
  let r = run_silent(parse_rs_at_most_2, "1 2 3");
  assert!(r.is_ok());
}

// -- require_surrounded + bounded --
#[test]
fn rs_bounded_missing_sep_recovery() {
  let r = run_silent(parse_rs_bounded_1_3, "1 2 3 4");
  assert!(r.is_ok());
}

// -- plain bounded (With<Minimum, Maximum>) --
#[test]
fn plain_bounded_missing_sep_recovery() {
  let r = run_silent(parse_plain_bounded_2_4, "1 2 3 4 5");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 37. Plain bounded handle_leading_state — input "," with plain bounded
// ═══════════════════════════════════════════════════════════════════════════════

#[test]
fn plain_bounded_leading_only_recovery() {
  // "," alone hits EndStateHandler::handle_leading_state for With<Minimum, Maximum>
  let r = run_silent(parse_plain_bounded_2_4, ",");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 38. Plain maximum/minimum handle_leading_state — input "," alone
// ═══════════════════════════════════════════════════════════════════════════════

#[test]
fn plain_at_most_leading_only_recovery() {
  // "," alone hits EndStateHandler::handle_leading_state for Maximum
  let r = run_silent(parse_plain_at_most_2, ",");
  assert!(r.is_ok());
}

#[test]
fn plain_at_least_leading_only_recovery() {
  // "," alone hits EndStateHandler::handle_leading_state for Minimum
  let r = run_silent(parse_plain_at_least_2, ",");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// 39. Plain maximum/minimum handle_separator_state — input "1," (trailing sep)
// ═══════════════════════════════════════════════════════════════════════════════

// plain_at_most already has trailing sep test (plain_at_most_trailing_sep_recovery)
// plain_at_least already has trailing sep test (plain_at_least_trailing_sep_recovery)
// But we also need the separator-only-after-leading case to ensure full coverage.

// ═══════════════════════════════════════════════════════════════════════════════
// 40. EndStateHandler::handle_start_state for composite types (empty input)
// ═══════════════════════════════════════════════════════════════════════════════

#[test]
fn alrt_unbounded_empty_input_recovery() {
  // "" hits EndStateHandler::handle_start_state for AllowLeading<RequireTrailing<Unbounded>>
  let r = run_silent(parse_alrt_unbounded, "");
  assert!(r.is_ok());
}

#[test]
fn alrt_at_least_empty_input_recovery() {
  // "" hits EndStateHandler::handle_start_state for AllowLeading<RequireTrailing<AtLeast>>
  let r = run_silent(parse_alrt_at_least_2, "");
  assert!(r.is_ok());
}

#[test]
fn rlat_unbounded_empty_input_recovery() {
  // "" hits EndStateHandler::handle_start_state for RequireLeading<AllowTrailing<Unbounded>>
  let r = run_silent(parse_rlat_unbounded, "");
  assert!(r.is_ok());
}

#[test]
fn rlat_at_least_empty_input_recovery() {
  // "" hits EndStateHandler::handle_start_state for RequireLeading<AllowTrailing<AtLeast>>
  let r = run_silent(parse_rlat_at_least_2, "");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// Merged from handler_emitter_coverage.rs
//
// Coverage tests for:
// - `combinator/many/handler/mod.rs` lines 47-49, 57-59, 75, 228-237, 245-254, 270, 277
//   — SeparatorHandler and DelimiterHandler impls on `()`, `PhantomData<T>`,
//     and `ArrayDeque` (exercised by running parsers that collect into those types)
// - `emitter/mod.rs` lines 170, 177, 181, 188, 192, 196, 200, 204
//   — `&mut U` delegation impl for `Emitter`
// - `emitter/pratt.rs` lines 30, 37, 41, 48
//   — `&mut U` delegation impl for `PrattEmitter`
// - `emitter/separated/` files
//   — `&mut U` delegation impls for separated emitter traits
// ═══════════════════════════════════════════════════════════════════════════════

// ── Error type (emitter coverage) ─────────────────────────────────────────────

#[derive(Debug)]
enum Err {
  Any,
}

impl From<()> for Err {
  fn from(_: ()) -> Self {
    Err::Any
  }
}

impl<D, S, Lang: ?Sized> From<Unclosed<D, S, Lang>> for Err {
  fn from(_: Unclosed<D, S, Lang>) -> Self {
    Err::Any
  }
}

impl<'a, T, Kind: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, Kind, S, Lang>> for Err {
  fn from(_: UnexpectedToken<'a, T, Kind, S, Lang>) -> Self {
    Err::Any
  }
}

impl<S, Lang: ?Sized> From<TooFew<S, Lang>> for Err {
  fn from(_: TooFew<S, Lang>) -> Self {
    Err::Any
  }
}

impl<S, Lang: ?Sized> From<TooMany<S, Lang>> for Err {
  fn from(_: TooMany<S, Lang>) -> Self {
    Err::Any
  }
}

impl<S, Lang: ?Sized> From<FullContainer<S, Lang>> for Err {
  fn from(_: FullContainer<S, Lang>) -> Self {
    Err::Any
  }
}

impl From<UnexpectedEot<usize, (), TokenKind>> for Err {
  fn from(_: UnexpectedEot<usize, (), TokenKind>) -> Self {
    Err::Any
  }
}

impl<'a, Kind: Clone, O, At: Position, Lang: ?Sized> From<MissingSeparator<'a, Kind, O, At, Lang>>
  for Err
{
  fn from(_: MissingSeparator<'a, Kind, O, At, Lang>) -> Self {
    Err::Any
  }
}

impl<O, Lang: ?Sized> From<MissingSyntax<O, Lang>> for Err {
  fn from(_: MissingSyntax<O, Lang>) -> Self {
    Err::Any
  }
}

impl<'a, T, Kind: Clone, S, At: Edge, Lang: ?Sized>
  From<UnexpectedSeparator<'a, T, Kind, S, At, Lang>> for Err
{
  fn from(_: UnexpectedSeparator<'a, T, Kind, S, At, Lang>) -> Self {
    Err::Any
  }
}

// ── Minimal tracking emitter ─────────────────────────────────────────────────

// ── Element parser helper (emitter coverage) ──────────────────────────────────

fn try_num_emitter<'inp, Ctx: TestCx<'inp, Err>>(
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
// emitter/mod.rs — &mut U delegation for Emitter (lines 170, 177, 181, 188,
//                   192, 196, 200, 204)
// Calling a method on `&mut emitter` explicitly invokes the &mut U forwarding
// impl rather than the concrete impl.
// ═══════════════════════════════════════════════════════════════════════════════

// ═══════════════════════════════════════════════════════════════════════════════
// emitter/pratt.rs — &mut U delegation for PrattEmitter (lines 30, 37, 41, 48)
// ═══════════════════════════════════════════════════════════════════════════════

// ═══════════════════════════════════════════════════════════════════════════════
// emitter/separated/mod.rs — &mut U delegation for SeparatedEmitter
// ═══════════════════════════════════════════════════════════════════════════════

// ═══════════════════════════════════════════════════════════════════════════════
// emitter/separated/unexpected_leading.rs — &mut U delegation
// ═══════════════════════════════════════════════════════════════════════════════

// ═══════════════════════════════════════════════════════════════════════════════
// emitter/separated/unexpected_trailing.rs — &mut U delegation
// ═══════════════════════════════════════════════════════════════════════════════

// ═══════════════════════════════════════════════════════════════════════════════
// emitter/separated/missing_leading.rs — &mut U delegation
// ═══════════════════════════════════════════════════════════════════════════════

// ═══════════════════════════════════════════════════════════════════════════════
// emitter/separated/missing_trailing.rs — &mut U delegation
// ═══════════════════════════════════════════════════════════════════════════════

// ═══════════════════════════════════════════════════════════════════════════════
// combinator/many/handler/mod.rs — SeparatorHandler impl for ()
// (lines 47-49)
//
// To exercise on_separator for (), we run a separated parser that collects
// into () — the library calls container.on_separator() during parsing.
// ═══════════════════════════════════════════════════════════════════════════════

fn sep_into_unit<'inp, Ctx: TestCx<'inp, Err>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, (), Ctx> {
  try_num_emitter
    .separated_by_comma()
    .collect()
    .parse_input(inp)
}

#[test]
fn separator_handler_unit_via_parser() {
  // Parsing "1,2,3" collecting into () triggers on_separator on ()
  let r: Result<(), _> = run_silent(sep_into_unit, "1,2,3");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// combinator/many/handler/mod.rs — SeparatorHandler impl for PhantomData<T>
// (lines 57-59)
//
// Collect into PhantomData<i64> — triggers on_separator for PhantomData.
// ═══════════════════════════════════════════════════════════════════════════════

fn sep_into_phantom<'inp, Ctx: TestCx<'inp, Err>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, core::marker::PhantomData<i64>, Ctx> {
  try_num_emitter
    .separated_by_comma()
    .collect()
    .parse_input(inp)
}

#[test]
fn separator_handler_phantom_data_via_parser() {
  let r: Result<core::marker::PhantomData<i64>, _> = run_silent(sep_into_phantom, "1,2,3");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// combinator/many/handler/mod.rs — SeparatorHandler impl for ArrayDeque
// (line 75)
//
// Collect into ArrayDeque<i64, U2>.
// ═══════════════════════════════════════════════════════════════════════════════

fn sep_into_gad<'inp, Ctx: TestCx<'inp, Err>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, ArrayDeque<i64, U2>, Ctx> {
  try_num_emitter
    .separated_by_comma()
    .collect()
    .parse_input(inp)
}

#[test]
fn separator_handler_gad_via_parser() {
  // Parse 2 elements (capacity of U2 GAD)
  let r: Result<ArrayDeque<i64, U2>, _> = run_silent(sep_into_gad, "1,2");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// combinator/many/handler/mod.rs — SeparatorHandler impl for Ignored<T>
// (line 68 via @generic macro)
//
// Collect into Ignored<i64> — triggers on_separator for Ignored.
// ═══════════════════════════════════════════════════════════════════════════════

fn sep_into_ignored<'inp, Ctx: TestCx<'inp, Err>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Ignored<i64>, Ctx> {
  try_num_emitter
    .separated_by_comma()
    .collect()
    .parse_input(inp)
}

#[test]
fn separator_handler_ignored_via_parser() {
  let r: Result<Ignored<i64>, _> = run_silent(sep_into_ignored, "1,2,3");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// combinator/many/handler/mod.rs — DelimiterHandler impls on (), PhantomData, GAD
// (lines 228-237, 245-254, 270, 277)
//
// Delimited parsers call on_open_delimiter and on_close_delimiter on the
// container type. Using bracket-delimited parsers with those container types
// exercises those impls.
// ═══════════════════════════════════════════════════════════════════════════════

fn delim_into_unit<'inp, Ctx: TestCx<'inp, Err>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, (), Ctx> {
  use tokora::punct::Bracket;
  try_num_emitter
    .separated_by_comma()
    .delimited::<Bracket>()
    .collect()
    .parse_input(inp)
}

#[test]
fn delimiter_handler_unit_via_parser() {
  // "[1,2,3]" exercises on_open_delimiter and on_close_delimiter for ()
  let r: Result<(), _> = run_silent(delim_into_unit, "[1,2,3]");
  assert!(r.is_ok());
}

fn delim_into_phantom<'inp, Ctx: TestCx<'inp, Err>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, core::marker::PhantomData<i64>, Ctx> {
  use tokora::punct::Bracket;
  try_num_emitter
    .separated_by_comma()
    .delimited::<Bracket>()
    .collect()
    .parse_input(inp)
}

#[test]
fn delimiter_handler_phantom_data_via_parser() {
  let r: Result<core::marker::PhantomData<i64>, _> = run_silent(delim_into_phantom, "[1,2]");
  assert!(r.is_ok());
}

fn delim_into_gad<'inp, Ctx: TestCx<'inp, Err>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, ArrayDeque<i64, U2>, Ctx> {
  use tokora::punct::Bracket;
  try_num_emitter
    .separated_by_comma()
    .delimited::<Bracket>()
    .collect()
    .parse_input(inp)
}

#[test]
fn delimiter_handler_gad_via_parser() {
  let r: Result<ArrayDeque<i64, U2>, _> = run_silent(delim_into_gad, "[1,2]");
  assert!(r.is_ok());
}

fn delim_into_ignored<'inp, Ctx: TestCx<'inp, Err>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Ignored<i64>, Ctx> {
  use tokora::punct::Bracket;
  try_num_emitter
    .separated_by_comma()
    .delimited::<Bracket>()
    .collect()
    .parse_input(inp)
}

#[test]
fn delimiter_handler_ignored_via_parser() {
  let r: Result<Ignored<i64>, _> = run_silent(delim_into_ignored, "[1,2,3]");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// emitter/cst.rs — &mut U delegation for CstEmitter (the W3 forwarding-gap class)
// A defaulted CST method the `&mut U` blanket impl failed to forward would resolve
// to the *default no-op* on `&mut E` — the exact configuration parse_partial
// round-threading uses — silently dropping the whole tree while diagnostics flow.
// Drive every method through the blanket impl and assert it reaches the inner
// emitter's override, without touching the diagnostic tally.
// ═══════════════════════════════════════════════════════════════════════════════

// ── `&mut E` is an emitter that forwards each method ────────────────────────

mod mut_ref {
  use tokora::{
    error::MissingToken,
    next::{
      Answer,
      problem::{Leading, Problem, ProblemKind, Trailing, UnexpectedSeparator},
    },
  };

  use crate::support::*;

  /// Writes down what it is told, and answers with a mark of its own.
  #[derive(Default)]
  struct Tracking {
    told: Vec<Option<ProblemKind>>,
    lexer: usize,
    errors: usize,
    marks: usize,
  }

  impl<'inp> Emitter<'inp, TestLexer<'inp>, ()> for Tracking {
    type Mark = usize;

    fn mark(&mut self) -> usize {
      self.marks
    }

    fn rewind(&mut self, _: &usize, _: usize) {}

    fn error(&mut self, _: SimpleSpan, _: ()) -> Answer<'inp, TestLexer<'inp>, ()> {
      self.errors += 1;
      Ok(())
    }

    fn lexer_error(&mut self, _: SimpleSpan, (): ()) -> Answer<'inp, TestLexer<'inp>, ()> {
      self.lexer += 1;
      Ok(())
    }

    fn problem<P: Problem<'inp, TestLexer<'inp>>>(
      &mut self,
      _: SimpleSpan,
      _: P,
    ) -> Answer<'inp, TestLexer<'inp>, ()>
    where
      (): From<P>,
    {
      self.told.push(P::KIND);
      Ok(())
    }
  }

  fn tell<'inp, M, P>(mut emitter: M, problem: P)
  where
    M: Emitter<'inp, TestLexer<'inp>, ()>,
    P: Problem<'inp, TestLexer<'inp>>,
    (): From<P>,
  {
    emitter
      .problem(SimpleSpan::new(0usize, 1usize), problem)
      .expect("it goes on");
  }

  /// What the borrowed emitter passes on of `problem`.
  fn passed<'inp, P>(problem: P) -> Vec<Option<ProblemKind>>
  where
    P: Problem<'inp, TestLexer<'inp>>,
    (): From<P>,
  {
    let mut tracking = Tracking::default();
    tell(&mut tracking, problem);
    tracking.told
  }

  fn comma() -> CowStr {
    CowStr::from_static(",")
  }

  fn token() -> UnexpectedToken<'static, Token, TokenKind, SimpleSpan> {
    UnexpectedToken::new(SimpleSpan::new(0usize, 1usize))
  }

  #[test]
  fn emitter_mut_ref_emit_lexer_error() {
    let mut emitter = Tracking::default();
    <&mut Tracking as Emitter<'_, TestLexer<'_>, ()>>::lexer_error(
      &mut &mut emitter,
      SimpleSpan::new(0usize, 1usize),
      (),
    )
    .expect("it goes on");
    assert_eq!(emitter.lexer, 1);
  }

  #[test]
  fn emitter_mut_ref_emit_unexpected_token() {
    assert_eq!(passed(token()), [Some(ProblemKind::UnexpectedToken)]);
  }

  #[test]
  fn emitter_mut_ref_emit_error() {
    let mut emitter = Tracking::default();
    <&mut Tracking as Emitter<'_, TestLexer<'_>, ()>>::error(
      &mut &mut emitter,
      SimpleSpan::new(0usize, 1usize),
      (),
    )
    .expect("it goes on");
    assert_eq!(emitter.errors, 1);
  }

  #[test]
  fn emitter_mut_ref_forwards_the_mark() {
    let mut emitter = Tracking {
      marks: 3,
      ..Tracking::default()
    };
    let mark = <&mut Tracking as Emitter<'_, TestLexer<'_>, ()>>::mark(&mut &mut emitter);
    assert_eq!(mark, 3, "the mark is the inner emitter's");
  }

  #[cfg(feature = "pratt")]
  #[test]
  fn pratt_emitter_mut_ref_emit_lhs() {
    let problem = UnexpectedEoLhs::eolhs(0usize);
    assert_eq!(passed(problem), [Some(ProblemKind::UnexpectedEndOfLhs)]);
  }

  #[cfg(feature = "pratt")]
  #[test]
  fn pratt_emitter_mut_ref_emit_rhs() {
    let problem = UnexpectedEoRhs::eorhs(0usize);
    assert_eq!(passed(problem), [Some(ProblemKind::UnexpectedEndOfRhs)]);
  }

  #[test]
  fn separated_emitter_mut_ref_missing_separator() {
    let problem: MissingSeparator<'_, TokenKind> =
      MissingSeparator::new(comma(), MissingToken::new(0usize));
    assert_eq!(passed(problem), [Some(ProblemKind::MissingSeparator)]);
  }

  #[test]
  fn separated_emitter_mut_ref_missing_element() {
    let problem = MissingSyntax::new(0usize);
    assert_eq!(passed(problem), [Some(ProblemKind::MissingElement)]);
  }

  #[test]
  fn unexpected_leading_separator_emitter_mut_ref() {
    let problem = UnexpectedSeparator::<_, _, _, Leading>::new(comma(), token());
    assert_eq!(
      passed(problem),
      [Some(ProblemKind::UnexpectedLeadingSeparator)]
    );
  }

  #[test]
  fn unexpected_trailing_separator_emitter_mut_ref() {
    let problem = UnexpectedSeparator::<_, _, _, Trailing>::new(comma(), token());
    assert_eq!(
      passed(problem),
      [Some(ProblemKind::UnexpectedTrailingSeparator)]
    );
  }

  #[test]
  fn missing_leading_separator_emitter_mut_ref() {
    let problem: MissingSeparator<'_, TokenKind, usize, Leading> =
      MissingSeparator::new(comma(), MissingToken::new(0usize));
    assert_eq!(
      passed(problem),
      [Some(ProblemKind::MissingLeadingSeparator)]
    );
  }

  #[test]
  fn missing_trailing_separator_emitter_mut_ref() {
    let problem: MissingSeparator<'_, TokenKind, usize, Trailing> =
      MissingSeparator::new(comma(), MissingToken::new(0usize));
    assert_eq!(
      passed(problem),
      [Some(ProblemKind::MissingTrailingSeparator)]
    );
  }
}
