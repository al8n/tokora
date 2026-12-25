//! A lossless parse, and what it leaves.

use rowan::GreenNode;

use super::{CstProfile, CstText, FinishError, TriviaPolicy, sink::Sink};
use crate::next::{
  alloc::{Alloc, DefaultAlloc},
  context::{Context, ParserContext},
  emitter::Emitter,
  failure::PResult,
  input::{Limits, Parts, Src, State},
  lexer::{KindOf, Lexer},
  memory::DefaultMemory,
  parse::{ParseInput, parse_in},
};

/// The context of a lossless parse: `E` is the grammar's error, and `M` the emitter that hears of
/// errors.
pub type LosslessContext<
  'inp,
  L,
  E,
  M,
  Lang = (),
  A = DefaultAlloc,
  W = DefaultMemory<'inp, L, A>,
> = ParserContext<'inp, L, E, Sink<'inp, L, M, A>, Lang, A, W>;

/// Runs `parser` over `src`, and gives the tree that it has built, whatever came of the parse.
///
/// `emitter` hears of the errors, and `profile` says what the dialect calls things in the tree.
/// [`Limits`] says how much the parse may read, how deep it may go, and whether the source is whole.
/// The parser is a function over a [`LosslessContext`], or over any context whose emitter is a
/// [`CstEmitter`](crate::next::emitter::CstEmitter).
///
/// ```ignore
/// let (cst, out) = parse_lossless::<LosslessContext<'_, Lexer, Error, Verbose<Error>>, _, _>(
///   source, State::default(), Verbose::new(), profile, Limits::DEFAULT, document,
/// );
/// let (tree, errors) = cst.finish(Kind::Document.raw());
/// assert_eq!(tree?.to_string(), source);
/// ```
///
/// The lexer has to give trivia as tokens; that is checked when it is compiled.
#[inline]
pub fn parse_lossless<'inp, C, M, P>(
  src: &'inp Src<'inp, C>,
  state: State<'inp, C>,
  emitter: M,
  profile: CstProfile<KindOf<'inp, C::Lexer>>,
  limits: Limits,
  parser: P,
) -> (
  Cst<'inp, C::Lexer, M, C::Alloc>,
  PResult<'inp, P::Output, C>,
)
where
  C: Context<
      'inp,
      Emitter = Sink<'inp, <C as Context<'inp>>::Lexer, M, <C as Context<'inp>>::Alloc>,
      Alloc: Default,
    >,
  M: Emitter<'inp, C::Lexer, C::Error>,
  P: ParseInput<'inp, C>,
{
  let alloc = C::Alloc::default();
  parse_lossless_in(src, state, emitter, profile, limits, parser, alloc)
}

/// [`parse_lossless`] with the allocator that all of its memory comes from, but for the tree, which is
/// rowan's and lies on the heap of the program.
///
/// Where the log is to lie elsewhere than the rest, a [`Sink`] is made by hand, given to
/// [`parse_in`](crate::next::parse::parse_in) as every emitter is, and taken back with [`Cst::new`].
pub fn parse_lossless_in<'inp, C, M, P>(
  src: &'inp Src<'inp, C>,
  state: State<'inp, C>,
  emitter: M,
  profile: CstProfile<KindOf<'inp, C::Lexer>>,
  limits: Limits,
  parser: P,
  alloc: C::Alloc,
) -> (
  Cst<'inp, C::Lexer, M, C::Alloc>,
  PResult<'inp, P::Output, C>,
)
where
  C: Context<'inp, Emitter = Sink<'inp, <C as Context<'inp>>::Lexer, M, <C as Context<'inp>>::Alloc>>,
  M: Emitter<'inp, C::Lexer, C::Error>,
  P: ParseInput<'inp, C>,
{
  let sink = Sink::new_in(emitter, profile, alloc.clone());
  let parts = Parts {
    limits,
    ..Parts::starting_in(state, sink, alloc)
  };
  let (out, parts) = parse_in::<C, _>(parser, src, parts);
  (Cst::new(parts.emitter), out)
}

