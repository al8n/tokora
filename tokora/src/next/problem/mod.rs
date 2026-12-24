//! What tokora itself can find wrong with a text: one type for each.
//!
//! A combinator says in its `where` clause which of them it can meet, by std's [`From`]:
//!
//! ```ignore
//! impl<'inp, C, P> ParseInput<'inp, C> for Delimited<P>
//! where
//!   C: Context<'inp>,
//!   C::Error: From<UnexpectedTokenOf<'inp, C>> + From<UnclosedOf<'inp, C>>,
//! ```
//!
//! So a grammar's error covers what the grammar uses, and the compiler checks it: a conversion that
//! is missing is an error where the combinator is used, and names the problem.
//!
//! # A dialect lists them once
//!
//! As bounds of its trait over [`Context`]. They hold wherever the trait does, so a production keeps
//! its single bound:
//!
//! ```ignore
//! trait Sql<'inp>:
//!   Context<'inp, Error: From<UnexpectedTokenOf<'inp, Self>> + From<UnclosedOf<'inp, Self>>>
//! {
//! }
//!
//! fn column<'inp, C: Sql<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, Column, C> { .. }
//! ```

use core::{fmt, marker::PhantomData};

use super::{
  context::Context,
  lexer::{KindOf, Lexer, OffsetOf},
};
#[cfg(feature = "pratt")]
use crate::error::{NonAssociativeChain, PrattLhsHint, PrattRhsHint};
use crate::{
  error::{
    FullContainer, MissingSyntax, MissingToken, SeparatedError, SeparatorPosition, TokenHint,
    TooFew, TooMany, Unclosed, UnexpectedEnd, UnexpectedToken,
  },
  utils::CowStr,
};

/// Something that a parser can find wrong with a text.
///
/// tokora has a type for each thing that its combinators can meet, and those are the implementors
/// here. A dialect, or a combinator of somebody else's, implements it for its own:
///
/// ```ignore
/// struct Reserved(SimpleSpan);
///
/// impl Problem for Reserved {}
/// ```
///
/// A problem becomes the grammar's error by [`From`], and goes to the
/// [`Emitter`](super::Emitter) through [`problem`](super::Emitter::problem).
pub trait Problem {
  /// Which of tokora's own problems it is. An emitter that treats one of them in its own way looks
  /// here.
  const KIND: Option<ProblemKind> = None;
}

/// The problems that tokora's combinators can meet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ProblemKind {
  /// A token stands where the grammar wants another: [`UnexpectedToken`].
  UnexpectedToken,
  /// The text ends where the grammar wants more: [`UnexpectedEot`](crate::error::UnexpectedEot).
  UnexpectedEnd,
  /// An opening delimiter has no partner: [`Unclosed`].
  Unclosed,
  /// A list has fewer items than it needs: [`TooFew`].
  TooFew,
  /// A list has more items than it may have: [`TooMany`].
  TooMany,
  /// A list has more items than its container holds: [`FullContainer`].
  FullContainer,
  /// A separator has no item beside it: [`MissingSyntax`].
  MissingElement,
  /// Two items have no separator between them: [`MissingSeparator<_, _, Between>`](MissingSeparator).
  MissingSeparator,
  /// A list begins without the separator that it needs: [`MissingSeparator<_, _, Leading>`](MissingSeparator).
  MissingLeadingSeparator,
  /// A list ends without the separator that it needs: [`MissingSeparator<_, _, Trailing>`](MissingSeparator).
  MissingTrailingSeparator,
  /// A list begins with a separator, and may not: [`UnexpectedSeparator<_, _, _, Leading>`](UnexpectedSeparator).
  UnexpectedLeadingSeparator,
  /// A list ends with a separator, and may not: [`UnexpectedSeparator<_, _, _, Trailing>`](UnexpectedSeparator).
  UnexpectedTrailingSeparator,
  /// An operator has nothing on its left, or an expression nothing at all: `UnexpectedEoLhs`.
  UnexpectedEndOfLhs,
  /// An operator has nothing on its right: `UnexpectedEoRhs`.
  UnexpectedEndOfRhs,
  /// Two operators that do not associate stand side by side: `NonAssociativeChain`.
  NonAssociativeChain,
}

