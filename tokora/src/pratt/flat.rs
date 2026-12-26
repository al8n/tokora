//! Expressions over a table, without the call stack.

use core::marker::PhantomData;

use super::{
  cst::{FlatCst, NoCst, WithCstKind},
  fold::FlatFold,
  mode::{Bare, Bounded, Checked, FlatMode, Open, Run},
  stack::{Fresh, Kept},
  table::PrattTable,
  *,
};
use crate::{
  alloc::Alloc,
  error::{NonAssociativeChain, UnexpectedEoLhs, UnexpectedEoRhs},
  problem::{NonAssociativeChainOf, UnexpectedEndOfLhsOf, UnexpectedEndOfRhsOf},
  repetition::FromAlloc,
};

#[cfg(all(test, feature = "std"))]
mod tests;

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
pub struct Flat<Expr: ?Sized, Power, Operand, Mode = Checked<Power>, Cst = NoCst> {
  operand: Operand,
  mode: Mode,
  cst: Cst,
  _table: PhantomData<fn() -> (*const Expr, Power)>,
}

crate::combinator::copied! {
  [Expr: ?Sized, Power, Operand, Mode, Cst] Flat<Expr, Power, Operand, Mode, Cst> {
    _table,
    operand: Operand,
    mode: Mode,
    cst: Cst
  }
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
/// - More pending operators than there is room for stop the parse with
///   [`Halt::Operators`](crate::Halt::Operators).
///
/// # Its stack
///
/// Each parse has a new one, which allocates nothing for four pending operators, and takes the memory
/// for more from the [context](Context::Alloc). A driver that is kept, and meets deeper texts again and
/// again, can be given one to keep with [`with_stack`](Flat::with_stack).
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
    cst: NoCst,
    _table: PhantomData,
  }
}

impl<Expr: ?Sized, Power, Operand, B, S, Cst>
  Flat<Expr, Power, Operand, Checked<Power, B, S>, Cst>
{
  /// An operator that binds more weakly ends the expression, and stays.
  #[inline]
  #[must_use]
  pub fn min_precedence(
    self,
    min_precedence: Power,
  ) -> Flat<Expr, Power, Operand, Checked<Power, Bounded, S>, Cst> {
    self.mode(|mode| mode.with_floor(min_precedence))
  }

  /// At most so many operators may be pending at once.
  ///
  /// In a build with neither `std` nor `alloc` they have no heap to wait on. Under
  /// [`folding`](Self::folding) each four of them lie in a piece of the call stack there, and there are 32
  /// if nothing is said: whoever raises that gives the text a call for each four operators.
  /// [`parse_into`](Self::parse_into) has room for 32, and more are not to be had by this. To both,
  /// [`with_stack`](Self::with_stack) lends a stack of a fixed size instead.
  #[inline]
  #[must_use]
  pub fn max_depth(
    self,
    max_depth: usize,
  ) -> Flat<Expr, Power, Operand, Checked<Power, Bounded, S>, Cst> {
    self.mode(|mode| mode.with_cap(max_depth))
  }

  /// Keeps the pending operators in `stack`, and the stack from parse to parse: a
  /// [`Stack`](crate::container::Stack) of [`PrattFrame`]s. An operator that finds no room there stops
  /// the parse with [`Halt::Operators`](crate::Halt::Operators), or with
  /// [`Halt::Memory`](crate::Halt::Memory) if the stack may be larger and there was no memory for
  /// it.
  ///
  /// What the stack holds is dropped by the first parse. [`folding`](Self::folding) keeps the
  /// [`Frame`](super::Frame)s of its values there, and [`parse_into`](Self::parse_into) bare ones.
  #[inline]
  #[must_use]
  pub fn with_stack<S2>(
    self,
    stack: S2,
  ) -> Flat<Expr, Power, Operand, Checked<Power, B, Kept<S2>>, Cst> {
    self.over(Kept(stack))
  }

  /// Takes the memory for the pending operators from `alloc`, and not from the
  /// [context](Context::Alloc). Only an expression that keeps more than four of them needs any.
  #[inline]
  #[must_use]
  #[allow(clippy::type_complexity)]
  pub fn stack_in<A: Alloc>(
    self,
    alloc: A,
  ) -> Flat<Expr, Power, Operand, Checked<Power, B, Fresh<FromAlloc<A>>>, Cst> {
    self.over(Fresh(FromAlloc(alloc)))
  }

  #[inline]
  pub(super) fn over<S2>(
    self,
    stack: S2,
  ) -> Flat<Expr, Power, Operand, Checked<Power, B, S2>, Cst> {
    self.mode(|mode| mode.with_stack(stack))
  }

  /// A parser that makes one expression of the whole, by the folds of [`pratt()`].
  #[inline]
  pub fn folding<Prefix, Infix, Postfix>(
    self,
    prefix: Prefix,
    infix: Infix,
    postfix: Postfix,
  ) -> FlatFold<Expr, Power, Operand, (Prefix, Infix, Postfix), S, Cst> {
    let folds = (prefix, infix, postfix);
    FlatFold::new(self.operand, folds, self.mode.into_parts(), self.cst)
  }
}

