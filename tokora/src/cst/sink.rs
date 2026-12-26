//! The emitter that writes a tree down.

use core::fmt;

use rowan::GreenNode;

use super::{
  CstProfile, CstText, EventMark, FinishError, MAX_TREE_DEPTH,
  log::{Log, LogMark},
};
use crate::{
  alloc::{Alloc, DefaultAlloc},
  emitter::{Answer, CstEmitter, Emitter, Ending},
  lexer::{KindOf, LexErrorOf, Lexer, OffsetOf},
  problem::Problem,
  slice::Slice as _,
  source::Source as _,
  span::{SimpleSpan, Span as _},
};

/// How the sink places trivia tokens at materialization.
///
/// The default — and, in this version, only — policy is the provable one:
/// **innermost-open-node-at-commit** (call-site placement). A committed trivia token
/// materializes into whichever node was open when it settled, which is cache-transparent (the
/// scanner is origin-blind), and exactly what capturing padded atoms already encode. Which node that is
/// says the whole log: one that begins at a mark in front of the token, and is told later, takes it in as
/// any other token, and so does a recovery's; one that is taken back leaves it to its parent. This is
/// deliberately **not** the
/// Roslyn/Swift leading-attaches-forward policy; a token-attached view is a later
/// materialization-time extension, which is why the enum exists at all.
#[derive(
  Debug, Default, Clone, Copy, PartialEq, Eq, Hash, derive_more::IsVariant, derive_more::Display,
)]
#[display("{}", self.as_str())]
#[non_exhaustive]
pub enum TriviaPolicy {
  /// Trivia tokens land exactly where they were emitted: inside the innermost node around
  /// their commit position, once all nodes are told.
  #[default]
  AsEmitted,
}

impl TriviaPolicy {
  /// The canonical name of this policy.
  #[inline(always)]
  pub const fn as_str(&self) -> &'static str {
    match self {
      Self::AsEmitted => "as_emitted",
    }
  }
}

type Borders<'inp, L> = SimpleSpan<OffsetOf<'inp, L>>;

#[cfg(test)]
mod tests;

/// An emitter around an emitter: what it is told as an [`Emitter`] goes on to the inner one, and it writes
/// down the tokens besides. What it is told of nodes, as a [`CstEmitter`], ends here: an inner one that
/// makes trees hears nothing of them.
///
/// [`parse_lossless`](super::parse_lossless) makes it, and gives a [`Cst`](super::Cst) when the parse
/// has ended. By hand, it is handed to an input as every emitter is, and hears there which source is
/// read; [`Cst::new`](super::Cst::new) takes it when the input gives it back.
///
/// `A` is where its log comes from. If that has no more, there is no tree:
/// [`Cst::finish`](super::Cst::finish) says [`FinishError::OutOfMemory`], if the source was told and is
/// UTF-8, which it asks first. A token is taken without an answer, so the parse goes on up to the next
/// thing that is told, and stops there with [`Halt::Memory`](crate::Halt::Memory), or with the stop that
/// the inner emitter raises by itself.
///
/// # Panics
///
/// Where an input begins with a sink that has heard another text: the tree would have the nodes of the
/// one and the words of the other. Each parse has a sink of its own. A parse that
/// [goes on](crate::Input::from_parts) keeps its own, over a text that begins with what was read.
///
/// What is compared is the last piece that was heard, and not the text in front of it. It costs the length
/// of that piece, and a look at the events behind it. So it tells a sink that was used by mistake, and is
/// no proof.
pub struct Sink<'inp, L: Lexer<'inp>, E, A: Alloc = DefaultAlloc> {
  inner: E,
  log: Log<Borders<'inp, L>, KindOf<'inp, L>, A>,
  /// Told by the input, before anything else.
  source: Option<&'inp L::Source>,
  profile: CstProfile<KindOf<'inp, L>>,
  trivia: TriviaPolicy,
  max_tree_depth: usize,
}

/// A moment of a [`Sink`], with the inner emitter's.
#[derive(Debug)]
pub struct SinkMark<M> {
  log: LogMark,
  inner: M,
}

impl<'inp, L: Lexer<'inp>, E: fmt::Debug, A: Alloc> fmt::Debug for Sink<'inp, L, E, A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Sink")
      .field("inner", &self.inner)
      .field("events", &self.log.len())
      .field("profile", &self.profile)
      .field("trivia", &self.trivia)
      .finish_non_exhaustive()
  }
}

