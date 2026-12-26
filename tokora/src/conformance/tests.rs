use std::{
  boxed::Box,
  format,
  panic::{AssertUnwindSafe, catch_unwind},
  string::String,
  vec::Vec,
};

use super::*;
use crate::{
  ScanLookahead, SimpleSpan, Token,
  cst::EventMark,
  emitter::{Answer, CstEmitter, Emitter, Ending, Fatal, Silent, Verbose},
  error::TooFew,
  lexer::ReadFrontier,
  lexer::{Aside, KindOf, LexErrorOf, Lexer, Scan},
  memory::{Heap, Memory, Ring},
  problem::Problem,
  utils::Ignored,
};

mod old;

/// What a check says when it fails. It has to.
fn told(check: impl FnOnce()) -> String {
  let went = catch_unwind(AssertUnwindSafe(check));
  let panic = went.expect_err("the kit has to notice it");
  match panic.downcast::<String>() {
    Ok(text) => *text,
    Err(other) => String::from(*other.downcast::<&str>().expect("a text")),
  }
}

// ── lexers ──

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Tok(Kind, u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
  Blank,
  Number,
  Sign,
}

impl core::fmt::Display for Kind {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    write!(f, "{self:?}")
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Bad(u8);

impl Token<'_> for Tok {
  type Kind = Kind;
  type Error = Bad;

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::Unbounded;
  const SURFACES_TRIVIA: bool = true;

  fn kind(&self) -> Kind {
    self.0
  }

  fn is_trivia(&self) -> bool {
    self.0 == Kind::Blank
  }
}

/// What is wrong with a lexer of this family.
const NOTHING: u8 = 0;
const KEEPS_IN_THE_SCRATCH: u8 = 1;
const GOES_BACK: u8 = 2;
const CUTS_A_LETTER: u8 = 3;
const TAKES_NOTHING: u8 = 4;
const SAYS_ANOTHER_KIND: u8 = 5;
const LEAVES_A_BLANK_OUT: u8 = 6;
const HIDES_ITS_LOOK: u8 = 7;
const KEEPS_AN_ADDRESS: u8 = 8;
const ENDS_BEYOND: u8 = 9;
/// No clause broken: a number says that it was decided by a look to anywhere.
const LOOKS_FAR: u8 = 10;

/// Numbers, `1.` and `1.5` among them, signs of one letter, and blanks. `$` is refused, and `%` stops
/// it. `WRONG` is the clause of the contract that it breaks.
struct Numbers<const WRONG: u8>;

/// Whether it is in a number, and where the text lay when it began.
#[derive(Debug, Clone, Copy, Default)]
struct Mode {
  signs: usize,
  address: Option<usize>,
}

impl<'inp, const WRONG: u8> Lexer<'inp> for Numbers<WRONG> {
  type Offset = usize;
  type Source = str;
  type Token = Tok;
  type State = Mode;
  type Scratch = usize;
  type Span = SimpleSpan;

