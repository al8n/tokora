//! The **input-layer token budget**: a durable ceiling on the items one `Input`'s lexer is
//! allowed to produce, and the per-`Input` tally the driver keeps against it.
//!
//! Two types, because they are two different things and conflating them was a defect. See
//! [`TokenBudget`] for the ceiling a caller configures and [`TokenBudgetTally`] for what one
//! `Input` has spent against it.

/// A ceiling on the number of items one `Input` will let its lexer produce —
/// **tokens and lexer errors alike** — enforced by the driver at the single lexing
/// chokepoint and **not refunded by a rollback**.
///
/// Default: [`unlimited`](Self::unlimited). A parse that does not configure one behaves exactly as
/// it did before this type existed.
///
/// # It is configuration, and it holds no tally
///
/// This type is a **number**: the ceiling, and nothing else. What one `Input` has *spent* against
/// that ceiling lives in [`TokenBudgetTally`], which the input owns, which no caller can construct,
/// and which is deliberately neither `Clone` nor `Copy`.
///
/// The split is the shape, not a detail of it. This type is `Copy` because a caller passes it to
/// [`InputContext::with_token_budget`](super::InputContext::with_token_budget) and
/// [`ParserContext::with_token_budget`](crate::ParserContext::with_token_budget), and both doors
/// are public. When the spend and the one-shot probe latch rode *here*, `Copy` made them travel
/// through those doors: a caller could read the live cell out of one input with
/// `*input.token_budget()`, hand it to the next parse, and that parse began **exhausted, with a
/// refusal already on record and no poison boundary** — so its first driver gate counted a scanner
/// trip and reported a terminal stop with the lexer never invoked, over an empty source included.
/// That is this budget's own defect pointed backwards: the counter exists so a rollback cannot
/// refund work that happened, and a transplantable counter fabricates work that did not.
///
/// A tally cannot be built, cloned or copied out of an input, so there is nothing to install; and
/// an `Input`'s tally is constructed from this configuration alone, so construction has no other
/// value available to start from.
///
/// # The gate is in front of the work
///
/// The ceiling is tested **before** the lexer is invoked, at `InputRef::lex_within_boundary` — the
/// crate's single lexing site, which **both** lexing drivers (the scanner behind every consume
/// path, and the peek fill) go through. An exhausted budget therefore does not merely refuse the
/// item; it declines to run the lexer at all.
///
/// That ordering is the bound, not a refinement of it. A ceiling asked *after* the work has
/// already happened refuses a produced item, and the refusal has to be recorded somewhere for the
/// caller to see — in the poison boundary, which a rollback restores, a
/// [`set_state`](crate::InputRef::set_state) drops, and a
/// [`state_mut`](crate::InputRef::state_mut) drops. The counter survives all three; the *stop*
/// does not. A public `attempt` that drains to the refusal and declines therefore re-enters
/// against the same unchanged [`spent`](TokenBudgetTally::spent), and the lexer runs again — once
/// per call, without bound, for free. Measured without the preflight: a budget of **zero**
/// funds one full `Lexer::lex` per re-entry (256 rounds → 256 invocations, `spent` still `0`) by
/// all three routes. **A durable counter is half a bound; the other half is enforcement that a
/// rollback cannot refund.**
///
/// # What it charges
///
/// One charge per item the lexer hands back, taken at that same site the moment an item exists —
/// so a step that produced none (end of input) charges nothing. Four consequences follow, and each
/// was a decision rather than an accident:
///
/// - **a lexer error is charged.** This is the shape the budget exists for. A plain (non-limit)
///   lexer error leaves [`Lexer::check`](crate::Lexer::check) `Ok`, so the scanner emits its
///   diagnostic and keeps looking for the next valid token: one valid token followed by *N* bytes
///   of garbage is **one accepted token** while *N* scans run and *N* diagnostics accumulate
///   durably in the emitter's log. A ceiling denominated in *accepted* items cannot see that.
///   Denominated in items *produced*, the same input costs *N*;
/// - **trivia is charged.** An item produced is work performed, and a vocabulary that surfaces
///   trivia is floodable through it exactly as it is through errors;
/// - **a peek-fill is charged when it is produced, not when it is consumed.** The work happens at
///   the fill. Charging at consumption would let a caller pay nothing for a cache it filled and
///   then abandoned;
/// - **a cached token replayed after a rollback is not charged again**, because nothing lexes: the
///   cache serves it and the lexing site is never reached. The budget prices *lexing*, not
///   consumption.
///
/// **A read lexes again what an earlier read lexed and the input did not keep, rollback or not.**
/// A read that has to lex starts after the newest token the input holds, or at the committed
/// position when it holds none. What an earlier read lexed past that point is a token the cache
/// had no room for, or a run of lexer errors with no token after it, and the next read that
/// reaches it lexes it, and is charged for it, again. A run with a token after it stops being
/// lexed again once that token is held or consumed. At the end of input nothing follows the run,
/// so **a run of lexer errors at the end of input is lexed and charged once for each read that
/// reaches it**, until a [`skip_while`](crate::InputRef::skip_while) or a
/// [`sync_to`](crate::InputRef::sync_to) settles past it. A document that lexes without error has
/// no such run, so its end costs it nothing: its reads there get no item from the lexer, and no
/// item is no charge. A document that has one is already invalid, and under a tight ceiling the
/// extra charges end its parse in a terminal refusal (see *A met ceiling is not an end of input*).
/// On a non-final partial input, a head the frontier rules withhold is kept as a verdict instead,
/// so the next read does not lex it again.
///
/// # What it does not bound, stated plainly
///
/// It bounds **items produced by one `Input`**, and no more than that:
///
/// - **not distinct document tokens.** A region the cache could not retain is re-lexed, across a
///   rollback or, as *What it charges* says, without one, and re-lexing charges again. So a
///   heavily-speculating parse over a perfectly valid document can reach a ceiling calibrated as
///   "tokens in the document". That is the direction this crate's own module docs already warn
///   about — a cumulative counter "counts replay as input and trips on valid documents"
///   ([`input`](crate::input)) — and it is the price of a count no rollback can rewind. Calibrate
///   against produce-events, not against a token census;
/// - **not the cost of an item.** A lexer that scans a kilobyte to decide one token spends one
///   charge for it. A bound denominated in attempt cost is a different budget with a different
///   charging site, and this crate does not have one;
/// - **not the work a parse kept.** What a [look-ahead](crate::InputRef::look_ahead) lexes is
///   charged like every other item, and the ceiling refuses it like every other item. The tally
///   reports that share apart, as
///   [`look_ahead_spent`](TokenBudgetTally::look_ahead_spent), for a caller that bounds its own
///   rescans against the work it kept; the ceiling itself is not one of those bounds;
/// - **not a session.** The ceiling is per `Input`, the tally is per `Input`, and a
///   [`PartialSession`](crate::input::PartialSession) builds a fresh `Input` — and therefore a
///   fresh tally, at zero — for every redrive. What stops a session is the terminal latch this
///   budget's refusal feeds (see below) together with the session's own byte
///   [`Budget`](crate::input::Budget), which is denominated in Σ attempt-lexable bytes precisely
///   because *that* is the quantity an adversarial chunker controls.
///
/// # A met ceiling is not an end of input
///
/// The gate answers *"would an item be refused?"*. A driver needs *"is there an item?"*, and the two
/// come apart at exactly the place a calibrated ceiling lands: a budget of `N` over a document of
/// `N` items. Answering the first question as though it were the second reports a fully-parsed
/// document as a **terminal** stop — a terminal-aware consumer rejects it, and a
/// [`PartialSession`](crate::input::PartialSession) latches on it permanently. So the site settles
/// it in two steps, and neither one re-opens the rollback door the gate's position closed:
///
/// 1. **the end of the source**, positionally. With the lex position already at the end there is no
///    item and cannot be one, whatever the counter says. This costs no lexer call, and it covers a
///    zero budget over an empty source and every document whose last item ends at the last byte —
///    except on paths that publish the exhausted lexer's span and state
///    ([`skip_while`](crate::InputRef::skip_while) and [`sync_to`](crate::InputRef::sync_to)),
///    which still run the end-of-input `Lexer::lex` poll so exact and unlimited budgets commit the
///    same span and state;
/// 2. **the one-shot probe**, for the residue step 1 cannot see: a **tail the lexer skips**. After
///    the last token of `"aa  "` the lex position is `2` and the source is `4` long, so the
///    positional test says input remains — and no item does. Every lexer that discards trailing
///    whitespace or a comment tail has that shape. Only running the lexer can tell the two apart, so
///    the site runs it **once**, and latches the outcome in [`TokenBudgetTally`] when it produced.
///
/// The latch is what keeps step 2 from being the previous defect wearing a new hat, and
/// [`TokenBudgetTally`] carries the four arguments that make it durable. So the ceiling funds
/// **one** `Lexer::lex` over the life of one `Input`, however often its stop is re-opened, by any
/// route.
///
/// A probe that produced **nothing** latches nothing, deliberately. It performed no work this budget
/// is denominated in, and its answer must stay re-derivable rather than frozen — asking an
/// already-drained input where the stream ended costs exactly one lexer call each time it is asked,
/// which is what that question costs on an input with no budget configured at all. The budget prices
/// items produced; a probe that produces none is priced at what the crate already charges for an end
/// of input.
///
/// **The calibration assumes each item is charged once.** An item is charged again after a rollback
/// gives its region back, after a peek wider than the cache, and, with neither, when it belongs to
/// a run of lexer errors that ends the input: that run is charged once for each read that reaches
/// it (see *What it charges*). So under a ceiling within the run's extra charges of what the parse
/// needs, a parse that reaches the run more than once ends in a terminal refusal and not at the end
/// of input. The document it refuses is already invalid, and no item follows the run to be lost. A
/// document that lexes without error is never refused this way.
///
/// # Exhaustion is terminal
///
/// The refusal latches the poison boundary and counts a scanner trip, so it travels the pipeline a
/// lexer-side resource trip already travels: [`next`](crate::InputRef::next) folds it into
/// `Ok(None)`, [`next_or_stop`](crate::InputRef::next_or_stop) and the `*_or_stop` family surface
/// the end-of-input error already marked terminal, and the recovery gates re-raise rather than
/// recover because the scanner-trip counter moved. It has to be terminal: a `PartialSession` that
/// read the refusal as an ordinary failure would re-drive forever, each redrive against a fresh
/// budget.
///
/// The stop is re-latched on **every** refused entry, and it has to be: the boundary is a
/// per-lineage memo that a rollback restores and a state re-key drops, so a refusal that latched
/// once and then trusted the latch would go quiet the first time one of those cleared it. The
/// ceiling is re-derived from [`spent`](TokenBudgetTally::spent) instead, which none of them touch.
///
/// The one thing the refusal cannot do is *report itself*. There is no channel for it — a
/// diagnostic would have to be built as the emitter's own error type, which needs a `From` bound
/// this crate deliberately does not add to every consume path — so the item that would have
/// exhausted the budget is refused **silently**. That also means a lexer error at exactly that
/// position is not emitted: the item the one-shot probe produced is dropped where it stands, and
/// every later refusal never lexes at all.
///
/// # It is not the lexer's counter, and not the session's
///
/// | | denominated in | lives in | survives a rollback | who charges |
/// |---|---|---|---|---|
/// | `TokenBudget` | items produced | `Input` | **yes** | the driver |
/// | [`TokenLimiter`](crate::state::TokenLimiter) | whatever the lexer counts | `L::State` | no — a `Checkpoint` carries the state | the lexer impl |
/// | [`Budget`](crate::input::Budget) | Σ attempt-lexable bytes | `PartialSession` | n/a (cross-attempt) | the session |
///
/// The middle row is not a defect being replaced. A refund under rollback is the *correct*
/// semantics for a bound on tokens in the **committed** stream, and the terminal-trip pipeline is
/// built around it. The rows differ in what they are bounds *on*.
///
/// # No mutator
///
/// There is no `Input::token_budget_mut` and no `InputRef::token_budget_mut`, for the same reason
/// there is no `recursion_mut` and no `emitter_mut`: every writer of the cell is on the driver's
/// side of the seam. The lexing site charges it, its cold sibling latches the one-shot probe, and
/// a look-ahead's settle raises the look-ahead count; none of them lowers anything. Configure it
/// once, at
/// [`InputContext::with_token_budget`](super::InputContext::with_token_budget) or
/// [`ParserContext::with_token_budget`](crate::ParserContext::with_token_budget); read the tally
/// through [`InputRef::token_budget`](crate::InputRef::token_budget).
///
/// # Examples
///
/// ```rust
/// use tokora::input::TokenBudget;
///
/// // The default costs nothing and refuses nothing.
/// assert_eq!(TokenBudget::default(), TokenBudget::unlimited());
/// assert_eq!(TokenBudget::unlimited().limitation(), usize::MAX);
///
/// let budget = TokenBudget::with_limitation(1_000);
/// assert_eq!(budget.limitation(), 1_000);
///
/// // A configuration value has no spend to read: two of them are equal exactly when they name
/// // the same ceiling, whatever either one was later used to parse.
/// assert_eq!(budget, TokenBudget::with_limitation(1_000));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TokenBudget {
  max: usize,
}

