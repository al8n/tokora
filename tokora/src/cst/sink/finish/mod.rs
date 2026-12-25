//! The old sink's way to its tree. The walk itself is [`replay`], in `next::cst`.

use rowan::GreenNode;

use crate::Lexer;

use super::{
  super::{MAX_TREE_DEPTH, event::Event, text::CstText},
  Sink, TriviaPolicy,
};

#[doc(inline)]
pub use crate::next::cst::FinishError;
#[cfg(test)]
pub(crate) use crate::next::cst::finish::w;
pub(crate) use crate::next::cst::finish::{canonicalize_demotes, replay};

impl<'inp, L, E> Sink<'inp, L, E>
where
  L: Lexer<'inp>,
{
  /// The body of [`Cst::finish`](super::super::Cst::finish), which is the public door; this
  /// twin is crate-private so the in-crate suites can materialize a sink they built directly.
  pub(crate) fn finish(self, root_kind: u16) -> (Result<GreenNode, FinishError>, E)
  where
    L::Offset: TryInto<u32>,
    L::Source: CstText,
  {
    self.materialize(root_kind, false)
  }

  /// The body of [`Cst::finish_partial`](super::super::Cst::finish_partial), which is the
  /// public door; crate-private for the same reason as [`finish`](Self::finish).
  pub(crate) fn finish_partial(self, root_kind: u16) -> (Result<GreenNode, FinishError>, E)
  where
    L::Offset: TryInto<u32>,
    L::Source: CstText,
  {
    self.materialize(root_kind, true)
  }

  /// The one replay walk behind [`finish`](Self::finish) and
  /// [`finish_partial`](Self::finish_partial).
  fn materialize(
    self,
    root_kind: u16,
    close_open_nodes: bool,
  ) -> (Result<GreenNode, FinishError>, E)
  where
    L::Offset: TryInto<u32>,
    L::Source: CstText,
  {
    // The poison, read before anything else: a sink that refused a rewind mid-unwind holds a
    // log describing a rollback that never happened, and every law below would pass over it
    // happily — the events are internally consistent, they are simply the wrong events. This
    // is the same posture the neighbouring emission-time walls take (a debug assert at cause,
    // a typed `FinishError` as the release backstop), except that here the at-cause report is
    // suppressed by the unwind rather than by the profile, which makes the backstop the ONLY
    // signal a caller can ever see. So it is checked through both doors: `finish_partial`
    // tolerates incompleteness, not corruption.
    if let Some(degraded) = self.degraded {
      return (
        Err(FinishError::UnpairedSettle {
          mark: degraded.mark,
          len: degraded.len,
        }),
        self.inner,
      );
    }

    let mut events = self.events;
    let has_demotes = self.demotes;
    let profile = self.profile;
    let inner = self.inner;
    // TriviaPolicy::AsEmitted is the only variant today: the replay below IS that policy
    // (tokens land in whichever node is open at their buffer position).
    let TriviaPolicy::AsEmitted = self.trivia;

    // The canonicalization pass, and the one place an interior kind write is unconditionally
    // safe: the sink has been consumed, so no `EventMark` and no checkpoint can still be
    // live, and nothing can observe the buffer between here and the walk.
    //
    // The latch keeps the pass off a parse that never took a failing bracket exit — which is
    // EVERY parse of a predictive grammar, and is measured rather than assumed. The latch can
    // only ever be over-set (see `Sink::demotes`), so skipping here provably skips a pass with
    // nothing to do; the assert holds that direction rather than trusting it.
    debug_assert!(
      has_demotes || !events.iter().any(|ev| matches!(ev, Event::Demote { .. })),
      "the demote latch was clear over a buffer holding a Demote: canonicalization would be \
       skipped and an abandoned node would materialize"
    );
    if has_demotes && let Err(err) = canonicalize_demotes(&mut events) {
      return (Err(err), inner);
    }

    // The source is the one the sink was constructed with, so the spans and the text they
    // slice can never come from different buffers. A byte-backed source validates here, once,
    // rather than per token.
    let result = match self.source.cst_text() {
      Ok(source) => replay(
        &events,
        |kind, _| Ok(*kind),
        root_kind,
        profile.gap_kind(),
        profile.validator(),
        source,
        close_open_nodes,
        MAX_TREE_DEPTH,
      ),
      Err(err) => Err(FinishError::NonUtf8Source {
        valid_up_to: u32::try_from(err.valid_up_to()).unwrap_or(u32::MAX),
      }),
    };
    (result, inner)
  }
}
