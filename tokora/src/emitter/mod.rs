use crate::{
  Lexer,
  error::{FullContainer, TooFew, TooMany, UnexpectedEot, UnexpectedTokenOf},
  input::Cursor,
  source::SourceIdentity,
  span::Spanned,
};

use super::Token;

pub use cst::*;
pub use delimited::*;
pub use policy::*;
#[cfg(feature = "pratt")]
#[cfg_attr(docsrs, doc(cfg(feature = "pratt")))]
pub use pratt::*;
pub use repeated::*;
pub use separated::*;
pub use severity::*;
pub use view::EmitterView;

#[cfg(all(test, any(feature = "std", feature = "alloc")))]
pub(crate) mod counted_mark;
mod cst;
mod delimited;
mod policy;
#[cfg(feature = "pratt")]
mod pratt;
mod repeated;
mod separated;
mod severity;
mod view;

/// A trait for handling and emitting errors during tokenization and parsing.
///
/// `Emitter` provides a unified interface for error handling in the tokenization pipeline.
/// Implementations can decide whether errors are fatal (stop processing) or non-fatal
/// (logged and processing continues). This is particularly useful when you want to collect
/// multiple errors before stopping, or when implementing error recovery.
///
/// # Atomically Composable Trait Design
///
/// Tokora's emitter system uses an **atomically composable trait design**. Instead of one monolithic
/// emitter interface, error handling is broken down into small, focused traits, each responsible for
/// a specific parsing scenario:
///
/// - **Core**: [`Emitter`] - Base error handling (lexer errors, unexpected tokens)
/// - **Repetition**: [`TooFewEmitter`], [`TooManyEmitter`], [`FullContainerEmitter`]
/// - **Separation**: [`SeparatedEmitter`], [`UnexpectedLeadingSeparatorEmitter`], [`UnexpectedTrailingSeparatorEmitter`]
///
/// This atomic design provides:
/// - ✅ **Fine-grained control**: Implement only the traits you need for your use case
/// - ✅ **Composability**: Mix and match traits to build custom error handling strategies
#[cfg_attr(
  any(feature = "std", feature = "alloc"),
  doc = " - ✅ **Pre-built bundles**: [`Fatal`], [`Verbose`], and [`Silent`] implement all traits with consistent behavior"
)]
#[cfg_attr(
  not(any(feature = "std", feature = "alloc")),
  doc = " - ✅ **Pre-built bundles**: [`Fatal`], `Verbose`, and [`Silent`] implement all traits with consistent behavior"
)]
/// - ✅ **Extensibility**: Create specialized emitters by implementing a subset of traits
///
#[cfg_attr(
  any(feature = "std", feature = "alloc"),
  doc = " Tokora provides several complete implementations: [`Fatal`], [`Verbose`],"
)]
#[cfg_attr(
  not(any(feature = "std", feature = "alloc")),
  doc = " Tokora provides several complete implementations: [`Fatal`], `Verbose`,"
)]
/// [`Silent`], and [`Ignored`](crate::utils::Ignored). However, the atomic trait system
/// encourages you to create custom emitters tailored to your specific needs by implementing only the
/// traits relevant to your parser.
///
/// # Error Handling Strategy
///
/// The emitter uses a `Result`-based approach where:
/// - `Ok(())` means the error was handled as non-fatal and processing should continue
/// - `Err(error)` means the error is fatal and processing should stop immediately
///
/// # Use Cases
///
/// - **Error Collection**: Accumulate multiple errors before reporting them all at once
/// - **Error Recovery**: Log errors but continue parsing to find more issues
/// - **Fail-Fast**: Stop on the first error by always returning `Err`
/// - **Filtering**: Only treat certain error types as fatal
/// - **Custom Strategies**: Implement domain-specific error handling (e.g., max error limits, severity filtering, telemetry)
///
/// # Example: Custom Emitter with Error Limit
///
/// ```ignore
/// use tokora::emitter::{Emitter, TooFewEmitter, TooManyEmitter};
///
/// struct MaxErrorsEmitter {
///     errors: Vec<String>,
///     max_errors: usize,
/// }
///
/// // Implement the core Emitter trait
/// impl<'a, L> Emitter<'a, L> for MaxErrorsEmitter {
///     type Error = String;
///
///     fn emit_lexer_error(&mut self, err: Spanned<...>) -> Result<(), Self::Error> {
///         self.errors.push(format!("Lexer error: {:?}", err));
///         if self.errors.len() >= self.max_errors {
///             Err("Too many errors".to_string())
///         } else {
///             Ok(())
///         }
///     }
///     // ... other Emitter methods
/// }
///
/// // Optionally implement atomic traits for specific error scenarios
/// impl<'a, O, L> TooFewEmitter<'a, O, L> for MaxErrorsEmitter {
///     fn emit_too_few(&mut self, err: TooFew<...>) -> Result<(), Self::Error> {
///         self.errors.push(format!("Too few elements: {:?}", err));
///         if self.errors.len() >= self.max_errors {
///             Err("Too many errors".to_string())
///         } else {
///             Ok(())
///         }
///     }
/// }
/// // Implement other atomic traits as needed: TooManyEmitter, SeparatedEmitter, etc.
/// ```
#[diagnostic::on_unimplemented(
  message = "`{Self}` is not a tokora emitter for lexer `{L}`",
  label = "this type has no `Emitter` impl, so it can neither report nor absorb diagnostics",
  note = "implement `Emitter` (usually alongside the other members of the `ComposableEmitter` bundle)"
)]
pub trait Emitter<'a, L, Lang: ?Sized = ()> {
  /// The error type that this emitter produces.
  ///
  /// This is the type returned when a fatal error occurs (via `Err(Self::Error)`).
  /// It can be any type that represents your application's error model.
  type Error;

  /// Emits a lexer error from the underlying Logos tokenizer.
  ///
  /// This method is called when Logos encounters an error during lexing (e.g.,
  /// invalid input that doesn't match any token pattern). The implementation
  /// decides whether to treat it as fatal or non-fatal.
  ///
  /// # Parameters
  ///
  /// - `err`: The lexer error wrapped with its source span
  ///
  /// # Returns
  ///
  /// - `Ok(())` if the error should be treated as non-fatal (processing continues)
  /// - `Err(Self::Error)` if the error is fatal (processing stops immediately)
  ///
  /// # Under a rejecting emitter, the `Err` return *is* the delivery
  ///
  /// Worth stating because the natural reading is the opposite one — that returning `Err`
  /// declines to report and hands the diagnostic to the caller instead.
  ///
  /// The input layer dedups lexer errors against a watermark, and it advances that watermark
  /// **before** calling this method, not after. So by the time an implementation decides to
  /// return `Err`, the region is already marked as reported: a later scan over the same bytes
  /// will not offer the diagnostic again. There is exactly one delivery, and for a rejecting
  /// emitter it is the `Err` itself. An implementation that returns `Err` *and* expects to see
  /// the same error again on a re-lex will not.
  fn emit_lexer_error(
    &mut self,
    err: Spanned<<L::Token as Token<'a>>::Error, L::Span>,
  ) -> Result<(), Self::Error>
  where
    L: Lexer<'a>;

  /// Emits an unexpected token error encountered during parsing.
  fn emit_unexpected_token(
    &mut self,
    err: UnexpectedTokenOf<'a, L, Lang>,
  ) -> Result<(), Self::Error>
  where
    L: Lexer<'a>;

  /// Emits a custom error from the application or parser.
  ///
  /// This method is called for application-level errors (not lexer errors).
  /// Like `emit_token_error`, the implementation decides whether the error
  /// is fatal or should be logged and processing continued.
  ///
  /// # Parameters
  ///
  /// - `err`: The application error wrapped with its source span
  ///
  /// # Returns
  ///
  /// - `Ok(())` if the error should be treated as non-fatal (processing continues)
  /// - `Err(Self::Error)` if the error is fatal (processing stops immediately)
  fn emit_error(&mut self, err: Spanned<Self::Error, L::Span>) -> Result<(), Self::Error>
  where
    L: Lexer<'a>;

  /// Emits a warning — a diagnostic that, by contract, does not stop parsing.
  ///
  /// A warning carries the *same* payload as [`emit_error`](Self::emit_error) (a
  /// [`Spanned<Self::Error, _>`](Spanned)): a warning **is** a diagnostic, just one classified
  /// at the [`Severity::Warning`] tier rather than [`Severity::Error`]. This is an additive,
  /// second channel for future callers (e.g. a lossless collecting parse) — nothing in the
  /// existing emit paths reclassifies through it.
  ///
  /// Like the diagnostic-label capabilities, this is a method with a **blanket no-op default**:
  /// stateless emitters ([`Fatal`], [`Silent`], [`Ignored`](crate::utils::Ignored))
  /// inherit the empty body — a fail-fast parse has no warning sink, so the warning is dropped
  #[cfg_attr(
    any(feature = "std", feature = "alloc"),
    doc = " and parsing continues (`Ok(())`). A collecting emitter like [`Verbose`] overrides this to"
  )]
  #[cfg_attr(
    not(any(feature = "std", feature = "alloc")),
    doc = " and parsing continues (`Ok(())`). A collecting emitter like `Verbose` overrides this to"
  )]
  /// record the warning into a channel parallel to its errors. The `Result` return is what lets
  /// a bespoke emitter escalate a warning to fatal if it wishes; the built-in emitters never do.
  ///
  /// # Contract: recorded warnings rewind with the log
  ///
  /// An implementation that *records* warnings must account for them in
  /// [`checkpoint`](Self::checkpoint) and drop them in [`rewind`](Self::rewind), exactly as it
  /// does for errors — one emission timeline across every channel. The rewind story is the
  /// reason: a speculative branch ([`attempt`](crate::InputRef::attempt), a
  /// [`Transaction`](crate::input::Transaction) rollback) unwinds *everything* it emitted, and a
  /// warning recorded outside the checkpointed state would survive the rollback as a phantom —
  /// attributed to a branch the parse abandoned. Nothing in the crate can detect that
  #[cfg_attr(
    any(feature = "std", feature = "alloc"),
    doc = " violation; it surfaces as wrong diagnostics, not as a panic. [`Verbose`] is the reference"
  )]
  #[cfg_attr(
    not(any(feature = "std", feature = "alloc")),
    doc = " violation; it surfaces as wrong diagnostics, not as a panic. `Verbose` is the reference"
  )]
  /// implementation (a shared, channel-tagged log; see its
  /// `fatal_ignores_warnings_but_errors_still_stop` and
  /// `verbose_warnings_collect_with_labels_parallel_to_errors` tests in `tests/emitter.rs`).
  #[inline(always)]
  fn emit_warning(&mut self, warning: Spanned<Self::Error, L::Span>) -> Result<(), Self::Error>
  where
    L: Lexer<'a>,
  {
    let _ = warning;
    Ok(())
  }

  /// Emits the one-per-hole diagnostic for a region that balanced synchronization skipped:
  /// `span` covers the skipped region and `skipped` counts the tokens it dropped (see
  /// [`Hole`](crate::input::Hole) and [`sync_balanced`](crate::InputRef::sync_balanced)).
  ///
  /// Like [`emit_warning`](Self::emit_warning) and the diagnostic-label capabilities, this is
  /// an additive capability with a **blanket no-op default**: stateless emitters ([`Fatal`],
  /// [`Silent`], [`Ignored`](crate::utils::Ignored)) inherit the empty body — a
  /// fail-fast parse keeps no record of recovery skips, so the note is dropped and parsing
  #[cfg_attr(
    any(feature = "std", feature = "alloc"),
    doc = " continues (`Ok(())`). A collecting emitter like [`Verbose`] overrides this to record the"
  )]
  #[cfg_attr(
    not(any(feature = "std", feature = "alloc")),
    doc = " continues (`Ok(())`). A collecting emitter like `Verbose` overrides this to record the"
  )]
  /// hole on its shared emission log, so a checkpoint rewind unwinds it together with the
  /// other diagnostics of the abandoned branch. The `Result` return lets a bespoke emitter
  /// reject a skip as fatal (e.g. a hole budget); the built-in emitters never do.
  ///
  /// # Contract: one call per hole, and recorded holes rewind with the log
  ///
  /// The *caller* side of the law lives on [`sync_balanced`](crate::InputRef::sync_balanced):
  /// the input layer calls this **exactly once per successful skip that dropped at least one
  /// token** — never per skipped token, never for a zero-skip sync, never for a failed sync
  /// (a limit trip or a no-match run emits no hole). An implementation may therefore count
  /// calls as holes. The *implementor* side mirrors
  /// [`emit_warning`](Self::emit_warning): a recorded hole must be covered by
  /// [`checkpoint`](Self::checkpoint)/[`rewind`](Self::rewind), because an enclosing rollback
  /// unwinds the skip it describes — a hole that survives its skip's rollback describes a
  /// recovery that never happened. The violation is undetectable by the crate (wrong
  /// diagnostics, no panic); the enforcing tests are
  /// `sync_balanced_hole_emission_unwinds_on_rollback` and
  /// `sync_balanced_trip_commits_prefix_without_hole_diagnostic` in
  /// `src/input/input_ref/tests.rs`.
  ///
  /// # Span semantics: the report is verbatim, the structure is transaction-bounded
  ///
  /// For a diagnostics-only emitter `span` is just the reported extent. The CST sink is the
  /// one built-in implementation that also gives it *structural* effect — it brackets the
  /// hole's buffered token events in an error node — and there the bracket covers only the
  /// hole tokens that settled **within the transaction reporting the hole**, i.e. at or above
  /// the youngest live [`checkpoint`](Self::checkpoint). A wider `span`, reaching back over
  /// tokens committed before that checkpoint, still reaches the diagnostic channel unchanged;
  /// it simply exerts no structural authority over them. Checkpoint marks are positions in
  /// that emitter's event log, and a node spliced beneath one would silently rename it, so the
  /// wrap start is *bounded* rather than trusted. The crate's own recovery never notices: a
  /// [`sync_balanced`](crate::InputRef::sync_balanced) hole spans exactly the tokens its scan
  /// just settled, which postdate every live capture.
  #[inline(always)]
  fn emit_skipped_region(&mut self, span: L::Span, skipped: usize) -> Result<(), Self::Error>
  where
    L: Lexer<'a>,
  {
    let _ = (span, skipped);
    Ok(())
  }

  /// What this emitter needs to go back to a place in its own record: the value that
  /// [`checkpoint`](Self::checkpoint) returns and [`rewind`](Self::rewind) takes.
  ///
  /// `()` for an emitter that keeps nothing, a count for one that keeps a list, a struct for one
  /// that keeps several things, and the inner emitter's `Mark` (alone or in a struct) for a
  /// wrapper. The input layer stores it by value inside its own checkpoint and never looks into
  /// it, so there is no bound: a mark that is neither `Copy` nor `Clone` can be spent once at
  /// most, and the compiler holds that.
  ///
  /// # A kept branch drops its mark, and that is all
  ///
  /// There is no call for a commit. An emitter whose marks are plain values has nothing to do
  /// there. One that must know when a mark is dead gives its `Mark` a [`Drop`]: it runs when the
  /// branch is kept, and also when a raw checkpoint is just dropped. A mark that is rewound to
  /// arrives in [`rewind`](Self::rewind) by value, and is dropped there. Such a `Drop` can run
  /// while a panic unwinds, so it must not panic, and marks of different families (guards,
  /// session points) can be dropped in any order.
  type Mark;

  /// Captures the present state of the record, for a later [`rewind`](Self::rewind).
  ///
  /// The input layer calls this wherever it may have to go back, and settles each mark at most
  /// once: `rewind` for an abandoned branch, a drop for a kept one. Emitters that keep nothing
  #[cfg_attr(
    any(feature = "std", feature = "alloc"),
    doc = " ([`Fatal`], [`Silent`], [`Ignored`](crate::utils::Ignored)) return `()`; [`Verbose`] returns a count."
  )]
  #[cfg_attr(
    not(any(feature = "std", feature = "alloc")),
    doc = " ([`Fatal`], [`Silent`], [`Ignored`](crate::utils::Ignored)) return `()`; `Verbose` returns a count."
  )]
  ///
  /// # An emitter of your own
  ///
  /// One that collects messages. Its mark is the length of the list, and to go back is to cut the
  /// list there:
  ///
  /// ```
  /// use tokora::{
  ///   Emitter, Lexer, Token, error::UnexpectedTokenOf, input::Cursor, span::Spanned,
  /// };
  ///
  /// #[derive(Default)]
  /// struct Messages(Vec<&'static str>);
  ///
  /// impl<'a, L: Lexer<'a>> Emitter<'a, L> for Messages {
  ///   type Error = &'static str;
  ///   type Mark = usize;
  ///
  ///   fn checkpoint(&mut self) -> usize {
  ///     self.0.len()
  ///   }
  ///
  ///   fn rewind(&mut self, _: &Cursor<'a, '_, L>, mark: usize) {
  ///     self.0.truncate(mark);
  ///   }
  ///
  ///   fn emit_lexer_error(
  ///     &mut self,
  ///     _: Spanned<<L::Token as Token<'a>>::Error, L::Span>,
  ///   ) -> Result<(), Self::Error> {
  ///     self.0.push("lexer error");
  ///     Ok(())
  ///   }
  ///
  ///   fn emit_unexpected_token(&mut self, _: UnexpectedTokenOf<'a, L>) -> Result<(), Self::Error> {
  ///     self.0.push("unexpected token");
  ///     Ok(())
  ///   }
  ///
  ///   fn emit_error(&mut self, err: Spanned<Self::Error, L::Span>) -> Result<(), Self::Error> {
  ///     self.0.push(err.into_data());
  ///     Ok(())
  ///   }
  /// }
  /// ```
  ///
  /// A wrapper has `type Mark = E::Mark`, or a struct with that and its own part, and forwards
  /// both methods.
  ///
  /// # Contract: `checkpoint` is inert and fail-atomic
  ///
  /// It returns a mark, and nothing that the emitter reports may depend on how many marks were
  /// taken: which operations of the input layer take one is **not** part of the contract, and
  /// versions of this crate may differ. An input path may take a mark that it turns out not to
  /// need, and may equally skip one: [`skip_while`](crate::InputRef::skip_while) answers a skip
  /// that has nothing to skip without entering the scanner at all. Always return normally; if the
  /// call does unwind, the emitter must be as if it never happened, and whether the parse sees
  /// that panic depends on a route the crate may change.
  /// [`skip_while`](crate::InputRef::skip_while) and
  /// [`peek_head_map`](crate::InputRef::peek_head_map) state the same rule as a condition on
  /// their caller.
  ///
  /// # Why this takes `&mut self`
  ///
  /// Capturing a mark is a **capability**, not an observation: the recording CST sink moves its
  /// floor here, and that changes which tokens recovery wraps (al8n/tokora#257). With `&self`,
  /// every shared reference to an emitter could do it, including the ones that
  /// [`InputRef::emitter_ref`](crate::InputRef::emitter_ref) and
  /// [`EmitterView::emitter_ref`](crate::EmitterView::emitter_ref) hand to parser code.
  fn checkpoint(&mut self) -> Self::Mark;

  /// Rewinds the emitter to the state at which [`checkpoint`](Self::checkpoint) returned `mark`.
  ///
  /// `cursor` is the position the parse goes back to, for an emitter that keys its rollback on
  /// the source offset. Most ignore it.
  ///
  /// # Contract: rewind restores the emission state at the mark, across every channel
  ///
  /// - **every channel rewinds** — after `rewind(_, m)`, the observable emission state (errors,
  ///   warnings, skipped-region records, and their label snapshots alike) is exactly what it
  ///   was when `m` was captured; recording a channel outside the mark leaks phantom
  ///   diagnostics into abandoned branches (see the channel contracts on
  ///   [`emit_warning`](Self::emit_warning) and
  ///   [`emit_skipped_region`](Self::emit_skipped_region)). What decides is the order of
  ///   emission, not the spans;
  /// - **marks nest** — a mark names a prefix of the record. A rewind to an older mark leaves the
  ///   younger ones dead, a rewind to the present state changes nothing, and marks taken before
  ///   `m` stay good;
  /// - **only backwards** — the input layer never hands in a mark that an older rewind has made
  ///   dead. The raw [`restore`](crate::InputRef::restore) of the `unstable-raw` feature can: a
  ///   release build does not check the order there. An emitter may clamp
  #[cfg_attr(
    any(feature = "std", feature = "alloc"),
    doc = "   (as [`Verbose`] does), or refuse (as the recording CST sink does)."
  )]
  #[cfg_attr(
    not(any(feature = "std", feature = "alloc")),
    doc = "   (as `Verbose` does), or refuse (as the recording CST sink does)."
  )]
  ///
  /// Violations are not detectable by the crate — they surface as missing or phantom
  /// diagnostics after backtracking, not as panics. The enforcing tests for the reference
  /// implementation are the `restore_rewinds_verbose_errors_*` family in `tests/emitter.rs`
  /// and `sync_balanced_hole_emission_unwinds_on_rollback` in `src/input/input_ref/tests.rs`.
  ///
  /// # Contract: this may run mid-unwind, and must not panic *there*
  ///
  /// A rolling-back guard settles in its `Drop`, and a `Drop` can run while a panic is already
  /// in flight — including for a [`Commit`](crate::input::Commit)-policy guard, which takes the
  /// rollback arm on the unwind edge. A panic raised here mid-unwind is a double panic and
  /// aborts the process. The crate's rollback-on-drop guarantee is
  /// conditional on yours being total there. The CST sink's own rewind has one exception: after
  /// 2^64 - 1 truncations of one sink its era is exhausted and the next truncation panics, which
  /// mid-unwind aborts, as std's `Rc` does on a reference-count overflow. That horizon is
  /// unreachable in practice.
  ///
  /// Most of the built-in emitters are structurally non-panicking there because their rollback
  /// is *empty*: `Fatal`, `Silent` and `Ignored` keep nothing to unwind. `Verbose` is the
  /// exception, and it is a generic one rather than an oversight. Its rollback resolves
  /// span-keyed groups, so it runs the caller's `S: Ord` and, to take the group handles it
  /// mutates through, the caller's `S: Clone`; and undoing an emission ends by *destroying* what
  /// it removed, so it runs the caller's `S::drop` and the error payload's `Drop` as well. A
  /// generic parameter is the caller's type in every position it appears, destruction included,
  /// and none of those four can be suppressed from inside the rollback.
  /// What it does guarantee is **atomicity**: a caught panic leaves it either exactly as it was
  /// or with the entry completely unwound, never with a group out of step with the log or a mark
  /// out of step with either. Atomicity is not totality, and it is totality that this clause
  /// needs, so a span type whose `Ord`, `Clone` or `Drop` can panic — or an error type whose
  /// `Drop` can panic — forfeits the rollback-on-drop guarantee for `Verbose`. A rollback that
  /// runs no caller code at all would have to address its groups by an identifier the log
  /// carries and hand the values it removes back to someone who can outlive the unwind, which is
  /// not what a `BTreeMap` keyed by the span and a `rewind` that returns `()` offer. Span and
  /// error types that cannot panic (every one this crate ships) are unaffected.
  ///
  /// The property that actually has to hold is **"never abort the process"**, and it binds
  /// only while an unwind is in progress. An implementation that can *detect* a mark that an
  /// older rewind has made dead MAY panic to report it,
  /// provided it first checks `std::thread::panicking` and stays silent when that is true.
  /// A dead mark is a caller bug with no correct recovery, and reporting it at
  /// the cause beats degrading into a state the caller cannot distinguish from success; a
  /// double-panic abort would be worse than either. The recording CST `Sink` is the one
  /// in-crate implementation that takes this door (the `rowan` feature), and its
  /// `rewind`'s `# Panics` section states exactly which condition and why. An emitter with
  /// nothing to detect — every built-in one — is simply held to the stricter "never panics"
  /// reading, unchanged; whether it can *meet* that reading is the separate question the
  /// paragraph above answers for `Verbose`, which detects nothing and still runs caller code.
  ///
  /// Two riders come with that door, and neither is optional.
  ///
  /// - **Report before you mutate.** The panic is a wall, not a narration: raise it from a
  ///   preflight over unchanged state, so a caller that catches it is left holding the emitter
  ///   it had rather than a half-rewound one. A violation detected after the rewind has already
  ///   truncated its own log is a violation announced *from inside* the corruption it names.
  /// - **A suppressed report must still be recorded.** Silence while unwinding is a licence to
  ///   avoid the abort, not a licence to degrade invisibly: the emitter must latch the fact and
  ///   refuse — as a typed error, not a later panic — at whatever surface hands its accumulated
  ///   output onward. Otherwise a caller that catches the *original* panic can go on to collect
  ///   a result that is indistinguishable from one no violation ever touched.
  ///
  /// **The first rider buys the emitter, and only the emitter.** A compliant preflight leaves
  /// *your* state exactly as the caller left it; it does not make the crate's rollback whole.
  /// This method is called from the middle of an [`InputRef`](crate::InputRef) checkpoint
  /// restore — below the point where that restore has already popped the target off its live
  /// checkpoint lineage and dropped any session points open above it, and above
  /// the point where it installs the restored position, the error-reporting witnesses and the
  /// cache-push counter. A report raised here therefore tears that restore in half whatever the
  /// emitter does: the input handle is left on neither branch. That is inside the
  /// unspecified-but-bounded envelope `InputRef::restore` documents (the `unstable-raw` valve),
  /// and it is the price of being told at all. A host that catches the report must treat the
  /// **parse** as over rather than resume on that handle — what survives is the emitter and its
  /// accumulated output, which is what the second rider exists to keep honest.
  ///
  /// The condition an implementation is allowed to report this way is a caller bug, never an
  /// input-dependent one. Detecting something a malformed document can provoke and panicking on
  /// it is outside this permission entirely.
  fn rewind(&mut self, cursor: &Cursor<'a, '_, L>, mark: Self::Mark)
  where
    L: Lexer<'a>;

  /// Observes one **committed token**: the input layer calls this exactly once per token, at the
  /// moment the token settles (consumed, or skipped behind a scan frontier), from its two
  /// censused settle surfaces and nowhere else.
  ///
  /// This is the auto-emission chokepoint of the CST channel: the recording `Sink`
  /// overrides it to record a `Token` event (mapping the token through its dialect-supplied
  /// mapper), which is what makes **every** consuming atom and combinator tree-producing
  /// with zero per-atom code — including the tokens a recovery sync or a trivia skip
  /// consumes. Peeks, declines, [`unconsume`](crate::InputRef)-style stoppers, position
  /// writes, rejected lexer-error items, and end-of-input commits are **not** token
  /// settles and never arrive here.
  ///
  /// # Contract: bookkeeping on the emission timeline
  ///
  /// This is a defaulted no-op capability — diagnostics
  /// emitters have nothing to observe, and the reference-taking signature makes the
  /// defaulted call compile to nothing. An implementation that *records* settles must
  /// cover them with [`checkpoint`](Self::checkpoint)/[`rewind`](Self::rewind) exactly as
  /// it covers diagnostics — a speculative branch's tokens rewind with the branch, and a
  /// re-consume after a rollback re-settles them exactly once per surviving timeline. A
  /// **wrapper** emitter that records or forwards events must forward this too; the
  /// tree-structuring surface lives on the [`CstEmitter`] subtrait, whose bound on the
  /// `node()` combinators is what stops a non-forwarding wrapper from silently producing
  /// an empty tree. Forwarding the subtrait while inheriting this no-op severs the token
  /// channel invisibly at parse time; the recording sink's `finish` refuses that shape
  /// with a typed error (`cst::FinishError::StructureWithoutTokens`)
  /// rather than materializing a plausible gap-tiled tree.
  #[inline(always)]
  fn commit_token(&mut self, tok: &L::Token, span: &L::Span)
  where
    L: Lexer<'a>,
  {
    let _ = (tok, span);
  }

  /// Observes one lexer error **the input layer itself raised**, over bytes it lexed and
  /// refused — the refusal-side twin of [`commit_token`](Self::commit_token).
  ///
  /// The input layer calls this instead of [`emit_lexer_error`](Self::emit_lexer_error) from its
  /// one deduped reporting site and nowhere else; every other route to a lexer-error report — a
  /// parser's own [`InputRef::emit_lexer_error`](crate::InputRef::emit_lexer_error), a callback's
  /// [`EmitterView::emit_lexer_error`](crate::EmitterView::emit_lexer_error), an emitter a caller
  /// drives directly — arrives at `emit_lexer_error`. So the two doors are not two spellings of
  /// one report: this one carries the layer's own span, and the span of a byte the layer refused
  /// is the *only* evidence a byte was legitimately left untokenized.
  ///
  /// # Contract: forwarded by default, and a wrapper must forward it too
  ///
  /// The default body delegates to [`emit_lexer_error`](Self::emit_lexer_error), so an emitter
  /// that only cares about *diagnostics* — every emitter in this crate except the recording
  /// `Sink`, and almost every emitter downstream — implements nothing, sees every lexer error
  /// exactly as it always did, and cannot tell the doors apart. Only an emitter that treats the
  /// span as **structural evidence** overrides it. A wrapper emitter must forward this the way it
  /// forwards `commit_token`: inheriting the default turns the layer's refusals into ordinary
  /// caller reports for whatever it wraps, which for a recording sink means a legitimately
  /// unlexable region stops being explained (`cst::FinishError::UncoveredGap`).
  ///
  /// # Why the distinction is structural and not stylistic
  ///
  /// The recording sink's materialization tiles a source byte no committed token covers **only**
  /// where a recorded lexer error covers it; an unexplained byte is a dropped committed token and
  /// is refused. That makes a recorded span a licence, and a licence has to be earned by the same
  /// thing token spans are earned by — the input layer lexing those bytes and refusing them. A
  /// caller-chosen span with no consumption behind it is the shape `CstEmitter::cst_token` had on
  /// the token channel before it was deleted, and it is withheld here for the identical reason.
  #[inline(always)]
  fn commit_lexer_error(
    &mut self,
    err: Spanned<<L::Token as Token<'a>>::Error, L::Span>,
  ) -> Result<(), Self::Error>
  where
    L: Lexer<'a>,
  {
    self.emit_lexer_error(err)
  }

  /// Pushes a diagnostic label onto the emitter's open-label stack, opening a
  /// *"while parsing X"* context for the duration of a [`labelled`](crate::combinator::labelled)
  /// sub-parse.
  ///
  /// This is an additive capability with a **blanket no-op default**: stateless
  /// emitters ([`Fatal`], [`Silent`], [`Ignored`](crate::utils::Ignored))
  /// inherit the empty body, so a label pair around them costs nothing — the two
  #[cfg_attr(
    any(feature = "std", feature = "alloc"),
    doc = " calls inline away. A collecting emitter like [`Verbose`] overrides this to"
  )]
  #[cfg_attr(
    not(any(feature = "std", feature = "alloc")),
    doc = " calls inline away. A collecting emitter like `Verbose` overrides this to"
  )]
  /// maintain the stack and snapshot it into every diagnostic it records.
  ///
  /// Labels are `&'static str` (parser names are static), so a push never allocates.
  ///
  /// # Contract: enter/exit arrive strictly nested
  ///
  /// Every `enter_label` is paired with exactly one [`exit_label`](Self::exit_label), and the
  /// pairs nest — the sequence an implementation observes is a well-bracketed push/pop
  /// stream. [`labelled`](crate::combinator::labelled) guarantees this by construction: the pop lives in a
  /// drop guard, so it runs on **every** exit of the sub-parse — success, `?`-propagation, and
  /// panic unwind alike. No label state needs to ride a
  /// checkpoint, because the live stack follows the call structure of the wrapper scopes and
  /// a rewound emission takes its captured snapshot with it (the rewind story; see
  /// `labelled_guard_rollback_drops_labels_then_reemission_rederives` in `tests/emitter.rs`
  /// and `verbose_nested_labels_snapshot_outer_then_outer_and_inner_then_outer` in the
  #[cfg_attr(
    any(feature = "std", feature = "alloc"),
    doc = " [`Verbose`] tests). A hand-rolled, unbalanced call — an exit without its enter, or an"
  )]
  #[cfg_attr(
    not(any(feature = "std", feature = "alloc")),
    doc = " `Verbose` tests). A hand-rolled, unbalanced call — an exit without its enter, or an"
  )]
  /// enter never exited — is not detected: nothing panics, but every later snapshot carries
  /// the drifted context, so diagnostics are attributed to the wrong *"while parsing X"*
  /// scope. Route labels through [`labelled`](crate::combinator::labelled) rather than calling this pair
  /// directly.
  #[inline(always)]
  fn enter_label(&mut self, label: &'static str) {
    let _ = label;
  }

  /// Pops the most recently [`enter_label`](Self::enter_label)ed label as its
  /// [`labelled`](crate::combinator::labelled) scope closes.
  ///
  #[cfg_attr(
    any(feature = "std", feature = "alloc"),
    doc = " No-op by default (see [`enter_label`](Self::enter_label)); [`Verbose`] overrides"
  )]
  #[cfg_attr(
    not(any(feature = "std", feature = "alloc")),
    doc = " No-op by default (see [`enter_label`](Self::enter_label)); `Verbose` overrides"
  )]
  /// it to pop its open-label stack. The stack therefore follows the call structure of
  /// the `labelled` wrappers exactly, so a checkpoint restore needs no label handling —
  /// no label state lives outside the wrapper scopes and the recorded log entries.
  ///
  /// # Contract: this may arrive from a drop during a panic unwind
  ///
  /// [`labelled`](crate::combinator::labelled)'s pop is a drop-guard call — that is how the pairing law
  /// survives an unwind through the sub-parse — so this can run while a panic is in flight and
  /// must not panic there. A panic raised mid-unwind aborts the process; same posture as
  /// [`rewind`](Self::rewind).
  #[inline(always)]
  fn exit_label(&mut self) {}

  /// The source this emitter is **bound to**, if it is bound to one.
  ///
  /// `None` — the default — means *"I bind no source"*, which is the true answer for every
  /// emitter that only carries diagnostics. It is not a placeholder for a missing answer: a
  /// trait member may be defaulted exactly when its default is a true statement about the
  /// majority implementor, and this one is true for every emitter in this crate except the
  /// CST `Sink` (the `rowan` feature).
  ///
  /// # The law
  ///
  /// **The emitter and the parse must observe the same source *value*, not equal bytes, and the
  /// emitter's extent must cover the parse's.** An emitter that stores a `&'inp L::Source` and
  /// slices it later — a recording CST sink is the only one in this crate — answers
  /// `Some(SourceIdentity::of(that_source))`. The point at which an emitter is attached to an
  /// input then compares the two, and **panics** if they disagree *and* the backing can prove
  /// they disagree ([`Source::REFERENT_IS_BYTES`](crate::Source::REFERENT_IS_BYTES)).
  ///
  /// Two relations, because there are two failures and they are not symmetric — see
  /// [`SourceIdentity::covers`]. Same origin is an
  /// equality. Extent is an ordering: a sink bound to a **longer** slice than the parse reads
  /// is the fixed-arena streaming shape and is fine, while one bound to a **shorter** slice
  /// lets peeked bytes past its end shape a tree that will not contain them.
  ///
  /// The check has to sit there, and not at materialization: a sink built over `"XY"` and
  /// driven over a same-length `"ab"` produces an event log **byte-identical** to one a legal
  /// single parse could produce, so nothing downstream has anything to discriminate on. The
  /// prefix case is worse still — the log is not merely indistinguishable, it is *valid*: fully
  /// covered, no span out of bounds, and round-tripping against the sink's own buffer.
  ///
  /// # If you are wrapping an emitter, forward this
  ///
  /// A wrapper that forwards every emission but inherits the `None` default silently disables
  /// the check for whatever it wraps. The `&mut U` blanket forwards it; a hand-written wrapper
  /// must too. This is not detectable from inside the crate — it is the same forwarding
  /// obligation `checkpoint`/`rewind` carry, and it is pinned green by
  /// `forwarder_preserves_bound_source`.
  ///
  /// # If you are writing a source-binding emitter
  ///
  /// Override this, and assert you did — `conformance::assert_binds_source` is one
  /// line and exists for exactly that. A source-binding emitter that inherits the default
  /// compiles, runs, and quietly gives up the guarantee.
  #[inline(always)]
  fn bound_source(&self) -> Option<SourceIdentity> {
    None
  }
}

