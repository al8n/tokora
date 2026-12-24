//! The flat driver's `parse_into`, held to its loop's own contract: each token lexed once, the
//! lexer's state left as the caller set it, the operand parser asked first, each error at the
//! offset it is defined at, the handler told each item once, and its two modes. Then `folding`,
//! held to the same, with what it keeps on an unwind and a kept driver's three parses.

use crate::support::*;

use core::panic::AssertUnwindSafe;
use std::panic::catch_unwind;

use crate::flat_fixture::{
  BareCacheCtx, BareCacheIr, ByteCx, ByteLexer, Expr, Fail, FatalCtx, FatalIr, InfixOp, Landing,
  LimitedIr, Lookahead, Marking, Mode, Operand, Rekeying, Rolling, Signed, Skip, TABLE, Tk, Tok,
  TokCx, TwoDigits, VerboseIr, classified, fold_infix, fold_prefix, forget_classified,
  forget_lexes, forget_skipped, landing, lexes, read_infix, read_postfix, read_prefix, skipped,
};
use crate::flat_items::{Item, Items};
use tokora::{
  next::{
    Lexer,
    pratt::{Bare, Flat, PrattFrame, PrattHandler, flat},
  },
  state::TokenLimiter,
};

/// What a parse returned, what its handler was told, and where it left the input.
#[derive(Debug)]
struct Outcome {
  result: Result<(), Fail>,
  items: Vec<Item>,
  landing: Landing,
}

/// A checked driver at `floor`, capped at `cap`.
fn checked<'inp, const SKIP: bool, Ctx>(
  input: &mut Input<'inp, Ctx>,
  operand: Operand,
  floor: u8,
  cap: usize,
) -> PResult<'inp, Outcome, Ctx>
where
  Ctx: ByteCx<'inp, SKIP>,
{
  let mut items = Items::default();
  let result = flat(TABLE, operand)
    .min_precedence(floor)
    .max_depth(cap)
    .parse_into(input, &mut items)
    .map_err(Failure::into_error);
  Ok(Outcome {
    result,
    items: items.0,
    landing: landing(input)?,
  })
}

/// A checked driver with neither a floor nor a cap.
fn open<'inp, const SKIP: bool, Ctx>(
  input: &mut Input<'inp, Ctx>,
  operand: Operand,
) -> PResult<'inp, Outcome, Ctx>
where
  Ctx: ByteCx<'inp, SKIP>,
{
  let mut items = Items::default();
  let result = flat(TABLE, operand)
    .parse_into(input, &mut items)
    .map_err(Failure::into_error);
  Ok(Outcome {
    result,
    items: items.0,
    landing: landing(input)?,
  })
}

/// A bare driver.
fn bare<'inp, const SKIP: bool, Ctx>(
  input: &mut Input<'inp, Ctx>,
  operand: Operand,
) -> PResult<'inp, Outcome, Ctx>
where
  Ctx: ByteCx<'inp, SKIP>,
{
  let mut items = Items::default();
  let result = flat(TABLE, operand)
    .bare()
    .parse_into(input, &mut items)
    .map_err(Failure::into_error);
  Ok(Outcome {
    result,
    items: items.0,
    landing: landing(input)?,
  })
}

/// Runs `f` over `src` with a rejecting emitter and the default cache.
fn fatal<'inp, const SKIP: bool, O>(
  src: &'inp str,
  f: impl FnOnce(&mut FatalIr<'inp, SKIP>) -> Result<O, Failure<Fail>>,
) -> O {
  f(&mut Input::new(src, Fatal)).expect("the cell catches every error it expects")
}

/// Runs `f` over `src` with a rejecting emitter and a cache of no capacity.
fn uncached<'inp, const SKIP: bool, O>(
  src: &'inp str,
  f: impl FnOnce(&mut BareCacheIr<'inp, SKIP>) -> Result<O, Failure<Fail>>,
) -> O {
  f(&mut Input::new(src, Fatal)).expect("the cell catches every error it expects")
}

fn operand(text: &str) -> Item {
  Item::Operand(String::from(text))
}

const LEFT: PrattInfix<(), (), ()> = PrattInfix::Left(());
const RIGHT: PrattInfix<(), (), ()> = PrattInfix::Right(());
const NEITHER: PrattInfix<(), (), ()> = PrattInfix::Neither(());

// ── Each token lexed once ─────────────────────────────────────────────────────────────────────

/// `-1*2+3^4`: a prefix operator, operands, an operator taken at once (`*`), one that waits for a
/// reduction (`+` reduces `*` first), and one pushed over a pending one (`^`).
const ONCE: &str = "-1*2+3^4;";

/// Every token up to the one that ends the expression is lexed once, whether the operand parser
/// or the driver reads it first, under the default cache and under a cache of no capacity, and in
/// both modes. The token that ends the expression is the one left staged: reading it lexes nothing.
#[test]
fn a_parse_lexes_each_token_once() {
  let expected: Vec<(usize, u8)> = (0..=8).map(|at| (at, 0)).collect();
  for mode in ["checked", "bare"] {
    let cached = fatal::<true, _>(ONCE, |input| {
      forget_lexes();
      let outcome = match mode {
        "checked" => open(input, Operand::STRICT)?,
        _ => bare(input, Operand::STRICT)?,
      };
      Ok((outcome, lexes()))
    });
    assert_eq!(cached.0.result, Ok(()), "{mode}");
    assert_eq!(cached.1, expected, "{mode}, default cache");
    assert_eq!(cached.0.landing.handback, 8, "{mode}");
    assert_eq!(cached.0.landing.next, Some((b';', 8)), "{mode}");
    assert_eq!(
      cached.0.landing.spent, 9,
      "{mode}: the staged `;` is the ninth lex, and the last"
    );

    let unbuffered = uncached::<true, _>(ONCE, |input| {
      forget_lexes();
      let outcome = match mode {
        "checked" => open(input, Operand::STRICT)?,
        _ => bare(input, Operand::STRICT)?,
      };
      Ok((outcome, lexes()))
    });
    assert_eq!(unbuffered.0.result, Ok(()), "{mode}");
    assert_eq!(unbuffered.1, expected, "{mode}, no cache");
    assert_eq!(unbuffered.0.landing.spent, 9, "{mode}");
  }
}