/// What a lossless parse has written down.
#[derive(Debug)]
pub struct Cst<'inp, L: Lexer<'inp>, M, A: Alloc = DefaultAlloc> {
  sink: Sink<'inp, L, M, A>,
}

impl<'inp, L: Lexer<'inp>, M, A: Alloc> Cst<'inp, L, M, A> {
  /// What `sink` has written down, once the input has given it back.
  #[inline(always)]
  pub const fn new(sink: Sink<'inp, L, M, A>) -> Self {
    Self { sink }
  }

  /// Says where trivia go in the tree.
  #[inline(always)]
  #[must_use]
  pub fn with_trivia_policy(mut self, policy: TriviaPolicy) -> Self {
    self.sink.set_trivia_policy(policy);
    self
  }

  /// Says how deep the tree may be. Without a word that is [`MAX_TREE_DEPTH`], and a deeper one is
  /// [`FinishError::TooDeep`].
  ///
  /// A long chain is a deep tree: `1 + 1 + 1 ..` with a [node for each fold] is as deep as it has
  /// operators, while the parse itself needed two levels.
  ///
  /// The tree is rowan's, and rowan drops it, shows it and walks it with a function that calls itself for
  /// each level. That takes about 480 bytes of stack a level in a debug build, and 230 in a release one.
  /// **Where the stack is too small for that, the program ends, wherever the tree is dropped.** The
  /// default fits a thread of 2 MiB, [`MIN_SUPPORTED_STACK`], three times over. Whoever allows more
  /// sees to it that each thread which may hold the tree last has the stack for it.
  ///
  /// [node for each fold]: crate::next::pratt::Pratt::with_cst_kinds
  /// [`MAX_TREE_DEPTH`]: super::MAX_TREE_DEPTH
  /// [`MIN_SUPPORTED_STACK`]: super::MIN_SUPPORTED_STACK
  #[inline(always)]
  #[must_use]
  pub fn with_max_tree_depth(mut self, depth: usize) -> Self {
    self.sink.set_max_tree_depth(depth);
    self
  }

  /// How deep the tree may be.
  #[inline(always)]
  pub const fn max_tree_depth(&self) -> usize {
    self.sink.max_tree_depth()
  }

  /// Where trivia go in the tree.
  #[inline(always)]
  pub const fn trivia_policy(&self) -> TriviaPolicy {
    self.sink.trivia_policy()
  }

  /// What the dialect says of its tree.
  #[inline(always)]
  pub const fn profile(&self) -> &CstProfile<KindOf<'inp, L>> {
    self.sink.profile()
  }

  /// The emitter that heard of the errors.
  #[inline(always)]
  pub const fn inner_ref(&self) -> &M {
    self.sink.inner_ref()
  }

  /// The tree of a parse that has read the whole source, under a root of the kind `root`, and the
  /// emitter.
  ///
  /// The text of the tree is the source, byte for byte. What the lexer refused is a token of the gap
  /// kind; what the parser never came to is [`FinishError::UncoveredGap`], and a node that was not
  /// ended is [`FinishError::UnclosedNodes`].
  ///
  /// The tree is rowan's, and lies on the heap of the program whatever the allocator is.
  #[inline]
  pub fn finish(self, root: u16) -> (Result<GreenNode, FinishError>, M)
  where
    L::Offset: TryInto<u32>,
    L::Source: CstText,
  {
    self.sink.into_tree(root, false)
  }

  /// The tree of a parse that ended early: open nodes end here, and the text behind it is a token of
  /// the gap kind.
  #[inline]
  pub fn finish_partial(self, root: u16) -> (Result<GreenNode, FinishError>, M)
  where
    L::Offset: TryInto<u32>,
    L::Source: CstText,
  {
    self.sink.into_tree(root, true)
  }
}
