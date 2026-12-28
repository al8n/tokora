extern crate std as host;

use core::{
  fmt,
  panic::{AssertUnwindSafe, RefUnwindSafe, UnwindSafe},
  sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};
use host::{
  borrow::ToOwned as _,
  format,
  string::{String, ToString},
  sync::Mutex,
  vec::Vec,
};

use crate::{
  Aside, Fatal, FatalContext, Halt, Input, Lexer, Limits, PResult, ParseAttempt, ParseInput, Scan,
  ScanLookahead, SimpleSpan, Token, TryParseInput,
  combinator::{labelled, traced},
  trace::{TraceEvent, TraceKind, Tracer},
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

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
  depth: usize,
  kind: TraceKind,
  name: Option<String>,
  line: String,
}

#[derive(Default)]
struct Collect(Mutex<Vec<Entry>>);

impl Collect {
  fn new() -> Self {
    Self::default()
  }

  fn entries(&self) -> Vec<Entry> {
    self.0.lock().unwrap().clone()
  }

  fn lines(&self) -> Vec<String> {
    self
      .0
      .lock()
      .unwrap()
      .iter()
      .map(|entry| entry.line.clone())
      .collect()
  }
}

impl Tracer for Collect {
  fn trace(&self, event: &TraceEvent<'_>) {
    self.0.lock().unwrap().push(Entry {
      depth: event.depth(),
      kind: event.kind(),
      name: event.name().map(str::to_owned),
      line: event.to_string(),
    });
  }
}

/// The lines of a run are the tree of the parsers that ran, with what the input did in them.
#[test]
fn a_run_is_a_tree_of_lines() {
  let sink = Collect::new();
  let mut inp = In::new("1+x", Fatal).with_tracer(&sink);
  let mut sum = traced("sum", |inp: &mut In<'_>| {
    let mut n = 1;
    traced("digit", digit).opt().parse_input(inp)?;
    while inp.eat('+')?.is_some() {
      n += usize::from(traced("digit", digit).opt().parse_input(inp)?.is_some());
    }
    Ok(n)
  });
  assert_eq!(sum.parse_input(&mut inp), Ok(1));
  assert_eq!(
    sink.lines(),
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
  let meta: Vec<_> = sink
    .entries()
    .into_iter()
    .map(|e| (e.depth, e.kind, e.name))
    .collect();
  assert_eq!(
    meta,
    [
      (0, TraceKind::Enter, Some("sum".into())),
      (1, TraceKind::Enter, Some("digit".into())),
      (2, TraceKind::Step, None),
      (2, TraceKind::Step, None),
      (1, TraceKind::Ok, Some("digit".into())),
      (1, TraceKind::Step, None),
      (1, TraceKind::Step, None),
      (1, TraceKind::Enter, Some("digit".into())),
      (2, TraceKind::Step, None),
      (1, TraceKind::Decline, Some("digit".into())),
      (0, TraceKind::Ok, Some("sum".into())),
    ]
  );
}

