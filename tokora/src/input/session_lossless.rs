//! A source that grows, parsed to a lossless syntax tree.

use super::*;
use crate::{
  cst::{Cst, CstProfile, Sink},
  emitter::ReplaySafeEmitter,
};

#[cfg(doc)]
use crate::{cst::FinishError, emitter::Verbose};

impl<S, O> PartialSession<S, O> {
  /// One lossless attempt: `parser` over the whole of `src`, with a fresh [`Sink`] of its own.
  ///
  /// The session builds a new [`Sink`] for each attempt, so no sink is ever reused across prefixes.
  /// `emitter` hears the diagnostics inside that sink and must implement [`ReplaySafeEmitter`]:
  /// a borrowed collector such as `&mut Verbose` hears the replayed prefix again on each attempt,
  /// while an owned emitter per attempt holds only the last attempt's diagnostics, which is what
  /// most callers want.
  ///
  /// `n` pieces read the first piece `n` times, in tokens and in events, and [`Budget::Bytes`]
  /// bounds the sum of both across all attempts. The memory live at any one time is that of one
  /// attempt, bounded by [`Limits::items`] and the allocator.
  ///
  /// An attempt refused by the budget or by a latched stop reads nothing and writes nothing,
  /// returning an unbound [`Cst`] whose [`finish`](Cst::finish) and
  /// [`finish_partial`](Cst::finish_partial) answer [`FinishError::NoSource`] while giving back
  /// `emitter`. On [`Halt::Incomplete`], the returned [`Cst`] holds the events written up to the
  /// stop (an editor may materialize a partial tree with [`Cst::finish_partial`], while callers
  /// waiting for more input drop it).
  ///
  /// The lexer has to give trivia as tokens (`SURFACES_TRIVIA`), checked when compiled.
  ///
  /// # Panics
  ///
  /// When `src` is shorter than what an earlier attempt took: a caller may only append.
  #[cfg_attr(docsrs, doc(cfg(feature = "rowan_0_17")))]
  #[inline]
  pub fn parse_lossless<'inp, C, M, T>(
    &mut self,
    src: &'inp Src<'inp, C>,
    is_final: bool,
    emitter: M,
    profile: CstProfile<KindOf<'inp, C::Lexer>>,
    parser: impl FnOnce(&mut Input<'inp, C>) -> PResult<'inp, T, C>,
  ) -> (Cst<'inp, C::Lexer, M, C::Alloc>, PResult<'inp, T, C>)
  where
    C: Context<
        'inp,
        Lexer: Lexer<'inp, Offset = O, State = S>,
        Emitter = Sink<'inp, <C as Context<'inp>>::Lexer, M, <C as Context<'inp>>::Alloc>,
        Alloc: Default,
      >,
    M: Emitter<'inp, C::Lexer, C::Error> + ReplaySafeEmitter,
    S: Clone,
    O: Default + Ord + Clone + TryInto<u64>,
  {
    let alloc = C::Alloc::default();
    self.parse_lossless_in(src, is_final, emitter, profile, parser, alloc)
  }

