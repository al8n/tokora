//! What the moved tests have in common.

#![allow(unused_imports, unused_macros)]

pub use tokora::{
  ScanLookahead, Token as TokenT,
  container::Container,
  error::{
    FullContainer, MissingSyntax, TooFew, TooMany, Unclosed, UnexpectedEnd, UnexpectedEot,
    UnexpectedToken,
  },
  input::{Balance, DelimClass, Hole},
  logos::{self, Logos},
  next::{
    Ahead, Answer, Context, Emitter, Failure, FatalContext, Halt, Input, Limits, PResult,
    ParseAttempt, ParseInput, ParseState, ParserContext, TryParseInput,
    alloc::DefaultAlloc,
    combinator::repetition::{Capacity, Endless, Limited, Room},
    combinator::{
      Action, Any, Collect, Decide, angles, any, braces, brackets, delimited, empty, expect, fail,
      fail_with, ident, ident_except, just, keyword, keyword_exact, labelled, list, opt, parens,
      peek_kind, punct, separated1, todo, try_angles, try_braces, try_brackets, try_delimited,
      try_expect, try_parens, until, while_head, while_kind,
    },
    emitter::{Fatal, Silent, Verbose},
    input::SessionPointId,
    lexer::logos::LogosLexer,
    memory::{Heap, Ring, Slot},
    parse::{Branch, ParseChoice, ParseTokenChoice, parse, parse_with},
    problem::{
      Edge, MissingSeparator, Position, UnclosedOf, UnexpectedEndOf, UnexpectedSeparator,
      UnexpectedTokenOf,
    },
    punct::{Pair, Punct},
  },
  punct::*,
  slice::Sliced,
  span::{Located, SimpleSpan, Spanned},
  token::{IdentifierToken, KeywordToken},
  types::{Ident, Keyword},
  utils::{
    ArrayDeque, CowStr, Expected, Ignored,
    typenum::{U1, U2, U3},
  },
};

pub use crate::common::{E, Token, TokenKind};

#[cfg(feature = "pratt")]
pub use crate::common::Power;
pub use crate::common::{WallClock, bounded_wait};
pub use tokora::state::RecursionLimiter;
#[cfg(feature = "pratt")]
pub use tokora::{
  error::{
    MaybeTerminal, NonAssociativeChain, RecursionLimitReached, UnexpectedEoLhs, UnexpectedEoRhs,
  },
  next::pratt::{
    Pratt, PrattInfix, PrattLHS, PrattPower, PrattRHS, PrattTable, PrattToken, Precedenced, pratt,
  },
};

pub type TestLexer<'a> = LogosLexer<'a, Token>;

/// What the tests' productions ask of their context.
pub trait TestCx<'inp, E = ()>:
  Context<'inp, Lexer = TestLexer<'inp>, Error = E, Lang = (), Alloc = DefaultAlloc>
{
}

impl<'inp, E, C> TestCx<'inp, E> for C where
  C: Context<'inp, Lexer = TestLexer<'inp>, Error = E, Lang = (), Alloc = DefaultAlloc>
{
}

/// What a function asks that has nothing to do with the error.
pub trait AnyCx<'inp>:
  Context<'inp, Lexer = TestLexer<'inp>, Lang = (), Alloc = DefaultAlloc>
{
}

impl<'inp, C> AnyCx<'inp> for C where
  C: Context<'inp, Lexer = TestLexer<'inp>, Lang = (), Alloc = DefaultAlloc>
{
}

/// The context that most of them run in.
pub type Cx<'inp, E = ()> = FatalContext<'inp, TestLexer<'inp>, E>;

/// The next token, which has to be of `kind`.
pub fn token<'inp, Ctx: TestCx<'inp>>(
  inp: &mut Input<'inp, Ctx>,
  kind: TokenKind,
) -> PResult<'inp, Token, Ctx> {
  expect(|t: &Token| {
    if t.kind() == kind {
      Ok(())
    } else {
      Err(Expected::one(kind))
    }
  })
  .parse_input(inp)
}

/// Runs a parser over a text. None of these tests comes to a stop.
pub fn run<'inp, E, P>(mut parser: P, src: &'inp str) -> Result<P::Output, E>
where
  E: From<()> + 'inp,
  P: ParseInput<'inp, Cx<'inp, E>>,
{
  let mut inp = Input::<Cx<'inp, E>>::new(src, Fatal);
  parser
    .parse_input(&mut inp)
    .map_err(|failure| match failure {
      Failure::Error(error) => error,
      Failure::Halt(halt) => panic!("{halt}"),
    })
}

/// [`run`] with the failure as it is, for a parser that comes to a stop.
pub fn run_failing<'inp, E, P>(
  mut parser: P,
  src: &'inp str,
) -> Result<P::Output, Failure<E, usize>>
where
  E: From<()> + 'inp,
  P: ParseInput<'inp, Cx<'inp, E>>,
{
  parser.parse_input(&mut Input::<Cx<'inp, E>>::new(src, Fatal))
}

/// [`run`] under a limit of nested levels. A stop is the error that it converts into.
pub fn run_limited<'inp, E, P>(levels: usize, mut parser: P, src: &'inp str) -> Result<P::Output, E>
where
  E: From<()> + From<Halt> + 'inp,
  P: ParseInput<'inp, Cx<'inp, E>>,
{
  let limits = Limits {
    levels,
    ..Limits::DEFAULT
  };
  let mut inp = Input::<Cx<'inp, E>>::with(src, Default::default(), Fatal, limits);
  parser.parse_input(&mut inp).map_err(Failure::into_error)
}