/// At the end of input nothing is staged, and nothing is lexed past the last token.
#[test]
fn a_parse_that_meets_the_end_of_input_stages_nothing() {
  let got = fatal::<true, _>("-1*2+3^4", |input| {
    forget_lexes();
    let outcome = open(input, Operand::STRICT)?;
    Ok((outcome, lexes()))
  });
  assert_eq!(got.0.result, Ok(()));
  assert_eq!(got.1, (0..8).map(|at| (at, 0)).collect::<Vec<_>>());
  assert_eq!(got.0.landing.handback, 8);
  assert_eq!(got.0.landing.next, None);
}

// ── The lexer's state ─────────────────────────────────────────────────────────────────────────

/// A caller switches the lexer's state, parses, consumes the token that ended the expression, and
/// switches back. Every token of the expression and its terminator is lexed under the caller's
/// state, the token after is lexed under the state restored, and the state the lexer ends with is
/// the caller's.
#[test]
fn the_lexer_s_state_is_the_caller_s() {
  let got = fatal::<true, _>("1+2;3", |input| {
    forget_lexes();
    input.set_state(Mode(1));
    let outcome = open(input, Operand::STRICT)?;
    input.set_state(Mode(0));
    let after = input.next()?.map(|tok| tok.data().0);
    Ok((outcome, after, lexes(), *input.state()))
  });
  let (outcome, after, lexed, state) = got;
  assert_eq!(outcome.result, Ok(()));
  assert_eq!(
    outcome.landing.next,
    Some((b';', 3)),
    "the terminator is consumed, staged under the expression's state"
  );
  assert_eq!(after, Some(b'3'));
  assert_eq!(lexed, vec![(0, 1), (1, 1), (2, 1), (3, 1), (4, 0)]);
  assert_eq!(state, Mode(0));
}

// ── The operand parser first ──────────────────────────────────────────────────────────────────

/// A head that the operand parser and the table's prefix row would both take is the operand
/// parser's. Where it declines, the head is the table's prefix operator.
#[test]
fn the_operand_parser_is_asked_first() {
  let minus = Operand {
    crossing: false,
    extra: Some(b'-'),
  };
  let got = fatal::<true, _>("-1;", |input| open(input, minus));
  assert_eq!(got.result, Ok(()));
  assert_eq!(got.items, vec![operand("-")]);
  assert_eq!(got.landing.next, Some((b'1', 1)));

  let got = fatal::<true, _>("-1;", |input| open(input, Operand::STRICT));
  assert_eq!(got.result, Ok(()));
  assert_eq!(got.items, vec![Item::Prefix(b'-', 0, 40), operand("1")]);
  assert_eq!(got.landing.next, Some((b';', 2)));
}

/// An operand parser that crosses no trivia is asked again once the driver has crossed it.
#[test]
fn a_strict_operand_parser_behind_trivia_is_asked_again() {
  let got = fatal::<false, _>("  7 ;", |input| open(input, Operand::STRICT));
  assert_eq!(got.result, Ok(()));
  assert_eq!(got.items, vec![operand("7")]);
  assert_eq!(got.landing.handback, 4, "the trailing trivia is consumed");
  assert_eq!(got.landing.next, Some((b';', 4)));
}

// ── The errors, with the input they leave and the offset they carry ───────────────────────────

/// A missing operand is `UnexpectedEoLhs` at the start and after a prefix operator, and
/// `UnexpectedEoRhs` directly after an infix operator, at `span().end()`, with the token found in
/// its place left on the input. Over a lexer that skips trivia the offset is the end of the
/// operator before it.
#[test]
fn a_missing_operand_over_a_skipping_lexer() {
  let no_term = |at| Fail::EoLhs {
    at,
    terminal: false,
  };
  let no_right = |at| Fail::EoRhs {
    at,
    terminal: false,
  };

  let got = fatal::<true, _>(";", |input| open(input, Operand::STRICT));
  assert_eq!(got.result, Err(no_term(0)));
  assert_eq!(got.landing.next, Some((b';', 0)));

  // `1`@0, `+`@2, `-`@4, `;`@6.
  let got = fatal::<true, _>("1 + - ;", |input| open(input, Operand::STRICT));
  assert_eq!(got.result, Err(no_term(5)));
  assert_eq!(got.landing.handback, 5);
  assert_eq!(got.landing.next, Some((b';', 6)));

  // `1`@0, `+`@2, `;`@4.
  let got = fatal::<true, _>("1 + ;", |input| open(input, Operand::STRICT));
  assert_eq!(got.result, Err(no_right(3)));
  assert_eq!(got.landing.handback, 3);
  assert_eq!(got.landing.next, Some((b';', 4)));
}

/// Over a lexer that surfaces trivia, the trivia at the term is committed first, so the offset is
/// the start of the token found in the operand's place.
#[test]
fn a_missing_operand_over_a_surfacing_lexer() {
  for operand in [Operand::STRICT, Operand::CROSSING] {
    let got = fatal::<false, _>("1 +  ;", |input| open(input, operand));
    assert_eq!(
      got.result,
      Err(Fail::EoRhs {
        at: 5,
        terminal: false
      }),
      "{operand:?}"
    );
    assert_eq!(got.landing.next, Some((b';', 5)), "{operand:?}");

    let got = fatal::<false, _>("1 + - ;", |input| open(input, operand));
    assert_eq!(
      got.result,
      Err(Fail::EoLhs {
        at: 6,
        terminal: false
      }),
      "{operand:?}"
    );
    assert_eq!(got.landing.next, Some((b';', 6)), "{operand:?}");
  }
}

