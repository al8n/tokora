//! Several elements of one kind: one struct, one loop, and each rule a type.
//!
//! [`repeated`](TryParseInput::repeated), [`separated`](TryParseInput::separated),
//! [`repeated_while`](ParseInput::repeated_while) and
//! [`separated_while`](ParseInput::separated_while) make a [`Repetition`]. Its methods add a rule
//! each, in any order, and [`collect`](Repetition::collect) makes a parser of it:
//!
//! ```ignore
//! ident().separated_by_comma().at_least(1).allow_trailing().delimited_by_parens().collect::<Vec<_>>()
//! ```
//!
//! # What is told, and when
//!
//! A repetition tells what is wrong and goes on if the emitter does. Each thing is told in the order of
//! the text:
//!
//! - a separator without an element, or an element without a separator, there, and before anything that
//!   the element tells itself;
//! - the first element too many when it was parsed, and one that the container refuses behind that;
//! - at the end a separator that is missing or one too many behind the last element, then the closing
//!   mark that is not there, then that there are too few.
//!
//! The elements are counted as they are parsed, whatever the container keeps. An element that is broken
//! was one: it is told as broken, and leads to no report that there are too few, or that a separator
//! has none.
//!
//! Whether a separator is missing is known only once an element was found, and it is told before all that
//! the element tells. Where the element's own parser is the one who says so, the separator is told on
//! trial, in a branch. So such an element is parsed in a branch, too, and as every other one it is parsed
//! once.
//!
//! # Where it ends
//!
//! At the closing mark, if it has one; where the element declines, or the look says so; at the end
//! of the source; and behind an element that took no token, since that one would come again for
//! ever.

use core::{fmt, marker::PhantomData};

use crate::{
  alloc::NewIn,
  container::Container,
  context::Context,
  error::Unclosed,
  failure::{Failure, Halt, PResult},
  input::{HeadMark, Input, Kind, LexerOf, Offset, Sp, Tok},
  lexer::Lexer,
  parse::{ParseAttempt, ParseInput, TryParseInput},
  problem::{UnclosedOf, UnexpectedEndOf, UnexpectedTokenOf},
  punct::{Angle, Brace, Bracket, Paren},
  punct::{Pair, Punct},
  span::{Span, Spanned},
  utils::CowStr,
};

mod collect;
pub(crate) mod list;
mod policy;
use policy::Lack;

pub use collect::{Accumulate, Collect, CollectInto, FromAlloc, FromContext, MadeBy, Make};
pub use list::IdentLists;
#[cfg(any(feature = "std", feature = "alloc"))]
pub use list::{List, Separated1};
pub use policy::{
  Adjacent, Allocated, Allow, AtEdge, AtLeast, AtMost, Bare, Bounded, Bounds, By, Capacity, Count,
  Declines, DelimiterHandler, Elements, Enclosure, Endless, Limited, Refuse, Require, Room,
  Separation, SeparatorHandler, Unbounded, While, Within,
};

/// Several elements of one kind, with the rules for them.
///
/// Each rule is a type parameter, so a rule that is not there costs nothing, and what a rule needs
/// of the grammar's error is asked by that rule alone:
///
/// | | the rule | what it can be | asks the error for |
/// |---|---|---|---|
/// | `S` | between two elements | [`Adjacent`], [`By<Sep>`](By) | [`MissingSeparator`](crate::problem::MissingSeparator), [`MissingSyntax`](crate::error::MissingSyntax) |
/// | `N` | how many | [`Unbounded`], [`AtLeast`], [`AtMost`], [`Bounded`] | [`TooFew`](crate::error::TooFew), [`TooMany`](crate::error::TooMany) |
/// | `L` | a separator before the first | [`Refuse`], [`Allow`], [`Require`] | [`UnexpectedSeparator`](crate::problem::UnexpectedSeparator), none, [`MissingSeparator`](crate::problem::MissingSeparator) |
/// | `T` | a separator behind the last | the same | the same |
/// | `U` | who says that it ends | [`Declines`], [`While<D>`](While) | |
/// | `D` | around the whole | [`Bare`], [`Within<D>`](Within) | [`UnexpectedToken`](crate::error::UnexpectedToken), [`UnexpectedEnd`](crate::error::UnexpectedEnd), [`Unclosed`] |
///
/// It is no parser yet: [`collect`](Self::collect) says where the elements go.
#[must_use = "a repetition is no parser before `collect`"]
pub struct Repetition<
  P,
  S = Adjacent,
  N = Unbounded,
  L = Refuse,
  T = Refuse,
  U = Declines,
  D = Bare,
