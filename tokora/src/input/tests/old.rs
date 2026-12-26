//! What the old input layer's tests ask that nothing else here does.

use super::*;
use crate::emitter::Verbose;

/// Counts the blocks that are asked for.
#[derive(Clone, Copy)]
struct Counting<'a>(&'a Cell<usize>);

unsafe impl Allocator for Counting<'_> {
  fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
    self.0.set(self.0.get() + 1);
    Global.allocate(layout)
  }

  unsafe fn deallocate(&self, block: NonNull<u8>, layout: Layout) {
    unsafe { Global.deallocate(block, layout) }
  }
}

/// A point that is settled is not kept: a driver that opens one for each step holds no more for it.
#[test]
fn settled_points_do_not_grow_what_is_kept() {
  type Counted<'a> = ParserContext<'static, Lex, Oops, Fatal, (), Counting<'a>, ()>;
  let asked = Cell::new(0);
  let asked: &'static Cell<usize> = std::boxed::Box::leak(std::boxed::Box::new(asked));
  let mut inp = Input::<Counted<'static>>::new_in("a b", Fatal, Counting(asked));
  let step = |inp: &mut Input<'static, Counted<'static>>| {
    let outer = inp.begin_point();
    let inner = inp.begin_point();
    inp.commit_point(inner);
    inp.rollback_point(outer);
  };
  step(&mut inp);
  let after_one = asked.get();
  (0..if cfg!(miri) { 100 } else { 10_000 }).for_each(|_| step(&mut inp));
  assert_eq!((inp.points(), asked.get()), (0, after_one));
}

/// No budget is no ceiling: a count that has run out of what was handed over is filled again.
#[test]
fn no_budget_is_no_ceiling() {
  let limits = Limits {
    items: usize::MAX,
    ..Limits::DEFAULT
  };
  let mut inp = Input::<Cx<'_>>::with("a b c", Mode::default(), Fatal, limits);
  inp.cool();
  inp.cold.hold = 0;
  for _ in 0..3 {
    assert!(matches!(inp.next(), Ok(Some(_))));
  }
  assert_eq!(inp.next(), Ok(None));
  inp.cool();
  inp.cold.hold = 0;
  inp.look_ahead(|inp| assert_eq!(inp.next(), Ok(None)));
}

/// Each attempt reads the text from its start, so what the last one is told is all of it.
#[test]
fn what_a_session_is_told_is_complete_across_attempts() {
  type Told<'a, 'e> = ParserContext<'a, Lex, Oops, &'e mut Verbose<Oops>, (), DefaultAlloc, ()>;
  fn all<'a, 'e>(inp: &mut Input<'a, Told<'a, 'e>>) -> PResult<'a, usize, Told<'a, 'e>> {
    inp.skip_while(|_| true)
  }
  let mut session = PartialSession::new(Mode::default(), Budget::Unbounded);
  let (mut first, mut last) = (Verbose::new(), Verbose::new());
  let out = session.parse::<Told<'_, '_>, _>("a ? b", false, &mut first, all);
  assert!(out.is_err_and(|failure| failure.halt().is_some_and(Halt::is_incomplete)));
  let out = session.parse::<Told<'_, '_>, _>("a ? b ? c", true, &mut last, all);
  assert_eq!(out, Ok(3));
  let places: Vec<_> = last.errors().map(|(span, _)| span.start()).collect();
  assert_eq!((first.len(), places), (1, vec![2, 6]));
}
