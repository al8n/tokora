//! [`flat()`] with the folds of [`pratt()`].

use core::marker::PhantomData;

use hybrid_arraydeque::{ArraySize, typenum::U4};

use super::{
  flat::{Behind, chain, missing_operand, missing_operator, prefix_or_trivia, stack_full},
  table::associated,
  *,
};
#[cfg(any(test, not(any(feature = "std", feature = "alloc"))))]
use crate::pratt::segment::Segment;
use crate::{
  Token as _,
  container::Stack,
  next::{
    input::HeadMark,
    problem::{
      NonAssociativeChainOf, PrattStackFullOf, UnexpectedEndOfLhsOf, UnexpectedEndOfRhsOf,
    },
  },
  pratt::resolve::{Closed, ResolverState},
};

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

/// A parser that folds an expression without the call stack. See [`Flat::folding`](super::Flat::folding).
pub struct FlatFold<Expr: ?Sized, Power, Operand, Folds, S, C> {
  operand: Operand,
  folds: Folds,
  floor: Power,
  cap: Option<usize>,
  stack: S,
  /// Do operators without room in `stack` go onto the call stack? Only if the stack is ours.
  #[cfg(any(test, not(any(feature = "std", feature = "alloc"))))]
  grows: bool,
  #[cfg(test)]
  growth: Growth,
  _table: PhantomData<fn() -> (*const Expr, C)>,
}

impl<Expr: ?Sized, Power, Operand, Folds, S, C> FlatFold<Expr, Power, Operand, Folds, S, C> {
  #[inline]
  pub(super) fn new(
    operand: Operand,
    folds: Folds,
    (floor, cap): (Power, Option<usize>),
    stack: S,
  ) -> Self {
    Self {
      operand,
      folds,
      floor,
      cap,
      stack,
      #[cfg(any(test, not(any(feature = "std", feature = "alloc"))))]
      grows: true,
      #[cfg(test)]
      growth: Growth::default(),
      _table: PhantomData,
    }
  }

  /// Keeps the pending operators in `stack`. An operator that finds no room there is the error
  /// [`PrattStackFull`](crate::error::PrattStackFull).
  ///
  /// What the stack holds is dropped by the first parse.
  #[must_use]
  #[inline]
  pub fn with_stack<S2>(self, stack: S2) -> FlatFold<Expr, Power, Operand, Folds, S2, C> {
    FlatFold {
      operand: self.operand,
      folds: self.folds,
      floor: self.floor,
      cap: self.cap,
      stack,
      #[cfg(any(test, not(any(feature = "std", feature = "alloc"))))]
      grows: false,
      #[cfg(test)]
      growth: self.growth,
      _table: PhantomData,
    }
  }
}

impl<'inp, C, Expr, Power, Operand, Prefix, Infix, Postfix, S> ParseInput<'inp, C>
  for FlatFold<Expr, Power, Operand, (Prefix, Infix, Postfix), S, C>