impl<'a, L, U, Lang: ?Sized> Emitter<'a, L, Lang> for &mut U
where
  U: Emitter<'a, L, Lang>,
{
  type Error = U::Error;
  type Mark = U::Mark;

  /// Forwarded, and load-bearing: a wrapper that answered `None` here would silently disable
  /// the source-identity check for the emitter it wraps.
  #[inline(always)]
  fn bound_source(&self) -> Option<SourceIdentity> {
    (**self).bound_source()
  }

  #[inline(always)]
  fn emit_lexer_error(
    &mut self,
    err: Spanned<<L::Token as Token<'a>>::Error, L::Span>,
  ) -> Result<(), Self::Error>
  where
    L: Lexer<'a>,
  {
    (**self).emit_lexer_error(err)
  }

  #[inline(always)]
  fn emit_unexpected_token(
    &mut self,
    err: UnexpectedTokenOf<'a, L, Lang>,
  ) -> Result<(), Self::Error>
  where
    L: Lexer<'a>,
  {
    (**self).emit_unexpected_token(err)
  }

  #[inline(always)]
  fn emit_error(&mut self, err: Spanned<Self::Error, L::Span>) -> Result<(), Self::Error>
  where
    L: Lexer<'a>,
  {
    (**self).emit_error(err)
  }

  #[inline(always)]
  fn emit_warning(&mut self, warning: Spanned<Self::Error, L::Span>) -> Result<(), Self::Error>
  where
    L: Lexer<'a>,
  {
    (**self).emit_warning(warning)
  }

  #[inline(always)]
  fn emit_skipped_region(&mut self, span: L::Span, skipped: usize) -> Result<(), Self::Error>
  where
    L: Lexer<'a>,
  {
    (**self).emit_skipped_region(span, skipped)
  }

  #[inline(always)]
  fn checkpoint(&mut self) -> Self::Mark {
    (**self).checkpoint()
  }

  #[inline(always)]
  fn rewind(&mut self, cursor: &Cursor<'a, '_, L>, mark: Self::Mark)
  where
    L: Lexer<'a>,
  {
    (**self).rewind(cursor, mark)
  }

  #[inline(always)]
  fn commit_token(&mut self, tok: &L::Token, span: &L::Span)
  where
    L: Lexer<'a>,
  {
    (**self).commit_token(tok, span)
  }

  /// Forwarded, and load-bearing for the same reason `commit_token` is: a wrapper that inherited
  /// the default would deliver the input layer's own refusals to the wrapped emitter as ordinary
  /// caller reports, and a recording sink would stop explaining legitimately unlexable bytes.
  #[inline(always)]
  fn commit_lexer_error(
    &mut self,
    err: Spanned<<L::Token as Token<'a>>::Error, L::Span>,
  ) -> Result<(), Self::Error>
  where
    L: Lexer<'a>,
  {
    (**self).commit_lexer_error(err)
  }

  #[inline(always)]
  fn enter_label(&mut self, label: &'static str) {
    (**self).enter_label(label)
  }

  #[inline(always)]
  fn exit_label(&mut self) {
    (**self).exit_label()
  }
}

