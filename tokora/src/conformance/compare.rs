//! The comparison and refusal machinery every tier shares: ranked equality, the operation that
//! decided a verdict, and the refusal to convict on a value that will not equal itself.

use super::*;

/// The second half of every `non-reflexive-payload` refusal, shared by the trait/partial tiers
/// here and by the cache kit in `cache` so that the two cannot drift apart on what the
/// diagnosis means or on what it asks the caller to do about it.
pub(super) const NON_REFLEXIVE_BODY: &str = "`PartialEq` is partial: it promises symmetry and transitivity, \
   never reflexivity, and a payload holding an `f64` that can be `NaN` is the case that reaches \
   this kit. `Eq` and `Ord` DO promise it, and nothing checks that promise — so a component \
   bounded to a TOTAL equality reaches this line too, and a refusal naming one reports a broken \
   total-equality promise rather than the partial one a payload carries. Either way, such a type \
   must hand-write the impl that says what equality means for it — `Harness::run_partial`'s \
   documentation has carried that obligation since the value comparison landed. Until it does, \
   this kit cannot tell a value that will not compare from an implementation that diverges, and \
   the failure it would otherwise report renders expected and got identically.";

/// Whether `value` compares equal to **itself**.
///
/// Written as a call rather than as `value == value` because the two read as opposites: the
/// operator form is a tautology — `clippy::eq_op` refuses it, and rightly, in the code this kit is
/// made of — while here the answer really can be `false`. [`PartialEq`] is *partial*, and it
/// promises symmetry and transitivity and **not** reflexivity; a payload holding an `f64` that can
/// be `NaN` is the case that reaches this kit.
pub(super) fn self_equal<T>(value: &T) -> bool
where
  T: PartialEq + ?Sized,
{
  let mirror = value;
  value == mirror
}

/// What a verdict-drawing comparison found: the two sides agreed, or they differed and the
/// answer says **which operation decided it**.
///
/// A `bool` said only *whether*. The refusal below then had to guess *why*, and the only tool it
/// had was a scan of everything the item holds — a second question, asked of values the
/// comparison may never have looked at. Nothing linked the two, and the gap is not academic: a
/// committed token on one side and a lexer error on the other differ at the **discriminant**,
/// with no caller comparison run at all, and a whole-item scan still found a `NaN` in the payload
/// and refused. That refusal states a diagnosis the kit did not establish, over exactly the
/// truncation nonconformance the partial tier exists to report.
pub(super) enum Comparison {
  /// Every component the comparison consults agreed.
  Equal,
  /// The two sides differ, and [`Decided`] names the operation the verdict rests on.
  Differs(Decided),
}

impl Comparison {
  /// [`Ranking`] over a fixed list of comparisons, in the caller's declared order: the first
  /// **conclusive** difference, or — when none of them is conclusive — the first inconclusive
  /// one, or [`Equal`](Self::Equal).
  ///
  /// A thin adapter and deliberately so: the rule lives in [`Ranking`] and this only spells it
  /// for the sites that need no tag on the step that answered. Each step is a closure because
  /// **the search short-circuits**: the moment one of them is conclusive the rest are never run,
  /// so a comparison that agrees, and one that fails the ordinary way, pay exactly what they paid
  /// before.
  pub(super) fn ranked(steps: &[&dyn Fn() -> Self]) -> Self {
    let mut ranking = Ranking::new();
    for step in steps {
      if let Some(((), decided)) = ranking.settle((), step().differs()) {
        return Self::Differs(decided);
      }
    }
    ranking
      .refusal()
      .map_or(Self::Equal, |((), decided)| Self::Differs(decided))
  }

  /// The difference, when there is one — [`Ranking`]'s input shape. `Equal` and "nothing to
  /// rank" are the same fact, and this is where the two spellings meet.
  pub(super) const fn differs(self) -> Option<Decided> {
    match self {
      Self::Equal => None,
      Self::Differs(decided) => Some(decided),
    }
  }
}

