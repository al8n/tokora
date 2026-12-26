//! Coverage tests for small parser source files:
//! accepted, todo, unwrapped, fail, map, then_value, and_then_with,
//! peek_then, expect, fold_while.

use crate::support::*;

// ── Helpers ─────────────────────────────────────────────────────────────────

fn parse_num<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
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

fn try_num<'inp, Ctx: TestCx<'inp>>(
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

fn while_num<'inp, Ctx: TestCx<'inp>>(
  peeked: &mut Ahead<'_, 'inp, Ctx>,
) -> PResult<'inp, Action, Ctx> {
  Ok(if peeked.next()? == Some(TokenKind::Num) {
    Action::Continue
  } else {
    Action::Stop
  })
}

// ── accepted.rs ─────────────────────────────────────────────────────────────

#[test]
fn accepted_parse_attempt_output() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, ParseAttempt<i64>, Ctx> {
    try_num.accepted().parse_input(inp)
  }

  let result = run(parse, "42").unwrap();
  assert_eq!(result, ParseAttempt::Accept(42));
}

#[test]
fn accepted_decline_on_mismatch() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, ParseAttempt<i64>, Ctx> {
    try_num.accepted().parse_input(inp)
  }

  let result = run(parse, "+").unwrap();
  assert_eq!(result, ParseAttempt::Decline);
}

#[test]
fn accepted_option_output() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, Option<i64>, Ctx> {
    try_num.opt().parse_input(inp)
  }

  let result = run(parse, "42").unwrap();
  assert_eq!(result, Some(42));

  let result2 = run(parse, "+").unwrap();
  assert_eq!(result2, None);
}

#[test]
fn accepted_try_parse_input() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, ParseAttempt<i64>, Ctx> {
    try_num.accepted().try_parse_input(inp)
  }

  let result = run(parse, "42").unwrap();
  assert_eq!(result, ParseAttempt::Accept(42));

  let result2 = run(parse, "+").unwrap();
  assert_eq!(result2, ParseAttempt::Decline);
}

// ── todo.rs ─────────────────────────────────────────────────────────────────

#[test]
#[should_panic]
fn todo_parser_panics() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, Token, Ctx> {
    todo::<Token, _>().parse_input(inp)
  }

  let _ = run(parse, "42");
}

// ── unwrapped.rs ────────────────────────────────────────────────────────────

#[test]
fn unwrapped_some_value() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    parse_num.map(Some).unwrap().parse_input(inp)
  }

  let result = run(parse, "42").unwrap();
  assert_eq!(result, 42);
}

#[test]
#[should_panic]
fn unwrapped_none_panics() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    empty()
      .map(|()| -> Option<i64> { None })
      .unwrap()
      .parse_input(inp)
  }

  let _ = run(parse, "42");
}

// ── fail.rs ─────────────────────────────────────────────────────────────────

#[test]
fn fail_parse_input_returns_error() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    fail(|| ()).parse_input(inp)
  }

  assert!(run(parse, "42").is_err());
}

#[test]
fn fail_try_parse_input_returns_error() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, ParseAttempt<i64>, Ctx> {
    fail::<_, i64, _>(|| ()).try_parse_input(inp)
  }

  assert!(run(parse, "42").is_err());
}

#[test]
fn fail_with_parse_input_returns_error() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    fail_with(|_state| ()).parse_input(inp)
  }

  assert!(run(parse, "42").is_err());
}

#[test]
fn fail_with_try_parse_input_returns_error() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, ParseAttempt<i64>, Ctx> {
    fail_with::<_, i64, _>(|_state| ()).try_parse_input(inp)
  }

  assert!(run(parse, "42").is_err());
}

#[test]
fn fail_on_empty_input() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    fail(|| ()).parse_input(inp)
  }

  assert!(run(parse, "").is_err());
}

#[test]
fn fail_with_on_empty_input() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    fail_with(|_state| ()).parse_input(inp)
  }

  assert!(run(parse, "").is_err());
}

// ── map.rs ──────────────────────────────────────────────────────────────────

#[test]
fn map_parse_input() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, String, Ctx> {
    parse_num.map(|n| n.to_string()).parse_input(inp)
  }

  let result = run(parse, "42").unwrap();
  assert_eq!(result, "42");
}

#[test]
fn map_error_propagation() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, String, Ctx> {
    parse_num.map(|n| n.to_string()).parse_input(inp)
  }

  assert!(run(parse, "+").is_err());
}

#[test]
fn map_with_parse_input() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    parse_num.map_with(|n, _state| n * 2).parse_input(inp)
  }

  let result = run(parse, "5").unwrap();
  assert_eq!(result, 10);
}