macro_rules! problems {
  ($($(#[$attr:meta])* $kind:ident: [$($generics:tt)*] $ty:ty $(where $($bound:tt)*)?;)+) => {$(
    $(#[$attr])*
    impl<$($generics)*> Problem for $ty $(where $($bound)*)? {
      const KIND: Option<ProblemKind> = Some(ProblemKind::$kind);
    }
  )+};
}

problems! {
  UnexpectedToken: [T, K: Clone, S, Lang: ?Sized] UnexpectedToken<'_, T, K, S, Lang>;
  UnexpectedEnd: [O, Lang: ?Sized, Set: Clone + 'static] UnexpectedEnd<TokenHint, O, Lang, Set>;
  Unclosed: [Delimiter, S, Lang: ?Sized] Unclosed<Delimiter, S, Lang>;
  TooFew: [S, Lang: ?Sized] TooFew<S, Lang>;
  TooMany: [S, Lang: ?Sized] TooMany<S, Lang>;
  FullContainer: [S, Lang: ?Sized] FullContainer<S, Lang>;
  MissingElement: [O, Lang: ?Sized] MissingSyntax<O, Lang>;
  #[cfg(feature = "pratt")]
  UnexpectedEndOfLhs: [O, Lang: ?Sized, Set: Clone + 'static] UnexpectedEnd<PrattLhsHint, O, Lang, Set>;
  #[cfg(feature = "pratt")]
  UnexpectedEndOfRhs: [O, Lang: ?Sized, Set: Clone + 'static] UnexpectedEnd<PrattRhsHint, O, Lang, Set>;
  #[cfg(feature = "pratt")]
  NonAssociativeChain: [O, Lang: ?Sized] NonAssociativeChain<O, Lang>;
}

// ── separators ─────────────────────────────────────────────────────────────────────────────────

/// Where in a list a separator stands, or is missing, as a type: [`Between`], [`Leading`] or
/// [`Trailing`].
///
/// It is a type so that a list asks for the problems that its own rules can meet, and for no other.
pub trait Position: sealed::Sealed {
  /// The position as a value.
  const POSITION: SeparatorPosition;
  #[doc(hidden)]
  const MISSING: ProblemKind;
}

/// An end of a list: [`Leading`] or [`Trailing`].
pub trait Edge: Position {
  #[doc(hidden)]
  const UNEXPECTED: ProblemKind;
}

mod sealed {
  pub trait Sealed {}
}

macro_rules! positions {
  ($($(#[$doc:meta])* $name:ident: $position:ident, $missing:ident $(, $unexpected:ident)?;)+) => {$(
    $(#[$doc])*
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum $name {}

    impl sealed::Sealed for $name {}

    impl Position for $name {
      const POSITION: SeparatorPosition = SeparatorPosition::$position;
      const MISSING: ProblemKind = ProblemKind::$missing;
    }

    $(impl Edge for $name {
      const UNEXPECTED: ProblemKind = ProblemKind::$unexpected;
    })?
  )+};
}

positions! {
  /// Between two items.
  Between: Element, MissingSeparator;
  /// Before the first item.
  Leading: Leading, MissingLeadingSeparator, UnexpectedLeadingSeparator;
  /// Behind the last item.
  Trailing: Trailing, MissingTrailingSeparator, UnexpectedTrailingSeparator;
}

/// A separator that is wanted and not there.
///
/// `At` says where, as a type. An error that does not care takes them all:
/// `impl<'a, At> From<MissingSeparatorOf<'a, Cx<'a>, At>> for MyError`.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct MissingSeparator<'a, K: Clone, O = usize, At = Between, Lang: ?Sized = ()> {
  name: CowStr,
  token: MissingToken<'a, K, O, Lang>,
  _at: PhantomData<At>,
}

impl<'a, K: Clone, O, At: Position, Lang: ?Sized> MissingSeparator<'a, K, O, At, Lang> {
  /// The separator `name` is missing where `token` says.
  #[inline]
  pub const fn new(name: CowStr, token: MissingToken<'a, K, O, Lang>) -> Self {
    Self {
      name,
      token,
      _at: PhantomData,
    }
  }

  /// Between two items, before the first, or behind the last.
  #[inline]
  pub const fn position(&self) -> SeparatorPosition {
    At::POSITION
  }

  /// The separator's name.
  #[inline]
  pub const fn name(&self) -> &CowStr {
    &self.name
  }

  /// Where it is missing.
  #[inline]
  pub const fn offset(&self) -> &O {
    self.token.offset_ref()
  }

  /// What is missing, and where.
  #[inline]
  pub const fn token(&self) -> &MissingToken<'a, K, O, Lang> {
    &self.token
  }

  /// Its parts: the separator's name, and what is missing where.
  #[inline]
  pub fn into_components(self) -> (CowStr, MissingToken<'a, K, O, Lang>) {
    (self.name, self.token)
  }
}

impl<K: Clone, O, At: Position, Lang: ?Sized> Problem for MissingSeparator<'_, K, O, At, Lang> {
  const KIND: Option<ProblemKind> = Some(At::MISSING);
}

impl<K: Clone, O: fmt::Debug, At: Position, Lang: ?Sized> fmt::Debug
  for MissingSeparator<'_, K, O, At, Lang>
{
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("MissingSeparator")
      .field("position", &At::POSITION)
      .field("name", &self.name)
      .field("offset", self.token.offset_ref())
      .finish()
  }
}

impl<K: Clone, O: fmt::Display, At: Position, Lang: ?Sized> fmt::Display
  for MissingSeparator<'_, K, O, At, Lang>
{
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let position = match At::POSITION {
      SeparatorPosition::Element => "",
      SeparatorPosition::Leading => "leading ",
      SeparatorPosition::Trailing => "trailing ",
    };
    let (name, offset) = (&self.name, self.token.offset_ref());
    write!(f, "missing {position}separator '{name}' at {offset}")
  }
}

/// A separator before the first item of a list or behind the last, where none may stand. Between two
/// items no separator is one too many: there an item is missing.
///
/// `At` says where, as a type. An error that does not care takes both:
/// `impl<'a, At> From<UnexpectedSeparatorOf<'a, Cx<'a>, At>> for MyError`.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct UnexpectedSeparator<'a, T, K: Clone, S, At, Lang: ?Sized = ()> {
  name: CowStr,
  token: UnexpectedToken<'a, T, K, S, Lang>,
  _at: PhantomData<At>,
}

impl<'a, T, K: Clone, S, At: Edge, Lang: ?Sized> UnexpectedSeparator<'a, T, K, S, At, Lang> {
  /// The separator `name` stands where `token` says.
  #[inline]
  pub const fn new(name: CowStr, token: UnexpectedToken<'a, T, K, S, Lang>) -> Self {
    Self {
      name,
      token,
      _at: PhantomData,
    }
  }

  /// Before the first item, or behind the last.
  #[inline]
  pub const fn position(&self) -> SeparatorPosition {
    At::POSITION
  }

  /// The separator's name.
  #[inline]
  pub const fn name(&self) -> &CowStr {
    &self.name
  }

  /// The token that stands there, and its span.
  #[inline]
  pub const fn token(&self) -> &UnexpectedToken<'a, T, K, S, Lang> {
    &self.token
  }

  /// Its parts: the separator's name, and the token that stands there.
  #[inline]
  pub fn into_components(self) -> (CowStr, UnexpectedToken<'a, T, K, S, Lang>) {
    (self.name, self.token)
  }
}

