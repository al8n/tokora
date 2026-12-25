//! Today's unit tests of `combinator/{fail, any, labelled}` that the next layer did not have. That
//! today's `Fail` and `FailWith` can be cloned and copied cannot be asked: they are neither here.

use std::panic::{AssertUnwindSafe, catch_unwind};

use tokora::next::combinator::{Fail, FailWith};

use crate::support::*;

type Kept<'inp> = ParserContext<'inp, TestLexer<'inp>, E, Verbose<E>>;

fn make() -> E {
  E
}

type MakeAt = for<'a, 'inp> fn(tokora::next::ParseState<'a, 'inp, Cx<'inp, E>>) -> E;

fn make_at<'inp>(_: tokora::next::ParseState<'_, 'inp, Cx<'inp, E>>) -> E {
  E
}

#[test]
fn fail_new_debug_clone() {
  let f: Fail<fn() -> E, (), Cx<'_, E>> = fail(make);
  assert!(!format!("{f:?}").is_empty());
}

#[test]
fn fail_with_new_debug_clone() {
  let f: FailWith<MakeAt, (), Cx<'_, E>> = fail_with(make_at);
  assert!(!format!("{f:?}").is_empty());
}

/// The language is the context's, with no turbofish for it.
#[test]
fn fail_free_fn_lang_inferred() {
  let _: Fail<_, (), Cx<'_, E>> = fail(|| E);
}

#[test]
fn fail_free_fn_lang_named() {
  struct Brand;
  let _: Fail<_, (), FatalContext<'_, TestLexer<'_>, E, Brand>> = fail(|| E);
}

#[test]
fn any_sliced_slices_each_current_token() {
  let mut inp = Input::<Cx<'_, E>>::new("12 34", Fatal);
  let mut texts = Vec::new();
  for _ in 0..2 {
    let token = any().sliced().parse_input(&mut inp).expect("a token");
    texts.push(*token.slice_ref());
  }
  assert_eq!(texts, ["12", "34"]);
}

fn boom<'inp>(_: &mut Input<'inp, Kept<'inp>>) -> PResult<'inp, (), Kept<'inp>> {
  panic!("boom");
}

fn mark<'inp>(inp: &mut Input<'inp, Kept<'inp>>) {
  inp.emit(SimpleSpan::new(0, 1), E).expect("it goes on");
}

/// The names that were open when each diagnostic was told.
fn names<'a>(inp: &Input<'a, Kept<'a>>) -> Vec<Vec<&'static str>> {
  inp
    .emitter()
    .diagnostics()
    .map(|told| told.labels().to_vec())
    .collect()
}

#[test]
fn labelled_pops_its_label_when_the_inner_parser_panics() {
  let mut inp = Input::<Kept<'_>>::new("12 34", Verbose::new());
  let caught = catch_unwind(AssertUnwindSafe(|| {
    let _ = labelled("audit-ctx", boom).parse_input(&mut inp);
  }));
  assert!(caught.is_err());
  mark(&mut inp);
  assert_eq!(names(&inp), [Vec::<&str>::new()], "no name is left open");
}

#[test]
fn nested_labels_unwind_pops_exactly_the_unwound_scopes() {
  fn catches<'inp>(inp: &mut Input<'inp, Kept<'inp>>) -> PResult<'inp, (), Kept<'inp>> {
    let caught = catch_unwind(AssertUnwindSafe(|| {
      let _ = labelled("inner", boom).parse_input(inp);
    }));
    assert!(
      caught.is_err(),
      "the inner panic was caught inside of `outer`"
    );
    mark(inp);
    Ok(())
  }
  let mut inp = Input::<Kept<'_>>::new("12 34", Verbose::new());
  labelled("outer", catches)
    .parse_input(&mut inp)
    .expect("outer completes");
  assert_eq!(names(&inp), [vec!["outer"]], "`inner` alone is gone");
}
