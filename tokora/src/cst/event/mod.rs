//! The event vocabulary of the rewindable CST channel: the flat log that a tree recorder writes,
//! and the branded marks that make retro-parenting safe under backtracking.

#[cfg(feature = "rowan_0_17")]
use core::num::NonZeroU32;

#[cfg(doc)]
use crate::emitter::CstEmitter;

/// The reserved *initial* kind of a `StartNode` appended by
/// [`cst_mark`](crate::emitter::CstEmitter::cst_mark): an inert placeholder that materializes
/// into nothing unless a later `StartAt` names it as a retro-wrap target.
///
/// It is also the kind **canonicalization writes** onto the target of a surviving
/// `Demote` event: the failing exit of an up-front bracket appends a `Demote` naming its own
/// start, and materialization applies it to the slot, so a node that was opened and then
/// abandoned *materializes* exactly as the inert slot an unspent `cst_mark` leaves (see the
/// canonicalization note in the
/// [module docs](crate::cst#canonicalization-where-the-demotion-actually-lands)). During the
/// parse the slot still carries
/// its real kind — the demotion is an appended event, not an interior write.
///
/// The value is `u16::MAX`, and the slot is **reserved across the whole shared kind space**:
/// a dialect's unified kind enum (node kinds and token images alike) must never map anything
/// to it. The recording sink asserts the reservation at emission time — unconditionally, in
/// every build — and rejects it with a typed error at materialization.
pub const TOMBSTONE: u16 = u16::MAX;

