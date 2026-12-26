//! What a log holds, event by event.

use super::*;
use crate::span::SimpleSpan;

type Words = Log<SimpleSpan, u8>;

/// A log of these tokens, each one byte.
fn of(tokens: usize) -> Words {
  let mut log = Words::new_in(DefaultAlloc::default());
  log.make_room(tokens);
  for at in 0..tokens {
    log.token(0, SimpleSpan::new(at, at + 1));
  }
  log
}

/// Going back undoes the link that a wrap wrote into an older event, and no other.
#[test]
fn a_rewind_undoes_the_links_that_were_written_behind_it() {
  let mut log = of(0);
  let mark = log.mark();
  log.token(0, SimpleSpan::new(0, 1));
  log.start_at(mark, 7);
  log.finish(7);
  let link = |log: &Words| match log.events[0] {
    Event::StartNode { forward_parent, .. } => forward_parent.map(NonZeroU32::get),
    _ => unreachable!("the mark"),
  };
  assert_eq!((link(&log), log.journal()), (Some(2), 1));
  let to = log.checkpoint();
  log.start_at(mark, 8);
  log.finish(8);
  assert_eq!((link(&log), log.journal()), (Some(4), 2));
  assert!(log.rewind(to));
  assert_eq!(
    (link(&log), log.journal(), log.events.len()),
    (Some(2), 1, 4)
  );
}

/// The node around what was passed over: the tokens of the hole and nothing else, over checkpoints and
/// marks that nobody spent. Where fewer lie side by side there is none, and for no token there is none.
#[test]
fn a_wrap_takes_what_was_passed_over_or_nothing() {
  let nodes = |log: &Words| {
    let node = |event: &Event<SimpleSpan, u8>| match *event {
      Event::Wrap { kind, first, len } => Some((kind, first, len)),
      _ => None,
    };
    log.events.iter().filter_map(node).collect::<Vec<_>>()
  };
  let all = SimpleSpan::new(0, 3);
  let mut log = of(2);
  let _to = log.checkpoint();
  log.mark();
  log.token(0, SimpleSpan::new(2, 3));
  log.diag(None);
  log.mark();
  log.wrap(&all, 0, 9);
  log.wrap(&all, 4, 9);
  assert_eq!(nodes(&log), []);
  log.wrap(&all, 3, 9);
  assert_eq!(nodes(&log), [(9, 0, 4)]);
  // They lie in a node now.
  log.wrap(&all, 1, 9);
  assert_eq!(nodes(&log), [(9, 0, 4)]);

  // One without text in front of them lies in the hole, too, and was taken before.
  let mut log = of(0);
  log.token(1, SimpleSpan::new(0, 0));
  log.token(0, SimpleSpan::new(0, 1));
  log.wrap(&SimpleSpan::new(0, 1), 1, 9);
  assert_eq!(nodes(&log), [(9, 1, 1)]);
}

/// A checkpoint has the room for the note of what its way back cuts away. So that needs no memory, it is
/// always written, and nothing that was cut away comes to life again: no mark and no younger checkpoint.
#[cfg(feature = "std")]
#[test]
fn a_way_back_needs_no_memory() {
  use crate::alloc::few::Few;
  use std::panic::{AssertUnwindSafe, catch_unwind};
  let refused = |f: &mut dyn FnMut()| catch_unwind(AssertUnwindSafe(f)).is_err();
  let pieces = core::cell::Cell::new(9);
  let mut log = Log::<SimpleSpan, u8, _>::new_in(Few(&pieces));
  let older = log.checkpoint();
  let lost = log.mark();
  let mut younger = Some(log.checkpoint());
  pieces.set(0);
  assert!(log.rewind(older));
  let found = log.mark();
  assert_eq!(found.index(), lost.index());
  pieces.set(9);
  let mut again = || assert!(log.rewind(younger.take().unwrap()));
  assert!(refused(&mut again), "the older one went behind it");
  assert!(refused(&mut || log.start_at(lost, 7)));
  assert!(!log.is_full());
  log.start_at(found, 7);

  // Nor is it in the way that there was none for what the branch had to say.
  let mut log = Log::<SimpleSpan, u8, _>::new_in(Few(&pieces));
  let before = log.checkpoint();
  pieces.set(0);
  log.token(0, SimpleSpan::new(0, 1));
  assert!(log.is_full());
  assert!(log.rewind(before) && !log.is_full());

  // Where there is none for the note, the log is full from the checkpoint on.
  let mut log = Log::<SimpleSpan, u8, _>::new_in(Few(&pieces));
  let before = log.checkpoint();
  assert!(log.is_full() && log.rewind(before) && log.is_full());
}

