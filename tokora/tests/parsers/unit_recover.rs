//! Today's unit tests of `combinator/skip_then_retry`: what a retry skips, what it leaves, and what
//! it tells. The rows of that file about an incomplete or a terminal error are gone: a stop is no
//! error here, and `no_recovery_from_a_stop` of the library's own tests holds that no recovery
//! passes over one.

use std::{cell::Cell, rc::Rc};

use crate::support::*;

#[derive(Debug, Clone, PartialEq, Eq)]
enum RtErr {
  Lex,
  Primary,
  Retry,
}

impl From<()> for RtErr {
  fn from(_: ()) -> Self {
    RtErr::Lex
  }
}

impl<'a, T, Kind: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, Kind, S, Lang>> for RtErr {
  fn from(_: UnexpectedToken<'a, T, Kind, S, Lang>) -> Self {
    RtErr::Lex
  }
}

#[derive(Debug, Clone, PartialEq, Logos)]
#[logos(crate = logos, skip r"[ \t\r\n]+")]
enum RtTok {
  #[regex(r"[a-z]+")]
  Word,
  #[regex(r"[0-9]+")]
  Num,
  #[token(";")]
  Semi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum RtKind {
  Word,
  Num,
  Semi,
}

impl core::fmt::Display for RtKind {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    write!(f, "{self:?}")
  }
}

impl TokenT<'_> for RtTok {
  type Kind = RtKind;
  type Error = ();

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::Unbounded;

  fn kind(&self) -> RtKind {
    match self {
      RtTok::Word => RtKind::Word,
      RtTok::Num => RtKind::Num,
      RtTok::Semi => RtKind::Semi,
    }
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

type Cx<'a> = ParserContext<'a, LogosLexer<'a, RtTok>, RtErr, Verbose<RtErr>>;

fn input(src: &str) -> Input<'_, Cx<'_>> {
  Input::new(src, Verbose::new())
}

fn neutral(_: &RtKind) -> Balance<()> {
  Balance::Neutral
}

fn is_num(t: Spanned<&RtTok, &SimpleSpan>) -> bool {
  matches!(t.data, RtTok::Num)
}

/// A number.
fn number<'inp>(inp: &mut Input<'inp, Cx<'inp>>) -> PResult<'inp, (), Cx<'inp>> {
  match inp.next()? {
    Some(t) if t.data == RtTok::Num => Ok(()),
    _ => Err(Failure::Error(RtErr::Primary)),
  }
}

/// Fails, the first time with one error and then with another, and counts how often it ran.
struct Failing(Rc<Cell<usize>>);

impl<'inp> ParseInput<'inp, Cx<'inp>> for Failing {
  type Output = ();

  fn parse_input(&mut self, _: &mut Input<'inp, Cx<'inp>>) -> PResult<'inp, (), Cx<'inp>> {
    self.0.set(self.0.get() + 1);
    Err(Failure::Error(if self.0.get() == 1 {
      RtErr::Primary
    } else {
      RtErr::Retry
    }))
  }
}

/// The spans that were passed over, with the number of tokens of each.
fn holes<'a>(inp: &Input<'a, Cx<'a>>) -> Vec<((usize, usize), usize)> {
  inp
    .emitter()
    .skipped()
    .map(|(span, tokens)| ((span.start(), span.end()), tokens))
    .collect()
}

#[test]
fn skip_then_retry_succeeds_after_one_hole() {
  let mut inp = input("a b 1");
  let mut p = number.skip_then_retry(neutral, is_num);
  assert_eq!(
    p.parse_input(&mut inp),
    Ok(()),
    "the retry parses the number"
  );
  assert_eq!(inp.span(), SimpleSpan::new(4, 5), "the number is taken");
  assert_eq!(holes(&inp), [((0, 3), 2)], "one hole: the skipped `a b`");
  assert_eq!(inp.emitter().errors().count(), 0);
}

#[test]
fn skip_then_retry_tries_each_place_once_and_gives_the_last_error() {
  let calls = Rc::new(Cell::new(0));
  let failing = Failing(calls.clone());
  let mut inp = input("1 2");
  let mut p = failing.skip_then_retry(neutral, |_: Spanned<&RtTok, &SimpleSpan>| true);
  assert_eq!(p.parse_input(&mut inp), Err(Failure::Error(RtErr::Retry)));
  assert_eq!(calls.get(), 2, "at `1`, where it began, and at `2`");
  assert_eq!(
    inp.span(),
    SimpleSpan::new(0, 1),
    "behind `2` there is no place"
  );
  assert_eq!(holes(&inp), [((0, 1), 1)]);
  assert_eq!(inp.emitter().errors().count(), 0);
}

#[test]
fn skip_then_retry_failed_sync_surfaces_the_error() {
  let mut inp = input("a b");
  let mut p = number.skip_then_retry(neutral, is_num);
  assert_eq!(p.parse_input(&mut inp), Err(Failure::Error(RtErr::Primary)));
  assert_eq!(inp.span(), SimpleSpan::new(0, 0));
  assert_eq!(holes(&inp), []);
  assert_eq!(inp.emitter().errors().count(), 0);
}

#[test]
fn skip_then_retry_advances_past_a_sync_point_that_failed_to_parse() {
  let mut inp = input("a ; 1");
  let mut p = number.skip_then_retry(neutral, |t: Spanned<&RtTok, &SimpleSpan>| {
    matches!(t.data, RtTok::Semi | RtTok::Num)
  });
  assert_eq!(p.parse_input(&mut inp), Ok(()));
  assert_eq!(inp.span(), SimpleSpan::new(4, 5));
  assert_eq!(
    holes(&inp),
    [((0, 1), 1), ((2, 3), 1)],
    "`a`, and the `;` where the try has failed"
  );
}

#[test]
fn skip_then_retry_rollback_unwinds_the_hole_emission() {
  let mut inp = input("a 1");
  let mut p = number.skip_then_retry(neutral, is_num);
  let declined: Option<()> = inp.attempt(|inp| {
    assert_eq!(p.parse_input(inp), Ok(()), "the recovery succeeds inside");
    None
  });
  assert!(declined.is_none());
  assert_eq!(inp.span(), SimpleSpan::new(0, 0), "gone back");
  assert_eq!(p.parse_input(&mut inp), Ok(()), "the second run succeeds");
  assert_eq!(holes(&inp), [((0, 1), 1)], "one hole is left");
}
