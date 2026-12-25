//! [`flat()`] with the folds of [`pratt()`].

use core::marker::PhantomData;

use hybrid_arraydeque::{ArraySize, typenum::U4};

use super::{
  cst::{FlatCst, NoCst},
  flat::{chain, missing_operand, missing_operator},
  *,
};
#[cfg(any(test, not(any(feature = "std", feature = "alloc"))))]
use crate::pratt::segment::Segment;
use crate::{
  container::Stack,
  next::{
    input::HeadMark,
    problem::{NonAssociativeChainOf, UnexpectedEndOfLhsOf, UnexpectedEndOfRhsOf},
  },
  pratt::resolve::{Closed, ResolverState},
};

#[cfg(test)]
mod segments;
#[cfg(test)]
mod tests;

/// Without an allocator, the stack that [`Flat::folding`] brings holds so many operators at most,
/// and what it has no room for lies on the call stack.
///
/// [`Flat::folding`]: super::Flat::folding
#[cfg(not(any(feature = "std", feature = "alloc")))]
const GROWN_CAP: usize = 32;

#[cfg(not(any(feature = "std", feature = "alloc")))]
const _: () = assert!(GROWN_CAP == crate::state::RecursionLimiter::PARSE_DEFAULT_DEPTH);

/// A pending operator of an expression over tokens.
pub type Frame<'inp, C, O, Power> =
  PrattFrame<O, Spelled<'inp, C>, Spelled<'inp, C>, Spelled<'inp, C>, Spelled<'inp, C>, Power>;

type Machine<'inp, C, O, Power, St> = PrattResolver<
  O,
  Spelled<'inp, C>,
  Spelled<'inp, C>,
  Spelled<'inp, C>,
  Spelled<'inp, C>,
  Spelled<'inp, C>,
  Power,
  St,
>;

type State<'inp, C, O, Power> = ResolverState<
  O,
  Spelled<'inp, C>,
  Spelled<'inp, C>,
  Spelled<'inp, C>,
  Spelled<'inp, C>,
  Spelled<'inp, C>,
  Power,
>;

/// Where the pending operators of an expression wait: on a [`Fresh`] stack, or on one that is
/// [`Kept`].
pub trait PrattStorage<T>: Sealed<T> {
  /// The stack of one parse.
  #[doc(hidden)]
  type Held<'a>: Stack<T>
  where
    Self: 'a;

  /// The stack for the parse that begins.
  #[doc(hidden)]
  fn hold(&mut self) -> Self::Held<'_>;
}

mod sealed {
  pub trait Sealed<T> {}
}
use sealed::Sealed;

/// A new stack for each parse. The first operators of it lie in the parser's own frame, and only a
/// text that nests more of them allocates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Fresh;

impl<T> Sealed<T> for Fresh {}

impl<T> PrattStorage<T> for Fresh {
  type Held<'a> = DefaultPrattStack<T>;

  #[inline(always)]
  fn hold(&mut self) -> DefaultPrattStack<T> {
    PrattStack::new()
  }
}

/// A [`Stack`] of the caller's, which is kept from parse to parse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Kept<S>(S);

impl<T, S: Stack<T>> Sealed<T> for Kept<S> {}

impl<T, S: Stack<T>> PrattStorage<T> for Kept<S> {
  type Held<'a>
    = &'a mut S
  where
    S: 'a;

  #[inline(always)]
  fn hold(&mut self) -> &mut S {
    &mut self.0
  }
}

/// A parser that folds an expression without the call stack. See [`Flat::folding`](super::Flat::folding).
pub struct FlatFold<Expr: ?Sized, Power, Operand, Folds, S = Fresh, Cst = NoCst> {
  operand: Operand,
  folds: Folds,
  cst: Cst,
  floor: Power,
  cap: Option<usize>,
  stack: S,
  /// Do operators without room in `stack` go onto the call stack? Only if the stack is ours.
  #[cfg(any(test, not(any(feature = "std", feature = "alloc"))))]
  grows: bool,
  #[cfg(test)]
  growth: Growth,
  _table: PhantomData<fn() -> *const Expr>,
}