impl Default for TokenBudget {
  /// [`unlimited`](Self::unlimited) — so a consumer that never names this type never changes
  /// behaviour.
  ///
  /// Deliberately unlike the session [`Budget`](super::Budget), which has **no** `Default` because
  /// it is a required constructor argument and the unsafe choice there must be impossible to make
  /// by omission. This one is a field with a stated default, and the default is the pre-existing
  /// behaviour rather than a guess at a safe ceiling: a number picked here would be wrong for
  /// every grammar, and picking one would break every consumer at once.
  #[inline(always)]
  fn default() -> Self {
    Self::unlimited()
  }
}

impl TokenBudget {
  /// No ceiling: the driver charges every item and refuses none.
  ///
  /// `usize::MAX` is the sentinel, and
  /// [`TokenBudgetTally::is_exhausted`] reads it as *the absence of a ceiling* rather than as a
  /// very large one — see there for the difference and why it is not cosmetic.
  #[inline(always)]
  pub const fn unlimited() -> Self {
    Self { max: usize::MAX }
  }

  /// A ceiling of `max` items produced. The `max + 1`-th item the lexer hands back is refused.
  ///
  /// `with_limitation(usize::MAX)` **is** [`unlimited`](Self::unlimited) — the same value, and
  /// therefore the same behaviour. There is no ceiling above it to distinguish it from.
  #[inline(always)]
  pub const fn with_limitation(max: usize) -> Self {
    Self { max }
  }