  fn scan(
    src: &'inp str,
    at: usize,
    mode: &mut Mode,
    out: &mut Aside<Tok, Bad>,
    scans: &mut usize,
  ) -> Scan<Kind> {
    *scans += 1;
    let bytes = src.as_bytes();
    let Some(&byte) = bytes.get(at) else {
      return Scan::End {
        at: at + usize::from(WRONG == ENDS_BEYOND),
      };
    };
    let run = |from: usize, is: fn(&u8) -> bool| {
      from + bytes[from..].iter().take_while(|byte| is(byte)).count()
    };
    let address = *mode.address.get_or_insert(src.as_ptr().addr());
    match byte {
      b' ' if WRONG == LEAVES_A_BLANK_OUT && at > 0 => Self::scan(src, at + 1, mode, out, scans),
      b' ' => Scan::Token {
        kind: Kind::Blank,
        start: at,
        end: run(at, |byte| *byte == b' '),
      },
      b'0'..=b'9' => {
        let mut end = run(at, u8::is_ascii_digit);
        let mut read = end;
        // `1.` is a number only with a digit behind the dot.
        if bytes.get(end) == Some(&b'.') {
          read = end + 1;
          if bytes.get(read).is_some_and(u8::is_ascii_digit) {
            end = run(read, u8::is_ascii_digit);
            read = end;
          }
        }
        let mut value = (end - at) as u64;
        if WRONG == KEEPS_IN_THE_SCRATCH {
          value += *scans as u64;
        }
        if WRONG == KEEPS_AN_ADDRESS {
          value += u64::from(address != src.as_ptr().addr());
        }
        let kind = if WRONG == SAYS_ANOTHER_KIND {
          Kind::Sign
        } else {
          Kind::Number
        };
        out.token(Tok(kind, value));
        let scan = Scan::Token {
          kind: Kind::Number,
          start: at,
          end,
        };
        if WRONG == HIDES_ITS_LOOK {
          scan
        } else if WRONG == LOOKS_FAR {
          scan.looked(ReadFrontier::Unbounded)
        } else {
          scan.looked(ReadFrontier::ReadTo(read))
        }
      }
      b'$' => out.error(Bad(byte), at, at + 1),
      b'%' => out.halt(Bad(byte), at, at + 1),
      _ => {
        mode.signs += 1;
        let width = src[at..].chars().next().map_or(1, char::len_utf8);
        let (start, end) = match WRONG {
          GOES_BACK if at > 2 => (at - 1, at + width),
          CUTS_A_LETTER if width > 1 => (at, at + 1),
          // It gives up in the end, so that a kit without its bound fails and does not hang.
          TAKES_NOTHING if mode.signs < 100_000 => (at, at),
          _ => (at, at + width),
        };
        out.token(Tok(Kind::Sign, mode.signs as u64));
        Scan::Token {
          kind: Kind::Sign,
          start,
          end,
        }
      }
    }
  }

  fn token(kind: Kind, _: &'inp str) -> Tok {
    Tok(kind, 0)
  }
}

const TEXTS: [&str; 8] = ["", "1", "1.", "1.5 2.x", " +1 $ é- 12", "é", "1+%2", "  "];

fn check<const WRONG: u8>() {
  for text in TEXTS {
    let copy = &*Box::leak(String::from(text).into_boxed_str());
    let kit = Harness::<Numbers<WRONG>>::new();
    kit.run(text);
    kit.run_cut(text);
    kit.run_moved(text, copy);
  }
}

#[test]
fn a_lexer_that_keeps_its_contract_passes() {
  check::<NOTHING>();
}

/// Each clause is broken once, and the kit names it.
#[test]
fn a_lexer_that_breaks_a_clause_is_told_which() {
  let cases: [(fn(), &str); 9] = [
    (check::<KEEPS_IN_THE_SCRATCH>, "one with another scratch"),
    (check::<GOES_BACK>, "An item lies between the offset"),
    (check::<CUTS_A_LETTER>, "are no borders of the source"),
    (check::<TAKES_NOTHING>, "items in a row take nothing"),
    (
      check::<SAYS_ANOTHER_KIND>,
      "says Number, and its token is a Sign",
    ),
    (check::<LEAVES_A_BLANK_OUT>, "nothing is said of"),
    (
      check::<HIDES_ITS_LOOK>,
      "is no beginning of what the whole gives",
    ),
    (
      check::<KEEPS_AN_ADDRESS>,
      "keeps something outside of its state",
    ),
    (check::<ENDS_BEYOND>, "the end of the source, which is"),
  ];
  for (i, (check, clause)) in cases.into_iter().enumerate() {
    let told = told(check);
    assert!(told.contains(clause), "{}: {told}", i + 1);
  }
}

/// A source whose `cut` gives a byte less than it was asked for.
#[derive(Debug)]
struct Short {
  text: String,
  less: Option<Box<Short>>,
}

impl Short {
  fn new(text: &str) -> Self {
    let less = text.char_indices().last();
    Self {
      text: text.into(),
      less: less.map(|(end, _)| Box::new(Self::new(&text[..end]))),
    }
  }
}

impl crate::Source<usize> for Short {
  type Slice<'source> = &'source str;

  fn is_empty(&self) -> bool {
    self.text.is_empty()
  }

  fn len(&self) -> usize {
    self.text.len()
  }

  fn as_slice(&self) -> &str {
    &self.text
  }

  fn slice<R>(&self, range: R) -> Option<&str>
  where
    R: core::ops::RangeBounds<usize>,
  {
    crate::Source::slice(self.text.as_str(), range)
  }

  fn is_boundary(&self, at: usize) -> bool {
    self.text.is_char_boundary(at)
  }
}

