//! Two lexers with everything that is awkward: one over a text, and one over tokens that were lexed
//! before.

use core::ops::RangeBounds;
use std::{
  borrow::ToOwned,
  cell::{Cell, RefCell},
  string::String,
  vec::Vec,
};

use super::*;
use crate::{ScanLookahead, SimpleSpan, Token};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum K {
  Name,
  Int,
  Float,
  Dot,
  Open,
  Close,
  Str,
  Half,
  OtherHalf,
  Dedent,
  Raw,
  Le,
}

pub const KINDS: [K; 12] = [
  K::Name,
  K::Int,
  K::Float,
  K::Dot,
  K::Open,
  K::Close,
  K::Str,
  K::Half,
  K::OtherHalf,
  K::Dedent,
  K::Raw,
  K::Le,
];

impl fmt::Display for K {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "{self:?}")
  }
}

thread_local! {
  /// Panic in the nth hook of the user's that runs from now on. Zero is never.
  static BOMB: Cell<u32> = const { Cell::new(0) };
  /// Only what the input itself runs counts: neither the oracle's scans nor the test's own drops.
  static ARMED: Cell<bool> = const { Cell::new(false) };
  /// Where scans began, and in which mode.
  pub static PLACES: RefCell<Vec<(usize, Mode)>> = const { RefCell::new(Vec::new()) };
}

pub fn hook() {
  let left = BOMB.get();
  if left != 0 && ARMED.get() {
    BOMB.set(left - 1);
    if left == 1 && !std::thread::panicking() {
      if std::env::var_os("TOKORA_SEED").is_some() {
        let here = std::backtrace::Backtrace::force_capture();
        std::eprintln!("a hook panics: {here}");
      }
      // No hook of the panic's own: the test wants thousands of these.
      std::panic::resume_unwind(std::boxed::Box::new("bomb"));
    }
  }
}

/// An operation of the input.
pub fn real<T>(f: impl FnOnce() -> T) -> T {
  ARMED.set(true);
  let out = f();
  ARMED.set(false);
  out
}

pub fn arm(hooks: u32) {
  BOMB.set(hooks);
}

/// Nothing panics any more. Did it?
pub fn disarm() -> bool {
  ARMED.set(false);
  BOMB.replace(0) == 0
}

/// A string token owns its text, and dropping it is a hook of the user's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Owned(pub String);