impl<'inp, L: Lexer<'inp>, E> Sink<'inp, L, E> {
  /// An empty log around `inner`. `profile` says what the dialect calls things in the tree.
  #[inline]
  pub fn new(inner: E, profile: CstProfile<KindOf<'inp, L>>) -> Self {
    Self::new_in(inner, profile, std::alloc::Global)
  }
}

impl<'inp, L: Lexer<'inp>, E, A: Alloc> Sink<'inp, L, E, A> {
  /// [`new`](Sink::new) with the allocator that the log comes from.
  ///
  /// The lexer has to give trivia as tokens; that is checked when it is compiled.
  pub fn new_in(inner: E, profile: CstProfile<KindOf<'inp, L>>, alloc: A) -> Self {
    const {
      assert!(
        L::SURFACES_TRIVIA,
        "a lossless tree needs a lexer that gives trivia as tokens: a blank that was skipped cannot \
         be told from a token that was lost. Say `const SURFACES_TRIVIA: bool = true` on the token, \
         or on the lexer, only if it does"
      )
    };
    Self {
      inner,
      log: Log::new_in(alloc),
      source: None,
      profile,
      trivia: TriviaPolicy::AsEmitted,
      max_tree_depth: MAX_TREE_DEPTH,
    }
  }

  pub(super) const fn set_trivia_policy(&mut self, policy: TriviaPolicy) {
    self.trivia = policy;
  }

  pub(super) const fn set_max_tree_depth(&mut self, depth: usize) {
    self.max_tree_depth = depth;
  }

  pub(super) const fn max_tree_depth(&self) -> usize {
    self.max_tree_depth
  }

  /// The inner emitter.
  #[inline(always)]
  pub const fn inner_ref(&self) -> &E {
    &self.inner
  }

  /// The dialect.
  #[inline(always)]
  pub const fn profile(&self) -> &CstProfile<KindOf<'inp, L>> {
    &self.profile
  }

  /// Where trivia go in the tree.
  #[inline(always)]
  pub const fn trivia_policy(&self) -> TriviaPolicy {
    self.trivia
  }

  /// The tree under a root of the kind `root`, and the inner emitter. `close` ends the nodes that are
  /// open, and lets a text be uncovered.
  pub(super) fn into_tree(self, root: u16, close: bool) -> (Result<GreenNode, FinishError>, E)
  where
    L::Offset: TryInto<u32>,
    L::Source: CstText,
  {
    let TriviaPolicy::AsEmitted = self.trivia;
    let profile = self.profile;
    let validator = profile.validator();
    let kind_of = |kind: &KindOf<'inp, L>, text: &str| {
      let raw = profile.mapper()(*kind, text);
      if validator.admits(raw) {
        Ok(raw)
      } else {
        Err(raw)
      }
    };
    let source = match self.source.map(CstText::cst_text) {
      None => Err(FinishError::NoSource),
      Some(Ok(source)) => Ok(source),
      Some(Err(error)) => Err(FinishError::NonUtf8Source {
        valid_up_to: u32::try_from(error.valid_up_to()).unwrap_or(u32::MAX),
      }),
    };
    let tree = source.and_then(|source| {
      let gap = profile.gap_kind();
      let most = self.max_tree_depth;
      self
        .log
        .tree(source, root, gap, validator, kind_of, close, most)
    });
    (tree, self.inner)
  }

  fn check_kind(&self, kind: u16) {
    assert!(
      self.profile.validator().admits(kind),
      "node kind {kind} outside the dialect's own kind space (u16::MAX is reserved, and no validator \
       admits it)"
    );
  }

  /// Notes that something was told at `at`, and what the inner emitter answered. A log without memory
  /// stops the parse here: there is no tree any more.
  #[inline]
  fn told<X>(&mut self, refused: Option<Borders<'inp, L>>, out: Answer<X>) -> Answer<X> {
    self.log.diag(refused);
    match out {
      Ok(()) | Err(Ending::Error(_)) if self.log.is_full() => Err(Ending::Memory),
      out => out,
    }
  }
}