/// Marks an [`Emitter`] that may be told the start of one source more than once.
///
/// [`PartialSession`](crate::input::PartialSession) drives every attempt from the base again, so an
/// emitter that outlives an attempt (a `&mut` to a collector) hears the replayed prefix once for
/// each attempt. This marker states that such a repeat is harmless: at worst the same diagnostic
/// is there twice.
///
/// It is **not** harmless for an emitter that builds something out of what it is told. The
/// recording CST `Sink` would hold the prefix's tokens and nodes twice, and a tree of them can
/// look like the tree of one legal parse. So `Sink` is deliberately **not** an implementor, and a
/// session refuses it at compile time. A session takes a fresh sink for each attempt instead.
///
/// The type system cannot check the promise. Implement it for your own emitter if a repeated
/// prefix does no harm to what it holds.
///
/// # Implementors
///
#[cfg_attr(
  any(feature = "std", feature = "alloc"),
  doc = " [`Verbose`], [`Fatal`], [`Silent`],"
)]
#[cfg_attr(
  not(any(feature = "std", feature = "alloc")),
  doc = " `Verbose`, [`Fatal`], [`Silent`],"
)]
/// [`Ignored`](crate::utils::Ignored), and `&mut U` where `U` is one.
pub trait ReplaySafeEmitter {}