/// A repeated non-associative operator is `NonAssociativeChain` at `span().end()`, with the
/// operator left on the input: the handback. The trivia before it is committed, so over a lexer
/// that surfaces trivia the offset is the operator's head.
#[test]
fn a_repeated_non_associative_operator_is_refused_where_it_is_read() {
  let got = fatal::<true, _>("1<2<3;", |input| open(input, Operand::STRICT));
  assert_eq!(got.result, Err(Fail::Chain { at: 3 }));
  assert_eq!(got.landing.handback, 3);
  assert_eq!(got.landing.next, Some((b'<', 3)));
  assert_eq!(
    got.items,
    vec![
      operand("1"),
      Item::Infix(b'<', 1, NEITHER, 15),
      operand("2")
    ]
  );

  let got = fatal::<false, _>("1<2   <3;", |input| open(input, Operand::STRICT));
  assert_eq!(got.result, Err(Fail::Chain { at: 6 }));
  assert_eq!(got.landing.handback, 6);
  assert_eq!(got.landing.next, Some((b'<', 6)));
}

/// An operator below the floor ends the expression, and is the next token.
#[test]
fn an_operator_below_the_floor_ends_the_expression() {
  let got = fatal::<true, _>("1*2+3;", |input| {
    checked(input, Operand::STRICT, 11, usize::MAX)
  });
  assert_eq!(got.result, Ok(()));
  assert_eq!(
    got.items,
    vec![operand("1"), Item::Infix(b'*', 1, LEFT, 20), operand("2")]
  );
  assert_eq!(got.landing.handback, 3);
  assert_eq!(got.landing.next, Some((b'+', 3)));
}

/// The operator past the cap is `PrattStackFull` at the end of that operator, which is consumed,
/// reporting the cap. It is terminal, and the trip is counted on the input session.
#[test]
fn the_operator_past_the_cap_is_a_full_stack() {
  let got = fatal::<true, _>("1^2^3^4;", |input| {
    let outcome = checked(input, Operand::STRICT, 0, 2)?;
    Ok(outcome)
  });
  // The count of trips on the input session, which this cell also asserted, is gone.
  let outcome = got;
  assert_eq!(outcome.result, Err(Fail::Full { at: 6, capacity: 2 }));
  assert!(outcome.result.unwrap_err().is_terminal());
  assert_eq!(outcome.landing.next, Some((b'4', 6)));
}

// ── A zero-token operator ─────────────────────────────────────────────────────────────────────

/// An `Adjacent` row below the floor is declined: the expression ends there. At a latched power it
/// repeats the chain. Otherwise it is refused as `UnexpectedEoRhs`, its token left on the input, in
/// both modes.
#[test]
fn an_adjacent_row_is_declined_chained_or_refused() {
  let got = fatal::<true, _>("1@;", |input| {
    checked(input, Operand::STRICT, 20, usize::MAX)
  });
  assert_eq!(got.result, Ok(()));
  assert_eq!(got.landing.next, Some((b'@', 1)));

  let got = fatal::<true, _>("1<2@;", |input| open(input, Operand::STRICT));
  assert_eq!(got.result, Err(Fail::Chain { at: 3 }));
  assert_eq!(got.landing.next, Some((b'@', 3)));

  let refused = Err(Fail::EoRhs {
    at: 1,
    terminal: false,
  });
  let got = fatal::<true, _>("1@;", |input| open(input, Operand::STRICT));
  assert_eq!(got.result, refused);
  assert_eq!(got.landing.next, Some((b'@', 1)));
  let got = fatal::<true, _>("1@;", |input| bare(input, Operand::STRICT));
  assert_eq!(got.result, refused);
  assert_eq!(got.landing.next, Some((b'@', 1)));
}

// ── A scanner stop ────────────────────────────────────────────────────────────────────────────

// `a_scanner_stop_is_the_terminal_error` is not moved: a scanner trip is no terminal error any more, and no
// count of trips is kept.

// `a_decline_over_a_scanner_stop_is_the_terminal_error` is not moved: a scanner trip is no terminal error any more, and no
// count of trips is kept.

// `a_stop_a_handler_met_ends_the_expression_in_the_stop` is not moved: a scanner trip is no terminal error any more, and no
// count of trips is kept.

// `a_stop_a_rollback_erased_is_still_the_terminal_error` is not moved: a scanner trip is no terminal error any more, and no
// count of trips is kept.

// `a_trip_after_a_re_key_is_still_the_terminal_error` is not moved: a scanner trip is no terminal error any more, and no
// count of trips is kept.

/// Recovering from a stop is the caller's, once the expression has ended. Under a lexer-side limit
/// of one token, an expression over `12` trips inside its operand parser's attempt and ends in the
/// terminal stop. The caller then installs a wider limit, and the same expression parses.
#[test]
fn the_caller_recovers_from_a_stop_by_re_keying() {
  let mut input: LimitedIr<'_> = Input::with(
    "12",
    TokenLimiter::with_limitation(1),
    Fatal,
    Limits::DEFAULT,
  );
  let got = (|input: &mut LimitedIr<'_>| -> Result<_, Failure<Fail>> {
    let first = flat(TABLE, Rolling)
      .parse_into(input, &mut ())
      .map_err(Failure::into_error);
    input.set_state(TokenLimiter::with_limitation(8));
    let second = flat(TABLE, Rolling)
      .parse_into(input, &mut ())
      .map_err(Failure::into_error);
    Ok((first, second))
  })(&mut input)
  .expect("the parse's own error is caught");
  assert_eq!(
    got,
    (
      Err(Fail::Eot {
        at: 0,
        terminal: true
      }),
      Ok(())
    )
  );
}

// `a_decline_over_a_refused_descent_is_the_terminal_error` is not moved: a scanner trip is no terminal error any more, and no
// count of trips is kept.

// ── The handler's contract ────────────────────────────────────────────────────────────────────