impl<Expr: ?Sized, Power, Operand, Folds, Cst> FlatFold<Expr, Power, Operand, Folds, Fresh, Cst> {
  #[inline]
  pub(super) fn new(
    operand: Operand,
    folds: Folds,
    (floor, cap): (Power, Option<usize>),
    cst: Cst,
  ) -> Self {
    Self {
      operand,
      folds,
      cst,
      floor,
      cap,
      stack: Fresh,
      #[cfg(any(test, not(any(feature = "std", feature = "alloc"))))]
      grows: true,
      #[cfg(test)]
      growth: Growth::default(),
      _table: PhantomData,
    }
  }
}

impl<Expr: ?Sized, Power, Operand, Folds, S, Cst> FlatFold<Expr, Power, Operand, Folds, S, Cst> {
  /// Keeps the pending operators in `stack`, and the stack from parse to parse. An operator that finds
  /// no room there stops the parse with [`Halt::Operators`](crate::next::Halt::Operators).
  ///
  /// What the stack holds is dropped by the first parse.
  #[must_use]
  #[inline]
  pub fn with_stack<S2>(self, stack: S2) -> FlatFold<Expr, Power, Operand, Folds, Kept<S2>, Cst> {
    FlatFold {
      operand: self.operand,
      folds: self.folds,
      cst: self.cst,
      floor: self.floor,
      cap: self.cap,
      stack: Kept(stack),
      #[cfg(any(test, not(any(feature = "std", feature = "alloc"))))]
      grows: false,
      #[cfg(test)]
      growth: self.growth,
      _table: PhantomData,
    }
  }
}

impl<'inp, C, Expr, Power, Operand, Prefix, Infix, Postfix, S, Cst> ParseInput<'inp, C>
  for FlatFold<Expr, Power, Operand, (Prefix, Infix, Postfix), S, Cst>
where
  C: Context<'inp>,
  C::Error: From<UnexpectedEndOfLhsOf<'inp, C>>
    + From<UnexpectedEndOfRhsOf<'inp, C>>
    + From<NonAssociativeChainOf<'inp, C>>,
  Expr: ?Sized,
  Tok<'inp, C>: PrattToken<'inp, Expr, Power>,
  Power: PrattPower,
  Operand: TryParseInput<'inp, C>,
  Prefix: PrattFoldPrefix<'inp, Power, Spelled<'inp, C>, Operand::Output, C>,
  Infix: PrattFoldInfix<
      'inp,
      Power,
      Spelled<'inp, C>,
      Spelled<'inp, C>,
      Spelled<'inp, C>,
      Operand::Output,
      C,
    >,
  Postfix: PrattFoldPostfix<'inp, Power, Spelled<'inp, C>, Operand::Output, C>,
  S: PrattStorage<Frame<'inp, C, Operand::Output, Power>>,
  Cst: FlatCst<'inp, C>,
{
  type Output = Operand::Output;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Operand::Output, C> {
    let node = self.cst.open(inp)?;
    let out = self.parse_at::<U4, C>(inp);
    self.cst.close(node, out.is_ok(), inp);
    out
  }
}

/// Empties a stack when it goes, also when a frame panics while it is dropped.
struct Emptied<'s, S: Stack<T>, T> {
  stack: &'s mut S,
  _frames: PhantomData<fn() -> T>,
}

impl<S: Stack<T>, T> Drop for Emptied<'_, S, T> {
  fn drop(&mut self) {
    let mut rest = Rest {
      stack: &mut *self.stack,
      _frames: PhantomData,
    };
    rest.drain();
  }
}

/// What a panic left in the stack.
struct Rest<'s, S: Stack<T>, T> {
  stack: &'s mut S,
  _frames: PhantomData<fn() -> T>,
}

impl<S: Stack<T>, T> Rest<'_, S, T> {
  #[inline]
  fn drain(&mut self) {
    for _ in 0..self.stack.len() {
      if self.stack.pop().is_none() {
        break;
      }
    }
  }
}

impl<S: Stack<T>, T> Drop for Rest<'_, S, T> {
  fn drop(&mut self) {
    self.drain();
  }
}

/// How the loop over one stack ends.
#[cfg_attr(
  not(any(test, not(any(feature = "std", feature = "alloc")))),
  allow(dead_code)
)]
enum Exit<V, State, Offset, Power> {
  Done(V),
  /// The stack is empty, and there is another one below it.
  Drained(State, Seen<Offset, Power>),
}