  /// The ceiling this budget was built with.
  #[inline(always)]
  pub const fn limitation(&self) -> usize {
    self.max
  }
}

/// What **one `Input`** has spent against its [`TokenBudget`], whether that input's one-shot
/// at-limit probe has already been spent on a refused item, and how much of the spend was a
/// look-ahead's.
///
/// Read it through [`InputRef::token_budget`](crate::InputRef::token_budget). It is the driver's
/// cell: `InputRef::lex_within_boundary` charges it, `InputRef::settle_met_ceiling` latches its
/// probe, a [look-ahead](crate::InputRef::look_ahead)'s settle raises
/// [`look_ahead_spent`](Self::look_ahead_spent), and there is no `token_budget_mut` on either
/// [`InputRef`](crate::InputRef) or the input behind it.
///
/// # It is per input, and it cannot be moved between inputs
///
/// **No `Clone`, no `Copy`, and no public constructor.** An input's tally is built by the input,
/// from the [`TokenBudget`] its context carried and from nothing else, so a fresh `Input` begins at
/// `spent == 0` with the probe unspent whatever the caller configured.
///
/// That is a repair, not a decoration. The spend and the probe latch used to ride in the `Copy`
/// [`TokenBudget`] a caller passes to the two public `with_token_budget` doors, which made a live
/// cell transplantable: `*input.token_budget()` out of a refused parse, into the next context, and
/// the next `Input` began exhausted with a refusal already on record — its first driver gate
/// counting a scanner trip and reporting a terminal stop over a source it never lexed. Separating
/// the tally from the configuration is what makes that unrepresentable rather than merely
/// discouraged.
///
/// # Deliberately outside the rollback set
///
/// All three of its parts are durable — the spend, the probe latch and the look-ahead count — by
/// the same four arguments, and those arguments are about the *cell* this type occupies rather than
/// about any one field:
///
/// - it is not a [`Checkpoint`](super::Checkpoint) field, so a rollback does not put it back;
/// - it is not reached by the state re-key behind [`set_state`](crate::InputRef::set_state) or
///   [`state_mut`](crate::InputRef::state_mut);
/// - no `token_budget_mut` exists to lower it;
/// - and nothing but the driver holds a `&mut` to it.
///
/// A budget a rollback refunds is not a budget: an attempt that lexed a thousand items and then
/// declined performed a thousand items of scanning, and handing the count back would give an
/// adversary who forces speculation unbounded free work. What that costs is stated rather than
/// hidden — a re-lex after a rollback is charged again, so the ceiling bounds produce-events and
/// not distinct document tokens. See [`TokenBudget`].
///
/// The look-ahead count is durable for the spend's sake: it witnesses part of `spent`, and a
/// witness shares the rollback semantics of the fact it witnesses. Restored by a rollback that
/// keeps the charge, it would drop the exclusion while the spend it excluded stayed.
///
/// The cell also carries the lexing site's hot limit, which is no part of the budget: it only
/// decides which half of the site a step takes, and it rides here so that deciding stays one
/// comparison.
#[derive(Debug)]
pub struct TokenBudgetTally {
  /// The configured ceiling, copied in at construction. Immutable for the life of the input:
  /// [`TokenBudget`] has no mutator and this field has no writer.
  budget: TokenBudget,
  spent: usize,
  /// The **one-shot at-limit probe**, spent. See [`TokenBudget`]'s *A met ceiling is not an end of
  /// input* section for what the probe answers, and this type's *Deliberately outside the rollback
  /// set* for why the answer is latched here rather than in the poison boundary beside it.
  ///
  /// It rides in this struct on purpose: every argument that makes [`spent`](Self::spent) durable
  /// is an argument about the cell, and therefore covers this flag verbatim. A separate cell would
  /// have needed its own copy of all four, and a copy is a thing that can drift.
  probed_at_limit: bool,
  /// How many of `spent`'s items were charged while a look-ahead was open. See
  /// [`look_ahead_spent`](Self::look_ahead_spent).
  ///
  /// It rides here for `probed_at_limit`'s reason. Its subject is `spent`, which no rollback
  /// refunds, so it must not be restored either: as a `Checkpoint` field, an enclosing declined
  /// attempt would put it back while `spent` kept the charge, and the exclusion would vanish. Its
  /// one writer is [`settle_look_ahead`](Self::settle_look_ahead).
  look_ahead_spent: usize,
  /// **The lexing site's hot limit**: the spend from which a lexing step leaves the site's
  /// one-comparison hot path for its cold half. It is the ceiling, copied in at construction and
  /// never written again, so a step the hot path lets through is one
  /// [`is_exhausted`](Self::is_exhausted) authorizes.
  ///
  /// It rides here for the hot path's sake. The site compares it with `spent`, two fields of one
  /// cell, and the sentinel test `is_exhausted` makes for an unlimited budget is left to the cold
  /// half.
  hot_limit: usize,
}