/// One entry of the flat CST event log.
///
/// This is the buffer format of the `rowan`-gated `Sink` — a crate-internal type by the
/// second-consumer rule: the *vocabulary* is normative (documented here and in the module
/// docs), the *type* is not public API until a consumer outside the sink exists. It is
/// compiled exactly where its one consumer lives (the `rowan` feature); the public half of
/// the vocabulary — [`TOMBSTONE`], [`EventMark`], the [`Marker`] typestate, and the
/// [`CstEmitter`] transport — is unconditional.
///
/// The `S` parameter is the lexer's span type; only `Token` carries one. `K` is what a token's kind
/// is held as: the dialect's own number, or the lexer's kind until the tree is made.
#[cfg(feature = "rowan_0_17")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Event<S, K = u16> {
  /// Opens a node of `kind`, closed by the matching [`FinishNode`](Event::FinishNode) —
  /// unless `kind` is [`TOMBSTONE`], in which case the slot is an inert mark (see
  /// [`cst_mark`](crate::emitter::CstEmitter::cst_mark)) that pairs with no finish.
  ///
  /// `forward_parent` is a journaled link written by
  /// [`cst_start_at`](crate::emitter::CstEmitter::cst_start_at) onto its **target**
  /// tombstone: the relative forward offset of the newest [`StartAt`](Event::StartAt)
  /// naming this slot, and the **head of that target's wrap chain** —
  /// [`StartAt::prev`](Event::StartAt) carries the rest. Materialization follows the chain
  /// instead of rebuilding a keyed index of every wrap, so the pointer is load-bearing and
  /// must stay *consistent*: the sink's undo journal restores overwritten values on
  /// rewind, and `finish` validates both directions — a set pointer must still name a live
  /// `StartAt` of this target, and every `StartAt` must be reachable from its target's
  /// chain (the dangling `forward_parent` of an abandoned branch, and the unreachable wrap
  /// that would otherwise be structurally dropped, are the two silent corruptions the
  /// journal and the reachability check exist to kill).
  StartNode {
    /// The node kind, or [`TOMBSTONE`] while the slot is an inert mark — either because
    /// [`cst_mark`](crate::emitter::CstEmitter::cst_mark) appended it that way, or because
    /// materialization's canonicalization pass applied a surviving [`Demote`](Event::Demote)
    /// to it. The two are indistinguishable by design *at materialization*; during the parse
    /// only the first exists, because the demotion rides an appended event.
    kind: u16,
    /// Relative forward offset to the newest [`StartAt`](Event::StartAt) targeting this
    /// tombstone, if any — the head of its wrap chain. Maintained under the sink's undo
    /// journal.
    forward_parent: Option<NonZeroU32>,
  },
  /// One committed token: its mapped kind and its source span. Appended exactly once per
  /// committed token, at the settle; peeks, declines, and unconsumed stoppers append
  /// nothing.
  Token {
    /// The dialect-mapped token kind (the sink-side mapper's output).
    kind: K,
    /// The token's source span; materialization slices text from the source by it.
    span: S,
  },
  /// Closes the innermost open node (stack discipline), carrying the kind of the node the
  /// emitter *intended* to close.
  ///
  /// The kind is the leaked-finish detector: materialization compares it against the frame
  /// the finish actually lands on and refuses a mismatch
  /// ([`FinishError::MismatchedFinish`]), which is the one signal that separates a legal
  /// cross-checkpoint close from a finish whose start was rolled back out from under it —
  /// two histories that leave byte-identical event buffers.
  ///
  /// [`FinishError::MismatchedFinish`]: crate::cst::FinishError::MismatchedFinish
  FinishNode {
    /// The kind of the node this finish intends to close.
    kind: u16,
  },
  /// Un-opens the node the [`StartNode`](Event::StartNode) at `target` opened — the
  /// **failing exit** of an up-front bracket
  /// ([`cst_demote`](crate::emitter::CstEmitter::cst_demote)), and the exact mirror of
  /// [`StartAt`](Event::StartAt): an appended event naming an earlier slot, never an
  /// in-place rewrite of it.
  ///
  /// Appending rather than rewriting is what gives the bracket's two exits **one** rollback
  /// law. A rewrite would survive a rollback into the window between the start and the
  /// demote — the truncation keeps the slot and keeps the rewrite — so the failing exit
  /// would silently drop a node the restore contract promised was open again. Appended, the
  /// `Demote` truncates with everything else above the mark and the open node returns,
  /// which is precisely the truncate-and-reopen semantics the success exit's `FinishNode`
  /// already has.
  ///
  /// Materialization's canonicalization pass applies every surviving `Demote` to its target
  /// (`events[target].kind = TOMBSTONE`) before the replay walk, which then skips the
  /// `Demote` itself; a `Demote` survives a truncation **iff** its target does, because
  /// `target` is strictly below the `Demote`'s own index and truncation is a suffix
  /// operation.
  Demote {
    /// The absolute buffer index of the `StartNode` this demote un-opens; always `<` this
    /// event's own index, validated at emission (identity, bounds, era and slot kind) and
    /// again at canonicalization (including the positional `target < index` half).
    target: u64,
  },
  /// Retro-opens a node of `kind` at the buffer position of the tombstone at `target` —
  /// the **append-only** form of retro-parenting. Same-target `StartAt`s open in reverse
  /// buffer order at materialization (the later wrap is the outer node, because its
  /// finish is necessarily appended later). The in-place alternative (**completing** the
  /// tombstone by rewriting its kind) is banned by law: the write would sit below a live
  /// emitter mark and survive the truncation that was supposed to erase the branch that
  /// made it.
  ///
  /// [`Demote`](Event::Demote) is the mirror image and is lawful for exactly the same
  /// reason this one is: it, too, is an appended event naming an earlier slot. See the
  /// [module docs](crate::cst#the-two-verbs).
  StartAt {
    /// The node kind of the retro-wrap.
    kind: u16,
    /// The absolute buffer index of the target tombstone; always `<` this event's own
    /// index, validated at emission (era-checked) and again at materialization.
    target: u64,
    /// The chain link: the `forward_parent` value this `StartAt` displaced on its target
    /// — i.e. the relative forward offset of the **previous newest** `StartAt` naming the
    /// same tombstone, or `None` when this is the target's first wrap.
    ///
    /// Written once, at this event's own append, from the value
    /// [`cst_start_at`](crate::emitter::CstEmitter::cst_start_at) already reads to journal
    /// (the append-only law holds: the field is never revisited). Materialization walks
    /// `tombstone.forward_parent → newest StartAt → prev → …` to recover a target's wrap
    /// list newest-first, which is the order the wraps open in — so the chain replaces the
    /// per-materialization keyed index that used to be rebuilt from scratch.
    ///
    /// Offsets are strictly decreasing along a chain (an older `StartAt` sits at a smaller
    /// index), which is what makes the walk terminating and fork-free. A wrap whose
    /// relative offset does not fit `u32` cannot be linked — the same limit the
    /// `forward_parent` acceleration has always carried — and materialization then
    /// *refuses* the stream ([`FinishError::DanglingForwardParent`]) rather than dropping
    /// the node; the buffer size that requires is far past any reachable event log.
    ///
    /// [`FinishError::DanglingForwardParent`]: crate::cst::FinishError::DanglingForwardParent
    prev: Option<NonZeroU32>,
  },
  /// A node of `kind` around `len` events from `first` on: what a recovery has passed over. They are
  /// tokens, diagnostics and marks that nobody spent, and they are over when this is told. As
  /// [`StartAt`](Event::StartAt) it is appended and names older events, so nothing moves, and it goes with
  /// the branch that it was told in, however many branches began or ended among the tokens.
  ///
  /// It ends its node itself: no [`FinishNode`](Event::FinishNode) belongs to it.
  Wrap {
    /// The node's kind.
    kind: u16,
    /// The first token of it.
    first: u64,
    /// How many events lie in it, up to its last token.
    len: u32,
  },
  /// A forwarded-diagnostic slot: a marker in the event log for one diagnostic forwarded to
  /// the wrapped emitter (on `Ok` and `Err` alike). Skipped at materialization — except that
  /// a **lexer-error** slot carries the offending source span in `error_span`, so `finish`
  /// can tell a byte a lexer legitimately refused (a covered gap, tile-able) from a byte a
  /// dropped `Emitter::token` lost (an unexplained gap, refused). Living in the event log means
  /// the span rewinds with the branch that saw it — an abandoned lexer error stops covering
  /// anything, for free.
  ///
  /// The inner emitter's rewind target is **not** kept here: it rides in the sink's
  /// mark, captured at [`checkpoint`](crate::emitter::Emitter::checkpoint) and
  /// handed back at [`rewind`](crate::emitter::Emitter::rewind), so one positional mark still
  /// governs both the event log and the diagnostic log.
  Diag {
    /// The source span of a **lexer error** that committed no token, or `None` for any
    /// other forwarded diagnostic. Only a lexer error names untokenized bytes; parser
    /// diagnostics (unexpected token, missing element, …) point at tokens that *did*
    /// settle or at zero-width absences, so they cover no gap and set `None`.
    error_span: Option<S>,
  },
}

