//! Basic parser combinator tests.
//!
//! Exercises `any`, `expect`, `map`, `filter_map`, `filter`, `validate`,
//! `then`, `then_ignore`, `ignore_then`, `then_value`, `and_then`, `opt`,
//! `fold`, `peek_then`, and friends.

use tokora::next::emitter::Ending;

use crate::support::*;

// ── Element parsers ───────────────────────────────────────────────────────────

/// Parse a single `Num` token, return the i64 value.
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

/// Try to parse a `Num` token without consuming on decline.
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

// ── helper parsers ────────────────────────────────────────────────────────────

fn parse_any_token<'inp, Ctx: TestCx<'inp>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Token, Ctx> {
  any().parse_input(inp)
}

fn parse_empty<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, (), Ctx> {
  empty().parse_input(inp)
}

fn parse_fail<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
  fail(|| ()).parse_input(inp)
}

// ── any ───────────────────────────────────────────────────────────────────────

#[test]
fn test_any_num() {
  let result: Token = run(parse_any_token, "42").unwrap();
  assert!(matches!(result, Token::Num(42)));
}

#[test]
fn test_any_plus() {
  let result: Token = run(parse_any_token, "+").unwrap();
  assert!(matches!(result, Token::Plus));
}

#[test]
fn test_any_fails_on_empty() {
  let result: Result<Token, ()> = run(parse_any_token, "");
  assert!(result.is_err());
}

// ── expect ────────────────────────────────────────────────────────────────────

#[test]
fn test_expect_num() {
  let result: i64 = run(parse_num, "42").unwrap();
  assert_eq!(result, 42);
}

#[test]
fn test_expect_negative_num() {
  let result: i64 = run(parse_num, "-7").unwrap();
  assert_eq!(result, -7);
}

#[test]
fn test_expect_num_fails_on_wrong_token() {
  let result: Result<i64, ()> = run(parse_num, "+");
  assert!(result.is_err());
}

#[test]
fn test_expect_num_fails_on_empty() {
  let result: Result<i64, ()> = run(parse_num, "");
  assert!(result.is_err());
}

// ── empty ─────────────────────────────────────────────────────────────────────

#[test]
fn test_empty() {
  let result: () = run(parse_empty, "").unwrap();
  assert_eq!(result, ());
}

// ── fail ──────────────────────────────────────────────────────────────────────

#[test]
fn test_fail_always_fails() {
  let result: Result<i64, ()> = run(parse_fail, "42");
  assert!(result.is_err());
}

// ── map ───────────────────────────────────────────────────────────────────────

#[test]
fn test_map_double() {
  fn parse_doubled<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    parse_num.map(|n| n * 2).parse_input(inp)
  }

  let result: i64 = run(parse_doubled, "7").unwrap();
  assert_eq!(result, 14);
}

// ── filter_map ────────────────────────────────────────────────────────────────

#[test]
fn test_filter_map_positive_num() {
  fn parse_positive<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, i64, Ctx> {
    parse_num
      .filter_map(|n| if n > 0 { Ok(n) } else { Err(().into()) })
      .parse_input(inp)
  }

  let result: i64 = run(parse_positive, "5").unwrap();
  assert_eq!(result, 5);
}

#[test]
fn test_filter_map_rejects_negative() {
  fn parse_positive<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, i64, Ctx> {
    parse_num
      .filter_map(|n| if n > 0 { Ok(n) } else { Err(().into()) })
      .parse_input(inp)
  }

  let result: Result<i64, ()> = run(parse_positive, "-3");
  assert!(result.is_err());
}

// ── filter ────────────────────────────────────────────────────────────────────

#[test]
fn test_filter_positive() {
  fn parse_positive<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, i64, Ctx> {
    parse_num
      .filter(|&n| if n >= 0 { Ok(()) } else { Err(().into()) })
      .parse_input(inp)
  }

  assert_eq!(run(parse_positive, "10").unwrap(), 10);
  assert!(run(parse_positive, "-1").is_err());
}

// ── validate ──────────────────────────────────────────────────────────────────

#[test]
fn test_validate() {
  fn parse_even<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    parse_num
      .validate(|&n| if n % 2 == 0 { Ok(()) } else { Err(().into()) })
      .parse_input(inp)
  }

  assert_eq!(run(parse_even, "4").unwrap(), 4);
  assert!(run(parse_even, "3").is_err());
}

// ── then ──────────────────────────────────────────────────────────────────────

#[test]
fn test_then_two_nums() {
  fn parse_pair<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, (i64, i64), Ctx> {
    parse_num.then(parse_num).parse_input(inp)
  }

  let result: (i64, i64) = run(parse_pair, "3 7").unwrap();
  assert_eq!(result, (3, 7));
}

// ── then_ignore ───────────────────────────────────────────────────────────────

#[test]
fn test_then_ignore_second() {
  fn parse_first_ignore_second<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, i64, Ctx> {
    parse_num.then_ignore(parse_num).parse_input(inp)
  }

  let result: i64 = run(parse_first_ignore_second, "3 7").unwrap();
  assert_eq!(result, 3);
}

// ── ignore_then ───────────────────────────────────────────────────────────────

#[test]
fn test_ignore_then_second() {
  fn parse_ignore_first_get_second<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, i64, Ctx> {
    parse_num.ignore_then(parse_num).parse_input(inp)
  }

  let result: i64 = run(parse_ignore_first_get_second, "1 99").unwrap();
  assert_eq!(result, 99);
}

// ── then_value ────────────────────────────────────────────────────────────────

#[test]
fn test_then_value() {
  fn parse_num_then_true<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, bool, Ctx> {
    parse_num.then_value(|| true).parse_input(inp)
  }

  let result: bool = run(parse_num_then_true, "42").unwrap();
  assert!(result);
}

