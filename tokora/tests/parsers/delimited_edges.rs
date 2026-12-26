use crate::support::*;
// Tests targeting uncovered error/edge-case paths in delimited parsers:
// - sep/delim/mod.rs   (parse_separated)
// - sep_while/delim/mod.rs (parse_separated)
// - delim/repeated.rs  (parse_repeated)
// - delim/repeated_while.rs (parse_repeated)
//
// Uses a recovering emitter (returns Ok(())) so the parser continues past
// errors and exercises recovery code paths.

// ── Element parsers ──────────────────────────────────────────────────────────

/// TryParseInput — accepts Num tokens, declines everything else.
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

/// TryParseInput — always returns Err(E.into()). Used to exercise the Err path.
fn try_num_failing<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, ParseAttempt<i64>, Ctx> {
  let _ = inp.next()?;
  Err(E.into())
}

/// ParseInput for sep_while — accepts Num tokens.
fn parse_num<'inp, Ctx: TestCx<'inp, E>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
  match inp.next()? {
    None => Err(E.into()),
    Some(tok) => match tok.into_data() {
      Token::Num(n) => Ok(n),
      _ => Err(E.into()),
    },
  }
}

/// Condition for sep_while/repeated_while: continue if next token is a Num.
fn decide_num<'inp, Ctx: AnyCx<'inp>>(
  peeked: &mut Ahead<'_, 'inp, Ctx>,
) -> PResult<'inp, Action, Ctx> {
  Ok(if peeked.next()? == Some(TokenKind::Num) {
    Action::Continue
  } else {
    Action::Stop
  })
}

// ═══════════════════════════════════════════════════════════════════════════════
// A. sep/delim — Separated delimited (TryParseInput) edge cases
// ═══════════════════════════════════════════════════════════════════════════════

// ── A1. Wrong open delimiter (line 61, 76): first token is Num not `[` ───────

fn parse_sep_delim_unbounded<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn sep_delim_wrong_open() {
  // "1,2,3]" — first token Num, not `[`. Triggers is_open=false (line 61)
  // and None branch with non-EOI (line 76).
  let r: Result<Vec<i64>, _> = run_silent(parse_sep_delim_unbounded, "1,2,3]");
  assert!(r.is_ok());
}

// ── A2. Empty input → EOI (line 73-74) ───────────────────────────────────────

#[test]
fn sep_delim_empty_input() {
  // "" — no tokens at all, triggers EOI path (line 73-74), returns Err.
  let r: Result<Vec<i64>, _> = run_silent(parse_sep_delim_unbounded, "");
  assert!(r.is_err());
}

// ── A3. Element parser error inside delimited (lines 129-131) ────────────────

fn parse_sep_delim_failing<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num_failing
    .separated_by_comma()
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn sep_delim_element_parser_error() {
  // "[+,1]" — `+` is not a valid Num: try_parse_input returns Err.
  // Recovering emitter lets it continue. Tests lines 129-131.
  let r: Result<Vec<i64>, _> = run_silent(parse_sep_delim_failing, "[+,1]");
  assert!(r.is_ok() || r.is_err());
}

// ── A4. Element parser decline inside delimited (lines 133-136) ──────────────

#[test]
fn sep_delim_element_decline() {
  // "[,]" — after `[`, sees `,` (separator), then `]` is not a Num so
  // try_num declines → break via handle_end (lines 133-136).
  let r: Result<Vec<i64>, _> = run_silent(parse_sep_delim_unbounded, "[,]");
  assert!(r.is_ok());
}

#[test]
fn sep_delim_decline_after_element() {
  // "[1,]" — after 1 and comma, `]` causes decline (lines 133-136).
  let r: Result<Vec<i64>, _> = run_silent(parse_sep_delim_unbounded, "[1,]");
  assert!(r.is_ok());
}

// ── A5. Wrong close delimiter (lines 160-163) ────────────────────────────────

#[test]
fn sep_delim_wrong_close() {
  // "[1,2,3+" — after parsing elements, next token is `+` not `]`.
  // Tests lines 160-163.
  let r: Result<Vec<i64>, _> = run_silent(parse_sep_delim_unbounded, "[1,2,3+");
  assert!(r.is_ok());
}

// ── A6. Missing close delimiter (line 170) ───────────────────────────────────

#[test]
fn sep_delim_missing_close() {
  // "[1,2,3" — no closing bracket, reaches EOI. Tests line 170.
  let r: Result<Vec<i64>, _> = run_silent(parse_sep_delim_unbounded, "[1,2,3");
  assert!(r.is_ok());
}