impl Cut<usize> for Short {
  fn cuts(&self) -> impl Iterator<Item = usize> + '_ {
    0..=self.text.len()
  }

  fn cut(&self, at: &usize) -> &Self {
    let mut part = self;
    while part.text.len() >= *at {
      match &part.less {
        Some(less) => part = less,
        None => break,
      }
    }
    part
  }
}

/// A sign for each byte of a [`Short`].
struct OverShort;

impl<'inp> Lexer<'inp> for OverShort {
  type Offset = usize;
  type Source = Short;
  type Token = Tok;
  type State = ();
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    src: &'inp Short,
    at: usize,
    (): &mut (),
    _: &mut Aside<Tok, Bad>,
    (): &mut (),
  ) -> Scan<Kind> {
    if at == src.text.len() {
      return Scan::End { at };
    }
    Scan::Token {
      kind: Kind::Sign,
      start: at,
      end: at + 1,
    }
  }

  fn token(kind: Kind, _: &'inp str) -> Tok {
    Tok(kind, 0)
  }
}

#[test]
fn a_source_whose_cut_gives_less_is_told() {
  let src = Short::new("abc");
  Harness::<OverShort>::new().run(&src);
  let told = told(|| {
    Harness::<OverShort>::new().run_cut(&src);
  });
  assert!(told.contains("is not its beginning"), "{told}");
}

/// Every byte is an item, and `!` is what this says: `TWISTS` stops at it with an error that depends on
/// what stands behind the next byte, and does not say that it looked. `STANDS` refuses it for ever, and
/// goes no further.
struct Bytes<const DOES: u8>;

const TWISTS: u8 = 0;
const STANDS: u8 = 1;

impl<'inp, const DOES: u8> Lexer<'inp> for Bytes<DOES> {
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
  ) -> Scan<Kind> {
    match src.as_bytes().get(at) {
      None => Scan::End { at },
      Some(b'!') if DOES == STANDS => out.error(Bad(0), at, at),
      Some(b'!') => out.halt(Bad(u8::from(src.len() > at + 2)), at, at + 1),
      Some(_) => Scan::Token {
        kind: Kind::Sign,
        start: at,
        end: at + 1,
      },
    }
  }

  fn token(kind: Kind, _: &'inp str) -> Tok {
    Tok(kind, 0)
  }
}

/// A limit is an answer as every other item is: what it says must not depend on what was cut off.
#[test]
fn a_limit_that_says_something_else_at_a_cut_is_told() {
  let told = told(|| {
    Harness::<Bytes<TWISTS>>::new().run_cut("a!xy");
  });
  assert!(told.contains("the text ends as"), "{told}");
}

#[test]
fn a_lexer_that_goes_no_further_is_told_by_the_emitter_kits() {
  let told = told(|| wrapper_forwards::<Bytes<STANDS>, Wrong, _, _>("a!", few, |r| r, |r| r));
  assert!(told.contains("at 1"), "{told}");
}

#[test]
fn a_lexer_that_goes_no_further_is_told_at_each_cut() {
  let (text, copy) = ("a!", String::from("a!"));
  let cases = [
    told(|| Harness::<Bytes<STANDS>>::new().run(text)),
    told(|| _ = Harness::<Bytes<STANDS>>::new().run_cut(text)),
    told(|| _ = Harness::<Bytes<STANDS>>::new().run_moved(text, &copy)),
  ];
  for told in cases {
    assert!(told.contains("items in a row take nothing at 1"), "{told}");
  }
}

/// Where the parse waits although an item ends in front of the cut, the kit counts the place and goes
/// on.
#[test]
fn the_places_where_more_is_held_back_are_counted() {
  let honest = Harness::<Numbers<NOTHING>>::new();
  let found = honest.run_cut("12 +3");
  assert_eq!((found.places, found.held_back), (6, 0));
  // `2.` has to be looked at to know that `2` is a number.
  let found = honest.run_cut("1.5 2.x");
  assert_eq!((found.places, found.held_back), (8, 1));
  // A number that claims a look to anywhere holds the whole parse back from the second byte on.
  let found = Harness::<Numbers<LOOKS_FAR>>::new().run_cut("1+1+1");
  assert_eq!((found.places, found.held_back), (6, 4));
}

