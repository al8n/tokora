use core::mem;

use crate::{Slice, Source, Span, Token, span::Spanned};

/// The kinds that lexer `L` tells apart.
pub type KindOf<'inp, L> = <<L as Lexer<'inp>>::Token as Token<'inp>>::Kind;
/// The errors of lexer `L`.
pub type LexErrorOf<'inp, L> = <<L as Lexer<'inp>>::Token as Token<'inp>>::Error;
/// A piece of the source that lexer `L` reads.
pub type SliceOf<'inp, L> = <<L as Lexer<'inp>>::Source as Source<usize>>::Slice<'inp>;

/// A lexer: a function of source, offset and state.
///
/// # Contract
///
/// - **`State` is all of it.** What [`scan`](Self::scan) answers follows from the source, the
///   offset and the state, and from nothing else. The input scans a place again whenever it no
///   longer has what the first scan found there.
/// - **`Scratch` is none of it.** A scan may learn something there that makes the next one faster,
///   such as what a block of the source looks like. A fresh scratch gives the same answers.
/// - **[`Scan::Token`] is decided within its own end.** One look at the byte behind the end is
///   allowed. A token that needed a look further is told with [`Scan::far`].
///
/// A scan starts where the item before it ended, and skips what is no item (spaces, comments).
/// Items need not have a width: a state that goes on may give several at one place.
pub trait Lexer<'inp>: Sized + 'inp {
  /// What is read.
  type Source: Source<usize> + ?Sized + 'inp;
  /// The token that a parser is handed. Its kind is what a look compares.
  type Token: Token<'inp>;
  /// The lexer's mode: cloned for each scan, so keep it small.
  type State: Clone;
  /// What may be lost without changing an answer.
  type Scratch: Default;
  /// The user's span, made from two offsets by [`span`](Self::span).
  type Span: Span<Offset = usize> + Clone;

  /// Does the lexer give the bytes it does not need as tokens of their own?
  const SURFACES_TRIVIA: bool = <Self::Token as Token<'inp>>::SURFACES_TRIVIA;

  /// Reads the next item at or behind `at`.
  fn scan(
    src: &'inp Self::Source,
    at: usize,
    state: &mut Self::State,
    out: &mut Aside<Self::Token, LexErrorOf<'inp, Self>>,
    scratch: &mut Self::Scratch,
  ) -> Scan<KindOf<'inp, Self>>;

  /// The token of a scan that left none aside.
  fn token(kind: KindOf<'inp, Self>, text: SliceOf<'inp, Self>) -> Self::Token;

  /// Makes the user's span. It sees the source, so a span may hold a base, a file or a line.
  #[inline(always)]
  fn span(_: &'inp Self::Source, start: usize, end: usize) -> Self::Span {
    Self::Span::new(start, end)
  }
}

/// What one scan found: small, `Copy`, and with nothing to drop. What is more than a kind and two
/// borders stands in the [`Aside`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scan<K> {
  /// A token, decided within its own end.
  Token {
    /// The kind.
    kind: K,
    /// Where it begins.
    start: usize,
    /// Where it ends.
    end: usize,
  },
  /// A token that was decided by a look at bytes beyond its end.
  Far {
    /// The kind.
    kind: K,
    /// Where it begins.
    start: usize,
    /// Where it ends.
    end: usize,
    /// The last offset that was looked at, the source's end included.
    read_to: usize,
  },
  /// No token. Made by [`Aside::error`], which holds the error.
  #[non_exhaustive]
  Error {
    /// Where the refused text begins.
    start: usize,
    /// Where it ends.
    end: usize,
    /// The last offset that was looked at.
    read_to: usize,
  },
  /// The end of the source.
  End {
    /// Behind the trivia that ends the source.
    at: usize,
  },
  /// A limit of the lexer's own. Made by [`Aside::halt`], which holds its error.
  #[non_exhaustive]
  Halt {
    /// Where the lexer stopped.
    at: usize,
  },
}

impl<K> Scan<K> {
  /// Says that the item was decided by a look up to `read_to`. `usize::MAX` says "I cannot tell".
  #[inline(always)]
  #[must_use]
  pub fn far(self, read_to: usize) -> Self {
    match self {
      Self::Token { kind, start, end } | Self::Far { kind, start, end, .. } => Self::Far { kind, start, end, read_to },
      Self::Error { start, end, .. } => Self::Error { start, end, read_to },
      other => other,
    }
  }
}