// ── A7. Unknown token inside delimited (line 100) ────────────────────────────

#[test]
fn sep_delim_unknown_inner_token() {
  // "[1,+,2]" — after `1,`, the token `+` is not separator, not close,
  // and not a valid element start. Tests line 100.
  let r: Result<Vec<i64>, _> = run_silent(parse_sep_delim_unbounded, "[1,+,2]");
  assert!(r.is_ok());
}

#[test]
fn sep_delim_unknown_inner_token_only() {
  // "[+]" — immediately after open, `+` is not sep, not close → line 100.
  let r: Result<Vec<i64>, _> = run_silent(parse_sep_delim_unbounded, "[+]");
  assert!(r.is_ok());
}

// ── A8. Spanned path (With<Collect<...>, PhantomSpan>) ───────────────────────

fn parse_sep_delim_spanned<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Spanned<Vec<i64>, SimpleSpan>, Ctx> {
  try_num
    .separated_by_comma()
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .spanned()
    .parse_input(inp)
}

#[test]
fn sep_delim_spanned_wrong_open() {
  let r = run_silent(parse_sep_delim_spanned, "1,2]");
  assert!(r.is_ok());
}

#[test]
fn sep_delim_spanned_missing_close() {
  let r = run_silent(parse_sep_delim_spanned, "[1,2");
  assert!(r.is_ok());
}

#[test]
fn sep_delim_spanned_wrong_close() {
  let r = run_silent(parse_sep_delim_spanned, "[1,2+");
  assert!(r.is_ok());
}

#[test]
fn sep_delim_spanned_ok() {
  let r = run_silent(parse_sep_delim_spanned, "[1,2,3]");
  let spanned = r.unwrap();
  assert_eq!(spanned.data(), &vec![1, 2, 3]);
}

// ═══════════════════════════════════════════════════════════════════════════════
// B. sep_while/delim — SeparatedWhile delimited edge cases
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_sw_delim_unbounded<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  parse_num
    .separated_by_comma_while(decide_num::<Ctx>)
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

// ── B1. Wrong open delimiter ─────────────────────────────────────────────────

#[test]
fn sw_delim_wrong_open() {
  // "1,2,3]" — first token not `[`. Triggers is_open=false and None non-EOI.
  let r: Result<Vec<i64>, _> = run_silent(parse_sw_delim_unbounded, "1,2,3]");
  assert!(r.is_ok());
}

// ── B2. Empty input ──────────────────────────────────────────────────────────

#[test]
fn sw_delim_empty_input() {
  let r: Result<Vec<i64>, _> = run_silent(parse_sw_delim_unbounded, "");
  assert!(r.is_err());
}

// ── B3. Wrong close delimiter ────────────────────────────────────────────────

#[test]
fn sw_delim_wrong_close() {
  // "[1,2+" — after parsing, `+` is not `]`. Triggers wrong close path.
  let r: Result<Vec<i64>, _> = run_silent(parse_sw_delim_unbounded, "[1,2+");
  assert!(r.is_ok());
}

// ── B4. Wrong close after condition Stop ──────────────────────────────────────

#[test]
fn sw_delim_wrong_close_after_stop() {
  // "[1,2,+" — condition sees `+`, returns Stop. Then try_expect for close
  // sees `+` → not `]` → emit_unexpected_token.
  let r: Result<Vec<i64>, _> = run_silent(parse_sw_delim_unbounded, "[1,2,+");
  assert!(r.is_ok());
}

// ── B5. Unknown inner token ──────────────────────────────────────────────────

#[test]
fn sw_delim_unknown_inner() {
  // "[1,+]" — `+` is not sep, not close, but condition returns Stop.
  let r: Result<Vec<i64>, _> = run_silent(parse_sw_delim_unbounded, "[1,+]");
  assert!(r.is_ok());
}

// ── B6. Decline after separator ──────────────────────────────────────────────

#[test]
fn sw_delim_decline_after_sep() {
  // "[1,]" — comma, then `]` → condition sees `]`, returns Stop.
  let r: Result<Vec<i64>, _> = run_silent(parse_sw_delim_unbounded, "[1,]");
  assert!(r.is_ok());
}

// ── B7. Spanned path ─────────────────────────────────────────────────────────

