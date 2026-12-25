//! The words that an expression is made of: binding powers, what a left and a right side are.

#[cfg(doc)]
use super::{Pratt, PrattResolver};
#[cfg(doc)]
use crate::next::emitter::CstEmitter;

/// The power level of an operator, used to determine the order of operations in Pratt parsing.
///
/// A binding power is *ordered*, nothing more: the drivers only ever **compare** two powers.
/// They never compute a neighbouring level, so an implementation owes no `next`/`prev` pair
/// and no saturation discipline. Associativity is expressed by the *strictness* of the
/// recursion bound on the operator's own power — a left- or non-associative operator recurses
/// on a strictly-greater bound, a right-associative one on a greater-or-equal bound — which is
/// exact at the extremes of the ladder, where stepping one level was not.
///
/// A power is a value. The drivers compare powers, and [`PrattResolver`] may compare a clone in
/// place of the power it was taken from: it keeps a clone of the floor the operator on top gives
/// its operand, so that an offer reads no frame. So a clone must compare as its source does, and a
/// power's order must not change while the machine holds it, through interior mutability that a
/// comparison, a fold or an emitter's hook reaches for example. When the machine drops a power it
/// holds is unspecified, a latch or a floor it keeps among them, so code that watches for that
/// drop, through a `Weak` for example, is promised no point at which it comes. A power's destructor
/// must not panic. A power that breaks these may get a wrong answer or a panic, and never
/// undefined behaviour.
///
/// Implemented by tokora for every standard integer type, so a plain `i64` — the default
/// `Power` of [`Precedenced`] — works out of the box. Custom implementations (a
/// domain-specific precedence ladder, a newtype with named levels) remain first-class; the
/// integer impls only cover the common numeric case that would otherwise force every consumer
/// into a newtype (the orphan rule bars downstream `impl PrattPower for i64`).
pub trait PrattPower: Default + Clone + Ord {}

macro_rules! impl_pratt_power_for_int {
  ($($int:ty),+ $(,)?) => {
    $(
      /// Integer binding power: the ladder is the type's own total order.
      impl PrattPower for $int {}
    )+
  };
}

impl_pratt_power_for_int!(
  i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize
);

/// The recursion bound a pratt driver descends with: an operator power plus the strictness
/// with which it admits the next operator.
///
/// This is the whole of what used to be power *arithmetic*. A left- or non-associative
/// operator at `p` recurses with `Exclusive(p)` so an equal-power operator to its right folds
/// into the outer call; a right-associative operator recurses with `Inclusive(p)` so the
/// equal-power operator clears the bound and is consumed by the inner call. Entry
/// (`min_precedence`) and prefix operands are `Inclusive`.
///
/// Stepping the ladder instead (`p + 1` / `p - 1`) is wrong at its extremes — the step
/// saturates and the strictness silently inverts — and it obliges every custom power type to
/// supply a dense successor function the drivers can no longer ask for.
#[derive(Debug, Clone)]
pub(crate) enum PrattFloor<P> {
  /// Admits a power `q` iff `q >= m`.
  Inclusive(P),
  /// Admits a power `q` iff `q > m`.
  Exclusive(P),
}

impl<P: Ord> PrattFloor<P> {
  /// Does this bound admit an operator of power `q`?
  #[inline(always)]
  pub(crate) fn admits(&self, q: &P) -> bool {
    match self {
      Self::Inclusive(m) => q >= m,
      Self::Exclusive(m) => q > m,
    }
  }
}

/// A type with an associated precedence level, used in Pratt parsing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Precedenced<T, Power = i64> {
  token: T,
  precedence: Power,
}

impl<T, Power> Precedenced<T, Power> {
  /// Creates a new `Precedenced` with the given token and precedence.
  #[inline(always)]
  pub const fn new(token: T, precedence: Power) -> Self {
    Self { token, precedence }
  }

  /// Returns a new `Precedenced` with the given token but a different precedence level.
  #[inline(always)]
  pub const fn with_precedence(token: T, precedence: Power) -> Self {
    Self { token, precedence }
  }

  /// Returns the reference to the token contained in this `Precedenced`.
  #[inline(always)]
  pub const fn token_ref(&self) -> &T {
    &self.token
  }

  /// Returns the mutable reference to the token contained in this `Precedenced`.
  #[inline(always)]
  pub const fn token_mut(&mut self) -> &mut T {
    &mut self.token
  }

  /// Returns the precedence level of this `Precedenced`.
  #[inline(always)]
  pub const fn precedence(&self) -> &Power {
    &self.precedence
  }

  /// Decomposes this `Precedenced` into its precedence.
  #[inline(always)]
  pub fn into_precedence(self) -> Power {
    self.precedence
  }

  /// Decomposes this `Precedenced` into its data.
  #[inline(always)]
  pub fn into_data(self) -> T {
    self.token
  }