  /// [`parse_lossless`](Self::parse_lossless) with an [allocator](crate::alloc) of the caller's
  /// for the input and the tree's event log; the finished rowan tree still lies on the heap of
  /// the program.
  ///
  /// `n` pieces read the first piece `n` times, in tokens and in events, and [`Budget::Bytes`]
  /// bounds the sum of both across all attempts, while [`Limits::items`] and `alloc` bound the
  /// memory live during one attempt. A borrowed emitter such as `&mut Verbose` hears the replayed
  /// prefix again on each attempt, whereas an owned emitter per attempt holds only the last
  /// attempt's diagnostics.
  ///
  /// An attempt refused by the budget or by a latched stop reads nothing and writes nothing,
  /// returning an unbound [`Cst`] whose [`finish`](Cst::finish) and
  /// [`finish_partial`](Cst::finish_partial) answer [`FinishError::NoSource`] while giving back
  /// `emitter`.
  ///
  /// # Panics
  ///
  /// As [`parse_lossless`](Self::parse_lossless).
  #[cfg_attr(docsrs, doc(cfg(feature = "rowan_0_17")))]
  pub fn parse_lossless_in<'inp, C, M, T>(
    &mut self,
    src: &'inp Src<'inp, C>,
    is_final: bool,
    emitter: M,
    profile: CstProfile<KindOf<'inp, C::Lexer>>,
    parser: impl FnOnce(&mut Input<'inp, C>) -> PResult<'inp, T, C>,
    alloc: C::Alloc,
  ) -> (Cst<'inp, C::Lexer, M, C::Alloc>, PResult<'inp, T, C>)
  where
    C: Context<
        'inp,
        Lexer: Lexer<'inp, Offset = O, State = S>,
        Emitter = Sink<'inp, <C as Context<'inp>>::Lexer, M, <C as Context<'inp>>::Alloc>,
      >,
    M: Emitter<'inp, C::Lexer, C::Error> + ReplaySafeEmitter,
    S: Clone,
    O: Default + Ord + Clone + TryInto<u64>,
  {
    let sink = Sink::new_in(emitter, profile, alloc.clone());
    let parts = Parts::starting_in(self.state().clone(), sink, alloc);
    let (out, sink) = self.attempt(src, is_final, parts, parser);
    (Cst::new(sink), out)
  }
}

#[cfg(test)]
mod tests {
  use core::cell::Cell;
  use std::rc::Rc;

  use super::*;
  use crate::{
    Fatal, FatalContext, ScanLookahead, SimpleSpan, Token,
    alloc::{NoHeap, few::Few},
    combinator::node,
    cst::{FinishError, KindValidator, LosslessContext, parse_lossless as whole_lossless},
    emitter::Verbose,
    parse::ParseInput as _,
  };

  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  struct Byte(u8);

  impl Token<'_> for Byte {
    type Kind = u8;
    type Error = ();

    const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;
    const SURFACES_TRIVIA: bool = true;

    fn kind(&self) -> u8 {
      self.0
    }

