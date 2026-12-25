//! Pratt (precedence-climbing) expression parsing — the subsystem behind the `pratt` feature.
//!
//! Two drivers share one vocabulary. The typed driver is [`pratt()`], which builds a [`Pratt`]
//! from the operand/operator parsers and the fold traits ([`PrattFoldPrefix`],
//! [`PrattFoldInfix`], [`PrattFoldPostfix`]); the token-level driver is
//! [`InputRef::pratt`](crate::InputRef::pratt), which classifies tokens through
//! [`PrattToken`](crate::token::PrattToken) and folds with the `PrattFoldToken*` traits. Both
//! read binding powers through [`PrattPower`], step through [`PrattLHS`] / [`PrattRHS`] /
//! [`PrattInfix`], and can mark a lossless tree through [`PrattCst`] (see
//! [`Pratt::with_cst_kinds`]).
//!
//! The feature's other items stay with their families: [`PrattToken`](crate::token::PrattToken)
//! in `token`, [`PrattEmitter`](crate::emitter::PrattEmitter) and
//! [`FromPrattError`](crate::emitter::FromPrattError) in `emitter`, and the Pratt errors in
//! `error`. The guide's chapter 5 and its Pratt reference walk through both drivers.
//!
//! # Optimisation level
//!
//! When `tokora` itself is compiled at `opt-level` 0, its build script switches the Pratt drivers'
//! head reads ([`InputRef::try_expect_map_or_stop`](crate::InputRef::try_expect_map_or_stop)) from
//! forced inline to calls and splits [`Flat::parse_into`]'s loop across helper functions so no
//! token slot stays live in the loop frame while a recursive operand parser runs. That build-time
//! choice reflects `tokora`'s own optimisation level, whereas the Pratt parsers ([`flat()`],
//! [`pratt()`], and [`InputRef::pratt`](crate::InputRef::pratt)) are generic and monomorphized in
//! the crate that instantiates them. Instantiating them at a different optimisation level therefore
//! selects the other layout:
//!
//! - a debug application (`opt-level` 0) with `tokora` alone optimised keeps the forced-inline
//!   reads and inline loop, and therefore keeps the large debug stack frame;
//! - an optimised application with `tokora` compiled at `opt-level` 0 gets the split loop and
//!   non-forced-inline head reads.
//!
//! Build `tokora` and the crate that instantiates its parsers at the same optimisation level, and
//! avoid a per-package `opt-level` override (such as `` `[profile.dev.package.tokora]` ``) on
//! `tokora` alone. Automatic detection in `build.rs` is a best-effort reading of `tokora`'s
//! optimisation level — any `@response-file` or ambient flag environment variable that cannot be
//! tracked cleanly emits `cargo:warning=` and continues rather than failing the build — while
//! `TOKORA_OPT_LEVEL` (`0`, `1`, `2`, `3`, `s`, or `z`) is the exact override (failing the build
//! only if set to an invalid value). Use `TOKORA_OPT_LEVEL` when compiler flags reach `rustc`
//! through a route Cargo withholds from build scripts (such as nightly Cargo's
//! `profile-rustflags`), or set `opt-level` directly in the Cargo profile; likewise prefer
//! absolute `@/path/to/file` paths (or `TOKORA_OPT_LEVEL`) when passing `@response-file`
//! arguments in `RUSTFLAGS`.

use crate::{
  Emitter, InputRef, Lexer, ParseContext, ParseInput,
  emitter::EmitterView,
  input::{Complete, Completeness},
  span::Spanned,
};

#[doc(inline)]
pub use crate::next::pratt::{
  DefaultPrattStack, PrattFoldOp, PrattFrame, PrattInfix, PrattInfixReduction, PrattLHS,
  PrattOffer, PrattPending, PrattPoll, PrattPostfixReduction, PrattPower, PrattPrefixReduction,
  PrattRHS, PrattReduction, PrattRefusal, PrattRefused, PrattResolver, PrattStack, Precedenced,
};
pub(crate) use crate::next::pratt::{PrattFloor, resolve};
// Where there is a heap, the machine's tests alone reach it.
#[allow(unused_imports)]
pub(crate) use crate::next::pratt::segment;
pub use cst::*;
pub use expr::*;
pub use flat::*;
pub use table::*;
mod cst;
mod expr;
pub(crate) mod flat;
mod table;