/// Two moments with as many events are two if there was no memory in between. The younger one is over when
/// the log is whole again, and also when it is full another time.
#[cfg(feature = "std")]
#[test]
fn a_checkpoint_of_a_full_log_is_over_with_that() {
  use crate::alloc::few::Few;
  use std::panic::{AssertUnwindSafe, catch_unwind};
  for is_full_again in [false, true] {
    let pieces = core::cell::Cell::new(9);
    let mut log = Log::<SimpleSpan, u8, _>::new_in(Few(&pieces));
    let before = log.checkpoint();
    pieces.set(0);
    log.start(1);
    let full = log.checkpoint();
    assert!(log.is_full());
    pieces.set(9);
    assert!(log.rewind(before) && !log.is_full());
    if is_full_again {
      pieces.set(0);
    }
    log.token(0, SimpleSpan::new(0, 1));
    let seen = |log: &Log<_, _, _>| (log.len(), log.depth(), log.is_full());
    let now = seen(&log);
    let gone = catch_unwind(AssertUnwindSafe(|| log.rewind(full)));
    assert!(gone.is_err(), "{is_full_again}");
    assert_eq!(seen(&log), now, "{is_full_again}");
  }
}

/// The number of a cut is asked for before anything goes back.
#[cfg(feature = "std")]
#[test]
fn a_way_back_that_has_no_number_changes_nothing() {
  use crate::alloc::few::Few;
  use std::panic::{AssertUnwindSafe, catch_unwind};
  let pieces = core::cell::Cell::new(9);
  let mut log = Log::<SimpleSpan, u8, _>::new_in(Few(&pieces));
  let before = log.checkpoint();
  pieces.set(0);
  log.start(1);
  log.ledger.exhaust();
  let seen = |log: &Log<_, _, _>| (log.len(), log.depth(), log.without_diags(), log.is_full());
  let now = seen(&log);
  assert!(catch_unwind(AssertUnwindSafe(|| log.rewind(before))).is_err());
  assert_eq!(seen(&log), now);
}

/// A debug build refuses to take back a node that is over where that is said, and the tree refuses the same
/// and nothing else: every way to begin, to end and to take back nodes in six steps.
#[cfg(all(debug_assertions, feature = "std"))]
#[test]
fn a_debug_build_takes_back_what_the_tree_does() {
  use std::panic::{AssertUnwindSafe, catch_unwind};
  let (mut taken, mut refused) = (0, 0);
  for way in 0..5_usize.pow(6) {
    let mut log = Words::new_in(DefaultAlloc::default());
    let mut starts = std::vec![];
    for step in 0..6 {
      match way / 5_usize.pow(step) % 5 {
        0 => starts.push(log.start(1)),
        1 if log.depth() > 0 => log.finish(1),
        op if op >= 2 && op - 2 < starts.len() => {
          let start = starts[op - 2];
          let mut events = log.events.clone();
          events.push(Event::Demote {
            target: start.index(),
          });
          let is_open = canonicalize_demotes(&mut events).is_ok();
          let out = catch_unwind(AssertUnwindSafe(|| log.demote(start, 1)));
          assert_eq!(out.is_ok(), is_open, "{:?} and {start:?}", log.events);
          if !is_open {
            refused += 1;
            break;
          }
          taken += 1;
        }
        // There is no such node, or none to end.
        _ => break,
      }
    }
  }
  assert!(taken > 1000 && refused > 500, "{taken} and {refused}");
}

