//! Why a parser gave no output.

use core::fmt;

use super::{context::Context, lexer::OffsetOf};

/// Why a parser over context `C` gave no output.
pub type FailureOf<'inp, C> =
  Failure<<C as Context<'inp>>::Error, OffsetOf<'inp, <C as Context<'inp>>::Lexer>>;

/// What a parser over context `C` answers.
pub type PResult<'inp, T, C> = Result<T, FailureOf<'inp, C>>;

/// Why a parser gave no output: the text is wrong, or the parse was stopped.
///
/// The two are kept apart by type, so that a grammar that recovers from an error cannot swallow a
/// stop. Match on [`Error`](Self::Error), and hand on the rest:
///
/// ```ignore
/// match item(inp) {
///   Ok(item) => items.push(item),
///   Err(Failure::Error(error)) => { inp.emit(span, error)?; skip(inp)?; }
///   Err(halt) => return Err(halt),
/// }
/// ```
///
/// `?` turns a grammar's own error into one of these. An error that converts into the grammar's is
/// handed over with [`new`](Self::new).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Failure<E, O = usize> {
  /// The text is not what the grammar wants.
  Error(E),
  /// The parse was stopped. The text may be right.
  Halt(Halt<O>),
}

impl<E, O> From<E> for Failure<E, O> {
  #[inline(always)]
  fn from(error: E) -> Self {
    Self::Error(error)
  }
}

impl<E, O> Failure<E, O> {
  /// An error of the grammar, made from one that converts into it.
  #[inline(always)]
  pub fn new<X>(error: X) -> Self
  where
    E: From<X>,
  {
    Self::Error(E::from(error))
  }

  /// The stop, if it is one.
  #[inline]
  pub const fn halt(&self) -> Option<&Halt<O>> {
    match self {
      Self::Error(_) => None,
      Self::Halt(halt) => Some(halt),
    }
  }

  /// The error, if it is one.
  #[inline]
  pub fn error(self) -> Option<E> {
    match self {
      Self::Error(error) => Some(error),
      Self::Halt(_) => None,
    }
  }

  /// Changes the error, and leaves a stop as it is.
  #[inline]
  pub fn map<F>(self, f: impl FnOnce(E) -> F) -> Failure<F, O> {
    match self {
      Self::Error(error) => Failure::Error(f(error)),
      Self::Halt(halt) => Failure::Halt(halt),
    }
  }

  /// One type for both, for a caller that does not tell them apart.
  #[inline]
  pub fn into_error(self) -> E
  where
    E: From<Halt<O>>,
  {
    match self {
      Self::Error(error) => error,
      Self::Halt(halt) => E::from(halt),
    }
  }
}

impl<E: fmt::Display, O: fmt::Debug> fmt::Display for Failure<E, O> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Error(error) => error.fmt(f),
      Self::Halt(halt) => halt.fmt(f),
    }
  }
}

impl<E: core::error::Error, O: fmt::Debug> core::error::Error for Failure<E, O> {
  fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
    match self {
      Self::Error(error) => error.source(),
      Self::Halt(_) => None,
    }
  }
}

/// What stopped a parse. Each names the offset where it stopped.
///
/// A stop is no error of the text, and only one of them can be mended with more of it:
/// [`Incomplete`](Self::Incomplete).
///
/// A stop stays: every read from then on gives it, so that nobody can take it for the text not being
/// there. It outlives a branch in which it was met, however that goes back. A parser that knows of it
/// lifts it with [`Input::lift_stop`](super::Input::lift_stop), and goes on where it is, or goes back
/// then.
///
/// # A limit
///
/// A stop that a limit made says which it was: see [`limit`](Self::limit). Every parser answers with a
/// type that has room for a stop, so it is kept small, and a limit in it is a `u32`. **`u32::MAX` stands
/// for each larger one**, and the message leaves the number out then.
/// [`Input::limits`](super::Input::limits) and
/// [`PartialSession::budget`](super::input::PartialSession::budget) have them whole.
///
/// # To match on one
///
/// A stop may come to say more, so a pattern ends with `..`: `Halt::Depth { at, .. }`. One that is
/// compared, or made for a test, has a function of its name: `Halt::depth(3, 128)`.
// The limits lie beside the tag, so that a halt of a `usize` is two words. A test holds it there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Halt<O = usize> {
  /// The budget of items is spent.
  #[non_exhaustive]
  Budget {
    /// Where the next item would have been read.
    at: O,
    /// How many items the parse may have: [`Limits::items`](super::Limits::items).
    limit: u32,
  },
  /// The budget of levels is spent.
  #[non_exhaustive]
  Depth {
    /// The end of the last token.
    at: O,
    /// How many levels may be open at once: [`Limits::levels`](super::Limits::levels).
    limit: u32,
  },
  /// More operators of one expression wait for their operands than there is room for.
  #[non_exhaustive]
  Operators {
    /// The end of the one too many.
    at: O,
    /// How many may wait at once: what the stack of the expression holds, or its `max_depth`.
    limit: u32,
  },
  /// The attempts of a [`PartialSession`](super::input::PartialSession) would read more than they
  /// may together.
  #[non_exhaustive]
  Bytes {
    /// How far the session came.
    at: O,
    /// How much they may read: [`Budget::Bytes`](super::input::Budget::Bytes).
    limit: u32,
  },
  /// There was no memory for something that the parse has to keep: an element of a list, a point, an
  /// operator. The [context's allocator](Context::Alloc) says how much there is.
  #[non_exhaustive]
  Memory {
    /// The end of the last token.
    at: O,
  },
  /// The source may go on, and what comes decides about the item at `at`.
  ///
  /// A parse over a whole source never stops so. The source is whole unless
  /// [`Limits::is_final`](super::Limits::is_final) says otherwise, so a grammar for whole files has
  /// nothing to do about it.
  #[non_exhaustive]
  Incomplete {
    /// Where that item begins to be read.
    at: O,
  },
  /// A limit of the lexer's own was met. Its error went to the emitter, with the text that the lexer
  /// would not take.
  #[non_exhaustive]
  Lexer {
    /// Where that text begins.
    at: O,
  },
  /// The parse does not advance: the lexer gives items without end that take nothing from the source,
  /// or a parser says that it took an operator, and took none.
  ///
  /// As with each stop, what was taken and told before it stays: an expression that ends so is not put
  /// back.
  #[non_exhaustive]
  Stuck {
    /// Where it stands.
    at: O,
  },
  /// The caller stopped the parse, or its emitter did, for a reason of their own: see
  /// [`Input::stop`](super::Input::stop) and [`Ending::Stopped`](super::Ending::Stopped).
  #[non_exhaustive]
  Stopped {
    /// The end of the last token.
    at: O,
    /// Which one: a number of the caller's own, as for a deadline or an editor that has gone on.
    reason: u32,
  },
}

