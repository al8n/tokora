//! The emitter that writes a tree down.

use core::fmt;

use rowan::GreenNode;

use super::{
  CstProfile, CstText, EventMark, FinishError, TriviaPolicy,
  log::{Log, LogMark},
};
use crate::{
  next::{
    emitter::{CstEmitter, Emitter},
    lexer::{KindOf, LexErrorOf, Lexer, OffsetOf},
    problem::Problem,
  },
  slice::Slice as _,
  source::Source as _,
  span::{SimpleSpan, Span as _},
};

type Borders<'inp, L> = SimpleSpan<OffsetOf<'inp, L>>;

#[cfg(test)]
mod tests;

/// An emitter around an emitter: what it is told goes on to the inner one, and it writes down the
/// tokens and nodes besides.
///
/// [`parse_lossless`](super::parse_lossless) makes it, over the source that the parse reads, and gives
/// a [`Cst`](super::Cst) when the parse has ended.
pub struct Sink<'inp, L: Lexer<'inp>, E> {
  inner: E,
  log: Log<Borders<'inp, L>, KindOf<'inp, L>>,
  source: &'inp L::Source,
  profile: CstProfile<KindOf<'inp, L>>,
  trivia: TriviaPolicy,
}

/// A moment of a [`Sink`], with the inner emitter's.
#[derive(Debug)]
pub struct SinkMark<M> {
  log: LogMark,
  inner: M,
}

impl<'inp, L: Lexer<'inp>, E: fmt::Debug> fmt::Debug for Sink<'inp, L, E> {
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
  pub(in crate::next) fn new(
    source: &'inp L::Source,
    inner: E,
    profile: CstProfile<KindOf<'inp, L>>,
  ) -> Self {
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
      log: Log::new(source.as_slice().len()),
      source,
      profile,
      trivia: TriviaPolicy::AsEmitted,
    }
  }

  pub(super) const fn set_trivia_policy(&mut self, policy: TriviaPolicy) {
    self.trivia = policy;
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
    let tree = match self.source.cst_text() {
      Ok(source) => {
        let gap = profile.gap_kind();
        self.log.tree(source, root, gap, validator, kind_of, close)
      }
      Err(error) => Err(FinishError::NonUtf8Source {
        valid_up_to: u32::try_from(error.valid_up_to()).unwrap_or(u32::MAX),
      }),
    };
    (tree, self.inner)
  }

  fn check_kind(&self, kind: u16) {
    assert!(
      self.profile.validator().admits(kind),
      "node kind {kind} outside the dialect's own kind space (u16::MAX is reserved, and no validator \
       admits it)"
    );
  }

  #[inline]
  fn told<R>(&mut self, out: R) -> R {
    self.log.diag(None);
    out
  }
}

impl<'inp, L, E, M> Emitter<'inp, L, E> for Sink<'inp, L, M>
where
  L: Lexer<'inp>,
  M: Emitter<'inp, L, E>,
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
  fn error(&mut self, span: L::Span, error: E) -> Result<(), E> {
    let out = self.inner.error(span, error);
    self.told(out)
  }

  /// The text that the lexer refused lies in the tree as a gap, also if the inner emitter ends the
  /// parse there.
  #[inline]
  fn lexer_error(&mut self, span: L::Span, error: LexErrorOf<'inp, L>) -> Result<(), E> {
    let refused = Borders::<'inp, L>::new(span.start(), span.end());
    let out = self.inner.lexer_error(span, error);
    self.log.diag(Some(refused));
    out
  }

  #[inline]
  fn problem<P: Problem<'inp, L>>(&mut self, span: L::Span, problem: P) -> Result<(), E>
  where
    E: From<P>,
  {
    let out = self.inner.problem(span, problem);
    self.told(out)
  }

  #[inline]
  fn warning(&mut self, span: L::Span, warning: E) -> Result<(), E> {
    let out = self.inner.warning(span, warning);
    self.told(out)
  }

  /// What was passed over lies in one node of the dialect's error kind.
  fn skipped(&mut self, span: L::Span, tokens: usize) -> Result<(), E> {
    if tokens > 0 {
      let hole = Borders::<'inp, L>::new(span.start(), span.end());
      self.log.wrap(&hole, self.profile.error_kind());
    }
    let out = self.inner.skipped(span, tokens);
    self.told(out)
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
    self.source = src;
    self.inner.bind(src);
  }

  #[inline]
  fn token(&mut self, kind: KindOf<'inp, L>, start: &L::Offset, end: &L::Offset) {
    let span = Borders::<'inp, L>::new(start.clone(), end.clone());
    self.log.token(kind, span);
    self.inner.token(kind, start, end);
  }
}

impl<'inp, L, E, M> CstEmitter<'inp, L, E> for Sink<'inp, L, M>
where
  L: Lexer<'inp>,
  M: Emitter<'inp, L, E>,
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
