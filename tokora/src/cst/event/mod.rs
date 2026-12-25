//! The event vocabulary of the rewindable CST channel: the flat log a
//! [`CstEmitter`] records into, and the branded marks that make
//! retro-parenting safe under backtracking.
//!
//! Its laws — the two verbs, canonicalization, the depth model and eras — are documented on
//! `cst` itself (`crate::cst`, section *The event vocabulary*), where these items are public; this
//! file is private, and the parent re-exports its items.

use crate::{Lexer, emitter::CstEmitter};

#[cfg(feature = "rowan_0_17")]
pub(crate) use crate::next::cst::event::{Event, TruncationLedger};
#[doc(inline)]
pub use crate::next::cst::{EventMark, TOMBSTONE};

/// An **open** retro-wrap intent: a single-use, typestate wrapper around an [`EventMark`]
/// enforcing the open → completed | abandoned lifecycle at compile time.
///
/// The raw mark is `Copy` and multi-spend (the pratt shape needs that); `Marker` is the
/// discipline for the common single-wrap case — the rust-analyzer `Marker` under tokora's
/// append-only encoding:
///
/// - [`complete`](Self::complete) spends the marker into a node of a decided kind
///   (append-only: a `StartAt` naming the tombstone plus its finish) and returns a
///   [`CompletedMarker`];
/// - [`abandon`](Self::abandon) consumes the marker; the tombstone stays in the buffer,
///   inert, and materializes into nothing;
/// - **`precede` exists only on [`CompletedMarker`]** — wrapping an abandoned or still-open
///   intent is unrepresentable, not merely checked.
///
/// # Two shapes, because [`complete`](Self::complete) needs the emitter itself
///
/// [`complete`](Self::complete) and [`CompletedMarker::precede`] take `&mut E` where
/// `E: CstEmitter`. **Code that owns such an emitter drives the full typestate:**
///
/// ```ignore
/// let mark = emitter.cst_mark();
/// let m = Marker::new(mark);
/// // … events recorded under the mark …
/// let alias = m.complete(&mut emitter, K_ALIAS); // Alias[…]
/// let _outer = alias.precede();                  // a further outer wrap, if wanted
/// ```
///
/// **Inside a parse, no handle hands out the emitter.** A grammar reaches the event channel
/// through the forwarding surface on [`InputRef`](crate::InputRef) /
/// [`ParseState`](crate::parse::ParseState) / [`EmitterView`](crate::EmitterView), which carries the
/// operations and not the value, so the mark comes from `inp.cst_mark()` and the retro-wrap
/// from the handle's own `cst_start_at` / `cst_finish` pair:
///
/// ```ignore
/// let m = Marker::new(inp.cst_mark());          // tombstone anchor, from the handle
/// let name = ident(inp)?;                       // tokens under the mark
/// match try_colon(inp)? {
///   Accepted(_) => {
///     inp.cst_start_at(m.mark(), K_ALIAS);      // Alias[Ident, Colon]
///     inp.cst_finish(K_ALIAS);
///   }
///   Declined => m.abandon(),                    // tombstone stays inert
/// }
/// ```
///
/// That second shape spends the mark without consuming the [`Marker`], so the single-use
/// typestate is not enforcing anything there — it is the raw pair with a `Marker` alongside it
/// for the abandon case. `complete` is not callable from a parse handle at all while
/// `InputRef::emitter` is crate-private and
/// [`EmitterView`](crate::EmitterView) implements no emitter trait, so
/// [`CompletedMarker`] and [`precede`](CompletedMarker::precede) are out of a grammar's reach
/// with it. Both blocks are `ignore`d because a runnable one needs the `rowan`-gated recording
/// sink and this module is not gated; the pair's own laws are pinned by the sink's test suite
/// and by the `compile_fail` cells below.
///
/// # Misuse is a compile error
///
/// A marker cannot be spent twice — both verbs take `self`:
///
/// ```compile_fail,E0382
/// use tokora::cst::Marker;
///
/// fn misuse(m: Marker) {
///     m.abandon();
///     m.abandon(); // ERROR: use of moved value
/// }
/// ```
///
/// Preceding requires completion — an open (or abandoned) marker has no `precede`:
///
/// ```compile_fail,E0599
/// use tokora::cst::Marker;
///
/// fn misuse(m: Marker) {
///     let _ = m.precede(); // ERROR: no method `precede` on `Marker` — complete it first
/// }
/// ```
///
/// And a completed node cannot be un-decided — [`CompletedMarker`] has no `abandon`:
///
/// ```compile_fail,E0599
/// use tokora::cst::CompletedMarker;
///
/// fn misuse(c: CompletedMarker) {
///     c.abandon(); // ERROR: no method `abandon` on `CompletedMarker`
/// }
/// ```
#[derive(Debug)]
#[must_use = "an open marker must be completed or abandoned; dropping it silently leaves an inert tombstone"]
pub struct Marker {
  mark: EventMark,
}

