//! A parser with its options by name.

use core::{fmt, marker::PhantomData};

use super::*;
use crate::next::{
  alloc::{Alloc, DefaultAlloc, NewIn as _},
  context::{FatalContext, ParserContext},
  emitter::{Emitter, Fatal},
  input::{Limits, Offset, Parts, Src, State},
  lexer::Lexer,
  memory::DefaultMemory,
};

/// A parser with all that it needs to run: an emitter, limits, and the lexer's first state.
///
/// ```ignore
/// // Ends at the first error.
/// let sum = Parser::new(sum).parse_str("1 + 2")?;
///
/// // Keeps every error, and refuses what is nested deeper than 64 levels.
/// let mut told = Verbose::new();
/// let document = Parser::new(document)
///   .with_emitter(&mut told)
///   .with_limits(Limits { levels: 64, ..Limits::DEFAULT })
///   .parse_str(text)?;
///
/// // Takes nothing from the heap of the program.
/// let document = Parser::new(document).with_alloc(&arena).parse_str(text)?;
/// ```
///
/// The [context](Context) `C` needs no name if the grammar says which lexer and which error it is
/// for. If it leaves them open, the result does: `let out: Result<_, Failure<MyError>> = ..`. For a
/// context of one's own there is [`parse_with`](super::parse_with()).
///
/// The parser need not come to the end of the source: a grammar that wants that says so with
/// [`Input::is_end`].
pub struct Parser<P, C, M = Fatal, S = FirstState, A = DefaultAlloc> {
  parser: P,
  emitter: M,
  state: S,
  limits: Limits,
  alloc: A,
  _context: PhantomData<fn(C)>,
}

/// A lexer's own first state: what [`Default`] gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FirstState;

/// A state that a caller gave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Given<S>(S);

/// The state in which a lexer begins: [`FirstState`], or one that was [`Given`].
pub trait Begins<S>: sealed::Sealed {
  #[doc(hidden)]
  fn state(self) -> S;
}

mod sealed {
  pub trait Sealed {}
  impl Sealed for super::FirstState {}
  impl<S> Sealed for super::Given<S> {}
}

impl<S: Default> Begins<S> for FirstState {
  #[inline]
  fn state(self) -> S {
    S::default()
  }
}

impl<S> Begins<S> for Given<S> {
  #[inline]
  fn state(self) -> S {
    self.0
  }
}

impl<'inp, P, L, E, Lang> Parser<P, FatalContext<'inp, L, E, Lang>>
where
  L: Lexer<'inp>,
  Lang: ?Sized,
{
  /// `parser`, ending at the first error, within [`Limits::DEFAULT`].
  #[inline]
  pub const fn new(parser: P) -> Self {
    Self {
      parser,
      emitter: Fatal,
      state: FirstState,
      limits: Limits::DEFAULT,
      alloc: DEFAULT_ALLOC,
      _context: PhantomData,
    }
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
const DEFAULT_ALLOC: DefaultAlloc = std::alloc::Global;
#[cfg(not(any(feature = "std", feature = "alloc")))]
const DEFAULT_ALLOC: DefaultAlloc = crate::next::alloc::NoHeap;

impl<P, C, M, S, A> Parser<P, C, M, S, A> {
  /// The parser that this holds.
  #[inline]
  pub const fn get_ref(&self) -> &P {
    &self.parser
  }

  /// The parser that this holds, to change.
  #[inline]
  pub const fn get_mut(&mut self) -> &mut P {
    &mut self.parser
  }

  /// Gives the parser back, and drops the rest.
  #[inline]
  pub fn into_inner(self) -> P {
    self.parser
  }
}

impl<'inp, P, L, E, M, Lang: ?Sized, W, S, A>
  Parser<P, ParserContext<'inp, L, E, M, Lang, A, W>, M, S, A>
{
  /// Errors go to `emitter`. One that is lent, `&mut emitter`, is there when the parse is over.
  #[inline]
  pub fn with_emitter<M2>(
    self,
    emitter: M2,
  ) -> Parser<P, ParserContext<'inp, L, E, M2, Lang, A, W>, M2, S, A> {
    Parser {
      parser: self.parser,
      emitter,
      state: self.state,
      limits: self.limits,
      alloc: self.alloc,
      _context: PhantomData,
    }
  }
}

impl<'inp, P, L, E, M, Lang, S, A> Parser<P, WithAlloc<'inp, L, E, M, Lang, A>, M, S, A>
where
  L: Lexer<'inp>,
  Lang: ?Sized,
  A: Alloc,
{
  /// All memory comes from `alloc`: see [`alloc`](crate::next::alloc).
  #[inline]
  pub fn with_alloc<B: Alloc>(
    self,
    alloc: B,
  ) -> Parser<P, WithAlloc<'inp, L, E, M, Lang, B>, M, S, B> {
    Parser {
      parser: self.parser,
      emitter: self.emitter,
      state: self.state,
      limits: self.limits,
      alloc,
      _context: PhantomData,
    }
  }
}

