//! Today's `token_budget` tests over the next layer: the ceiling on the items that a parse reads.

use std::cell::Cell;

use tokora::next::{
  Aside, Lexer, Scan,
  input::{Budget, PartialSession},
};

use crate::support::*;

thread_local! {
  /// One for each scan of the lexers below, on this thread.
  static SCANS: Cell<usize> = const { Cell::new(0) };
}

fn scans() -> usize {
  SCANS.get()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Kind;

impl core::fmt::Display for Kind {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    f.write_str("letter")
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Letter(u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Refused;

impl TokenT<'_> for Letter {
  type Kind = Kind;
  type Error = Refused;

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

  fn kind(&self) -> Kind {
    Kind
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

/// A byte each. A blank is skipped, `?` is refused, and `~` is an item that takes nothing. The state
/// notes that the end was seen.
struct Tiles;

impl<'inp> Lexer<'inp> for Tiles {
  type Offset = usize;
  type Source = str;
  type Token = Letter;
  type State = bool;
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    src: &'inp str,
    mut at: usize,
    ended: &mut bool,
    out: &mut Aside<Letter, Refused>,
    (): &mut (),
  ) -> Scan<Kind> {
    SCANS.set(SCANS.get() + 1);
    let bytes = src.as_bytes();
    while bytes.get(at) == Some(&b' ') {
      at += 1;
    }
    match bytes.get(at) {
      None => {
        *ended = true;
        Scan::End { at }
      }
      Some(b'?') => out.error(Refused, at, at + 1),
      Some(&byte) => {
        out.token(Letter(byte));
        Scan::Token {
          kind: Kind,
          start: at,
          end: at + 1,
        }
      }
    }
  }

  fn token(_: Kind, _: &'inp str) -> Letter {
    unreachable!("each token is left aside")
  }
}

impl From<Refused> for E {
  fn from(_: Refused) -> Self {
    E
  }
}

type Cx<'a> = ParserContext<'a, Tiles, E, Silent>;

fn input(src: &str, items: usize) -> Input<'_, Cx<'_>> {
  SCANS.set(0);
  Input::<Cx<'_>>::with(src, false, Silent, Limits::DEFAULT.with_items(items))
}

/// Reads to the end or to the stop: how many tokens, and the stop.
fn drain<'a>(inp: &mut Input<'a, Cx<'a>>) -> (usize, Option<Halt>) {
  let mut tokens = 0;
  loop {
    match inp.next() {
      Ok(Some(_)) => tokens += 1,
      Ok(None) => return (tokens, None),
      Err(failure) => return (tokens, failure.halt().cloned()),
    }
  }
}

fn over(at: usize, limit: u32) -> Option<Halt> {
  Some(Halt::budget(at, limit))
}

/// A text of refused bytes is read in one call, and each of them is an item.
#[test]
fn an_error_flood_is_one_accept_and_o_n_work_when_the_budget_is_unbounded() {
  for n in [10, 40] {
    let src = "?".repeat(n) + "a";
    let mut inp = input(&src, usize::MAX);
    assert_eq!(drain(&mut inp), (1, None));
    assert_eq!((inp.spent(), scans()), (n + 1, n + 2), "the end is no item");
  }
}

#[test]
fn a_bounded_budget_charges_the_error_flood_and_stops_it() {
  let src = "?".repeat(40) + "a";
  let mut inp = input(&src, 5);
  assert_eq!(drain(&mut inp), (0, over(5, 5)));
  assert_eq!(inp.spent(), 5);
}

#[test]
fn the_ceiling_does_not_move_with_the_size_of_the_flood() {
  let at = |n: usize| {
    let src = "?".repeat(n);
    let mut inp = input(&src, 5);
    (drain(&mut inp), inp.spent(), scans())
  };
  assert_eq!(at(10), at(40));
}

#[test]
fn an_item_the_grammar_never_keeps_is_still_charged() {
  let mut inp = input("abcdef", 3);
  assert!(matches!(
    inp.skip_while(|_| true),
    Err(Failure::Halt(Halt::Budget { .. }))
  ));
  assert_eq!(inp.spent(), 3);
}

#[test]
fn a_peek_fill_is_charged_at_production_even_when_nothing_consumes_it() {
  let mut inp = input("abcd", usize::MAX);
  inp.look_ahead(|inp| {
    let mut ahead = inp.ahead();
    assert!(ahead.next().is_ok() && ahead.next().is_ok());
  });
  assert_eq!(inp.spent(), 2);
}

#[test]
fn consuming_a_cached_token_does_not_charge_it_twice() {
  let mut inp = input("abcd", 4);
  inp.look_ahead(|inp| assert_eq!(drain(inp), (4, None)));
  assert_eq!((inp.spent(), scans()), (4, 5));
  assert_eq!(drain(&mut inp), (4, None));
  assert_eq!((inp.spent(), scans()), (4, 5));
}

#[test]
fn a_peek_fill_that_the_budget_refuses_returns_a_short_window() {
  let mut inp = input("abcd", 2);
  inp.look_ahead(|inp| {
    let mut ahead = inp.ahead();
    assert!(matches!(ahead.next(), Ok(Some(_))));
    assert!(matches!(ahead.next(), Ok(Some(_))));
    assert!(matches!(
      ahead.next(),
      Err(Failure::Halt(Halt::Budget { .. }))
    ));
  });
}

#[test]
fn a_rolled_back_attempt_still_spends_the_ceiling() {
  let mut inp = input("abcd", 3);
  inp.attempt(|inp| {
    assert!(matches!(inp.next(), Ok(Some(_))));
    assert!(matches!(inp.next(), Ok(Some(_))));
    None::<()>
  });
  assert_eq!(inp.spent(), 2);
  assert_eq!(drain(&mut inp), (3, over(3, 3)));
}

#[test]
fn exhaustion_reports_itself_terminal_to_a_committed_consume() {
  let mut inp = input("abc", 2);
  assert_eq!(drain(&mut inp), (2, over(2, 2)));
  assert!(inp.next().is_err(), "and it stays so");
}

#[test]
fn a_genuine_end_of_input_is_not_reported_terminal() {
  let mut inp = input("ab", usize::MAX);
  assert_eq!(drain(&mut inp), (2, None));
  assert!(matches!(inp.next(), Ok(None)));
}

/// However often the stop is lifted, one scan past the ceiling asks whether anything is there, and no
/// other follows it.
#[test]
fn an_exhausted_budget_funds_one_probe_however_often_the_stop_is_reopened() {
  for items in [0, 2] {
    let mut inp = input("abcd", items);
    assert_eq!(drain(&mut inp).0, items);
    let paid = scans();
    assert_eq!(paid, items + 1);
    for _ in 0..3 {
      assert!(inp.lift_stop().is_some());
      assert!(matches!(
        inp.next(),
        Err(Failure::Halt(Halt::Budget { .. }))
      ));
      assert_eq!(scans(), paid);
    }
  }
}

#[test]
fn the_unlimited_sentinel_refuses_nothing_and_costs_no_extra_scan() {
  let mut inp = input("abc", usize::MAX);
  assert_eq!(drain(&mut inp), (3, None));
  assert_eq!(scans(), 4);
}

#[test]
fn a_zero_budget_over_an_empty_source_is_end_of_input_not_exhaustion() {
  let mut inp = input("", 0);
  assert_eq!(drain(&mut inp), (0, None));
}

/// The ceiling met at the last item, or in front of a tail that the lexer skips, is the end.
#[test]
fn a_budget_met_exactly_at_the_last_item_reports_a_genuine_end_of_input() {
  for (src, items) in [("abc", 3), ("abc   ", 3), ("a", 1)] {
    let mut inp = input(src, items);
    assert_eq!(drain(&mut inp), (items, None), "{src:?}");
    assert_eq!(drain(&mut inp), (0, None), "and it stays the end");
  }
}

#[test]
fn a_ceiling_of_one_ends_on_a_one_item_source_and_refuses_on_a_longer_one() {
  assert_eq!(drain(&mut input("a", 1)), (1, None));
  assert_eq!(drain(&mut input("ab", 1)), (1, over(1, 1)));
}

/// The end that is met past the ceiling leaves the state as an unlimited parse leaves it.
#[test]
fn completion_flag_lexer_commits_identical_state_under_exact_and_unlimited_budgets() {
  let run = |items| {
    let mut inp = input("a ", items);
    assert_eq!(drain(&mut inp), (1, None));
    (*inp.state(), inp.offset(), inp.spent())
  };
  assert_eq!(run(1), run(usize::MAX));
}

#[test]
fn a_session_redrive_cannot_reset_the_refusal() {
  let mut session =
    PartialSession::new(false, Budget::Unbounded).with_limits(Limits::DEFAULT.with_items(2));
  fn all<'a>(inp: &mut Input<'a, Cx<'a>>) -> PResult<'a, usize, Cx<'a>> {
    inp.skip_while(|_| true)
  }
  let first = session.parse::<Cx<'_>, _>("abc", true, Silent, all);
  assert!(matches!(first, Err(Failure::Halt(Halt::Budget { .. }))));
  SCANS.set(0);
  let again = session.parse::<Cx<'_>, _>("abc", true, Silent, all);
  assert_eq!(format!("{again:?}"), format!("{first:?}"));
  assert_eq!(scans(), 0);
}
