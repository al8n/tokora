//! A lossless parse, and what it leaves.

use rowan::GreenNode;

use super::{CstProfile, CstText, FinishError, TriviaPolicy, sink::Sink};
use crate::next::{
  context::{Context, ParserContext},
  emitter::Emitter,
  failure::PResult,
  input::{Input, Limits, Src, State},
  lexer::{KindOf, Lexer},
  memory::DefaultMemory,
  parse::ParseInput,
};

/// The context of a lossless parse: `E` is the grammar's error, and `M` the emitter that hears of
/// errors.
pub type LosslessContext<'inp, L, E, M, Lang = (), W = DefaultMemory<'inp, L>> =
  ParserContext<'inp, L, E, Sink<'inp, L, M>, Lang, W>;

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
  mut parser: P,
) -> (Cst<'inp, C::Lexer, M>, PResult<'inp, P::Output, C>)
where
  C: Context<'inp, Emitter = Sink<'inp, <C as Context<'inp>>::Lexer, M>>,
  M: Emitter<'inp, C::Lexer, C::Error>,
  P: ParseInput<'inp, C>,
{
  let sink = Sink::new(src, emitter, profile);
  let mut inp = Input::<'inp, C>::with(src, state, sink, limits);
  let out = parser.parse_input(&mut inp);
  let cst = Cst {
    sink: inp.into_emitter(),
  };
  (cst, out)
}

/// What a lossless parse has written down.
#[derive(Debug)]
pub struct Cst<'inp, L: Lexer<'inp>, M> {
  sink: Sink<'inp, L, M>,
}

impl<'inp, L: Lexer<'inp>, M> Cst<'inp, L, M> {
  /// Says where trivia go in the tree.
  #[inline(always)]
  #[must_use]
  pub fn with_trivia_policy(mut self, policy: TriviaPolicy) -> Self {
    self.sink.set_trivia_policy(policy);
    self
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
