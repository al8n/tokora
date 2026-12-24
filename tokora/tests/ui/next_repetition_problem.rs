// A rule of a list asks the error for its own problem, and for no other. This error has no `From` for
// a list with too many items. A list without a maximum is fine with it, and one with a maximum is
// refused, where the maximum is.
#![allow(dead_code)]

use tokora::{
  ScanLookahead, SimpleSpan, Token,
  next::{Aside, FatalContext, Input, Lexer, PResult, ParseAttempt, ParseInput, Scan, TryParseInput},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
  Word,
}

impl core::fmt::Display for Kind {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    f.write_str("word")
  }
}

#[derive(Debug, Clone)]
struct Word;

impl Token<'_> for Word {
  type Kind = Kind;
  type Error = ();
  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

  fn kind(&self) -> Kind {
    Kind::Word
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

struct Words;

impl<'inp> Lexer<'inp> for Words {
  type Offset = usize;
  type Source = str;
  type Token = Word;
  type State = ();
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(_: &'inp str, at: usize, _: &mut (), _: &mut Aside<Word, ()>, _: &mut ()) -> Scan<Kind> {
    Scan::End { at }
  }

  fn token(_: Kind, _: &'inp str) -> Word {
    Word
  }
}

/// It covers what the lexer finds wrong, and nothing else.
struct MyError;

impl From<()> for MyError {
  fn from(_: ()) -> Self {
    Self
  }
}

type Cx<'inp> = FatalContext<'inp, Words, MyError>;

fn word<'inp>(inp: &mut Input<'inp, Cx<'inp>>) -> PResult<'inp, ParseAttempt<()>, Cx<'inp>> {
  Ok(inp.eat(Kind::Word)?.map(drop).into())
}

fn some<'inp>(inp: &mut Input<'inp, Cx<'inp>>) -> PResult<'inp, Vec<()>, Cx<'inp>> {
  word.repeated().collect().parse_input(inp)
}

fn at_most_two<'inp>(inp: &mut Input<'inp, Cx<'inp>>) -> PResult<'inp, Vec<()>, Cx<'inp>> {
  word.repeated().at_most(2).collect().parse_input(inp)
}

fn main() {}
