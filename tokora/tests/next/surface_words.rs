//! A small language over lexers written by hand: names, commas and parentheses. The tests of this
//! input's forms that need a lexer of their own share it.

use core::fmt;

use tokora::{
  ScanLookahead, Token,
  next::{Aside, Scan},
  punct::{CloseParen, Comma, Equal, OpenParen, Semicolon},
  token::IdentifierToken,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum K {
  Name,
  Comma,
  Semi,
  Eq,
  Open,
  Close,
}

impl fmt::Display for K {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::Debug::fmt(self, f)
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Word(pub K);

impl Token<'_> for Word {
  type Kind = K;
  type Error = ();

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::Unbounded;

  fn kind(&self) -> K {
    self.0
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

impl IdentifierToken<'_> for Word {
  fn is_identifier(&self) -> bool {
    self.0 == K::Name
  }
}

macro_rules! kinds {
  ($($mark:ident => $kind:ident;)+) => {$(
    impl From<$mark> for K {
      fn from(_: $mark) -> Self {
        K::$kind
      }
    }
  )+};
}

kinds! {
  Comma => Comma;
  Semicolon => Semi;
  Equal => Eq;
  OpenParen => Open;
  CloseParen => Close;
}

/// The next item of a text of bytes at or behind `at`.
pub fn scan(src: &[u8], mut at: usize, out: &mut Aside<Word, ()>) -> Scan<K> {
  while src.get(at) == Some(&b' ') {
    at += 1;
  }
  let Some(&byte) = src.get(at) else {
    return Scan::End { at };
  };
  let (kind, end) = match byte {
    b'a'..=b'z' => {
      let mut end = at;
      while src.get(end).is_some_and(u8::is_ascii_alphabetic) {
        end += 1;
      }
      (K::Name, end)
    }
    b',' => (K::Comma, at + 1),
    b';' => (K::Semi, at + 1),
    b'=' => (K::Eq, at + 1),
    b'(' => (K::Open, at + 1),
    b')' => (K::Close, at + 1),
    _ => return out.error((), at, at + 1),
  };
  Scan::Token {
    kind,
    start: at,
    end,
  }
}

/// A lexer of this language over one kind of source. The expression behind `|src|` shows the
/// source's text.
macro_rules! word_lexer {
  ($lexer:ident, $source:ty, |$src:ident| $bytes:expr) => {
    pub struct $lexer;

    impl<'inp> tokora::next::Lexer<'inp> for $lexer {
      type Offset = usize;
      type Source = $source;
      type Token = $crate::surface_words::Word;
      type State = ();
      type Scratch = ();
      type Span = tokora::SimpleSpan;

      fn scan(
        src: &'inp Self::Source,
        at: usize,
        (): &mut (),
        out: &mut tokora::next::Aside<$crate::surface_words::Word, ()>,
        (): &mut (),
      ) -> tokora::next::Scan<$crate::surface_words::K> {
        let bytes = {
          let $src = src;
          $bytes
        };
        $crate::surface_words::scan(bytes, at, out)
      }

      fn token(
        kind: $crate::surface_words::K,
        _: tokora::next::SliceOf<'inp, Self>,
      ) -> $crate::surface_words::Word {
        $crate::surface_words::Word(kind)
      }
    }
  };
}
// The tests of the backings make their own, under their features.
#[allow(unused_imports)]
pub(crate) use word_lexer;

word_lexer!(Words, str, |src| src.as_bytes());

/// The context over [`Words`] that stops at the first error, which says nothing but that there is
/// one.
pub type Cx<'inp> = tokora::next::FatalContext<'inp, Words, ()>;