/// Random logs that find no memory now and then, against the numbers of their events. A mark is good if the
/// event at its place is the one that it was made for, and a checkpoint if the log still begins with the
/// events that it was taken behind. The way back finds no memory at all, and the log is whole behind it.
#[cfg(feature = "std")]
#[test]
fn a_log_knows_its_own_past() {
  use crate::{alloc::few::Few, cst::programs::Rng};
  use std::panic::{AssertUnwindSafe, catch_unwind};
  let (mut went, mut refused) = (0, 0);
  for seed in 1..=600_u64 {
    let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
    let pieces = core::cell::Cell::new(9);
    let mut log = Log::<SimpleSpan, u8, _>::new_in(Few(&pieces));
    // What a whole log holds, or held when it became full, and how many events there ever were.
    let (mut now, mut events) = (std::vec![], 0);
    let (mut marks, mut places) = (std::vec![], std::vec![]);
    for step in 0..50 {
      let case = std::format!("seed {seed}, step {step}");
      pieces.set(if rng.below(6) == 0 { 0 } else { 9 });
      match rng.below(9) {
        0..=2 => {
          log.token(0, SimpleSpan::new(0, 1));
          events += 1;
          if !log.is_full() {
            now.push(events);
          }
        }
        3 | 4 => {
          let mark = log.mark();
          events += 1;
          if !log.is_full() {
            now.push(events);
          }
          marks.push((mark, (!log.is_full()).then_some(events)));
        }
        5 if !marks.is_empty() => {
          let (mark, event) = marks[rng.below(marks.len() as u64) as usize];
          let is_good = event.is_some() && now.get(mark.index() as usize) == event.as_ref();
          let is_full = log.is_full();
          let found = catch_unwind(AssertUnwindSafe(|| log.is_live(&mark))).ok();
          let want = if is_full {
            Some(false)
          } else {
            is_good.then_some(true)
          };
          assert_eq!(found, want, "{case}");
        }
        6 | 7 => {
          let place = log.checkpoint();
          let full = log.full;
          places.push((place, now.clone(), full, log.depth()));
        }
        8 if !places.is_empty() => {
          let (place, before, full, depth) =
            places.swap_remove(rng.below(places.len() as u64) as usize);
          if full != 0 && full == log.full {
            // Good or not, the log is as full as it was.
            let _ = catch_unwind(AssertUnwindSafe(|| log.rewind(place)));
            assert_eq!(log.full, full, "{case}");
            continue;
          }
          let is_good = full == 0 && now.starts_with(&before);
          pieces.set(0);
          let out = catch_unwind(AssertUnwindSafe(|| log.rewind(place)));
          assert_eq!(out.ok(), is_good.then_some(true), "{case}");
          if is_good {
            now = before;
            let seen = (log.is_full(), log.len(), log.depth());
            assert_eq!(seen, (false, now.len(), depth), "{case}");
            went += 1;
          } else {
            refused += 1;
          }
        }
        _ => {}
      }
    }
  }
  assert!(went > 1000 && refused > 300, "{went} and {refused}");
}

/// A branch that found no memory leaves a whole log when it goes back over the place. One that began
/// behind it does not.
#[cfg(feature = "std")]
#[test]
fn a_full_log_is_whole_again_before_the_place() {
  use crate::alloc::few::Few;
  let pieces = core::cell::Cell::new(2);
  let mut log = Log::<SimpleSpan, u8, _>::new_in(Few(&pieces));
  log.token(0, SimpleSpan::new(0, 1));
  let before = log.checkpoint();
  while !log.is_full() {
    log.start(1);
  }
  let behind = log.checkpoint();
  log.start(2);
  assert!(log.rewind(behind) && log.is_full());
  assert!(log.rewind(before) && !log.is_full());
  assert_eq!((log.len(), log.depth()), (1, 0));
  log.token(0, SimpleSpan::new(1, 2));
  assert_eq!((log.len(), log.is_full()), (2, false));
}