#[test]
fn map_with_error_propagation() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    parse_num.map_with(|n, _state| n * 2).parse_input(inp)
  }

  assert!(run(parse, "+").is_err());
}

#[test]
fn map_chain_multiple() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, String, Ctx> {
    parse_num
      .map(|n| n * 2)
      .map(|n| n.to_string())
      .parse_input(inp)
  }

  let result = run(parse, "21").unwrap();
  assert_eq!(result, "42");
}

// ── then_value.rs ───────────────────────────────────────────────────────────

#[test]
fn then_value_parse_input() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, bool, Ctx> {
    parse_num.then_value(|| true).parse_input(inp)
  }

  assert!(run(parse, "42").unwrap());
}

#[test]
fn then_value_parse_input_error() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, bool, Ctx> {
    parse_num.then_value(|| true).parse_input(inp)
  }

  assert!(run(parse, "+").is_err());
}

#[test]
fn then_value_string_output() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, String, Ctx> {
    parse_num.then_value(|| "done".to_string()).parse_input(inp)
  }

  let result = run(parse, "42").unwrap();
  assert_eq!(result, "done");
}

// ── and_then_with.rs ────────────────────────────────────────────────────────

#[test]
fn and_then_with_parse_input_ok() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    parse_num
      .and_then_with(|n, _state| Ok(n * 2))
      .parse_input(inp)
  }

  let result = run(parse, "5").unwrap();
  assert_eq!(result, 10);
}

#[test]
fn and_then_with_parse_input_error_from_inner() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    parse_num
      .and_then_with(|n, _state| Ok(n * 2))
      .parse_input(inp)
  }

  assert!(run(parse, "+").is_err());
}

#[test]
fn and_then_with_parse_input_error_from_then() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    parse_num
      .and_then_with(|n, _state| if n > 0 { Ok(n) } else { Err(().into()) })
      .parse_input(inp)
  }

  assert_eq!(run(parse, "5").unwrap(), 5);
  assert!(run(parse, "-3").is_err());
}

#[test]
fn and_then_with_on_empty() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    parse_num.and_then_with(|n, _state| Ok(n)).parse_input(inp)
  }

  assert!(run(parse, "").is_err());
}

// ── peek_then.rs ────────────────────────────────────────────────────────────

#[test]
fn peek_then_parse_input_accept() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    parse_num.peek_then(|_peeked| Ok(())).parse_input(inp)
  }

  let result = run(parse, "42").unwrap();
  assert_eq!(result, 42);
}

#[test]
fn peek_then_parse_input_reject() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    parse_num
      .peek_then(|_peeked| Err(().into()))
      .parse_input(inp)
  }

  assert!(run(parse, "42").is_err());
}

#[test]
fn peek_then_parse_input_empty_input() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, Token, Ctx> {
    any().peek_then(|_peeked| Err(().into())).parse_input(inp)
  }

  assert!(run(parse, "").is_err());
}

#[test]
fn peek_then_parse_input_chained() {
  // Test parse_input path with actual token inspection
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    parse_num
      .peek_then(|_peeked| Ok(()))
      .map(|n| n + 1)
      .parse_input(inp)
  }

  let result = run(parse, "10").unwrap();
  assert_eq!(result, 11);
}

// ── expect.rs ───────────────────────────────────────────────────────────────

#[test]
fn expect_parse_input_token() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, Token, Ctx> {
    expect(|t: &Token| {
      if matches!(t, Token::Plus) {
        Ok(())
      } else {
        Err(Expected::one(TokenKind::Plus))
      }
    })
    .parse_input(inp)
  }

  let result = run(parse, "+").unwrap();
  assert_eq!(result, Token::Plus);
}

#[test]
fn expect_parse_input_mismatch() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, Token, Ctx> {
    expect(|t: &Token| {
      if matches!(t, Token::Plus) {
        Ok(())
      } else {
        Err(Expected::one(TokenKind::Plus))
      }
    })
    .parse_input(inp)
  }

  assert!(run(parse, "42").is_err());
}

#[test]
fn expect_parse_input_empty() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, Token, Ctx> {
    expect(|t: &Token| {
      if matches!(t, Token::Plus) {
        Ok(())
      } else {
        Err(Expected::one(TokenKind::Plus))
      }
    })
    .parse_input(inp)
  }

  assert!(run(parse, "").is_err());
}

#[test]
fn expect_spanned_output() {
  use tokora::span::Spanned;

  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, Spanned<Token, tokora::SimpleSpan>, Ctx> {
    expect(|t: &Token| {
      if matches!(t, Token::Plus) {
        Ok(())
      } else {
        Err(Expected::one(TokenKind::Plus))
      }
    })
    .spanned()
    .parse_input(inp)
  }

  let result = run(parse, "+").unwrap();
  assert_eq!(*result.data(), Token::Plus);
}