#[cfg(feature = "rowan_0_17")]
impl<S, K> Event<S, K> {
  /// This event's contribution to the derived open-node depth (the module-level depth
  /// model): `+1` for a real [`StartNode`](Self::StartNode) or a [`StartAt`](Self::StartAt),
  /// `-1` for a [`FinishNode`](Self::FinishNode) or a [`Demote`](Self::Demote), `0` for
  /// everything else (tombstones included).
  #[inline(always)]
  pub(crate) const fn depth_delta(&self) -> i64 {
    match self {
      Self::StartNode { kind, .. } => {
        if *kind == TOMBSTONE {
          0
        } else {
          1
        }
      }
      Self::StartAt { .. } => 1,
      Self::FinishNode { .. } | Self::Demote { .. } => -1,
      Self::Token { .. } | Self::Diag { .. } | Self::Wrap { .. } => 0,
    }
  }

  /// Whether this event is a live tombstone: a [`StartNode`](Self::StartNode) still
  /// carrying the [`TOMBSTONE`] kind. The positional half of [`EventMark`] validation.
  #[inline(always)]
  pub(crate) const fn is_tombstone(&self) -> bool {
    matches!(
      self,
      Self::StartNode {
        kind: TOMBSTONE,
        ..
      }
    )
  }
}

