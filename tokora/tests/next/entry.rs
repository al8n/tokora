//! The builder of a parse: nothing of the context is named where the grammar says it, and whatever
//! stands for a text or for bytes will do as the source.

use core::fmt;

use crate::support::*;
use tokora::next::{Aside, Lexer, Parser, Scan};

#[derive(Debug, Clone, PartialEq, Eq)]
struct Wrong(String);

impl From<()> for Wrong {
  fn from((): ()) -> Self {
    Self("the lexer refuses it".into())
  }
}

/// The sum of the numbers between `+`: for any emitter, any memory.
fn sum<'inp, C: TestCx<'inp, Wrong>>(inp: &mut Input<'inp, C>) -> PResult<'inp, i64, C> {
  let mut sum = 0;
  loop {
    match inp.next()? {
      Some(Spanned {
        data: Token::Num(n),
        ..
      }) => sum += n,
      Some(token) => {
        inp.emit(token.span, Wrong(format!("no number: {:?}", token.data)))?;
      }
      None => return Err(Wrong("a number is missing".into()).into()),
    }
    if inp.eat(TokenKind::Plus)?.is_none() {
      return Ok(sum);
    }
  }
}

#[test]
fn a_parse_needs_no_name_for_its_context() {
  assert_eq!(Parser::new(sum).parse("1 + 2"), Ok(3));
  let owned = String::from("1 + 2 + 3");
  assert_eq!(Parser::new(sum).parse_str(&owned), Ok(6));
  assert_eq!(
    Parser::new(sum).parse_str("1 +").map_err(Failure::error),
    Err(Some(Wrong("a number is missing".into())))
  );
}

/// An emitter that is lent is free again when the parse is over, also while something that borrows the
/// text is still in use.
#[test]
fn a_lent_emitter_does_not_live_as_long_as_the_text() {
  fn words<'inp, C: TestCx<'inp, Wrong>>(
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, Vec<&'inp str>, C> {
    let mut words = Vec::new();
    loop {
      if let Some(word) = inp.eat(TokenKind::Ident)? {
        words.push(inp.text(&word));
      } else if let Some(other) = inp.next()? {
        inp.emit(other.span, Wrong(format!("no word: {:?}", other.data)))?;
      } else {
        return Ok(words);
      }
    }
  }
  let text = String::from("ab , cd");
  let mut told = Verbose::<Wrong>::new();
  let words = {
    type Cx<'inp, 'e> = ParserContext<'inp, TestLexer<'inp>, Wrong, &'e mut Verbose<Wrong>>;
    words(&mut Input::<Cx<'_, '_>>::new(&text, &mut told))
  };
  assert_eq!(told.errors().count(), 1);
  let again = Parser::new(sum)
    .with_emitter(&mut told)
    .parse_str("1 + ;+ 2");
  assert_eq!((again, told.errors().count()), (Ok(3), 2));
  assert_eq!(words, Ok(vec!["ab", "cd"]));
}

#[test]
fn a_parse_has_its_options_by_name() {
  let mut told = Verbose::<Wrong>::new();
  let out = Parser::new(sum)
    .with_emitter(&mut told)
    .parse_str("1 + ; + 2 + , + 4");
  assert_eq!((out, told.errors().count()), (Ok(7), 2));

  let few = Limits::DEFAULT.with_items(2);
  let out = Parser::new(sum).with_limits(few).parse_str("1 + 2");
  assert_eq!(out, Err(Failure::Halt(Halt::budget(3, 2))));

  let (out, told) = Parser::new(sum)
    .with_emitter(Verbose::<Wrong>::new())
    .run("; + 1");
  assert_eq!((out, told.errors().count()), (Ok(1), 1));
}

// ── bytes, and a lexer that begins in a state ──

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Byte(u8);

impl fmt::Display for Byte {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "{:#04x}", self.0)
  }
}

impl TokenT<'_> for Byte {
  type Kind = Byte;
  type Error = String;

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

  fn kind(&self) -> Byte {
    *self
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

/// Every byte with the state added to it. Its state has no `Default`.
struct Shifted;

#[derive(Clone, Copy)]
struct By(u8);

impl<'inp> Lexer<'inp> for Shifted {
  type Offset = usize;
  type Source = [u8];
  type Token = Byte;
  type State = By;
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    src: &'inp [u8],
    at: usize,
    by: &mut By,
    _: &mut Aside<Byte, String>,
    (): &mut (),
  ) -> Scan<Byte> {
    match src.get(at) {
      Some(byte) => Scan::Token {
        kind: Byte(byte + by.0),
        start: at,
        end: at + 1,
      },
      None => Scan::End { at },
    }
  }

  fn token(kind: Byte, _: &'inp [u8]) -> Byte {
    kind
  }
}

fn all<'inp, C>(inp: &mut Input<'inp, C>) -> PResult<'inp, Vec<u8>, C>
where
  C: Context<'inp, Lexer = Shifted, Error = String, Lang = ()>,
{
  let mut all = Vec::new();
  while let Some(token) = inp.next()? {
    all.push(token.data.0);
  }
  Ok(all)
}

#[test]
fn a_lexer_begins_in_the_state_that_is_given() {
  let bytes = vec![1, 2, 3];
  let parser = || Parser::new(all).with_state(By(1));
  assert_eq!(parser().parse_slice(&bytes), Ok(vec![2, 3, 4]));
  assert_eq!(parser().parse(&bytes[1..]), Ok(vec![3, 4]));
}

/// What stands for bytes or for a text is taken as one.
#[cfg(all(feature = "bytes_1", feature = "bstr_1", feature = "hipstr_0_8"))]
#[test]
fn a_backing_stands_for_its_text() {
  let bytes = bytes_1::Bytes::from_static(&[1, 2]);
  let parser = || Parser::new(all).with_state(By(0));
  assert_eq!(parser().parse_slice(&bytes), Ok(vec![1, 2]));
  let bytes = bstr_1::BStr::new(&[3u8, 4]);
  assert_eq!(parser().parse_slice(bytes), Ok(vec![3, 4]));
  let text = hipstr_0_8::HipStr::from("1 + 2");
  assert_eq!(Parser::new(sum).parse_str(&text), Ok(3));
}
