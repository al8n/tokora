use crate::support::*;
// ── Full emitter (needed for repeated .collect()) ───────────────────────────

// ── Helpers ─────────────────────────────────────────────────────────────────

fn parse_num<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
  expect(|t: &Token| {
    if matches!(t, Token::Num(_)) {
      Ok(())
    } else {
      Err(Expected::one(TokenKind::Num))
    }
  })
  .parse_input(inp)
  .map(|t| match t {
    Token::Num(n) => n,
    _ => unreachable!(),
  })
}

fn try_num_e<'inp, Ctx: TestCx<'inp, E>>(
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

fn while_num<'inp, Ctx: AnyCx<'inp>>(
  peeked: &mut Ahead<'_, 'inp, Ctx>,
) -> PResult<'inp, Action, Ctx> {
  Ok(if peeked.next()? == Some(TokenKind::Num) {
    Action::Continue
  } else {
    Action::Stop
  })
}

// ── expect.rs: TryParseInput impls for Expect ───────────────────────────────

#[test]
fn expect_try_parse_input_accept() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, ParseAttempt<Token>, Ctx> {
    try_expect(|t: &Token| matches!(t, Token::Plus)).try_parse_input(inp)
  }

  let result = run(parse, "+").unwrap();
  assert!(matches!(result, ParseAttempt::Accept(Token::Plus)));
}

#[test]
fn expect_try_parse_input_decline_mismatch() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, ParseAttempt<Token>, Ctx> {
    try_expect(|t: &Token| matches!(t, Token::Plus)).try_parse_input(inp)
  }

  let result = run(parse, "42").unwrap();
  assert_eq!(result, ParseAttempt::Decline);
}

#[test]
fn expect_try_parse_input_decline_empty() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, ParseAttempt<Token>, Ctx> {
    try_expect(|t: &Token| matches!(t, Token::Plus)).try_parse_input(inp)
  }

  let result = run(parse, "").unwrap();
  assert_eq!(result, ParseAttempt::Decline);
}

// ── map.rs: TryParseInput impls ─────────────────────────────────────────────

#[test]
fn map_try_parse_input_accept() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, ParseAttempt<i64>, Ctx> {
    try_num.accepted().map(|n| n * 10).try_parse_input(inp)
  }

  let result = run(parse, "42").unwrap();
  assert_eq!(result, ParseAttempt::Accept(420));
}

#[test]
fn map_try_parse_input_decline() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, ParseAttempt<i64>, Ctx> {
    try_num.accepted().map(|n| n * 10).try_parse_input(inp)
  }

  let result = run(parse, "+").unwrap();
  assert_eq!(result, ParseAttempt::Decline);
}

#[test]
fn map_try_parse_input_empty() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, ParseAttempt<i64>, Ctx> {
    try_num.accepted().map(|n| n * 10).try_parse_input(inp)
  }

  let result = run(parse, "").unwrap();
  assert_eq!(result, ParseAttempt::Decline);
}

#[test]
fn map_with_try_parse_input_accept() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, ParseAttempt<i64>, Ctx> {
    try_num
      .accepted()
      .map_with(|n, _state| n * 3)
      .try_parse_input(inp)
  }

  let result = run(parse, "7").unwrap();
  assert_eq!(result, ParseAttempt::Accept(21));
}

#[test]
fn map_with_try_parse_input_decline() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, ParseAttempt<i64>, Ctx> {
    try_num
      .accepted()
      .map_with(|n, _state| n * 3)
      .try_parse_input(inp)
  }

  let result = run(parse, "+").unwrap();
  assert_eq!(result, ParseAttempt::Decline);
}

// ── peek_then.rs: TryParseInput impl (uses peek_then_try + Decision) ────────

#[test]
fn peek_then_try_parse_input_continue() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, ParseAttempt<i64>, Ctx> {
    parse_num.peek_then_try(while_num).try_parse_input(inp)
  }

  let result = run(parse, "42 10").unwrap();
  assert_eq!(result, ParseAttempt::Accept(42));
}

#[test]
fn peek_then_try_parse_input_stop() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, ParseAttempt<i64>, Ctx> {
    parse_num.peek_then_try(while_num).try_parse_input(inp)
  }

  let result = run(parse, "+").unwrap();
  assert_eq!(result, ParseAttempt::Decline);
}

#[test]
fn peek_then_try_parse_input_empty() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, ParseAttempt<i64>, Ctx> {
    parse_num.peek_then_try(while_num).try_parse_input(inp)
  }

  let result = run(parse, "").unwrap();
  assert_eq!(result, ParseAttempt::Decline);
}

// ── peek_then_choice.rs: TryParseInput impl ─────────────────────────────────

#[test]
fn peek_then_choice_try_parse_input_accept() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, ParseAttempt<Token>, Ctx> {
    (any(), any())
      .peek_then_try_choice(|_toks| Ok(Some(Branch::B0)))
      .try_parse_input(inp)
  }

  let result = run(parse, "+").unwrap();
  assert!(matches!(result, ParseAttempt::Accept(Token::Plus)));
}