/// A validated handle to one slot of the event buffer, in either of the two provenances that
/// mint one:
///
/// - [`cst_mark`](crate::emitter::CstEmitter::cst_mark) names the **tombstone** it appends —
///   the anchor a later [`cst_start_at`](crate::emitter::CstEmitter::cst_start_at) retro-wraps
///   from;
/// - [`cst_start`](crate::emitter::CstEmitter::cst_start) names the **open node** it appends —
///   the handle a later [`cst_demote`](crate::emitter::CstEmitter::cst_demote) un-opens it
///   with, on the failing exit of an up-front bracket, by appending a `Demote` event that names
///   the slot.
///
/// One type, because two parallel position handles over one event stream would be two
/// staleness rules and two validation walls for the same hazard. The spend verbs do not
/// cross, and neither verb needs to be told which provenance it was handed: `cst_start_at`
/// demands a live tombstone at the slot, `cst_demote` demands a live `StartNode` of the kind
/// its start was given — and refuses the reserved [`TOMBSTONE`] kind outright, before reading
/// the slot at all, since no `cst_start` can have opened a node of it. No slot satisfies both
/// verbs, and no argument can make one satisfy the other.
///
/// What the walls do **not** claim is lifecycle: the slot is *content*, and a demote is an
/// appended event rather than a rewrite of it, so a mark whose node has already been closed —
/// or already demoted — still names a live `StartNode` of its kind, and a release build's
/// `cst_demote` accepts it. Both misuses are refused downstream instead, typed and through
/// both materialization doors, with a debug-build detection at the misuse site; see
/// [`cst_demote`](crate::emitter::CstEmitter::cst_demote).
///
/// A mark is a **positional witness plus identity**: `index` names the slot, `era` names the
/// truncation history it was issued under, and `sink` names the one recording sink that
/// minted it. Index-in-bounds is *not* validity — a rewind can truncate the slot away and
/// unrelated events can regrow over the same index — and `(index, era)` is *not* identity —
/// two fresh sinks both mint `(0, 0)` — so the recording sink checks all three at every spend
/// and **panics in every build** on a stale *or foreign* mark (the savepoint posture; see the
/// [module docs](crate::cst#marks-carry-eras)).
///
/// Marks are freely `Copy` and may legitimately outlive combinator frames (a pratt driver
/// holds one across arbitrarily many operator iterations, spending it once per fold). A
/// rewind *below* a live mark is legal — the wrap intent simply dies with the branch that
/// conceived it, and any later spend of the now-stale mark is the panic above. For the
/// single-use open → completed → abandoned discipline, wrap a mark in a [`Marker`](crate::cst::Marker).
///
/// Emitters without an event channel (the diagnostics-only implementations that opt into
/// [`CstEmitter`] via the defaulted no-ops) return an **inert**
/// mark; spending an inert mark on a recording sink panics deterministically (its reserved
/// witness id names no sink).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EventMark {
  /// The buffer index of the tombstone this mark names.
  index: u64,
  /// The truncation era the mark was issued under (see `TruncationLedger`).
  era: u64,
  /// The identity of the recording sink that issued this mark, validated at every spend
  /// **in every build**: two sinks' `(index, era)` pairs coincide trivially — two fresh
  /// sinks both mint `(0, 0)` — so without the witness a foreign mark whose slot happens
  /// to hold a live tombstone would validate and wrap an unrelated history. That is the
  /// wrong-tree class the always-panic contract exists to kill, so the witness is carried
  /// unconditionally (the `SavepointId` nonce posture, not the debug-only input witness).
  sink: usize,
}

impl EventMark {
  /// The reserved witness id of an [`inert`](Self::inert) mark (no recording sink).
  /// Recording sinks mint their witnesses from `1`, so an inert mark can never pass a
  /// sink's identity check.
  pub(crate) const INERT_SINK: usize = 0;

  /// Creates a mark naming the tombstone at `index`, issued under `era` by the sink
  /// witnessed as `sink`. Crate-private: only a recording sink mints live marks.
  #[cfg(feature = "rowan_0_17")]
  #[inline(always)]
  pub(crate) const fn new(index: u64, era: u64, sink: usize) -> Self {
    Self { index, era, sink }
  }

  /// The inert mark returned by the defaulted
  /// [`cst_mark`](crate::emitter::CstEmitter::cst_mark) **and**
  /// [`cst_start`](crate::emitter::CstEmitter::cst_start) of an emitter with no event
  /// channel. Its witness is the reserved [`INERT_SINK`](Self::INERT_SINK) id (which no
  /// recording sink ever carries) and its index is `u64::MAX` (which no buffer reaches),
  /// so a recording sink that is handed one panics at the identity wall rather than
  /// wrapping or demoting anything.
  ///
  /// It is a compile-time constant of a `Copy` POD, which is what makes the up-front
  /// bracket's handback free over a diagnostics-only emitter: the value is dead on arrival
  /// and the whole bracket inlines away.
  #[inline(always)]
  pub(crate) const fn inert() -> Self {
    Self {
      index: u64::MAX,
      era: u64::MAX,
      sink: Self::INERT_SINK,
    }
  }