#[cfg(any(feature = "std", feature = "alloc"))]
impl<Error, S, Lang: ?Sized> ReplaySafeEmitter for Verbose<Error, S, Lang> {}
impl<T: ?Sized, Lang: ?Sized> ReplaySafeEmitter for Fatal<T, Lang> {}
impl<T: ?Sized, Lang: ?Sized> ReplaySafeEmitter for Silent<T, Lang> {}
impl<T: ?Sized> ReplaySafeEmitter for crate::utils::Ignored<T> {}
impl<U: ReplaySafeEmitter> ReplaySafeEmitter for &mut U {}

/// A trait bound for generic emitter error conversion.
pub trait FromEmitterError<'a, L, Lang: ?Sized = ()> {
  /// Creates an emitter error from a lexer error.
  fn from_lexer_error(err: Spanned<<L::Token as Token<'a>>::Error, L::Span>) -> Self
  where
    L: Lexer<'a>;

  /// Creates an emitter error from an unexpected token error.
  fn from_unexpected_token(err: UnexpectedTokenOf<'a, L, Lang>) -> Self
  where
    L: Lexer<'a>;
}

impl<'a, T, L, Lang: ?Sized> FromEmitterError<'a, L, Lang> for T
where
  L: Lexer<'a>,
  T: From<<L::Token as Token<'a>>::Error> + From<UnexpectedTokenOf<'a, L, Lang>>,
{
  #[inline(always)]
  fn from_lexer_error(err: Spanned<<L::Token as Token<'a>>::Error, L::Span>) -> Self
  where
    L: Lexer<'a>,
  {
    err.into_data().into()
  }

  #[inline(always)]
  fn from_unexpected_token(err: UnexpectedTokenOf<'a, L, Lang>) -> Self
  where
    L: Lexer<'a>,
  {
    err.into()
  }
}

/// The collecting combinators' **default-policy** emitter surface, as one bound.
///
/// This is the ladder a separated / repeated / delimited driver needs when no count or
/// separator *policy* is attached. Attach one — `at_most`, `bounded`, `require_leading`,
/// `require_trailing` — and the driver additionally needs [`TooManyEmitter`],
/// [`MissingLeadingSeparatorEmitter`] and [`MissingTrailingSeparatorEmitter`]; that wider
/// bundle is [`PolicyComposableEmitter`], and it has this one as a supertrait. The pratt
/// engines are outside both: neither is a collecting combinator, and each names what it needs
/// at its own entry point. The **token** engine
#[cfg_attr(
  feature = "pratt",
  doc = " ([`InputRef::pratt`](crate::InputRef::pratt)) names [`PrattEmitter`] there, beside"
)]
#[cfg_attr(
  not(feature = "pratt"),
  doc = " (`InputRef::pratt`) names `PrattEmitter` there, beside"
)]
/// `From<UnexpectedEot>` and the two conversions for the failures it *returns*
/// ([`RecursionLimitReached`](crate::error::RecursionLimitReached) and
#[cfg_attr(
  feature = "pratt",
  doc = " [`NonAssociativeChain`](crate::error::NonAssociativeChain)). The **typed** engine"
)]
#[cfg_attr(
  not(feature = "pratt"),
  doc = " `NonAssociativeChain`). The **typed** engine"
)]
#[cfg_attr(
  feature = "pratt",
  doc = " ([`Pratt`](crate::pratt::Pratt)) names no emitter sub-trait at all: it builds its"
)]
#[cfg_attr(
  not(feature = "pratt"),
  doc = " (`Pratt`) names no emitter sub-trait at all: it builds its"
)]
/// end-of-expression reports itself rather than emitting them, so its bounds are four plain
/// `From`s — `UnexpectedEoLhs`, `UnexpectedEoRhs`, and the same two returned failures.
///
/// The two tiers exist rather than one because widening this bundle would make every
/// consumer's *concrete instantiation* demand `From<TooMany>` and `From<MissingToken>` on its
/// error type — for `Fatal` and `Verbose`, whose impls carry those bounds — whether or not any
/// policy builder is ever used. That is a bound derived from trait surface rather than from
/// behaviour, which is the same defect this crate removed from `Silent`'s pratt impl.
///
/// The atomic emitter design splits diagnostics across a family of focused traits, and a
/// parser that drives the separated/repeated machinery ends up needing most of them at
/// once — a seven-line where-clause ladder repeated at every generic parser an author
/// writes. `ComposableEmitter` is that ladder as a single name: it is
/// blanket-implemented for every emitter satisfying the whole family, so a bound of
/// `E: ComposableEmitter<'inp, L, Lang>` is interchangeable with spelling out all seven
#[cfg_attr(
  any(feature = "std", feature = "alloc"),
  doc = " sub-traits. The pre-built [`Fatal`], [`Verbose`], and [`Silent`] emitters all qualify"
)]
#[cfg_attr(
  not(any(feature = "std", feature = "alloc")),
  doc = " sub-traits. The pre-built [`Fatal`], `Verbose`, and [`Silent`] emitters all qualify"
)]
/// whenever their error type absorbs the corresponding error families.
///
/// The context-side twin is [`ComposableParseContext`](crate::ComposableParseContext), which rides this bound on a
/// [`ParseContext`](crate::ParseContext)'s emitter so a whole parsing context collapses
/// to one bound as well.
///
/// # Examples
///
/// The bundle elaborates back to the entire family — the one-bound function can call
/// into the seven-bound ladder:
///
/// ```rust
/// use tokora::{Emitter, Lexer, emitter::ComposableEmitter};
/// use tokora::emitter::{
///   FullContainerEmitter, SeparatedEmitter, TooFewEmitter, UnexpectedLeadingSeparatorEmitter,
///   UnexpectedTrailingSeparatorEmitter, UnclosedEmitter,
/// };
///
/// // The where-clause ladder an atom would otherwise carry…
/// fn ladder<'inp, L, E>()
/// where
///   L: Lexer<'inp>,
///   E: Emitter<'inp, L>
///     + FullContainerEmitter<'inp, L>
///     + SeparatedEmitter<'inp, L>
///     + UnexpectedLeadingSeparatorEmitter<'inp, L>
///     + UnexpectedTrailingSeparatorEmitter<'inp, L>
///     + TooFewEmitter<'inp, L>
///     + UnclosedEmitter<'inp, L>,
/// {
/// }
///
/// // …collapses to a single bound that still unlocks every rung.
/// fn bundled<'inp, L, E>()
/// where
///   L: Lexer<'inp>,
///   E: ComposableEmitter<'inp, L>,
/// {
///   ladder::<L, E>()
/// }
/// ```
#[diagnostic::on_unimplemented(
  message = "`{Self}` is not a composable emitter for lexer `{L}`",
  label = "one or more of the seven `ComposableEmitter` members is missing for this type",
  note = "the members: `Emitter`, `FullContainerEmitter`, `SeparatedEmitter`, `UnexpectedLeadingSeparatorEmitter`, `UnexpectedTrailingSeparatorEmitter`, `TooFewEmitter`, `UnclosedEmitter` — the compiler names the missing one below"
)]
pub trait ComposableEmitter<'inp, L, Lang: ?Sized = ()>:
  Emitter<'inp, L, Lang>
  + FullContainerEmitter<'inp, L, Lang>
  + SeparatedEmitter<'inp, L, Lang>
  + UnexpectedLeadingSeparatorEmitter<'inp, L, Lang>
  + UnexpectedTrailingSeparatorEmitter<'inp, L, Lang>
  + TooFewEmitter<'inp, L, Lang>
  + UnclosedEmitter<'inp, L, Lang>
