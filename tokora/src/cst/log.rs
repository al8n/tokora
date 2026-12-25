//! What a parse says of its tree, in the order in which it is said.

use core::num::NonZeroU32;
use std::vec::Vec;

use rowan::GreenNode;

use super::{EventMark, FinishError, KindValidator, TOMBSTONE};
use crate::alloc::{Alloc, DefaultAlloc};
use crate::{
  cst::{
    event::{Event, TruncationLedger},
    finish::{canonicalize_demotes, replay},
  },
  span::Span,
};

#[cfg(test)]
mod tests;

/// The events of a parse. `S` is a span, and `K` the lexer's kind of a token.
///
/// Going back cuts the log. All that the events behind the cut wrote into older ones is undone then:
/// each holds what it wrote over.
pub(super) struct Log<S, K, A: Alloc = DefaultAlloc> {
  events: Vec<Event<S, K>, A>,
  /// Was a node ever taken back? If not, the pass that looks for them is left out. It is never set
  /// back: too much of it costs one pass.
  demotes: bool,
  /// No event from here on wrote a link into an older one.
  unlinked: u64,
  /// Nodes that are open.
  depth: i64,
  /// How long the log is without the diagnostics at its end.
  diag_tail: u64,
  /// Where the newest checkpoint was taken: no wrap reaches behind it.
  floor: u64,
  /// Which places were cut away, to know a dead mark.
  ledger: TruncationLedger<A>,
  /// How long the log was when there was no memory for something, or [`NOT_FULL`]. There is no tree
  /// then, and what is told from then on may be written or not; only `depth` is still right. Going back
  /// to a place before that makes the log whole again.
  full_at: u64,
  /// A rewind that could not be done while a panic was on its way: there is no right tree any more.
  refused: Option<(u64, u64)>,
  /// Which log this is: a mark of another one is refused.
  witness: usize,
}

const NOT_FULL: u64 = u64::MAX;

/// A moment of a [`Log`].
#[derive(Debug)]
pub(super) struct LogMark {
  len: u64,
  era: u64,
  floor: u64,
  depth: i64,
  diag_tail: u64,
}

impl<S: Span, K, A: Alloc> Log<S, K, A> {
  /// An empty log.
  pub(super) fn new_in(alloc: A) -> Self {
    Self {
      events: Vec::new_in(alloc.clone()),
      demotes: false,
      unlinked: 0,
      depth: 0,
      diag_tail: 0,
      floor: 0,
      ledger: TruncationLedger::new_in(alloc),
      full_at: NOT_FULL,
      refused: None,
      witness: next_sink_witness(),
    }
  }

  /// The source is there, of `len` bytes: room for as many events as it has at most, if there is
  /// memory for them. If not, the log grows as it is written.
  pub(super) fn make_room(&mut self, len: usize) {
    let room = event_capacity_for(len);
    if let Some(more) = room.checked_sub(self.events.len()) {
      let _ = self.events.try_reserve_exact(more);
    }
  }

  pub(super) fn len(&self) -> usize {
    self.events.len()
  }

  pub(super) const fn is_full(&self) -> bool {
    self.full_at != NOT_FULL
  }

  /// The last piece of the text that the log knows of: a token, or what the lexer refused.
  pub(super) fn last_piece(&self) -> Option<&S> {
    self.events.iter().rev().find_map(|event| match event {
      Event::Token { span, .. }
      | Event::Diag {
        error_span: Some(span),
      } => Some(span),
      _ => None,
    })
  }

  #[cold]
  #[inline(never)]
  fn has_grown(&mut self) -> bool {
    if self.events.try_reserve(1).is_err() {
      self.full_at = self.full_at.min(self.events.len() as u64);
    }
    !self.is_full()
  }

  /// `false`: there was no room, and the event is not there.
  #[inline]
  fn push(&mut self, event: Event<S, K>) -> bool {
    self.depth += event.depth_delta();
    let is_diag = matches!(event, Event::Diag { .. });
    if self.events.len() == self.events.capacity() && !self.has_grown() {
      return false;
    }
    self.events.push(event);
    if !is_diag {
      self.diag_tail = self.events.len() as u64;
    }
    true
  }

  #[inline]
  fn place(&self, index: u64) -> EventMark {
    EventMark::new(index, self.ledger.era(), self.witness)
  }

  // ── what is told ──

  /// A token was taken.
  #[inline]
  pub(super) fn token(&mut self, kind: K, span: S) {
    self.push(Event::Token { kind, span });
  }

  /// Something was told. `refused` is the text that the lexer refused: no token has to cover it.
  #[inline]
  pub(super) fn diag(&mut self, refused: Option<S>) {
    self.push(Event::Diag {
      error_span: refused,
    });
  }