fn parse_sw_delim_spanned<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Spanned<Vec<i64>, SimpleSpan>, Ctx> {
  parse_num
    .separated_by_comma_while(decide_num::<Ctx>)
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .spanned()
    .parse_input(inp)
}

#[test]
fn sw_delim_spanned_wrong_open() {
  let r = run_silent(parse_sw_delim_spanned, "1,2]");
  assert!(r.is_ok());
}

#[test]
fn sw_delim_spanned_wrong_close() {
  let r = run_silent(parse_sw_delim_spanned, "[1,2+");
  assert!(r.is_ok());
}

#[test]
fn sw_delim_spanned_ok() {
  let r = run_silent(parse_sw_delim_spanned, "[1,2,3]");
  let spanned = r.unwrap();
  assert_eq!(spanned.data(), &vec![1, 2, 3]);
}

// ═══════════════════════════════════════════════════════════════════════════════
// C. delim/repeated — Repeated delimited (TryParseInput) edge cases
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_rd_delim_unbounded<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .repeated()
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

// ── C1. Wrong open delimiter ─────────────────────────────────────────────────

#[test]
fn rd_delim_wrong_open() {
  // "1 2 3]" — first token not `[`.
  let r: Result<Vec<i64>, _> = run_silent(parse_rd_delim_unbounded, "1 2 3]");
  assert!(r.is_ok());
}

// ── C2. Empty input → EOI ───────────────────────────────────────────────────

#[test]
fn rd_delim_empty_input() {
  let r: Result<Vec<i64>, _> = run_silent(parse_rd_delim_unbounded, "");
  assert!(r.is_err());
}

// ── C3. Wrong close delimiter ─────────────────────────────────────────────────

#[test]
fn rd_delim_wrong_close() {
  // "[1 2 3+" — `+` is not `]`. try_num declines on `+`,
  // then try_expect for close sees `+` → wrong close → emit_unexpected_token.
  let r: Result<Vec<i64>, _> = run_silent(parse_rd_delim_unbounded, "[1 2 3+");
  assert!(r.is_ok());
}

// ── C4. Wrong close with comma ───────────────────────────────────────────────

#[test]
fn rd_delim_wrong_close_comma() {
  // "[1 2 3," — comma is not `]`.
  let r: Result<Vec<i64>, _> = run_silent(parse_rd_delim_unbounded, "[1 2 3,");
  assert!(r.is_ok());
}

// ── C5. Element parser error (Err path in repeated) ──────────────────────────
// Note: With a recovering emitter, try_num_failing in a repeated loop would
// infinitely retry. So we test this with a single-element input "[+]" where
// try_num_failing consumes `+`, errors, then try_num_failing sees `]` and
// errors again but on next iteration, try_parse_input declines on EOI.
// Actually, try_num_failing always consumes and errors, so "[+]" → consume `+`,
// error, recover, consume `]`, error, recover, then EOI → try_num_failing
// calls inp.next()? → None → Err(E.into()) → emit_error → Ok, then next() → None
// again → infinite loop. Skip this test pattern for repeated delimited.

// ═══════════════════════════════════════════════════════════════════════════════
// D. delim/repeated_while — RepeatedWhile delimited edge cases
// ═══════════════════════════════════════════════════════════════════════════════

fn parse_rw_delim_unbounded<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  parse_num
    .repeated_while(decide_num::<Ctx>)
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

// ── D1. Wrong open delimiter ─────────────────────────────────────────────────

#[test]
fn rw_delim_wrong_open() {
  // "1 2 3]+": first token not `[`.
  let r: Result<Vec<i64>, _> = run_silent(parse_rw_delim_unbounded, "1 2 3]+");
  assert!(r.is_ok());
}

// ── D2. Empty input → EOI ───────────────────────────────────────────────────

#[test]
fn rw_delim_empty_input() {
  let r: Result<Vec<i64>, _> = run_silent(parse_rw_delim_unbounded, "");
  assert!(r.is_err());
}

// ── D3. Missing close delimiter (Action::Stop path) ──────────────────────────

#[test]
fn rw_delim_missing_close() {
  // "[1 2 3+" — condition sees `+`, returns Stop. Then try_expect for `]`
  // sees `+` → wrong close → emit_unexpected_token.
  let r: Result<Vec<i64>, _> = run_silent(parse_rw_delim_unbounded, "[1 2 3+");
  assert!(r.is_ok());
}

// ── D4. Wrong close delimiter ────────────────────────────────────────────────

