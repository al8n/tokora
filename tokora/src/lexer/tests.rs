use std::{string::ToString, vec, vec::Vec};

use core::ops::RangeBounds;

use super::*;
use crate::{ScanLookahead, SimpleSpan};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
  Number,
  Plus,
  Open,
  Block,
}

impl fmt::Display for Kind {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "{self:?}")
  }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Tok<'a> {
  /// More than its text: the scan leaves it aside.
  Number(u64),
  Plain(Kind, &'a str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Bad {
  Byte(u8),
  Deep,
}

impl<'a> Token<'a> for Tok<'a> {
  type Kind = Kind;
  type Error = Bad;

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

  fn kind(&self) -> Kind {
    match self {
      Self::Number(_) => Kind::Number,
      Self::Plain(kind, _) => *kind,
    }
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Mode {
  depth: u8,
  /// Blocks that still have to be closed here: tokens with no width.
  blocks: u8,
}

fn plain<K>(kind: K, start: usize, end: usize) -> Scan<K> {
  Scan::Token { kind, start, end }
}

/// Sums, with a depth of two at most.
struct Sum;

impl<'inp> Lexer<'inp> for Sum {
  type Offset = usize;
  type Source = str;
  type Token = Tok<'inp>;
  type State = Mode;
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    src: &'inp str,
    mut at: usize,
    mode: &mut Mode,
    out: &mut Aside<Tok<'inp>, Bad>,
    (): &mut (),
  ) -> Scan<Kind> {
    if mode.blocks > 0 {
      mode.blocks -= 1;
      return plain(Kind::Block, at, at);
    }
    let bytes = src.as_bytes();
    while bytes.get(at) == Some(&b' ') {
      at += 1;
    }
    match bytes.get(at) {
      None => Scan::End { at },
      Some(b'+') => plain(Kind::Plus, at, at + 1),
      Some(b'0'..=b'9') => {
        let digits = bytes[at..].iter().take_while(|b| b.is_ascii_digit());
        let end = at + digits.count();
        out.token(Tok::Number(src[at..end].parse().expect("digits")));
        plain(Kind::Number, at, end).looked(ReadFrontier::ReadTo(end))
      }
      Some(b'(') if mode.depth == 2 => out.halt(Bad::Deep, at, at + 1),
      Some(b'(') => {
        mode.depth += 1;
        plain(Kind::Open, at, at + 1)
      }
      Some(b'~') => {
        mode.blocks = 2;
        plain(Kind::Block, at, at + 1)
      }
      Some(&byte) => out.error(Bad::Byte(byte), at, at + 1),
    }
  }

  fn token(kind: Kind, text: &'inp str) -> Tok<'inp> {
    Tok::Plain(kind, text)
  }
}

type Seen<'a> = (usize, usize, Result<Tok<'a>, Bad>);

fn seen<'a>(item: Spanned<Lexed<'a, Tok<'a>>, SimpleSpan>) -> Seen<'a> {
  (item.span.start(), item.span.end(), item.data.into())
}

#[test]
fn tokens_are_made_from_their_text_or_left_aside() {
  let items: Vec<_> = Tokens::<Sum>::new("12 +  7").map(seen).collect();
  assert_eq!(
    items,
    vec![
      (0, 2, Ok(Tok::Number(12))),
      (3, 4, Ok(Tok::Plain(Kind::Plus, "+"))),
      (6, 7, Ok(Tok::Number(7))),
    ]
  );
}

#[test]
fn a_refused_text_is_an_item_and_lexing_goes_on() {
  let mut tokens = Tokens::<Sum>::new("1 ? +");
  let items: Vec<_> = tokens.by_ref().map(seen).collect();
  assert_eq!(items[1], (2, 3, Err(Bad::Byte(b'?'))));
  assert_eq!(items.len(), 3);
  assert_eq!(tokens.halt(), None);
  assert!(tokens.next().is_none(), "the end stays the end");
}

#[test]
fn a_limit_of_the_lexer_is_told_once_and_ends_it() {
  let mut tokens = Tokens::<Sum>::new("((( +");
  let items: Vec<_> = tokens.by_ref().map(seen).collect();
  assert_eq!(items.len(), 3);
  assert_eq!(
    items[2],
    (2, 3, Err(Bad::Deep)),
    "the text that it would not take"
  );
  assert_eq!(tokens.halt(), Some(&Halt::Lexer { at: 2 }));
  assert!(tokens.next().is_none());
}