where
  C: Context<'inp>,
  C::Error: From<UnexpectedEndOfLhsOf<'inp, C>>
    + From<UnexpectedEndOfRhsOf<'inp, C>>
    + From<NonAssociativeChainOf<'inp, C>>
    + From<PrattStackFullOf<'inp, C>>,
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
  S: Stack<Frame<'inp, C, Operand::Output, Power>>,
{
  type Output = Operand::Output;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Operand::Output, C> {
    self.parse_at::<U4>(inp)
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
  Drained(State, Option<Seen<Offset, Power>>),
}

/// The head, as the last look at it found it: no operator that is taken now. Until it changes,
/// nobody has to ask it again what it is.
struct Seen<Offset, Power> {
  head: HeadMark<Offset>,
  /// The operator that it is, if it is one.
  rhs: Option<PrattRHS<(), (), (), (), Power>>,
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

/// What ends the operators behind an operand.
enum Ending {
  /// The head is no operator, or one that is not taken now.
  Close,
  Chain,
  Adjacent,
}

impl<Expr, Power, Operand, Prefix, Infix, Postfix, S, C>
  FlatFold<Expr, Power, Operand, (Prefix, Infix, Postfix), S, C>
where
  Expr: ?Sized,
  Power: PrattPower,
{
  #[inline]
  fn parse_at<'inp, K>(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Operand::Output, C>
  where
    K: ArraySize,
    C: Context<'inp>,
    C::Error: From<UnexpectedEndOfLhsOf<'inp, C>>
      + From<UnexpectedEndOfRhsOf<'inp, C>>
      + From<NonAssociativeChainOf<'inp, C>>
      + From<PrattStackFullOf<'inp, C>>,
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
    S: Stack<Frame<'inp, C, Operand::Output, Power>>,
  {
    let stack = Emptied {
      stack: &mut self.stack,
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
      cap,
      #[cfg(any(test, not(any(feature = "std", feature = "alloc"))))]
      grows: self.grows,
      #[cfg(test)]
      growth: &mut self.growth,
      _segment: PhantomData::<fn() -> K>,
    };
    let machine =
      PrattResolver::with_stack_and_floor(&mut *stack.stack, &self.floor).max_depth(cap);
    match Self::run::<_, false, _>(machine, &mut steps, inp)? {
      Exit::Done(value) => Ok(value),
      Exit::Drained(..) => unreachable!("nothing lies below the driver's own stack"),
    }
  }

  /// The loop over one stack. With `UPPER` there is another stack below it, and the loop ends when
  /// its own is empty.
  #[inline]
  fn run<'inp, St, const UPPER: bool, K>(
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
      + From<NonAssociativeChainOf<'inp, C>>
      + From<PrattStackFullOf<'inp, C>>,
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
    let mut seen: Option<Seen<Offset<'inp, C>, Power>> = None;
    loop {
      // An operand, with the prefix operators in front of it.
      loop {
        if let ParseAttempt::Accept(value) = steps.operand.try_parse_input(inp)? {
          machine.put_operand(value);
          break;
        }
        match prefix_or_trivia(inp)? {
          Some((None, _)) => {}
          Some((Some(power), operator)) => {
            if let Err(operator) = machine.push_prefix(Precedenced::new(operator, power)) {
              Self::past_cap(machine.depth(), steps.cap, inp)?;
              #[cfg(any(test, not(any(feature = "std", feature = "alloc"))))]
              {
                if steps.grows {
                  let (state, mut storage) = machine.into_parts();
                  let refused = Refused::Prefix(operator);
                  let (state, back) = Self::grow(state, &mut storage, refused, steps, inp)?;
                  machine = PrattResolver::from_parts(state, storage);
                  seen = back;
                  break;
                }
              }
              let full = stack_full(inp, machine.capacity());
              drop(operator);
              return Err(full);
            }
          }
          None => {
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
          return Ok(Exit::Drained(machine.into_parts().0, seen));
        }
        let known = seen.take().filter(|seen| inp.is_same_head(&seen.head));
        // An end stays an end, whatever is folded in front of it.
        let ended = matches!(known, Some(Seen { rhs: None, .. }));
        if ended {
          seen = known;
        } else {
          let mut reuse = known.map(|seen| seen.rhs);
          let mut ending = Ending::Close;
          let mut found = None;
          let head = inp.try_expect_map(|token| {
            let rhs = match reuse.take() {
              Some(rhs) => rhs,
              None if token.data.is_trivia() => return Some(Behind::Trivia),
              None => token.data.try_pratt_rhs(),
            };
            let rhs = match rhs {
              Some(PrattRHS::End) | None => return None,
              Some(rhs) => rhs,
            };
            match (machine.offer(&rhs), rhs) {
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
              (PrattOffer::Take, PrattRHS::End) => None,
              (PrattOffer::Reduce | PrattOffer::Decline, rhs) => {
                found = Some(rhs);
                None
              }
              (PrattOffer::Chain, _) => {
                ending = Ending::Chain;
                None
              }
            }
          })?;
          match head {
            Some((Behind::Trivia, _)) => continue,
            Some((Behind::Infix(how, power), token)) => {
              let operator = Precedenced::new(associated(how, token), power);
              if let Err(operator) = machine.push_infix(operator) {
                Self::past_cap(machine.depth(), steps.cap, inp)?;
                #[cfg(any(test, not(any(feature = "std", feature = "alloc"))))]
                {
                  if steps.grows {
                    let (state, mut storage) = machine.into_parts();
                    let refused = Refused::Infix(operator);
                    let (state, back) = Self::grow(state, &mut storage, refused, steps, inp)?;
                    machine = PrattResolver::from_parts(state, storage);
                    seen = back;
                    continue;
                  }
                }
                let full = stack_full(inp, machine.capacity());
                drop(operator);
                return Err(full);
              }
              break;
            }
            Some((Behind::Postfix(power), token)) => {
              let (operand, operator) = machine
                .take_postfix(Precedenced::new(token, power))
                .into_components();
              let value = steps.folds.2.fold_postfix(inp, operand, operator)?;
              machine.put_reduced(value);
              continue;
            }
            None => match ending {
              Ending::Close => {
                seen = Some(Seen {
                  head: inp.mark_head()?,
                  rhs: found,
                });
              }
              Ending::Chain => return Err(chain(inp)),
              Ending::Adjacent => return Err(missing_operator(inp)),
            },
          }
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

  #[inline]
  fn past_cap<'inp>(depth: usize, cap: usize, inp: &Input<'inp, C>) -> PResult<'inp, (), C>
  where
    C: Context<'inp>,
    C::Error: From<PrattStackFullOf<'inp, C>>,
  {
    if depth >= cap {
      return Err(stack_full(inp, cap));
    }
    Ok(())
  }

  /// Lays a segment of the call stack over a full stack, and goes on there until it is empty again.
  #[cfg(any(test, not(any(feature = "std", feature = "alloc"))))]
  #[inline(never)]
  #[allow(clippy::type_complexity)]
  fn grow<'inp, St, K>(
    state: State<'inp, C, Operand::Output, Power>,
    below: &mut St,
    refused: Refused<Spelled<'inp, C>, Power>,
    steps: &mut Steps<'_, Operand, (Prefix, Infix, Postfix), K>,
    inp: &mut Input<'inp, C>,
  ) -> PResult<
    'inp,
    (
      State<'inp, C, Operand::Output, Power>,
      Option<Seen<Offset<'inp, C>, Power>>,
    ),
    C,
  >
  where
    K: ArraySize,
    C: Context<'inp>,
    C::Error: From<UnexpectedEndOfLhsOf<'inp, C>>
      + From<UnexpectedEndOfRhsOf<'inp, C>>
      + From<NonAssociativeChainOf<'inp, C>>
      + From<PrattStackFullOf<'inp, C>>,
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
    match Self::run::<_, true, _>(machine, steps, inp)? {
      Exit::Drained(state, seen) => Ok((state, seen)),
      Exit::Done(_) => unreachable!("a segment is left as soon as it is empty"),
    }
  }
}