#[test]
fn expect_sliced_output() {
  use tokora::slice::Sliced;

  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, Sliced<Token, &'inp str>, Ctx> {
    expect(|t: &Token| {
      if matches!(t, Token::Plus) {
        Ok(())
      } else {
        Err(Expected::one(TokenKind::Plus))
      }
    })
    .sliced()
    .parse_input(inp)
  }

  let result = run(parse, "+").unwrap();
  assert_eq!(*result.data(), Token::Plus);
  assert_eq!(*result.slice_ref(), "+");
}

#[test]
fn expect_located_output() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, tokora::span::Located<Token, tokora::SimpleSpan, &'inp str>, Ctx> {
    expect(|t: &Token| {
      if matches!(t, Token::Plus) {
        Ok(())
      } else {
        Err(Expected::one(TokenKind::Plus))
      }
    })
    .located()
    .parse_input(inp)
  }

  let result = run(parse, "+").unwrap();
  // Located derefs to the data
  assert_eq!(*result, Token::Plus);
}

#[test]
fn try_expect_accept() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, ParseAttempt<Token>, Ctx> {
    try_expect(|t: &Token| matches!(t, Token::Plus)).try_parse_input(inp)
  }

  let result = run(parse, "+").unwrap();
  assert!(matches!(result, ParseAttempt::Accept(Token::Plus)));
}

#[test]
fn try_expect_decline() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, ParseAttempt<Token>, Ctx> {
    try_expect(|t: &Token| matches!(t, Token::Plus)).try_parse_input(inp)
  }

  let result = run(parse, "42").unwrap();
  assert_eq!(result, ParseAttempt::Decline);
}

#[test]
fn try_expect_empty_decline() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, ParseAttempt<Token>, Ctx> {
    try_expect(|t: &Token| matches!(t, Token::Plus)).try_parse_input(inp)
  }

  let result = run(parse, "").unwrap();
  assert_eq!(result, ParseAttempt::Decline);
}

// ── fold_while.rs ───────────────────────────────────────────────────────────

#[test]
fn fold_while_basic_sum() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    parse_num
      .fold_while(while_num, || 0i64, |acc, n| acc + n)
      .parse_input(inp)
  }

  let result = run(parse, "1 2 3").unwrap();
  assert_eq!(result, 6);
}

#[test]
fn fold_while_empty_input() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    parse_num
      .fold_while(while_num, || 0i64, |acc, n| acc + n)
      .parse_input(inp)
  }

  let result = run(parse, "").unwrap();
  assert_eq!(result, 0);
}

#[test]
fn try_fold_while_ok() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    parse_num
      .try_fold_while(while_num, || 0i64, |acc, n| Ok(acc + n))
      .parse_input(inp)
  }

  let result = run(parse, "10 20").unwrap();
  assert_eq!(result, 30);
}

#[test]
fn try_fold_while_acc_error() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    parse_num
      .try_fold_while(
        while_num,
        || 0i64,
        |acc, n| {
          if acc + n > 50 {
            Err(().into())
          } else {
            Ok(acc + n)
          }
        },
      )
      .parse_input(inp)
  }

  assert!(run(parse, "30 30").is_err());
}

#[test]
fn try_fold_while_empty() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    parse_num
      .try_fold_while(while_num, || 99i64, |acc, n| Ok(acc + n))
      .parse_input(inp)
  }

  let result = run(parse, "").unwrap();
  assert_eq!(result, 99);
}

#[test]
fn try_fold_while_with_ok() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    parse_num
      .try_fold_while_with(while_num, || 0i64, |acc, n, _state| Ok(acc + n))
      .parse_input(inp)
  }

  let result = run(parse, "5 10 15").unwrap();
  assert_eq!(result, 30);
}

#[test]
fn try_fold_while_with_acc_error() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    parse_num
      .try_fold_while_with(
        while_num,
        || 0i64,
        |acc, n, _state| {
          if acc + n > 10 {
            Err(().into())
          } else {
            Ok(acc + n)
          }
        },
      )
      .parse_input(inp)
  }

  assert!(run(parse, "8 8").is_err());
}

#[test]
fn try_fold_while_with_empty() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    parse_num
      .try_fold_while_with(while_num, || 42i64, |acc, n, _state| Ok(acc + n))
      .parse_input(inp)
  }

  let result = run(parse, "").unwrap();
  assert_eq!(result, 42);
}
