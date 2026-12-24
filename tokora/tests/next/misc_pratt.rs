//! The tests of expressions over two parsers from `tests/parser_misc.rs`; the rest of that file is
//! in `misc_parsers`.

use crate::support::*;

// ── Error types ─────────────────────────────────────────────────────────────

#[derive(Debug)]
struct TestError;

impl From<()> for TestError {
  fn from(_: ()) -> Self {
    TestError
  }
}

impl<'a, T, Kind: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, Kind, S, Lang>>
  for TestError
{
  fn from(_: UnexpectedToken<'a, T, Kind, S, Lang>) -> Self {
    TestError
  }
}

impl<S, Lang: ?Sized, Set: Clone + 'static> From<UnexpectedEot<S, Lang, Set>> for TestError {
  fn from(_: UnexpectedEot<S, Lang, Set>) -> Self {
    TestError
  }
}

impl From<UnexpectedEoLhs> for TestError {
  fn from(_: UnexpectedEoLhs) -> Self {
    TestError
  }
}

impl From<UnexpectedEoRhs> for TestError {
  fn from(_: UnexpectedEoRhs) -> Self {
    TestError
  }
}
impl From<RecursionLimitReached> for TestError {
  fn from(_: RecursionLimitReached) -> Self {
    TestError
  }
}
impl From<NonAssociativeChain> for TestError {
  fn from(_: NonAssociativeChain) -> Self {
    TestError
  }
}

const PREC_SUM: Power = Power(1);
const PREC_PROD: Power = Power(2);
const PREC_NEG: Power = Power(3);
const PREC_ASSIGN: Power = Power(0);

// ── Pratt helpers ───────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy)]
enum BinOp {
  Add,
  Sub,
  Mul,
  Div,
  Assign,
}

// LHS parser for pratt combinator
fn pratt_lhs<'inp, Ctx: TestCx<'inp, TestError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, PrattLHS<i64, (), Power>, Ctx> {
  match inp.next()? {
    None => Err(TestError.into()),
    Some(tok) => match tok.into_data() {
      Token::Num(n) => Ok(PrattLHS::Operand(n)),
      Token::Minus => Ok(PrattLHS::Prefix(Precedenced::new((), PREC_NEG))),
      Token::LParen => {
        let e = pratt_expr(inp)?;
        if inp
          .try_expect(|t| matches!(t.data(), Token::RParen))?
          .is_none()
        {
          return Err(TestError.into());
        }
        Ok(PrattLHS::Operand(e))
      }
      _ => Err(TestError.into()),
    },
  }
}

// RHS parser with Right-associative and Neither-associative operators
fn pratt_rhs_with_right_neither<'inp, Ctx: TestCx<'inp, TestError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, PrattRHS<BinOp, BinOp, BinOp, (), Power>, Ctx> {
  match inp.next()? {
    None => Ok(PrattRHS::End),
    Some(tok) => match tok.into_data() {
      Token::Plus => Ok(PrattRHS::Infix(Precedenced::new(
        PrattInfix::Left(BinOp::Add),
        PREC_SUM,
      ))),
      Token::Minus => Ok(PrattRHS::Infix(Precedenced::new(
        PrattInfix::Left(BinOp::Sub),
        PREC_SUM,
      ))),
      Token::Star => Ok(PrattRHS::Infix(Precedenced::new(
        PrattInfix::Left(BinOp::Mul),
        PREC_PROD,
      ))),
      Token::Slash => Ok(PrattRHS::Infix(Precedenced::new(
        PrattInfix::Left(BinOp::Div),
        PREC_PROD,
      ))),
      // '=' is right-associative
      Token::Eq => Ok(PrattRHS::Infix(Precedenced::new(
        PrattInfix::Right(BinOp::Assign),
        PREC_ASSIGN,
      ))),
      // ';' is non-associative (Neither)
      Token::Semi => Ok(PrattRHS::Infix(Precedenced::new(
        PrattInfix::Neither(BinOp::Add),
        PREC_SUM,
      ))),
      _ => Ok(PrattRHS::End),
    },
  }
}

fn pratt_fold_prefix<'inp, Ctx: TestCx<'inp, TestError>>(
  _inp: &mut Input<'inp, Ctx>,
  operand: i64,
  _op: Precedenced<(), Power>,
) -> PResult<'inp, i64, Ctx> {
  Ok(-operand)
}

fn pratt_fold_infix<'inp, Ctx: TestCx<'inp, TestError>>(
  _inp: &mut Input<'inp, Ctx>,
  left: i64,
  right: i64,
  op: Precedenced<PrattInfix<BinOp, BinOp, BinOp>, Power>,
) -> PResult<'inp, i64, Ctx> {
  let bin_op = match op.into_data() {
    PrattInfix::Left(o) | PrattInfix::Right(o) | PrattInfix::Neither(o) => o,
  };
  Ok(match bin_op {
    BinOp::Add => left + right,
    BinOp::Sub => left - right,
    BinOp::Mul => left * right,
    BinOp::Div => left / right,
    BinOp::Assign => right, // right-assoc assignment: value is rhs
  })
}

