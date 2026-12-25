//! What today's source censuses of the repetition drivers held, asked of what a parse does.

use crate::support::*;

type Counted<'inp> = ParserContext<'inp, TestLexer<'inp>, E, Verbose<E>>;

fn number<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, ParseAttempt<()>, Ctx> {
  Ok(
    match inp.try_expect(|t| matches!(t.data(), Token::Num(_)))? {
      Some(_) => ParseAttempt::Accept(()),
      None => ParseAttempt::Decline,
    },
  )
}

/// Looks past the blanks, and takes nothing.
fn looks_only<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, ParseAttempt<()>, Ctx> {
  inp.peek()?;
  Ok(ParseAttempt::Accept(()))
}

fn sure_look<'inp, Ctx: TestCx<'inp, E>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, (), Ctx> {
  inp.peek()?;
  Ok(())
}

fn go_on<'inp, Ctx: AnyCx<'inp>>(_: &mut Ahead<'_, 'inp, Ctx>) -> PResult<'inp, Action, Ctx> {
  Ok(Action::Continue)
}

/// The guard reads what was taken, not where the next token is: behind blanks, an element that only
/// looks ends its list at once.
#[test]
fn an_element_that_only_looks_behind_blanks_ends_its_list() {
  let new = || Input::<Cx<'_, E>>::new("  1", Fatal);

  let mut inp = new();
  let list = looks_only
    .repeated()
    .collect::<Vec<_>>()
    .parse_input(&mut inp);
  assert_eq!(
    (list.ok().map(|list| list.len()), inp.offset()),
    (Some(1), 0)
  );

  let mut inp = new();
  let list = sure_look
    .repeated_while(go_on)
    .collect::<Vec<_>>()
    .parse_input(&mut inp);
  assert_eq!(
    (list.ok().map(|list| list.len()), inp.offset()),
    (Some(1), 0)
  );

  let mut inp = new();
  let list = looks_only
    .separated_by_comma()
    .collect::<Vec<_>>()
    .parse_input(&mut inp);
  assert_eq!(
    (list.ok().map(|list| list.len()), inp.offset()),
    (Some(1), 0)
  );
}

/// Stops the list when its look fails, which is what a careless decision does with a stop.
fn swallows<'inp, Ctx: AnyCx<'inp>>(
  ahead: &mut Ahead<'_, 'inp, Ctx>,
) -> PResult<'inp, Action, Ctx> {
  Ok(match ahead.next() {
    Ok(Some(_)) => Action::Continue,
    Ok(None) | Err(_) => Action::Stop,
  })
}

/// A stop that a decision meets in its look, and hides, ends the parse all the same: the list is not
/// taken for complete. (The rule of 2026-12-25: a stop met by a look is the parse's.)
#[test]
fn a_decision_that_hides_a_stop_does_not_end_a_list_cleanly() {
  fn parse<'inp, P>(mut list: P, src: &'inp str, items: usize) -> bool
  where
    P: ParseInput<'inp, Counted<'inp>>,
  {
    let limits = Limits {
      items,
      ..Limits::DEFAULT
    };
    let mut inp = Input::<Counted<'inp>>::with(src, Default::default(), Verbose::new(), limits);
    matches!(
      list.parse_input(&mut inp),
      Err(Failure::Halt(Halt::Budget { .. }))
    )
  }

  for items in 1..3 {
    assert!(parse(
      number.repeated_while(swallows).collect::<Vec<_>>(),
      "1 2 3",
      items
    ));
    assert!(parse(
      number
        .separated_by_comma_while(swallows)
        .collect::<Vec<_>>(),
      "1,2,3",
      items
    ));
  }
}

