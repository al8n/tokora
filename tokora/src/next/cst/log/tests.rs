//! What a log holds, event by event.

use super::*;
use crate::span::SimpleSpan;

type Words = Log<SimpleSpan, u8>;

/// A log of these tokens, each one byte.
fn of(tokens: usize) -> Words {
  let mut log = Words::new(tokens);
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
  assert_eq!((link(&log), log.undo.len()), (Some(2), 1));
  let to = log.checkpoint();
  log.start_at(mark, 8);
  log.finish(8);
  assert_eq!((link(&log), log.undo.len()), (Some(4), 2));
  assert!(log.rewind(to));
  assert_eq!(
    (link(&log), log.undo.len(), log.events.len()),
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

mod moved;