  pub(super) fn start(&mut self, kind: u16) -> EventMark {
    let index = self.events.len() as u64;
    self.push(Event::StartNode {
      kind,
      forward_parent: None,
    });
    // In a log that is full, it names a place that is not there.
    self.place(index)
  }

  pub(super) fn finish(&mut self, kind: u16) {
    debug_assert!(
      self.depth > 0,
      "cst_finish with no open node anywhere in the buffer (global underflow): the matching start \
       was rolled back (or never emitted), and no enclosing node is open to close instead"
    );
    self.push(Event::FinishNode { kind });
  }

  pub(super) fn mark(&mut self) -> EventMark {
    self.start(TOMBSTONE)
  }

  /// The node that began at `mark` was none.
  pub(super) fn demote(&mut self, mark: EventMark, kind: u16) {
    self.check_owner(&mark);
    if self.is_full() {
      self.depth -= 1;
      return;
    }
    assert!(
      kind != TOMBSTONE,
      "cst_demote with the reserved TOMBSTONE kind: no node has it. What cst_mark gives is spent by \
       cst_start_at"
    );
    let index = mark.index();
    let slot = if self.ledger.is_stale(mark.era(), index) {
      None
    } else {
      self.events.get(index as usize)
    };
    assert!(
      matches!(slot, Some(Event::StartNode { kind: found, .. }) if *found == kind),
      "cst_demote on a mark that does not name a live open node of kind {kind}: its start was \
       rolled back, or it came from cst_mark"
    );
    #[cfg(debug_assertions)]
    self.check_open(index);
    self.demotes = true;
    self.push(Event::Demote { target: index });
  }

  /// A node of `kind` began at `mark`. The newest one around a mark is its outermost: the events
  /// link them from there inwards.
  pub(super) fn start_at(&mut self, mark: EventMark, kind: u16) {
    if !self.is_live(&mark) {
      self.depth += 1;
      return;
    }
    let target = mark.index();
    let at = self.events.len() as u64;
    let relative = Self::link(at, target);
    let before = match self.events.get(target as usize) {
      Some(Event::StartNode { forward_parent, .. }) if relative.is_some() => *forward_parent,
      _ => None,
    };
    let is_there = self.push(Event::StartAt {
      kind,
      target,
      prev: before,
    });
    if is_there
      && relative.is_some()
      && let Some(Event::StartNode { forward_parent, .. }) = self.events.get_mut(target as usize)
    {
      *forward_parent = relative;
      self.unlinked = at + 1;
    }
  }

  /// How far the event at `at` lies behind the start at `target`, if the start can say so.
  #[inline]
  fn link(at: u64, target: u64) -> Option<NonZeroU32> {
    u32::try_from(at - target).ok().and_then(NonZeroU32::new)
  }

  /// Takes back the links that the events from `len` on wrote into older ones, the newest first.
  #[inline]
  fn unlink(&mut self, len: u64) {
    for at in (len..self.unlinked).rev() {
      let Event::StartAt { target, prev, .. } = self.events[at as usize] else {
        continue;
      };
      if target < len
        && Self::link(at, target).is_some()
        && let Some(Event::StartNode { forward_parent, .. }) = self.events.get_mut(target as usize)
      {
        *forward_parent = prev;
      }
    }
    self.unlinked = self.unlinked.min(len);
  }

  /// Puts a node of `kind` around the tokens at the end that lie in `span`: a recovery passed over
  /// them. It does not reach behind the newest checkpoint, or into a node.
  pub(super) fn wrap(&mut self, span: &S, kind: u16) {
    let end = self.diag_tail as usize;
    let mut first = None;
    for at in (self.floor as usize..end).rev() {
      match &self.events[at] {
        Event::Diag { .. } => {}
        Event::Token { span: token, .. }
          if token.start_ref() >= span.start_ref() && token.end_ref() <= span.end_ref() =>
        {
          first = Some(at);
        }
        _ => break,
      }
    }
    let Some(at) = first else {
      return;
    };
    // All behind it moves by one. There are only tokens and diagnostics, so no link names one of
    // them; a mark that does is dead.
    if !self.ledger.record_truncation(at as u64) {
      self.full_at = self.full_at.min(at as u64 + 1);
    }
    let has_room = self.events.len() < self.events.capacity() || self.has_grown();
    if self.is_full() || !has_room {
      return;
    }
    let start = Event::StartNode {
      kind,
      forward_parent: None,
    };
    self.depth += start.depth_delta();
    self.diag_tail += 1;
    self.events.insert(at, start);
    self.push(Event::FinishNode { kind });
  }

  // ── going back ──