> {
  parser: P,
  count: N,
  elements: U,
  _rules: PhantomData<fn(S, L, T, D)>,
}

impl<P: Clone, S, N: Clone, L, T, U: Clone, D> Clone for Repetition<P, S, N, L, T, U, D> {
  #[inline]
  fn clone(&self) -> Self {
    Self {
      parser: self.parser.clone(),
      count: self.count.clone(),
      elements: self.elements.clone(),
      _rules: PhantomData,
    }
  }
}

impl<P: Copy, S, N: Copy, L, T, U: Copy, D> Copy for Repetition<P, S, N, L, T, U, D> {}

impl<P: fmt::Debug, S, N: fmt::Debug, L, T, U: fmt::Debug, D> fmt::Debug
  for Repetition<P, S, N, L, T, U, D>
{
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Repetition")
      .field("parser", &self.parser)
      .field("count", &self.count)
      .field("elements", &self.elements)
      .finish_non_exhaustive()
  }
}

impl<P, S, U> Repetition<P, S, Unbounded, Refuse, Refuse, U> {
  /// `parser` again and again, until `elements` says that it ends.
  #[inline(always)]
  pub(crate) const fn new(parser: P, elements: U) -> Self {
    Self {
      parser,
      count: Unbounded,
      elements,
      _rules: PhantomData,
    }
  }
}

/// # What it was built from
impl<P, S, N, L, T, U, D> Repetition<P, S, N, L, T, U, D> {
  /// The parser of an element.
  #[inline]
  pub const fn parser(&self) -> &P {
    &self.parser
  }

  /// The parser of an element.
  #[inline]
  pub const fn parser_mut(&mut self) -> &mut P {
    &mut self.parser
  }

  /// The parser of an element, out of the repetition.
  #[inline]
  pub fn into_parser(self) -> P {
    self.parser
  }

  /// How many elements there have to be.
  #[inline]
  pub fn minimum(&self) -> usize
  where
    N: Bounds,
  {
    self.count.minimum()
  }

  /// How many elements there may be; `None` is any number.
  #[inline]
  pub fn maximum(&self) -> Option<usize>
  where
    N: Bounds,
  {
    self.count.maximum()
  }
}

/// # How many
impl<P, S, L, T, U, D> Repetition<P, S, Unbounded, L, T, U, D> {
  /// Fewer than `min` elements are an error.
  #[inline(always)]
  pub fn at_least(self, min: usize) -> Repetition<P, S, AtLeast, L, T, U, D> {
    self.count(|Unbounded| AtLeast(min))
  }

  /// More than `max` elements are an error. It is told once, with the first one too many.
  #[inline(always)]
  pub fn at_most(self, max: usize) -> Repetition<P, S, AtMost, L, T, U, D> {
    self.count(|Unbounded| AtMost(max))
  }

  /// [`at_least`](Self::at_least) `min` and [`at_most`](Self::at_most) `max`.
  ///
  /// # Panics
  ///
  /// If `min` is more than `max`.
  #[inline(always)]
  pub fn bounded(self, min: usize, max: usize) -> Repetition<P, S, Bounded, L, T, U, D> {
    self.count(|Unbounded| Bounded::new(AtLeast(min), AtMost(max)))
  }
}

impl<P, S, L, T, U, D> Repetition<P, S, AtLeast, L, T, U, D> {
  /// More than `max` elements are an error. It is told once, with the first one too many.
  ///
  /// # Panics
  ///
  /// If `max` is less than the minimum.
  #[inline(always)]
  pub fn at_most(self, max: usize) -> Repetition<P, S, Bounded, L, T, U, D> {
    self.count(|min| Bounded::new(min, AtMost(max)))
  }
}

impl<P, S, L, T, U, D> Repetition<P, S, AtMost, L, T, U, D> {
  /// Fewer than `min` elements are an error.
  ///
  /// # Panics
  ///
  /// If `min` is more than the maximum.
  #[inline(always)]
  pub fn at_least(self, min: usize) -> Repetition<P, S, Bounded, L, T, U, D> {
    self.count(|max| Bounded::new(AtLeast(min), max))
  }
}