/// Each item is told once, in written order. No trivia token is told, and no operator the mode
/// left on the input.
#[test]
fn the_handler_is_told_each_item_once_in_written_order() {
  let got = fatal::<false, _>(" -1 * 2 + 3 ! = 4 ;", |input| {
    checked(input, Operand::STRICT, 6, usize::MAX)
  });
  assert_eq!(got.result, Ok(()));
  assert_eq!(
    got.items,
    vec![
      Item::Prefix(b'-', 1, 40),
      operand("1"),
      Item::Infix(b'*', 4, LEFT, 20),
      operand("2"),
      Item::Infix(b'+', 8, LEFT, 10),
      operand("3"),
      Item::Postfix(b'!', 12, 50),
    ]
  );
  assert_eq!(
    got.landing.next,
    Some((b'=', 14)),
    "`=` is below the floor and is not told"
  );
}

/// A handler that reads on: the rest of `<>` in `on_infix`, and a digit after `!` in `on_postfix`.
#[derive(Debug, Default)]
struct ReadsOn {
  items: Items,
  read: Vec<(u8, usize)>,
}

impl<'inp, Ctx> PrattHandler<'inp, u8, String, Ctx> for ReadsOn
where
  Ctx: TokCx<'inp>,
{
  fn on_prefix(
    &mut self,
    input: &mut Input<'inp, Ctx>,
    operator: Precedenced<Spanned<Tok, SimpleSpan>, u8>,
  ) -> PResult<'inp, (), Ctx> {
    self.items.on_prefix(input, operator)
  }

  fn on_operand(
    &mut self,
    input: &mut Input<'inp, Ctx>,
    operand: String,
  ) -> PResult<'inp, (), Ctx> {
    self.items.on_operand(input, operand)
  }

  fn on_infix(
    &mut self,
    input: &mut Input<'inp, Ctx>,
    operator: Precedenced<
      PrattInfix<Spanned<Tok, SimpleSpan>, Spanned<Tok, SimpleSpan>, Spanned<Tok, SimpleSpan>>,
      u8,
    >,
  ) -> PResult<'inp, (), Ctx> {
    let (PrattInfix::Left(tok) | PrattInfix::Right(tok) | PrattInfix::Neither(tok)) =
      operator.token_ref();
    let spelled = tok.data().0 == b'<';
    self.items.on_infix(input, operator)?;
    if spelled && let Some(rest) = input.try_expect(|tok| tok.data().0 == b'>')? {
      self.read.push((rest.data().0, rest.span().start()));
    }
    Ok(())
  }

  fn on_postfix(
    &mut self,
    input: &mut Input<'inp, Ctx>,
    operator: Precedenced<Spanned<Tok, SimpleSpan>, u8>,
  ) -> PResult<'inp, (), Ctx> {
    let indexed = operator.token_ref().data().0 == b'!';
    self.items.on_postfix(input, operator)?;
    if indexed && let Some(rest) = input.try_expect(|tok| tok.data().0.is_ascii_digit())? {
      self.read.push((rest.data().0, rest.span().start()));
    }
    Ok(())
  }
}

/// What a handler commits lands in the expression, and the driver then reads the next head
/// afresh: after `<>` the operand, and after `!5` the operator.
#[test]
fn a_handler_that_reads_on_is_followed_by_a_fresh_read() {
  let got = fatal::<true, _>("1<>2!5+3;", |input| {
    let mut handler = ReadsOn::default();
    let result = flat(TABLE, Operand::STRICT).parse_into(input, &mut handler);
    Ok((result, handler, landing(input)?))
  });
  let (result, handler, landing) = got;
  assert_eq!(result, Ok(()));
  assert_eq!(handler.read, vec![(b'>', 2), (b'5', 5)]);
  assert_eq!(
    handler.items.0,
    vec![
      operand("1"),
      Item::Infix(b'<', 1, NEITHER, 15),
      operand("2"),
      Item::Postfix(b'!', 4, 50),
      Item::Infix(b'+', 6, LEFT, 10),
      operand("3"),
    ]
  );
  assert_eq!(landing.next, Some((b';', 8)));
}

// ── The two modes ─────────────────────────────────────────────────────────────────────────────

/// A bare driver takes a repeated non-associative operator, tells it, and reads on.
#[test]
fn a_bare_driver_takes_a_repeated_non_associative_operator() {
  let got = fatal::<true, _>("1<2<3;", |input| bare(input, Operand::STRICT));
  assert_eq!(got.result, Ok(()));
  assert_eq!(
    got.items,
    vec![
      operand("1"),
      Item::Infix(b'<', 1, NEITHER, 15),
      operand("2"),
      Item::Infix(b'<', 3, NEITHER, 15),
      operand("3"),
    ]
  );
  assert_eq!(got.landing.next, Some((b';', 5)));
}

/// A bare driver has no floor: the operator of the lowest power is taken, as is every operator its
/// table names.
#[test]
fn a_bare_driver_takes_the_lowest_power() {
  let got = fatal::<true, _>("1=2&3;", |input| bare(input, Operand::STRICT));
  assert_eq!(got.result, Ok(()));
  assert_eq!(
    got.items,
    vec![
      operand("1"),
      Item::Infix(b'=', 1, RIGHT, 5),
      operand("2"),
      Item::Infix(b'&', 3, RIGHT, 10),
      operand("3"),
    ]
  );
}

/// A bare driver's two missing-operand errors are a checked driver's, on the same inputs.
#[test]
fn a_bare_driver_reports_a_missing_operand_as_a_checked_one_does() {
  for src in ["1 + - ;", "1 + ;", ";", "- ;", "1 + - - ;"] {
    let checked = fatal::<true, _>(src, |input| open(input, Operand::STRICT));
    let bare = fatal::<true, _>(src, |input| bare(input, Operand::STRICT));
    assert!(checked.result.is_err(), "{src}");
    assert_eq!(bare.result, checked.result, "{src}");
    assert_eq!(bare.landing, checked.landing, "{src}");
    assert_eq!(bare.items, checked.items, "{src}");
  }
}

/// A bare driver is smaller than a checked one by the stack: it holds none.
#[test]
fn a_bare_driver_holds_no_stack() {
  type CheckedDriver = Flat<Expr, u8, Operand>;
  type BareDriver = Flat<Expr, u8, Operand, Bare>;
  const _: () = assert!(core::mem::size_of::<Bare>() == 0);
  const _: () = assert!(core::mem::size_of::<BareDriver>() < core::mem::size_of::<CheckedDriver>());
  assert_eq!(
    core::mem::size_of::<BareDriver>(),
    core::mem::size_of::<Operand>()
  );
}