impl TokenBudgetTally {
  /// A fresh tally against `budget`: nothing spent, probe unspent.
  ///
  /// The **only** constructor, crate-internal, and the only thing `Input` construction can do with
  /// the configured budget. There is no route by which an input starts anywhere but here — which is
  /// the whole of why a refusal cannot be fabricated by installing one input's state into another.
  #[inline(always)]
  pub(crate) const fn new(budget: TokenBudget) -> Self {
    Self {
      hot_limit: budget.max,
      budget,
      spent: 0,
      probed_at_limit: false,
      look_ahead_spent: 0,
    }
  }

  /// The ceiling this input's budget was configured with.
  #[inline(always)]
  pub const fn limitation(&self) -> usize {
    self.budget.limitation()
  }

  /// How many items the driver has charged against it.
  ///
  /// Monotone for the life of the `Input`: nothing lowers it, and a rollback does not put it back.
  #[inline(always)]
  pub const fn spent(&self) -> usize {
    self.spent
  }

  /// How many of [`spent`](Self::spent)'s items were charged while a
  /// [look-ahead](crate::InputRef::look_ahead) was open.
  ///
  /// Never more than `spent()`, so `spent() - look_ahead_spent()` cannot underflow. That
  /// difference is the parse's spend outside every look-ahead: its own reads, and its committed
  /// and declined attempts alike. A look-ahead leaves it where it found it.
  ///
  /// The count moves when a look-ahead **settles**, not while it lexes. Read from inside a
  /// look-ahead's closure, it still has the value it had when that look-ahead began, so the
  /// difference reads high by what the closure has lexed so far. Read it outside every
  /// look-ahead.
  ///
  /// Durable for the reasons `spent` is, since it rides in the same cell:
  /// - it is not a [`Checkpoint`](super::Checkpoint) field;
  /// - a state re-key does not reach it;
  /// - nothing lowers it;
  /// - it has one writer, a look-ahead's settle.
  ///
  /// A rollback after a look-ahead therefore keeps both the charge and its exclusion, and the
  /// difference stays exact however the parse backtracks later. It is monotone, and nested
  /// look-aheads are counted once.
  ///
  /// It is per `Input`, like `spent`: a [`PartialSession`](super::PartialSession) redrive starts
  /// both at zero.
  #[inline(always)]
  pub const fn look_ahead_spent(&self) -> usize {
    self.look_ahead_spent
  }

