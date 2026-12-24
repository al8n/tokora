//! Expressions over a table, without the call stack.

use core::marker::PhantomData;

use super::{
  fold::{FlatFold, Frame},
  table::{PrattTable, associated},
  *,
};
use crate::{
  Token as _,
  error::{NonAssociativeChain, PrattStackFull, UnexpectedEoLhs, UnexpectedEoRhs},
  next::problem::{
    NonAssociativeChainOf, PrattStackFullOf, UnexpectedEndOfLhsOf, UnexpectedEndOfRhsOf,
  },
  pratt::flat::mode::{ModeSteps, RunSteps},
};

pub use crate::pratt::flat::mode::{Bare, Bounded, Checked, FlatMode, Open};

/// An operator between two operands, as [`flat()`] gives it.
pub type SpelledInfix<'inp, C> = PrattInfix<Spelled<'inp, C>, Spelled<'inp, C>, Spelled<'inp, C>>;

/// Hears the items of an expression one by one, in the order of the text: see [`Flat::parse_into`].
///
/// `()` drops them.
pub trait PrattHandler<'inp, Power, O, C: Context<'inp>> {
  /// A prefix operator.
  fn on_prefix(
    &mut self,
    inp: &mut Input<'inp, C>,
    operator: Precedenced<Spelled<'inp, C>, Power>,
  ) -> PResult<'inp, (), C>;

  /// An operand.
  fn on_operand(&mut self, inp: &mut Input<'inp, C>, operand: O) -> PResult<'inp, (), C>;

  /// An operator between two operands.
  fn on_infix(
    &mut self,
    inp: &mut Input<'inp, C>,
    operator: Precedenced<SpelledInfix<'inp, C>, Power>,
  ) -> PResult<'inp, (), C>;

  /// A postfix operator.
  fn on_postfix(
    &mut self,
    inp: &mut Input<'inp, C>,
    operator: Precedenced<Spelled<'inp, C>, Power>,
  ) -> PResult<'inp, (), C>;
}

impl<'inp, Power, O, C: Context<'inp>> PrattHandler<'inp, Power, O, C> for () {
  #[inline(always)]
  fn on_prefix(
    &mut self,
    _: &mut Input<'inp, C>,
    _: Precedenced<Spelled<'inp, C>, Power>,
  ) -> PResult<'inp, (), C> {
    Ok(())
  }

  #[inline(always)]
  fn on_operand(&mut self, _: &mut Input<'inp, C>, _: O) -> PResult<'inp, (), C> {
    Ok(())
  }

  #[inline(always)]
  fn on_infix(
    &mut self,
    _: &mut Input<'inp, C>,
    _: Precedenced<SpelledInfix<'inp, C>, Power>,
  ) -> PResult<'inp, (), C> {
    Ok(())
  }

  #[inline(always)]
  fn on_postfix(
    &mut self,
    _: &mut Input<'inp, C>,
    _: Precedenced<Spelled<'inp, C>, Power>,
  ) -> PResult<'inp, (), C> {
    Ok(())
  }
}

impl<'inp, Power, O, C, H> PrattHandler<'inp, Power, O, C> for &mut H
where
  C: Context<'inp>,
  H: PrattHandler<'inp, Power, O, C> + ?Sized,
{
  #[inline(always)]
  fn on_prefix(
    &mut self,
    inp: &mut Input<'inp, C>,
    operator: Precedenced<Spelled<'inp, C>, Power>,
  ) -> PResult<'inp, (), C> {
    (**self).on_prefix(inp, operator)
  }

  #[inline(always)]
  fn on_operand(&mut self, inp: &mut Input<'inp, C>, operand: O) -> PResult<'inp, (), C> {
    (**self).on_operand(inp, operand)
  }

  #[inline(always)]
  fn on_infix(
    &mut self,
    inp: &mut Input<'inp, C>,
    operator: Precedenced<SpelledInfix<'inp, C>, Power>,
  ) -> PResult<'inp, (), C> {
    (**self).on_infix(inp, operator)
  }

  #[inline(always)]
  fn on_postfix(
    &mut self,
    inp: &mut Input<'inp, C>,
    operator: Precedenced<Spelled<'inp, C>, Power>,
  ) -> PResult<'inp, (), C> {
    (**self).on_postfix(inp, operator)
  }
}