// Seals the family's traits whose implementations are the crate's own: `PrattCst`, and the flat
// driver's `FlatCst` and `FlatMode`.
mod sealed {
  pub trait Sealed {}
}

/// PRATT_CENSUS — source-census tests over `include_str!` snapshots. The census greps the
/// same source bytes in every configuration, so one allocator-enabled run locks it for all of
/// them; the string-building the checks use needs `format!`, which the allocator-less build
/// lacks.
#[cfg(all(test, any(feature = "std", feature = "alloc")))]
mod tests;

/// A trait for parsing left-hand sides in Pratt parsing, which can be either operands or operators with precedence levels.
///
/// # The contract
///
/// **Consume what you report.** A [`Prefix`](PrattLHS::Prefix) report means "I have taken this
/// operator": the driver then parses its operand by re-entering the expression at the position
/// the report left behind, folds the two, and wraps the result. A report that consumed nothing
/// hands that recursion the very input it was given, which reports again and descends until the
/// stack runs out — and short of that, folds and records an operator that is not in the source.
/// The typed driver checks this the instant the report crosses back, before the recursion,
/// before the fold and before the CST wrap, since all three can move input the report did not.
/// A `Prefix` report that consumed nothing is a grammar bug: the driver raises the end-of-LHS
/// error ([`UnexpectedEoLhs`](crate::error::UnexpectedEoLhs)) marked terminal, rather than
/// descending or folding a phantom operator, and a debug build additionally trips an assertion
/// naming this rule. That assertion is raised **after** the driver has settled its own guards, so
/// the two profiles leave the surrounding grammar the same input position and the same emission
/// log — see the emission contract on [`Pratt`] — and differ only in whether the violation
/// arrives as a panic or as that error.
///
/// **Every `Prefix` is held to it.** There is no admitted/declined distinction on this channel:
/// `PrattLHS` has no decline arm, no floor applies to a prefix power, and the driver acts on the
/// report the moment it is made. [`ParsePrattRHS`]'s exemption — a report the floor declines is
/// an ending in another spelling, and may consume nothing — has no counterpart here.
///
/// An [`Operand`](PrattLHS::Operand) report is not held to it. The driver neither recurses nor
/// folds for an operand, and the RHS loop that follows takes its own watermark, so an operand
/// that consumed nothing costs the driver nothing.
pub trait ParsePrattLHS<'inp, Power, Op, Pre, L, Ctx, Lang: ?Sized = (), Cmpl = Complete> {
  /// Try to parse a pratt lhs from the lexer input, returning with its precedence level if successful.
  fn parse_pratt_lhs(
    &mut self,
    input: &mut InputRef<'inp, '_, L, Ctx, Lang, Cmpl>,
  ) -> Result<PrattLHS<Op, Pre, Power>, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>
  where
    L: Lexer<'inp>,
    Ctx: ParseContext<'inp, L, Lang>,
    Cmpl: Completeness;
}

// STAYS COMPLETE-ONLY: the position-test hazard is gone — neither driver asks where the
// buffer ends any more — but the other S-class hazard remains: RHS operator detection is a
// peek, and under a partial input a frontier-cut window reads as "no operator", ending the
// expression where more input would have continued it. That needs the deferred
// frontier-window rule; the vocabulary traits reserve the `Cmpl` position, the impls stay at
// the default.
impl<'inp, P, Power, L, Op, Pre, Ctx, Lang: ?Sized>
  ParsePrattLHS<'inp, Power, Op, Pre, L, Ctx, Lang> for P