// ── `folding` ─────────────────────────────────────────────────────────────────────────────────

/// What `folding` returned, and where it left the input.
#[derive(Debug)]
struct Folded {
  result: Result<String, Fail>,
  landing: Landing,
}

/// A driver made by `folding` at `floor`, over the fixture's folds that read on.
fn folded<'inp, const SKIP: bool, Ctx>(
  input: &mut Input<'inp, Ctx>,
  operand: Operand,
  floor: u8,
) -> PResult<'inp, Folded, Ctx>
where
  Ctx: ByteCx<'inp, SKIP>,
{
  let result = flat(TABLE, operand)
    .min_precedence(floor)
    .folding::<Ctx, _, _, _>(read_prefix, read_infix, read_postfix)
    .parse_input(input)
    .map_err(Failure::into_error);
  Ok(Folded {
    result,
    landing: landing(input)?,
  })
}

/// A prefix or a postfix operator's fold over any lexer and any value, which builds nothing and
/// reads nothing: the value is its operand's.
fn first<'inp, Ctx: Context<'inp>, O, Operator>(
  _input: &mut Input<'inp, Ctx>,
  operand: O,
  _operator: Operator,
) -> PResult<'inp, O, Ctx> {
  Ok(operand)
}

/// An infix operator's fold over any lexer and any value, which builds nothing and reads nothing:
/// the value is its left operand's.
fn first_infix<'inp, Ctx: Context<'inp>, O, Operator>(
  _input: &mut Input<'inp, Ctx>,
  left: O,
  _right: O,
  _operator: Operator,
) -> PResult<'inp, O, Ctx> {
  Ok(left)
}

/// `-1*2+3^4i5e6;`: the tokens of [`ONCE`], then an `i` whose fold reads `e6` on, moving the
/// input.
const ONCE_FOLDED: &str = "-1*2+3^4i5e6;";

/// `folding` lexes each token once, under the default cache and under a cache of no capacity: at an
/// operand and at a prefix operator, where an operator is taken at once and where it waits for a
/// reduction, and after a fold that moved the input. The token that ends the expression is the one
/// left staged.
#[test]
fn folding_lexes_each_token_once() {
  let expected: Vec<(usize, u8)> = (0..=12).map(|at| (at, 0)).collect();
  let tree = Ok(String::from("((((-1)*2)+(3^4))i5e6)"));

  let cached = fatal::<true, _>(ONCE_FOLDED, |input| {
    forget_lexes();
    let folded = folded(input, Operand::STRICT, 0)?;
    Ok((folded, lexes()))
  });
  assert_eq!(cached.0.result, tree);
  assert_eq!(cached.1, expected, "default cache");
  assert_eq!(cached.0.landing.next, Some((b';', 12)));
  assert_eq!(
    cached.0.landing.spent, 13,
    "the staged `;` is the 13th lex, and the last"
  );

  let unbuffered = uncached::<true, _>(ONCE_FOLDED, |input| {
    forget_lexes();
    let folded = folded(input, Operand::STRICT, 0)?;
    Ok((folded, lexes()))
  });
  assert_eq!(unbuffered.0.result, tree);
  assert_eq!(unbuffered.1, expected, "no cache");
  assert_eq!(unbuffered.0.landing.spent, 13);
}

/// At the end of input `folding` stages nothing, and lexes nothing past the last token.
#[test]
fn folding_at_the_end_of_input_stages_nothing() {
  let got = fatal::<true, _>("-1*2+3^4", |input| {
    forget_lexes();
    let folded = folded(input, Operand::STRICT, 0)?;
    Ok((folded, lexes()))
  });
  assert_eq!(got.0.result, Ok(String::from("(((-1)*2)+(3^4))")));
  assert_eq!(got.1, (0..8).map(|at| (at, 0)).collect::<Vec<_>>());
  assert_eq!(got.0.landing.next, None);
}

/// Under `folding` too, every token of the expression and its terminator is lexed under the
/// caller's state, and the state the lexer ends with is the caller's.
#[test]
fn folding_leaves_the_lexer_s_state_the_caller_s() {
  let got = fatal::<true, _>("1+2;3", |input| {
    forget_lexes();
    input.set_state(Mode(1));
    let folded = folded(input, Operand::STRICT, 0)?;
    input.set_state(Mode(0));
    let after = input.next()?.map(|tok| tok.data().0);
    Ok((folded, after, lexes(), *input.state()))
  });
  let (folded, after, lexed, state) = got;
  assert_eq!(folded.result, Ok(String::from("(1+2)")));
  assert_eq!(folded.landing.next, Some((b';', 3)));
  assert_eq!(after, Some(b'3'));
  assert_eq!(lexed, vec![(0, 1), (1, 1), (2, 1), (3, 1), (4, 0)]);
  assert_eq!(state, Mode(0));
}

/// Under `folding` too, the operand parser is asked first: a head that it and the table's prefix
/// row would both take is an operand. One that crosses no trivia is asked again once the driver
/// has crossed it.
#[test]
fn folding_asks_the_operand_parser_first() {
  let minus = Operand {
    crossing: false,
    extra: Some(b'-'),
  };
  let got = fatal::<true, _>("-1;", |input| folded(input, minus, 0));
  assert_eq!(got.result, Ok(String::from("-")));
  assert_eq!(got.landing.next, Some((b'1', 1)));

  let got = fatal::<true, _>("-1;", |input| folded(input, Operand::STRICT, 0));
  assert_eq!(got.result, Ok(String::from("(-1)")));
  assert_eq!(got.landing.next, Some((b';', 2)));

  let got = fatal::<false, _>("  7 ;", |input| folded(input, Operand::STRICT, 0));
  assert_eq!(got.result, Ok(String::from("7")));
  assert_eq!(got.landing.handback, 4, "the trailing trivia is consumed");
  assert_eq!(got.landing.next, Some((b';', 4)));
}

