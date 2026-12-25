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
  delimiter::DelimiterKind,
  error::{
    FullContainer, MissingSyntax, MissingToken, SeparatedError, SeparatorPosition, TokenHint,
    TooFew, TooMany, Unclosed, UnexpectedEnd, UnexpectedToken,
  },
  utils::{CowStr, Expected},
};

/// Something that a parser can find wrong with a text that lexer `L` reads.
///
/// tokora has a type for each thing that its combinators can meet, and those are the implementors
/// here. A dialect, or a combinator of somebody else's, implements it for its own:
///
/// ```ignore
/// struct Reserved(SimpleSpan);
///
/// impl<'inp, L: Lexer<'inp>> Problem<'inp, L> for Reserved {}
/// ```
///
/// A problem becomes the grammar's error by [`From`], and goes to the
/// [`Emitter`](super::Emitter) through [`problem`](super::Emitter::problem).
pub trait Problem<'inp, L: Lexer<'inp>> {
  /// Which of tokora's own problems it is. An emitter that treats one of them in its own way looks
  /// here.
  const KIND: Option<ProblemKind> = None;

  /// What it says, if it is one of tokora's own. An emitter that has words of its own for it reads
  /// it here, whatever the grammar's error is.
  #[inline]
  fn view(&self) -> Option<ProblemView<'_, 'inp, L>> {
    None
  }
}

/// One of tokora's own problems, whatever lexer reads the text.
///
/// A grammar's error has one [`From`] for each problem that the grammar can meet: then the compiler
/// says where one is missing, and each keeps what it says. A quick script may take them with one impl
/// instead, and gives that up: a problem that tokora learns to find later is taken without a word.
///
/// Beside that impl there can be no other `From` of a type that is not the script's own, such as the
/// `()` that is Logos' error by default (E0119). A lexer whose error is a type of the script's own has
/// one beside it.
///
/// ```ignore
/// enum MyError {
///   Lexer(LexError),
///   Syntax(ProblemKind),
/// }
///
/// impl<P: BuiltIn> From<P> for MyError {
///   fn from(_: P) -> Self {
///     Self::Syntax(P::KIND)
///   }
/// }
/// ```
pub trait BuiltIn: sealed::Sealed {
  /// Which one it is.
  const KIND: ProblemKind;
}

/// What one of tokora's own problems says, in the words of lexer `L`: see [`Problem::view`].
///
/// ```ignore
/// fn problem<P: Problem<'inp, L>>(&mut self, span: L::Span, problem: P) -> Result<(), E>
/// where
///   E: From<P>,
/// {
///   if let Some(ProblemView::MissingSeparator { expected: Some(comma), .. }) = problem.view() {
///     writeln!(self.0, "{comma} between two arguments"); // expected ',' between two arguments
///   }
///   ..
/// }
/// ```
#[non_exhaustive]
pub enum ProblemView<'a, 'inp, L: Lexer<'inp>> {
  /// A token stands where the grammar wants another: [`UnexpectedToken`].
  #[non_exhaustive]
  UnexpectedToken {
    /// The token that stands there, if it is known.
    found: Option<&'a L::Token>,
    /// What the grammar wants, if it said so.
    expected: Option<&'a Expected<'inp, KindOf<'inp, L>>>,
  },
  /// The text ends where the grammar wants more: [`UnexpectedEot`](crate::error::UnexpectedEot).
  #[non_exhaustive]
  UnexpectedEnd {
    /// Where it ends.
    at: &'a L::Offset,
    /// What the grammar wants, if it said so.
    expected: Option<&'a Expected<'static, KindOf<'inp, L>>>,
  },
  /// An opening delimiter has no partner: [`Unclosed`].
  #[non_exhaustive]
  Unclosed {
    /// The mark that opens.
    open: &'a L::Span,
    /// Which pair it is.
    pair: DelimiterKind,
    /// How the pair is called.
    name: &'a str,
  },
  /// A list has fewer items than it needs: [`TooFew`].
  #[non_exhaustive]
  TooFew {
    /// How many it has.
    found: usize,
    /// How many it needs.
    least: usize,
  },
  /// A list has more items than it may have: [`TooMany`].
  #[non_exhaustive]
  TooMany {
    /// How many it has.
    found: usize,
    /// How many it may have.
    most: usize,
  },
  /// A list has more items than its container holds: [`FullContainer`].
  #[non_exhaustive]
  FullContainer {
    /// How many it holds.
    capacity: usize,
  },
  /// A separator has no item beside it: [`MissingSyntax`].
  #[non_exhaustive]
  MissingElement {
    /// Where the item is missing.
    at: &'a L::Offset,
  },
  /// A separator is wanted and not there: [`MissingSeparator`].
  #[non_exhaustive]
  MissingSeparator {
    /// Between two items, before the first, or behind the last.
    position: SeparatorPosition,
    /// Where it is missing.
    at: &'a L::Offset,
    /// How it is called.
    name: &'a str,
    /// Its kind.
    expected: Option<&'a Expected<'inp, KindOf<'inp, L>>>,
  },
  /// A separator stands at an end of a list where none may stand: [`UnexpectedSeparator`].
  #[non_exhaustive]
  UnexpectedSeparator {
    /// Before the first item, or behind the last.
    position: SeparatorPosition,
    /// How it is called.
    name: &'a str,
    /// Its token.
    found: Option<&'a L::Token>,
  },
  /// An operator has nothing on its left, or an expression nothing at all: `UnexpectedEoLhs`.
  #[cfg(feature = "pratt")]
  #[cfg_attr(docsrs, doc(cfg(feature = "pratt")))]
  #[non_exhaustive]
  UnexpectedEndOfLhs {
    /// Where the operand is missing.
    at: &'a L::Offset,
  },
  /// An operator has nothing on its right: `UnexpectedEoRhs`.
  #[cfg(feature = "pratt")]
  #[cfg_attr(docsrs, doc(cfg(feature = "pratt")))]
  #[non_exhaustive]
  UnexpectedEndOfRhs {
    /// Where the operand is missing.
    at: &'a L::Offset,
  },
  /// Two operators that do not associate stand side by side: `NonAssociativeChain`.
  #[cfg(feature = "pratt")]
  #[cfg_attr(docsrs, doc(cfg(feature = "pratt")))]
  #[non_exhaustive]
  NonAssociativeChain {
    /// Where the second one stands.
    at: &'a L::Offset,
  },
}

