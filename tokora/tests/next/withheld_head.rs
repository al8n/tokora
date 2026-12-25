//! Today's `withheld_head` tests over the next layer. On a source that may go on, an item that
//! touches the end is withheld: the parse waits, and the item is neither given nor paid for.

use std::cell::Cell;

use tokora::next::{
  Aside, Lexer, Scan,
  input::{Budget, PartialSession},
};

use crate::support::*;

thread_local! {
  static SCANS: Cell<usize> = const { Cell::new(0) };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Kind;

impl core::fmt::Display for Kind {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    f.write_str("word")
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Word;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Refused;

impl TokenT<'_> for Word {
  type Kind = Kind;
  type Error = Refused;

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

  fn kind(&self) -> Kind {
    Kind
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

impl From<Refused> for E {
  fn from(_: Refused) -> Self {
    E
  }
}

/// A letter, or with the state `true` a run of letters. `!` is refused, blanks are skipped.
struct Letters;

impl<'inp> Lexer<'inp> for Letters {
  type Offset = usize;
  type Source = str;
  type Token = Word;
  type State = bool;
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    src: &'inp str,
    mut at: usize,
    runs: &mut bool,
    out: &mut Aside<Word, Refused>,
    (): &mut (),
  ) -> Scan<Kind> {
    SCANS.set(SCANS.get() + 1);
    let bytes = src.as_bytes();
    while bytes.get(at) == Some(&b' ') {
      at += 1;
    }
    match bytes.get(at) {
      None => Scan::End { at },
      Some(b'!') => out.error(Refused, at, at + 1),
      Some(_) => {
        let mut end = at + 1;
        while *runs && bytes.get(end).is_some_and(u8::is_ascii_lowercase) {
          end += 1;
        }
        out.token(Word);
        Scan::Token {
          kind: Kind,
          start: at,
          end,
        }
      }
    }
  }

  fn token(_: Kind, _: &'inp str) -> Word {
    Word
  }
}

type Cx<'a, M = Silent> = ParserContext<'a, Letters, E, M>;

fn partial(src: &str, items: usize, runs: bool) -> Input<'_, Cx<'_>> {
  SCANS.set(0);
  let limits = Limits::DEFAULT.with_items(items).with_is_final(false);
  Input::<Cx<'_>>::with(src, runs, Silent, limits)
}

fn waits<T: std::fmt::Debug, Er: std::fmt::Debug>(out: Result<T, Failure<Er>>) {
  assert!(
    matches!(&out, Err(Failure::Halt(halt)) if halt.is_incomplete()),
    "{out:?}"
  );
}

/// A look and the take after it wait alike, and the word is lexed once.
#[test]
fn a_plain_peek_then_consume_stays_incomplete() {
  let mut inp = partial("x", 1, true);
  waits(inp.peek());
  waits(inp.next());
  waits(inp.head().map(drop));
  assert_eq!((SCANS.get(), inp.spent()), (1, 0));
}

#[test]
fn each_shape_takes_the_head_once_the_input_is_sealed() {
  let mut inp = partial("x", 1, true);
  waits(inp.peek());
  let mut inp = inp.seal();
  let span = inp.next().expect("sealed").map(|token| token.span);
  assert_eq!(span, Some(SimpleSpan::new(0, 1)));
  assert_eq!((SCANS.get(), inp.spent()), (2, 1));
  assert!(matches!(inp.next(), Ok(None)));
}

#[test]
fn a_session_asks_for_more_input_instead_of_latching() {
  let mut session =
    PartialSession::new(true, Budget::Unbounded).with_limits(Limits::DEFAULT.with_items(1));
  fn one<'a>(inp: &mut Input<'a, Cx<'a>>) -> PResult<'a, Option<usize>, Cx<'a>> {
    let _ = inp.peek()?;
    Ok(inp.next()?.map(|token| token.span.end()))
  }
  waits(session.parse::<Cx<'_>, _>("x", false, Silent, one));
  let out = session.parse::<Cx<'_>, _>("xy", true, Silent, one);
  assert!(matches!(out, Ok(Some(2))), "{out:?}");
}

/// The state says what is a word: after a switch the text is lexed again.
#[test]
fn a_state_switch_between_the_peek_and_the_consume_lexes_again() {
  let mut inp = partial("xy", 2, true);
  waits(inp.peek());
  inp.set_state(false);
  let span = inp.next().expect("a letter").map(|token| token.span);
  assert_eq!(span, Some(SimpleSpan::new(0, 1)));
  assert_eq!(SCANS.get(), 2);
}

/// A stop that was met in a branch stays when the branch is given up, and nothing is lexed for it.
#[test]
fn a_rollback_across_the_withheld_point_keeps_a_verdict_whose_key_matches() {
  let mut inp = partial("a x", 8, true);
  let mut branch = inp.begin();
  assert!(matches!(branch.next(), Ok(Some(_))));
  waits(branch.next());
  branch.rollback();
  assert_eq!(inp.offset(), 0);
  let scans = SCANS.get();
  waits(inp.peek());
  assert_eq!(SCANS.get(), scans);
}

#[test]
fn a_rollback_to_another_state_leaves_the_verdict_unused() {
  let mut inp = partial("xy", 8, false);
  let mut branch = inp.begin();
  branch.set_state(true);
  waits(branch.peek());
  assert!(branch.lift_stop().is_some());
  branch.rollback();
  assert!(!*inp.state());
  let span = inp.next().expect("a letter").map(|token| token.span);
  assert_eq!(span, Some(SimpleSpan::new(0, 1)));
}

/// What a branch was told goes with it, and is told again, once, on the way that is kept.
#[test]
fn a_rollback_that_takes_back_the_runs_report_lexes_again() {
  type Told<'a> = Cx<'a, Verbose<E>>;
  let limits = Limits::DEFAULT.with_is_final(false);
  let mut inp = Input::<Told<'_>>::with("! x", true, Verbose::new(), limits);
  let mut branch = inp.begin();
  waits(branch.next());
  assert_eq!(branch.emitter().len(), 1);
  assert!(branch.lift_stop().is_some());
  branch.rollback();
  assert_eq!(inp.emitter().len(), 0);
  waits(inp.next());
  assert_eq!(inp.emitter().len(), 1);
}