#[test]
fn peek_then_choice_try_parse_input_decline() {
  fn parse<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, ParseAttempt<Token>, Ctx> {
    (any(), any())
      .peek_then_try_choice(|_toks| Ok(None))
      .try_parse_input(inp)
  }

  let result = run(parse, "+").unwrap();
  assert_eq!(result, ParseAttempt::Decline);
}

#[test]
fn peek_then_choice_parse_input_b0() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, Token, Ctx> {
    (any(), any())
      .peek_then_choice(|_toks| Ok(Branch::B0))
      .parse_input(inp)
  }

  let result = run(parse, "+").unwrap();
  assert_eq!(result, Token::Plus);
}

#[test]
fn peek_then_choice_parse_input_b1() {
  fn parse<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, Token, Ctx> {
    (any(), any())
      .peek_then_choice(|_toks| Ok(Branch::B1))
      .parse_input(inp)
  }

  let result = run(parse, "+").unwrap();
  assert_eq!(result, Token::Plus);
}

// ── repeated/mod.rs (using full_ctx for FullContainerEmitter) ───────────────

#[test]
fn repeated_collect_basic() {
  fn parse<'inp, Ctx: TestCx<'inp, E>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, Vec<i64>, Ctx> {
    try_num_e.repeated().collect().parse_input(inp)
  }

  let result: Vec<i64> = run(parse, "1 2 3").unwrap();
  assert_eq!(result, vec![1, 2, 3]);
}

#[test]
fn repeated_collect_empty() {
  fn parse<'inp, Ctx: TestCx<'inp, E>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, Vec<i64>, Ctx> {
    try_num_e.repeated().collect().parse_input(inp)
  }

  let result: Vec<i64> = run(parse, "").unwrap();
  assert_eq!(result, Vec::<i64>::new());
}

#[test]
fn repeated_collect_single() {
  fn parse<'inp, Ctx: TestCx<'inp, E>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, Vec<i64>, Ctx> {
    try_num_e.repeated().collect().parse_input(inp)
  }

  let result: Vec<i64> = run(parse, "99").unwrap();
  assert_eq!(result, vec![99]);
}

#[test]
fn repeated_stops_on_non_num() {
  fn parse<'inp, Ctx: TestCx<'inp, E>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, Vec<i64>, Ctx> {
    try_num_e.repeated().collect().parse_input(inp)
  }

  let result: Vec<i64> = run(parse, "1 2 +").unwrap();
  assert_eq!(result, vec![1, 2]);
}

// ── repeated_while/mod.rs ───────────────────────────────────────────────────

fn while_num_e<'inp, Ctx: AnyCx<'inp>>(
  peeked: &mut Ahead<'_, 'inp, Ctx>,
) -> PResult<'inp, Action, Ctx> {
  Ok(if peeked.next()? == Some(TokenKind::Num) {
    Action::Continue
  } else {
    Action::Stop
  })
}

fn parse_num_e<'inp, Ctx: TestCx<'inp, E>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
  expect(|t: &Token| {
    if matches!(t, Token::Num(_)) {
      Ok(())
    } else {
      Err(Expected::one(TokenKind::Num))
    }
  })
  .parse_input(inp)
  .map(|t| match t {
    Token::Num(n) => n,
    _ => unreachable!(),
  })
}

#[test]
fn repeated_while_collect_basic() {
  fn parse<'inp, Ctx: TestCx<'inp, E>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, Vec<i64>, Ctx> {
    parse_num_e
      .repeated_while(while_num_e)
      .collect()
      .parse_input(inp)
  }

  let result: Vec<i64> = run(parse, "1 2 3").unwrap();
  assert_eq!(result, vec![1, 2, 3]);
}

#[test]
fn repeated_while_collect_empty() {
  fn parse<'inp, Ctx: TestCx<'inp, E>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, Vec<i64>, Ctx> {
    parse_num_e
      .repeated_while(while_num_e)
      .collect()
      .parse_input(inp)
  }

  let result: Vec<i64> = run(parse, "").unwrap();
  assert_eq!(result, Vec::<i64>::new());
}

#[test]
fn repeated_while_stops_on_non_num() {
  fn parse<'inp, Ctx: TestCx<'inp, E>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, Vec<i64>, Ctx> {
    parse_num_e
      .repeated_while(while_num_e)
      .collect()
      .parse_input(inp)
  }

  let result: Vec<i64> = run(parse, "1 2 +").unwrap();
  assert_eq!(result, vec![1, 2]);
}

// ── parse/driver.rs: builder methods ────────────────────────────────────────────

// ── Action variants ─────────────────────────────────────────────────────────

#[test]
fn action_is_variant() {
  assert!(Action::Stop.is_stop());
  assert!(!Action::Stop.is_continue());
  assert!(Action::Continue.is_continue());
  assert!(!Action::Continue.is_stop());
}