  /// Settles a look-ahead: puts `spent() - look_ahead_spent()` back to `kept`, the value it had
  /// when that look-ahead began.
  ///
  /// An assignment, not an addition, and that is what counts nested look-aheads once: an inner
  /// look-ahead's raise is part of the spend the outer one excludes as a whole. Inside a
  /// look-ahead the difference never falls below the outer `kept`, so the assignment never lowers
  /// the count; the `max` makes "nothing lowers it" a property of this body rather than of that
  /// argument. `saturating_sub` keeps it total if `spent` saturated. It asserts nothing, because
  /// the settle that calls it may run while unwinding.
  #[inline(always)]
  pub(crate) fn settle_look_ahead(&mut self, kept: usize) {
    self.look_ahead_spent = self.look_ahead_spent.max(self.spent.saturating_sub(kept));
  }

  /// Whether the ceiling has been met, so that an item the lexer would hand back now is refused.
  ///
  /// **This is the gate**, and it is the whole of why the bound holds. The driver asks it *before*
  /// it invokes the lexer, and it is answered out of [`spent`](Self::spent) — a cell no
  /// [`Checkpoint`](super::Checkpoint) carries and no state re-key touches — so it is re-derived
  /// identically on every entry no matter what a rollback put back in between. Asking after the
  /// work, off a stop that *is* rollbackable, bounds nothing: see [`TokenBudget`].
  ///
  /// A met ceiling is **not** an end of input, and this predicate does not claim to be one: it
  /// says an item *would* be refused, not that one exists. Which of the two the driver is looking
  /// at is settled at the lexing site, not here — see [`TokenBudget`].
  ///
  /// # `usize::MAX` is the absence of a ceiling, not a ceiling
  ///
  /// The sentinel is excluded explicitly rather than left to `spent >= max`. Left to it, an
  /// [`unlimited`](TokenBudget::unlimited) budget charged `usize::MAX` times reaches `spent == max`
  /// and begins refusing **terminally** — the one budget that promised to refuse nothing. The
  /// distance is unreachable at a 64-bit `usize`; at 32 bits it is `4_294_967_295` produce-events,
  /// and this crate charges a *re-lex* as a produce-event, so a long-lived `Input` over a
  /// speculating grammar covers it without a four-billion-token document.
  ///
  /// The lexing site asks this on its cold half only. Its hot path asks `past_hot_limit`, the same
  /// first comparison against a limit equal to the ceiling, so every step that comparison lets
  /// through is one this predicate authorizes. A step therefore pays **one comparison**, for
  /// bounded and unlimited budgets alike, and the sentinel test stays off the hot path.
  #[inline(always)]
  pub const fn is_exhausted(&self) -> bool {
    self.spent >= self.budget.max && self.budget.max != usize::MAX
  }