impl<'inp, L, E, M, A> Emitter<'inp, L, E> for Sink<'inp, L, M, A>
where
  L: Lexer<'inp>,
  M: Emitter<'inp, L, E>,
  A: Alloc,
{
  type Mark = SinkMark<M::Mark>;

  #[inline]
  fn mark(&mut self) -> Self::Mark {
    SinkMark {
      log: self.log.checkpoint(),
      inner: self.inner.mark(),
    }
  }

  fn rewind(&mut self, to: &L::Offset, mark: Self::Mark) {
    if self.log.rewind(mark.log) {
      self.inner.rewind(to, mark.inner);
    }
  }

  #[inline]
  fn error(&mut self, span: L::Span, error: E) -> Answer<E> {
    let out = self.inner.error(span, error);
    self.told(None, out)
  }

  /// The text that the lexer refused lies in the tree as a gap, also if the inner emitter ends the
  /// parse there.
  #[inline]
  fn lexer_error(&mut self, span: L::Span, error: LexErrorOf<'inp, L>) -> Answer<E> {
    let refused = Borders::<'inp, L>::new(span.start(), span.end());
    let out = self.inner.lexer_error(span, error);
    self.told(Some(refused), out)
  }

  #[inline]
  fn problem<P: Problem<'inp, L>>(&mut self, span: L::Span, problem: P) -> Answer<E>
  where
    E: From<P>,
  {
    let out = self.inner.problem(span, problem);
    self.told(None, out)
  }

  #[inline]
  fn warning(&mut self, span: L::Span, warning: E) -> Answer<E> {
    let out = self.inner.warning(span, warning);
    self.told(None, out)
  }

  /// What was passed over lies in one node of the dialect's error kind, if so many tokens lie at the end
  /// of the log side by side. A text among them that the lexer has refused is not counted.
  fn skipped(&mut self, span: L::Span, tokens: usize) -> Answer<E> {
    let hole = Borders::<'inp, L>::new(span.start(), span.end());
    let out = self.inner.skipped(span, tokens);
    if tokens > 0 {
      self.log.wrap(&hole, tokens, self.profile.error_kind());
    }
    self.told(None, out)
  }

  #[inline]
  fn enter_label(&mut self, label: &'static str) {
    self.inner.enter_label(label);
  }

  #[inline]
  fn exit_label(&mut self) {
    self.inner.exit_label();
  }

  /// A parse that goes on in another input goes on with this source: what was read is the beginning
  /// of it.
  #[inline]
  fn bind(&mut self, src: &'inp L::Source) {
    if let Some(last) = self.log.last_piece()
      && let Some(heard) = self.source
    {
      // `None` where the text is shorter than what was heard.
      let last = || last.start_ref().clone()..last.end_ref().clone();
      let is_the_same = src.slice(last()) == heard.slice(last());
      assert!(
        is_the_same,
        "a parse of another text begins with the sink of an earlier one, whose events it holds: each \
         parse has a sink of its own"
      );
    }
    self.source = Some(src);
    self.log.make_room(src.as_slice().len());
    self.inner.bind(src);
  }

  #[inline]
  fn token(&mut self, kind: KindOf<'inp, L>, start: &L::Offset, end: &L::Offset) {
    // Both borders are made and the inner emitter has heard before anything is written: a panic of theirs
    // leaves no token that the input does not know of.
    let span = Borders::<'inp, L>::new(start.clone(), end.clone());
    self.inner.token(kind, start, end);
    self.log.token(kind, span);
  }
}

impl<'inp, L, E, M, A> CstEmitter<'inp, L, E> for Sink<'inp, L, M, A>
where
  L: Lexer<'inp>,
  M: Emitter<'inp, L, E>,
  A: Alloc,
{
  fn cst_start(&mut self, kind: u16) -> EventMark {
    self.check_kind(kind);
    self.log.start(kind)
  }

  fn cst_finish(&mut self, kind: u16) {
    self.log.finish(kind);
  }

  fn cst_demote(&mut self, mark: EventMark, kind: u16) {
    self.log.demote(mark, kind);
  }

  fn cst_mark(&mut self) -> EventMark {
    self.log.mark()
  }

  fn cst_start_at(&mut self, mark: EventMark, kind: u16) {
    self.check_kind(kind);
    self.log.start_at(mark, kind);
  }
}