where
  L: Lexer<'inp>,
  Ctx: ParseContext<'inp, L, Lang>,
  P: ParseInput<'inp, L, PrattLHS<Op, Pre, Power>, Ctx, Lang>,
{
  #[inline(always)]
  fn parse_pratt_lhs(
    &mut self,
    input: &mut InputRef<'inp, '_, L, Ctx, Lang>,
  ) -> Result<PrattLHS<Op, Pre, Power>, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>
  where
    L: Lexer<'inp>,
    Ctx: ParseContext<'inp, L, Lang>,
  {
    self.parse_input(input)
  }
}

/// A trait for parsing right-hand sides in Pratt parsing: infix operators with precedence
/// levels and associativity, postfix operators with precedence levels, or the end of the
/// expression.
///
/// # The contract
///
/// **Invoked at any position, including exhaustion.** The driver does not pre-screen the
/// position before asking; where the expression ends is this parser's answer, so it is asked
/// with no input left just as it is asked mid-stream.
///
/// **Say [`End`](PrattRHS::End) when the expression does not continue here** — at exhaustion,
/// and on any token that is not an operator of this expression. The driver rolls back
/// whatever the deciding read consumed, so the token is left for the surrounding grammar.
///
/// **Consume what you report.** An [`Infix`](PrattRHS::Infix) or [`Postfix`](PrattRHS::Postfix)
/// report means "I have taken this operator": the next cycle must see fresh input. The typed
/// driver checks this the instant the report crosses back — before it recurses and before any
/// fold runs, since both of those can move input the report did not. A report the floor
/// **admitted** that consumed nothing is a grammar bug: the driver rolls **the cycle** back — not
/// the expression — and raises the end-of-RHS error
/// ([`UnexpectedEoRhs`](crate::error::UnexpectedEoRhs)) marked terminal, rather than folding a
/// phantom operator or ending the expression with a silent `Ok`, and a debug build additionally
/// trips an assertion naming this rule. That assertion is raised **after** the cycle rollback and
/// after the expression-scoped guard has committed, so the two profiles leave the surrounding
/// grammar the same input position and the same emission log — see the emission contract on
/// [`Pratt`] — and differ only in whether the violation arrives as a panic or as that error. Only
/// admitted reports are held to it — a report the floor declines is the [`End`](PrattRHS::End)
/// answer in another spelling, is rolled back, and may consume nothing.
///
/// **[`Adjacent`](PrattRHS::Adjacent) is exempt, and its obligation is discharged elsewhere.** A
/// zero-token continuation has no operator to have consumed, so there is nothing for the report
/// boundary to measure; the driver charges its **right operand** instead — once for this cycle,
/// once for the frames a descent would build — and refuses either way. That variant states the
/// rule in full, including the part a stateful classifier reaches.
///
/// **A classifier may hold state, and this trait's contract does not forbid it.** `parse_pratt_rhs`
/// is a parser you construct, so the power it reports may depend on what it has already seen; that
/// is how a mode flag is carried (see
/// [`Pratt::min_precedence`](crate::pratt::Pratt::min_precedence)), and it is legal. What follows
/// is that no property of the driver may rest on the powers being a fixed ladder written into the
/// grammar — the escalating classifier is a contract-valid one.
///
/// **A terminal stop is an `Err`, never an `End`.** A tripped scanner limit is not the end of
/// an expression; surfacing it as one lets a truncated view masquerade as a complete parse.
///
/// **A second same-power operator after a [`Neither`](PrattInfix::Neither) fold is not yours to
/// answer.** Report it as the ordinary [`Infix`](PrattRHS::Infix) it is; the driver holds the
/// chain latch and refuses it, restoring the deciding read and returning
/// [`NonAssociativeChain`](crate::error::NonAssociativeChain) — not terminal, so an explicit
/// [`recover`](crate::ParseInput::recover) may spend it. Answering [`End`](PrattRHS::End) instead
/// would hide the constraint: in a nested position the enclosing frame folds the operator by its
/// own rules and the chain re-associates across it with nothing left over to reject.
///
/// The offset that error carries is the position the driver **hands the input back at** — its own
/// restore target, which is the committed frontier this cycle started from and not a position
/// measured anywhere near your operator. An implementation that skips leading trivia tokens before
/// reading its operator (the CST-style shape, entirely permitted: this function holds the whole
/// [`InputRef`] and decides for itself where its operator begins) is therefore reported *before*
/// the skipped trivia; so is one whose operator is spelled with several tokens, and so is any
/// operator a whitespace skip or a reported lexer error sits in front of. The driver cannot do
/// better without running this function, and it must decide the repeat before it may. What the
/// offset always is, is the byte the input was left at — which is where a grammar that catches the
/// `Err`, or recovers with [`inplace_recover`](crate::ParseInput::inplace_recover), resumes;
/// [`recover`](crate::ParseInput::recover) and
/// [`skip_then_retry`](crate::ParseInput::skip_then_retry) roll back to their own attempt origin
/// first. See [`NonAssociativeChain`](crate::error::NonAssociativeChain) for the full statement.
///
/// ```
/// use tokora::pratt::{PrattInfix, PrattRHS, Precedenced};
///
/// # #[derive(Debug, PartialEq)] enum Tok { Plus, Semi }
/// fn classify(tok: Option<&Tok>) -> PrattRHS<(), (), (), (), i64> {
///   match tok {
///     Some(Tok::Plus) => PrattRHS::Infix(Precedenced::new(PrattInfix::Left(()), 1)),
///     // Not an operator of this expression, and end of input: the same answer.
///     Some(_) | None => PrattRHS::End,
///   }
/// }
///
/// assert!(matches!(classify(Some(&Tok::Plus)), PrattRHS::Infix(_)));
/// assert!(matches!(classify(Some(&Tok::Semi)), PrattRHS::End));
/// assert!(matches!(classify(None), PrattRHS::End));
/// ```
pub trait ParsePrattRHS<
  'inp,
  Power,
  LeftAssoc,
  RightAssoc,
  NeitherAssoc,
  Post,
  L,
  Ctx,
  Lang: ?Sized = (),
  Cmpl = Complete,