  /// Whether a lexing step leaves the hot path for the lexing site's cold half: the one comparison
  /// every step pays.
  ///
  /// `true` wherever [`is_exhausted`](Self::is_exhausted) is, since the limit is the ceiling. It is
  /// also `true` for an unlimited budget whose spend has saturated at `usize::MAX`, which the gate
  /// does not refuse: the cold half asks `is_exhausted` itself, and lexes that step as the hot path
  /// would have.
  #[inline(always)]
  pub(crate) const fn past_hot_limit(&self) -> bool {
    self.spent >= self.hot_limit
  }

  /// Charges the one item [`is_exhausted`](Self::is_exhausted) authorized.
  ///
  /// **Precondition: `!is_exhausted()`**, established by the driver's preflight immediately before
  /// it invoked the lexer, with nothing between the two that could spend (this is the only writer
  /// of `spent`, and the tally is reached through `&mut`).
  ///
  /// The increment **saturates**, and that is a consequence of the sentinel being excluded from the
  /// gate above rather than a belt-and-braces addition: `!is_exhausted()` no longer implies
  /// `spent < max`, because at `max == usize::MAX` it holds at every value of `spent` including
  /// `usize::MAX` itself. That is the one state where a bare `+= 1` wraps, and a wrap would hand an
  /// unbounded budget a silently restarted counter. Saturating is also the *correct* answer there
  /// and not merely a safe one: the sentinel has no ceiling to overshoot, so a `spent` that stops
  /// climbing reports the only thing a saturated counter can honestly report.
  ///
  /// Infallible **on purpose**. A second ceiling test here would be a second gate, and a second
  /// gate is how the enforcement ends up somewhere other than in front of the work — the defect
  /// this shape exists to close. The debug assertion is the witness that the one gate ran; should
  /// it ever fail in a release build the effect is `spent` overshooting `max`, which makes
  /// `is_exhausted` refuse *sooner*, never later.
  #[inline(always)]
  pub(crate) const fn spend(&mut self) {
    debug_assert!(
      !self.is_exhausted(),
      "TokenBudgetTally::spend without the driver's exhaustion preflight",
    );
    self.spent = self.spent.saturating_add(1);
  }