/// [`run_limited`] with the caller's own emitter.
pub fn run_into<'inp, E, M, P>(
  levels: usize,
  mut parser: P,
  src: &'inp str,
  emitter: &'inp mut M,
) -> Result<P::Output, E>
where
  E: From<Halt> + 'inp,
  M: Emitter<'inp, TestLexer<'inp>, E> + 'inp,
  P: ParseInput<'inp, ParserContext<'inp, TestLexer<'inp>, E, &'inp mut M>>,
{
  let limits = Limits {
    levels,
    ..Limits::DEFAULT
  };
  let mut inp = Input::<ParserContext<'inp, TestLexer<'inp>, E, &'inp mut M>>::with(
    src,
    Default::default(),
    emitter,
    limits,
  );
  parser.parse_input(&mut inp).map_err(Failure::into_error)
}

/// The nested levels in use.
pub fn levels_used<'inp, C: Context<'inp>>(inp: &Input<'inp, C>, limit: usize) -> usize {
  limit - inp.levels_left()
}

/// Runs a parser with an emitter that lets it go on.
pub fn run_verbose<'inp, E, P>(mut parser: P, src: &'inp str) -> Result<P::Output, E>
where
  E: From<()> + 'inp,
  P: ParseInput<'inp, ParserContext<'inp, TestLexer<'inp>, E, Verbose<E>>>,
{
  let mut inp =
    Input::<ParserContext<'inp, TestLexer<'inp>, E, Verbose<E>>>::new(src, Verbose::new());
  parser
    .parse_input(&mut inp)
    .map_err(|failure| failure.error().expect("no stop"))
}

/// Runs a parser with an emitter that hears nothing, and so goes on after each error.
pub fn run_silent<'inp, E, P>(mut parser: P, src: &'inp str) -> Result<P::Output, E>
where
  E: From<()> + 'inp,
  P: ParseInput<'inp, ParserContext<'inp, TestLexer<'inp>, E, Silent>>,
{
  let mut inp = Input::<ParserContext<'inp, TestLexer<'inp>, E, Silent>>::new(src, Silent);
  parser
    .parse_input(&mut inp)
    .map_err(|failure| failure.error().expect("no stop"))
}

/// [`run`] over a memory that keeps nothing.
pub fn run_with_no_memory<'inp, E, P>(mut parser: P, src: &'inp str) -> Result<P::Output, E>
where
  E: From<()> + 'inp,
  P: ParseInput<'inp, ParserContext<'inp, TestLexer<'inp>, E, Fatal, (), DefaultAlloc, ()>>,
{
  parser
    .parse_input(&mut Input::new(src, Fatal))
    .map_err(|failure| failure.error().expect("no stop"))
}

/// [`run_verbose`] over a memory that keeps nothing.
pub fn run_verbose_with_no_memory<'inp, E, P>(mut parser: P, src: &'inp str) -> Result<P::Output, E>
where
  E: From<()> + 'inp,
  P: ParseInput<'inp, ParserContext<'inp, TestLexer<'inp>, E, Verbose<E>, (), DefaultAlloc, ()>>,
{
  parser
    .parse_input(&mut Input::new(src, Verbose::new()))
    .map_err(|failure| failure.error().expect("no stop"))
}

impl<'a, K: Clone, O, At: Position, Lang: ?Sized> From<MissingSeparator<'a, K, O, At, Lang>> for E {
  fn from(_: MissingSeparator<'a, K, O, At, Lang>) -> Self {
    E
  }
}

impl<'a, T, K: Clone, S, At: Edge, Lang: ?Sized> From<UnexpectedSeparator<'a, T, K, S, At, Lang>>
  for E
{
  fn from(_: UnexpectedSeparator<'a, T, K, S, At, Lang>) -> Self {
    E
  }
}

/// Runs a parser with an emitter that hears nothing.
macro_rules! ignored_parser {
  ($parser:expr, $src:expr) => {
    $parser(&mut Input::<ParserContext<'_, TestLexer<'_>, _, Silent>>::new($src, Silent))
      .map_err(|failure| failure.error().expect("no stop"))
  };
}
pub(crate) use ignored_parser;

pub type OneAhead<'inp> = ParserContext<
  'inp,
  TestLexer<'inp>,
  (),
  Silent,
  (),
  DefaultAlloc,
  Ring<Slot<'inp, TestLexer<'inp>>, 1>,
>;

/// Over a memory of one token.
macro_rules! small_window {
  ($parser:expr, $src:expr) => {
    $parser(&mut Input::<OneAhead<'_>>::new($src, Silent))
      .map_err(|failure: Failure<()>| failure.error().expect("no stop"))
  };
}
pub(crate) use small_window;

/// Over an emitter that hears nothing.
macro_rules! silent_parser {
  ($parser:expr, $src:expr) => {
    run_silent($parser, $src)
  };
}
pub(crate) use silent_parser;

/// Over a memory that keeps nothing.
macro_rules! blackhole_parser {
  ($parser:expr, $src:expr) => {
    $parser(&mut Input::<
      ParserContext<'_, TestLexer<'_>, (), Silent, (), DefaultAlloc, ()>,
    >::new($src, Silent))
    .map_err(|failure: Failure<()>| failure.error().expect("no stop"))
  };
}
pub(crate) use blackhole_parser;