>
{
  /// Try to parse a pratt rhs from the lexer input, returning with its precedence level if successful.
  fn parse_pratt_rhs(
    &mut self,
    input: &mut InputRef<'inp, '_, L, Ctx, Lang, Cmpl>,
  ) -> Result<
    PrattRHS<LeftAssoc, RightAssoc, NeitherAssoc, Post, Power>,
    <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error,
  >
  where
    L: Lexer<'inp>,
    Ctx: ParseContext<'inp, L, Lang>,
    Cmpl: Completeness;
}

impl<'inp, P, Power, LeftAssoc, RightAssoc, NeitherAssoc, Post, L, Ctx, Lang: ?Sized>
  ParsePrattRHS<'inp, Power, LeftAssoc, RightAssoc, NeitherAssoc, Post, L, Ctx, Lang> for P
where
  L: Lexer<'inp>,
  Ctx: ParseContext<'inp, L, Lang>,
  P: ParseInput<'inp, L, PrattRHS<LeftAssoc, RightAssoc, NeitherAssoc, Post, Power>, Ctx, Lang>,
{
  #[inline(always)]
  fn parse_pratt_rhs(
    &mut self,
    input: &mut InputRef<'inp, '_, L, Ctx, Lang>,
  ) -> Result<
    PrattRHS<LeftAssoc, RightAssoc, NeitherAssoc, Post, Power>,
    <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error,
  >
  where
    L: Lexer<'inp>,
    Ctx: ParseContext<'inp, L, Lang>,
  {
    self.parse_input(input)
  }
}

/// A trait for postfix fold dispatch
pub trait PrattFoldPostfix<'inp, Power, Operator, L, O, Ctx, Lang: ?Sized = (), Cmpl = Complete> {
  /// Apply the postfix fold to the operand.
  fn fold_postfix(
    &mut self,
    input: &mut InputRef<'inp, '_, L, Ctx, Lang, Cmpl>,
    operand: O,
    operator: Precedenced<Operator, Power>,
  ) -> Result<O, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>
  where
    L: Lexer<'inp>,
    Ctx: ParseContext<'inp, L, Lang>,
    Cmpl: Completeness;
}