/// The crate's own adapter keeps the contract, and with it a grammar of Logos.
#[cfg(feature = "logos_0_16")]
#[test]
fn a_lexer_by_logos_keeps_its_contract() {
  use crate::{lexer::LogosLexer, logos::Logos};

  #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Logos)]
  #[logos(crate = crate::logos, skip r"[ \n]+")]
  enum Word {
    #[regex("[a-z]+")]
    Name,
    #[regex(r"[0-9]+(\.[0-9]+)?")]
    Number,
    #[token(".")]
    Dot,
    #[regex(r#""[^"]*""#)]
    Text,
  }

  impl core::fmt::Display for Word {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
      write!(f, "{self:?}")
    }
  }

  impl Token<'_> for Word {
    type Kind = Self;
    type Error = ();

    const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::Unbounded;

    fn kind(&self) -> Self {
      *self
    }

    fn is_trivia(&self) -> bool {
      false
    }
  }

  for text in ["", "ab 12.5 1.x \"é\" ? \"open", "a\nb", "..1"] {
    let kit = Harness::<LogosLexer<'_, Word>>::new();
    kit.run(text);
    kit.run_cut(text);
  }
}

// ── emitters ──

type Good = Numbers<NOTHING>;
const TEXT: &str = "1 + 2 $ 3 4 5 6 7 8 9";

#[derive(Debug, Clone, PartialEq, Eq)]
enum Wrong {
  Lexer(Bad),
  Few(usize),
}

impl From<Bad> for Wrong {
  fn from(bad: Bad) -> Self {
    Self::Lexer(bad)
  }
}

impl From<TooFew> for Wrong {
  fn from(few: TooFew) -> Self {
    Self::Few(few.nums())
  }
}

fn few() -> TooFew {
  TooFew::new(SimpleSpan::new(0, 1), 1, 2)
}

#[test]
fn the_emitters_of_the_crate_forget_what_is_taken_back() {
  emitter_forgets::<Good, Wrong, _, _, _>(TEXT, few, || Fatal, |_| ());
  emitter_forgets::<Good, Wrong, _, _, _>(TEXT, few, || Silent, |_| ());
  emitter_forgets::<Good, Wrong, _, _, _>(TEXT, few, Ignored::default, |_| ());
  emitter_forgets::<Good, Wrong, _, _, _>(TEXT, few, Verbose::<Wrong>::new, |told| {
    let lines = told.diagnostics().map(|line| format!("{line:?}"));
    lines.collect::<Vec<_>>()
  });
}

/// The label stack follows parser scopes; a mark records the diagnostics alone.
#[derive(Default)]
struct StoppingWithLabels {
  labels: Vec<&'static str>,
  errors: Vec<(SimpleSpan, usize)>,
}

impl Emitter<'_, Good, Wrong> for StoppingWithLabels {
  type Mark = usize;

  fn mark(&mut self) -> usize {
    self.errors.len()
  }

  fn rewind(&mut self, _: &usize, mark: usize) {
    self.errors.truncate(mark);
  }

  fn error(&mut self, span: SimpleSpan, _: Wrong) -> Answer<Wrong> {
    self.errors.push((span, self.labels.len()));
    Err(Ending::Stopped(1))
  }

  fn lexer_error(&mut self, span: SimpleSpan, error: Bad) -> Answer<Wrong> {
    self.error(span, Wrong::Lexer(error))
  }

  fn enter_label(&mut self, name: &'static str) {
    self.labels.push(name);
  }

  fn exit_label(&mut self) {
    self.labels.pop().expect("a label is open");
  }
}

#[test]
fn an_emitter_with_labels_that_stops_still_forgets_a_branch() {
  let mut emitter = StoppingWithLabels::default();
  emitter.enter_label("outer");
  let mark = emitter.mark();
  emitter.enter_label("inner");
  let span = SimpleSpan::new(0, 1);
  assert_eq!(
    emitter.error(span, Wrong::Lexer(Bad(0))),
    Err(Ending::Stopped(1))
  );
  emitter.exit_label();
  emitter.rewind(&0, mark);
  assert!(emitter.errors.is_empty());
  assert_eq!(emitter.labels, ["outer"]);
  emitter.exit_label();

  emitter_forgets::<Good, Wrong, _, _, _>(TEXT, few, StoppingWithLabels::default, |emitter| {
    emitter.errors.clone()
  });
}

