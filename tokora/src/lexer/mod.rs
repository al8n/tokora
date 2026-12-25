//! A lexer: a function of source, offset and state.

use core::{cmp::Ordering, fmt, hash::Hash, mem::ManuallyDrop};

use crate::{Halt, Source, Span, Token, span::Spanned};

#[cfg(feature = "logos_0_16")]
mod from_logos;
mod lexable;
mod lexed;
#[cfg(feature = "logos_0_16")]
#[cfg_attr(docsrs, doc(cfg(feature = "logos_0_16")))]
mod logos;
mod lookahead;

#[cfg(feature = "logos_0_16")]
#[cfg_attr(docsrs, doc(cfg(feature = "logos_0_16")))]
pub use from_logos::FromLogos;
pub use lexable::Lexable;
pub use lexed::Lexed;
#[cfg(feature = "logos_0_16")]
#[cfg_attr(docsrs, doc(cfg(feature = "logos_0_16")))]
pub use logos::LogosLexer;
pub use lookahead::{ReadFrontier, ScanLookahead};

/// The kinds that lexer `L` tells apart: what a look compares.
pub type KindOf<'inp, L> = <<L as Lexer<'inp>>::Token as Token<'inp>>::Kind;

/// The errors of lexer `L`.
pub type LexErrorOf<'inp, L> = <<L as Lexer<'inp>>::Token as Token<'inp>>::Error;

/// A place in the source that lexer `L` reads.
pub type OffsetOf<'inp, L> = <L as Lexer<'inp>>::Offset;

/// A piece of the source that lexer `L` reads.
pub type SliceOf<'inp, L> =
  <<L as Lexer<'inp>>::Source as Source<<L as Lexer<'inp>>::Offset>>::Slice<'inp>;

/// A lexer: one function, [`scan`](Self::scan), that finds the next item of a source.
///
/// A type stands for the lexer and has no value. Where a parse is, and in which mode, is the
/// input's to know: it hands both to each scan.
///
/// # Contract
///
/// - **[`State`](Self::State) is all of it.** What a scan answers follows from the source, the
///   offset and the state, and from nothing else. The input scans a place again when it no longer
///   has what an earlier scan found there, and has to find the same.
/// - **[`Scratch`](Self::Scratch) is none of it.** A scan may leave there what makes the next one
///   faster. With a fresh scratch each scan answers the same.
/// - **A [`Scan::Token`] is decided within its own end.** One look at what is behind the end is
///   allowed. A token that needed another look says so with [`Scan::looked`].
/// - **Borders are borders of the source**, and a scan does not go back: an item ends at or behind
///   the offset where its scan began. It need not have a width, so a layout may close three blocks
///   at one place. A lexer that goes back, or that gives 65,536 items in a row that take nothing, is
///   stopped with [`Halt::Stuck`].
/// - **The end is the lexer's to find**: behind the last item it gives [`Scan::End`].
/// - **Cloning a state or an offset does not panic**, and costs the same however long the text is: each
///   scan clones the state, the window keeps one with each item, and a checkpoint two. A stack of modes
///   that grows with the nesting is paid for at every token. One of a fixed size is not, nor a list that
///   shares its tail.
///
/// A lexer that breaks one of these gives a wrong parse. It does not cause undefined behaviour.
///
/// # What an offset is
///
/// The place where a scan begins, and where an item ends: whatever the [`Source`] counts in. For a
/// text it is a `usize`. A source need not be a text: one that was lexed before is a list of tokens,
/// and an offset into it may be a token's number, or that number with its place in the text, so that
/// a span still points into the text. The input compares offsets and clones them; it never
/// computes one.
///
/// # Example
///
/// ```ignore
/// impl<'inp> Lexer<'inp> for Sum {
///   type Source = str;
///   type Offset = usize;
///   type Token = Tok;
///   type State = ();
///   type Scratch = ();
///   type Span = SimpleSpan;
///
///   fn scan(src: &'inp str, mut at: usize, _: &mut (), out: &mut Aside<Tok, Bad>, _: &mut ()) -> Scan<Kind> {
///     let bytes = src.as_bytes();
///     while bytes.get(at) == Some(&b' ') {
///       at += 1;
///     }
///     match bytes.get(at) {
///       None => Scan::End { at },
///       Some(b'+') => Scan::Token { kind: Kind::Plus, start: at, end: at + 1 },
///       Some(b'0'..=b'9') => {
///         let end = at + bytes[at..].iter().take_while(|b| b.is_ascii_digit()).count();
///         // A number is more than its kind and its text: the token itself is left aside.
///         out.token(Tok::Number(src[at..end].parse().unwrap_or(u64::MAX)));
///         Scan::Token { kind: Kind::Number, start: at, end }
///       }
///       Some(&byte) => out.error(Bad(byte), at, at + 1),
///     }
///   }
///
///   fn token(_: Kind, _: &'inp str) -> Tok {
///     Tok::Plus // the only kind that leaves nothing aside
///   }
/// }
/// ```
pub trait Lexer<'inp>: Sized + 'inp {
  /// A place in the source. Its [`Default`] is where the source begins.
  type Offset: Default + fmt::Debug + Ord + Clone + Hash;
  /// What is read.
  type Source: Source<Self::Offset> + ?Sized + 'inp;
  /// The token that a parser is handed. Its [`Kind`](Token::Kind) is what a look compares.
  type Token: Token<'inp>;
  /// Everything that decides a later answer: a mode, a depth, a count.
  type State: Clone;
  /// What may be lost without changing an answer. `()` for most.
  type Scratch: Default;
  /// The user's span, which [`span`](Self::span) makes from two offsets.
  type Span: Span<Offset = Self::Offset> + Clone + fmt::Debug;