    fn is_trivia(&self) -> bool {
      self.0 == b' '
    }
  }

  #[derive(Debug, Clone, Default)]
  struct CountState(Rc<Cell<usize>>);

  struct CountingBytes;

  impl<'inp> Lexer<'inp> for CountingBytes {
    type Offset = usize;
    type Source = str;
    type Token = Byte;
    type State = CountState;
    type Scratch = ();
    type Span = SimpleSpan;

    fn scan(
      src: &'inp str,
      at: usize,
      state: &mut CountState,
      out: &mut Aside<Byte, ()>,
      (): &mut (),
    ) -> Scan<u8> {
      state.0.set(state.0.get() + 1);
      let Some(&b) = src.as_bytes().get(at) else {
        return Scan::End { at };
      };
      if b == b'!' {
        return out.error((), at, at + 1);
      }
      Scan::Token {
        kind: b,
        start: at,
        end: at + 1,
      }
    }

    fn token(kind: u8, _: &'inp str) -> Byte {
      Byte(kind)
    }
  }

  #[derive(Debug, Default)]
  struct BindTracker {
    binds: usize,
    errors: usize,
  }

  impl ReplaySafeEmitter for BindTracker {}

  impl<'inp> Emitter<'inp, CountingBytes, ()> for BindTracker {
    type Mark = usize;

    fn mark(&mut self) -> Self::Mark {
      self.errors
    }

    fn rewind(&mut self, _: &usize, mark: Self::Mark) {
      self.errors = mark;
    }

    fn error(&mut self, _: SimpleSpan, (): ()) -> Answer<()> {
      self.errors += 1;
      Ok(())
    }

    fn lexer_error(&mut self, _: SimpleSpan, (): ()) -> Answer<()> {
      self.errors += 1;
      Ok(())
    }

    fn problem<P: crate::Problem<'inp, CountingBytes>>(&mut self, _: SimpleSpan, _: P) -> Answer<()>
    where
      (): From<P>,
    {
      self.errors += 1;
      Ok(())
    }

    fn warning(&mut self, _: SimpleSpan, (): ()) -> Answer<()> {
      Ok(())
    }

    fn skipped(&mut self, _: SimpleSpan, _: usize) -> Answer<()> {
      Ok(())
    }

    fn bind(&mut self, _: &'inp str) {
      self.binds += 1;
    }
  }

  const K_ROOT: u16 = 1;
  const K_GROUP: u16 = 2;
  const K_ERR: u16 = 90;
  const K_GAP: u16 = 91;

  fn profile() -> CstProfile<u8> {
    CstProfile::new(
      |b, _| 100 + u16::from(b),
      KindValidator::new(|k| matches!(k, K_ROOT | K_GROUP | K_ERR | K_GAP) || k >= 100),
      K_ERR,
      K_GAP,
    )
  }

  type TrackedCx<'inp> = LosslessContext<'inp, CountingBytes, (), BindTracker>;
  type PlainCx<'inp> = FatalContext<'inp, CountingBytes, ()>;
  type NoHeapCx<'inp> =
    LosslessContext<'inp, CountingBytes, (), Verbose<(), SimpleSpan, NoHeap>, (), NoHeap>;
  type FewCx<'inp, 'a> =
    LosslessContext<'inp, CountingBytes, (), Verbose<(), SimpleSpan, Few<'a>>, (), Few<'a>>;

  fn consume_all<'inp, C>(inp: &mut Input<'inp, C>) -> PResult<'inp, usize, C>
  where
    C: Context<'inp, Lexer = CountingBytes, Error = ()>,
    C::Emitter: crate::CstEmitter<'inp, CountingBytes, ()>,
  {
    let mut n = 0;
    while inp.peek()?.is_some() {
      node(K_GROUP, |inp: &mut Input<'inp, C>| {
        inp.take();
        Ok(())
      })
      .parse_input(inp)?;
      n += 1;
    }
    Ok(n)
  }

  #[test]
  fn lossless_session_byte_by_byte_matches_whole_and_bounds_budget() {
    let text = "abc!de";
    let ref_state = CountState::default();
    let (ref_cst, ref_out) = whole_lossless::<TrackedCx<'_>, _, _>(
      text,
      ref_state,
      BindTracker::default(),
      profile(),
      Limits::DEFAULT,
      consume_all,
    );
    let (ref_tree, ref_em) = ref_cst.finish(K_ROOT);
    let ref_tree = ref_tree.expect("reference tree");

    // Byte by byte under an ample budget matches whole parse.
    let state = CountState::default();
    let mut session = PartialSession::new(state, Budget::Bytes(128));
    let mut last = None;
    for end in 1..=text.len() {
      let (cst, out) = session.parse_lossless::<TrackedCx<'_>, _, _>(
        &text[..end],
        false,
        BindTracker::default(),
        profile(),
        consume_all,
      );
      assert!(matches!(out, Err(Failure::Halt(Halt::Incomplete { .. }))));
      let (partial, em) = cst.finish_partial(K_ROOT);
      assert_eq!(em.binds, 1);
      assert_eq!(partial.expect("partial tree").to_string(), &text[..end]);
      last = Some(out);
    }
    assert!(last.is_some());
    let (cst, out) = session.parse_lossless::<TrackedCx<'_>, _, _>(
      text,
      true,
      BindTracker::default(),
      profile(),
      consume_all,
    );
    let (tree, em) = cst.finish(K_ROOT);
    assert_eq!(out, ref_out);
    assert_eq!(tree.expect("final tree"), ref_tree);
    assert_eq!(em.errors, ref_em.errors);

    // Byte by byte over a tight budget: lengths 1 + 2 + 3 + 4 = 10; length 5 is refused.
    let state = CountState::default();
    let mut session = PartialSession::new(state.clone(), Budget::Bytes(10));
    for end in 1..=4 {
      let (cst, out) = session.parse_lossless::<TrackedCx<'_>, _, _>(
        &text[..end],
        false,
        BindTracker::default(),
        profile(),
        consume_all,
      );
      assert!(matches!(out, Err(Failure::Halt(Halt::Incomplete { .. }))));
      let (partial, em) = cst.finish_partial(K_ROOT);
      assert_eq!(em.binds, 1);
      assert!(partial.is_ok());
    }
    assert_eq!(session.spent(), 10);
    let scans_before = state.0.get();
    let (cst, out) = session.parse_lossless::<TrackedCx<'_>, _, _>(
      &text[..5],
      false,
      BindTracker::default(),
      profile(),
      consume_all,
    );
    assert_eq!(
      out,
      Err(Failure::Halt(Halt::Bytes { at: 3, limit: 10 })),
      "prefix 4 committed 3 bytes before '!' at 3"
    );
    assert_eq!(session.spent(), 10);
    assert_eq!(state.0.get(), scans_before);
    let (tree, em) = cst.finish_partial(K_ROOT);
    assert_eq!(tree, Err(FinishError::NoSource));
    assert_eq!(em.binds, 0);

    // The next call is refused too and reads nothing.
    let (cst, out) = session.parse_lossless::<TrackedCx<'_>, _, _>(
      text,
      true,
      BindTracker::default(),
      profile(),
      consume_all,
    );
    assert_eq!(out, Err(Failure::Halt(Halt::Bytes { at: 3, limit: 10 })));
    assert_eq!(session.spent(), 10);
    assert_eq!(state.0.get(), scans_before);
    let (tree, em) = cst.finish(K_ROOT);
    assert_eq!(tree, Err(FinishError::NoSource));
    assert_eq!(em.binds, 0);
  }

  #[test]
  fn lossless_and_plain_share_latch_and_budget() {
    // Latch from lossless stops plain and lossless.
    let state = CountState::default();
    let mut session = PartialSession::new(state.clone(), Budget::Bytes(20));
    let (cst, out) = session.parse_lossless::<TrackedCx<'_>, _, _>(
      "abc",
      false,
      BindTracker::default(),
      profile(),
      |inp| Err::<(), _>(inp.stop(42)),
    );
    let expected = Failure::Halt(Halt::stopped(0, 42));
    assert_eq!(out, Err(expected));
    assert_eq!(session.spent(), 3);
    assert_eq!(session.latched(), Some(&Halt::stopped(0, 42)));
    assert_eq!(cst.finish_partial(K_ROOT).1.binds, 1);

    let scans_before = state.0.get();
    let plain = session.parse::<PlainCx<'_>, _>("abcd", true, Fatal, |inp| inp.next().map(|_| ()));
    assert_eq!(plain, Err(expected));
    assert_eq!(state.0.get(), scans_before);
    assert_eq!(session.spent(), 3);

    let (cst, again) = session.parse_lossless::<TrackedCx<'_>, _, _>(
      "abcd",
      true,
      BindTracker::default(),
      profile(),
      consume_all,
    );
    assert_eq!(again, Err(expected));
    assert_eq!(state.0.get(), scans_before);
    let (tree, em) = cst.finish_partial(K_ROOT);
    assert_eq!(tree, Err(FinishError::NoSource));
    assert_eq!(em.binds, 0);

    // Latch from plain stops lossless, and budget is shared before latching.
    let state = CountState::default();
    let mut session = PartialSession::new(state.clone(), Budget::Bytes(10));
    let out = session.parse::<PlainCx<'_>, _>("ab", false, Fatal, |inp| {
      while inp.next()?.is_some() {}
      Ok(())
    });
    assert!(matches!(out, Err(Failure::Halt(Halt::Incomplete { .. }))));
    assert_eq!(session.spent(), 2);

    let (cst, out) = session.parse_lossless::<TrackedCx<'_>, _, _>(
      "abcd",
      false,
      BindTracker::default(),
      profile(),
      consume_all,
    );
    assert!(matches!(out, Err(Failure::Halt(Halt::Incomplete { .. }))));
    assert_eq!(session.spent(), 6);
    assert_eq!(*session.committed(), 3);
    assert_eq!(cst.finish_partial(K_ROOT).1.binds, 1);

    let (cst, out) = session.parse_lossless::<TrackedCx<'_>, _, _>(
      "abcde",
      true,
      BindTracker::default(),
      profile(),
      consume_all,
    );
    assert_eq!(out, Err(Failure::Halt(Halt::Bytes { at: 3, limit: 10 })));
    assert_eq!(session.spent(), 6);
    let (tree, em) = cst.finish_partial(K_ROOT);
    assert_eq!(tree, Err(FinishError::NoSource));
    assert_eq!(em.binds, 0);

    let stopped =
      session.parse::<PlainCx<'_>, _>("abcd", true, Fatal, |inp| Err::<(), _>(inp.stop(9)));
    assert_eq!(stopped, Err(Failure::Halt(Halt::stopped(0, 9))));
    assert_eq!(session.spent(), 10);
    let scans_before = state.0.get();
    let (cst, again) = session.parse_lossless::<TrackedCx<'_>, _, _>(
      "abcde",
      true,
      BindTracker::default(),
      profile(),
      consume_all,
    );
    assert_eq!(again, Err(Failure::Halt(Halt::stopped(0, 9))));
    assert_eq!(state.0.get(), scans_before);
    let (tree, em) = cst.finish_partial(K_ROOT);
    assert_eq!(tree, Err(FinishError::NoSource));
    assert_eq!(em.binds, 0);
  }

  #[test]
  fn refusing_allocator_halts_with_memory_and_latches() {
    let state = CountState::default();
    let mut session = PartialSession::new(state.clone(), Budget::Unbounded);
    let (cst, out) = session.parse_lossless_in::<NoHeapCx<'_>, _, _>(
      "a!b",
      true,
      Verbose::new_in(NoHeap),
      profile(),
      |inp| {
        let _ = inp.boxed(1u8)?;
        consume_all(inp)
      },
      NoHeap,
    );
    assert!(matches!(out, Err(Failure::Halt(Halt::Memory { .. }))));
    assert!(matches!(session.latched(), Some(Halt::Memory { .. })));
    let _ = cst.finish_partial(K_ROOT);

    let scans_before = state.0.get();
    let (cst, again) = session.parse_lossless_in::<NoHeapCx<'_>, _, _>(
      "a!bc",
      true,
      Verbose::new_in(NoHeap),
      profile(),
      consume_all,
      NoHeap,
    );
    assert_eq!(again, out);
    assert_eq!(state.0.get(), scans_before);
    assert_eq!(cst.finish_partial(K_ROOT).0, Err(FinishError::NoSource));

    // Sweep Few across every refusal count: never aborts, and every Halt::Memory latches.
    let mut saw_memory_halt = false;
    for allow in 0..=8 {
      let budget = Cell::new(allow);
      let alloc = Few(&budget);
      let state = CountState::default();
      let mut session = PartialSession::new(state, Budget::Unbounded);
      let (cst, out) = session.parse_lossless_in::<FewCx<'_, '_>, _, _>(
        "ab!cd!ef",
        true,
        Verbose::new_in(alloc),
        profile(),
        consume_all,
        alloc,
      );
      match out {
        Err(Failure::Halt(Halt::Memory { .. })) => {
          saw_memory_halt = true;
          assert!(matches!(session.latched(), Some(Halt::Memory { .. })));
          let _ = cst.finish_partial(K_ROOT);
        }
        Ok(_) => {
          assert_eq!(session.latched(), None);
          let (tree, _) = cst.finish(K_ROOT);
          assert!(matches!(tree, Ok(_) | Err(FinishError::OutOfMemory)));
        }
        other => panic!("unexpected result at allow={allow}: {other:?}"),
      }
    }
    assert!(saw_memory_halt, "Few(0..=8) must trigger Halt::Memory");
  }
}
