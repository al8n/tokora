//! One of several parsers, picked by a look.

use super::*;
use crate::{
  combinator::{DispatchOnKind, FusedDispatchOnKind, PeekThenChoice},
  input::{Kind, Sp, Tok},
  span::Spanned,
};

/// Several parsers with one output, of which a look picks one.
///
/// A tuple of up to 32 parsers is one, and its [`Id`](Self::Id) is a [`Branch`]. An array of parsers
/// of one type is one, with an [`ArrayBranch`], and a slice of them, whose [`Id`](Self::Id) is an index.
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
  /// of `table` stands for the first parser, and so on. A table with more or fewer kinds than there are
  /// parsers does not compile.
  #[inline(always)]
  fn dispatch_on_kind<const KINDS: usize, const LAST: usize>(
    self,
    table: &'static [Kind<'inp, C>; KINDS],
  ) -> DispatchOnKind<Self, Kind<'inp, C>>
  where
    Self: Sized + ParseChoice<'inp, C, Id = Branch<LAST>>,
  {
    const { one_kind_for_each(KINDS, LAST) }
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

  /// Picks by the kind of the next token, takes it, and hands it to the one that is picked: see
  /// [`dispatch_on_kind`](ParseChoice::dispatch_on_kind).
  #[inline(always)]
  fn fused_dispatch_on_kind<const KINDS: usize, const LAST: usize>(
    self,
    table: &'static [Kind<'inp, C>; KINDS],
  ) -> FusedDispatchOnKind<Self, Kind<'inp, C>>
  where
    Self: Sized + ParseTokenChoice<'inp, C, Id = Branch<LAST>>,
  {
    const { one_kind_for_each(KINDS, LAST) }
    FusedDispatchOnKind {
      choices: self,
      table,
    }
  }
}

/// The parsers of a tuple are numbered from zero to `last`.
const fn one_kind_for_each(kinds: usize, last: usize) {
  assert!(
    kinds == last + 1,
    "a table names one kind for each of the parsers, and this one has more or fewer"
  );
}

/// Which parser of an array of `N`: the [`Id`](ParseChoice::Id) of `[P; N]`. It counts from one, so each
/// number that there is names one: `1..=N`.
pub type ArrayBranch<const N: usize> = deranged::RangedUsize<1, N>;

impl<'inp, C, P, const N: usize> ParseChoice<'inp, C> for [P; N]
where
  C: Context<'inp>,
  P: ParseInput<'inp, C>,
{
  type Id = ArrayBranch<N>;
  type Output = P::Output;

  #[inline(always)]
  fn parse_choice(
    &mut self,
    inp: &mut Input<'inp, C>,
    id: &Self::Id,
  ) -> PResult<'inp, P::Output, C> {
    self[id.get() - 1].parse_input(inp)
  }
}

/// # Panics
///
/// If `id` is no index into the slice.
impl<'inp, C, P> ParseChoice<'inp, C> for [P]
where
  C: Context<'inp>,
  P: ParseInput<'inp, C>,
{
  type Id = usize;
  type Output = P::Output;

  #[inline(always)]
  fn parse_choice(
    &mut self,
    inp: &mut Input<'inp, C>,
    id: &Self::Id,
  ) -> PResult<'inp, P::Output, C> {
    let len = self.len();
    assert!(*id < len, "choice id {id} out of bounds for {len} branches");
    self[*id].parse_input(inp)
  }
}

impl<'inp, C, T> ParseChoice<'inp, C> for &mut T
where
  C: Context<'inp>,
  T: ParseChoice<'inp, C> + ?Sized,
{
  type Id = T::Id;
  type Output = T::Output;

  #[inline(always)]
  fn parse_choice(
    &mut self,
    inp: &mut Input<'inp, C>,
    id: &Self::Id,
  ) -> PResult<'inp, T::Output, C> {
    (**self).parse_choice(inp, id)
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl<'inp, C, T> ParseChoice<'inp, C> for std::boxed::Box<T>
where
  C: Context<'inp>,
  T: ParseChoice<'inp, C> + ?Sized,
{
  type Id = T::Id;
  type Output = T::Output;

  #[inline(always)]
  fn parse_choice(
    &mut self,
    inp: &mut Input<'inp, C>,
    id: &Self::Id,
  ) -> PResult<'inp, T::Output, C> {
    (**self).parse_choice(inp, id)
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

/// A program that picks one of two parsers by a table. `$fence` says what comes of it.
#[cfg(doctest)]
macro_rules! two_parsers {
  ($fence:literal, $table:literal) => {
    concat!(
      "```",
      $fence,
      r#"
use tokora::{
  ScanLookahead, SimpleSpan, Token,
  Aside, Fatal, Input, Lexer, PResult, ParserContext, Scan, TryParseInput, parse::ParseChoice,
};

struct Never;

impl<'inp> Lexer<'inp> for Never {
  type Offset = usize;
  type Source = str;
  type Token = Nothing;
  type State = ();
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(_: &str, at: usize, _: &mut (), _: &mut Aside<Nothing, ()>, _: &mut ()) -> Scan<char> {
    Scan::End { at }
  }

  fn token(kind: char, _: &str) -> Nothing {
    Nothing(kind)
  }
}

#[derive(Debug, Clone, PartialEq)]
struct Nothing(char);

impl Token<'_> for Nothing {
  type Kind = char;
  type Error = ();

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

  fn kind(&self) -> char {
    self.0
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

type Cx<'inp> = ParserContext<'inp, Never, ()>;

fn one<'inp>(inp: &mut Input<'inp, Cx<'inp>>) -> PResult<'inp, (), Cx<'inp>> {
  Ok(drop(inp.next()?))
}

fn main() {
  let mut inp = Input::<Cx<'_>>::new("", Fatal);
  let picked = (one, one).dispatch_on_kind(&"#,
      $table,
      r#").try_parse_input(&mut inp);
  assert!(picked.is_ok());
}
```
"#
    )
  };
}

/// As many kinds as parsers:
#[doc = two_parsers!("", "['a', 'b']")]
/// One too few:
#[doc = two_parsers!("compile_fail,E0080", "['a']")]
/// One too many:
#[doc = two_parsers!("compile_fail,E0080", "['a', 'b', 'c']")]
#[cfg(doctest)]
struct ATableNamesOneKindForEachParser;
