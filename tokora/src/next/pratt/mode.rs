//! What [`Flat::parse_into`] asks of its mode: which operator the expression takes.

use core::marker::PhantomData;

#[cfg(any(feature = "std", feature = "alloc"))]
use hybrid_arraydeque::typenum::U4 as Inline;
#[cfg(not(any(feature = "std", feature = "alloc")))]
use hybrid_arraydeque::typenum::U32 as Inline;

use super::{
  stack::{Fresh, NoRoom, PrattStorage},
  *,
};
use crate::{
  container::Stack, next::combinator::repetition::FromContext, next::pratt::resolve::Closed,
};

/// One pending operator. The handler has what it says, and here it has a precedence alone.
pub(super) type Pending<Power> = PrattFrame<(), (), (), (), (), Power>;

/// The mode that a [`Flat`] has at first: each operator is looked at by its precedence. There is a
/// floor, two operators that do not associate are an error where the second one stands, and there may
/// be a cap.
///
/// `B` says whether a bound was asked for: [`Open`] until [`min_precedence`](Flat::min_precedence) or
/// [`max_depth`](Flat::max_depth) is called, and [`Bounded`] from then on, whatever the value. Only an
/// `Open` one can become [`Bare`].
///
/// What waits lies on a stack, a [`Fresh`] one if none is given. Four operators wait on it without an
/// allocation. Where there is no heap it has room for 32, and one more stops the parse with
/// [`Halt::Operators`](crate::next::Halt::Operators).
#[derive(Debug)]
pub struct Checked<Power, B = Open, S = Fresh> {
  floor: Power,
  cap: Option<usize>,
  stack: S,
  _bound: PhantomData<fn() -> B>,
}

impl<Power: Clone, B, S: Clone> Clone for Checked<Power, B, S> {
  #[inline]
  fn clone(&self) -> Self {
    Self {
      floor: self.floor.clone(),
      cap: self.cap,
      stack: self.stack.clone(),
      _bound: PhantomData,
    }
  }
}

impl<Power: Copy, B, S: Copy> Copy for Checked<Power, B, S> {}

impl<Power: PrattPower> Checked<Power> {
  #[inline]
  pub(super) fn new() -> Self {
    Self {
      floor: Power::default(),
      cap: None,
      stack: Fresh(FromContext),
      _bound: PhantomData,
    }
  }
}

impl<Power, B, S> Checked<Power, B, S> {
  #[inline]
  pub(super) fn with_floor(self, floor: Power) -> Checked<Power, Bounded, S> {
    Checked {
      floor,
      cap: self.cap,
      stack: self.stack,
      _bound: PhantomData,
    }
  }

  #[inline]
  pub(super) fn with_cap(self, cap: usize) -> Checked<Power, Bounded, S> {
    Checked {
      floor: self.floor,
      cap: Some(cap),
      stack: self.stack,
      _bound: PhantomData,
    }
  }

  #[inline]
  pub(super) fn with_stack<S2>(self, stack: S2) -> Checked<Power, B, S2> {
    Checked {
      floor: self.floor,
      cap: self.cap,
      stack,
      _bound: PhantomData,
    }
  }

  /// The floor, the cap and the stack: what [`Flat::folding`] takes over.
  #[inline]
  pub(super) fn into_parts(self) -> (Power, Option<usize>, S) {
    (self.floor, self.cap, self.stack)
  }

  #[cfg(all(test, feature = "std"))]
  pub(super) const fn stack(&self) -> &S {
    &self.stack
  }
}

/// [`Checked`] with neither a floor nor a cap set. Only this state can become [`Bare`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Open;

/// [`Checked`] once a floor or a cap is set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Bounded;

/// The other mode: every operator that the table names is taken, and nobody looks at precedences. It
/// has no floor, no cap and no stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Bare;

mod sealed {
  pub trait Sealed {}
}
use sealed::Sealed;

/// What [`Flat::parse_into`] asks of a mode: [`Checked`], in either state, or [`Bare`]. `A` is the
/// allocator of the context.
pub trait FlatMode<Power, A>: Sealed {
  /// One parse.
  #[doc(hidden)]
  type Run<'a>: Run<Power>
  where
    Self: 'a;

  /// Begins a parse.
  #[doc(hidden)]
  fn begin(&mut self, alloc: A) -> Self::Run<'_>;
}

/// The steps of one parse.
#[doc(hidden)]
pub trait Run<Power> {
  /// Does the expression take the operator at the head? It is not taken yet. Never
  /// [`PrattOffer::Reduce`]: what has to be reduced first is reduced here.
  fn admit(&mut self, rhs: &PrattRHS<(), (), (), (), Power>) -> PrattOffer;

  /// A prefix operator was taken.
  fn prefix(&mut self, power: &Power) -> Result<(), NoRoom>;

  /// An operator between two operands was taken.
  fn infix(&mut self, how: &PrattInfix<(), (), ()>, power: &Power) -> Result<(), NoRoom>;

