// A mark or a pair of one's own is one for the tokens that it is implemented for. A grammar of another
// language, whose tokens are others, does not take it: the last line alone is refused.
#![allow(dead_code)]

use tokora::{
  ScanLookahead, Token,
  delimiter::DelimiterKind,
  next::punct::{Pair, Punct},
  utils::CowStr,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Kind;

impl core::fmt::Display for Kind {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    f.write_str("begin")
  }
}

#[derive(Debug, Clone)]
struct Mine;

#[derive(Debug, Clone)]
struct Theirs;

impl Token<'_> for Mine {
  type Kind = Kind;
  type Error = ();
  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

  fn kind(&self) -> Kind {
    Kind
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

impl Token<'_> for Theirs {
  type Kind = Kind;
  type Error = ();
  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

  fn kind(&self) -> Kind {
    Kind
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

struct Begin;

impl Punct<'_, Mine> for Begin {
  type At<S, Lang: ?Sized> = S;

  fn name() -> CowStr {
    CowStr::from_static("begin")
  }

  fn kind() -> Kind {
    Kind
  }

  fn at<S, Lang: ?Sized>(span: S) -> S {
    span
  }
}

/// `begin .. begin`
struct Block;

impl Pair<'_, Mine> for Block {
  type Open = Begin;
  type Close = Begin;

  const KIND: DelimiterKind = DelimiterKind::Custom("mine::Block");

  fn name() -> CowStr {
    CowStr::from_static("begin .. begin")
  }
}

fn encloses<T: Token<'static>, D: Pair<'static, T>>() {}

fn main() {
  encloses::<Mine, Block>();
  encloses::<Theirs, Block>();
}