/// One component's equality, asked as a [`Comparison`] so that the answer carries the operation
/// that produced it.
///
/// **Every equality this kit draws a verdict from is built here.** That is what makes the guarded
/// population a matter of construction rather than of a count in a comment: a comparison that
/// does not come through this cannot produce a [`Decided`], and so cannot reach either the
/// verdict or the refusal. Reflexivity is probed only on the failure path — see [`decided_by`].
pub(super) fn compare_by<T>(name: &'static str, expected: &T, got: &T) -> Comparison
where
  T: PartialEq + ?Sized,
{
  if expected == got {
    Comparison::Equal
  } else {
    Comparison::Differs(decided_by(name, expected, got))
  }
}

/// Compares two spans by their start offset, their end offset, and the whole span value.
///
/// Neither half stands in for the other:
/// - the span's own [`PartialEq`] is caller code and may project away position (for example,
///   comparing width alone), which would call two items at different places the same span;
/// - endpoint equality alone ignores everything beyond the two offsets (for example, a source or
///   file identifier carried on the span), which would accept an item replayed with a different
///   attribution at the same offsets.
///
/// Ranking all three through [`Comparison::ranked`] catches both directions and still lets a
/// conclusive difference on one outrank a non-reflexive comparison on another.
pub(super) fn compare_span<S>(expected: &S, got: &S) -> Comparison
where
  S: Span + PartialEq,
{
  Comparison::ranked(&[
    &|| compare_by(Decided::OFFSET, expected.start_ref(), got.start_ref()),
    &|| compare_by(Decided::OFFSET, expected.end_ref(), got.end_ref()),
    &|| compare_by(Decided::SPAN, expected, got),
  ])
}

/// The ranked search for the difference a verdict is drawn from: **a conclusive difference
/// outranks an inconclusive one, wherever both are available.**
///
/// # The other half of the rule
///
/// [`refuse_non_reflexive`] is the half that says the kit never reports a diagnosis it did not
/// establish. This is the half that says it never withholds one it did. Without it the first
/// difference a comparison happens to reach decides everything, and an inconclusive one reached
/// first buries every conclusive one behind it:
///
/// - `[Tok(NaN)]` against `[Tok(NaN), Tok(0.0)]` refused at position 0 over the payload and never
///   reached the length check — while the **extra item** proves replay divergence with no caller
///   equality consulted at all.
/// - A cache that returns the right span and the right token beside a corrupted, perfectly
///   reflexive `L::State` refused over the token, because `NaN != NaN` came first in
///   `triple_compare`'s order — while the unexamined state difference convicts the cache on its
///   own.
///
/// So the first inconclusive difference is *retained as a fallback* and the search goes on. It is
/// reported only if nothing conclusive is found anywhere: in the remaining components of the same
/// item, at a later position of the same stream, or in the item **count**.
///
/// # What counts as conclusive
///
/// [`Decided::is_conclusive`] is the test, and it is a question about the two values the
/// comparison actually ran on rather than about the bound the component carries:
///
/// - a difference at the **discriminant** — no caller equality ran at all;
/// - a difference in item **count** — likewise, which is why it carries no [`Decided`] and is
///   conclusive by construction (see [`Divergence::Count`]);
/// - a component whose comparison **is** sound on both sides: each value equals itself. That
///   covers every component bounded to a total equality whose promise holds, and it covers the
///   ordinary `PartialEq` case — two self-equal payloads that disagree with each other. The
///   ordinary case is the whole population of honest failures and is **not** demoted by any of
///   this.
///
/// Inconclusive is the complement and nothing else: a comparison one of whose two values will not
/// equal itself.
///
/// # Ordering still chooses among conclusive answers
///
/// Each site declares the order its components are consulted in, and that order still picks which
/// *conclusive* difference speaks — `triple_compare`'s "span first, always" is unchanged for
/// every entry whose span comparison is sound. Ranking only ever moves an answer past a step the
/// kit could not have drawn a verdict from.
pub(super) struct Ranking<T, D = Decided> {
  /// The first inconclusive difference seen, and what the caller calls the step that produced
  /// it. Never overwritten: "first" is in the site's own declared order.
  inconclusive: Option<(T, D)>,
}

impl<T, D> Ranking<T, D>
where
  D: Conclusive,
{
  /// A search with nothing found yet.
  pub(super) const fn new() -> Self {
    Self { inconclusive: None }
  }

  /// Feeds the next step's answer, tagged with whatever the caller needs back to render its own
  /// message — which component of an entry, which position in a stream, which half of a buffer,
  /// or `()` where the answer already says everything.
  ///
  /// `Some` ends the search: this step is conclusive and outranks anything held. `None` means
  /// keep going, either because the step found nothing or because it is now the fallback.
  pub(super) fn settle(&mut self, tag: T, answer: Option<D>) -> Option<(T, D)> {
    let found = answer?;
    if found.is_conclusive() {
      return Some((tag, found));
    }
    if self.inconclusive.is_none() {
      self.inconclusive = Some((tag, found));
    }
    None
  }

  /// The answer once every step has run without one of them being conclusive: the retained
  /// fallback, which is what the refusal is drawn from, or `None` when nothing differed.
  pub(super) fn refusal(self) -> Option<(T, D)> {
    self.inconclusive
  }
}

/// What [`Ranking`] needs of a step's answer, and the only thing it needs: whether the kit may
/// convict on it.
///
/// A trait rather than a method on [`Decided`] because the rule composes. A whole stream's
/// [`Divergence`] is a step of a bigger search — the two arms of one integration observation, the
/// two halves of one prefilled peek — and those compositions were the two extra instances round
/// 5's header audit turned up. One rule, one place, three levels.
pub(super) trait Conclusive {
  /// Whether this difference rests on no equality the kit cannot trust.
  fn is_conclusive(&self) -> bool;
}

impl Conclusive for Decided {
  fn is_conclusive(&self) -> bool {
    Self::is_conclusive(self)
  }
}

impl Conclusive for Divergence {
  fn is_conclusive(&self) -> bool {
    match self {
      // A count is the kit's own `len()`; see [`Divergence::Count`].
      Self::Count => true,
      Self::At(_, decided) => decided.is_conclusive(),
    }
  }
}

/// The difference between two item streams a verdict is drawn from — [`Ranking`]'s answer with
/// the one step a [`Comparison`] cannot express folded in.
pub(super) enum Divergence {
  /// A position differs, and [`Decided`] names the operation that decided it.
  At(usize, Decided),
  /// Every shared position agreed, or every difference among them was inconclusive: the two
  /// streams differ in item **count**.
  ///
  /// **Conclusive by construction.** A count is the kit's own `len()`, so no caller equality
  /// stands behind it and there is nothing here that could fail to equal itself — which is
  /// exactly why it outranks a retained fallback instead of queueing behind one.
  Count,
}

/// [`Ranking`] over two item streams: the first **conclusive** difference among the shared
/// positions, else a cardinality difference if there is one, else the first inconclusive
/// position, else `None`.
///
/// The four stream comparisons in this module and `cache`'s purity comparison all read their
/// answer from here, so the ordering between a position and a count cannot come to hold at one of
/// them and not at another — the shape that repairing one site at a time keeps missing.
///
/// `counts_differ` is the caller's, because the two legs do not agree on what a count difference
/// *is*: inequality for a stream compared against a stream, and `got` longer than `expected` for
/// the prefix leg, where withholding more is sound (see [`assert_partial_prefix_of`]).
pub(super) fn diverge<T, F>(
  expected: &[T],
  got: &[T],
  counts_differ: bool,
  compare: F,
) -> Option<Divergence>
where
  F: Fn(&T, &T) -> Comparison,
{
  let mut ranking = Ranking::new();
  for i in 0..expected.len().min(got.len()) {
    if let Some((i, decided)) = ranking.settle(i, compare(&expected[i], &got[i]).differs()) {
      return Some(Divergence::At(i, decided));
    }
  }
  if counts_differ {
    return Some(Divergence::Count);
  }
  ranking
    .refusal()
    .map(|(i, decided)| Divergence::At(i, decided))
}

/// The operation a failed comparison was decided by, carrying the reflexivity question asked of
/// **that** operation — and of nothing else — on each side.
///
/// The probe is computed by [`decided_by`] from the same two values the failed comparison was
/// drawn from, on the same statement. That adjacency is the repair: a refusal can no longer speak
/// about a component the comparison never consulted, because the only way to build one is from
/// the comparison that ran.
pub(super) enum Decided {
  /// The kit's own `match` on the two discriminants: a committed token on one side and a lexer
  /// error on the other.
  ///
  /// **No caller comparison ran.** There is no equality behind this to be non-reflexive, so
  /// there is nothing to refuse and the divergence is reported directly — which is right, since
  /// an item that is an error on a truncated buffer and a token on the full one is precisely the
  /// truncation nonconformance the partial tier is for.
  Discriminant,
  /// One named component's comparison decided it, and it is sound on whichever side is marked
  /// reflexive.
  Component {
    /// The component, named as the refusal names it.
    name: &'static str,
    /// Whether the expected side's `name` compares equal to itself.
    expected_reflexive: bool,
    /// Whether the got side's `name` compares equal to itself.
    got_reflexive: bool,
  },
}

impl Decided {
  /// ``"the token's `Kind`"`` — bounded [`Eq`], so a refusal naming it is a broken **total**
  /// equality promise rather than the partial one a payload carries.
  pub(super) const KIND: &'static str = "the token's `Kind`";
  /// `"the span"` — [`Lexer::Span`] is bounded `Ord`, so this too is a total promise.
  pub(super) const SPAN: &'static str = "the span";
  /// `"the slice"` — [`Slice`] is bounded `Eq`, so this too is a total promise.
  pub(super) const SLICE: &'static str = "the slice";
  /// `"the token payload"` — the caller's [`PartialEq`] on [`Lexer::Token`], where reflexivity is
  /// promised by nothing. This is #295's home.
  pub(super) const TOKEN_PAYLOAD: &'static str = "the token payload";
  /// `"the lexer error payload"` — the caller's [`PartialEq`] on [`Token::Error`], the other half
  /// of that population.
  pub(super) const ERROR_PAYLOAD: &'static str = "the lexer error payload";
  /// ``"the `L::State`"`` — the caller's [`PartialEq`] on [`Lexer::State`], which only the cache
  /// tier compares.
  pub(super) const STATE: &'static str = "the `L::State`";
  /// `"the span offset"` — [`Lexer::Offset`] is bounded `Ord`, another total promise. The
  /// endpoint comparisons the tiling and combined-span laws are drawn from name this rather than
  /// [`SPAN`](Self::SPAN), because a start or an end is what those laws compare and a reader
  /// looking for the value in the message needs the same noun.
  pub(super) const OFFSET: &'static str = "the span offset";
  /// `"the read frontier"` — [`ReadFrontier`] derives its equality from [`Lexer::Offset`]'s, so
  /// this is the total promise again, one type further out.
  pub(super) const FRONTIER: &'static str = "the read frontier";
  /// `"the span vector"` — a whole run of spans compared as **one** value, which is what the
  /// cache kit's order laws do. A slice's equality is elementwise, so one lying [`Lexer::Span`]
  /// anywhere in the run makes the run unequal to itself and the refusal names the run.
  pub(super) const SPANS: &'static str = "the span vector";

  /// Whether the difference this describes is **conclusive**: the kit can convict on it, because
  /// no equality it cannot trust decided it.
  ///
  /// This is [`Ranking`]'s test, written here so it is one statement rather than an inference
  /// from two `Option`s at each site. `true` exactly when the refusal has nothing to say — at the
  /// discriminant, where no caller comparison ran, and at a component both of whose values equal
  /// themselves, which is the ordinary case and the one that must never be demoted.
  pub(super) const fn is_conclusive(&self) -> bool {
    self.expected().is_none() && self.got().is_none()
  }

  /// The component to refuse over on the **expected** side, and `None` when the operation that
  /// failed is sound there — or when no caller comparison ran at all.
  pub(super) const fn expected(&self) -> Option<&'static str> {
    match self {
      Self::Discriminant => None,
      Self::Component {
        name,
        expected_reflexive,
        ..
      } => {
        if *expected_reflexive {
          None
        } else {
          Some(*name)
        }
      }
    }
  }

  /// [`expected`](Self::expected) on the **got** side.
  pub(super) const fn got(&self) -> Option<&'static str> {
    match self {
      Self::Discriminant => None,
      Self::Component {
        name,
        got_reflexive,
        ..
      } => {
        if *got_reflexive {
          None
        } else {
          Some(*name)
        }
      }
    }
  }
}

