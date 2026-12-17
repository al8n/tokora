//! What the kit drives and records: the budgeted lexer every `Input` session runs, the shared
//! attempt tally it carries, and the emitter that logs the committed stream.

mod watched;

pub(super) use watched::{Subject, Watched};

use super::*;

/// A lexer state carrying the run's [`LexTally`] handle beside the wrapped lexer's own state.
///
/// This is how the counter reaches a lexer the kit never constructs: the input layer rebuilds the
/// lexer from `(source, state)` on every operation, so the state is the only channel that survives
/// a rebuild — and, because the handle is an [`Rc`], the only one a checkpoint restore cannot
/// rewind. See [`LexTally`].
pub(super) struct Tallied<S> {
  /// The wrapped lexer's own state, mirrored — see [`Budgeted`].
  pub(super) inner: S,
  /// The shared, non-rewindable counter. Cloning this state shares it; nothing copies the count.
  pub(super) tally: Rc<LexTally>,
}

impl<S> Clone for Tallied<S>
where
  S: Clone,
{
  fn clone(&self) -> Self {
    Self {
      inner: self.inner.clone(),
      tally: Rc::clone(&self.tally),
    }
  }
}

impl<S> core::fmt::Debug for Tallied<S>
where
  S: core::fmt::Debug,
{
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    f.debug_struct("Tallied")
      .field("inner", &self.inner)
      .field("spent", &self.tally.spent())
      .field("limit", &self.tally.limit())
      .finish()
  }
}

impl<S> crate::state::State for Tallied<S>
where
  S: crate::state::State,
{
  type Error = S::Error;

  fn check(&self) -> Result<(), Self::Error> {
    self.inner.check()
  }

  fn take_probe(&mut self) -> Option<crate::state::Probe> {
    self.inner.take_probe()
  }
}

/// `L` under [`Watched`] and the kit's attempt tally — the lexer every [`Input`] in this module
/// actually runs.
pub(super) type Bud<'inp, L> = Budgeted<'inp, L>;

/// A [`Lexer`] wrapper around [`Watched`] that charges every [`lex`](Lexer::lex) attempt to a
/// shared [`LexTally`].
///
/// Wrapping [`Watched`] rather than raw `L` enforces by type that every `Input` session — partial
/// prefix drains, complete drains, and integration schedules alike — checks every item and every
/// post-exhaustion span against the actual buffer and resume offset before the input layer reads
/// them. Every read the input layer makes is answered from [`Watched`]: `span` with the span it
/// checked, `check` with the verdict its `lex` read, and `read_frontier` with
/// [`Watched::frontier`], so the frontier the holdback acts on is held to check 7 when it is read.
/// `state` answers with the copy described below, and `source` with the buffer the kit built the
/// lexer over. `slice`, which the layer never calls, still reads the lexer, through
/// [`Watched::slice`].
///
/// # The instance ceiling is an optimisation, not the bound
///
/// [`spend`](Self::spend) also refuses once *one instance* has made
/// [`instance_ceiling(budget)`](instance_ceiling) attempts — one for every item the tier's own
/// budget allows, plus the exhaustion probe. It is **not** what bounds the run: [`LexTally`] is. A
/// guard is allowed to be narrower than the bound; it is not allowed to *be* the bound while a
/// loop underneath it resets it, which a count per instance does.
///
/// ## The case it makes clearer
///
/// A lexer that never returns from a single [`InputRef::next`](crate::InputRef::next) — the
/// scanner accepting the same error forever inside one call. The tally catches that too, but only
/// after the whole tier's allowance: `O(units²)` attempts in the partial tier, against `O(units)`
/// here. And the message differs in kind, not only in latency — "one lexer instance was asked to
/// lex more than N times without yielding a token or exhausting" names a scan that will not
/// return, where the aggregate can only report that the tier as a whole did too much work.
///
/// ## Why the number may only come from the tally
///
/// `DEFAULT_BUDGET_MULTIPLE * units + BUDGET_FLOOR`, computed in [`wrap`](Self::wrap) from the
/// source *this instance* was handed, would be wrong twice over: it ignores
/// [`Harness::budget_multiple`], so a lexer certified under a raised budget is refused at the
/// default anyway; and in the partial tier the source is a *prefix*, so the ceiling shrinks with
/// the cut while the run it is bounding does not. Both directions produce the same failure — a
/// **conforming lexer rejected** — which is the one failure a narrower guard may never cause,
/// because the sharper message it exists to give is worth nothing if it is a lie.
///
/// So the number is derived once, from the configured budget, and carried on the tally: every
/// instance under one tier gets the same ceiling, and it is one this run's own item budget already
/// says a conforming lexer stays under. A scan produces at most the items left in the run, and the
/// run may produce at most `budget` of them, so `budget + 1` attempts inside one scan cannot be
/// reached by a lexer the item budget accepts.
///
/// # Why the state is a copy, and taken from the item
///
/// `Self::State` has to be [`Tallied<L::State>`](Tallied) — that is the channel — and
/// [`Lexer::state`] must hand out a `&Tallied<L::State>`, which cannot be synthesised from the
/// inner lexer's `&L::State`. So this holds the composite, and its lexer state is a copy: the seed
/// it was built with until the first item, and then the state [`Watched::lex`] read right after
/// the item it produced last. That is the only window in which the input layer reads `state()` —
/// after a token it caches, puts back or skips, and after a lexer error an emitter rejected — and
/// nothing reads the lexer to refresh the copy: `bump` keeps the seed, and `None` keeps the last
/// item's state, because the layer takes the state at the end of input by `into_state`, which
/// comes from the lexer.
///
/// Nothing goes the other way. [`Lexer::state_mut`] is unreachable here: nothing in the kit or the
/// input layer calls it on a lexer — `InputRef::state_mut` re-keys the *input's* stored state and
/// never reaches the lexer's — and a lexer whose `State` is `()` is entitled to leave that method
/// `unreachable!()`, as in-tree fixtures do, so a wrapper that only exists to count makes no call
/// the input layer does not make.
pub(super) struct Budgeted<'inp, L>
where
  L: Lexer<'inp>,
{
  inner: Watched<'inp, L>,
  /// The tally handle, beside a copy of the lexer state: the seed until the first item, then the
  /// state [`Watched::lex`] handed back with the item it produced last.
  state: Tallied<L::State>,
  /// Attempts *this instance* has made. The ceiling it fast-fails at is the tally's — see the
  /// type docs for why it may not be computed here. Not the bound.
  pub(super) spent_here: usize,
}