/// Keeps lines, and forgets one too few of them.
#[derive(Default)]
struct Forgetful(Vec<SimpleSpan>);

impl Emitter<'_, Good, Wrong> for Forgetful {
  type Mark = usize;

  fn mark(&mut self) -> usize {
    self.0.len()
  }

  fn rewind(&mut self, _: &usize, mark: usize) {
    self.0.truncate(mark + 1);
  }

  fn error(&mut self, span: SimpleSpan, _: Wrong) -> Answer<Wrong> {
    self.0.push(span);
    Ok(())
  }

  fn lexer_error(&mut self, span: SimpleSpan, _: Bad) -> Answer<Wrong> {
    self.0.push(span);
    Ok(())
  }
}

#[test]
fn an_emitter_that_keeps_too_much_is_noticed() {
  let told = told(|| {
    emitter_forgets::<Good, Wrong, _, _, _>(TEXT, few, Forgetful::default, |told| told.0.clone());
  });
  assert!(
    told.contains("what was taken back is still there"),
    "{told}"
  );
}

/// The methods of the trait `name` in `source`, spelled as the variants of [`Heard`] are.
fn methods(source: &str, name: &str) -> Vec<String> {
  let begins = format!("pub trait {name}<");
  let body = source.split_once(&begins).expect("the trait").1;
  let body = body.split_once("\n}\n").expect("its end").0;
  let names = body
    .lines()
    .filter_map(|line| line.trim_start().strip_prefix("fn "))
    .map(|line| line.split(['(', '<']).next().expect("a name"));
  let spelled = names.map(|name| {
    name.split('_').flat_map(|word| {
      let mut letters = word.chars();
      let first = letters.next().into_iter().flat_map(char::to_uppercase);
      first.chain(letters).collect::<Vec<_>>()
    })
  });
  spelled.map(Iterator::collect).collect()
}

/// The list of the kit has every method that the traits have, so one that is added is asked for.
#[test]
fn the_kit_knows_every_method_of_an_emitter() {
  let known = [
    Heard::Mark,
    Heard::Rewind,
    Heard::Error,
    Heard::LexerError,
    Heard::Problem,
    Heard::Warning,
    Heard::Skipped,
    Heard::EnterLabel,
    Heard::ExitLabel,
    Heard::Bind,
    Heard::Token,
  ];
  let of_trees = [
    Heard::CstStart,
    Heard::CstFinish,
    Heard::CstDemote,
    Heard::CstMark,
    Heard::CstStartAt,
  ];
  // A new one goes into the lists above, and into `wrapper_forwards` or `tree_wrapper_forwards`.
  for heard in known.into_iter().chain(of_trees) {
    match heard {
      Heard::Mark
      | Heard::Rewind
      | Heard::Error
      | Heard::LexerError
      | Heard::Problem
      | Heard::Warning
      | Heard::Skipped
      | Heard::EnterLabel
      | Heard::ExitLabel
      | Heard::Bind
      | Heard::Token
      | Heard::CstStart
      | Heard::CstFinish
      | Heard::CstDemote
      | Heard::CstMark
      | Heard::CstStartAt => {}
    }
  }
  assert_eq!(
    methods(include_str!("../emitter/mod.rs"), "Emitter"),
    known.map(|heard| format!("{heard:?}"))
  );
  assert_eq!(
    methods(include_str!("../emitter/cst.rs"), "CstEmitter"),
    of_trees.map(|heard| format!("{heard:?}"))
  );
}

/// An emitter behind a `&mut` is one, too.
#[test]
fn an_emitter_that_is_lent_hears_everything() {
  let lend = |inner| Box::leak(Box::new(inner));
  wrapper_forwards::<Good, Wrong, _, _>(TEXT, few, lend, |lent| lent);
  tree_wrapper_forwards::<Good, Wrong, _>(lend, |lent| lent);
}

#[cfg(feature = "rowan_0_17")]
#[test]
fn a_sink_passes_everything_on() {
  use crate::cst::{CstProfile, KindValidator, Sink};

  let profile = CstProfile::new(|_, _| 1, KindValidator::new(|kind| kind < 4), 2, 3);
  wrapper_forwards::<Good, Wrong, _, _>(
    TEXT,
    few,
    |inner| Sink::new(inner, profile),
    Sink::inner_ref,
  );
}