  /// The buffer index of the tombstone this mark names.
  #[inline(always)]
  pub const fn index(&self) -> u64 {
    self.index
  }

  /// The truncation era this mark was issued under.
  #[inline(always)]
  pub const fn era(&self) -> u64 {
    self.era
  }

  /// The issuing sink's witness id (validated at every spend, in every build).
  #[cfg(feature = "rowan_0_17")]
  #[inline(always)]
  pub(crate) const fn sink(&self) -> usize {
    self.sink
  }
}

/// The truncation history of one event buffer: the monotone era source and the ledger of
/// suffix-truncations, which together decide whether an [`EventMark`] issued in the past
/// still names the tombstone it was minted for.
///
/// # Cell classes (CELL_CENSUS discipline)
///
/// Both cells are **monotone, never rewound**:
///
/// - the **era source** is the id-source class (`next_ckp_id` / `savepoint_seq` precedent):
///   rewinding it could reissue an era and let a dead mark validate;
/// - the **ledger** is a monotone *witness of truncations*: restore appends to it (a rewind
///   IS a truncation), and it never removes from it — forgetting a truncation would false-accept
///   exactly the stale mark the record existed to kill.
///
/// Merging removes only what a new truncation subsumes: a new truncation subsumes every
/// recorded truncation at an equal or higher low-water mark (any mark the older entry would
/// invalidate, the newer one also invalidates), so those entries are merged away on push and
/// the stack is strictly increasing in both era and low-water mark. A run of rollbacks at
/// rising positions subsumes nothing, and leaves one entry each: the ledger is as long as that
/// run, not small.
#[cfg(feature = "rowan_0_17")]
#[derive(Debug, Clone)]
pub(crate) struct TruncationLedger<A: core::alloc::Allocator = std::alloc::Global> {
  /// The monotone era source: the era stamped into marks issued *now*. Bumped by every
  /// recorded truncation, never rewound.
  era: u64,
  /// The merged truncation stack: `(era_after, low)` — after the bump to `era_after`, the
  /// buffer was truncated to length `low`. Strictly increasing in `era_after` (append
  /// order) and in `low` (the merge invariant).
  entries: std::vec::Vec<(u64, u64), A>,
}

#[cfg(feature = "rowan_0_17")]
impl TruncationLedger {
  /// A fresh history: era 0, no truncations.
  #[inline(always)]
  pub(crate) fn new() -> Self {
    Self::new_in(std::alloc::Global)
  }
}

#[cfg(feature = "rowan_0_17")]
impl Default for TruncationLedger {
  #[inline]
  fn default() -> Self {
    Self::new()
  }
}

#[cfg(feature = "rowan_0_17")]
impl<A: core::alloc::Allocator> TruncationLedger<A> {
  /// [`new`](TruncationLedger::new), in this allocator.
  #[inline(always)]
  pub(crate) fn new_in(alloc: A) -> Self {
    Self {
      era: 0,
      entries: std::vec::Vec::new_in(alloc),
    }
  }

  /// The era to stamp into marks issued now.
  #[inline(always)]
  pub(crate) const fn era(&self) -> u64 {
    self.era
  }

  /// The era the next truncation takes. The era is checked in every profile: a wrap would
  /// let [`is_stale`](Self::is_stale)'s exit accept a stale mark. One ledger's era is
  /// exhausted after 2^64 - 1 truncations, and the next truncation panics before the rewind
  /// changes anything. During an unwind that panic is a second panic and aborts, as std's `Rc`
  /// does on a reference-count overflow; the horizon is unreachable in practice.
  #[inline]
  fn next_era(&self) -> u64 {
    match self.era.checked_add(1) {
      Some(era) => era,
      None => panic!("truncation ledger era exhausted: 2^64 - 1 truncations recorded"),
    }
  }

