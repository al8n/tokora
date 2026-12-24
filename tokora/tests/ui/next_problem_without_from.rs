// A dialect lists the problems that its grammar can meet, and an error type has a `From` impl for
// each. This one has none for a delimiter that is never closed: it is refused, and the message names
// the problem.
#![allow(dead_code)]

use tokora::{
  ScanLookahead, SimpleSpan, Token,
  next::{
    Aside, Context, FatalContext, Lexer, Scan,
    problem::{UnclosedOf, UnexpectedTokenOf},
  },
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

trait Dialect<'inp>:
  Context<'inp, Error: From<UnexpectedTokenOf<'inp, Self>> + From<UnclosedOf<'inp, Self>>>
{
}

struct Wrong;

type Cx<'inp> = FatalContext<'inp, Words, Wrong>;

impl From<()> for Wrong {
  fn from(_: ()) -> Self {
    Self
  }
}

impl<'inp> From<UnexpectedTokenOf<'inp, Cx<'inp>>> for Wrong {
  fn from(_: UnexpectedTokenOf<'inp, Cx<'inp>>) -> Self {
    Self
  }
}

impl<'inp> Dialect<'inp> for Cx<'inp> {}

fn main() {}
