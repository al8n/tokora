//! How far a lexer looked to decide an item.

#[cfg(doc)]
use crate::{Token, state::Probe, state::State};

/// How far a lexer probed the input while deciding the item its [`span`](crate::lexer::Lexer::span) describes —
/// the answer [`Lexer::read_frontier`](crate::lexer::Lexer::read_frontier) gives, and what the partial-input holdback withholds on.
///
/// # The convention is probe-INCLUSIVE
///
/// > The frontier is the **maximum offset at which the lexer probed the input while deciding the
/// > item, inclusive**, where a probe answered by *end of input* counts at the offset probed.
///
/// The driver's predicate is **withhold iff `frontier >= buffer len`**, because probing at or past
/// the buffer end is precisely "end of input was observable while deciding this item".
///
/// The exclusive reading — "up to, and not including" — is the **unsafe** one, and the difference
/// is not academic. It does not count an end-of-input answer as a consult at all, so a lexer that
/// honestly observed *"there is no byte at offset k"* could report a frontier below the buffer end
/// and have its item committed. That commitment is exactly the chunked-equivalence break the
/// holdback exists to prevent: append one byte and the same prefix lexes differently.
///
/// # The variants
///
/// | input | emitted | probed to | non-final buffer of that length |
/// |---|---|---|---|
/// | `5m5` | `Number("5")`, span `[0,1)` | 3 (end of input) | `3 >= 3`, **withheld** |
/// | `5mX` | `Number("5")`, span `[0,1)` | 2 (a real byte killed the trial) | `2 < 3`, yielded |
///
/// [`SpanEnd`](Self::SpanEnd) is the common answer and it is not a weaker
/// [`ReadTo`](Self::ReadTo): it means *no probe beyond the item's own span end*, so the
/// **terminator probe at `span.end` is allowed**. That is the one-boundary-byte lookahead a
/// maximal-munch lexer performs, and it is safe for the reason it has always been safe — the
/// boundary byte is present exactly when the item is yielded. A `SpanEnd` claimant therefore
/// keeps the pre-0.10.0 holdback behaviour bit for bit.
///
/// [`Unbounded`](Self::Unbounded) is the conservative degenerate answer, for an adapter over an
/// engine that does not expose its probe frontier at all. It is sound and it is never precise:
/// under a non-final partial input it withholds **every** item, so the caller buffers until the
/// stream is sealed. See [`Lexer::read_frontier`](crate::lexer::Lexer::read_frontier) for the cost that carries.
///
/// # Wrapping a lexer
///
/// This enum is `#[non_exhaustive]`. A wrapper lexer that transforms an inner lexer's frontier
/// must map any variant it does not know to [`Unbounded`](Self::Unbounded) — the conservative
/// answer — and must never panic on one. A future variant can only ever describe a frontier
/// `Unbounded` already covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ReadFrontier<O> {
  /// No probe beyond the item's own span end. The terminator probe *at* `span.end` is included
  /// in this claim, not excluded from it.
  SpanEnd,
  /// Deciding this item probed the input at most as far as this offset, **inclusive**. A probe
  /// answered by end of input counts at the offset probed, so a decision that observed "no byte
  /// at `k`" reports at least `k`.
  ///
  /// Computing it from a lookahead count needs the half-open span kept in view: `span.end` is
  /// the first offset the item does **not** cover, so successfully reading `n` bytes from there
  /// reaches `span.end + n - 1`. `span.end + n` is right only when the scan also reached for the
  /// byte at that offset and found none.
  ReadTo(O),
  /// The lexer cannot bound what it probed. Treated as end of input, so the item is always
  /// withheld under a non-final partial input.
  Unbounded,
}

/// The read-frontier **class** a token vocabulary claims, for an adapter that cannot compute an
/// exact frontier of its own.
///
/// The bundled logos adapter is the case this exists for: `logos` exposes `span`, `slice` and
/// `remainder`, but not its DFA's probe frontier, so `LogosLexer` cannot answer
/// [`ReadFrontier::SpanEnd`] unconditionally nor compute a [`ReadFrontier::ReadTo`] itself. It
/// asks the vocabulary instead, through [`Token::SCAN_LOOKAHEAD`] — the same const-delegation
/// shape as [`Token::SURFACES_TRIVIA`].
///
/// The claim answers for **an item whose scan recorded no frontier in the lexer state** — and for
/// one whose state holds a value recorded by a *different* scan, which is what a skipped trivia
/// callback leaves behind. Only a value the item's own scan recorded answers instead of the claim
/// (see [`State::take_probe`] and [`Probe`](crate::state::Probe)).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ScanLookahead {
  /// Items this vocabulary produces are decided without probing beyond their own span end —
  /// [`ReadFrontier::SpanEnd`].
  ///
  /// For a `logos` vocabulary this is a claim about the **DFA**, not only about callbacks, and it
  /// is false for most real vocabularies: see [`Lexer::read_frontier`](crate::lexer::Lexer::read_frontier) for why a prefix-accepting
  /// longer pattern (a float or exponent literal beside an integer) makes the engine probe past
  /// the span it goes on to emit.
  WithinSpan,
  /// The vocabulary refuses to bound what deciding an item probed — [`ReadFrontier::Unbounded`].
  ///
  /// The answer that is always sound and never precise, and the right one for a vocabulary whose
  /// DFA has not been audited. It is **not** a default: [`Token::SCAN_LOOKAHEAD`] has none,
  /// so this is a value someone wrote. Read [`Lexer::read_frontier`](crate::lexer::Lexer::read_frontier) before writing it — under a
  /// non-final partial input it withholds every item until the stream is sealed.
  Unbounded,
}