/// See [`flat()`].
#[derive(Debug)]
pub struct Flat<Expr: ?Sized, Power, Operand, Mode = Checked<Power>> {
  operand: Operand,
  mode: Mode,
  _table: PhantomData<fn() -> (*const Expr, Power)>,
}

/// An expression over `table`, with `operand` for its operands, that needs no call stack: however
/// deeply a text nests its operators, they wait on a stack of their own.
///
/// It is no parser yet. [`Flat::folding`] makes one that folds as [`pratt()`] does, and
/// [`Flat::parse_into`] hands the items one by one to a [`PrattHandler`].
///
/// Trivia between the items, and behind the last one, is taken.
///
/// - An infix operator without its right operand is the error [`UnexpectedEoRhs`]; no operand at
///   all, or none behind a prefix operator, is [`UnexpectedEoLhs`].
/// - Two operators that do not associate, side by side and of one precedence, are the error
///   [`NonAssociativeChain`].
/// - More pending operators than there is room for are the error [`PrattStackFull`].
#[inline]
pub fn flat<Expr, Power, Operand>(
  table: PrattTable<Expr, Power>,
  operand: Operand,
) -> Flat<Expr, Power, Operand>
where
  Expr: ?Sized,
  Power: PrattPower,
{
  let _ = table;
  Flat {
    operand,
    mode: Checked::new(),
    _table: PhantomData,
  }
}

impl<Expr: ?Sized, Power, Operand, B> Flat<Expr, Power, Operand, Checked<Power, B>> {
  /// An operator that binds more weakly ends the expression, and stays.
  #[inline]
  #[must_use]
  pub fn min_precedence(
    self,
    min_precedence: Power,
  ) -> Flat<Expr, Power, Operand, Checked<Power, Bounded>> {
    self.mode(|mode| mode.with_floor(min_precedence))
  }

  /// At most so many operators may be pending at once.
  #[inline]
  #[must_use]
  pub fn max_depth(self, max_depth: usize) -> Flat<Expr, Power, Operand, Checked<Power, Bounded>> {
    self.mode(|mode| mode.with_cap(max_depth))
  }

  /// A parser that makes one expression of the whole, by the folds of [`pratt()`].
  #[inline]
  pub fn folding<'inp, C, Prefix, Infix, Postfix>(
    self,
    prefix: Prefix,
    infix: Infix,
    postfix: Postfix,
  ) -> FlatFold<
    Expr,
    Power,
    Operand,
    (Prefix, Infix, Postfix),
    DefaultPrattStack<Frame<'inp, C, Operand::Output, Power>>,
    C,
  >
  where
    C: Context<'inp>,
    Operand: TryParseInput<'inp, C>,
  {
    let bounds = self.mode.into_bounds();
    FlatFold::new(
      self.operand,
      (prefix, infix, postfix),
      bounds,
      PrattStack::new(),
    )
  }
}

impl<Expr: ?Sized, Power, Operand> Flat<Expr, Power, Operand, Checked<Power, Open>> {
  /// Without a look at precedences: the handler hears each operator that the table names, and what
  /// binds to what is the handler's to say. For a handler that has a stack of its own.
  #[inline]
  #[must_use]
  pub fn bare(self) -> Flat<Expr, Power, Operand, Bare> {
    self.mode(|_| Bare)
  }
}

impl<Expr: ?Sized, Power, Operand, Mode> Flat<Expr, Power, Operand, Mode> {
  #[inline]
  fn mode<M>(self, f: impl FnOnce(Mode) -> M) -> Flat<Expr, Power, Operand, M> {
    Flat {
      operand: self.operand,
      mode: f(self.mode),
      _table: PhantomData,
    }
  }