impl<'inp, L> Budgeted<'inp, L>
where
  L: Lexer<'inp>,
{
  /// Charges one attempt to the shared tally, then to this instance's fast-fail ceiling.
  ///
  /// Both charges check *before* they increment, and this one for the same reason
  /// `LexTally::spend` does: the ceiling it compares against is
  /// [`instance_ceiling(budget)`](instance_ceiling), which is `budget + 1`, and
  /// [`representable_budget`] is permitted to return `usize::MAX - 1` — so `per_instance` can be
  /// [`usize::MAX`], a value `spent_here` cannot exceed.
  ///
  /// Under an increment-first order that is where `spent_here += 1` would overflow. Checking first
  /// is what removes it rather than making it unlikely: the increment runs only when
  /// `spent_here < per_instance`, so the count lands exactly on the ceiling and the next attempt
  /// takes the refusal. The tally is charged before either, so the aggregate bound sees every
  /// attempt this guard is about to refuse.
  pub(super) fn spend(&mut self) {
    self.state.tally.spend();
    if self.spent_here >= self.state.tally.per_instance() {
      self.state.tally.refuse_instance();
    }
    self.spent_here += 1;
  }

  /// Wraps `inner` around the state that carries the tally — which is also where the instance
  /// ceiling comes from, so nothing about this instance's own source enters it.
  pub(super) fn wrap(inner: Watched<'inp, L>, state: Tallied<L::State>) -> Self {
    Self {
      inner,
      state,
      spent_here: 0,
    }
  }

  /// Reports what [`Watched`] found against the session this instance is lexing for.
  fn report(&self, violation: Violation<'inp, L>) -> ! {
    violation.report(
      self.state.tally.idx(),
      format_args!("{}", self.state.tally.session()),
    )
  }
}