/// Another iterator from the same place finds the same, a stop included.
#[test]
fn it_goes_on_from_any_place() {
  for src in ["12 + (3 ~ ? + ((( 4", "~~", "", "  ", "(((", "? ?"] {
    let mut whole = Tokens::<Sum>::new(src);
    loop {
      let mut rest = Tokens::<Sum>::resume(src, *whole.offset(), *whole.state());
      let theirs: Vec<_> = rest.by_ref().map(seen).collect();
      let Some(item) = whole.next() else { break };
      assert_eq!(theirs.first(), Some(&seen(item)), "{src:?}");
    }
    if let Some(halt) = whole.halt() {
      let mut again = Tokens::<Sum>::resume(src, *whole.offset(), *whole.state());
      assert!(again.next().is_some(), "the limit is told again");
      assert_eq!(again.halt(), Some(halt), "the same place stops again");
    }
  }
}

#[test]
fn tokens_without_a_width_are_tokens() {
  let items: Vec<_> = Tokens::<Sum>::new("~+").map(seen).collect();
  assert_eq!(items[1], (1, 1, Ok(Tok::Plain(Kind::Block, ""))));
  assert_eq!(items[2], (1, 1, Ok(Tok::Plain(Kind::Block, ""))));
  assert_eq!(items[3], (1, 2, Ok(Tok::Plain(Kind::Plus, "+"))));
}

/// Gives the same empty token for ever.
struct Stands;

impl<'inp> Lexer<'inp> for Stands {
  type Offset = usize;
  type Source = str;
  type Token = Tok<'inp>;
  type State = ();
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    _: &'inp str,
    at: usize,
    (): &mut (),
    _: &mut Aside<Tok<'inp>, Bad>,
    (): &mut (),
  ) -> Scan<Kind> {
    plain(Kind::Block, at, at)
  }

  fn token(kind: Kind, text: &'inp str) -> Tok<'inp> {
    Tok::Plain(kind, text)
  }
}

#[test]
#[cfg_attr(
  miri,
  ignore = "65,536 tokens that take nothing: a count, and no smaller one is the limit"
)]
fn a_lexer_that_does_not_advance_is_stopped() {
  let mut tokens = Tokens::<Stands>::new("abc");
  assert_eq!(tokens.by_ref().count(), 65_536);
  assert_eq!(tokens.halt(), Some(&Halt::Stuck { at: 0 }));
}

/// Goes on and back by turns.
struct Swings;

impl<'inp> Lexer<'inp> for Swings {
  type Offset = usize;
  type Source = str;
  type Token = Tok<'inp>;
  type State = ();
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    _: &'inp str,
    at: usize,
    (): &mut (),
    _: &mut Aside<Tok<'inp>, Bad>,
    (): &mut (),
  ) -> Scan<Kind> {
    plain(Kind::Block, 0, (at + 1) % 3)
  }

  fn token(kind: Kind, text: &'inp str) -> Tok<'inp> {
    Tok::Plain(kind, text)
  }
}

#[test]
fn a_lexer_that_goes_back_is_stopped() {
  let mut tokens = Tokens::<Swings>::new("abc");
  assert_eq!(tokens.by_ref().count(), 3);
  assert_eq!(tokens.halt(), Some(&Halt::Stuck { at: 0 }));
}

#[test]
fn looked_keeps_what_was_found() {
  let far = Scan::Looked {
    kind: 'a',
    start: 1,
    end: 2,
    read: ReadFrontier::ReadTo(9),
  };
  assert_eq!(plain('a', 1, 2).looked(ReadFrontier::ReadTo(9)), far);
  assert_eq!(far.looked(ReadFrontier::ReadTo(9)), far);
  assert_eq!(
    Scan::<char>::End { at: 4 }.looked(ReadFrontier::ReadTo(9)),
    Scan::End { at: 4 }
  );
  let mut out = Aside::<(), _>::Empty;
  assert!(out.is_empty());
  let scan: Scan<char> = out.error("no", 1, 3).looked(ReadFrontier::ReadTo(9));
  let refused = Scan::Error {
    start: 1,
    end: 3,
    read: ReadFrontier::ReadTo(9),
  };
  assert_eq!(scan, refused);
  assert_eq!(out, Aside::Error("no"));
}

/// A span with a base, which only the source knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Global(usize, usize);

impl Span for Global {
  type Offset = usize;

  fn new(start: usize, end: usize) -> Self {
    Self(start, end)
  }

  fn into_range(self) -> core::ops::Range<usize> {
    self.0..self.1
  }

  fn start_ref(&self) -> &usize {
    &self.0
  }

  fn start_mut(&mut self) -> &mut usize {
    &mut self.0
  }

  fn into_start(self) -> usize {
    self.0
  }

  fn end_ref(&self) -> &usize {
    &self.1
  }

  fn end_mut(&mut self) -> &mut usize {
    &mut self.1
  }

  fn into_end(self) -> usize {
    self.1
  }

  fn bump(&mut self, n: &usize) {
    self.0 += n;
    self.1 += n;
  }
}

struct Based;

impl<'inp> Lexer<'inp> for Based {
  type Offset = usize;
  type Source = str;
  type Token = Tok<'inp>;
  type State = Mode;
  type Scratch = ();
  type Span = Global;

