use super::context::Context;

/// The answer of a parser over context `C`.
pub type PResult<'inp, O, C> = Result<O, Fail<<C as Context<'inp>>::Error>>;

/// Why a parser gave no output.
///
/// The two are kept apart by type, so that a grammar which recovers from an error cannot swallow
/// a stop: match on [`Error`](Self::Error), and hand the rest on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Fail<E> {
  /// The text is not what the grammar wants.
  Error(E),
  /// The parse was stopped. The text may be right.
  Halt(Halt),
}

/// What stopped a parse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Halt {
  /// The budget of items is spent.
  Budget {
    /// Where the next item would have been read.
    at: usize,
  },
  /// The budget of levels is spent.
  Depth {
    /// The end of the last token.
    at: usize,
  },
  /// The source may go on, and what comes decides about the item at `at`.
  Incomplete {
    /// Where that item begins to be read.
    at: usize,
  },
  /// A limit of the lexer's own. Its error went to the emitter.
  Lexer {
    /// Where the lexer stopped.
    at: usize,
  },
  /// The lexer gives items without end that take nothing from the source.
  Stuck {
    /// Where it stands.
    at: usize,
  },
  /// The caller stopped the parse.
  Stopped {
    /// The end of the last token.
    at: usize,
  },
}

impl Halt {
  /// Where the parse was stopped.
  #[inline]
  pub const fn at(&self) -> usize {
    match self {
      Self::Budget { at }
      | Self::Depth { at }
      | Self::Incomplete { at }
      | Self::Lexer { at }
      | Self::Stuck { at }
      | Self::Stopped { at } => *at,
    }
  }
}

impl<E> From<E> for Fail<E> {
  #[inline(always)]
  fn from(error: E) -> Self {
    Self::Error(error)
  }
}

impl<E> Fail<E> {
  /// An error of the grammar, from something that converts into it.
  #[inline(always)]
  pub fn new<X>(error: X) -> Self
  where
    E: From<X>,
  {
    Self::Error(error.into())
  }

  /// The stop, if it is one.
  #[inline]
  pub const fn halt(&self) -> Option<Halt> {
    match self {
      Self::Error(_) => None,
      Self::Halt(halt) => Some(*halt),
    }
  }

  /// One type for both, at the door of a parser.
  #[inline]
  pub fn into_error(self) -> E
  where
    E: From<Halt>,
  {
    match self {
      Self::Error(error) => error,
      Self::Halt(halt) => halt.into(),
    }
  }
}