/// # A separator before the first element
impl<P, Sep, N, T, U, D> Repetition<P, By<Sep>, N, Refuse, T, U, D> {
  /// A separator may stand before the first element.
  #[inline(always)]
  pub fn allow_leading(self) -> Repetition<P, By<Sep>, N, Allow, T, U, D> {
    self.rules()
  }

  /// A separator has to stand before the first element, if there is one.
  #[inline(always)]
  pub fn require_leading(self) -> Repetition<P, By<Sep>, N, Require, T, U, D> {
    self.rules()
  }
}

/// # A separator behind the last element
impl<P, Sep, N, L, U, D> Repetition<P, By<Sep>, N, L, Refuse, U, D> {
  /// A separator may stand behind the last element.
  #[inline(always)]
  pub fn allow_trailing(self) -> Repetition<P, By<Sep>, N, L, Allow, U, D> {
    self.rules()
  }

  /// A separator has to stand behind the last element, if there is one.
  #[inline(always)]
  pub fn require_trailing(self) -> Repetition<P, By<Sep>, N, L, Require, U, D> {
    self.rules()
  }
}

/// # Around the whole
impl<P, S, N, L, T, U> Repetition<P, S, N, L, T, U> {
  /// The marks of pair `D` stand around the whole: `.delimited::<Paren>()`.
  ///
  /// - The opening mark is not there: an unexpected token is told, and the elements begin with it.
  /// - The closing mark is not there: an unexpected token is told, which stays, or at the end of the
  ///   source an [`Unclosed`] at the opening mark.
  #[inline(always)]
  pub fn delimited<D>(self) -> Repetition<P, S, N, L, T, U, Within<D>> {
    self.rules()
  }

  /// `(` and `)` stand around the whole: see [`delimited`](Self::delimited).
  #[inline(always)]
  pub fn delimited_by_parens(self) -> Repetition<P, S, N, L, T, U, Within<Paren>> {
    self.rules()
  }

  /// `[` and `]` stand around the whole: see [`delimited`](Self::delimited).
  #[inline(always)]
  pub fn delimited_by_brackets(self) -> Repetition<P, S, N, L, T, U, Within<Bracket>> {
    self.rules()
  }

  /// `{` and `}` stand around the whole: see [`delimited`](Self::delimited).
  #[inline(always)]
  pub fn delimited_by_braces(self) -> Repetition<P, S, N, L, T, U, Within<Brace>> {
    self.rules()
  }

  /// `<` and `>` stand around the whole: see [`delimited`](Self::delimited).
  #[inline(always)]
  pub fn delimited_by_angles(self) -> Repetition<P, S, N, L, T, U, Within<Angle>> {
    self.rules()
  }
}

/// # A parser of it
impl<P, S, N, L, T, U, D> Repetition<P, S, N, L, T, U, D> {
  /// Puts the elements into a `K`: `.collect::<Vec<_>>()`. `()` drops them.
  ///
  /// The container is made with the [context's allocator](Context::Alloc). A grammar that leaves that
  /// open says `Vec<_, _>`, and what it gives is a `Vec<Item, C::Alloc>`.
  #[inline(always)]
  pub const fn collect<K>(self) -> Collect<Self, K> {
    Collect::new(self)
  }

  /// [`collect`](Self::collect) with another allocator for this list alone, such as a scratch block.
  #[inline(always)]
  pub const fn collect_in<K, A>(self, alloc: A) -> Collect<Self, K, FromAlloc<A>> {
    Collect::new_in(self, alloc)
  }