where
  L: Lexer<'inp>,
{
}

impl<'inp, L, Lang: ?Sized, T> ComposableEmitter<'inp, L, Lang> for T
where
  L: Lexer<'inp>,
  T: Emitter<'inp, L, Lang>
    + FullContainerEmitter<'inp, L, Lang>
    + SeparatedEmitter<'inp, L, Lang>
    + UnexpectedLeadingSeparatorEmitter<'inp, L, Lang>
    + UnexpectedTrailingSeparatorEmitter<'inp, L, Lang>
    + TooFewEmitter<'inp, L, Lang>
    + UnclosedEmitter<'inp, L, Lang>,
{
}

/// [`ComposableEmitter`] plus the three emitters a **count or separator policy** needs.
///
/// `at_most` / `bounded` add [`TooManyEmitter`]; `require_leading` and `require_trailing` add
/// [`MissingLeadingSeparatorEmitter`] and [`MissingTrailingSeparatorEmitter`]. A production
/// that attaches any of those to a collecting combinator needs this bundle where an
/// unpolicied one needs [`ComposableEmitter`].
///
/// The lattice is strict — `ComposableEmitter` is a supertrait of this one — and each tier is
/// true to its own documentation, which is the point: a bundle that covered neither path
/// honestly is what the two-tier split replaces. Pratt stays outside both (see
/// [`ComposableEmitter`]).
///
#[cfg_attr(
  any(feature = "std", feature = "alloc"),
  doc = " All four in-crate emitters ([`Fatal`], [`Verbose`], [`Silent`],"
)]
#[cfg_attr(
  not(any(feature = "std", feature = "alloc")),
  doc = " All four in-crate emitters ([`Fatal`], `Verbose`, [`Silent`],"
)]
/// [`Ignored`](crate::utils::Ignored)) implement the three added sub-traits already,
/// so the blanket impl covers them with no new impls.
///
/// The context-side twin is [`PolicyParseContext`](crate::parse::PolicyParseContext).
pub trait PolicyComposableEmitter<'inp, L, Lang: ?Sized = ()>:
  ComposableEmitter<'inp, L, Lang>
  + TooManyEmitter<'inp, L, Lang>
  + MissingLeadingSeparatorEmitter<'inp, L, Lang>
  + MissingTrailingSeparatorEmitter<'inp, L, Lang>