/// `folding` ends and refuses where `parse_into` does, at the same offsets, with the token found
/// left on the input: a missing operand of either side, a repeated non-associative operator, an
/// operator below the floor, and an `Adjacent` row declined below the floor, chained at a latched
/// power, and refused otherwise.
#[test]
fn folding_ends_and_refuses_where_parse_into_does() {
  let cases = [
    (
      "1 + - ;",
      0,
      Err(Fail::EoLhs {
        at: 5,
        terminal: false,
      }),
      Some((b';', 6)),
    ),
    (
      "1 + ;",
      0,
      Err(Fail::EoRhs {
        at: 3,
        terminal: false,
      }),
      Some((b';', 4)),
    ),
    ("1<2<3;", 0, Err(Fail::Chain { at: 3 }), Some((b'<', 3))),
    ("1*2+3;", 11, Ok(String::from("(1*2)")), Some((b'+', 3))),
    ("1@;", 20, Ok(String::from("1")), Some((b'@', 1))),
    ("1<2@;", 0, Err(Fail::Chain { at: 3 }), Some((b'@', 3))),
    (
      "1@;",
      0,
      Err(Fail::EoRhs {
        at: 1,
        terminal: false,
      }),
      Some((b'@', 1)),
    ),
  ];
  for (src, floor, result, next) in cases {
    let got = fatal::<true, _>(src, |input| folded(input, Operand::STRICT, floor));
    assert_eq!(got.result, result, "{src} at {floor}");
    assert_eq!(got.landing.next, next, "{src} at {floor}");
  }
}

// `a_scanner_stop_is_folding_s_terminal_error` is not moved: a scanner trip is no terminal error any more, and no
// count of trips is kept.

// `a_stop_user_code_met_is_folding_s_terminal_error` is not moved: a scanner trip is no terminal error any more, and no
// count of trips is kept.

// `a_trip_user_code_rolled_back_or_caught_is_folding_s_terminal_error` is not moved: a scanner trip is no terminal error any more, and no
// count of trips is kept.

/// `1+2` folds to `(1+2)`, and the fold of `^` panics.
fn panics_at_caret<'inp, const SKIP: bool, Ctx>(
  input: &mut Input<'inp, Ctx>,
  left: String,
  right: String,
  operator: InfixOp,
) -> PResult<'inp, String, Ctx>
where
  Ctx: ByteCx<'inp, SKIP>,
{
  let (PrattInfix::Left(tok) | PrattInfix::Right(tok) | PrattInfix::Neither(tok)) =
    operator.token_ref();
  assert_ne!(tok.data().0, b'^', "the fold of `^` panics, as asked");
  fold_infix(input, left, right, operator)
}

/// What an unwind out of a fold leaves. Under `folding` nothing restores the input: it stands where
/// the fold was called, past the `4` of `1+2*3^4;`. The typed driver's guard restores the whole
/// expression: its input stands at the start.
#[test]
fn an_unwind_out_of_a_fold_keeps_what_was_consumed() {
  for flat_driver in [true, false] {
    let at = fatal::<true, _>("1+2*3^4;", |input| {
      let unwound = catch_unwind(AssertUnwindSafe(|| {
        if flat_driver {
          flat(TABLE, Operand::STRICT)
            .folding::<FatalCtx<'_, true>, _, _, _>(fold_prefix, panics_at_caret, first)
            .parse_input(input)
        } else {
          pratt::<FatalCtx<'_, true>, _, _, _, _, _, _, _, _, _, _, _, _>(
            TABLE.lhs(Operand::STRICT),
            TABLE.rhs(),
            fold_prefix,
            panics_at_caret,
            first,
          )
          .parse_input(input)
        }
      }));
      assert!(unwound.is_err(), "the fold of `^` panicked");
      Ok(input.offset())
    });
    assert_eq!(at, if flat_driver { 7 } else { 0 }, "flat: {flat_driver}");
  }
}

/// `1!` folds to `(1!)`, and the fold of `!` panics.
fn panics_at_bang<'inp, const SKIP: bool, Ctx>(
  _input: &mut Input<'inp, Ctx>,
  operand: String,
  operator: Precedenced<Tk, u8>,
) -> PResult<'inp, String, Ctx>
where
  Ctx: ByteCx<'inp, SKIP>,
{
  let byte = operator.into_data().into_data().0;
  assert_ne!(byte, b'!', "the fold of `!` panics, as asked");
  Ok(format!("({operand}{})", char::from(byte)))
}

/// Runs `f` over a `'static` source with a rejecting emitter and the default cache, so that one
/// driver can serve several parses.
fn kept<O>(
  src: &'static str,
  f: impl FnOnce(&mut FatalIr<'static, true>) -> Result<O, Failure<Fail>>,
) -> O {
  f(&mut Input::new(src, Fatal)).expect("the cell catches every error it expects")
}

/// One driver made by `folding`, three parses: one that fails in the middle of a chain with five
/// operators pending, one in which a fold panics with five pending and the unwind is caught, and a
/// valid one, which builds the right tree.
#[test]
fn one_folding_driver_serves_three_parses() {
  let mut driver = flat(TABLE, Operand::STRICT).folding::<FatalCtx<'static, true>, _, _, _>(
    fold_prefix,
    fold_infix,
    panics_at_bang,
  );
  let failed = kept("1^2^3^4^5^;", |input| {
    Ok(driver.parse_input(input).map_err(Failure::into_error))
  });
  assert_eq!(
    failed,
    Err(Fail::EoRhs {
      at: 10,
      terminal: false
    })
  );
  let unwound = catch_unwind(AssertUnwindSafe(|| {
    kept("1^2^3^4^5^6!;", |input| {
      Ok(driver.parse_input(input).map_err(Failure::into_error))
    })
  }));
  assert!(unwound.is_err(), "the fold of `!` panicked");
  let parsed = kept("1^2^3;", |input| {
    Ok(driver.parse_input(input).map_err(Failure::into_error))
  });
  assert_eq!(parsed, Ok(String::from("(1^(2^3))")));
}