fn pratt_fold_postfix<'inp, Ctx: TestCx<'inp, TestError>>(
  _inp: &mut Input<'inp, Ctx>,
  operand: i64,
  _op: Precedenced<(), Power>,
) -> PResult<'inp, i64, Ctx> {
  Ok(operand)
}

// Basic pratt expression parser
fn pratt_expr<'inp, Ctx: TestCx<'inp, TestError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, i64, Ctx> {
  pratt(
    pratt_lhs,
    pratt_rhs_with_right_neither,
    pratt_fold_prefix,
    pratt_fold_infix,
    pratt_fold_postfix,
  )
  .parse_input(inp)
}

// Pratt expression parser using .prefix(), .infix(), .postfix() config methods
fn pratt_expr_configured<'inp, Ctx: TestCx<'inp, TestError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, i64, Ctx> {
  pratt(
    pratt_lhs,
    pratt_rhs_with_right_neither,
    pratt_fold_prefix::<Ctx>,
    pratt_fold_infix::<Ctx>,
    pratt_fold_postfix::<Ctx>,
  )
  .prefix(pratt_fold_prefix::<Ctx>)
  .infix(pratt_fold_infix::<Ctx>)
  .postfix(pratt_fold_postfix::<Ctx>)
  .parse_input(inp)
}

// Pratt expression parser with min_precedence set
fn pratt_expr_min_prec<'inp, Ctx: TestCx<'inp, TestError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, i64, Ctx> {
  pratt(
    pratt_lhs,
    pratt_rhs_with_right_neither,
    pratt_fold_prefix,
    pratt_fold_infix,
    pratt_fold_postfix,
  )
  .min_precedence(PREC_PROD) // only parse PROD-level and above
  .parse_input(inp)
}

// ── Pratt tests: Right-associative ──────────────────────────────────────────

#[test]
fn pratt_right_associative_assign() {
  // a = b = 5 should parse as a = (b = 5) = 5 (right assoc, value is rhs)
  // With numbers: 1 = 2 = 3 -> 1 = (2 = 3) -> 1 = 3 -> 3
  let r: i64 = run(pratt_expr, "1 = 2 = 3").unwrap();
  assert_eq!(r, 3);
}

#[test]
fn pratt_right_assoc_single() {
  // 1 = 5 -> value is 5
  let r: i64 = run(pratt_expr, "1 = 5").unwrap();
  assert_eq!(r, 5);
}

// ── Pratt tests: Neither-associative ────────────────────────────────────────

#[test]
fn pratt_neither_assoc_single() {
  // 1 ; 2 with Neither assoc at PREC_SUM -> parses as (1 ; 2)
  let r: i64 = run(pratt_expr, "1 ; 2").unwrap();
  assert_eq!(r, 3); // treated as add
}

#[test]
fn pratt_neither_assoc_rejects_chaining() {
  // `;` is Neither at PREC_SUM, so `1 ; 2 ; 3` is a declared-non-associative chain and the
  // second `;` is a syntax error — not a place to stop. This test used to assert the truncating
  // reading (fold `1 ; 2`, leave `; 3`), which is unobservable in a nested position: an
  // enclosing frame folds the leftover operator by its own rules and the chain silently
  // re-associates across it. See `pratt_limit.rs` for the full contract.
  let r: Result<i64, TestError> = run(pratt_expr, "1 ; 2 ; 3");
  assert!(
    r.is_err(),
    "a second same-power `Neither` operator must fail the parse, not truncate it"
  );
}

// ── Pratt tests: prefix/infix/postfix/min_precedence config methods ─────────

#[test]
fn pratt_configured_prefix_infix_postfix() {
  let r: i64 = run(pratt_expr_configured, "2 + 3 * 4").unwrap();
  assert_eq!(r, 14);
}

#[test]
fn pratt_configured_unary_minus() {
  let r: i64 = run(pratt_expr_configured, "-7").unwrap();
  assert_eq!(r, -7);
}

#[test]
fn pratt_min_precedence_limits_parsing() {
  // With min_precedence = PREC_PROD (2), only * and / should bind.
  // "3 * 4" -> 12
  let r: i64 = run(pratt_expr_min_prec, "3 * 4").unwrap();
  assert_eq!(r, 12);
}

#[test]
fn pratt_min_precedence_stops_at_lower() {
  // "3" with min_prec = PROD: single number should still work
  let r: i64 = run(pratt_expr_min_prec, "3").unwrap();
  assert_eq!(r, 3);
}