/// The transcript in the module's docs, taken by a tracer and compared line by line.
#[test]
fn the_module_doc_transcript_matches_line_by_line() {
  #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
  enum Kind {
    Num,
    Plus,
  }

  impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
      fmt::Debug::fmt(self, f)
    }
  }

  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  struct DocTok(Kind);

  impl Token<'_> for DocTok {
    type Kind = Kind;
    type Error = ();

    const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

    fn kind(&self) -> Kind {
      self.0
    }

    fn is_trivia(&self) -> bool {
      false
    }
  }

  struct DocLex;

  impl<'inp> Lexer<'inp> for DocLex {
    type Offset = usize;
    type Source = str;
    type Token = DocTok;
    type State = ();
    type Scratch = ();
    type Span = SimpleSpan;

    fn scan(
      src: &'inp str,
      mut at: usize,
      (): &mut (),
      _: &mut Aside<DocTok, ()>,
      (): &mut (),
    ) -> Scan<Kind> {
      while src.as_bytes().get(at) == Some(&b' ') {
        at += 1;
      }
      match src.as_bytes().get(at) {
        Some(b'0'..=b'9') => Scan::Token {
          kind: Kind::Num,
          start: at,
          end: at + 1,
        },
        Some(b'+') => Scan::Token {
          kind: Kind::Plus,
          start: at,
          end: at + 1,
        },
        _ => Scan::End { at },
      }
    }

    fn token(kind: Kind, _: &'inp str) -> DocTok {
      DocTok(kind)
    }
  }

  type DocCx<'a> = FatalContext<'a, DocLex, ()>;
  type DocIn<'a> = Input<'a, DocCx<'a>>;

  fn term<'a>(inp: &mut DocIn<'a>) -> PResult<'a, (), DocCx<'a>> {
    assert!(inp.eat(Kind::Num)?.is_some());
    Ok(())
  }

  let mut sum = traced("sum", |inp: &mut DocIn<'_>| {
    traced("term", term).parse_input(inp)?;
    while inp.eat(Kind::Plus)?.is_some() {
      traced("term", term).parse_input(inp)?;
    }
    Ok(())
  });

  let sink = Collect::new();
  let mut inp = DocIn::new("1 + 2", Fatal).with_tracer(&sink);
  assert_eq!(sum.parse_input(&mut inp), Ok(()));
  assert_eq!(
    sink.lines(),
    [
      "> sum  @0 \"1 + 2\"",
      "  > term  @0 \"1 + 2\"",
      "    · next Num 0..1",
      "    · take Num 0..1",
      "  < term  ok  0..1",
      "  · next Plus 2..3",
      "  · take Plus 2..3",
      "  > term  @3 \" 2\"",
      "    · next Num 4..5",
      "    · take Num 4..5",
      "  < term  ok  3..5",
      "  · next: the end",
      "< sum  ok  0..5",
    ]
  );
}

