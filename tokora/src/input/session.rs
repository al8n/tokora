//! A source that grows.

use super::*;
use crate::emitter::ReplaySafeEmitter;

/// Where a parse goes on: a place, and the lexer's state there.
///
/// It borrows nothing. A grammar whose text is a row of items can keep one from between two of them,
/// and go on from it when more text is there, without reading what lies before once more. The buffer
/// may move in between, and may drop what lies before the place, if the offset is moved with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Resume<O, S> {
  /// Where the next scan starts.
  pub at: O,
  /// The lexer's state there.
  pub state: S,
}

/// # A source that grows
impl<'inp, C: Context<'inp>> Input<'inp, C> {
  /// Where a later parse goes on: behind the last token taken.
  #[inline]
  pub fn resume(&self) -> Resume<Offset<'inp, C>, State<'inp, C>> {
    let (at, state) = match self.head {
      Head::Token(_) | Head::End => (&self.before.0, &self.before.1),
      Head::Unread | Head::Broken => (&self.end, &self.state),
    };
    Resume {
      at: at.clone(),
      state: state.clone(),
    }
  }

  /// An input over `src` that goes on from `resume`.
  ///
  /// With an allocator or a memory of one's own it is
  /// `from_parts(src, Parts { at: resume.at, state: resume.state, .. })`.
  #[inline]
  pub fn resume_at(
    src: &'inp Src<'inp, C>,
    resume: Resume<Offset<'inp, C>, State<'inp, C>>,
    emitter: C::Emitter,
    limits: Limits,
  ) -> Self
  where
    C::Alloc: Default,
  {
    let Resume { at, state } = resume;
    let parts = Parts::starting_in(state, emitter, C::Alloc::default());
    Self::from_parts(
      src,
      Parts {
        at,
        limits,
        ..parts
      },
    )
  }
}

/// How much a [`PartialSession`] may read in all its attempts together.
///
/// There is no default: a session that reads each prefix again needs a bound, or a reason to have
/// none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Budget {
  /// The stream is trusted, or bounded elsewhere.
  Unbounded,
  /// The sum of the lengths of the sources of all attempts. An attempt that would go beyond it is
  /// refused before it begins.
  Bytes(u64),
}

/// The parse of a source that comes in pieces: each attempt reads the whole buffer from its
/// beginning.
///
/// The caller owns the buffer. When an attempt stops with [`Halt::Incomplete`], he appends to it and
/// asks again. So an attempt depends on the text alone, and the errors that its emitter holds at the
/// end are all there are. The price is that `n` pieces read the first one `n` times, which is why a
/// session has a [`Budget`]. A grammar that can go on between two items has [`Resume`].
///
/// ```ignore
/// let mut session = PartialSession::new(State::default(), Budget::Bytes(1 << 20));
/// loop {
///   let is_final = read_more(&mut buffer)?;
///   match session.parse::<Cx<'_>, _>(&buffer, is_final, Fatal, document) {
///     Err(Failure::Halt(halt)) if halt.is_incomplete() => continue,
///     out => break out,
///   }
/// }
/// ```
pub struct PartialSession<S, O = usize> {
  /// Where each attempt begins. No attempt changes it.
  state: S,
  limits: Limits,
  budget: Budget,
  spent: u64,
  committed: O,
  /// A stop that more text does not lift.
  latched: Option<Halt<O>>,
}

impl<S, O: Default> PartialSession<S, O> {
  /// A session whose attempts begin in `state`, with [`Limits::DEFAULT`] for each.
  #[inline]
  pub fn new(state: S, budget: Budget) -> Self {
    Self {
      state,
      limits: Limits::DEFAULT,
      budget,
      spent: 0,
      committed: O::default(),
      latched: None,
    }
  }
}

impl<S, O> PartialSession<S, O> {
  /// What each attempt may use. Whether the source is whole, each attempt is told anew.
  #[inline]
  #[must_use]
  pub fn with_limits(self, limits: Limits) -> Self {
    Self { limits, ..self }
  }

  /// How far the last attempt came: the end of the last token that it took.
  #[inline]
  pub const fn committed(&self) -> &O {
    &self.committed
  }

  /// The budget.
  #[inline]
  pub const fn budget(&self) -> Budget {
    self.budget
  }

  /// How much of it is used. An attempt that was refused used nothing.
  #[inline]
  pub const fn spent(&self) -> u64 {
    self.spent
  }

  /// The stop that ended the session, if one did: every further attempt answers it at once.
  #[inline]
  pub const fn latched(&self) -> Option<&Halt<O>> {
    self.latched.as_ref()
  }