impl<T, K: Clone, S, At: Edge, Lang: ?Sized> Problem
  for UnexpectedSeparator<'_, T, K, S, At, Lang>
{
  const KIND: Option<ProblemKind> = Some(At::UNEXPECTED);
}

impl<T, K: Clone, S: fmt::Debug, At: Edge, Lang: ?Sized> fmt::Debug
  for UnexpectedSeparator<'_, T, K, S, At, Lang>
{
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("UnexpectedSeparator")
      .field("position", &At::POSITION)
      .field("name", &self.name)
      .field("span", self.token.span_ref())
      .finish()
  }
}

impl<T, K: Clone, S, At: Edge, Lang: ?Sized> fmt::Display
  for UnexpectedSeparator<'_, T, K, S, At, Lang>
{
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let (position, name) = (At::POSITION, &self.name);
    write!(f, "unexpected {position} separator '{name}'")
  }
}

/// The position becomes a value.
impl<'a, T, K: Clone, S, At: Edge, Lang: ?Sized> From<UnexpectedSeparator<'a, T, K, S, At, Lang>>
  for SeparatedError<'a, T, K, S, Lang>
{
  #[inline]
  fn from(problem: UnexpectedSeparator<'a, T, K, S, At, Lang>) -> Self {
    Self::new(At::POSITION, problem.token).with_name(problem.name)
  }
}