/// Nested traced parsers keep their names and depths balanced.
#[test]
fn nested_names_report_depth_and_name() {
  let sink = Collect::new();
  let mut inp = In::new("7", Fatal).with_tracer(&sink);
  let mut parser = traced(
    "outer",
    traced(
      "middle",
      traced("inner", |inp: &mut In<'_>| inp.next().map(drop)),
    ),
  );
  assert_eq!(parser.parse_input(&mut inp), Ok(()));
  assert_eq!(
    sink.lines(),
    [
      "> outer  @0 \"7\"",
      "  > middle  @0 \"7\"",
      "    > inner  @0 \"7\"",
      "      · next '7' 0..1",
      "      · take '7' 0..1",
      "    < inner  ok  0..1",
      "  < middle  ok  0..1",
      "< outer  ok  0..1",
    ]
  );
  let pairs: Vec<_> = sink
    .entries()
    .into_iter()
    .map(|e| (e.depth, e.kind, e.name))
    .collect();
  assert_eq!(
    pairs,
    [
      (0, TraceKind::Enter, Some("outer".into())),
      (1, TraceKind::Enter, Some("middle".into())),
      (2, TraceKind::Enter, Some("inner".into())),
      (3, TraceKind::Step, None),
      (3, TraceKind::Step, None),
      (2, TraceKind::Ok, Some("inner".into())),
      (1, TraceKind::Ok, Some("middle".into())),
      (0, TraceKind::Ok, Some("outer".into())),
    ]
  );
}

/// A branch that is taken back leaves its lines, and a look says how far it went.
#[test]
fn what_is_taken_back_stays_in_the_lines() {
  let sink = Collect::new();
  let mut inp = In::new("1+2", Fatal).with_tracer(&sink);
  let _ = inp.attempt(|inp| {
    inp.next().ok()?;
    None::<()>
  });
  let mut ahead = inp.ahead();
  let _ = (ahead.next(), ahead.next());
  assert!(inp.attempt(|inp| inp.next().ok()).is_some());
  assert_eq!(
    sink.lines(),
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

/// A look-ahead that is given back still leaves its lines in the tracer.
#[test]
fn a_look_ahead_that_is_given_back_leaves_its_lines() {
  let sink = Collect::new();
  let mut inp = In::new("1+2", Fatal).with_tracer(&sink);
  let peeked = inp.look_ahead(|inp| {
    traced("probe", |inp: &mut In<'_>| {
      let a = inp.next()?;
      let b = inp.next()?;
      Ok((a.map(|t| t.data.0), b.map(|t| t.data.0)))
    })
    .parse_input(inp)
  });
  assert_eq!(peeked, Ok((Some('1'), Some('+'))));
  assert_eq!(inp.offset(), 0);
  assert_eq!(
    sink.lines(),
    [
      "· begin at 0",
      "> probe  @0 \"1+2\"",
      "  · next '1' 0..1",
      "  · take '1' 0..1",
      "  · next '+' 1..2",
      "  · take '+' 1..2",
      "< probe  ok  0..2",
      "· back to 0",
    ]
  );
}

/// An error, a stop, a label and the end of the text have their lines.
#[test]
fn a_failure_says_what_it_is() {
  let run = |src: &'static str, limits: Limits| {
    let sink = Collect::new();
    let two = |inp: &mut In<'_>| {
      inp.next()?;
      inp.next().map(drop)
    };
    let mut parser = traced("two", labelled("pair", two));
    let mut inp = In::with(src, (), Fatal, limits).with_tracer(&sink);
    let _ = parser.parse_input(&mut inp);
    sink.entries()
  };
  let err_entries = run("1!", Limits::DEFAULT);
  let err_lines: Vec<_> = err_entries.iter().map(|e| e.line.as_str()).collect();
  assert_eq!(
    err_lines[4..],
    [
      "  · error 1..2, of the lexer: Bad",
      "  · the emitter ends the parse",
      "< two  err",
    ]
  );
  assert_eq!(err_entries.last().unwrap().kind, TraceKind::Error);
  assert_eq!(err_entries.last().unwrap().name.as_deref(), Some("two"));

  let one = Limits {
    items: 1,
    ..Limits::DEFAULT
  };
  let stop = Halt::Budget { at: 1, limit: 1 };
  let stop_entries = run("12", one);
  let stop_lines: Vec<_> = stop_entries.iter().map(|e| e.line.as_str()).collect();
  assert_eq!(
    stop_lines[1..],
    [
      "  · label pair",
      "  · next '1' 0..1",
      "  · take '1' 0..1",
      &format!("  · stop: {stop}"),
      &format!("< two  stop: {stop}"),
    ]
  );
  assert_eq!(stop_entries.last().unwrap().kind, TraceKind::Stop);
  assert_eq!(stop_entries.last().unwrap().name.as_deref(), Some("two"));

  let eof_entries = run("1", Limits::DEFAULT);
  assert_eq!(eof_entries[4].line, "  · next: the end");
}

/// A long text is shown by its beginning, and a panic leaves the levels as they were.
#[test]
fn a_long_text_is_cut_and_a_panic_leaves_no_level() {
  let sink = Collect::new();
  let mut inp = In::new("0123456789012345678901234567890", Fatal).with_tracer(&sink);
  let went = host::panic::catch_unwind(AssertUnwindSafe(|| {
    let boom = |_: &mut In<'_>| -> PResult<'_, (), Cx<'_>> { panic!("out of here") };
    let _ = traced("boom", boom).parse_input(&mut inp);
  }));
  assert!(went.is_err());
  let _ = traced("digit", digit).try_parse_input(&mut inp);
  let shown = "\"01234567890123456789012…";
  let told = sink.lines();
  assert_eq!(told[0], format!("> boom  @0 {shown}"));
  assert_eq!(told[1], format!("> digit  @0 {shown}"));
  assert_eq!(sink.entries()[1].depth, 0);
}