  /// Whether this input's budget has **refused an item** — the one question a host that caught an
  /// unwind and concluded can still ask.
  ///
  /// `true` means the ceiling was met, the lexer was run, it handed back an item, and that item was
  /// refused. `false` means no item of this `Input`'s was ever refused by its budget. The bit is
  /// written **at the refusal**, in front of every consumer step the refusal runs, and nothing
  /// lowers it: it is not a [`Checkpoint`](super::Checkpoint) field, the state re-key behind
  /// [`set_state`](crate::InputRef::set_state) / [`state_mut`](crate::InputRef::state_mut) does not
  /// reach it, and there is no `token_budget_mut`.
  ///
  /// # Why it exists
  ///
  /// A refusal has **no diagnostic channel** (see [`TokenBudget`]), and
  /// [`next`](crate::InputRef::next) folds a terminal stop into `Ok(None)`. The in-band carriers —
  /// the scanner-trip counter and the poison boundary — are published before any consumer code
  /// runs, so an ordinary parse always sees them. What they cannot reach is a host that catches an
  /// unwind out of *its own* code (an `L::Offset` destructor, a `Cache` method, `Lexer::span`) and
  /// then concludes without re-entering the scanner: nothing crate-side runs there again. This is
  /// the answer for that host — *was this input truncated by the budget?* — and it is durable
  /// enough to survive the unwind that reached it.
  ///
  /// # What it does not answer
  ///
  /// Three bounds, and each one limits what a `true` (or a `false`) licenses:
  ///
  /// - **it witnesses this budget only.** The other terminal scanner stop — the lexer's own limit
  ///   trip, latched by `InputRef::latch_if_limit_tripped` off
  ///   [`Lexer::check`](crate::Lexer::check) — never writes it. That tally lives in `L::State` and
  ///   a [`Checkpoint`](super::Checkpoint) carries it, so no durable bit here could speak for it.
  ///   `false` therefore means *the budget refused nothing*, not *the parse was not truncated*;
  /// - **it is input-absolute, not attempt-relative.** It says an item was refused somewhere in
  ///   the life of this `Input`, never *inside my window*, so a window opened after the first
  ///   refusal reads the same `true` whether or not anything was refused inside it. A caller
  ///   judging one [`attempt`](crate::InputRef::attempt) on its own terms wants the crate's
  ///   scanner-trip counter against a baseline taken at the attempt's start, which is what every
  ///   in-crate reader of terminality uses and what this deliberately is not. In band, on the paths
  ///   that do not unwind, the signal a caller already has is the terminal-marked
  ///   [`UnexpectedEot`](crate::error::UnexpectedEot) the `*_or_stop` family raises, read through
  ///   [`MaybeTerminal::is_terminal`](crate::error::MaybeTerminal) — and, where a *rejecting*
  ///   emitter's `Err` overtakes that carrier,
  ///   [`InputRef::at_scanner_stop`](crate::InputRef::at_scanner_stop), which reads this bit as
  ///   one of its two halves so a caller does not have to combine them;
  /// - **it does not survive a [`PartialSession`](super::PartialSession) redrive.** A redrive
  ///   builds a fresh `Input`, and an input's tally is constructed from the attempt context's
  ///   [`TokenBudget`] and from nothing else — so it is at zero. Nothing a caller can hold carries
  ///   the bit into the next attempt: this type has no `Clone`, no `Copy` and no public
  ///   constructor, and the configuration that *is* copyable holds no tally to carry. What carries
  ///   a refusal across attempts is the session's own terminal latch, which the refusal feeds by
  ///   being terminal.
  #[inline(always)]
  pub const fn refused_an_item(&self) -> bool {
    self.probed_at_limit
  }