impl<Expr: ?Sized, Power, Operand, S, Cst>
  Flat<Expr, Power, Operand, Checked<Power, Open, S>, Cst>
{
  /// Without a look at precedences: the handler hears each operator that the table names, and what
  /// binds to what is the handler's to say. For a handler that has a stack of its own.
  #[inline]
  #[must_use]
  pub fn bare(self) -> Flat<Expr, Power, Operand, Bare, Cst> {
    self.mode(|_| Bare)
  }
}

impl<Expr: ?Sized, Power, Operand, Mode, Cst> Flat<Expr, Power, Operand, Mode, Cst> {
  #[inline]
  fn mode<M>(self, f: impl FnOnce(Mode) -> M) -> Flat<Expr, Power, Operand, M, Cst> {
    Flat {
      operand: self.operand,
      mode: f(self.mode),
      cst: self.cst,
      _table: PhantomData,
    }
  }

  /// The whole expression is one node of `kind`, also an operand alone. Trivia in front of it stay
  /// outside.
  #[inline]
  #[must_use]
  pub fn with_cst_kind(self, kind: u16) -> Flat<Expr, Power, Operand, Mode, WithCstKind> {
    Flat {
      operand: self.operand,
      mode: self.mode,
      cst: WithCstKind(kind),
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
      + From<NonAssociativeChainOf<'inp, C>>,
    Tok<'inp, C>: PrattToken<'inp, Expr, Power>,
    Power: PrattPower,
    Operand: TryParseInput<'inp, C>,
    H: PrattHandler<'inp, Power, Operand::Output, C> + ?Sized,
    Mode: FlatMode<Power, C::Alloc>,
    Cst: FlatCst<'inp, C>,
  {
    let Self {
      operand, mode, cst, ..
    } = self;
    cst.around(inp, |inp| {
      let mut run = mode.begin(inp.alloc());
      let out = Self::items(operand, &mut run, inp, handler);
      run.end();
      out
    })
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
      + From<NonAssociativeChainOf<'inp, C>>,
    Tok<'inp, C>: PrattToken<'inp, Expr, Power>,
    Power: PrattPower,
    Operand: TryParseInput<'inp, C>,
    H: PrattHandler<'inp, Power, Operand::Output, C> + ?Sized,
    R: Run<Power>,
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
    C::Error: From<UnexpectedEndOfLhsOf<'inp, C>> + From<UnexpectedEndOfRhsOf<'inp, C>>,
    Tok<'inp, C>: PrattToken<'inp, Expr, Power>,
    Power: PrattPower,
    Operand: TryParseInput<'inp, C>,
    H: PrattHandler<'inp, Power, Operand::Output, C> + ?Sized,
    R: Run<Power>,
  {
    let Some(kind) = inp.peek()? else {
      return Err(missing_operand(inp, run.missing()));
    };
    match inp.show(kind, |token| term_or_trivia::<_, Expr, Power>(token.data)) {
      (Term::Trivia, _) => {
        inp.take();
        Ok(())
      }
      (Term::Prefix, power) => {
        let operator = inp.take_token(kind);
        if let Err(why) = run.prefix(&power) {
          return Err(why.stop(inp));
        }
        handler.on_prefix(inp, Precedenced::new(operator, power))
      }
      (Term::Operand | Term::Other, _) => Err(missing_operand(inp, run.missing())),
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
    C::Error: From<UnexpectedEndOfRhsOf<'inp, C>> + From<NonAssociativeChainOf<'inp, C>>,
    Tok<'inp, C>: PrattToken<'inp, Expr, Power>,
    Power: PrattPower,
    Operand: TryParseInput<'inp, C>,
    H: PrattHandler<'inp, Power, Operand::Output, C> + ?Sized,
    R: Run<Power>,
  {
    loop {
      let Some(kind) = inp.peek()? else {
        return Ok(true);
      };
      let (sign, power) = inp.show(kind, |token| sign_or_trivia::<_, Expr, Power>(token.data));
      match sign {
        Sign::End => return Ok(true),
        Sign::Trivia => {
          inp.take();
          continue;
        }
        _ => {}
      }
      let rhs = sign.rhs(power);
      match run.admit(&rhs) {
        PrattOffer::Take => {}
        PrattOffer::Decline => return Ok(true),
        PrattOffer::Chain => return Err(chain(inp)),
        PrattOffer::Reduce => unreachable!("a mode reduces before it admits an operator"),
      }
      match rhs {
        PrattRHS::Infix(infix) => {
          let (how, power) = infix.into_components();
          let operator = inp.take_token(kind);
          if let Err(why) = run.infix(&how, &power) {
            return Err(why.stop(inp));
          }
          handler.on_infix(inp, Precedenced::new(sign.infix(operator), power))?;
          return Ok(false);
        }
        PrattRHS::Postfix(postfix) => {
          let power = postfix.into_precedence();
          let operator = inp.take_token(kind);
          run.postfix(&power);
          handler.on_postfix(inp, Precedenced::new(operator, power))?;
        }
        PrattRHS::Adjacent(_) => return Err(missing_operator(inp)),
        PrattRHS::End => return Ok(true),
      }
    }
  }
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