  /// Reads one expression, and hands its items to `handler` in the order of the text. An item that
  /// may not stand where it does is an error before the handler hears of it.
  #[inline]
  pub fn parse_into<'inp, C, H>(
    &mut self,
    inp: &mut Input<'inp, C>,
    handler: &mut H,
  ) -> PResult<'inp, (), C>
  where
    C: Context<'inp>,
    C::Error: From<UnexpectedEndOfLhsOf<'inp, C>>
      + From<UnexpectedEndOfRhsOf<'inp, C>>
      + From<NonAssociativeChainOf<'inp, C>>
      + From<PrattStackFullOf<'inp, C>>,
    Tok<'inp, C>: PrattToken<'inp, Expr, Power>,
    Operand: TryParseInput<'inp, C>,
    H: PrattHandler<'inp, Power, Operand::Output, C> + ?Sized,
    Mode: FlatMode<Power>,
  {
    let mut run = <Mode as ModeSteps<Power>>::begin(&mut self.mode);
    let out = Self::items(&mut self.operand, &mut run, inp, handler);
    run.end();
    out
  }

  #[cfg_attr(not(tokora_unoptimized), inline(always))]
  fn items<'inp, C, H, R>(
    operand: &mut Operand,
    run: &mut R,
    inp: &mut Input<'inp, C>,
    handler: &mut H,
  ) -> PResult<'inp, (), C>
  where
    C: Context<'inp>,
    C::Error: From<UnexpectedEndOfLhsOf<'inp, C>>
      + From<UnexpectedEndOfRhsOf<'inp, C>>
      + From<NonAssociativeChainOf<'inp, C>>
      + From<PrattStackFullOf<'inp, C>>,
    Tok<'inp, C>: PrattToken<'inp, Expr, Power>,
    Operand: TryParseInput<'inp, C>,
    H: PrattHandler<'inp, Power, Operand::Output, C> + ?Sized,
    R: RunSteps<Power>,
  {
    loop {
      match operand.try_parse_input(inp)? {
        ParseAttempt::Accept(value) => {
          run.operand();
          handler.on_operand(inp, value)?;
          if Self::operators(run, inp, handler)? {
            return Ok(());
          }
        }
        ParseAttempt::Decline => Self::no_operand(run, inp, handler)?,
      }
    }
  }

  /// The operand declined: trivia, or a prefix operator, or a mistake.
  #[cfg_attr(not(tokora_unoptimized), inline(always))]
  fn no_operand<'inp, C, H, R>(
    run: &mut R,
    inp: &mut Input<'inp, C>,
    handler: &mut H,
  ) -> PResult<'inp, (), C>
  where
    C: Context<'inp>,
    C::Error: From<UnexpectedEndOfLhsOf<'inp, C>>
      + From<UnexpectedEndOfRhsOf<'inp, C>>
      + From<PrattStackFullOf<'inp, C>>,
    Tok<'inp, C>: PrattToken<'inp, Expr, Power>,
    Operand: TryParseInput<'inp, C>,
    H: PrattHandler<'inp, Power, Operand::Output, C> + ?Sized,
    R: RunSteps<Power>,
  {
    match prefix_or_trivia(inp)? {
      Some((None, _)) => Ok(()),
      Some((Some(power), operator)) => {
        if let Err(bound) = run.prefix(&power) {
          return Err(stack_full(inp, bound));
        }
        handler.on_prefix(inp, Precedenced::new(operator, power))
      }
      None => Err(missing_operand(inp, run.missing())),
    }
  }

  /// The operators behind an operand: `false` if one of them wants another operand, `true` if the
  /// expression ends.
  #[cfg_attr(not(tokora_unoptimized), inline(always))]
  fn operators<'inp, C, H, R>(
    run: &mut R,
    inp: &mut Input<'inp, C>,
    handler: &mut H,
  ) -> PResult<'inp, bool, C>
  where
    C: Context<'inp>,
    C::Error: From<UnexpectedEndOfRhsOf<'inp, C>>
      + From<NonAssociativeChainOf<'inp, C>>
      + From<PrattStackFullOf<'inp, C>>,
    Tok<'inp, C>: PrattToken<'inp, Expr, Power>,
    Operand: TryParseInput<'inp, C>,
    H: PrattHandler<'inp, Power, Operand::Output, C> + ?Sized,
    R: RunSteps<Power>,
  {
    loop {
      let mut ending = Ending::Here;
      let head = inp.try_expect_map(|token| {
        if token.data.is_trivia() {
          return Some(Behind::Trivia);
        }
        let rhs = token.data.try_pratt_rhs()?;
        if matches!(rhs, PrattRHS::End) {
          return None;
        }
        match (run.admit(&rhs), rhs) {
          (PrattOffer::Take, PrattRHS::Infix(infix)) => {
            let (how, power) = infix.into_components();
            Some(Behind::Infix(how, power))
          }
          (PrattOffer::Take, PrattRHS::Postfix(postfix)) => {
            Some(Behind::Postfix(postfix.into_precedence()))
          }
          // No operator is written here, so none can be one too many.
          (PrattOffer::Take | PrattOffer::Chain, PrattRHS::Adjacent(_)) => {
            ending = Ending::Adjacent;
            None
          }
          (PrattOffer::Chain, _) => {
            ending = Ending::Chain;
            None
          }
          (PrattOffer::Decline, _) | (_, PrattRHS::End) => None,
          (PrattOffer::Reduce, _) => unreachable!("a mode reduces before it admits an operator"),
        }
      })?;
      match head {
        Some((Behind::Trivia, _)) => {}
        Some((Behind::Infix(how, power), operator)) => {
          if let Err(bound) = run.infix(&how, &power) {
            return Err(stack_full(inp, bound));
          }
          let operator = Precedenced::new(associated(how, operator), power);
          handler.on_infix(inp, operator)?;
          return Ok(false);
        }
        Some((Behind::Postfix(power), operator)) => {
          run.postfix(&power);
          handler.on_postfix(inp, Precedenced::new(operator, power))?;
        }
        None => {
          return match ending {
            Ending::Here => Ok(true),
            Ending::Chain => Err(chain(inp)),
            Ending::Adjacent => Err(missing_operator(inp)),
          };
        }
      }
    }
  }
}