impl<'inp, P, Power, Operator, L, O, Ctx, Lang: ?Sized>
  PrattFoldPostfix<'inp, Power, Operator, L, O, Ctx, Lang> for P
where
  L: Lexer<'inp>,
  Ctx: ParseContext<'inp, L, Lang>,
  P: FnMut(
    &mut InputRef<'inp, '_, L, Ctx, Lang>,
    O,
    Precedenced<Operator, Power>,
  ) -> Result<O, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>,
{
  #[inline(always)]
  fn fold_postfix(
    &mut self,
    input: &mut InputRef<'inp, '_, L, Ctx, Lang>,
    operand: O,
    operator: Precedenced<Operator, Power>,
  ) -> Result<O, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>
  where
    L: Lexer<'inp>,
    Ctx: ParseContext<'inp, L, Lang>,
  {
    self(input, operand, operator)
  }
}

/// A trait for infix fold dispatch
///
/// # Diagnosing a chained comparison here, and the two things you must arrange first
///
/// `a < b < c` is well-formed to this driver whenever `<` is [`Left`](PrattInfix::Left), and
/// rustc diagnoses it in the parser rather than in the grammar. The fold is the right place to do
/// the same — [`NonAssociativeChain`](crate::error::NonAssociativeChain) carries a single `at`
/// offset and a two-more-offsets variant of it does not fit the driver's per-frame error budget,
/// so enriching that error is not the route. But the fold is not handed what such a diagnostic
/// needs, and this is the list of what it is missing rather than a claim that it has it:
///
/// * **no span for the operator being folded.** `operator` is a [`Precedenced`], which carries
///   the payload you chose and a power — nothing positional — and `input.span()` at fold time is
///   the committed frontier *past* the right operand. Put the span in the payload type; that is
///   legal, because payload types are yours, but it is an instruction and not a given.
/// * **no previous operator at all.** It has to be recovered from the shape of `left`, rustc's
///   way, which requires `O` to be a node you can inspect. **That excludes the `O = ()` CST
///   shape**, where the fold is handed nothing to look at — and CST-shaped grammars are what this
///   crate is built for. Such a grammar either gives up `O = ()` for a marker type carrying the
///   last comparison's power and span, or spells the comparison family
///   [`Neither`](PrattInfix::Neither) and takes the driver's own refusal instead.
pub trait PrattFoldInfix<
  'inp,
  Power,
  LeftAssoc,
  RightAssoc,
  NeitherAssoc,
  L,
  O,
  Ctx,
  Lang: ?Sized = (),
  Cmpl = Complete,
>
{
  /// Apply the infix fold to the operand.
  fn fold_infix(
    &mut self,
    input: &mut InputRef<'inp, '_, L, Ctx, Lang, Cmpl>,
    left: O,
    right: O,
    operator: Precedenced<PrattInfix<LeftAssoc, RightAssoc, NeitherAssoc>, Power>,
  ) -> Result<O, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>
  where
    L: Lexer<'inp>,
    Ctx: ParseContext<'inp, L, Lang>,
    Cmpl: Completeness;
}

impl<'inp, P, Power, LeftAssoc, RightAssoc, NeitherAssoc, L, O, Ctx, Lang: ?Sized>
  PrattFoldInfix<'inp, Power, LeftAssoc, RightAssoc, NeitherAssoc, L, O, Ctx, Lang> for P