  /// Puts the elements into the container that `make` gives, behind those that are in it. It is
  /// called when a run begins, and has the input at hand. There may be no memory for what it makes, so
  /// it answers as a parser does:
  ///
  /// ```ignore
  /// row.repeated().collect_with(|inp| inp.list_with_capacity(8))
  /// ```
  ///
  /// A container that is there once, such as one over a borrowed buffer, is taken out of its place:
  /// `|_| Ok(core::mem::take(&mut buffer))`.
  #[inline(always)]
  pub const fn collect_with<'inp, C, K, F>(self, make: F) -> Collect<Self, K, MadeBy<F>>
  where
    C: Context<'inp>,
    F: FnMut(&mut Input<'inp, C>) -> PResult<'inp, K, C>,
  {
    Collect::with(self, make)
  }

  /// Puts the elements into `container`, which stays the caller's, behind those that are in it. A run
  /// that fails leaves in it what was parsed so far. The parser gives the span of the whole.
  #[inline(always)]
  pub const fn collect_into<'a, K>(&'a mut self, container: &'a mut K) -> CollectInto<'a, Self, K> {
    CollectInto::new(self, container)
  }

  #[inline(always)]
  fn count<M>(self, f: impl FnOnce(N) -> M) -> Repetition<P, S, M, L, T, U, D> {
    Repetition {
      parser: self.parser,
      count: f(self.count),
      elements: self.elements,
      _rules: PhantomData,
    }
  }

  #[inline(always)]
  fn rules<L2, T2, D2>(self) -> Repetition<P, S, N, L2, T2, U, D2> {
    Repetition {
      parser: self.parser,
      count: self.count,
      elements: self.elements,
      _rules: PhantomData,
    }
  }

  /// The one loop. Gives the span of the whole, from the first token that it takes to the last.
  #[inline]
  fn run<'inp, C, K>(
    &mut self,
    into: &mut K,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, Sp<'inp, C>, C>
  where
    C: Context<'inp>,
    S: Separation<'inp, C, L, T, K>,
    N: Count<'inp, C>,
    U: Elements<'inp, C, P>,
    D: Enclosure<'inp, C, K>,
    K: Container<U::Output> + Capacity<Room: Room<'inp, C>>,
  {
    let start = inp.begins_at()?;
    let open = D::open(into, inp)?;
    let mut row = S::begin();
    let mut tally = Tally::default();
    // What the row says, as a value that need not be loaded for each element.
    let mut lack = S::lacks(&row);
    loop {
      match inp.peek()? {
        Some(kind) if S::is(kind) => {
          S::separator(&mut row, kind, into, inp)?;
          lack = None;
          continue;
        }
        Some(kind) if D::closes(kind) => break,
        None if S::SEPARATES => break,
        _ => {}
      }
      if !self.elements.goes_on(inp)? {
        break;
      }
      let (at, before) = inp.stand()?;
      if let Some(missing) = lack {
        core::hint::cold_path();
        if U::DECIDES {
          S::tell(missing, at.clone(), inp)?;
        } else {
          let Some(found) = self.behind_none::<C, K>(missing, at.clone(), inp)? else {
            inp.has_declined::<P>(&before);
            break;
          };
          let moved = inp.moved(&before);
          S::found(&mut row);
          lack = S::lacks(&row);
          match found {
            Ok(element) => self.keep(element, &mut tally, &start, into, inp)?,
            Err(error) => {
              tally.broken += 1;
              inp.emit(inp.since(at), error)?;
            }
          }
          if !moved {
            break;
          }
          continue;
        }
      }
      let moved;
      match self.elements.element(&mut self.parser, inp) {
        Ok(ParseAttempt::Accept(element)) => {
          moved = inp.moved(&before);
          S::found(&mut row);
          lack = S::lacks(&row);
          self.keep(element, &mut tally, &start, into, inp)?;
        }
        Ok(ParseAttempt::Decline) => {
          inp.has_declined::<P>(&before);
          break;
        }
        Err(Failure::Error(error)) if !U::DECIDES => {
          // At a limit of the lexer's it is no error of the element's, and the emitter has it.
          if let Some(limit) = inp.limit_met() {
            return Err(limit);
          }
          moved = inp.moved(&before);
          S::found(&mut row);
          lack = S::lacks(&row);
          tally.broken += 1;
          inp.emit(inp.since(at), error)?;
        }
        Err(failure) => return Err(failure),
      }
      if !moved {
        break;
      }
    }
    S::end(row, inp.offset(), inp)?;
    D::close(open, into, inp)?;
    self.count.end(tally.parsed + tally.broken, &start, inp)?;
    Ok(inp.since(start))
  }

  /// Counts an element, and puts it into the container.
  #[inline(always)]
  fn keep<'inp, C, K>(
    &self,
    element: U::Output,
    tally: &mut Tally,
    start: &Offset<'inp, C>,
    into: &mut K,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, (), C>
  where
    C: Context<'inp>,
    N: Count<'inp, C>,
    U: Elements<'inp, C, P>,
    K: Container<U::Output> + Capacity<Room: Room<'inp, C>>,
  {
    self.count.element(tally.parsed, start, inp)?;
    tally.parsed += 1;
    if into.push(element).is_err() && !tally.is_full {
      tally.is_full = true;
      K::Room::is_full(tally.parsed, into.max_capacity(), start, inp)?;
    }
    Ok(())
  }

  /// The next element, where a separator is missing in front of it if there is one: `None`, or what the
  /// element is, or its error. The separator is told, and before all that the element tells.
  ///
  /// Only the element's own parser knows whether there is one, and mostly there is none: a list that no
  /// mark closes ends here. So the separator is told in a branch, which goes back if no element comes,
  /// and if the parse is stopped before anybody knows.
  /// The element is parsed once. Asked first and parsed again behind the report, it would do twice what
  /// it does beside the input, and lists in lists would cost two to the power of their depth.
  #[inline(never)]
  fn behind_none<'inp, C, K>(
    &mut self,
    lack: Lack,
    at: Offset<'inp, C>,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, Option<Result<U::Output, C::Error>>, C>
  where
    C: Context<'inp>,
    S: Separation<'inp, C, L, T, K>,
    U: Elements<'inp, C, P>,
  {
    let mut branch = inp.begin();
    // The emitter may end the parse with it, but only if there is an element.
    let told = S::tell(lack, at.clone(), &mut branch);
    if let Err(Failure::Halt(halt)) = told {
      // It has stopped the parse, and nothing more is read. That goes back with the branch.
      branch.rollback();
      let mut branch = inp.begin();
      let (found, is_there) = self.found_behind_none(&mut branch);
      branch.rollback();
      if !is_there {
        return no_element(found, inp);
      }
      // It hears of the separator again, and what it said first stands, whatever it says now.
      S::tell(lack, at, inp)?;
      return Err(inp.raise(halt));
    }
    let (found, is_there) = self.found_behind_none(&mut branch);
    if !is_there {
      branch.rollback();
      return no_element(found, inp);
    }
    branch.commit();
    match found {
      Ok(_) => told.and(found),
      Err(_) => found,
    }
  }

  /// What [`found`](Self::found) says, and whether an element is there. It is not if the parse was stopped
  /// before anybody knew, also by a limit of the lexer's that the element has made an error of. One that is
  /// stopped on purpose, or by an emitter that has heard enough or has no memory for more, had an element.
  #[allow(clippy::type_complexity)]
  fn found_behind_none<'inp, C>(
    &mut self,
    inp: &mut Input<'inp, C>,
  ) -> (PResult<'inp, Option<Result<U::Output, C::Error>>, C>, bool)
  where
    C: Context<'inp>,
    U: Elements<'inp, C, P>,
  {
    let found = self.found(inp);
    let is_there = match &found {
      Ok(None) => false,
      Ok(Some(Ok(_))) => true,
      Ok(Some(Err(_))) => inp.which_limit().is_none(),
      Err(failure) => {
        matches!(failure, Failure::Halt(Halt::Stopped { .. })) || inp.is_stopped_by_the_emitter()
      }
    };
    (found, is_there)
  }

  /// The next element or its error, if there is one.
  #[inline(always)]
  fn found<'inp, C>(
    &mut self,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, Option<Result<U::Output, C::Error>>, C>
  where
    C: Context<'inp>,
    U: Elements<'inp, C, P>,
  {
    match self.elements.element(&mut self.parser, inp) {
      Ok(ParseAttempt::Accept(element)) => Ok(Some(Ok(element))),
      Ok(ParseAttempt::Decline) => Ok(None),
      Err(Failure::Error(error)) => Ok(Some(Err(error))),
      Err(halt) => Err(halt),
    }
  }
}

/// What was found where no element is, and the input has gone back. An error is one that the element has
/// made of a limit of the lexer's: what that says is handed out here, so that the stop stands behind it.
fn no_element<'inp, C, T>(
  found: PResult<'inp, Option<Result<T, C::Error>>, C>,
  inp: &mut Input<'inp, C>,
) -> PResult<'inp, Option<Result<T, C::Error>>, C>
where
  C: Context<'inp>,
{
  match found {
    Ok(Some(Err(_))) => Err(inp.fail()),
    found => found,
  }
}

/// How many elements there were so far.
#[derive(Debug, Clone, Copy, Default)]
struct Tally {
  parsed: usize,
  broken: usize,
  /// The container has refused one, and that was told.
  is_full: bool,
}

#[cfg(all(test, any(feature = "std", feature = "alloc")))]
mod tests;