/// A context whose window lies in its allocator.
type WithAlloc<'inp, L, E, M, Lang, A> =
  ParserContext<'inp, L, E, M, Lang, A, DefaultMemory<'inp, L, A>>;

impl<P, C, M, S, A> Parser<P, C, M, S, A> {
  /// What the parse may use, and whether its source is whole.
  #[inline]
  #[must_use]
  pub fn with_limits(self, limits: Limits) -> Self {
    Self { limits, ..self }
  }

  /// The lexer begins in `state`.
  #[inline]
  pub fn with_state<T>(self, state: T) -> Parser<P, C, M, Given<T>, A> {
    Parser {
      parser: self.parser,
      emitter: self.emitter,
      state: Given(state),
      limits: self.limits,
      alloc: self.alloc,
      _context: PhantomData,
    }
  }
}

impl<'inp, P, C, M, S, A> Parser<P, C, M, S, A>
where
  C: Context<'inp, Emitter = M, Alloc = A>,
  M: Emitter<'inp, C::Lexer, C::Error>,
  P: ParseInput<'inp, C>,
  S: Begins<State<'inp, C>>,
  A: Alloc,
{
  /// Runs the parser over `src`.
  #[inline]
  pub fn parse(self, src: &'inp Src<'inp, C>) -> PResult<'inp, P::Output, C> {
    self.run(src).0
  }

  /// Runs the parser over `src`, and gives the emitter back.
  #[inline]
  pub fn run(mut self, src: &'inp Src<'inp, C>) -> (PResult<'inp, P::Output, C>, M) {
    let mut inp = Input::from_parts(
      src,
      Parts {
        at: Offset::<'inp, C>::default(),
        state: self.state.state(),
        emitter: self.emitter,
        limits: self.limits,
        memory: C::Memory::new_in(self.alloc.clone()),
        alloc: self.alloc,
        refused_items: 0,
      },
    );
    let out = self.parser.parse_input(&mut inp);
    (out, inp.into_emitter())
  }

  /// [`parse`](Self::parse) over a text, or over what stands for one: a `&String`, a `&HipStr`.
  #[inline]
  pub fn parse_str(self, src: &'inp str) -> PResult<'inp, P::Output, C>
  where
    C: Context<'inp, Lexer: Lexer<'inp, Source = str>>,
  {
    self.parse(src)
  }

  /// [`parse`](Self::parse) over bytes, or over what stands for them: a `&Vec<u8>`, a `&Bytes`.
  #[inline]
  pub fn parse_slice(self, src: &'inp [u8]) -> PResult<'inp, P::Output, C>
  where
    C: Context<'inp, Lexer: Lexer<'inp, Source = [u8]>>,
  {
    self.parse(src)
  }
}

impl<P, C, M, S, A> fmt::Debug for Parser<P, C, M, S, A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Parser")
      .field("limits", &self.limits)
      .finish_non_exhaustive()
  }
}