  #[inline]
  pub(super) fn checkpoint(&mut self) -> LogMark {
    let len = self.events.len() as u64;
    let mark = LogMark {
      len,
      era: self.ledger.era(),
      floor: self.floor,
      depth: self.depth,
      diag_tail: self.diag_tail,
    };
    self.floor = len;
    mark
  }

  /// Goes back to `mark`. `false`: an older rewind has cut it away, and a panic is on its way.
  ///
  /// # Panics
  ///
  /// If the mark is dead. Only a raw `restore` of a younger
  /// checkpoint after an older one can do that.
  pub(super) fn rewind(&mut self, mark: LogMark) -> bool {
    let len = self.events.len() as u64;
    if mark.len > 0 && self.ledger.is_stale(mark.era, mark.len - 1) {
      self.refuse(mark.len, len);
      return false;
    }
    self.floor = self.floor.min(mark.floor);
    if mark.len < len {
      self.ledger.assert_headroom();
      self.unlink(mark.len);
      self.events.truncate(mark.len as usize);
      (self.depth, self.diag_tail) = (mark.depth, mark.diag_tail);
      if mark.len < self.full_at {
        // All that was not written lay behind it.
        self.full_at = NOT_FULL;
      }
      if !self.ledger.record_truncation(mark.len) {
        self.full_at = self.full_at.min(mark.len);
      }
    } else if self.is_full() {
      // Nothing was written, and nodes may have begun or ended.
      (self.depth, self.diag_tail) = (mark.depth, mark.diag_tail);
    }
    true
  }

  #[cold]
  #[inline(never)]
  fn refuse(&mut self, mark: u64, len: u64) {
    assert!(
      std::thread::panicking(),
      "Sink rewind to a dead mark: an older rewind already cut the event log below length {mark}, \
       and the {len}-event log no longer holds the prefix this mark was taken over"
    );
    self.refused.get_or_insert((mark, len));
  }

  // ── marks ──

  fn check_owner(&self, mark: &EventMark) {
    assert!(
      mark.sink() == self.witness,
      "EventMark was minted by a different sink, or by an emitter that builds no tree: a mark is \
       spent where it was made"
    );
  }

  /// Does the mark name a place where a node may begin? Not in a log that is full.
  ///
  /// # Panics
  ///
  /// If it does not, and the log has everything.
  fn is_live(&self, mark: &EventMark) -> bool {
    self.check_owner(mark);
    let index = mark.index();
    let slot = self.events.get(index as usize);
    let is_current = !self.ledger.is_stale(mark.era(), index);
    if is_current && slot.is_some_and(Event::is_tombstone) {
      return true;
    }
    if self.is_full() {
      return false;
    }
    let why = match slot {
      _ if !is_current => {
        "a rewind truncated it away, so the wrap intent died with the branch that conceived it"
      }
      Some(Event::StartNode { .. }) => {
        "the slot holds a real-kind StartNode, so the mark came from `cst_start` and not from \
         `cst_mark`. Such a node is closed by `cst_finish` or taken back by `cst_demote`"
      }
      _ => "the slot holds no node start at all",
    };
    panic!("stale EventMark: this mark no longer names a live tombstone — {why}");
  }

  /// Is the node that began at `index` still open? It is a mistake of the grammar if not, which the
  /// tree would refuse too.
  #[cfg(debug_assertions)]
  fn check_open(&self, index: u64) {
    let mut depth = 0;
    for event in &self.events[index as usize + 1..] {
      depth += event.depth_delta();
      if depth >= 0 {
        continue;
      }
      let why = match event {
        Event::Demote { target } if *target == index => {
          "a prior cst_demote already named THIS slot — a DOUBLE demote, and a node ends once"
        }
        Event::Demote { .. } => {
          "a cst_demote of an ENCLOSING start was emitted while this node was still open: two raw \
           nodes whose closings INTERLEAVE instead of nesting. The inner one is demoted first"
        }
        _ => {
          "a surviving cst_finish closed this node: it already took its SUCCESS exit, and a node \
           ends once"
        }
      };
      panic!("cst_demote below a closing event this mark's node did not open: {why}");
    }
  }

  // ── the tree ──

  /// The tree over `source`, under a root of the kind `root`, and no deeper than `most`.
  #[allow(clippy::too_many_arguments)]
  pub(super) fn tree(
    mut self,
    source: &str,
    root: u16,
    gap: u16,
    validator: KindValidator,
    kind_of: impl Fn(&K, &str) -> Result<u16, u16>,
    close: bool,
    most: usize,
  ) -> Result<GreenNode, FinishError>
  where
    S::Offset: TryInto<u32>,
  {
    if self.is_full() {
      return Err(FinishError::OutOfMemory);
    }
    if let Some((mark, len)) = self.refused {
      return Err(FinishError::UnpairedSettle { mark, len });
    }
    if self.demotes {
      canonicalize_demotes(&mut self.events)?;
    }
    replay(
      &self.events,
      kind_of,
      root,
      gap,
      validator,
      source,
      close,
      most,
    )
  }
}

