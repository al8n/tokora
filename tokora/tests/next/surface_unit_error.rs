//! `()` as the error of a grammar that only says whether a text is one.

use crate::{
  support::*,
  surface_words::{Cx, K},
};

/// `( name, name, .. )`, and nothing of it is kept.
fn list<'inp>(inp: &mut Input<'inp, Cx<'inp>>) -> PResult<'inp, (), Cx<'inp>> {
  ident()
    .separated_by_comma()
    .delimited_by_parens()
    .collect::<Vec<_>>()
    .parse_input(inp)
    .map(drop)
}

/// `( name )`, by the delimiters alone.
fn one<'inp>(inp: &mut Input<'inp, Cx<'inp>>) -> PResult<'inp, (), Cx<'inp>> {
  let _ = parens(ident()).parse_input(inp)?;
  Ok(())
}

fn check<'inp>(
  grammar: fn(&mut Input<'inp, Cx<'inp>>) -> PResult<'inp, (), Cx<'inp>>,
  src: &'inp str,
) -> bool {
  let mut inp = Input::<Cx<'inp>>::new(src, Fatal);
  grammar(&mut inp).is_ok() && inp.peek() == Ok(None::<K>)
}

/// Each way for a list to be wrong asks for another conversion: an element that is missing, a
/// separator that is missing or stands where none may, and a pair that is not closed.
#[test]
fn a_checker_answers_yes_or_no_over_lists_and_pairs() {
  assert!(check(list, "(a, b)"));
  assert!(check(list, "()"));
  assert!(!check(list, "(a b)"));
  assert!(!check(list, "(, a)"));
  assert!(!check(list, "(a,)"));
  assert!(!check(list, "(a, b"));
  assert!(!check(list, "a"));

  assert!(check(one, "(a)"));
  assert!(!check(one, "(a"));
}

/// Today's `error_extra::unclosed_from_into_unit`: `()` takes an unclosed pair as it takes every
/// other problem.
#[test]
fn unclosed_from_into_unit() {
  let unclosed = tokora::error::Unclosed::<char, tokora::SimpleSpan>::new(
    tokora::SimpleSpan::new(5, 6),
    tokora::delimiter::DelimiterKind::Custom("probe"),
    "{".into(),
  );
  let _: () = unclosed.into();
}