/// A branch found no memory for its first event. When it goes back, to that same place, the log is whole
/// again. A mark that named the event which is not there names no later one.
#[cfg(feature = "std")]
#[test]
fn a_full_log_is_whole_again_at_the_place_itself() {
  use crate::alloc::few::Few;
  use std::panic::{AssertUnwindSafe, catch_unwind};
  let pieces = core::cell::Cell::new(9);
  let mut log = Log::<SimpleSpan, u8, _>::new_in(Few(&pieces));
  let before = log.checkpoint();
  pieces.set(0);
  let lost = log.mark();
  assert!(log.is_full());
  let full = log.checkpoint();
  pieces.set(2);
  assert!(log.rewind(full) && log.is_full(), "it was full there");
  assert!(log.rewind(before) && !log.is_full());
  assert_eq!((log.len(), log.depth()), (0, 0));
  let mark = log.mark();
  assert!(log.is_live(&mark));
  let is_live = catch_unwind(AssertUnwindSafe(|| log.is_live(&lost)));
  assert!(is_live.is_err(), "that one is dead");
}

/// A full log holds nothing of what a branch began or ended, so going back cuts nothing. The nodes that
/// were open are open again all the same.
#[cfg(feature = "std")]
#[test]
fn a_full_log_knows_what_is_open() {
  use crate::alloc::few::Few;
  let pieces = core::cell::Cell::new(1);
  let mut log = Log::<SimpleSpan, u8, _>::new_in(Few(&pieces));
  log.start(7);
  while !log.is_full() {
    log.token(0, SimpleSpan::new(0, 1));
  }
  let to = log.checkpoint();
  log.finish(7);
  assert!(log.rewind(to));
  assert_eq!(log.depth(), 1);
  let to = log.checkpoint();
  log.start(8);
  assert!(log.rewind(to));
  assert_eq!(log.depth(), 1);
  log.finish(7);
  assert_eq!(log.depth(), 0);
}

/// A wrap that finds no room writes no link, so going back has none to take back.
#[cfg(feature = "std")]
#[test]
fn a_wrap_without_room_leaves_no_link() {
  use crate::alloc::few::Few;
  for room_for in 0..8 {
    let pieces = core::cell::Cell::new(2);
    let mut log = Log::<SimpleSpan, u8, _>::new_in(Few(&pieces));
    let to = log.checkpoint();
    let mark = log.mark();
    for at in 0..room_for {
      log.token(0, SimpleSpan::new(at, at + 1));
    }
    let len = log.len();
    log.start_at(mark, 7);
    assert_eq!(
      log.unlinked,
      if log.len() > len { log.len() as u64 } else { 0 }
    );
    log.finish(7);
    assert!(log.rewind(to));
    assert_eq!((log.len(), log.depth()), (0, 0), "{room_for}");
  }
}

/// What a test of the sink reads of its log, and writes into it.
impl<S: Span, K, A: Alloc> Log<S, K, A> {
  pub(in crate::cst) fn seen(&self) -> &[Event<S, K>] {
    &self.events
  }

  pub(in crate::cst) fn append(&mut self, event: Event<S, K>) {
    self.demotes |= matches!(event, Event::Demote { .. });
    self.wraps |= matches!(event, Event::Wrap { .. });
    self.push(event);
  }

  pub(in crate::cst) fn depth(&self) -> i64 {
    self.depth.nodes
  }

  pub(in crate::cst) fn diag_tail(&self) -> u64 {
    self.without_diags() as u64
  }

  /// How many events hold what they wrote over.
  pub(in crate::cst) fn journal(&self) -> usize {
    let holds = |event: &&Event<S, K>| matches!(event, Event::StartAt { .. });
    self.events.iter().filter(holds).count()
  }

  pub(in crate::cst) fn reserved(&self) -> usize {
    self.events.capacity()
  }
}