impl<'inp, L: Lexer<'inp>> Clone for ProblemView<'_, 'inp, L> {
  #[inline]
  fn clone(&self) -> Self {
    *self
  }
}

impl<'inp, L: Lexer<'inp>> Copy for ProblemView<'_, 'inp, L> {}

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

macro_rules! built_in {
  ($($(#[$attr:meta])* $kind:path => [$($generics:tt)*] $ty:ty;)+) => {$(
    $(#[$attr])*
    impl<$($generics)*> sealed::Sealed for $ty {}

    $(#[$attr])*
    impl<$($generics)*> BuiltIn for $ty {
      const KIND: ProblemKind = $kind;
    }
  )+};
}

built_in! {
  ProblemKind::UnexpectedToken => [T, K: Clone, S, Lang: ?Sized] UnexpectedToken<'_, T, K, S, Lang>;
  ProblemKind::UnexpectedEnd => [O, Lang: ?Sized, Set: Clone + 'static] UnexpectedEnd<TokenHint, O, Lang, Set>;
  ProblemKind::Unclosed => [Delimiter, S, Lang: ?Sized] Unclosed<Delimiter, S, Lang>;
  ProblemKind::TooFew => [S, Lang: ?Sized] TooFew<S, Lang>;
  ProblemKind::TooMany => [S, Lang: ?Sized] TooMany<S, Lang>;
  ProblemKind::FullContainer => [S, Lang: ?Sized] FullContainer<S, Lang>;
  ProblemKind::MissingElement => [O, Lang: ?Sized] MissingSyntax<O, Lang>;
  At::MISSING => [K: Clone, O, At: Position, Lang: ?Sized] MissingSeparator<'_, K, O, At, Lang>;
  At::UNEXPECTED => [T, K: Clone, S, At: Edge, Lang: ?Sized] UnexpectedSeparator<'_, T, K, S, At, Lang>;
  #[cfg(feature = "pratt")]
  ProblemKind::UnexpectedEndOfLhs => [O, Lang: ?Sized, Set: Clone + 'static] UnexpectedEnd<PrattLhsHint, O, Lang, Set>;
  #[cfg(feature = "pratt")]
  ProblemKind::UnexpectedEndOfRhs => [O, Lang: ?Sized, Set: Clone + 'static] UnexpectedEnd<PrattRhsHint, O, Lang, Set>;
  #[cfg(feature = "pratt")]
  ProblemKind::NonAssociativeChain => [O, Lang: ?Sized] NonAssociativeChain<O, Lang>;
}

macro_rules! problems {
  ($($(#[$attr:meta])* [$($generics:tt)*] $ty:ty, $problem:ident => $view:expr;)+) => {$(
    $(#[$attr])*
    impl<'inp, L: Lexer<'inp>, $($generics)*> Problem<'inp, L> for $ty {
      const KIND: Option<ProblemKind> = Some(<Self as BuiltIn>::KIND);

      #[inline]
      fn view(&self) -> Option<ProblemView<'_, 'inp, L>> {
        let $problem = self;
        Some($view)
      }
    }
  )+};
}

problems! {
  [Lang: ?Sized] UnexpectedToken<'inp, L::Token, KindOf<'inp, L>, L::Span, Lang>,
    problem => ProblemView::UnexpectedToken {
      found: problem.found(),
      expected: problem.expected(),
    };
  [Lang: ?Sized] UnexpectedEnd<TokenHint, L::Offset, Lang, KindOf<'inp, L>>,
    problem => ProblemView::UnexpectedEnd {
      at: problem.offset_ref(),
      expected: problem.expected(),
    };
  [Delimiter, Lang: ?Sized] Unclosed<Delimiter, L::Span, Lang>,
    problem => ProblemView::Unclosed {
      open: problem.span_ref(),
      pair: problem.kind(),
      name: problem.name_ref(),
    };
  [Lang: ?Sized] TooFew<L::Span, Lang>,
    problem => ProblemView::TooFew {
      found: problem.nums(),
      least: problem.limit(),
    };
  [Lang: ?Sized] TooMany<L::Span, Lang>,
    problem => ProblemView::TooMany {
      found: problem.nums(),
      most: problem.limit(),
    };
  [Lang: ?Sized] FullContainer<L::Span, Lang>,
    problem => ProblemView::FullContainer {
      capacity: problem.capacity(),
    };
  [Lang: ?Sized] MissingSyntax<L::Offset, Lang>,
    problem => ProblemView::MissingElement {
      at: problem.offset_ref(),
    };
  #[cfg(feature = "pratt")]
  [Lang: ?Sized, Set: Clone + 'static] UnexpectedEnd<PrattLhsHint, L::Offset, Lang, Set>,
    problem => ProblemView::UnexpectedEndOfLhs {
      at: problem.offset_ref(),
    };
  #[cfg(feature = "pratt")]
  [Lang: ?Sized, Set: Clone + 'static] UnexpectedEnd<PrattRhsHint, L::Offset, Lang, Set>,
    problem => ProblemView::UnexpectedEndOfRhs {
      at: problem.offset_ref(),
    };
  #[cfg(feature = "pratt")]
  [Lang: ?Sized] NonAssociativeChain<L::Offset, Lang>,
    problem => ProblemView::NonAssociativeChain {
      at: problem.offset_ref(),
    };
  [At: Position, Lang: ?Sized] MissingSeparator<'inp, KindOf<'inp, L>, L::Offset, At, Lang>,
    problem => ProblemView::MissingSeparator {
      position: At::POSITION,
      at: problem.token.offset_ref(),
      name: problem.name.as_str(),
      expected: problem.token.expected(),
    };
  [At: Edge, Lang: ?Sized] UnexpectedSeparator<'inp, L::Token, KindOf<'inp, L>, L::Span, At, Lang>,
    problem => ProblemView::UnexpectedSeparator {
      position: At::POSITION,
      name: problem.name.as_str(),
      found: problem.token.found(),
    };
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

// `()`, the error of a grammar that only says whether a text is one, takes every problem. The rest
// of them are converted beside their types.
impl<D, S, Lang: ?Sized> From<Unclosed<D, S, Lang>> for () {
  #[inline]
  fn from(_: Unclosed<D, S, Lang>) -> Self {}
}

impl<K: Clone, O, At, Lang: ?Sized> From<MissingSeparator<'_, K, O, At, Lang>> for () {
  #[inline]
  fn from(_: MissingSeparator<'_, K, O, At, Lang>) -> Self {}
}

impl<T, K: Clone, S, At, Lang: ?Sized> From<UnexpectedSeparator<'_, T, K, S, At, Lang>> for () {
  #[inline]
  fn from(_: UnexpectedSeparator<'_, T, K, S, At, Lang>) -> Self {}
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