  /// Decomposes this `Precedenced` into its token and precedence components.
  #[inline(always)]
  pub fn into_components(self) -> (T, Power) {
    (self.token, self.precedence)
  }
}

/// A left-hand side for Pratt parsing, which can be either an operand or a prefix operator with its precedence level.
#[derive(Debug, Clone, Copy)]
pub enum PrattLHS<Op, Pre, Power = i64> {
  /// A left-hand side that is an operand (not an operator).
  Operand(Op),
  /// A left-hand side that is a prefix operator with its precedence level.
  Prefix(Precedenced<Pre, Power>),
}

/// An infix operator for Pratt parsing, which can be left-associative, right-associative, or non-associative with its precedence level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrattInfix<LeftAssoc, RightAssoc, NeitherAssoc> {
  /// A left-associative infix operator with its precedence level and operator type.
  Left(LeftAssoc),
  /// A right-associative infix operator with its precedence level and operator type.
  Right(RightAssoc),
  /// A non-associative infix operator with its precedence level and operator type.
  ///
  /// **Non-associative in the conventional sense: chaining is a syntax error.** After a frame
  /// folds one of these at power `p`, a second *infix* operator at exactly `p` — whatever its own
  /// associativity — fails the parse with
  /// [`NonAssociativeChain`](crate::error::NonAssociativeChain), with the offending operator left
  /// on the input. The latch is cleared by folding an infix at a different power and is untouched
  /// by a postfix fold. The contract is per-operator rather than whole-chain fixity resolution:
  /// `a == b < c` (this variant, then `Left` at the same power) is rejected, while `a < b == c` is
  /// accepted — see the associativity table in the pratt reference.
  Neither(NeitherAssoc),
}

