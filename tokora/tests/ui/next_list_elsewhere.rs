// A list lies where its type says. This context takes its memory from an allocator of its own, and
// `Vec<()>` is a list on the heap of the program: `collect` refuses it. `Vec<(), C::Alloc>` is the list
// of the context, and `collect_in(Global)` says that the heap is meant.
#![allow(dead_code)]

use std::alloc::{Global, System};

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

type Cx<'inp> = FatalContext<'inp, Words, (), (), System>;

fn word<'inp>(inp: &mut Input<'inp, Cx<'inp>>) -> PResult<'inp, ParseAttempt<()>, Cx<'inp>> {
  Ok(inp.eat(Kind::Word)?.map(drop).into())
}

fn of_the_context<'inp>(inp: &mut Input<'inp, Cx<'inp>>) -> PResult<'inp, Vec<(), System>, Cx<'inp>> {
  word.repeated().collect().parse_input(inp)
}

fn elsewhere<'inp>(inp: &mut Input<'inp, Cx<'inp>>) -> PResult<'inp, Vec<()>, Cx<'inp>> {
  word.repeated().collect_in(Global).parse_input(inp)
}

fn nowhere<'inp>(inp: &mut Input<'inp, Cx<'inp>>) -> PResult<'inp, Vec<()>, Cx<'inp>> {
  word.repeated().collect().parse_input(inp)
}

fn main() {}
