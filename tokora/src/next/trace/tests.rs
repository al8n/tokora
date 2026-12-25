use std::{panic::AssertUnwindSafe, string::String, vec::Vec};

use crate::{
  ScanLookahead, SimpleSpan, Token,
  next::trace::capture,
  next::{
    Aside, Fatal, FatalContext, Halt, Input, Lexer, Limits, PResult, ParseAttempt, ParseInput,
    Scan, TryParseInput,
    combinator::{labelled, traced},
  },
};

/// A byte that is a digit or a sign; `!` is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Tok(char);

#[derive(Debug, Clone, PartialEq, Eq)]
struct Bad;

impl Token<'_> for Tok {
  type Kind = char;
  type Error = Bad;

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

  fn kind(&self) -> char {
    self.0
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

struct Lex;

impl<'inp> Lexer<'inp> for Lex {
  type Offset = usize;
  type Source = str;
  type Token = Tok;
  type State = ();
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    src: &'inp str,
    at: usize,
    (): &mut (),
    out: &mut Aside<Tok, Bad>,
    (): &mut (),
  ) -> Scan<char> {
    match src[at..].chars().next() {
      Some('!') => out.error(Bad, at, at + 1),
      Some(kind) => Scan::Token {
        kind,
        start: at,
        end: at + 1,
      },
      None => Scan::End { at },
    }
  }

  fn token(kind: char, _: &'inp str) -> Tok {
    Tok(kind)
  }
}

type Cx<'a> = FatalContext<'a, Lex, Bad>;
type In<'a> = Input<'a, Cx<'a>>;

fn digit<'a>(inp: &mut In<'a>) -> PResult<'a, ParseAttempt<char>, Cx<'a>> {
  let digit = inp.try_expect(|token| token.data.0.is_ascii_digit())?;
  Ok(digit.map(|token| token.data.0).into())
}

fn lines(f: impl FnOnce()) -> Vec<String> {
  capture(f).1
}

/// The lines of a run are the tree of the parsers that ran, with what the input did in them.
#[test]
fn a_run_is_a_tree_of_lines() {
  let told = lines(|| {
    let mut sum = traced("sum", |inp: &mut In<'_>| {
      let mut n = 1;
      traced("digit", digit).opt().parse_input(inp)?;
      while inp.eat('+')?.is_some() {
        n += usize::from(traced("digit", digit).opt().parse_input(inp)?.is_some());
      }
      Ok(n)
    });
    assert_eq!(sum.parse_input(&mut In::new("1+x", Fatal)), Ok(1));
  });
  assert_eq!(
    told,
    [
      "> sum  @0 \"1+x\"",
      "  > digit  @0 \"1+x\"",
      "    · next '1' 0..1",
      "    · take '1' 0..1",
      "  < digit  ok  0..1",
      "  · next '+' 1..2",
      "  · take '+' 1..2",
      "  > digit  @2 \"x\"",
      "    · next 'x' 2..3",
      "  < digit  decline",
      "< sum  ok  0..2",
    ]
  );
}

/// A branch that is taken back leaves its lines, and a look says how far it went.
#[test]
fn what_is_taken_back_stays_in_the_lines() {
  let told = lines(|| {
    let mut inp = In::new("1+2", Fatal);
    let _ = inp.attempt(|inp| {
      inp.next().ok()?;
      None::<()>
    });
    let mut ahead = inp.ahead();
    let _ = (ahead.next(), ahead.next());
    assert!(inp.attempt(|inp| inp.next().ok()).is_some());
  });
  assert_eq!(
    told,
    [
      "· begin at 0",
      "· next '1' 0..1",
      "· take '1' 0..1",
      "· back to 0",
      "· next '1' 0..1",
      "· look Token('+') 1..2",
      "· begin at 0",
      "· take '1' 0..1",
      "· keep 0..1",
    ]
  );
}

/// An error, a stop, a label and the end of the text have their lines.
#[test]
fn a_failure_says_what_it_is() {
  let run = |src: &'static str, limits: Limits| {
    lines(|| {
      let two = |inp: &mut In<'_>| {
        inp.next()?;
        inp.next().map(drop)
      };
      let mut parser = traced("two", labelled("pair", two));
      let _ = parser.parse_input(&mut In::with(src, (), Fatal, limits));
    })
  };
  assert_eq!(
    run("1!", Limits::DEFAULT)[4..],
    [
      "  · error 1..2, of the lexer: Bad",
      "  · the emitter ends the parse",
      "< two  err",
    ]
  );
  let one = Limits {
    items: 1,
    ..Limits::DEFAULT
  };
  let stop = Halt::Budget { at: 1, limit: 1 };
  assert_eq!(
    run("12", one)[1..],
    [
      "  · label pair".into(),
      "  · next '1' 0..1".into(),
      "  · take '1' 0..1".into(),
      std::format!("  · stop: {stop}"),
      std::format!("< two  stop: {stop}"),
    ]
  );
  assert_eq!(run("1", Limits::DEFAULT)[4], "  · next: the end");
}

/// A long text is shown by its beginning, and a panic leaves the levels as they were.
#[test]
fn a_long_text_is_cut_and_a_panic_leaves_no_level() {
  let told = lines(|| {
    let mut inp = In::new("0123456789012345678901234567890", Fatal);
    let went = std::panic::catch_unwind(AssertUnwindSafe(|| {
      let boom = |_: &mut In<'_>| -> PResult<'_, (), Cx<'_>> { panic!("out of here") };
      let _ = traced("boom", boom).parse_input(&mut inp);
    }));
    assert!(went.is_err());
    let _ = traced("digit", digit).try_parse_input(&mut inp);
  });
  let shown = "\"01234567890123456789012…";
  assert_eq!(told[0], std::format!("> boom  @0 {shown}"));
  assert_eq!(told[1], std::format!("> digit  @0 {shown}"));
}

/// Nobody reads what a parse says of itself: it goes on all the same, also while a panic unwinds.
#[test]
fn a_line_that_cannot_be_written_ends_no_parse() {
  const CHILD: &str = "TOKORA_TRACE_WITHOUT_A_READER";
  fn all<'a>(inp: &mut Input<'a, Cx<'a>>) -> usize {
    core::iter::from_fn(|| inp.next().ok().flatten()).count()
  }
  if std::env::var_os(CHILD).is_some() {
    let mut inp = Input::<Cx<'_>>::new("1+2", Fatal);
    assert_eq!(all(&mut inp), 3);
    let mut inp = Input::<Cx<'_>>::new("1+2", Fatal);
    let went = std::panic::catch_unwind(AssertUnwindSafe(|| {
      let mut branch = inp.begin();
      all(&mut branch);
      std::panic::resume_unwind(std::boxed::Box::new("the caller's own"));
    }));
    assert!(went.is_err());
    assert_eq!((inp.offset(), all(&mut inp)), (0, 3));
    return;
  }
  let (reader, writer) = std::io::pipe().expect("a pipe");
  drop(reader);
  let me = std::env::current_exe().expect("this program");
  let name = std::thread::current().name().map(String::from);
  let status = std::process::Command::new(me)
    .args([&name.expect("a test has a name"), "--exact", "--nocapture"])
    .env(CHILD, "1")
    .stdout(std::process::Stdio::null())
    .stderr(writer)
    .status();
  assert!(status.expect("it runs").success());
}
