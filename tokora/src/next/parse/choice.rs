//! One of several parsers, picked by a look.

use super::*;
use crate::{
  next::{
    combinator::{DispatchOnKind, FusedDispatchOnKind, PeekThenChoice},
    input::{Kind, Sp, Tok},
  },
  span::Spanned,
};

pub use crate::parse::Branch;

/// Several parsers with one output, of which a look picks one.
///
/// A tuple of up to 32 parsers is one, and its [`Id`](Self::Id) is a [`Branch`].
pub trait ParseChoice<'inp, C: Context<'inp>> {
  /// What names one of them.
  type Id;
  /// What each of them gives.
  type Output;

  /// Runs the one that `id` names.
  fn parse_choice(
    &mut self,
    inp: &mut Input<'inp, C>,
    id: &Self::Id,
  ) -> PResult<'inp, Self::Output, C>;

  /// Runs the one that `id` names, or declines if there is none.
  #[inline(always)]
  fn try_parse_choice(
    &mut self,
    inp: &mut Input<'inp, C>,
    id: Option<&Self::Id>,
  ) -> PResult<'inp, ParseAttempt<Self::Output>, C> {
    match id {
      Some(id) => self.parse_choice(inp, id).map(ParseAttempt::Accept),
      None => Ok(ParseAttempt::Decline),
    }
  }

  /// Lets `pick` look ahead, as far as it likes, and say which one.
  #[inline(always)]
  fn peek_then_choice<F>(self, pick: F) -> PeekThenChoice<Self, F>
  where
    Self: Sized,
    F: FnMut(&mut Ahead<'_, 'inp, C>) -> PResult<'inp, Self::Id, C>,
  {
    PeekThenChoice {
      choices: self,
      pick,
    }
  }

  /// [`peek_then_choice`](Self::peek_then_choice) whose `pick` may say none: then the parser that
  /// this makes declines.
  #[inline(always)]
  fn peek_then_try_choice<F>(self, pick: F) -> PeekThenChoice<Self, F>
  where
    Self: Sized,
    F: FnMut(&mut Ahead<'_, 'inp, C>) -> PResult<'inp, Option<Self::Id>, C>,
  {
    PeekThenChoice {
      choices: self,
      pick,
    }
  }

  /// Picks by the kind of the next token, which stays for the parser that is picked: the first kind
  /// of `table` stands for the first parser, and so on.
  #[inline(always)]
  fn dispatch_on_kind(self, table: &'static [Kind<'inp, C>]) -> DispatchOnKind<Self, Kind<'inp, C>>
  where
    Self: Sized,
  {
    DispatchOnKind {
      choices: self,
      table,
    }
  }
}

/// Several parsers with one output, each of which is handed the token that picked it.
///
/// A tuple of up to 32 functions from that token and the input is one.
pub trait ParseTokenChoice<'inp, C: Context<'inp>> {
  /// What names one of them.
  type Id;
  /// What each of them gives.
  type Output;

  /// Runs the one that `id` names behind `head`, which is taken.
  fn parse_token_choice(
    &mut self,
    inp: &mut Input<'inp, C>,
    id: &Self::Id,
    head: Spanned<Tok<'inp, C>, Sp<'inp, C>>,
  ) -> PResult<'inp, Self::Output, C>;

  /// Picks by the kind of the next token, takes it, and hands it to the one that is picked.
  #[inline(always)]
  fn fused_dispatch_on_kind(
    self,
    table: &'static [Kind<'inp, C>],
  ) -> FusedDispatchOnKind<Self, Kind<'inp, C>>
  where
    Self: Sized,
  {
    FusedDispatchOnKind {
      choices: self,
      table,
    }
  }
}

macro_rules! tuples {
  (@all [$($done:tt)*]) => {};
  (@all [$($i:tt $P:ident)*] $end:tt $Last:ident $($rest:tt)*) => {
    tuples!(@one $end; $($i $P)* $end $Last);
    tuples!(@all [$($i $P)* $end $Last] $($rest)*);
  };
  (@one $end:tt; $($i:tt $P:ident)+) => {
    impl<'inp, C, T, $($P),+> ParseChoice<'inp, C> for ($($P,)+)
    where
      C: Context<'inp>,
      $($P: ParseInput<'inp, C, Output = T>,)+
    {
      type Id = Branch<$end>;
      type Output = T;

      #[inline]
      fn parse_choice(
        &mut self,
        inp: &mut Input<'inp, C>,
        id: &Self::Id,
      ) -> PResult<'inp, T, C> {
        match id.id() {
          $($i => self.$i.parse_input(inp),)+
          _ => unreachable!("a `Branch` is within its bound"),
        }
      }
    }

    impl<'inp, C, T, $($P),+> ParseTokenChoice<'inp, C> for ($($P,)+)
    where
      C: Context<'inp>,
      $($P: FnMut(
        Spanned<Tok<'inp, C>, Sp<'inp, C>>,
        &mut Input<'inp, C>,
      ) -> PResult<'inp, T, C>,)+
    {
      type Id = Branch<$end>;
      type Output = T;

      #[inline]
      fn parse_token_choice(
        &mut self,
        inp: &mut Input<'inp, C>,
        id: &Self::Id,
        head: Spanned<Tok<'inp, C>, Sp<'inp, C>>,
      ) -> PResult<'inp, T, C> {
        match id.id() {
          $($i => (self.$i)(head, inp),)+
          _ => unreachable!("a `Branch` is within its bound"),
        }
      }
    }
  };
}

tuples!(@all []
  0 P0 1 P1 2 P2 3 P3 4 P4 5 P5 6 P6 7 P7 8 P8 9 P9 10 P10 11 P11 12 P12 13 P13 14 P14 15 P15 16 P16 17 P17 18 P18 19 P19 20 P20 21 P21 22 P22 23 P23 24 P24 25 P25 26 P26 27 P27 28 P28 29 P29 30 P30 31 P31
);