where
  L: Lexer<'inp>,
{
}

impl<'inp, L, Lang: ?Sized, T> PolicyComposableEmitter<'inp, L, Lang> for T
where
  L: Lexer<'inp>,
  T: ComposableEmitter<'inp, L, Lang>
    + TooManyEmitter<'inp, L, Lang>
    + MissingLeadingSeparatorEmitter<'inp, L, Lang>
    + MissingTrailingSeparatorEmitter<'inp, L, Lang>,
{
}

/// Every token-level failure a grammar can hit, as one conversion bound on the error type.
///
/// A leaf atom does not choose which of these it might raise — reading a token can fail
/// four ways, and a delimited production a fifth — so an error type that absorbs some but
/// not all of them is not usable as *an* error type, only as one for the subset of the
/// grammar that happens to avoid the rest. `FromTokenErrors` is that whole set as a single
/// name, blanket-implemented for every type satisfying all five members, so a signature
/// states it once instead of restating the ladder at every generic parser.
///
/// The context-side twin is
/// [`ComposableParseContext`](crate::ComposableParseContext), which rides this bound on a
/// [`ParseContext`](crate::ParseContext)'s emitter error through
/// [`ComposableEmitter`] — so one context bound supplies both the emitter surface and
/// these conversions.
///
/// # The two end-of-input members
///
/// [`UnexpectedEnd`](crate::error::UnexpectedEnd) carries the *expected set* as a type
/// parameter, and the library instantiates it two ways: the `_or_stop` family raises the
/// default `Set = &'static str` set, while the committed dispatch drivers feed their
/// caller-supplied `&'static [Kind]` classification table straight into the diagnostic. A
/// grammar that uses both must absorb both, so both are named here. **One `Set`-generic
/// `From` impl satisfies both** — that is the whole cost, and it is why an implementor
/// should write the generic form rather than two pinned ones:
///
/// ```rust
/// # use tokora::error::UnexpectedEot;
/// # struct MyError;
/// impl<O, Lang: ?Sized, Set: Clone + 'static> From<UnexpectedEot<O, Lang, Set>> for MyError {
///   fn from(_: UnexpectedEot<O, Lang, Set>) -> Self { MyError }
/// }
/// ```
///
/// # Examples
///
/// The bundle elaborates back to the whole ladder — the one-bound function can call into
/// code demanding the individual conversions:
///
/// ```rust
/// use tokora::{Lexer, Token, emitter::{FromTokenErrors, FromUnclosed}};
/// use tokora::error::{UnexpectedEot, UnexpectedTokenOf};
///
/// // The ladder a leaf atom would otherwise carry…
/// fn ladder<'inp, L, E>()
/// where
///   L: Lexer<'inp>,
///   E: From<UnexpectedEot<L::Offset, ()>>
///     + From<UnexpectedEot<L::Offset, (), <L::Token as Token<'inp>>::Kind>>
///     + From<UnexpectedTokenOf<'inp, L>>
///     + From<<L::Token as Token<'inp>>::Error>
///     + FromUnclosed<'inp, L>,
/// {
/// }
///
/// // …collapses to a single bound that still unlocks every rung.
/// fn bundled<'inp, L, E>()
/// where
///   L: Lexer<'inp>,
///   E: FromTokenErrors<'inp, L>,
/// {
///   ladder::<L, E>()
/// }
/// ```
#[diagnostic::on_unimplemented(
  message = "`{Self}` cannot yet be a tokora parse error for lexer `{L}`",
  label = "this error type is missing one or more token-level conversions",
  note = "an error type must absorb all five token-level failures: \
          `From<UnexpectedEot<L::Offset, Lang>>`, \
          `From<UnexpectedEot<L::Offset, Lang, <L::Token as Token>::Kind>>`, \
          `From<UnexpectedTokenOf<'_, L, Lang>>`, \
          `From<<L::Token as Token>::Error>`, and `FromUnclosed<'_, L, Lang>`",
  note = "the two end-of-input members are one `Set`-generic impl: \
          `impl<O, Lang: ?Sized, Set: Clone + 'static> From<UnexpectedEot<O, Lang, Set>> for {Self} \
          {{ fn from(e: UnexpectedEot<O, Lang, Set>) -> Self {{ /* … */ }} }}`",
  note = "the delimiter half is one generic impl: \
          `impl<'i, L: Lexer<'i>, Lang: ?Sized> FromUnclosed<'i, L, Lang> for {Self} \
          {{ fn from_unclosed<D>(e: Unclosed<D, L::Span, Lang>) -> Self {{ /* … */ }} }}`",
  note = "pin the span if your error stores it — an opaque `L::Span` has no route to a \
          concrete span type: `L: Lexer<'i, Span = SimpleSpan>`"
)]
pub trait FromTokenErrors<'inp, L, Lang: ?Sized = ()>:
  From<UnexpectedEot<<L as Lexer<'inp>>::Offset, Lang>>
  + From<
    UnexpectedEot<
      <L as Lexer<'inp>>::Offset,
      Lang,
      <<L as Lexer<'inp>>::Token as Token<'inp>>::Kind,
    >,
  > + From<UnexpectedTokenOf<'inp, L, Lang>>
  + From<<<L as Lexer<'inp>>::Token as Token<'inp>>::Error>
  + FromUnclosed<'inp, L, Lang>