  /// Panics if the next truncation could not be recorded. A caller that mutates state before
  /// [`record_truncation`](Self::record_truncation) calls this first, so that an exhausted
  /// era leaves no half-applied rollback. The horizon is the one [`next_era`](Self::next_era)
  /// states: 2^64 - 1 truncations, and an abort if the panic lands during an unwind.
  #[inline]
  pub(crate) fn assert_headroom(&self) {
    let _ = self.next_era();
  }

  /// Makes room for the record of one more truncation, and is called where somebody may come back to.
  /// What is recorded from there until then lies above the place and is merged away first, so the
  /// truncation finds the room. `false`: there is no memory for it.
  #[inline(always)]
  pub(crate) fn make_room(&mut self) -> bool {
    self.entries.len() < self.entries.capacity() || self.grow()
  }

  #[cold]
  #[inline(never)]
  fn grow(&mut self) -> bool {
    self.entries.try_reserve(1).is_ok()
  }

  /// No era is left.
  #[cfg(test)]
  pub(crate) fn exhaust(&mut self) {
    self.era = u64::MAX;
  }

  /// Records a suffix-truncation of the buffer to length `low`: bumps the era and pushes
  /// the merged `(era, low)` entry. Entries whose low-water mark is `>= low` are subsumed
  /// (every index they invalidate for older marks, this entry invalidates too) and popped,
  /// keeping the stack strictly increasing in `low`.
  ///
  /// `false` if there is no memory for the entry, which only happens where
  /// [`make_room`](Self::make_room) has found none before. Then no mark can be told from a dead one, and
  /// the buffer gives no tree.
  pub(crate) fn record_truncation(&mut self, low: u64) -> bool {
    self.era = self.next_era();
    while matches!(self.entries.last(), Some((_, l)) if *l >= low) {
      self.entries.pop();
    }
    if self.entries.len() == self.entries.capacity() && self.entries.try_reserve(1).is_err() {
      return false;
    }
    self.entries.push((self.era, low));
    true
  }

  /// Whether a mark issued under `mark_era` for buffer index `index` has been invalidated
  /// by a later truncation: true iff some truncation younger than the mark reached the
  /// mark's index or below.
  ///
  /// A mark of the current era is answered from the era alone: no truncation is younger
  /// than it. For an older mark, the younger entries form a suffix of the stack, and its
  /// first entry has the smallest low-water mark among them.
  #[inline]
  pub(crate) fn is_stale(&self, mark_era: u64, index: u64) -> bool {
    // No entry is younger than a mark of the current era. `record_truncation` stamps each
    // entry with `self.era` after raising it, and the era never falls, so no entry's era
    // exceeds it.
    if mark_era >= self.era {
      return false;
    }
    self.stale_after(mark_era, index)
  }

  /// The search for a mark older than the current era, out of line: the exit in
  /// [`is_stale`](Self::is_stale) is what the callers inline.
  fn stale_after(&self, mark_era: u64, index: u64) -> bool {
    // Each era adds at most one entry, and merging only removes entries. If the entry
    // at this index has the next era, no earlier entry can be younger than the mark.
    if let Ok(slot) = usize::try_from(mark_era)
      && let Some((entry_era, low)) = self.entries.get(slot)
    {
      #[cfg(test)]
      comparisons::bump();
      if *entry_era == mark_era + 1 {
        return *low <= index;
      }
    }

    let split = self.entries.partition_point(|(e, _)| {
      #[cfg(test)]
      comparisons::bump();
      *e <= mark_era
    });
    match self.entries.get(split) {
      Some((_, low)) => *low <= index,
      None => false,
    }
  }
}

/// The count of entry comparisons `stale_after` makes on this thread, for the cost test.
#[cfg(all(test, feature = "rowan_0_17"))]
pub(crate) mod comparisons {
  use core::cell::Cell;

  std::thread_local! {
    static COUNT: Cell<u64> = const { Cell::new(0) };
  }

  pub(super) fn bump() {
    COUNT.with(|c| c.set(c.get() + 1));
  }

  pub(crate) fn reset() {
    COUNT.with(|c| c.set(0));
  }

  pub(crate) fn read() -> u64 {
    COUNT.with(Cell::get)
  }
}

#[cfg(all(test, feature = "rowan_0_17"))]
mod tests;