/// Every rule composes with every other, and the bounds can be read from what was built.
#[test]
fn every_pair_of_rules_composes() {
  macro_rules! bounds {
    ($built:expr) => {{
      let built = $built;
      (built.minimum(), built.maximum())
    }};
  }
  let list = || number::<Cx<'_, E>>.separated_by_comma();
  assert_eq!(bounds!(list().allow_leading()), (0, None));
  assert_eq!(bounds!(list().allow_leading().allow_trailing()), (0, None));
  assert_eq!(
    bounds!(list().allow_leading().require_trailing()),
    (0, None)
  );
  assert_eq!(bounds!(list().allow_leading().at_most(5)), (0, Some(5)));
  assert_eq!(bounds!(list().allow_leading().at_least(2)), (2, None));
  assert_eq!(
    bounds!(list().allow_leading().bounded(1, 10)),
    (1, Some(10))
  );
  assert_eq!(bounds!(list().allow_trailing().allow_leading()), (0, None));
  assert_eq!(
    bounds!(list().allow_trailing().require_leading()),
    (0, None)
  );
  assert_eq!(bounds!(list().allow_trailing().at_most(5)), (0, Some(5)));
  assert_eq!(bounds!(list().allow_trailing().at_least(2)), (2, None));
  assert_eq!(
    bounds!(list().allow_trailing().bounded(1, 10)),
    (1, Some(10))
  );
  assert_eq!(
    bounds!(list().require_leading().require_trailing()),
    (0, None)
  );
  assert_eq!(
    bounds!(list().require_leading().allow_trailing()),
    (0, None)
  );
  assert_eq!(bounds!(list().require_leading().at_most(5)), (0, Some(5)));
  assert_eq!(bounds!(list().require_leading().at_least(2)), (2, None));
  assert_eq!(
    bounds!(list().require_leading().bounded(1, 10)),
    (1, Some(10))
  );
  assert_eq!(
    bounds!(list().require_trailing().require_leading()),
    (0, None)
  );
  assert_eq!(
    bounds!(list().require_trailing().allow_leading()),
    (0, None)
  );
  assert_eq!(bounds!(list().require_trailing().at_most(5)), (0, Some(5)));
  assert_eq!(bounds!(list().require_trailing().at_least(2)), (2, None));
  assert_eq!(
    bounds!(list().require_trailing().bounded(1, 10)),
    (1, Some(10))
  );
}

// ── the closing mark stands before the item that the budget refuses ──────────

/// A number, and a look at what is behind it.
fn number_then_look<'inp>(
  inp: &mut Input<'inp, Counted<'inp>>,
) -> PResult<'inp, ParseAttempt<i64>, Counted<'inp>> {
  let Some(token) = inp.try_expect(|t| matches!(t.data(), Token::Num(_)))? else {
    return Ok(ParseAttempt::Decline);
  };
  inp.kinds::<2>()?;
  Ok(match token.into_data() {
    Token::Num(n) => ParseAttempt::Accept(n),
    _ => ParseAttempt::Decline,
  })
}

/// A look that meets the budget stops the parse, though the closing mark was scanned before it: the
/// list does not close. (The rule of 2026-12-25: a stop met by a look is the parse's. Today's list
/// closed with the mark that the memory held.)
#[test]
fn a_look_that_meets_the_budget_behind_the_closing_mark_stops_the_list() {
  let limits = Limits {
    items: 4,
    ..Limits::DEFAULT
  };
  let mut inp = Input::<Counted<'_>>::with("(1 2) 9", Default::default(), Verbose::new(), limits);
  let out = number_then_look
    .repeated()
    .delimited_by_parens()
    .collect::<Vec<_>>()
    .parse_input(&mut inp);
  assert!(matches!(out, Err(Failure::Halt(Halt::Budget { .. }))));
}

/// A stop that is met in a branch which is given up is the parse's all the same: going back takes no
/// stop back. (The rule of 2026-12-25: `rollback` keeps a stop.)
#[test]
fn a_stop_met_in_a_branch_that_is_rolled_back_is_kept() {
  let limits = Limits {
    items: 1,
    ..Limits::DEFAULT
  };
  let mut inp = Input::<Counted<'_>>::with("1 2", Default::default(), Verbose::new(), limits);
  let mut branch = inp.begin();
  assert!(branch.next().is_ok());
  assert!(matches!(
    branch.next(),
    Err(Failure::Halt(Halt::Budget { .. }))
  ));
  branch.rollback();
  assert!(matches!(
    inp.next(),
    Err(Failure::Halt(Halt::Budget { .. }))
  ));
}