impl<O> Halt<O> {
  /// [`Halt::Budget`].
  #[inline]
  pub const fn budget(at: O, limit: u32) -> Self {
    Self::Budget { at, limit }
  }

  /// [`Halt::Depth`].
  #[inline]
  pub const fn depth(at: O, limit: u32) -> Self {
    Self::Depth { at, limit }
  }

  /// [`Halt::Operators`].
  #[inline]
  pub const fn operators(at: O, limit: u32) -> Self {
    Self::Operators { at, limit }
  }

  /// [`Halt::Bytes`].
  #[inline]
  pub const fn bytes(at: O, limit: u32) -> Self {
    Self::Bytes { at, limit }
  }

  /// [`Halt::Memory`].
  #[inline]
  pub const fn memory(at: O) -> Self {
    Self::Memory { at }
  }

  /// [`Halt::Incomplete`].
  #[inline]
  pub const fn incomplete(at: O) -> Self {
    Self::Incomplete { at }
  }

  /// [`Halt::Lexer`].
  #[inline]
  pub const fn lexer(at: O) -> Self {
    Self::Lexer { at }
  }

  /// [`Halt::Stuck`].
  #[inline]
  pub const fn stuck(at: O) -> Self {
    Self::Stuck { at }
  }

  /// [`Halt::Stopped`].
  #[inline]
  pub const fn stopped(at: O, reason: u32) -> Self {
    Self::Stopped { at, reason }
  }

  /// Where the parse stopped.
  #[inline]
  pub const fn at(&self) -> &O {
    match self {
      Self::Budget { at, .. }
      | Self::Depth { at, .. }
      | Self::Operators { at, .. }
      | Self::Bytes { at, .. }
      | Self::Memory { at }
      | Self::Incomplete { at }
      | Self::Lexer { at }
      | Self::Stuck { at }
      | Self::Stopped { at, .. } => at,
    }
  }

  /// The number that the parse was not to go beyond. `None` for a stop that has no number, and for one
  /// whose limit is larger than a `u32`: see [above](Self#a-limit).
  #[inline]
  pub const fn limit(&self) -> Option<u32> {
    match self {
      Self::Budget { limit, .. }
      | Self::Depth { limit, .. }
      | Self::Operators { limit, .. }
      | Self::Bytes { limit, .. }
        if *limit != u32::MAX =>
      {
        Some(*limit)
      }
      _ => None,
    }
  }

  /// The caller's own number, if it was the caller that stopped the parse.
  #[inline]
  pub const fn reason(&self) -> Option<u32> {
    match self {
      Self::Stopped { reason, .. } => Some(*reason),
      _ => None,
    }
  }

  /// Would more text let the parse go on?
  #[inline]
  pub const fn is_incomplete(&self) -> bool {
    matches!(self, Self::Incomplete { .. })
  }
}

/// A limit as a halt has it.
pub(super) const fn shown(limit: u64) -> u32 {
  if limit > u32::MAX as u64 {
    u32::MAX
  } else {
    limit as u32
  }
}

impl<O: fmt::Debug> fmt::Display for Halt<O> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match self {
      Self::Budget { .. } => "the parse has used up its budget of items",
      Self::Depth { .. } => "the text is nested too deeply",
      Self::Operators { .. } => "too many operators wait for their operands",
      Self::Bytes { .. } => "the attempts to parse have used up their budget of bytes",
      Self::Memory { .. } => "there is no memory left for the parse",
      Self::Incomplete { .. } => "the text is not complete",
      Self::Lexer { .. } => "the lexer has met a limit of its own",
      Self::Stuck { .. } => "the parse does not advance",
      Self::Stopped { .. } => "the parse was stopped",
    })?;
    write!(f, " at {:?}", self.at())?;
    match (self.limit(), self.reason()) {
      (Some(limit), _) => write!(f, " (the limit is {limit})"),
      (_, Some(reason)) => write!(f, " (reason {reason})"),
      _ => Ok(()),
    }
  }
}

impl<O: fmt::Debug> core::error::Error for Halt<O> {}

/// `()` keeps nothing.
impl<O> From<Halt<O>> for () {
  #[inline]
  fn from(_: Halt<O>) {}
}

#[cfg(all(test, any(feature = "std", feature = "alloc")))]
mod tests;