impl<'inp, L> Lexer<'inp> for Budgeted<'inp, L>
where
  L: Lexer<'inp>,
{
  type State = Tallied<L::State>;
  type Source = L::Source;
  type Token = L::Token;
  type Span = L::Span;
  type Offset = L::Offset;

  const SURFACES_TRIVIA: bool = L::SURFACES_TRIVIA;

  /// The one constructor with no channel for the shared tally, so it mints **no capacity**: the
  /// tally it builds is already spent and the first attempt refuses. The kit never takes this
  /// path — every drive is seeded through [`Input::with_state_and_context`] with a state the tier
  /// built — and a drive that did would be a drive with no bound, which is the defect this whole
  /// type exists to make impossible.
  fn new(src: &'inp Self::Source) -> Self {
    let units = src.slice(..).map(|s| s.len()).unwrap_or(0);
    let subject = Subject::<L>::new(src, Positions::Checked);
    let state = Tallied {
      inner: subject.initial_state(),
      tally: LexTally::new(usize::MAX, "unseeded", units, AttemptCeiling::Derived(0), 0),
    };
    Self::wrap(subject.fresh(), state)
  }

  fn with_state(src: &'inp Self::Source, state: Self::State) -> Self {
    let inner = Subject::<L>::new(src, state.tally.positions()).with_state(state.inner.clone());
    Self::wrap(inner, state)
  }

  fn check(&self) -> Result<(), <Self::Token as Token<'inp>>::Error> {
    self.inner.verdict().map_err(Clone::clone)
  }

  fn state(&self) -> &Self::State {
    &self.state
  }

  fn state_mut(&mut self) -> &mut Self::State {
    unreachable!(
      "tokora conformance: nothing in the kit or the input layer calls Lexer::state_mut on a lexer — InputRef::state_mut re-keys the input's own stored state — so Budgeted has no state to hand out"
    )
  }

  fn into_state(self) -> Self::State {
    Tallied {
      inner: self.inner.into_state(),
      tally: self.state.tally,
    }
  }

  fn source(&self) -> &'inp Self::Source {
    self.inner.buffer()
  }

  fn span(&self) -> Self::Span {
    self.inner.span()
  }

  fn slice(&self) -> <Self::Source as Source<Self::Offset>>::Slice<'inp> {
    self.inner.slice()
  }

  fn lex(&mut self) -> Option<Result<Self::Token, <Self::Token as Token<'inp>>::Error>> {
    self.spend();
    match self.inner.lex() {
      Ok(Some(item)) => {
        self.state.inner = item.state;
        Some(item.item)
      }
      Ok(None) => None,
      Err(violation) => self.report(violation),
    }
  }

  fn read_frontier(&self) -> ReadFrontier<Self::Offset> {
    self
      .inner
      .frontier()
      .unwrap_or_else(|violation| self.report(violation))
  }

  fn bump(&mut self, n: &Self::Offset) {
    self.inner.bump(n);
  }
}

/// The emitter error the partial check surfaces: the input layer builds it from the frontier
/// [`Incomplete`] (via [`SurfaceIncomplete`](crate::input::SurfaceIncomplete)), and it is the only
/// thing that reaches the `Err` channel — [`ItemRecorder`] never rejects a diagnostic. Retains the
/// reported resume offset so [`check_partial`] can verify it is a valid boundary of the prefix and
/// source.
#[derive(Debug)]
pub(super) struct PartialProbe<O>(pub(super) O);

impl<O> From<Incomplete<O>> for PartialProbe<O> {
  #[inline(always)]
  fn from(incomplete: Incomplete<O>) -> Self {
    Self(incomplete.into_offset())
  }
}

impl<O> MaybeIncomplete for PartialProbe<O> {
  #[inline(always)]
  fn is_incomplete(&self) -> bool {
    true
  }
}

/// The shared, ordered log both partial-tier drains append to: [`ItemRecorder`] pushes each
/// lexer error the input layer reports, the drain loop pushes each token `next` hands back, and
/// because the layer reports an error during the very `next` call that goes on to find the
/// following token, the vector ends up being the interleaved item stream in production order.
pub(super) type StreamLog<'inp, L> = Rc<RefCell<Vec<StreamItem<'inp, L>>>>;