/// Passes on what it has to, and forgets the methods that have a body.
struct Lazy(Recorder);

impl<'inp, L: Lexer<'inp>, E: From<LexErrorOf<'inp, L>>> Emitter<'inp, L, E> for Lazy {
  type Mark = ();

  fn mark(&mut self) {
    Emitter::<L, E>::mark(&mut self.0);
  }

  fn rewind(&mut self, to: &L::Offset, (): ()) {
    Emitter::<L, E>::rewind(&mut self.0, to, ());
  }

  fn error(&mut self, span: L::Span, error: E) -> Answer<E> {
    Emitter::<L, E>::error(&mut self.0, span, error)
  }

  fn lexer_error(&mut self, span: L::Span, error: LexErrorOf<'inp, L>) -> Answer<E> {
    Emitter::<L, E>::lexer_error(&mut self.0, span, error)
  }

  fn bind(&mut self, src: &'inp L::Source) {
    Emitter::<L, E>::bind(&mut self.0, src);
  }

  fn token(&mut self, _: KindOf<'inp, L>, _: &L::Offset, _: &L::Offset) {}
}

#[test]
fn a_wrapper_that_swallows_something_is_told_what() {
  let told = told(|| wrapper_forwards::<Good, Wrong, _, _>(TEXT, few, Lazy, |lazy| &lazy.0));
  assert!(told.contains("the wrapper was told Token"), "{told}");
}

/// Passes everything on, and answers in its own way where a region was passed over, or there was no
/// memory.
struct Wilful<const SKIPS: bool>(Recorder);

impl<'inp, L: Lexer<'inp>, E: From<LexErrorOf<'inp, L>>, const SKIPS: bool> Emitter<'inp, L, E>
  for Wilful<SKIPS>
{
  type Mark = ();

  fn mark(&mut self) {
    Emitter::<L, E>::mark(&mut self.0);
  }

  fn rewind(&mut self, to: &L::Offset, (): ()) {
    Emitter::<L, E>::rewind(&mut self.0, to, ());
  }

  fn error(&mut self, span: L::Span, error: E) -> Answer<E> {
    match Emitter::<L, E>::error(&mut self.0, span, error) {
      Err(Ending::Memory) if !SKIPS => Err(Ending::Stopped(0)),
      out => out,
    }
  }

  fn lexer_error(&mut self, span: L::Span, error: LexErrorOf<'inp, L>) -> Answer<E> {
    Emitter::<L, E>::lexer_error(&mut self.0, span, error)
  }

  fn problem<P: Problem<'inp, L>>(&mut self, span: L::Span, problem: P) -> Answer<E>
  where
    E: From<P>,
  {
    Emitter::<L, E>::problem(&mut self.0, span, problem)
  }

  fn warning(&mut self, span: L::Span, warning: E) -> Answer<E> {
    Emitter::<L, E>::warning(&mut self.0, span, warning)
  }

  fn skipped(&mut self, span: L::Span, tokens: usize) -> Answer<E> {
    let out = Emitter::<L, E>::skipped(&mut self.0, span, tokens);
    if SKIPS { Err(Ending::Memory) } else { out }
  }

  fn enter_label(&mut self, label: &'static str) {
    Emitter::<L, E>::enter_label(&mut self.0, label);
  }

  fn exit_label(&mut self) {
    Emitter::<L, E>::exit_label(&mut self.0);
  }

  fn bind(&mut self, src: &'inp L::Source) {
    Emitter::<L, E>::bind(&mut self.0, src);
  }

  fn token(&mut self, kind: KindOf<'inp, L>, start: &L::Offset, end: &L::Offset) {
    Emitter::<L, E>::token(&mut self.0, kind, start, end);
  }
}

#[test]
fn a_wrapper_that_answers_in_its_own_way_is_told_where() {
  let skips = told(|| {
    wrapper_forwards::<Good, Wrong, _, _>(TEXT, few, Wilful::<true>, |wilful| &wilful.0);
  });
  assert!(skips.contains("answers Skipped"), "{skips}");
  let memory = told(|| {
    wrapper_forwards::<Good, Wrong, _, _>(TEXT, few, Wilful::<false>, |wilful| &wilful.0);
  });
  assert!(memory.contains("answers Error with Memory"), "{memory}");
}

impl<'inp, L: Lexer<'inp>, E: From<LexErrorOf<'inp, L>>> CstEmitter<'inp, L, E> for Lazy {
  fn cst_demote(&mut self, mark: EventMark, kind: u16) {
    CstEmitter::<L, E>::cst_demote(&mut self.0, mark, kind);
  }
}

#[test]
fn a_wrapper_that_swallows_a_node_is_told_so() {
  let told = told(|| tree_wrapper_forwards::<Good, Wrong, _>(Lazy, |lazy| &lazy.0));
  assert!(told.contains("the wrapper was told CstMark"), "{told}");
}

/// Counts what it hears, forgets none of it, and answers each time that the parse ends.
#[derive(Default)]
struct Ends<const HOW: u8>(usize);

impl<const HOW: u8> Ends<HOW> {
  fn heard(&mut self) -> Answer<Wrong> {
    self.0 += 1;
    Err(match HOW {
      0 => Ending::Stopped(1),
      1 => Ending::Error(few().into()),
      _ => Ending::Memory,
    })
  }
}

impl<const HOW: u8> Emitter<'_, Good, Wrong> for Ends<HOW> {
  type Mark = ();