/// The ceiling on the event-log capacity `Sink::new` reserves up front: **65 536 events**,
/// which is 2 MiB at the log's 32-byte element.
///
/// A cap is what makes sizing from the source length safe rather than merely usual. One event
/// per byte is the *measured* ratio for a lossless grammar (0.80–1.11 across this crate's
/// corpora, because a trivia-surfacing lexer — the only kind that can construct a sink — has
/// to cover every byte with a token), but it is a typical figure and not a law: a grammar
/// whose tokens are long, one string literal per kilobyte, would reserve gigabytes for a large
/// source without one.
///
/// Above the cap the reservation stops and the `Vec` resumes doubling from there, which costs
/// at most the handful of reallocations that remain — the many small ones, the expensive part,
/// are already gone. The over-reservation an atypical grammar still pays is address space, not
/// memory traffic: `Vec::with_capacity` does not write the pages it asks for, so a log that
/// never reaches the capacity never touches them.
const EVENT_CAPACITY_CAP: usize = 1 << 16;

/// The event-log capacity to reserve for a source of `len` bytes: **the capacity the `Vec`'s
/// own doubling would have arrived at**, taken in one step.
///
/// Rounding up to a power of two is not slack for its own sake — it is the whole of why the
/// reservation is free. A growing `Vec` doubles, so its *final* allocation is already a power
/// of two ≥ the event count; asking for that up front buys the identical block and skips every
/// intermediate copy. Reserving the raw length instead is the trap this exists to avoid:
/// measured at 1.11 events per byte, a 57.7 KB document would reserve 1.8 MiB, overrun it, and
/// then pay a 3.7 MiB reallocation on top — **slower than reserving nothing at all**, which is
/// how this function came to be written this way.
///
/// Zero stays zero: an empty source allocates no log, exactly as `Vec::new` did.
#[inline]
pub(crate) const fn event_capacity_for(len: usize) -> usize {
  if len == 0 {
    return 0;
  }
  let capped = if len > EVENT_CAPACITY_CAP {
    EVENT_CAPACITY_CAP
  } else {
    len
  };
  capped.next_power_of_two()
}

/// Mints a process-unique sink witness id (1-based; 0 is the inert mark's reserved id).
///
/// Unconditional on purpose: the witness is the **every-build** half of mark validation —
/// two sinks' `(index, era)` pairs coincide trivially (two fresh sinks both mint `(0, 0)`),
/// so a build without the identity check would let a foreign mark wrap an unrelated
/// history. A monotone counter rather than an address: sinks move, and a dead sink's
/// address can be reused, but a counter id is never reissued for the process's life —
/// **never** reissued: exhaustion aborts (see [`bump_witness`]), it does not wrap.
/// (`rowan` implies `std`, and the atomic is as available as the `Arc`s rowan itself uses.)
pub(crate) fn next_sink_witness() -> usize {
  use core::sync::atomic::AtomicUsize;
  static NEXT: AtomicUsize = AtomicUsize::new(1);
  bump_witness(&NEXT)
}

/// Allocates the next id from `next` **without ever wrapping**: a compare-exchange loop that
/// panics rather than roll `usize::MAX` over to `0`. A wrap would be doubly wrong — `0` is the
/// inert-mark id (a foreign inert mark would then validate), and every id after it reissues a
/// live one (a stale mark from an earlier sink would validate on a later one). So the counter
/// is never reissued in *any* build: the horizon is `usize::MAX` (2^64 on 64-bit targets,
/// where all mainstream `rowan`/`std` builds run) and its exhaustion is a loud abort, not a
/// silent reuse — the wrong-tree class the witness exists to kill.
fn bump_witness(next: &core::sync::atomic::AtomicUsize) -> usize {
  use core::sync::atomic::Ordering;
  let mut current = next.load(Ordering::Relaxed);
  loop {
    let bumped = current.checked_add(1).expect(
      "Sink witness counter exhausted: usize::MAX sinks were minted in one process. The \
       witness is never reissued (a wrap to 0 is the inert-mark id and would let a foreign \
       mark validate), so exhaustion aborts instead of rolling over.",
    );
    match next.compare_exchange_weak(current, bumped, Ordering::Relaxed, Ordering::Relaxed) {
      Ok(_) => return current,
      Err(actual) => current = actual,
    }
  }
}