  /// One attempt: `parser` over the whole of `src`, with an emitter of its own.
  ///
  /// `is_final` says that nothing more comes. A stop other than [`Halt::Incomplete`] ends the
  /// session, since more text does not lift it.
  ///
  /// # Panics
  ///
  /// When `src` is shorter than what an earlier attempt took: a caller may only append.
  #[inline]
  pub fn parse<'inp, C, T>(
    &mut self,
    src: &'inp Src<'inp, C>,
    is_final: bool,
    emitter: C::Emitter,
    parser: impl FnOnce(&mut Input<'inp, C>) -> PResult<'inp, T, C>,
  ) -> PResult<'inp, T, C>
  where
    C: Context<
        'inp,
        Lexer: Lexer<'inp, Offset = O, State = S>,
        Emitter: ReplaySafeEmitter,
        Alloc: Default,
      >,
    S: Clone,
    O: Default + Ord + Clone + TryInto<u64>,
  {
    let parts = Parts::starting_in(self.state.clone(), emitter, C::Alloc::default());
    self.parse_in(src, is_final, parts, parser)
  }

  /// [`parse`](Self::parse) with all that the attempt needs by name, such as an
  /// [allocator](crate::alloc) of the caller's. Where the attempt begins, and what it may use,
  /// is the session's to say.
  ///
  /// # Panics
  ///
  /// As [`parse`](Self::parse).
  pub fn parse_in<'inp, C, T>(
    &mut self,
    src: &'inp Src<'inp, C>,
    is_final: bool,
    parts: Parts<'inp, C>,
    parser: impl FnOnce(&mut Input<'inp, C>) -> PResult<'inp, T, C>,
  ) -> PResult<'inp, T, C>
  where
    C: Context<'inp, Lexer: Lexer<'inp, Offset = O, State = S>, Emitter: ReplaySafeEmitter>,
    S: Clone,
    O: Default + Ord + Clone + TryInto<u64>,
  {
    self.attempt(src, is_final, parts, parser).0
  }

  /// Where each attempt begins.
  #[cfg(feature = "rowan_0_17")]
  #[inline(always)]
  pub(super) const fn state(&self) -> &S {
    &self.state
  }

  /// Runs one attempt without requiring [`ReplaySafeEmitter`]: `parse_in` enforces that bound on
  /// its own emitter, and `parse_lossless_in` enforces it on the emitter inside a fresh sink.
  ///
  /// Returns the emitter untouched when the attempt is refused by the latch or budget, or back
  /// out of the input once the parser finishes.
  pub(super) fn attempt<'inp, C, T>(
    &mut self,
    src: &'inp Src<'inp, C>,
    is_final: bool,
    parts: Parts<'inp, C>,
    parser: impl FnOnce(&mut Input<'inp, C>) -> PResult<'inp, T, C>,
  ) -> (PResult<'inp, T, C>, C::Emitter)
  where
    C: Context<'inp, Lexer: Lexer<'inp, Offset = O, State = S>>,
    S: Clone,
    O: Default + Ord + Clone + TryInto<u64>,
  {
    let len: O = src.len();
    assert!(
      len >= self.committed,
      "the source is shorter than what the session took: a caller may only append to it"
    );
    if let Some(halt) = &self.latched {
      return (Err(Failure::Halt(halt.clone())), parts.emitter);
    }
    // An overflow refuses, and no buffer comes near it.
    let spent = self
      .spent
      .saturating_add(len.try_into().unwrap_or(u64::MAX));
    if let Budget::Bytes(budget) = self.budget
      && spent > budget
    {
      return (
        Err(Failure::Halt(Halt::Bytes {
          at: self.committed.clone(),
          limit: shown(budget),
        })),
        parts.emitter,
      );
    }
    self.spent = spent;
    let limits = Limits {
      is_final,
      ..self.limits
    };
    let mut input = Input::<'inp, C>::from_parts(
      src,
      Parts {
        at: O::default(),
        state: self.state.clone(),
        limits,
        ..parts
      },
    );
    let out = parser(&mut input);
    self.committed = input.taken.clone();
    if let Err(Failure::Halt(halt)) = &out
      && !halt.is_incomplete()
    {
      self.latched = Some(halt.clone());
    }
    (out, input.emitter)
  }
}

impl<S, O: fmt::Debug> fmt::Debug for PartialSession<S, O> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("PartialSession")
      .field("committed", &self.committed)
      .field("budget", &self.budget)
      .field("spent", &self.spent)
      .field("latched", &self.latched)
      .finish_non_exhaustive()
  }
}