  fn mark(&mut self) {}

  fn rewind(&mut self, _: &usize, (): ()) {}

  fn error(&mut self, _: SimpleSpan, _: Wrong) -> Answer<Wrong> {
    self.heard()
  }

  fn lexer_error(&mut self, _: SimpleSpan, _: Bad) -> Answer<Wrong> {
    self.heard()
  }
}

/// A parser goes back from an answer that ends the parse, and the emitter has to forget it, too.
#[test]
fn an_emitter_that_ends_the_parse_and_forgets_nothing_is_noticed() {
  let cases = [
    told(|| emitter_forgets::<Good, Wrong, _, _, _>(TEXT, few, Ends::<0>::default, |it| it.0)),
    told(|| emitter_forgets::<Good, Wrong, _, _, _>(TEXT, few, Ends::<1>::default, |it| it.0)),
    told(|| emitter_forgets::<Good, Wrong, _, _, _>(TEXT, few, Ends::<2>::default, |it| it.0)),
  ];
  for told in cases {
    assert!(told.contains("is still there"), "{told}");
  }
}

// ── memories ──

#[test]
fn the_memories_of_the_crate_are_queues() {
  memory_keeps_order(<()>::default);
  memory_keeps_order(Ring::<_, 1>::default);
  memory_keeps_order(Ring::<_, 4>::default);
  memory_keeps_order(Heap::<_, 3>::default);
  memory_keeps_order(Heap::<_>::default);
}

/// A memory may refuse an item and take the next.
#[test]
fn a_memory_that_refuses_once_is_a_queue() {
  struct Shy<T>(Ring<T, 4>, bool);
  impl<T> Memory<T> for Shy<T> {
    fn push(&mut self, make: impl FnOnce() -> T) -> bool {
      core::mem::replace(&mut self.1, true) && self.0.push(make)
    }

    fn pop_front(&mut self) -> Option<T> {
      self.0.pop_front()
    }

    fn truncate(&mut self, len: usize) {
      self.0.truncate(len);
    }

    fn len(&self) -> usize {
      self.0.len()
    }

    fn get_mut(&mut self, i: usize) -> Option<&mut T> {
      self.0.get_mut(i)
    }
  }
  memory_keeps_order(|| Shy(Ring::default(), false));
}

/// A memory over a list that does one thing wrong.
struct List<T, const WRONG: u8>(Vec<T>);

impl<T, const WRONG: u8> Default for List<T, WRONG> {
  fn default() -> Self {
    Self(Vec::new())
  }
}

impl<T, const WRONG: u8> Memory<T> for List<T, WRONG> {
  fn push(&mut self, make: impl FnOnce() -> T) -> bool {
    if self.0.len() == 4 {
      if WRONG == 1 {
        drop(make());
      }
      return false;
    }
    self.0.push(make());
    true
  }

  fn pop_front(&mut self) -> Option<T> {
    match WRONG {
      2 => self.0.pop(),
      _ if self.0.is_empty() => None,
      _ => Some(self.0.remove(0)),
    }
  }

  fn truncate(&mut self, len: usize) {
    if WRONG == 3 {
      let gone = self.0.len().saturating_sub(len);
      self.0.drain(..gone);
    } else {
      self.0.truncate(len);
    }
  }