  /// An operand was taken.
  fn operand(&mut self);

  /// A postfix operator was taken.
  fn postfix(&mut self, power: &Power);

  /// There is no operand. Does an operator wait for its right one, rather than a prefix operator or
  /// nothing?
  fn missing(&mut self) -> bool;

  /// The parse returns, with `Ok` or `Err`.
  fn end(self);
}

impl<Power, B, S> Sealed for Checked<Power, B, S> {}

impl<Power, B, S, A> FlatMode<Power, A> for Checked<Power, B, S>
where
  Power: PrattPower,
  S: PrattStorage<Pending<Power>, A, Inline>,
{
  type Run<'a>
    = CheckedRun<Power, S::Held<'a>>
  where
    Self: 'a;

  /// The stack is emptied first: a parse that unwound has left its operators there.
  #[inline]
  fn begin(&mut self, alloc: A) -> CheckedRun<Power, S::Held<'_>> {
    let cap = self.cap.unwrap_or(usize::MAX);
    let stack = self.stack.hold(alloc);
    CheckedRun {
      machine: PrattResolver::with_stack_and_floor(stack, &self.floor).max_depth(cap),
      cap,
    }
  }
}

/// One parse of a [`Checked`] driver.
#[doc(hidden)]
pub struct CheckedRun<Power, S> {
  machine: PrattResolver<(), (), (), (), (), (), Power, S>,
  cap: usize,
}

impl<Power: PrattPower, S: Stack<Pending<Power>>> CheckedRun<Power, S> {
  #[cold]
  fn no_room(&self) -> NoRoom {
    NoRoom::of(self.machine.storage(), self.machine.depth(), self.cap)
  }
}

impl<Power: PrattPower, S: Stack<Pending<Power>>> Run<Power> for CheckedRun<Power, S> {
  /// A reduction of units makes a unit, so it is handed straight back.
  #[inline]
  fn admit(&mut self, rhs: &PrattRHS<(), (), (), (), Power>) -> PrattOffer {
    loop {
      match self.machine.offer(rhs) {
        PrattOffer::Reduce => match self.machine.reduce_pending() {
          Closed::Prefix(_) | Closed::Infix(_) => self.machine.put_reduced(()),
          Closed::Done(()) => unreachable!("nothing is reduced without a pending operator"),
        },
        answer => return answer,
      }
    }
  }

  #[inline]
  fn prefix(&mut self, power: &Power) -> Result<(), NoRoom> {
    let operator = Precedenced::new((), power.clone());
    self
      .machine
      .push_prefix(operator)
      .map_err(|_| self.no_room())
  }

  #[inline]
  fn infix(&mut self, how: &PrattInfix<(), (), ()>, power: &Power) -> Result<(), NoRoom> {
    let operator = Precedenced::new(*how, power.clone());
    self
      .machine
      .push_infix(operator)
      .map_err(|_| self.no_room())
  }

  #[inline]
  fn operand(&mut self) {
    self.machine.put_operand(());
  }

  #[inline]
  fn postfix(&mut self, power: &Power) {
    let operator = Precedenced::new((), power.clone());
    drop(self.machine.take_postfix(operator));
    self.machine.put_reduced(());
  }

  #[inline]
  fn missing(&mut self) -> bool {
    matches!(self.machine.retract(), Some(PrattPending::Infix(_)))
  }

  /// Nobody waits for the reductions that are left: a stack that is kept is empty between two parses.
  #[inline]
  fn end(mut self) {
    self.machine.reset();
  }
}

impl Sealed for Bare {}

impl<Power, A> FlatMode<Power, A> for Bare {
  type Run<'a> = BareRun;

  #[inline(always)]
  fn begin(&mut self, _: A) -> BareRun {
    BareRun { infix_waits: false }
  }
}

/// One parse of a [`Bare`] driver.
#[doc(hidden)]
pub struct BareRun {
  /// Was the last operator one between two operands? It waits for the right one.
  infix_waits: bool,
}

impl<Power> Run<Power> for BareRun {
  #[inline(always)]
  fn admit(&mut self, _: &PrattRHS<(), (), (), (), Power>) -> PrattOffer {
    PrattOffer::Take
  }

  #[inline(always)]
  fn prefix(&mut self, _: &Power) -> Result<(), NoRoom> {
    self.infix_waits = false;
    Ok(())
  }

  #[inline(always)]
  fn infix(&mut self, _: &PrattInfix<(), (), ()>, _: &Power) -> Result<(), NoRoom> {
    self.infix_waits = true;
    Ok(())
  }

  #[inline(always)]
  fn operand(&mut self) {}

  #[inline(always)]
  fn postfix(&mut self, _: &Power) {}

  #[inline(always)]
  fn missing(&mut self) -> bool {
    self.infix_waits
  }

  #[inline(always)]
  fn end(self) {}
}