impl Marker {
  /// Wraps a freshly minted mark (from
  /// [`cst_mark`](crate::emitter::CstEmitter::cst_mark)) in the single-use typestate.
  #[inline(always)]
  pub const fn new(mark: EventMark) -> Self {
    Self { mark }
  }

  /// The underlying mark.
  #[inline(always)]
  pub const fn mark(&self) -> EventMark {
    self.mark
  }

  /// Completes the intent as a node of `kind`: appends the retro-wrap (`StartAt` at this
  /// marker's tombstone) and its finish, and moves to the completed state. The node spans
  /// everything recorded since the mark.
  ///
  /// Stale-mark spends panic in every build, at the emitter (see [`EventMark`]).
  ///
  /// **This takes the emitter, so a parse handle cannot call it.** Nothing public hands out
  /// `&mut Ctx::Emitter` during a parse any more; a grammar's route to the same two events is
  /// the handle's own `cst_start_at` / `cst_finish` pair (see the type's docs). This verb is for
  /// code that owns an `E: CstEmitter` outright.
  #[inline(always)]
  pub fn complete<'a, L, Lang, E>(self, emitter: &mut E, kind: u16) -> CompletedMarker
  where
    L: Lexer<'a>,
    Lang: ?Sized,
    E: CstEmitter<'a, L, Lang> + ?Sized,
  {
    emitter.cst_start_at(self.mark, kind);
    emitter.cst_finish(kind);
    CompletedMarker { mark: self.mark }
  }

  /// Abandons the intent: no node is created, the tombstone stays in the buffer inert and
  /// materializes into nothing. Consumes the marker, so a later `precede`-shaped wrap of
  /// the abandoned region is unrepresentable.
  #[inline(always)]
  pub fn abandon(self) {}
}

/// A **completed** retro-wrap: the witness that a [`Marker`] was decided into a real node,
/// and the only state from which a further outer wrap may grow.
///
/// [`precede`](Self::precede) returns a fresh open [`Marker`] at the *same* tombstone:
/// completing it appends a later same-target `StartAt`, which materializes as the **outer**
/// node (same-target wraps open in reverse buffer order — the later wrap's finish is
/// necessarily appended later). `precede` borrows rather than consumes, because multiple
/// wraps of one completed region are legal — each precede-complete pair adds one more layer.
#[derive(Debug)]
pub struct CompletedMarker {
  mark: EventMark,
}

impl CompletedMarker {
  /// The underlying mark.
  #[inline(always)]
  pub const fn mark(&self) -> EventMark {
    self.mark
  }

  /// Opens a fresh wrap intent **around** this completed node (and everything recorded
  /// since its mark): the returned [`Marker`], when completed, becomes the outer node.
  #[inline(always)]
  pub const fn precede(&self) -> Marker {
    Marker { mark: self.mark }
  }
}