  fn len(&self) -> usize {
    self.0.len()
  }

  fn get_mut(&mut self, i: usize) -> Option<&mut T> {
    self.0.get_mut(if WRONG == 4 { i.min(3) } else { i })
  }
}

#[test]
fn a_memory_that_is_no_queue_is_noticed() {
  memory_keeps_order(List::<_, 0>::default);
  let cases = [
    told(|| memory_keeps_order(List::<_, 1>::default)),
    told(|| memory_keeps_order(List::<_, 2>::default)),
    told(|| memory_keeps_order(List::<_, 3>::default)),
    told(|| memory_keeps_order(List::<_, 4>::default)),
  ];
  let says = [
    "made the item",
    "the oldest item is",
    "memory kit",
    "the item at ",
  ];
  for (told, says) in cases.iter().zip(says) {
    assert!(told.contains(says), "{told}");
  }
}

/// A ring over `N` places. `WRONG`: 1 finds the wrong item behind its last place, 2 finds the first item
/// for every one from the seventh on, 3 makes an item that it has no place for, 4 and 5 add the number
/// that they are given to the first place and let the sum wrap, in `truncate` and in `get_mut`.
struct Round<T, const N: usize, const WRONG: u8> {
  places: Vec<Option<T>>,
  first: usize,
  len: usize,
}

impl<T, const N: usize, const WRONG: u8> Default for Round<T, N, WRONG> {
  fn default() -> Self {
    Self {
      places: (0..N).map(|_| None).collect(),
      first: 0,
      len: 0,
    }
  }
}

impl<T, const N: usize, const WRONG: u8> Memory<T> for Round<T, N, WRONG> {
  fn push(&mut self, make: impl FnOnce() -> T) -> bool {
    if self.len == N {
      if WRONG == 3 {
        drop(make());
      }
      return false;
    }
    self.places[(self.first + self.len) % N] = Some(make());
    self.len += 1;
    true
  }

  fn pop_front(&mut self) -> Option<T> {
    let item = self.places[self.first].take()?;
    self.first = (self.first + 1) % N;
    self.len -= 1;
    Some(item)
  }

  fn truncate(&mut self, len: usize) {
    let len = match WRONG {
      4 => self.first.wrapping_add(len).saturating_sub(self.first),
      _ => len,
    };
    while self.len > len {
      self.len -= 1;
      self.places[(self.first + self.len) % N] = None;
    }
  }

  fn len(&self) -> usize {
    self.len
  }

  fn get_mut(&mut self, i: usize) -> Option<&mut T> {
    let at = match WRONG {
      5 => self.first.wrapping_add(i),
      _ => self.first.saturating_add(i),
    };
    if at >= self.first + self.len {
      return None;
    }
    let place = match WRONG {
      1 if at >= N => (at + 1) % N,
      2 if i > 5 => self.first,
      _ => at % N,
    };
    self.places[place].as_mut()
  }
}

/// What is wrong only where a memory of some size is full, or begins again at its first place.
#[test]
fn a_larger_memory_that_is_no_queue_is_noticed() {
  memory_keeps_order(Round::<_, 64, 0>::default);
  memory_keeps_order(Round::<_, 4096, 0>::default);
  let cases = [
    (|| memory_keeps_order(Round::<_, 64, 1>::default)) as fn(),
    || memory_keeps_order(Round::<_, 4096, 1>::default),
    || memory_keeps_order(Round::<_, 64, 2>::default),
    || memory_keeps_order(Round::<_, 64, 3>::default),
  ];
  let says = [
    "the item at ",
    "the item at ",
    "the item at 6",
    "made the item",
  ];
  for (case, says) in cases.into_iter().zip(says) {
    let told = told(case);
    assert!(told.contains(says), "{told}");
  }
}

/// A memory that wraps gives no overflow panic to notice it by.
#[test]
fn a_memory_that_wraps_is_noticed() {
  let cut = told(|| memory_keeps_order(Round::<_, 64, 4>::default));
  assert!(
    cut.contains("`truncate(usize::MAX)` is to change nothing"),
    "{cut}"
  );
  let found = told(|| memory_keeps_order(Round::<_, 64, 5>::default));
  let says = format!("the item at {} is None", usize::MAX);
  assert!(found.contains(&says), "{found}");
}