// `a_stop_a_fold_met_is_terminal_before_the_next_fold_runs` is not moved: a scanner trip is no terminal error any more, and no
// count of trips is kept.

/// A caught unwind out of a fold leaves nothing in a storage the caller lent. Over `1^2!;` the `!`
/// binds tighter than the pending `^`, and its fold panics while the `^`'s frame owns the left
/// operand. Once the unwind is caught, the caller's `Vec` holds no frame, and it keeps its
/// allocation for the next parse.
#[test]
fn an_unwind_out_of_a_fold_leaves_a_lent_storage_empty() {
  let mut frames: Vec<PrattFrame<String, Tk, Tk, Tk, Tk, u8>> = Vec::new();
  let unwound = catch_unwind(AssertUnwindSafe(|| {
    fatal::<true, _>("1^2!;", |input| {
      Ok(
        flat(TABLE, Operand::STRICT)
          .folding::<FatalCtx<'_, true>, _, _, _>(fold_prefix, fold_infix, panics_at_bang)
          .with_stack(&mut frames)
          .parse_input(input),
      )
    })
  }));
  assert!(unwound.is_err(), "the fold of `!` panicked");
  assert!(frames.is_empty(), "{} frames are left", frames.len());
  assert!(frames.capacity() > 0, "the allocation is kept for reuse");
}

/// A digit, as its own text, over any lexer of the fixture's token.
#[derive(Debug, Clone, Copy)]
struct AnyDigit;

impl<'inp, L, Ctx> TryParseInput<'inp, Ctx> for AnyDigit
where
  L: Lexer<'inp, Token = Tok>,
  Ctx: Context<'inp, Lexer = L, Error = Fail, Lang = ()>,
{
  type Output = String;

  fn try_parse_input(
    &mut self,
    input: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, ParseAttempt<String>, Ctx> {
    Ok(
      match input.try_expect(|tok| tok.data().0.is_ascii_digit())? {
        Some(tok) => ParseAttempt::Accept(char::from(tok.into_data().0).to_string()),
        None => ParseAttempt::Decline,
      },
    )
  }
}

/// The input a closure over the marking lexer, with a rejecting emitter, is handed.
type MarkingIr<'inp> = Input<'inp, FatalContext<'inp, Marking<'inp>, Fail>>;

/// `-1` folds to `(-1)`, and the fold takes the end marker after its operand, where one is next.
fn takes_marker<'inp>(
  input: &mut MarkingIr<'inp>,
  operand: String,
  operator: Precedenced<Tk, u8>,
) -> PResult<'inp, String, FatalContext<'inp, Marking<'inp>, Fail>> {
  let marker = input
    .try_expect(|tok| tok.data().0 == b'.')?
    .map_or("", |_| ".");
  Ok(format!(
    "({}{operand}{marker})",
    char::from(operator.into_data().into_data().0)
  ))
}

/// `1+2` folds to `(1+2)`, over the marking lexer.
fn marked_infix<'inp>(
  _input: &mut MarkingIr<'inp>,
  left: String,
  right: String,
  operator: InfixOp,
) -> PResult<'inp, String, FatalContext<'inp, Marking<'inp>, Fail>> {
  let (PrattInfix::Left(tok) | PrattInfix::Right(tok) | PrattInfix::Neither(tok)) =
    operator.into_data();
  Ok(format!("({left}{}{right})", char::from(tok.into_data().0)))
}

/// A fold can take the head without moving `span().end()`. The marking lexer ends `1` and the
/// marker after it at one offset, under two states, and the prefix fold of `-1+2;` takes the
/// marker. The head is read again after the fold, so `folding` builds the typed driver's
/// `((-1.)+2)` rather than ending at `(-1.)` with `+2` left.
#[test]
fn a_fold_that_takes_a_token_ending_at_the_same_offset_is_followed_by_a_fresh_read() {
  for folding in [true, false] {
    let mut input: MarkingIr<'_> = Input::new("-1+2;", Fatal);
    let got = (|input: &mut MarkingIr<'_>| -> Result<_, Failure<Fail>> {
      Ok(if folding {
        flat(TABLE, AnyDigit)
          .folding::<FatalContext<'_, Marking<'_>, Fail>, _, _, _>(
            takes_marker,
            marked_infix,
            first,
          )
          .parse_input(input)
          .map_err(Failure::into_error)
      } else {
        pratt::<FatalContext<'_, Marking<'_>, Fail>, _, _, _, _, _, _, _, _, _, _, _, _>(
          TABLE.lhs(AnyDigit),
          TABLE.rhs(),
          takes_marker,
          marked_infix,
          first,
        )
        .parse_input(input)
        .map_err(Failure::into_error)
      })
    })(&mut input)
    .expect("the parse's own error is caught");
    assert_eq!(got, Ok(String::from("((-1.)+2)")), "folding: {folding}");
  }
}

/// The end of input is read once, however many folds follow it: over N prefix operators, `1` and N
/// spaces, which the lexer steps over, the spaces are visited once in all, where a read after each
/// fold would visit them N + 1 times over.
#[test]
fn the_end_of_input_is_read_once_across_the_folds_that_follow_it() {
  for n in [16, 64] {
    let src = format!("{}1{}", "-".repeat(n), " ".repeat(n));
    let (result, visited) = fatal::<true, _>(&src, |input| {
      forget_skipped();
      let result = flat(TABLE, Operand::STRICT)
        .folding::<FatalCtx<'_, true>, _, _, _>(first, first_infix, first)
        .parse_input(input);
      Ok((result, skipped()))
    });
    assert_eq!(result, Ok(String::from("1")), "{n}");
    assert!(
      (n..=2 * n).contains(&visited),
      "{n} prefix operators and {n} spaces: {visited} spaces visited"
    );
  }
}

/// An operand whose destructor panics for the digit `2`, outside an unwind.
#[derive(Debug)]
struct Bomb(u8);