where
  L: Lexer<'inp>,
  Ctx: ParseContext<'inp, L, Lang>,
  P: FnMut(
    &mut InputRef<'inp, '_, L, Ctx, Lang>,
    O,
    O,
    Precedenced<PrattInfix<LeftAssoc, RightAssoc, NeitherAssoc>, Power>,
  ) -> Result<O, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>,
{
  #[inline(always)]
  fn fold_infix(
    &mut self,
    input: &mut InputRef<'inp, '_, L, Ctx, Lang>,
    left: O,
    right: O,
    operator: Precedenced<PrattInfix<LeftAssoc, RightAssoc, NeitherAssoc>, Power>,
  ) -> Result<O, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>
  where
    L: Lexer<'inp>,
    Ctx: ParseContext<'inp, L, Lang>,
  {
    self(input, left, right, operator)
  }
}

/// A trait for prefix fold dispatch
pub trait PrattFoldPrefix<'inp, Power, Operator, L, O, Ctx, Lang: ?Sized = (), Cmpl = Complete> {
  /// Apply the prefix fold to the operand.
  fn fold_prefix(
    &mut self,
    input: &mut InputRef<'inp, '_, L, Ctx, Lang, Cmpl>,
    operand: O,
    operator: Precedenced<Operator, Power>,
  ) -> Result<O, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>
  where
    L: Lexer<'inp>,
    Ctx: ParseContext<'inp, L, Lang>,
    Cmpl: Completeness;
}

impl<'inp, P, Power, Operator, L, O, Ctx, Lang: ?Sized>
  PrattFoldPrefix<'inp, Power, Operator, L, O, Ctx, Lang> for P
where
  L: Lexer<'inp>,
  Ctx: ParseContext<'inp, L, Lang>,
  P: FnMut(
    &mut InputRef<'inp, '_, L, Ctx, Lang>,
    O,
    Precedenced<Operator, Power>,
  ) -> Result<O, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>,
{
  #[inline(always)]
  fn fold_prefix(
    &mut self,
    input: &mut InputRef<'inp, '_, L, Ctx, Lang>,
    operand: O,
    operator: Precedenced<Operator, Power>,
  ) -> Result<O, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>
  where
    L: Lexer<'inp>,
    Ctx: ParseContext<'inp, L, Lang>,
  {
    self(input, operand, operator)
  }
}

/// A trait for postfix fold dispatch
///
/// # The emitter's operations, not the emitter
///
/// The trailing parameter is an [`EmitterView`] rather than `&mut Ctx::Emitter`, for the reason
/// [`Decision`](crate::parse::Decision) gives: `&mut Ctx::Emitter` is itself an emitter, and a fold
/// handed one could install it as the context of a second parse over a foreign buffer. Every
/// emitting operation a fold could reach before, it reaches now under the same name.
pub trait PrattFoldTokenPostfix<'inp, Power, L, Ctx, Lang: ?Sized = ()> {
  /// Apply the postfix fold to the operand.
  fn fold_postfix(
    &mut self,
    operand: Spanned<L::Token, L::Span>,
    operator: Spanned<L::Token, L::Span>,
    emitter: EmitterView<'_, 'inp, L, Ctx::Emitter, Lang>,
  ) -> Result<Spanned<L::Token, L::Span>, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>
  where
    L: Lexer<'inp>,
    Ctx: ParseContext<'inp, L, Lang>;
}

impl<'inp, P, Power, L, Ctx, Lang: ?Sized> PrattFoldTokenPostfix<'inp, Power, L, Ctx, Lang> for P
where
  L: Lexer<'inp>,
  Ctx: ParseContext<'inp, L, Lang>,
  P: FnMut(
    Spanned<L::Token, L::Span>,
    Spanned<L::Token, L::Span>,
    EmitterView<'_, 'inp, L, Ctx::Emitter, Lang>,
  )
    -> Result<Spanned<L::Token, L::Span>, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>,
{
  #[inline(always)]
  fn fold_postfix(
    &mut self,
    operand: Spanned<L::Token, L::Span>,
    operator: Spanned<L::Token, L::Span>,
    emitter: EmitterView<'_, 'inp, L, Ctx::Emitter, Lang>,
  ) -> Result<Spanned<L::Token, L::Span>, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>
  where
    L: Lexer<'inp>,
    Ctx: ParseContext<'inp, L, Lang>,
  {
    self(operand, operator, emitter)
  }
}

