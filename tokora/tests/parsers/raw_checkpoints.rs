//! A raw checkpoint is known to its input, as a point is: `restore` refuses one that does not fit.

use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::support::*;

type Told<'a> = ParserContext<'a, TestLexer<'a>, E, Verbose<E>>;

fn input(src: &str) -> Input<'_, Told<'_>> {
  Input::<Told<'_>>::new(src, Verbose::new())
}

/// The place of one input says nothing of another one, also over the same type of source.
#[test]
fn a_checkpoint_of_another_input_is_refused() {
  for into in ["9", "5 6 7 8"] {
    let mut from = input("1 2 3 4");
    for _ in 0..3 {
      assert!(matches!(from.next(), Ok(Some(_))));
    }
    let place = from.save();
    let mut other = input(into);
    let taken = catch_unwind(AssertUnwindSafe(|| other.restore(place)));
    assert!(
      taken.is_err(),
      "{into:?} took it, and stands at {}",
      other.offset()
    );
  }
}

/// A place behind one that was gone back to is given up, with what had been told there.
#[test]
fn a_checkpoint_that_was_given_up_is_refused() {
  let mut inp = input("@ 1 2 3");
  let start = inp.save();
  assert!(matches!(inp.next(), Ok(Some(_))));
  let behind = inp.save();
  inp.restore(start);
  let taken = catch_unwind(AssertUnwindSafe(|| inp.restore(behind)));
  assert!(
    taken.is_err(),
    "the parse stands at {}, and has heard of {} errors",
    inp.offset(),
    inp.emitter().len()
  );
}

/// A guard goes back to where it was begun, so no place in front of it is gone to while it is open.
#[test]
fn a_checkpoint_from_in_front_of_an_open_guard_is_refused() {
  let mut inp = input("1 2 3");
  assert!(matches!(inp.next(), Ok(Some(_))));
  let in_front = inp.save();
  assert!(matches!(inp.next(), Ok(Some(_))));
  let mut branch = inp.begin();
  let taken = catch_unwind(AssertUnwindSafe(|| branch.restore(in_front)));
  assert!(taken.is_err(), "the guard stands at {}", branch.offset());
}