  /// Does the lexer give the bytes that no token needs as tokens of their own?
  const SURFACES_TRIVIA: bool = <Self::Token as Token<'inp>>::SURFACES_TRIVIA;

  /// Finds the next item at or behind `at`.
  ///
  /// `state` is the mode at `at`, and becomes the mode behind the item. `out` is empty; it takes
  /// what is more than a kind and two borders.
  fn scan(
    src: &'inp Self::Source,
    at: Self::Offset,
    state: &mut Self::State,
    out: &mut Aside<Self::Token, LexErrorOf<'inp, Self>>,
    scratch: &mut Self::Scratch,
  ) -> Scan<KindOf<'inp, Self>, Self::Offset>;

  /// Makes the token of a scan that left none aside: its kind and its text say all of it.
  fn token(kind: KindOf<'inp, Self>, text: SliceOf<'inp, Self>) -> Self::Token;

  /// Makes the user's span. It sees the source, so a span may hold a base, a file or a line.
  #[inline(always)]
  fn span(_: &'inp Self::Source, start: Self::Offset, end: Self::Offset) -> Self::Span {
    Self::Span::new(start, end)
  }
}

/// What one scan found.
///
/// It is small, since every token passes through it. What is more than a kind and two borders stands
/// in the [`Aside`].
// A tag of its own, and the fields that two variants share at the same places: so the input tells a
// token by one compare, and need not have the scan in memory for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Scan<K, O = usize> {
  /// A token, decided within its own end.
  Token {
    /// Its kind.
    kind: K,
    /// Where it begins.
    start: O,
    /// Where it ends.
    end: O,
  },
  /// A token whose lexer says how far it looked, such as the `1` of `1.`, where a digit behind the
  /// dot would make a longer one. Made by [`looked`](Self::looked).
  Looked {
    /// Its kind.
    kind: K,
    /// Where it begins.
    start: O,
    /// Where it ends.
    end: O,
    /// How far the lexer looked.
    read: ReadFrontier<O>,
  },
  /// A text that is no token. Made by [`Aside::error`], which holds the error.
  #[non_exhaustive]
  Error {
    /// Where the refused text begins.
    start: O,
    /// Where it ends.
    end: O,
    /// How far the lexer looked.
    read: ReadFrontier<O>,
  },
  /// The end of the source.
  End {
    /// Behind whatever ends the source and is no token.
    at: O,
  },
  /// A limit of the lexer's own was met. Made by [`Aside::halt`], which holds the error.
  #[non_exhaustive]
  Halt {
    /// Where the text begins that it would not take.
    start: O,
    /// Where that ends.
    end: O,
    /// How far the lexer looked.
    read: ReadFrontier<O>,
  },
}

impl<K, O> Scan<K, O> {
  /// Says how far the lexer looked to decide the item.
  ///
  /// It matters where more may come behind the source: an item that was decided by a look at the end
  /// of what is there may be another one with a byte more, and is held back.
  ///
  /// - A look beyond the end of the item: [`ReadTo`](ReadFrontier::ReadTo) with the furthest place.
  /// - A lexer that cannot tell: [`Unbounded`](ReadFrontier::Unbounded).
  /// - No look behind the item at all, as for a `;`, or for a token that was lexed before:
  ///   `ReadTo` with a place inside of it. Then it is not held back even if it is the last one.
  #[inline(always)]
  #[must_use]
  pub fn looked(self, read: ReadFrontier<O>) -> Self {
    match self {
      Self::Token { kind, start, end }
      | Self::Looked {
        kind, start, end, ..
      } => Self::Looked {
        kind,
        start,
        end,
        read,
      },
      Self::Error { start, end, .. } => Self::Error { start, end, read },
      Self::Halt { start, end, .. } => Self::Halt { start, end, read },
      end @ Self::End { .. } => end,
    }
  }
}