impl Drop for Owned {
  fn drop(&mut self) {
    hook();
  }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lexeme {
  Plain(K, String),
  Str(Owned),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bad(pub usize);

impl Token<'_> for Lexeme {
  type Kind = K;
  type Error = Bad;

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

  fn kind(&self) -> K {
    match self {
      Self::Plain(kind, _) => *kind,
      Self::Str(_) => K::Str,
    }
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Mode {
  pub raw: bool,
  pub half: bool,
  pub dedents: u8,
  pub depth: u8,
}

/// A lexer that the random programs can drive.
pub trait Subject: Lexer<'static, Token = Lexeme, State = Mode, Span: PartialEq> {
  fn source(rng: &mut Rng) -> &'static Self::Source;

  /// The beginning of a source.
  fn cut(src: &'static Self::Source, rng: &mut Rng) -> &'static Self::Source;
}

pub struct Rng(pub u64);

impl Rng {
  pub fn new(seed: u64) -> Self {
    Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
  }

  pub fn below(&mut self, n: u64) -> u64 {
    self.0 ^= self.0 << 13;
    self.0 ^= self.0 >> 7;
    self.0 ^= self.0 << 17;
    (self.0 >> 11) % n
  }

  pub fn pick<T: Copy>(&mut self, of: &[T]) -> T {
    of[self.below(of.len() as u64) as usize]
  }
}

// ── over a text ──

pub struct Lex;

impl Subject for Lex {
  fn source(rng: &mut Rng) -> &'static str {
    let parts = [
      "ab", "c", "12", "1.5", "7.", ".", "(", ")", "{", "}", "\"s t\"", "\"", "%", "~", "!", "?!",
      " ", "  ", "x", "<=", "<=", "<",
    ];
    let source: String = (0..rng.below(24)).map(|_| rng.pick(&parts)).collect();
    source.leak()
  }

  fn cut(src: &'static str, rng: &mut Rng) -> &'static str {
    // The texts are ASCII.
    &src[..rng.below(src.len() as u64 + 1) as usize]
  }
}

impl<'inp> Lexer<'inp> for Lex {
  type Offset = usize;
  type Source = str;
  type Token = Lexeme;
  type State = Mode;
  type Scratch = u32;
  type Span = SimpleSpan;

  fn scan(
    src: &'inp str,
    mut at: usize,
    state: &mut Mode,
    out: &mut Aside<Lexeme, Bad>,
    scratch: &mut u32,
  ) -> Scan<K> {
    *scratch += 1;
    PLACES.with_borrow_mut(|places| places.push((at, *state)));
    let b = src.as_bytes();
    let token = |kind, start, end| Scan::Token { kind, start, end };
    if state.half {
      // The second of two tokens at one span.
      state.half = false;
      hook();
      return token(K::OtherHalf, at - 1, at);
    }
    if state.dedents != 0 {
      state.dedents -= 1;
      hook();
      return token(K::Dedent, at, at);
    }
    while at < b.len() && b[at] == b' ' {
      at += 1;
    }
    let Some(&c) = b.get(at) else {
      return Scan::End { at };
    };
    if state.raw && c != b'}' {
      return token(K::Raw, at, at + 1);
    }
    let count = |at: usize, of: fn(&u8) -> bool| {
      let rest = b.get(at..).unwrap_or_default();
      rest.iter().take_while(|c| of(c)).count()
    };
    match c {
      b'a'..=b'z' => token(K::Name, at, at + count(at, u8::is_ascii_lowercase)),
      b'0'..=b'9' => {
        let end = at + count(at, u8::is_ascii_digit);
        if b.get(end) != Some(&b'.') {
          return token(K::Int, at, end);
        }
        match count(end + 1, u8::is_ascii_digit) {
          0 => token(K::Int, at, end).looked(ReadFrontier::ReadTo(end + 1)),
          more => token(K::Float, at, end + 1 + more),
        }
      }
      // Decided by itself: nothing behind it was looked at.
      b'.' => token(K::Dot, at, at + 1).looked(ReadFrontier::ReadTo(at)),
      b'"' => {
        let end = at + 1 + count(at + 1, |c| *c != b'"');
        // The hook comes behind what is left aside: a panic leaves it there.
        let scan = if b.get(end).is_none() {
          out.error(Bad(at), at, end)
        } else {
          out.token(Lexeme::Str(Owned(src[at + 1..end].to_owned())));
          token(K::Str, at, end + 1)
        };
        hook();
        scan
      }
      b'(' | b'{' => {
        state.depth += 1;
        hook();
        if state.depth > 3 {
          return out.halt(Bad(at), at, at + 1);
        }
        token(K::Open, at, at + 1)
      }
      b')' | b'}' => {
        state.depth = state.depth.saturating_sub(1);
        state.raw = false;
        token(K::Close, at, at + 1)
      }
      b'%' => {
        state.half = true;
        token(K::Half, at, at + 1)
      }
      b'~' => {
        state.dedents = 2;
        token(K::Dedent, at, at + 1)
      }
      b'<' if b.get(at + 1) == Some(&b'=') => token(K::Le, at, at + 2),
      // No token by itself, and a limit instead of an error.
      b'<' => {
        let scan = out.halt(Bad(at), at, at + 1);
        hook();
        scan
      }
      _ => {
        let scan = out.error(Bad(at), at, at + 1);
        hook();
        scan
      }
    }
  }

  fn token(kind: K, text: &'inp str) -> Lexeme {
    Lexeme::Plain(kind, text.to_owned())
  }
}

// ── over tokens that were lexed before ──

/// The items of a text. `None` is a text that was refused.
#[derive(Debug)]
pub struct Items {
  text: &'static str,
  items: Vec<(Option<K>, usize, usize)>,
}

/// The number of an item, with its place in the text: no number, and nothing to compute with.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Place {
  pub item: usize,
  pub byte: usize,
}

impl Source<Place> for Items {
  type Slice<'s> = &'s str;

  fn is_empty(&self) -> bool {
    self.items.is_empty()
  }

  fn len(&self) -> Place {
    let (item, byte) = (self.items.len(), self.text.len());
    Place { item, byte }
  }

  fn as_slice(&self) -> &str {
    self.text
  }

  fn slice<R: RangeBounds<Place>>(&self, range: R) -> Option<&str> {
    let start = range.start_bound().map(|place| place.byte);
    self
      .text
      .get((start, range.end_bound().map(|place| place.byte)))
  }

  fn is_boundary(&self, at: Place) -> bool {
    self.text.is_char_boundary(at.byte)
  }
}

pub struct Before;

impl Subject for Before {
  fn source(rng: &mut Rng) -> &'static Items {
    let mut at = 0;
    let mut items = Vec::new();
    for _ in 0..rng.below(16) {
      let start = at + rng.below(2) as usize;
      at = start + rng.below(4) as usize;
      let kind = (rng.below(8) != 0).then(|| rng.pick(&KINDS));
      items.push((kind, start, at));
    }
    let text = "abcdefgh".repeat(at / 8 + 1);
    let text = text[..at + rng.below(2) as usize].to_owned().leak();
    std::boxed::Box::leak(std::boxed::Box::new(Items { text, items }))
  }

  fn cut(src: &'static Items, rng: &mut Rng) -> &'static Items {
    let items = src.items[..rng.below(src.items.len() as u64 + 1) as usize].to_vec();
    let text = &src.text[..items.last().map_or(0, |item| item.2)];
    std::boxed::Box::leak(std::boxed::Box::new(Items { text, items }))
  }
}

impl<'inp> Lexer<'inp> for Before {
  type Offset = Place;
  type Source = Items;
  type Token = Lexeme;
  type State = Mode;
  type Scratch = u32;
  type Span = SimpleSpan<Place>;

  fn scan(
    src: &'inp Items,
    at: Place,
    state: &mut Mode,
    out: &mut Aside<Lexeme, Bad>,
    scratch: &mut u32,
  ) -> Scan<K, Place> {
    *scratch += 1;
    let item = at.item;
    PLACES.with_borrow_mut(|places| places.push((2 * item + usize::from(state.half), *state)));
    let Some(&(kind, start, byte)) = src.items.get(item) else {
      return Scan::End { at: src.len() };
    };
    let start = Place { item, byte: start };
    let item = item + 1;
    let end = Place { item, byte };
    let Some(kind) = kind else {
      return out.error(Bad(start.byte), start, end);
    };
    let kind = match kind {
      K::Close => {
        state.raw = false;
        state.depth = state.depth.saturating_sub(1);
        kind
      }
      _ if state.raw => K::Raw,
      K::Open => {
        state.depth += 1;
        hook();
        if state.depth > 3 {
          return out.halt(Bad(start.byte), start, end);
        }
        kind
      }
      // One item, and two tokens.
      K::Half if !state.half => {
        state.half = true;
        return Scan::Token {
          kind,
          start,
          end: Place { byte, ..start },
        };
      }
      K::Half => {
        state.half = false;
        K::OtherHalf
      }
      K::Str => {
        out.token(Lexeme::Str(Owned(src.text[start.byte..byte].to_owned())));
        kind
      }
      _ => kind,
    };
    let token = Scan::Token { kind, start, end };
    match start.byte % 3 {
      0 => token,
      1 => token.looked(ReadFrontier::ReadTo(start)),
      _ => token.looked(ReadFrontier::Unbounded),
    }
  }

  fn token(kind: K, text: &'inp str) -> Lexeme {
    Lexeme::Plain(kind, text.to_owned())
  }
}