/// The emitter **both** `Input`-driving tiers run under, and the reason neither is [`Silent`].
///
/// `Silent` discards every lexer error, which made the whole error arm invisible to chunked
/// equivalence: a lexer could refuse a region on a truncated buffer and tokenize the same region
/// once the missing bytes arrived, and the check saw an empty token list on one side and a token
/// on the other — a legal *prefix*, and green.
///
/// The integration tier ran under `Silent` for one release longer, and the same sentence applies
/// to it with "truncated buffer" replaced by "schedule": a refusal raised by the straight drain
/// and not by `peek-heavy` — or raised by both with a payload that moved — left the two token
/// streams identical, so the whole error arm of the committed stream was outside every one of
/// that tier's five comparisons. See [`check_integration`].
///
/// # What it compares, and what it deliberately does not
///
/// It records exactly three things per error: that the item **was** an error, its **span**, and
/// the lexer's error **payload itself**. That is the minimum that separates the two divergences the
/// token-only comparison could not see — an error that becomes a token at the same span, and an
/// error whose payload changes once the missing bytes arrive.
///
/// It deliberately records **nothing from the diagnostic channel**: no rendered message, no
/// [`Severity`](crate::emitter::Severity), no label stack, no `Diagnostic`. That is why this is a
/// purpose-built recorder and not [`Verbose`](crate::emitter::Verbose) — collecting diagnostics
/// would put presentation into a correctness check. Nor does it record the parser-facing doors
/// ([`emit_error`](Emitter::emit_error),
/// [`emit_unexpected_token`](Emitter::emit_unexpected_token)); the tier runs no parser, so the
/// only route into [`emit_lexer_error`](Emitter::emit_lexer_error) is the input layer's own
/// deduped refusal, arriving through the default
/// [`commit_lexer_error`](Emitter::commit_lexer_error) forward.
///
/// # It records the payload, not a rendering of it
///
/// This recorded `format!("{payload:?}")` until 0.11.0, defended on the ground that both sides of
/// every comparison come from the same build of the same lexer inside one
/// [`run_partial`](Harness::run_partial) call — the complete parse is the oracle, never a recorded
/// string — so editing an error type's `Debug` moves `expected` and `got` together. That argument
/// is **true**, and it answers only the question of wording drift. It is silent about the two
/// properties a comparison key has to have, and `Debug` has neither: it is not injective, so a
/// payload that really does move can render identically and pass; and it is not stable, so a
/// payload rendering an address or a counter reds on a conforming lexer. See
/// [`StreamItem::compare`] for the full argument and for what the bound on
/// [`run_partial`](Harness::run_partial) buys.
pub(super) struct ItemRecorder<'inp, L>
where
  L: Lexer<'inp>,
{
  pub(super) log: StreamLog<'inp, L>,
}

impl<'inp, L> Emitter<'inp, L> for ItemRecorder<'inp, L>
where
  L: Lexer<'inp>,
{
  type Error = PartialProbe<L::Offset>;

  fn emit_lexer_error(
    &mut self,
    err: Spanned<<L::Token as Token<'inp>>::Error, L::Span>,
  ) -> Result<(), Self::Error> {
    let (span, payload) = err.into_components();
    self
      .log
      .borrow_mut()
      .push(StreamItem::LexerError(span, payload));
    Ok(())
  }

  fn emit_unexpected_token(&mut self, _: UnexpectedTokenOf<'inp, L>) -> Result<(), Self::Error> {
    Ok(())
  }

  fn emit_error(&mut self, _: Spanned<Self::Error, L::Span>) -> Result<(), Self::Error> {
    Ok(())
  }

  /// A recording emitter owes the log the same rollback discipline a collecting one does, so the
  /// mark is the log's length and a rewind truncates to it. The partial tier's two drains are
  /// straight forward drains and never save or restore, so this was written for a schedule that
  /// did not exist yet; three of the integration tier's five now do exactly that, and the
  /// discipline is what makes their error streams comparable at all — a restore that rewinds the
  /// dedup watermark without rewinding the log would leave every re-lexed refusal recorded twice.
  fn checkpoint(&mut self) -> u64 {
    self.log.borrow().len() as u64
  }

  fn rewind(&mut self, _: &Cursor<'inp, '_, L>, checkpoint: u64) {
    self.log.borrow_mut().truncate(checkpoint as usize);
  }
}

/// The context both `Input`-driving tiers parse under: an [`ItemRecorder`] over [`PartialProbe`]
/// and the default cache.
///
/// One alias for both, because the tiers differ in the input's *completeness mode* and in nothing
/// the context carries. [`PartialProbe`] is uninhabited on the integration tier — its only
/// constructor is `From<Incomplete>`, which a [`Complete`](crate::input::Complete) input never
/// raises — so a `next()` there still cannot fail, exactly as it could not under [`Silent`].
pub(super) type RecordingCtx<'inp, L> = (ItemRecorder<'inp, L>, DefaultCache<'inp, L>);

/// Seeds the state every drive in this module starts from: the caller's lexer state under the
/// tier's shared [`LexTally`].
///
/// This is the *only* way an `Input` in this module is constructed, and it is why no drive site can
/// forget the tally: [`Lexer::new`] on [`Budgeted`] mints no capacity, so a drive that skipped this
/// would refuse on its first attempt rather than run unbounded.
pub(super) fn seeded<'inp, L>(src: &'inp L::Source, tally: &Rc<LexTally>) -> Tallied<L::State>
where
  L: Lexer<'inp>,
{
  Tallied {
    inner: Subject::<L>::new(src, tally.positions()).initial_state(),
    tally: Rc::clone(tally),
  }
}