where
  L: Lexer<'inp>,
{
}

// Deliberately **no** `#[diagnostic::do_not_recommend]` here. The claim that it is required
// to make the curated `on_unimplemented` message above fire at all is false, and was measured
// rather than reasoned: rustc walks up to the nearest annotated trait and attaches its message
// whether or not this impl is marked. Both arms of the measurement, on an error type missing
// only the two end-of-input members:
//
// * with the attribute — 3 errors; `help:` reads `the trait FromTokenErrors<…> is not
//   implemented`, so the *identity of the missing member* is gone;
// * without it — 4 errors; `help:` names `From<UnexpectedEnd<TokenHint>>` and
//   `From<UnexpectedEnd<TokenHint, usize, (), TokenKind>>`, i.e. exactly what is missing.
//
// So its only real effect is to trade the missing member's identity for one error instead of
// one per member. Naming the member is the actionable datum, the enumerating `note` above
// already bounds the verbosity at five, and one fewer behaviour resting on rustc's obligation
// walk is worth more than the deduplication. Do not add it back on the strength of the
// original "the message will not fire without it" premise — that premise was tested and is
// wrong.
impl<'inp, L, Lang: ?Sized, T> FromTokenErrors<'inp, L, Lang> for T
where
  L: Lexer<'inp>,
  T: From<UnexpectedEot<<L as Lexer<'inp>>::Offset, Lang>>
    + From<
      UnexpectedEot<
        <L as Lexer<'inp>>::Offset,
        Lang,
        <<L as Lexer<'inp>>::Token as Token<'inp>>::Kind,
      >,
    > + From<UnexpectedTokenOf<'inp, L, Lang>>
    + From<<<L as Lexer<'inp>>::Token as Token<'inp>>::Error>
    + FromUnclosed<'inp, L, Lang>,
{
}