/// A right-hand side for Pratt parsing: an infix operator with its precedence level and
/// associativity, a zero-token infix continuation, a postfix operator with its precedence level,
/// or the end of the expression.
#[derive(Debug, Clone, Copy)]
pub enum PrattRHS<LeftAssoc, RightAssoc, NeitherAssoc, Post, Power = i64> {
  /// An infix operator with its precedence level and associativity.
  Infix(Precedenced<PrattInfix<LeftAssoc, RightAssoc, NeitherAssoc>, Power>),
  /// A **zero-token** infix continuation: the expression continues here, and the operator that
  /// continues it is spelled with no token at all.
  ///
  /// This is juxtaposition as an *operator* rather than as a repetition — LogQL's
  /// `labelFilter labelFilter`, where the connective competing with `and`, `,` and `|` at the
  /// same power is the empty string. A repetition dissolves into a `while` loop at the
  /// production and needs nothing from this enum; an operator does not, because its right
  /// operand's floor has to be the **driver's** and not the production's. Reporting the
  /// already-parsed right operand as a [`Postfix`](Self::Postfix) is the workaround this variant
  /// replaces, and what it gives up is exactly that: the floor moves to the production, where no
  /// law of this driver reaches it.
  ///
  /// # It is left-associative, and there is no associativity to choose
  ///
  /// The payload is the [`Infix`](Self::Infix) arm's **left**-associative operator type, and the
  /// driver descends the right operand on `> power` — the left-associative bound — with no
  /// alternative offered. That is not a default; it is half of the depth bound. A
  /// right-associative bound admits the operator's *own* power into the right operand, so an
  /// inner frame handed a zero-token continuation at that power reports the same continuation
  /// again and descends **having consumed nothing**: one native frame per level, none of them
  /// paid for by the document. On the left-associative bound the inner frame declines it, the
  /// chain iterates in one frame, and that frame's progress guard bounds it.
  ///
  /// What that leaves open is a chain of *strictly increasing* powers — and it is worth being
  /// exact about whose chain it is, because the obvious answer is wrong. It is the grammar's
  /// ladder **only while the powers come from the grammar**. [`ParsePrattRHS`](crate::pratt::ParsePrattRHS) is an ordinary
  /// parser you construct, so a classifier may hold state and report a power that is a function
  /// of the parse; nothing in this driver can see the difference. Such a classifier escalates the
  /// ladder at will, and the escalation is then the input's choice after all. The bound that
  /// closes it is the debt below, not this line.
  ///
  /// Every other driver posture that reads an infix report reads this one identically: the floor
  /// decides whether the continuation is this expression's, and a second same-power operator
  /// after a [`Neither`](PrattInfix::Neither) fold is refused here exactly as it is there. An
  /// adjacency never *arms* that latch, because it folds as [`Left`](PrattInfix::Left) — which is
  /// also why it needs no fold hook and no CST kind of its own. Tell an adjacency from a spelled
  /// left-associative operator in the payload type, as LogQL must anyway to tell `and` from `,`
  /// from `|`.
  ///
  /// # The obligation moves from the report to the operand
  ///
  /// **"Consume what you report" has nothing to bite on here**, so this report is exempt from it.
  /// Consuming nothing is the point; consuming *something* is legal too — a CST-shaped classifier
  /// that skips trivia before deciding two operands are adjacent has consumed that trivia. Neither
  /// is a violation, and no report boundary is applied.
  ///
  /// **Whatever it did consume pays the enclosing adjacency, never this one.** Both refusals below
  /// are therefore measured from where the report crossed back and not from where the cycle
  /// started: bytes taken *before* the report discharge the debt the frames above are owed, bytes
  /// taken *after* it pay for this continuation, and every byte pays exactly one of the two.
  ///
  /// **The right operand carries the obligation instead, and it is charged twice over.** Both
  /// refusals are the same law — a zero-token continuation is paid for with committed input, once
  /// each — and both surface as a terminal
  /// [`UnexpectedEoRhs`](crate::error::UnexpectedEoRhs) with a debug build additionally tripping
  /// an assertion naming which one fired:
  ///
  /// * **the charge**, read when the operand parse returns and before the fold and the CST wrap,
  ///   since both are the work it exists to price. It refuses a continuation whose right operand
  ///   consumed nothing past where the classifier left the input. Without it a document buys a
  ///   fold, a wrap and another cycle for input the operator itself took, and the next cycle
  ///   reports the same continuation over the same bytes.
  /// * **the debt**, read before the descent. The charge is frame-local and retrospective, so on
  ///   its own it prices this frame's cycles and nothing the descent has already built: a
  ///   classifier escalating its powers over zero-width operands, with one byte consumed in the
  ///   deepest frame, satisfies every ancestor's charge with that one byte on the way back up —
  ///   after k frames, k folds and k wraps have happened. So the driver also carries the position
  ///   the nearest outstanding continuation descended at, and refuses another one until committed
  ///   consumption — the reporting classifier's own included — has passed it, **strictly**. The
  ///   position it then carries down is where its own report left the input, so it increases at
  ///   every zero-token descent and one advancement discharges exactly one adjacency.
  ///
  /// Together they are a **structural** bound rather than a measured one: along any path from the
  /// outermost continuation inward, the descents sit at strictly increasing committed offsets, so
  /// there are never more `Adjacent` frames than there are bytes between the first and the last.
  /// A grammar that reaches either refusal has asked for an expression no document can pay for;
  /// the honest one this variant exists for — `labelFilter labelFilter` — advances by a whole
  /// operand per turn and meets neither.
  ///
  /// **The population that bound covers is one [`Pratt`] invocation's own recursion**, which is
  /// the population its reports can escalate. A *nested* expression parser — one a channel
  /// constructs and runs for itself — is a new outermost continuation and starts with no debt, so
  /// a grammar that recurses into a fresh `Pratt` at a position nothing has consumed buys one more
  /// zero-token frame per nesting. That is grammar-level recursion over zero-width input, which no
  /// report of this enum can drive and which
  /// [`InputRef::descend`](crate::InputRef::descend)'s shared budget bounds the same way it bounds
  /// a channel that simply calls itself.
  Adjacent(Precedenced<LeftAssoc, Power>),
  /// Postfix operator with its precedence level and operator type.
  Postfix(Precedenced<Post, Power>),
  /// The expression does not continue at this position: the next token is not an infix or
  /// postfix operator of this expression, or the input is exhausted. The driver restores
  /// whatever the deciding read consumed and ends the RHS loop.
  ///
  /// Return this rather than a below-minimum "sentinel" operator. A sentinel is a real
  /// report and is subject to the floor like any other: whether it binds depends on
  /// grammar-wide power discipline that no signature can check, and it is not expressible at
  /// all over an unsigned `Power`, whose minimum representable value *is* the default floor.
  /// `End` is not a power, so no floor admits it.
  End,
}

/// The operator a pratt fold is about to apply, by reference — the input of the
/// [`with_cst_kinds`](super::Pratt::with_cst_kinds) classifier.
///
/// One variant per fold shape, borrowing the operator the driver parsed, so the classifier
/// can pick a node kind per operator (or return `None` to record no node for that fold —
/// exotic dialects can then wrap manually through the raw
/// [`CstEmitter`] surface inside their fold hooks instead).
#[derive(Debug)]
pub enum PrattFoldOp<'op, PreOp, LeftAssoc, RightAssoc, NeitherAssoc, PostOp> {
  /// A prefix application is about to fold; borrows the prefix operator.
  Prefix(&'op PreOp),
  /// An infix application is about to fold; borrows the infix operator with its
  /// associativity.
  Infix(&'op PrattInfix<LeftAssoc, RightAssoc, NeitherAssoc>),
  /// A postfix application is about to fold; borrows the postfix operator.
  Postfix(&'op PostOp),
}