// ── and_then ──────────────────────────────────────────────────────────────────

#[test]
fn test_and_then_double_if_positive() {
  fn parse_and_transform<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, i64, Ctx> {
    parse_num
      .and_then(|n| if n > 0 { Ok(n * 2) } else { Err(().into()) })
      .parse_input(inp)
  }

  assert_eq!(run(parse_and_transform, "5").unwrap(), 10);
  assert!(run(parse_and_transform, "-1").is_err());
}

// ── manual fold (via try_parse_input loop) ────────────────────────────────────

#[test]
fn test_fold_sum() {
  fn parse_sum<'inp, Ctx: TestCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
    let mut sum = 0i64;
    while let ParseAttempt::Accept(n) = try_num(inp)? {
      sum += n;
    }
    Ok(sum)
  }

  assert_eq!(run(parse_sum, "1 2 3 4 5").unwrap(), 15);
  assert_eq!(run(parse_sum, "").unwrap(), 0);
}

// ── repeated (via TryParseInput::repeated) ────────────────────────────────────

#[test]
fn test_repeated_collect() {
  fn parse_nums<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, Vec<i64>, Ctx> {
    try_num.repeated().collect().parse_input(inp)
  }

  assert_eq!(run(parse_nums, "1 2 3").unwrap(), vec![1, 2, 3]);
  assert_eq!(run(parse_nums, "").unwrap(), Vec::<i64>::new());
}

#[test]
fn test_repeated_at_least() {
  fn parse_nums<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, Vec<i64>, Ctx> {
    try_num.repeated().at_least(2).collect().parse_input(inp)
  }

  assert_eq!(run(parse_nums, "10 20 30").unwrap(), vec![10, 20, 30]);
  // fewer than 2 should fail
  assert!(run(parse_nums, "10").is_err());
}

#[test]
fn test_repeated_at_most() {
  fn parse_nums<'inp, Ctx: TestCx<'inp>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, Vec<i64>, Ctx> {
    try_num.repeated().at_most(2).collect().parse_input(inp)
  }

  assert_eq!(run(parse_nums, "10 20").unwrap(), vec![10, 20]);
  assert_eq!(run(parse_nums, "10").unwrap(), vec![10]);
}

// ── Parser construction ───────────────────────────────────────────────────────
// (merged from parser_construction.rs)

fn parse_first_num<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, i64, Ctx> {
  match inp.next()? {
    Some(tok) => match tok.into_data() {
      Token::Num(n) => Ok(n),
      _ => Err(E.into()),
    },
    None => Err(E.into()),
  }
}

#[test]
fn parser_new_and_apply() {
  let r: Result<i64, _> = run(parse_first_num, "42");
  assert_eq!(r.unwrap(), 42);
}

#[test]
fn parser_with_parser() {
  let r: Result<i64, _> = run(parse_first_num, "42");
  assert_eq!(r.unwrap(), 42);
}

// ── an emitter of one's own, given to the builder ───────────────────────────

struct TestEmitter;

impl<'inp> Emitter<'inp, TestLexer<'inp>, E> for TestEmitter {
  type Mark = ();

  fn mark(&mut self) {}

  fn rewind(&mut self, _: &usize, (): ()) {}

  fn error(&mut self, _: SimpleSpan, error: E) -> tokora::next::Answer<E> {
    Err(Ending::Error(error))
  }

  fn lexer_error(&mut self, _: SimpleSpan, (): ()) -> tokora::next::Answer<E> {
    Err(Ending::Error(E))
  }
}

type OwnCx<'inp> = ParserContext<'inp, TestLexer<'inp>, E, TestEmitter>;

#[test]
fn parser_with_context() {
  let r = tokora::next::Parser::new(parse_first_num)
    .with_emitter(TestEmitter)
    .parse_str("42");
  assert_eq!(r.expect("a number"), 42);
}

#[test]
fn parser_with_parser_and_context() {
  let (r, _) = tokora::next::parse::parse_with::<OwnCx<'_>, _>(
    parse_first_num,
    "42",
    (),
    TestEmitter,
    Limits::DEFAULT,
  );
  assert_eq!(r.expect("a number"), 42);
}

// ── a dialect's bound over the two contexts ─────────────────────────────────

trait Dialect<'inp>:
  Context<'inp, Lexer = TestLexer<'inp>, Error = E, Lang = (), Alloc = DefaultAlloc>
{
}

impl<'inp, C> Dialect<'inp> for C where
  C: Context<'inp, Lexer = TestLexer<'inp>, Error = E, Lang = (), Alloc = DefaultAlloc>
{
}

fn assert_dialect<'inp, C: Dialect<'inp>>() {}

#[test]
fn ctx_bundle_holds_for_fatal_and_verbose_contexts() {
  assert_dialect::<Cx<'_, E>>();
  assert_dialect::<ParserContext<'_, TestLexer<'_>, E, Verbose<E>>>();
}

#[test]
fn trivial_parse_drives_through_the_bundle() {
  fn drive<'inp, O>(
    f: impl FnOnce(&mut Input<'inp, Cx<'inp, E>>) -> PResult<'inp, O, Cx<'inp, E>>,
    src: &'inp str,
  ) -> Result<O, Failure<E>> {
    f(&mut Input::<Cx<'inp, E>>::new(src, Fatal))
  }

  let out = drive(|inp| Ok(inp.next()?.is_some()), "query");
  assert!(matches!(out, Ok(true)));
}

#[test]
fn a_parser_gives_its_parser_back() {
  let mut parser = tokora::next::Parser::<u8, FatalContext<'_, TestLexer<'_>, E>>::new(1);
  assert_eq!(*parser.get_ref(), 1);
  *parser.get_mut() = 2;
  assert_eq!(parser.into_inner(), 2);
}