  fn scan(
    src: &'inp str,
    at: usize,
    mode: &mut Mode,
    out: &mut Aside<Tok<'inp>, Bad>,
    scratch: &mut (),
  ) -> Scan<Kind> {
    Sum::scan(src, at, mode, out, scratch)
  }

  fn token(kind: Kind, text: &'inp str) -> Tok<'inp> {
    Sum::token(kind, text)
  }

  fn span(src: &'inp str, start: usize, end: usize) -> Global {
    let base = 1000 * src.len();
    Global(base + start, base + end)
  }
}

#[test]
fn a_span_may_know_its_source() {
  let spans: Vec<_> = Tokens::<Based>::new("1 +").map(|item| item.span).collect();
  assert_eq!(spans, vec![Global(3000, 3001), Global(3002, 3003)]);
}

/// A text that was lexed before: the source is its items.
#[derive(Debug)]
struct Items<'t> {
  text: &'t str,
  items: Vec<Seen<'t>>,
}

/// The number of an item, with its place in the text.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Place {
  item: usize,
  byte: usize,
}

impl<'t> Source<Place> for Items<'t> {
  type Slice<'s>
    = &'t str
  where
    Self: 's;

  fn is_empty(&self) -> bool {
    self.items.is_empty()
  }

  fn len(&self) -> Place {
    let (item, byte) = (self.items.len(), self.text.len());
    Place { item, byte }
  }

  fn as_slice(&self) -> &'t str {
    self.text
  }

  fn slice<R: RangeBounds<Place>>(&self, range: R) -> Option<&'t str> {
    let start = range.start_bound().map(|place| place.byte);
    self
      .text
      .get((start, range.end_bound().map(|place| place.byte)))
  }

  fn is_boundary(&self, at: Place) -> bool {
    self.text.is_char_boundary(at.byte)
  }
}

struct Before;

impl<'inp> Lexer<'inp> for Before {
  type Offset = Place;
  type Source = Items<'inp>;
  type Token = Tok<'inp>;
  type State = ();
  type Scratch = ();
  type Span = SimpleSpan<Place>;

  fn scan(
    src: &'inp Items<'inp>,
    at: Place,
    (): &mut (),
    out: &mut Aside<Tok<'inp>, Bad>,
    (): &mut (),
  ) -> Scan<Kind, Place> {
    let item = at.item;
    let Some((start, end, found)) = src.items.get(item) else {
      return Scan::End { at: src.len() };
    };
    let start = Place { item, byte: *start };
    let end = Place {
      item: item + 1,
      byte: *end,
    };
    let scan = match found.clone() {
      Err(error) => out.error(error, start, end),
      Ok(token) => {
        let kind = token.kind();
        out.token(token);
        Scan::Token { kind, start, end }
      }
    };
    // It was decided before.
    scan.looked(ReadFrontier::ReadTo(start))
  }

  fn token(kind: Kind, text: &'inp str) -> Tok<'inp> {
    Tok::Plain(kind, text)
  }
}

#[test]
fn a_source_may_be_tokens_that_were_lexed_before() {
  let text = "12 + (~ ? 7 ";
  let items: Vec<_> = Tokens::<Sum>::new(text).map(seen).collect();
  let source = Items { text, items };
  let mut tokens = Tokens::<Before>::new(&source);
  let mut again = Vec::new();
  for item in tokens.by_ref() {
    let (start, end) = (item.span.start(), item.span.end());
    assert_eq!((start.item, end.item), (again.len(), again.len() + 1));
    again.push((start.byte, end.byte, item.data.into()));
  }
  assert_eq!(again, source.items);
  assert_eq!(*tokens.offset(), source.len());
}

/// Ends a token inside of a character.
struct Cuts;

impl<'inp> Lexer<'inp> for Cuts {
  type Offset = usize;
  type Source = str;
  type Token = Tok<'inp>;
  type State = ();
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    _: &'inp str,
    at: usize,
    (): &mut (),
    _: &mut Aside<Tok<'inp>, Bad>,
    (): &mut (),
  ) -> Scan<Kind> {
    plain(Kind::Plus, at, at + 1)
  }

  fn token(kind: Kind, text: &'inp str) -> Tok<'inp> {
    Tok::Plain(kind, text)
  }
}

#[test]
#[should_panic(expected = "which are no borders of its source")]
fn borders_that_are_none_are_named() {
  let _ = Tokens::<Cuts>::new("é").next();
}

#[test]
fn it_shows_itself() {
  let tokens = Tokens::<Sum>::new("1");
  assert_eq!(tokens.source(), "1");
  assert!(std::format!("{tokens:?}").starts_with("Tokens"));
  assert_eq!(Kind::Plus.to_string(), "Plus");
}