/// Where a scan leaves what is more than a kind and two borders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Aside<T, E> {
  /// Nothing: a kind and a text make the token.
  Empty,
  /// The token itself.
  Token(T),
  /// Why a text was refused, or which limit was met.
  Error(E),
}

impl<T, E> Aside<T, E> {
  /// Leaves the token here, for a kind and a text that do not say all of it.
  #[inline(always)]
  pub fn token(&mut self, token: T) {
    *self = Self::Token(token);
  }

  /// Refuses `start..end`.
  #[inline(always)]
  pub fn error<K, O>(&mut self, error: E, start: O, end: O) -> Scan<K, O> {
    *self = Self::Error(error);
    Scan::Error {
      start,
      end,
      read: ReadFrontier::SpanEnd,
    }
  }

  /// Stops the parse at `start..end`, because a limit of the lexer's own is met there: the emitter is
  /// told that this text was refused, and the [halt](Halt::Lexer) names its beginning.
  ///
  /// Where more may come behind the source, a text at the end of what is there is held back first, as
  /// any other item: with a byte more it may be one that meets no limit. See [`Scan::looked`].
  ///
  /// The state may be left as it is: the input keeps the one from before, so the same place stops
  /// again.
  #[inline(always)]
  pub fn halt<K, O>(&mut self, error: E, start: O, end: O) -> Scan<K, O> {
    *self = Self::Error(error);
    Scan::Halt {
      start,
      end,
      read: ReadFrontier::SpanEnd,
    }
  }

  /// Is nothing left here?
  #[inline(always)]
  pub const fn is_empty(&self) -> bool {
    matches!(self, Self::Empty)
  }

  #[inline(always)]
  pub(super) fn take(&mut self) -> Self {
    core::mem::replace(self, Self::Empty)
  }

  /// Most scans leave nothing: then nothing is written.
  #[inline(always)]
  pub(super) fn clear(&mut self) {
    if !self.is_empty() {
      drop(self.take());
    }
  }
}

/// The items of a source, for those who only lex.
///
/// ```ignore
/// for item in Tokens::<MyLexer>::new(source) {
///   match item.into_data() {
///     Lexed::Token(token) => ..,
///     Lexed::Error(error) => ..,
///   }
/// }
/// ```
///
/// It ends at the end of the source, or at a stop, which [`halt`](Self::halt) then names.
pub struct Tokens<'inp, L: Lexer<'inp>> {
  src: &'inp L::Source,
  at: L::Offset,
  state: L::State,
  scratch: L::Scratch,
  /// How many items in a row took nothing from the source.
  empties: Empties,
  halt: Option<Halt<L::Offset>>,
  done: bool,
}

impl<'inp, L: Lexer<'inp>> Tokens<'inp, L> {
  /// Lexes `src` from its beginning, in the first state.
  #[inline]
  pub fn new(src: &'inp L::Source) -> Self
  where
    L::State: Default,
  {
    Self::resume(src, L::Offset::default(), L::State::default())
  }

  /// Lexes `src` from `at` on, in `state`.
  ///
  /// [`offset`](Self::offset) and [`state`](Self::state) of an iterator, taken together after an
  /// item, are where another one goes on with the item behind it.
  #[inline]
  pub fn resume(src: &'inp L::Source, at: L::Offset, state: L::State) -> Self {
    Self {
      src,
      at,
      state,
      scratch: L::Scratch::default(),
      empties: Empties::NONE,
      halt: None,
      done: false,
    }
  }

  /// Where the next scan starts.
  #[inline]
  pub const fn offset(&self) -> &L::Offset {
    &self.at
  }

  /// The state behind the last item.
  #[inline]
  pub const fn state(&self) -> &L::State {
    &self.state
  }

  /// The source.
  #[inline]
  pub const fn source(&self) -> &'inp L::Source {
    self.src
  }

  /// The text of a span: of an item's, `tokens.text(&item.span)`. As
  /// [`Input::text`](super::input::Input::text), it cuts the source at the span's two offsets.
  #[inline]
  pub fn text(&self, span: &L::Span) -> SliceOf<'inp, L> {
    text(self.src, span.start_ref(), span.end_ref())
  }

  /// Why it ended, if that was not the end of the source.
  #[inline]
  pub const fn halt(&self) -> Option<&Halt<L::Offset>> {
    self.halt.as_ref()
  }

  #[inline(always)]
  fn stop(&mut self, halt: Halt<L::Offset>) {
    self.halt = Some(halt);
    self.done = true;
  }
}

impl<'inp, L: Lexer<'inp>> fmt::Debug for Tokens<'inp, L> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Tokens")
      .field("at", &self.at)
      .field("halt", &self.halt)
      .finish_non_exhaustive()
  }
}