impl Drop for Bomb {
  fn drop(&mut self) {
    if self.0 == b'2' && !std::thread::panicking() {
      panic!("the operand `2` panics when it is dropped, as asked");
    }
  }
}

/// A digit, as a [`Bomb`].
#[derive(Debug, Clone, Copy)]
struct Bombs;

impl<'inp, Ctx> TryParseInput<'inp, Ctx> for Bombs
where
  Ctx: TokCx<'inp>,
{
  type Output = Bomb;

  fn try_parse_input(
    &mut self,
    input: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, ParseAttempt<Bomb>, Ctx> {
    Ok(
      match input.try_expect(|tok| tok.data().0.is_ascii_digit())? {
        Some(tok) => ParseAttempt::Accept(Bomb(tok.into_data().0)),
        None => ParseAttempt::Decline,
      },
    )
  }
}

/// A destructor that unwinds while a parse's storage is emptied does not stop the emptying. Over
/// `1^2^3^;` the last `^`'s operand is missing, and the storage the caller lent holds the frames
/// of the two before it, which own `1` and `2`. Emptying it drops `2`, whose destructor panics,
/// and the rest is drained all the same: once the unwind is caught, the caller's `Vec` is empty,
/// and keeps its allocation.
#[test]
fn a_destructor_that_unwinds_while_a_lent_storage_empties_leaves_it_empty() {
  let mut frames: Vec<PrattFrame<Bomb, Tk, Tk, Tk, Tk, u8>> = Vec::new();
  let unwound = catch_unwind(AssertUnwindSafe(|| {
    fatal::<true, _>("1^2^3^;", |input| {
      Ok(
        flat(TABLE, Bombs)
          .folding::<FatalCtx<'_, true>, _, _, _>(first, first_infix, first)
          .with_stack(&mut frames)
          .parse_input(input)
          .map(|_| ()),
      )
    })
  }));
  assert!(unwound.is_err(), "dropping `2` panicked");
  assert!(frames.is_empty(), "{} frames are left", frames.len());
  assert!(frames.capacity() > 0, "the allocation is kept for reuse");
}

/// `folding` over `input`, with folds that read nothing, and the right-hand sides it classified.
fn classifying<'inp, const SKIP: bool, Ctx>(
  input: &mut Input<'inp, Ctx>,
) -> PResult<'inp, (Result<String, Fail>, usize), Ctx>
where
  Ctx: ByteCx<'inp, SKIP>,
{
  forget_classified();
  let result = flat(TABLE, Operand::STRICT)
    .folding::<Ctx, _, _, _>(first, first_infix, first)
    .parse_input(input)
    .map_err(Failure::into_error);
  Ok((result, classified()))
}

/// A token a read staged is classified once, however many folds it waits behind: over N prefix
/// operators, `1` and a token no row takes, under a cache with room and under none, where it waits
/// parked. A classification after each fold would make N + 1, and a table that looks a word up by
/// its spelling reads the whole word each time, so over an N-byte word the bytes read would grow
/// with N squared.
#[test]
fn a_staged_token_is_classified_once_across_the_folds_it_waits_behind() {
  for n in [16, 64] {
    let src = format!("{}1x", "-".repeat(n));
    let cached = fatal::<true, _>(&src, |input| classifying(input));
    let parked = uncached::<true, _>(&src, |input| classifying(input));
    for (cache, (result, calls)) in [("a cache with room", cached), ("no cache", parked)] {
      assert_eq!(result, Ok(String::from("1")), "{n}, {cache}");
      assert!(
        calls <= 2,
        "{n} prefix operators, {cache}: {calls} classifications of the staged token"
      );
    }
  }
}

/// A prefix fold that looks two tokens ahead, and takes nothing: the value is its operand's.
fn peeks_two<'inp>(
  input: &mut BareCacheIr<'inp, true>,
  operand: String,
  _operator: Precedenced<Tk, u8>,
) -> PResult<'inp, String, BareCacheCtx<'inp, true>> {
  let _ = input.kinds::<2>()?;
  Ok(operand)
}

/// A prefix fold that takes the head and gives it back: its attempt rolls back, so the next read
/// lexes the head again, a token with the span of the one taken, in its place.
fn retakes<'inp>(
  input: &mut BareCacheIr<'inp, true>,
  operand: String,
  _operator: Precedenced<Tk, u8>,
) -> PResult<'inp, String, BareCacheCtx<'inp, true>> {
  let _ = input.attempt(|input| {
    input.try_expect(|_| true).ok().flatten()?;
    None::<()>
  });
  Ok(operand)
}

/// Under a cache that holds nothing, the parked head keeps its classification across folds that
/// look past it: over N prefix operators that each peek two tokens ahead, `x` in `1x;` is
/// classified once, though every peek lexes `;` again. A fold that takes the parked token and
/// gives it back leaves one with an equal span in its place, and that one is classified afresh,
/// after each of the N folds.
#[test]
fn a_parked_head_keeps_its_classification_across_lookahead_but_not_a_replacement() {
  for n in [16, 64] {
    let src = format!("{}1x;", "-".repeat(n));
    let (result, calls) = uncached::<true, _>(&src, |input| {
      forget_classified();
      let result = flat(TABLE, Operand::STRICT)
        .folding::<BareCacheCtx<'_, true>, _, _, _>(peeks_two, first_infix, first)
        .parse_input(input);
      Ok((result, classified()))
    });
    assert_eq!(result, Ok(String::from("1")), "{n}, peeking");
    assert!(
      calls <= 2,
      "{n} folds that peek past the parked token: {calls} classifications"
    );
    let (result, calls) = uncached::<true, _>(&src, |input| {
      forget_classified();
      let result = flat(TABLE, Operand::STRICT)
        .folding::<BareCacheCtx<'_, true>, _, _, _>(retakes, first_infix, first)
        .parse_input(input);
      Ok((result, classified()))
    });
    assert_eq!(result, Ok(String::from("1")), "{n}, replacing");
    assert!(
      calls > n,
      "{n} folds that replace the parked token: {calls} classifications"
    );
  }
}
