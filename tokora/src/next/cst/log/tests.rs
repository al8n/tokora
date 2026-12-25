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

/// A recovery wraps the tokens of its hole that lie behind the newest checkpoint.
#[test]
fn a_wrap_stops_at_the_newest_checkpoint() {
  let mut log = of(2);
  let _to = log.checkpoint();
  log.token(0, SimpleSpan::new(2, 3));
  log.diag(None);
  log.wrap(&SimpleSpan::new(0, 3), 9);
  let start = |event: &Event<SimpleSpan, u8>| matches!(event, Event::StartNode { kind: 9, .. });
  assert_eq!(log.events.iter().position(start), Some(2));
  assert!(matches!(
    log.events.last(),
    Some(Event::FinishNode { kind: 9 })
  ));
}

/// A branch that found no memory leaves a whole log when it goes back over the place. One that began
/// behind it does not.
#[cfg(feature = "std")]
#[test]
fn a_full_log_is_whole_again_before_the_place() {
  use crate::next::alloc::few::Few;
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
  // To remember what was cut away takes memory, too.
  pieces.set(1);
  assert!(log.rewind(before) && !log.is_full());
  assert_eq!((log.len(), log.depth), (1, 0));
  log.token(0, SimpleSpan::new(1, 2));
  assert_eq!((log.len(), log.is_full()), (2, false));
}

/// A full log holds nothing of what a branch began or ended, so going back cuts nothing. The nodes that
/// were open are open again all the same.
#[cfg(feature = "std")]
#[test]
fn a_full_log_knows_what_is_open() {
  use crate::next::alloc::few::Few;
  let pieces = core::cell::Cell::new(1);
  let mut log = Log::<SimpleSpan, u8, _>::new_in(Few(&pieces));
  log.start(7);
  while !log.is_full() {
    log.token(0, SimpleSpan::new(0, 1));
  }
  let to = log.checkpoint();
  log.finish(7);
  assert!(log.rewind(to));
  assert_eq!(log.depth, 1);
  let to = log.checkpoint();
  log.start(8);
  assert!(log.rewind(to));
  assert_eq!(log.depth, 1);
  log.finish(7);
  assert_eq!(log.depth, 0);
}

/// A wrap that finds no room writes no link, so going back has none to take back.
#[cfg(feature = "std")]
#[test]
fn a_wrap_without_room_leaves_no_link() {
  use crate::next::alloc::few::Few;
  for room_for in 0..8 {
    let pieces = core::cell::Cell::new(1);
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
    assert_eq!((log.len(), log.depth), (0, 0), "{room_for}");
  }
}

/// What a test of the sink reads of its log, and writes into it.
impl<S: Span, K> Log<S, K> {
  pub(in crate::next::cst) fn seen(&self) -> &[Event<S, K>] {
    &self.events
  }

  pub(in crate::next::cst) fn append(&mut self, event: Event<S, K>) {
    self.demotes |= matches!(event, Event::Demote { .. });
    self.push(event);
  }

  pub(in crate::next::cst) fn depth(&self) -> i64 {
    self.depth
  }

  pub(in crate::next::cst) fn floor(&self) -> u64 {
    self.floor
  }

  pub(in crate::next::cst) fn diag_tail(&self) -> u64 {
    self.diag_tail
  }

  /// How many events hold what they wrote over.
  pub(in crate::next::cst) fn journal(&self) -> usize {
    let holds = |event: &&Event<S, K>| matches!(event, Event::StartAt { .. });
    self.events.iter().filter(holds).count()
  }

  pub(in crate::next::cst) fn reserved(&self) -> usize {
    self.events.capacity()
  }
}