  /// Whether the **one-shot at-limit probe** has already been spent on an item.
  ///
  /// Read by the lexing site once the ceiling is met and the lex position is short of the end of
  /// the source — the one situation where "a met ceiling" and "an end of input" are not the same
  /// answer and nothing but running the lexer can tell them apart. `true` means a probe already ran
  /// there and *produced*, so the answer is settled: refuse, and do not lex again.
  ///
  /// The same bit as [`refused_an_item`](Self::refused_an_item), under the name the driver asks it
  /// by: a probe that produced is exactly a refusal, so "the answer is on record" and "an item was
  /// refused" are one fact with two audiences. It is delegated rather than duplicated so the field
  /// keeps one reader.
  #[inline(always)]
  pub(crate) const fn limit_probe_spent(&self) -> bool {
    self.refused_an_item()
  }

  /// Latches the one-shot probe, for a probe that **produced an item**.
  ///
  /// Monotone, and latched only on the producing outcome. A probe that produced nothing performed
  /// no work this budget is denominated in, and latching *it* would freeze an end-of-input answer
  /// that must stay re-derivable — the same reason the refusal re-latches its boundary on every
  /// entry instead of trusting the latch.
  #[inline(always)]
  pub(crate) const fn latch_limit_probe(&mut self) {
    self.probed_at_limit = true;
  }
}

#[cfg(test)]
mod tests;