/// What stands behind an operand and belongs to the expression.
pub(super) enum Behind<Power> {
  Trivia,
  Infix(PrattInfix<(), (), ()>, Power),
  Postfix(Power),
}

/// What ends the operators behind an operand.
enum Ending {
  Here,
  Chain,
  Adjacent,
}

/// Trivia is `Some(None)`, a prefix operator of the table comes with its precedence.
type Prefixed<'inp, C, Power> = Option<(Option<Power>, Spelled<'inp, C>)>;

/// Takes the next token, if it is trivia or a prefix operator.
#[inline(always)]
pub(super) fn prefix_or_trivia<'inp, C, Expr, Power>(
  inp: &mut Input<'inp, C>,
) -> PResult<'inp, Prefixed<'inp, C, Power>, C>
where
  C: Context<'inp>,
  Expr: ?Sized,
  Tok<'inp, C>: PrattToken<'inp, Expr, Power>,
{
  inp.try_expect_map(|token| {
    if token.data.is_trivia() {
      return Some(None);
    }
    match token.data.try_pratt_lhs() {
      Some(PrattLHS::Prefix(prefix)) => Some(Some(prefix.into_precedence())),
      _ => None,
    }
  })
}

/// There is no operand where one has to stand: on the right of an infix operator, or in front.
#[cold]
pub(super) fn missing_operand<'inp, C>(
  inp: &Input<'inp, C>,
  infix_waits: bool,
) -> FailureOf<'inp, C>
where
  C: Context<'inp>,
  C::Error: From<UnexpectedEndOfLhsOf<'inp, C>> + From<UnexpectedEndOfRhsOf<'inp, C>>,
{
  if infix_waits {
    return missing_operator(inp);
  }
  Failure::new::<UnexpectedEndOfLhsOf<'inp, C>>(UnexpectedEoLhs::eolhs_of(inp.offset()))
}

/// Two operands side by side, over a table whose operators are all written.
#[cold]
pub(super) fn missing_operator<'inp, C>(inp: &Input<'inp, C>) -> FailureOf<'inp, C>
where
  C: Context<'inp>,
  C::Error: From<UnexpectedEndOfRhsOf<'inp, C>>,
{
  Failure::new::<UnexpectedEndOfRhsOf<'inp, C>>(UnexpectedEoRhs::eorhs_of(inp.offset()))
}

/// Two operators side by side that do not associate.
#[cold]
#[inline(never)]
pub(super) fn chain<'inp, C>(inp: &Input<'inp, C>) -> FailureOf<'inp, C>
where
  C: Context<'inp>,
  C::Error: From<NonAssociativeChainOf<'inp, C>>,
{
  Failure::new::<NonAssociativeChainOf<'inp, C>>(NonAssociativeChain::of(inp.offset()))
}

/// There is no room for one more pending operator.
#[cold]
pub(super) fn stack_full<'inp, C>(inp: &Input<'inp, C>, bound: usize) -> FailureOf<'inp, C>
where
  C: Context<'inp>,
  C::Error: From<PrattStackFullOf<'inp, C>>,
{
  Failure::new::<PrattStackFullOf<'inp, C>>(PrattStackFull::of(inp.offset(), bound))
}