// ── each problem in the words of a context ─────────────────────────────────────────────────────

type L<'inp, C> = <C as Context<'inp>>::Lexer;
type T<'inp, C> = <L<'inp, C> as Lexer<'inp>>::Token;
type K<'inp, C> = KindOf<'inp, L<'inp, C>>;
type O<'inp, C> = OffsetOf<'inp, L<'inp, C>>;
type S<'inp, C> = <L<'inp, C> as Lexer<'inp>>::Span;
type G<'inp, C> = <C as Context<'inp>>::Lang;

/// A token that stands where a grammar over `C` wants another.
pub type UnexpectedTokenOf<'inp, C> =
  UnexpectedToken<'inp, T<'inp, C>, K<'inp, C>, S<'inp, C>, G<'inp, C>>;

/// The end of a text where a grammar over `C` wants more.
pub type UnexpectedEndOf<'inp, C> = UnexpectedEnd<TokenHint, O<'inp, C>, G<'inp, C>, K<'inp, C>>;

/// An opening delimiter without its partner. `D` is the pair, for an error that tells pairs apart by
/// type; [`Unclosed::kind`] tells them apart by value.
pub type UnclosedOf<'inp, C, D = ()> = Unclosed<D, S<'inp, C>, G<'inp, C>>;

/// A list with fewer items than it needs.
pub type TooFewOf<'inp, C> = TooFew<S<'inp, C>, G<'inp, C>>;

/// A list with more items than it may have.
pub type TooManyOf<'inp, C> = TooMany<S<'inp, C>, G<'inp, C>>;

/// A list with more items than its container holds.
pub type FullContainerOf<'inp, C> = FullContainer<S<'inp, C>, G<'inp, C>>;

/// A separator without an item beside it.
pub type MissingElementOf<'inp, C> = MissingSyntax<O<'inp, C>, G<'inp, C>>;

/// A separator that is wanted and not there.
pub type MissingSeparatorOf<'inp, C, At = Between> =
  MissingSeparator<'inp, K<'inp, C>, O<'inp, C>, At, G<'inp, C>>;

/// A separator at an end of a list, where none may stand.
pub type UnexpectedSeparatorOf<'inp, C, At> =
  UnexpectedSeparator<'inp, T<'inp, C>, K<'inp, C>, S<'inp, C>, At, G<'inp, C>>;

/// An operator without a left operand, or an expression that is empty.
#[cfg(feature = "pratt")]
#[cfg_attr(docsrs, doc(cfg(feature = "pratt")))]
pub type UnexpectedEndOfLhsOf<'inp, C> = crate::error::UnexpectedEoLhs<O<'inp, C>, G<'inp, C>>;

/// An operator without a right operand.
#[cfg(feature = "pratt")]
#[cfg_attr(docsrs, doc(cfg(feature = "pratt")))]
pub type UnexpectedEndOfRhsOf<'inp, C> = crate::error::UnexpectedEoRhs<O<'inp, C>, G<'inp, C>>;

/// Two operators side by side that do not associate.
#[cfg(feature = "pratt")]
#[cfg_attr(docsrs, doc(cfg(feature = "pratt")))]
pub type NonAssociativeChainOf<'inp, C> = NonAssociativeChain<O<'inp, C>, G<'inp, C>>;

#[cfg(all(test, any(feature = "std", feature = "alloc")))]
mod tests;