/// One component's comparison that **failed**, together with the reflexivity question asked of
/// that same comparison on both sides.
///
/// Every [`Decided::Component`] in the kit is built here, from the two values the caller has just
/// compared, so the probe and the failure cannot be about different operations. Reached only on
/// the failure path, so a passing comparison pays for none of it.
pub(super) fn decided_by<T>(name: &'static str, expected: &T, got: &T) -> Decided
where
  T: PartialEq + ?Sized,
{
  Decided::Component {
    name,
    expected_reflexive: self_equal(expected),
    got_reflexive: self_equal(got),
  }
}

/// Both sides' [`refuse_non_reflexive`] for one failed item comparison, asked of the operation
/// that decided it. Shared by every site that compares two items — no count is given, because a
/// count in a comment is a thing that drifts: the population is whichever sites call this, and
/// calling it is the only way to reach the refusal.
pub(super) fn refuse_decided(
  idx: usize,
  op: &str,
  at: &str,
  decided: &Decided,
  expected: &str,
  got: &str,
) {
  refuse_component(idx, op, at, "item", decided, expected, got);
}

/// [`refuse_decided`] where the two sides are not items: one `slice()` against the source, one
/// `read_frontier()` reading against the next, one span endpoint against another.
///
/// `noun` is what the side being refused *is*, and it is a parameter rather than a constant
/// because these comparisons draw verdicts from values no item holds. A refusal that
/// called a source slice an "item" would be describing something the comparison never had.
pub(super) fn refuse_component(
  idx: usize,
  op: &str,
  at: &str,
  noun: &str,
  decided: &Decided,
  expected: &str,
  got: &str,
) {
  refuse_non_reflexive(idx, op, at, "expected", noun, decided.expected(), expected);
  refuse_non_reflexive(idx, op, at, "got", noun, decided.got(), got);
}

/// Refuses to draw a conformance verdict from a comparison that a value decided by failing to
/// equal itself, and returns without a word when there is nothing to refuse.
///
/// # Why the kit refuses instead of reporting the failure it found
///
/// Every tier here decides pass/fail with equality on values it does not own — the token, the
/// lexer's error payload, the cache kit's lexer state, and, no differently, the token's `Kind`,
/// the span, the source slice, the span offsets and the read frontier. Reflexivity is the one law
/// of an equivalence relation that `PartialEq` does not promise, and when a payload breaks it the
/// comparison fails for a reason that is a **fact about the value type** and not about the lexer,
/// the cache or the input layer under test.
///
/// The components bounded to a *total* equality reach this line too, and that is deliberate
/// rather than an oversight. `Eq` and `Ord` do promise reflexivity — but they are markers,
/// nothing verifies the promise, and a caller who breaks one has broken a **stronger** contract,
/// not put themselves outside this kit's reach. Refusing there says the same true thing: the
/// comparison that failed was the caller's and the kit convicted nobody. The tag stays
/// `non-reflexive-payload` for every component, because the tag names the *diagnosis* #295
/// established and every cell and downstream grep keys on it; the component the refusal names is
/// what says whether a total or a partial promise was the one broken.
///
/// The failure that produced is not merely mislabelled, it is unreadable: a final partial drain
/// compares a stream against itself, so `expected` and `got` are the same item, and the
/// `partial-equivalence` panic hands the consumer a red accusing their lexer with two values that
/// **render identically** (`NaN` and `NaN`). That was #295, and 38 corpus queries in one
/// downstream reached it.
///
/// So before a tier reports divergence it asks whether the **operation that decided it** is equal
/// to itself, and a side whose is not gets this refusal instead — a distinct tag, the component
/// that will not compare, and the obligation it comes from. The kit says what it cannot check
/// rather than naming a culprit it has not identified.
///
/// # It asks about the comparison that ran, and about nothing else
///
/// `component` comes from [`Decided`], which every [`Comparison`] in the kit produces from the
/// two values whose comparison failed. It is never a scan of the item, and the difference is the
/// whole of what a scan got wrong: a scan runs afterwards and knows nothing about *why*, so a
/// divergence settled at the **discriminant** — a committed token on one side, a lexer error on
/// the other, no caller equality consulted at all — still turned up a `NaN` somewhere in the
/// payload and was refused. That is a diagnosis stated without having been established, and the
/// thing it hid is the truncation nonconformance the partial tier is built to report. A
/// difference at the discriminant, or at a component whose comparison is sound, is therefore
/// terminal here: this returns without a word and the ordinary verdict follows.
///
/// # It can only ever re-label a failure, never create one
///
/// Every call site reaches this **after** its own comparison has already failed, so a run that
/// passes cannot be turned red by it and a run this refuses was already going to be reported as a
/// failure. That is what keeps the repair from trading a false red for a false green: a
/// genuinely non-conforming lexer whose payloads *are* reflexive never reaches this line and
/// still fails the ordinary way, with the ordinary tag.
///
/// It is reached later still: only once [`Ranking`] has run every remaining step of the same
/// search — the rest of the item, the rest of the stream, the item count, the other arm — and
/// found nothing the kit could convict on. A refusal is the answer of last resort in the strict
/// sense, and that is the second half of the same rule.
///
/// # This is not a relaxation of the contract
///
/// The obligation predates the report: [`Harness::run_partial`]'s documentation has said since
/// 0.10.0 that a payload holding a `NaN`-capable `f64` must hand-write the impl that says what
/// equality means for it. Nothing here excuses that. What changes is the *diagnosis* — the kit
/// stops calling an unmet obligation a lexer defect.
pub(super) fn refuse_non_reflexive(
  idx: usize,
  op: &str,
  at: &str,
  side: &str,
  noun: &str,
  component: Option<&'static str>,
  rendered: &str,
) {
  let Some(component) = component else {
    return;
  };
  panic!(
    "tokora conformance [input #{idx} non-reflexive-payload] {op} {at}: INCONCLUSIVE — \
     {component} of the {side} {noun} {rendered} is not equal to ITSELF, so the comparison that \
     just failed was decided by the value type and not by the lexer, which this kit has \
     therefore not convicted of anything. {NON_REFLEXIVE_BODY}"
  )
}