/// A tracer that panics leaves the trace depth restored afterwards — whether it panics on enter,
/// inside a nested step, or on exit.
#[test]
fn a_panicking_tracer_leaves_depth_restored() {
  struct Boom {
    trip_on_kind: TraceKind,
    tripped: AtomicBool,
    seen: Mutex<Vec<(usize, TraceKind, Option<String>)>>,
  }

  impl Tracer for Boom {
    fn trace(&self, event: &TraceEvent<'_>) {
      self.seen.lock().unwrap().push((
        event.depth(),
        event.kind(),
        event.name().map(str::to_owned),
      ));
      if event.kind() == self.trip_on_kind && !self.tripped.swap(true, Ordering::Relaxed) {
        panic!("tracer failed");
      }
    }
  }

  for trip_on_kind in [TraceKind::Enter, TraceKind::Step, TraceKind::Ok] {
    let sink = Boom {
      trip_on_kind,
      tripped: AtomicBool::new(false),
      seen: Mutex::new(Vec::new()),
    };
    let mut inp = In::new("12", Fatal).with_tracer(&sink);
    let went = host::panic::catch_unwind(AssertUnwindSafe(|| {
      let mut nested = traced(
        "outer",
        traced("inner", |inp: &mut In<'_>| inp.next().map(drop)),
      );
      let _ = nested.parse_input(&mut inp);
    }));
    assert!(went.is_err(), "expected panic on {trip_on_kind:?}");
    assert_eq!(
      inp.trace_depth(),
      0,
      "depth must return to 0 after panic on {trip_on_kind:?}"
    );
    sink.seen.lock().unwrap().clear();
    let _ = traced("after", |inp: &mut In<'_>| inp.next().map(drop)).parse_input(&mut inp);
    let after = sink.seen.lock().unwrap().clone();
    assert_eq!(
      after[0],
      (0, TraceKind::Enter, Some("after".into())),
      "post-panic enter depth must be 0 after {trip_on_kind:?}"
    );
    assert_eq!(
      after.last().unwrap(),
      &(0, TraceKind::Ok, Some("after".into())),
      "post-panic exit depth must be 0 after {trip_on_kind:?}"
    );
  }
}

/// Without `std`, a parse with no tracer still runs cleanly (drops lines silently), and a custom
/// `Tracer` receives events with zero `std` dependency.
#[test]
fn trace_works_without_std_and_without_a_tracer() {
  struct Count(AtomicUsize);
  impl Tracer for Count {
    fn trace(&self, event: &TraceEvent<'_>) {
      let _ = (event.depth(), event.kind(), event.name());
      self.0.fetch_add(1, Ordering::Relaxed);
    }
  }

  let mut plain = In::new("1+2", Fatal);
  assert_eq!(
    traced("first", digit).try_parse_input(&mut plain),
    Ok(ParseAttempt::Accept('1'))
  );

  let count = Count(AtomicUsize::new(0));
  let mut traced_inp = In::new("1+2", Fatal).with_tracer(&count);
  assert_eq!(
    traced("first", digit).try_parse_input(&mut traced_inp),
    Ok(ParseAttempt::Accept('1'))
  );
  assert!(count.0.load(Ordering::Relaxed) >= 4);
}

/// `TraceEvent` implements `Debug` and `Display`, and `TraceKind` implements `Debug`, `Clone`,
/// `Copy`, `PartialEq`, `Eq`, `Hash`.
#[test]
fn trace_types_support_expected_traits() {
  struct Check;
  impl Tracer for Check {
    fn trace(&self, event: &TraceEvent<'_>) {
      let dbg = format!("{event:?}");
      assert!(dbg.contains("TraceEvent"));
    }
  }
  let mut inp = In::new("1", Fatal).with_tracer(&Check);
  let _ = traced("one", digit).try_parse_input(&mut inp);

  fn assert_kind<T: fmt::Debug + Clone + Copy + PartialEq + Eq + core::hash::Hash>() {}
  assert_kind::<TraceKind>();

  fn assert_input_auto_traits<T: Send + UnwindSafe>() {}
  fn assert_tracer_ref_auto_traits<T: RefUnwindSafe + Sync + ?Sized>() {}
  assert_input_auto_traits::<In<'static>>();
  assert_tracer_ref_auto_traits::<dyn Tracer>();
}

/// Nobody reads what a parse says of itself: it goes on all the same, also while a panic unwinds.
#[cfg(feature = "std")]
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
