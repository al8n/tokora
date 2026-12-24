// Each rule of a list is said once, in any order. A second minimum is refused.
#![allow(dead_code)]

use tokora::{
  ScanLookahead, SimpleSpan, Token,
  next::{
    Aside, FatalContext, Lexer, Scan, TryParseInput,
    combinator::just,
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

type Cx<'inp> = FatalContext<'inp, Words, ()>;

fn in_any_order() {
  let word = || just::<_, Cx<'_>>(Kind::Word).repeated();
  let _ = word().at_least(1).at_most(2);
  let _ = word().at_most(2).at_least(1);
}

fn twice() {
  let _ = just::<_, Cx<'_>>(Kind::Word).repeated().at_least(1).at_least(2);
}

fn main() {}