/// A trait for infix fold dispatch
///
/// The trailing parameter is an [`EmitterView`] rather than `&mut Ctx::Emitter` — see
/// [`PrattFoldTokenPostfix`] for why.
pub trait PrattFoldTokenInfix<'inp, Power, L, Ctx, Lang: ?Sized = ()> {
  /// Apply the infix fold to the operand.
  fn fold_infix(
    &mut self,
    left: Spanned<L::Token, L::Span>,
    right: Spanned<L::Token, L::Span>,
    infix: Spanned<PrattInfix<L::Token, L::Token, L::Token>, L::Span>,
    emitter: EmitterView<'_, 'inp, L, Ctx::Emitter, Lang>,
  ) -> Result<Spanned<L::Token, L::Span>, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>
  where
    L: Lexer<'inp>,
    Ctx: ParseContext<'inp, L, Lang>;
}

impl<'inp, P, Power, L, Ctx, Lang: ?Sized> PrattFoldTokenInfix<'inp, Power, L, Ctx, Lang> for P
where
  L: Lexer<'inp>,
  Ctx: ParseContext<'inp, L, Lang>,
  P: FnMut(
    Spanned<L::Token, L::Span>,
    Spanned<L::Token, L::Span>,
    Spanned<PrattInfix<L::Token, L::Token, L::Token>, L::Span>,
    EmitterView<'_, 'inp, L, Ctx::Emitter, Lang>,
  )
    -> Result<Spanned<L::Token, L::Span>, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>,
{
  #[inline(always)]
  fn fold_infix(
    &mut self,
    left: Spanned<L::Token, L::Span>,
    right: Spanned<L::Token, L::Span>,
    infix: Spanned<PrattInfix<L::Token, L::Token, L::Token>, L::Span>,
    emitter: EmitterView<'_, 'inp, L, <Ctx>::Emitter, Lang>,
  ) -> Result<Spanned<L::Token, L::Span>, <<Ctx>::Emitter as Emitter<'inp, L, Lang>>::Error>
  where
    L: Lexer<'inp>,
    Ctx: ParseContext<'inp, L, Lang>,
  {
    self(left, right, infix, emitter)
  }
}

/// A trait for prefix fold dispatch
///
/// The trailing parameter is an [`EmitterView`] rather than `&mut Ctx::Emitter` — see
/// [`PrattFoldTokenPostfix`] for why.
pub trait PrattFoldTokenPrefix<'inp, Power, L, Ctx, Lang: ?Sized = ()> {
  /// Apply the prefix fold to the operand.
  fn fold_prefix(
    &mut self,
    operator: Spanned<L::Token, L::Span>,
    operand: Spanned<L::Token, L::Span>,
    emitter: EmitterView<'_, 'inp, L, Ctx::Emitter, Lang>,
  ) -> Result<Spanned<L::Token, L::Span>, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>
  where
    L: Lexer<'inp>,
    Ctx: ParseContext<'inp, L, Lang>;
}

impl<'inp, P, Power, L, Ctx, Lang: ?Sized> PrattFoldTokenPrefix<'inp, Power, L, Ctx, Lang> for P
where
  L: Lexer<'inp>,
  Ctx: ParseContext<'inp, L, Lang>,
  P: FnMut(
    Spanned<L::Token, L::Span>,
    Spanned<L::Token, L::Span>,
    EmitterView<'_, 'inp, L, Ctx::Emitter, Lang>,
  )
    -> Result<Spanned<L::Token, L::Span>, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>,
{
  #[inline(always)]
  fn fold_prefix(
    &mut self,
    operator: Spanned<L::Token, L::Span>,
    operand: Spanned<L::Token, L::Span>,
    emitter: EmitterView<'_, 'inp, L, Ctx::Emitter, Lang>,
  ) -> Result<Spanned<L::Token, L::Span>, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>
  where
    L: Lexer<'inp>,
    Ctx: ParseContext<'inp, L, Lang>,
  {
    self(operator, operand, emitter)
  }
}