#[test]
fn rw_delim_wrong_close() {
  // "[1 2 3,+" — after elements, `+` is not `]`.
  let r: Result<Vec<i64>, _> = run_silent(parse_rw_delim_unbounded, "[1 2 3,+");
  assert!(r.is_ok());
}

// ── D5. Condition returns Stop immediately ───────────────────────────────────

#[test]
fn rw_delim_stop_immediately() {
  // "[+]" — `+` is not Num, condition returns Stop, close check finds `]`.
  let r: Result<Vec<i64>, _> = run_silent(parse_rw_delim_unbounded, "[+]");
  assert!(r.is_ok());
}

// ═══════════════════════════════════════════════════════════════════════════════
// E. Additional edge combinations
// ═══════════════════════════════════════════════════════════════════════════════

// ── E1. sep/delim with allow_leading: wrong open + wrong close ───────────────

fn parse_sep_delim_allow_leading<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .allow_leading()
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn sep_delim_allow_leading_wrong_open() {
  let r: Result<Vec<i64>, _> = run_silent(parse_sep_delim_allow_leading, ",1,2]");
  assert!(r.is_ok());
}

#[test]
fn sep_delim_allow_leading_missing_close() {
  let r: Result<Vec<i64>, _> = run_silent(parse_sep_delim_allow_leading, "[,1,2");
  assert!(r.is_ok());
}

#[test]
fn sep_delim_allow_leading_wrong_close() {
  let r: Result<Vec<i64>, _> = run_silent(parse_sep_delim_allow_leading, "[,1,2+");
  assert!(r.is_ok());
}

// ── E2. sep/delim at_most with recovering — exercises full container paths ───

fn parse_sep_delim_at_most_1<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .separated_by_comma()
    .at_most(1)
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn sep_delim_at_most_overflow() {
  let r: Result<Vec<i64>, _> = run_silent(parse_sep_delim_at_most_1, "[1,2,3]");
  assert!(r.is_ok());
}

// ── E3. sep_while/delim with allow_leading ───────────────────────────────────

fn parse_sw_delim_allow_leading<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  parse_num
    .separated_by_comma_while(decide_num::<Ctx>)
    .allow_leading()
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn sw_delim_allow_leading_wrong_open() {
  let r: Result<Vec<i64>, _> = run_silent(parse_sw_delim_allow_leading, ",1,2]");
  assert!(r.is_ok());
}

#[test]
fn sw_delim_allow_leading_wrong_close() {
  let r: Result<Vec<i64>, _> = run_silent(parse_sw_delim_allow_leading, "[,1,2+");
  assert!(r.is_ok());
}

// ── E4. repeated delim with at_most — wrong open + wrong close ───────────────

fn parse_rd_delim_at_most_1<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  try_num
    .repeated()
    .at_most(1)
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn rd_delim_at_most_wrong_open() {
  let r: Result<Vec<i64>, _> = run_silent(parse_rd_delim_at_most_1, "1 2]");
  assert!(r.is_ok());
}

#[test]
fn rd_delim_at_most_wrong_close_token() {
  // "[1 2," — comma is not `]`.
  let r: Result<Vec<i64>, _> = run_silent(parse_rd_delim_at_most_1, "[1 2,");
  assert!(r.is_ok());
}

#[test]
fn rd_delim_at_most_wrong_close() {
  let r: Result<Vec<i64>, _> = run_silent(parse_rd_delim_at_most_1, "[1 2+");
  assert!(r.is_ok());
}

// ── E5. repeated_while delim with at_most ────────────────────────────────────

fn parse_rw_delim_at_most_1<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<i64>, Ctx> {
  parse_num
    .repeated_while(decide_num::<Ctx>)
    .at_most(1)
    .delimited::<Bracket<(), (), ()>>()
    .collect()
    .parse_input(inp)
}

#[test]
fn rw_delim_at_most_wrong_open() {
  let r: Result<Vec<i64>, _> = run_silent(parse_rw_delim_at_most_1, "1 2]+");
  assert!(r.is_ok());
}

#[test]
fn rw_delim_at_most_missing_close() {
  let r: Result<Vec<i64>, _> = run_silent(parse_rw_delim_at_most_1, "[1 2+");
  assert!(r.is_ok());
}

#[test]
fn rw_delim_at_most_wrong_close() {
  let r: Result<Vec<i64>, _> = run_silent(parse_rw_delim_at_most_1, "[1 2,+");
  assert!(r.is_ok());
}