/// The head, as the last look at it found it: no operator that is taken now. Until it changes,
/// nobody has to ask it again what it is.
struct Seen<Offset, Power> {
  head: Option<HeadMark<Offset>>,
  sign: Sign,
  power: Power,
}

impl<Offset, Power: PrattPower> Seen<Offset, Power> {
  /// Nothing was looked at yet.
  #[inline(always)]
  fn nothing() -> Self {
    Self {
      head: None,
      sign: Sign::End,
      power: Power::default(),
    }
  }
}

/// The operator that found no room.
#[cfg(any(test, not(any(feature = "std", feature = "alloc"))))]
enum Refused<T, Power> {
  Prefix(Precedenced<T, Power>),
  Infix(Precedenced<PrattInfix<T, T, T>, Power>),
}

struct Steps<'r, Operand, Folds, K> {
  operand: &'r mut Operand,
  folds: &'r mut Folds,
  #[cfg(any(test, not(any(feature = "std", feature = "alloc"))))]
  cap: usize,
  #[cfg(any(test, not(any(feature = "std", feature = "alloc"))))]
  grows: bool,
  #[cfg(test)]
  growth: &'r mut Growth,
  _segment: PhantomData<fn() -> K>,
}

#[cfg(test)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Growth {
  /// How many segments were laid over the stack, how many went again, how many lie there now, and
  /// how many did at most.
  grown: usize,
  returned: usize,
  above: usize,
  deepest: usize,
}

impl<Expr, Power, Operand, Prefix, Infix, Postfix, S, Cst>
  FlatFold<Expr, Power, Operand, (Prefix, Infix, Postfix), S, Cst>