impl<'inp, L: Lexer<'inp>> Iterator for Tokens<'inp, L> {
  type Item = Spanned<Lexed<'inp, L::Token>, L::Span>;

  // In a loop over it the fields of the iterator are registers. So nothing here is a call that is
  // handed the iterator, and what nearly every item is, a token that takes something, comes first.
  #[inline(always)]
  fn next(&mut self) -> Option<Self::Item> {
    if self.done {
      return None;
    }
    let mut state = self.state.clone();
    // Each arm says what becomes of it. It would be asked at every item whether there is something to
    // drop, and there never is.
    let mut out = ManuallyDrop::new(Aside::Empty);
    let scan = L::scan(
      self.src,
      self.at.clone(),
      &mut state,
      &mut out,
      &mut self.scratch,
    );
    let (start, end, data) = match scan {
      Scan::Token { kind, start, end }
      | Scan::Looked {
        kind, start, end, ..
      } => {
        let token = if out.is_empty() {
          L::token(kind, text(self.src, &start, &end))
        } else {
          match ManuallyDrop::into_inner(out) {
            Aside::Token(token) => token,
            left => {
              nobodys(left);
              L::token(kind, text(self.src, &start, &end))
            }
          }
        };
        if end > self.at {
          self.empties = Empties::NONE;
          self.at = end.clone();
          self.state = state;
          let span = L::span(self.src, start, end);
          return Some(Spanned::new(span, Lexed::Token(token)));
        }
        (start, end, Lexed::Token(token))
      }
      Scan::Error { start, end, .. } => {
        let error = refusal(ManuallyDrop::into_inner(out));
        (start, end, Lexed::Error(error))
      }
      Scan::Halt { start, end, .. } => {
        // The state from before stays: the same place stops again.
        self.stop(Halt::Lexer { at: start.clone() });
        let span = L::span(self.src, start, end);
        let error = refusal(ManuallyDrop::into_inner(out));
        return Some(Spanned::new(span, Lexed::Error(error)));
      }
      Scan::End { at } => {
        nobodys(ManuallyDrop::into_inner(out));
        self.done = true;
        self.at = at;
        self.state = state;
        return None;
      }
    };
    self.empties = self.empties.then(&self.at, &end);
    self.at = end.clone();
    self.state = state;
    if self.empties.too_many() {
      // This was the last one: the lexer stands still.
      self.stop(Halt::Stuck { at: end.clone() });
    }
    Some(Spanned::new(L::span(self.src, start, end), data))
  }
}

/// What a lexer left beside an item that does not want it. Out of line, since it is dropped, and never
/// comes.
#[cold]
#[inline(never)]
fn nobodys<T, E>(left: Aside<T, E>) {
  drop(left);
}

/// How many items in a row took nothing from the source.
///
/// A lawful lexer gives such an item for something that it read before, as one for each block that
/// ends here. It has an end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Empties(u32);

impl Empties {
  pub(super) const NONE: Self = Self(0);
  const MOST: u32 = 1 << 16;

  /// The item from `at` to `end` was one more.
  #[inline(always)]
  pub(super) fn then<O: Ord>(self, at: &O, end: &O) -> Self {
    match end.cmp(at) {
      Ordering::Greater => Self::NONE,
      Ordering::Equal => Self(self.0 + 1),
      // It went back, and may do so for ever, by turns with going on.
      Ordering::Less => Self(Self::MOST),
    }
  }

  /// The last item is not read after all.
  #[inline(always)]
  pub(super) const fn without_one(self) -> Self {
    Self(self.0.saturating_sub(1))
  }

  /// The lexer stands still: it is not asked again.
  #[inline(always)]
  pub(super) const fn too_many(self) -> bool {
    self.0 >= Self::MOST
  }
}

/// The error that [`Aside::error`] or [`Aside::halt`] left when it made the scan.
#[inline]
pub(super) fn refusal<T, E>(out: Aside<T, E>) -> E {
  match out {
    Aside::Error(error) => error,
    _ => unreachable!("`Scan::Error` and `Scan::Halt` are made together with their error"),
  }
}

/// The text between two borders that a lexer gave.
#[inline(always)]
pub(super) fn text<'src, S, O>(src: &'src S, start: &O, end: &O) -> S::Slice<'src>
where
  S: Source<O> + ?Sized,
  O: fmt::Debug,
{
  match src.slice(start..end) {
    Some(text) => text,
    None => no_text(start, end),
  }
}

#[cold]
#[inline(never)]
fn no_text(start: &dyn fmt::Debug, end: &dyn fmt::Debug) -> ! {
  panic!("the lexer gave `{start:?}..{end:?}`, which are no borders of its source")
}

#[cfg(all(test, any(feature = "std", feature = "alloc")))]
mod tests;