/// Where a scan leaves what is more than a kind and two borders.
#[derive(Debug)]
pub enum Aside<T, E> {
  /// Nothing: kind and text make the token.
  Empty,
  /// The token itself.
  Token(T),
  /// The error of a refused text, or of a limit.
  Error(E),
}

impl<T, E> Aside<T, E> {
  /// Leaves the token here.
  #[inline(always)]
  pub fn token(&mut self, token: T) {
    *self = Self::Token(token);
  }

  /// Refuses `start..end`.
  #[inline(always)]
  pub fn error<K>(&mut self, error: E, start: usize, end: usize) -> Scan<K> {
    *self = Self::Error(error);
    Scan::Error { start, end, read_to: end }
  }

  /// Stops the parse at `at`: a limit of the lexer's own.
  #[inline(always)]
  pub fn halt<K>(&mut self, error: E, at: usize) -> Scan<K> {
    *self = Self::Error(error);
    Scan::Halt { at }
  }

  #[inline(always)]
  pub(super) const fn is_empty(&self) -> bool {
    matches!(self, Self::Empty)
  }

  #[inline(always)]
  pub(super) fn take(&mut self) -> Self {
    mem::replace(self, Self::Empty)
  }

  /// Empties it. One store where there is nothing to drop.
  #[inline(always)]
  pub(super) fn clear(&mut self) {
    if !mem::needs_drop::<Self>() || !self.is_empty() {
      *self = Self::Empty;
    }
  }
}

/// The tokens of a source with no parser: for those who only lex.
pub struct Tokens<'inp, L: Lexer<'inp>> {
  src: &'inp L::Source,
  at: usize,
  state: L::State,
  scratch: L::Scratch,
  done: bool,
}

impl<'inp, L: Lexer<'inp>> Tokens<'inp, L> {
  /// Reads `src` from its beginning.
  #[inline]
  pub fn new(src: &'inp L::Source) -> Self
  where
    L::State: Default,
  {
    Self::resume(src, 0, L::State::default())
  }

  /// Reads `src` from `at` on, in `state`.
  #[inline]
  pub fn resume(src: &'inp L::Source, at: usize, state: L::State) -> Self {
    Self { src, at, state, scratch: L::Scratch::default(), done: false }
  }

  /// Where the next scan starts.
  #[inline]
  pub const fn offset(&self) -> usize {
    self.at
  }

  /// The state after the last item.
  #[inline]
  pub const fn state(&self) -> &L::State {
    &self.state
  }
}

impl<'inp, L: Lexer<'inp>> Iterator for Tokens<'inp, L> {
  type Item = Spanned<Result<L::Token, LexErrorOf<'inp, L>>, L::Span>;

  fn next(&mut self) -> Option<Self::Item> {
    if self.done {
      return None;
    }
    let mut out = Aside::Empty;
    let scan = L::scan(self.src, self.at, &mut self.state, &mut out, &mut self.scratch);
    let (start, end, data) = match scan {
      Scan::Token { kind, start, end } | Scan::Far { kind, start, end, .. } => (
        start,
        end,
        Ok(match out {
          Aside::Token(token) => token,
          _ => L::token(kind, text(self.src, start, end)),
        }),
      ),
      Scan::Error { start, end, .. } => (start, end, Err(left(out))),
      Scan::Halt { at } => {
        self.done = true;
        (at, at, Err(left(out)))
      }
      Scan::End { at } => {
        self.done = true;
        self.at = at;
        return None;
      }
    };
    self.at = end;
    Some(Spanned::new(L::span(self.src, start, end), data))
  }
}

fn left<T, E>(out: Aside<T, E>) -> E {
  match out {
    Aside::Error(error) => error,
    _ => unreachable!("`Scan::Error` and `Scan::Halt` are made with their error"),
  }
}

/// The text between two borders that a lexer gave.
#[inline(always)]
pub(super) fn text<'inp, S>(src: &'inp S, start: usize, end: usize) -> S::Slice<'inp>
where
  S: Source<usize> + ?Sized,
  S::Slice<'inp>: Slice<'inp>,
{
  match src.slice(start..end) {
    Some(text) => text,
    None => no_text(start, end),
  }
}

#[cold]
#[inline(never)]
fn no_text(start: usize, end: usize) -> ! {
  panic!("the lexer gave {start}..{end}, which are no borders of the source")
}