where
  Expr: ?Sized,
  Power: PrattPower,
{
  #[inline]
  fn parse_at<'inp, K, C>(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Operand::Output, C>
  where
    K: ArraySize,
    C: Context<'inp>,
    C::Error: From<UnexpectedEndOfLhsOf<'inp, C>>
      + From<UnexpectedEndOfRhsOf<'inp, C>>
      + From<NonAssociativeChainOf<'inp, C>>,
    Tok<'inp, C>: PrattToken<'inp, Expr, Power>,
    Operand: TryParseInput<'inp, C>,
    Prefix: PrattFoldPrefix<'inp, Power, Spelled<'inp, C>, Operand::Output, C>,
    Infix: PrattFoldInfix<
        'inp,
        Power,
        Spelled<'inp, C>,
        Spelled<'inp, C>,
        Spelled<'inp, C>,
        Operand::Output,
        C,
      >,
    Postfix: PrattFoldPostfix<'inp, Power, Spelled<'inp, C>, Operand::Output, C>,
    S: PrattStorage<Frame<'inp, C, Operand::Output, Power>>,
  {
    let mut held = self.stack.hold();
    let stack = Emptied {
      stack: &mut held,
      _frames: PhantomData,
    };
    #[cfg(not(any(feature = "std", feature = "alloc")))]
    let unset = if self.grows { GROWN_CAP } else { usize::MAX };
    #[cfg(any(feature = "std", feature = "alloc"))]
    let unset = usize::MAX;
    let cap = self.cap.unwrap_or(unset);
    #[cfg(test)]
    {
      self.growth.above = 0;
    }
    let mut steps = Steps {
      operand: &mut self.operand,
      folds: &mut self.folds,
      #[cfg(any(test, not(any(feature = "std", feature = "alloc"))))]
      cap,
      #[cfg(any(test, not(any(feature = "std", feature = "alloc"))))]
      grows: self.grows,
      #[cfg(test)]
      growth: &mut self.growth,
      _segment: PhantomData::<fn() -> K>,
    };
    let machine =
      PrattResolver::with_stack_and_floor(&mut *stack.stack, &self.floor).max_depth(cap);
    match Self::run::<_, false, _, _>(machine, &mut steps, inp)? {
      Exit::Done(value) => Ok(value),
      Exit::Drained(..) => unreachable!("nothing lies below the driver's own stack"),
    }
  }

  /// The loop over one stack. With `UPPER` there is another stack below it, and the loop ends when
  /// its own is empty.
  #[inline]
  fn run<'inp, St, const UPPER: bool, K, C>(
    mut machine: Machine<'inp, C, Operand::Output, Power, St>,
    steps: &mut Steps<'_, Operand, (Prefix, Infix, Postfix), K>,
    inp: &mut Input<'inp, C>,
  ) -> PResult<
    'inp,
    Exit<Operand::Output, State<'inp, C, Operand::Output, Power>, Offset<'inp, C>, Power>,
    C,
  >
  where
    K: ArraySize,
    C: Context<'inp>,
    C::Error: From<UnexpectedEndOfLhsOf<'inp, C>>
      + From<UnexpectedEndOfRhsOf<'inp, C>>
      + From<NonAssociativeChainOf<'inp, C>>,
    Tok<'inp, C>: PrattToken<'inp, Expr, Power>,
    Operand: TryParseInput<'inp, C>,
    Prefix: PrattFoldPrefix<'inp, Power, Spelled<'inp, C>, Operand::Output, C>,
    Infix: PrattFoldInfix<
        'inp,
        Power,
        Spelled<'inp, C>,
        Spelled<'inp, C>,
        Spelled<'inp, C>,
        Operand::Output,
        C,
      >,
    Postfix: PrattFoldPostfix<'inp, Power, Spelled<'inp, C>, Operand::Output, C>,
    St: Stack<Frame<'inp, C, Operand::Output, Power>>,
  {
    let Seen {
      mut head,
      sign: mut seen,
      mut power,
    } = Seen::<Offset<'inp, C>, Power>::nothing();
    loop {
      // An operand, with the prefix operators in front of it.
      loop {
        if let ParseAttempt::Accept(value) = steps.operand.try_parse_input(inp)? {
          machine.put_operand(value);
          break;
        }
        let kind = inp.peek()?;
        let (term, prefix) = match kind {
          Some(kind) => inp.show(kind, |token| term_or_trivia::<_, Expr, Power>(token.data))?,
          None => (Term::Other, Power::default()),
        };
        match (term, kind) {
          (Term::Trivia, _) => drop(inp.take()),
          (Term::Prefix, Some(kind)) => {
            let operator = Precedenced::new(inp.take_token(kind)?, prefix);
            if let Err(operator) = machine.push_prefix(operator) {
              #[cfg(any(test, not(any(feature = "std", feature = "alloc"))))]
              {
                if steps.grows && machine.depth() < steps.cap {
                  let (state, mut storage) = machine.into_parts();
                  let refused = Refused::Prefix(operator);
                  let (state, back) = Self::grow(state, &mut storage, refused, steps, inp)?;
                  machine = PrattResolver::from_parts(state, storage);
                  (head, seen, power) = (back.head, back.sign, back.power);
                  break;
                }
              }
              drop(operator);
              return Err(inp.too_many_operators(machine.depth()));
            }
          }
          _ => {
            let infix_waits = matches!(machine.retract(), Some(PrattPending::Infix(_)));
            return Err(missing_operand(inp, infix_waits));
          }
        }
      }
      // What stands behind the operand: an operator is pushed, or what waits is folded.
      loop {
        if UPPER && machine.storage().is_empty() {
          #[cfg(test)]
          {
            steps.growth.returned += 1;
            steps.growth.above -= 1;
          }
          let seen = Seen {
            head,
            sign: seen,
            power,
          };
          return Ok(Exit::Drained(machine.into_parts().0, seen));
        }
        let same = matches!(&head, Some(head) if inp.is_same_head(head));
        if !same {
          (seen, power) = match inp.peek()? {
            Some(kind) => inp.show(kind, |token| sign_or_trivia::<_, Expr, Power>(token.data))?,
            None => (Sign::End, Power::default()),
          };
        }
        match seen {
          Sign::End => {}
          Sign::Trivia => {
            inp.take();
            continue;
          }
          sign => {
            let rhs = sign.rhs(power);
            let offer = machine.offer(&rhs);
            power = match rhs {
              PrattRHS::Infix(infix) => infix.into_precedence(),
              PrattRHS::Postfix(postfix) => postfix.into_precedence(),
              PrattRHS::Adjacent(adjacent) => adjacent.into_precedence(),
              PrattRHS::End => Power::default(),
            };
            match (offer, inp.peek()?) {
              (PrattOffer::Chain, _) => return Err(chain(inp)),
              (PrattOffer::Take, _) if sign == Sign::Adjacent => return Err(missing_operator(inp)),
              (PrattOffer::Take, Some(kind)) => {
                let token = inp.take_token(kind)?;
                let binds = core::mem::take(&mut power);
                if sign == Sign::Postfix {
                  let (operand, operator) = machine
                    .take_postfix(Precedenced::new(token, binds))
                    .into_components();
                  let value = steps.folds.2.fold_postfix(inp, operand, operator)?;
                  machine.put_reduced(value);
                  continue;
                }
                let operator = Precedenced::new(sign.infix(token), binds);
                if let Err(operator) = machine.push_infix(operator) {
                  #[cfg(any(test, not(any(feature = "std", feature = "alloc"))))]
                  {
                    if steps.grows && machine.depth() < steps.cap {
                      let (state, mut storage) = machine.into_parts();
                      let refused = Refused::Infix(operator);
                      let (state, back) = Self::grow(state, &mut storage, refused, steps, inp)?;
                      machine = PrattResolver::from_parts(state, storage);
                      (head, seen, power) = (back.head, back.sign, back.power);
                      continue;
                    }
                  }
                  drop(operator);
                  return Err(inp.too_many_operators(machine.depth()));
                }
                break;
              }
              _ => {}
            }
          }
        }
        if !same {
          head = Some(inp.mark_head()?);
        }
        let value = match machine.close_and_reduce() {
          Closed::Prefix(reduction) => {
            let (operand, operator) = reduction.into_components();
            steps.folds.0.fold_prefix(inp, operand, operator)?
          }
          Closed::Infix(reduction) => {
            let (left, right, operator) = reduction.into_components();
            steps.folds.1.fold_infix(inp, left, right, operator)?
          }
          Closed::Done(value) => return Ok(Exit::Done(value)),
        };
        machine.put_reduced(value);
      }
    }
  }

  /// Lays a segment of the call stack over a full stack, and goes on there until it is empty again.
  #[cfg(any(test, not(any(feature = "std", feature = "alloc"))))]
  #[inline(never)]
  #[allow(clippy::type_complexity)]
  fn grow<'inp, St, K, C>(
    state: State<'inp, C, Operand::Output, Power>,
    below: &mut St,
    refused: Refused<Spelled<'inp, C>, Power>,
    steps: &mut Steps<'_, Operand, (Prefix, Infix, Postfix), K>,
    inp: &mut Input<'inp, C>,
  ) -> PResult<
    'inp,
    (
      State<'inp, C, Operand::Output, Power>,
      Seen<Offset<'inp, C>, Power>,
    ),
    C,
  >
  where
    K: ArraySize,
    C: Context<'inp>,
    C::Error: From<UnexpectedEndOfLhsOf<'inp, C>>
      + From<UnexpectedEndOfRhsOf<'inp, C>>
      + From<NonAssociativeChainOf<'inp, C>>,
    Tok<'inp, C>: PrattToken<'inp, Expr, Power>,
    Operand: TryParseInput<'inp, C>,
    Prefix: PrattFoldPrefix<'inp, Power, Spelled<'inp, C>, Operand::Output, C>,
    Infix: PrattFoldInfix<
        'inp,
        Power,
        Spelled<'inp, C>,
        Spelled<'inp, C>,
        Spelled<'inp, C>,
        Operand::Output,
        C,
      >,
    Postfix: PrattFoldPostfix<'inp, Power, Spelled<'inp, C>, Operand::Output, C>,
    St: Stack<Frame<'inp, C, Operand::Output, Power>>,
  {
    let mut next: Segment<'_, Frame<'inp, C, Operand::Output, Power>, K> = Segment::over(below);
    let mut machine = PrattResolver::from_parts(state, &mut next);
    let fed = match refused {
      Refused::Prefix(operator) => machine.push_prefix(operator).is_ok(),
      Refused::Infix(operator) => machine.push_infix(operator).is_ok(),
    };
    if !fed {
      unreachable!("an empty segment has room, and the cap was looked at before");
    }
    #[cfg(test)]
    {
      steps.growth.grown += 1;
      steps.growth.above += 1;
      steps.growth.deepest = steps.growth.deepest.max(steps.growth.above);
    }
    match Self::run::<_, true, _, _>(machine, steps, inp)? {
      Exit::Drained(state, seen) => Ok((state, seen)),
      Exit::Done(_) => unreachable!("a segment is left as soon as it is empty"),
    }
  }
}
