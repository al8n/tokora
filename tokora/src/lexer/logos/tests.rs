use std::{format, vec::Vec};

use super::*;
use crate::{
  Token,
  failure::Halt,
  lexer::Lexed,
  lexer::Tokens,
  logos,
  state::{Probe, RecursionLimitExceeded, RecursionLimiter},
};

mod old;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
  Word,
  Number,
  Open,
  Close,
}

impl fmt::Display for Kind {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "{self:?}")
  }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
enum Bad {
  #[default]
  Text,
  Deep,
}

impl From<RecursionLimitExceeded> for Bad {
  fn from(_: RecursionLimitExceeded) -> Self {
    Self::Deep
  }
}

#[derive(Debug, Clone, PartialEq, logos::Logos)]
#[logos(crate = logos, extras = RecursionLimiter, error = Bad, skip r"[ \n]+")]
enum Tok<'a> {
  #[regex("[a-z]+", |lex| lex.slice())]
  Word(&'a str),
  #[regex("[0-9]+", |lex| lex.slice().parse().unwrap_or(0))]
  Number(u64),
  #[token("(", |lex| lex.extras.increase())]
  Open,
  #[token(")", |lex| lex.extras.decrease())]
  Close,
}

impl<'a> Token<'a> for Tok<'a> {
  type Kind = Kind;
  type Error = Bad;

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

  fn kind(&self) -> Kind {
    match self {
      Self::Word(_) => Kind::Word,
      Self::Number(_) => Kind::Number,
      Self::Open => Kind::Open,
      Self::Close => Kind::Close,
    }
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

const SOURCES: [&str; 7] = [
  "ab 12 (c) 7",
  "",
  "  ",
  "a ? b ?? 12",
  "((a) b",
  "a (b (c (d) e) f",
  "((((((x",
];

/// The items are those of a Logos lexer that runs through, up to and with the first limit.
#[test]
fn it_gives_what_logos_gives() {
  for src in SOURCES {
    let state = RecursionLimiter::with_limitation(3);
    let mut logos =
      crate::logos::Lexer::<<Tok<'_> as FromLogos<'_>>::Logos>::with_extras(src, state);
    let mut theirs = Vec::new();
    while let Some(item) = logos.next() {
      let item = item.map(Tok::from_logos).map_err(Into::into);
      let limit = State::check(&logos.extras).map_err(Into::into);
      let is_limit = limit.is_err();
      theirs.push((limit.and(item), is_limit));
      if is_limit {
        break;
      }
    }
    let mut tokens = Tokens::<LogosLexer<'_, Tok<'_>>>::resume(src, 0, state);
    let mine: Vec<_> = tokens.by_ref().map(|item| item.data).collect();
    assert_eq!(mine.len(), theirs.len(), "{src:?}");
    for (mine, (theirs, _)) in mine.iter().zip(&theirs) {
      match (mine, theirs) {
        (Lexed::Token(mine), Ok(theirs)) => assert_eq!(mine, theirs),
        (Lexed::Error(mine), Err(theirs)) => assert_eq!(mine, theirs),
        (mine, theirs) => panic!("{src:?}: {mine:?} is not {theirs:?}"),
      }
    }
    let limit = theirs.last().is_some_and(|(_, limit)| *limit);
    assert_eq!(tokens.halt().is_some(), limit, "{src:?}");
  }
}

/// A lexer that goes on from the place where another one met its limit meets it again.
#[test]
fn a_limit_is_met_again_from_the_same_place() {
  let src = "((a) (b ((c";
  let state = RecursionLimiter::with_limitation(2);
  let mut tokens = Tokens::<LogosLexer<'_, Tok<'_>>>::resume(src, 0, state);
  let n = tokens.by_ref().count();
  let halt = tokens.halt().cloned();
  assert!(
    matches!(halt, Some(Halt::Lexer { .. })),
    "{halt:?} after {n}"
  );
  let (at, state) = (*tokens.offset(), *tokens.state());
  let mut again = Tokens::<LogosLexer<'_, Tok<'_>>>::resume(src, at, state);
  let told = again.next().map(|item| item.data);
  assert!(matches!(told, Some(Lexed::Error(Bad::Deep))));
  assert!(again.next().is_none());
  assert_eq!(again.halt(), halt.as_ref());
}

/// Tells how far it looked, once for all and by a record of one callback.
#[derive(Debug, Clone, Default)]
struct Looked(Option<Probe>);

impl State for Looked {
  type Error = Bad;

  fn check(&self) -> Result<(), Bad> {
    Ok(())
  }

  fn take_probe(&mut self) -> Option<Probe> {
    self.0.take()
  }
}

fn two_beyond(lex: &mut logos::Lexer<'_, Long>) {
  lex.extras.0 = Some(Probe::new(lex.span().start, lex.span().end + 2));
}

#[derive(Debug, Clone, PartialEq, logos::Logos)]
#[logos(crate = logos, extras = Looked, error = Bad)]
enum Long {
  #[regex("[0-9]+", two_beyond)]
  Number,
  #[regex("[a-z]+")]
  Word,
}

impl Token<'_> for Long {
  type Kind = Kind;
  type Error = Bad;

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::Unbounded;

  fn kind(&self) -> Kind {
    match self {
      Self::Number => Kind::Number,
      Self::Word => Kind::Word,
    }
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

#[test]
fn it_says_how_far_logos_looked() {
  let long = |src| {
    let (mut state, mut out) = (Looked::default(), Aside::Empty);
    LogosLexer::<Long>::scan(src, 0, &mut state, &mut out, &mut ())
  };
  let far = |kind, read| Scan::Looked {
    kind,
    start: 0,
    end: 2,
    read,
  };
  assert_eq!(long("12abc"), far(Kind::Number, ReadFrontier::ReadTo(4)));
  assert_eq!(
    long("ab1"),
    far(Kind::Word, ReadFrontier::Unbounded),
    "the vocabulary does not say"
  );
  let (mut state, mut out) = (RecursionLimiter::new(), Aside::Empty);
  assert_eq!(
    LogosLexer::<Tok<'_>>::scan("ab", 0, &mut state, &mut out, &mut ()),
    Scan::Token {
      kind: Kind::Word,
      start: 0,
      end: 2
    }
  );
}

#[test]
fn spans_are_those_of_the_source() {
  let src = " ab  12";
  let texts: Vec<_> = Tokens::<LogosLexer<'_, Tok<'_>>>::new(src)
    .map(|item| &src[item.span.start()..item.span.end()])
    .collect();
  assert_eq!(texts, ["ab", "12"]);
  let name = LogosLexer::<'_, Long>(PhantomData);
  assert_eq!(format!("{name:?}"), "LogosLexer");
}
