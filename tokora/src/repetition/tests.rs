//! Each rule alone, with each other, and against a model that reads the text instead of running a
//! loop. What today's drivers do is in `tests/parsers/`.

use std::{
  format,
  string::{String, ToString},
  vec,
  vec::Vec,
};

use super::{
  list::{list, separated1},
  *,
};
use crate::{
  ScanLookahead, SimpleSpan, Token,
  alloc::{DefaultAlloc, NewIn},
  combinator::{just, until, while_head},
  context::{FatalContext, ParserContext},
  emitter::{Answer, Emitter, Ending, Fatal, Verbose},
  error::{
    FullContainer, MissingSyntax, SeparatorPosition, TooFew, TooMany, UnexpectedEot,
    UnexpectedToken,
  },
  input::Ahead,
  lexer::{Aside, Scan},
  parse::Action,
  problem::{Edge, MissingSeparator, Position, UnexpectedSeparator},
  punct::{CloseParen, Comma, OpenParen},
  utils::Expected,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum K {
  Word,
  /// An element that is broken: its parser takes it and fails.
  Bad,
  /// An element that is broken where it stands: its parser takes nothing and fails.
  Stands,
  /// An element that tells something itself.
  Loud,
  Comma,
  Open,
  Close,
  Other,
}

impl K {
  fn of(byte: u8) -> Self {
    match byte {
      b'w' => Self::Word,
      b'b' => Self::Bad,
      b's' => Self::Stands,
      b'l' => Self::Loud,
      b',' => Self::Comma,
      b'(' => Self::Open,
      b')' => Self::Close,
      _ => Self::Other,
    }
  }
}

impl fmt::Display for K {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "{self:?}")
  }
}

impl From<Comma> for K {
  fn from(_: Comma) -> Self {
    Self::Comma
  }
}

impl From<OpenParen> for K {
  fn from(_: OpenParen) -> Self {
    Self::Open
  }
}

impl From<CloseParen> for K {
  fn from(_: CloseParen) -> Self {
    Self::Close
  }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Tok<'a>(K, &'a str);

impl<'a> Token<'a> for Tok<'a> {
  type Kind = K;
  type Error = ();

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

  fn kind(&self) -> K {
    self.0
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

/// A token is one byte, blanks are skipped, and `!` is refused. In state `true` each token is an
/// [`K::Other`].
struct Lex;

impl<'inp> Lexer<'inp> for Lex {
  type Offset = usize;
  type Source = str;
  type Token = Tok<'inp>;
  type State = bool;
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    src: &'inp str,
    mut at: usize,
    others: &mut bool,
    out: &mut Aside<Tok<'inp>, ()>,
    (): &mut (),
  ) -> Scan<K> {
    while src.as_bytes().get(at) == Some(&b' ') {
      at += 1;
    }
    match src.as_bytes().get(at) {
      None => Scan::End { at },
      Some(b'!') => out.error((), at, at + 1),
      Some(b'<') => out.halt((), at, at + 1),
      Some(byte) => Scan::Token {
        kind: if *others { K::Other } else { K::of(*byte) },
        start: at,
        end: at + 1,
      },
    }
  }

  fn token(kind: K, text: &'inp str) -> Tok<'inp> {
    Tok(kind, text)
  }
}

type At = (usize, usize);

/// What was told, with all that it says.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Told {
  Lexer,
  /// An element's own.
  Broken(At),
  Loud(At),
  Unexpected(K, Option<K>, At),
  End(usize),
  Unclosed(String, At),
  TooFew(usize, usize, At),
  TooMany(usize, usize, At),
  Full(usize, usize, At),
  NoElement(usize),
  NoSeparator(SeparatorPosition, String, usize),
  Separator(SeparatorPosition, String, Option<K>, At),
}

fn at(span: &SimpleSpan) -> At {
  (span.start(), span.end())
}

fn one(expected: Option<&Expected<'_, K>>) -> K {
  match expected {
    Some(Expected::One(kind)) => *kind,
    other => panic!("one kind is wanted: {other:?}"),
  }
}

impl From<()> for Told {
  fn from((): ()) -> Self {
    Self::Lexer
  }
}

impl<'a> From<UnexpectedToken<'_, Tok<'a>, K>> for Told {
  fn from(e: UnexpectedToken<'_, Tok<'a>, K>) -> Self {
    Self::Unexpected(
      one(e.expected()),
      e.found().map(|token| token.0),
      at(e.span_ref()),
    )
  }
}

impl From<UnexpectedEot<usize, (), K>> for Told {
  fn from(e: UnexpectedEot<usize, (), K>) -> Self {
    Self::End(e.offset())
  }
}

impl<D> From<Unclosed<D, SimpleSpan>> for Told {
  fn from(e: Unclosed<D, SimpleSpan>) -> Self {
    Self::Unclosed(e.name_ref().to_string(), at(e.span_ref()))
  }
}

impl From<TooFew<SimpleSpan>> for Told {
  fn from(e: TooFew<SimpleSpan>) -> Self {
    Self::TooFew(e.nums(), e.limit(), at(e.span_ref()))
  }
}

impl From<TooMany<SimpleSpan>> for Told {
  fn from(e: TooMany<SimpleSpan>) -> Self {
    Self::TooMany(e.nums(), e.limit(), at(e.span_ref()))
  }
}

impl From<FullContainer<SimpleSpan>> for Told {
  fn from(e: FullContainer<SimpleSpan>) -> Self {
    Self::Full(e.nums(), e.capacity(), at(e.span()))
  }
}

impl From<MissingSyntax<usize>> for Told {
  fn from(e: MissingSyntax<usize>) -> Self {
    Self::NoElement(e.offset())
  }
}

impl<P: Position> From<MissingSeparator<'_, K, usize, P>> for Told {
  fn from(e: MissingSeparator<'_, K, usize, P>) -> Self {
    Self::NoSeparator(e.position(), e.name().as_str().into(), *e.offset())
  }
}

impl<'a, E: Edge> From<UnexpectedSeparator<'_, Tok<'a>, K, SimpleSpan, E>> for Told {
  fn from(e: UnexpectedSeparator<'_, Tok<'a>, K, SimpleSpan, E>) -> Self {
    let found = e.token().found().map(|token| token.0);
    Self::Separator(
      e.position(),
      e.name().as_str().into(),
      found,
      at(e.token().span_ref()),
    )
  }
}

type Strict<'a> = FatalContext<'a, Lex, Told>;
type Lenient<'a> = ParserContext<'a, Lex, Told, Verbose<Told>>;

fn told<'a>(inp: &Input<'a, Lenient<'a>>) -> Vec<Told> {
  inp
    .emitter()
    .diagnostics()
    .filter_map(|d| d.payload().cloned())
    .collect()
}

/// A word gives the place where it starts, and may tell something. A broken one fails.
fn word<'a, C>(inp: &mut Input<'a, C>) -> PResult<'a, usize, C>
where
  C: Context<'a, Lexer = Lex, Error = Told, Lang = ()>,
{
  let start = inp.here()?;
  match inp.peek()? {
    Some(K::Word) => Ok(inp.take().start()),
    Some(K::Loud) => {
      let span = inp.take();
      inp.emit(span, Told::Loud(at(&span)))?;
      Ok(span.start())
    }
    Some(K::Bad) => Err(Failure::Error(Told::Broken(at(&inp.take())))),
    _ => Err(Failure::Error(Told::Broken((start, start)))),
  }
}

/// The same, and it declines another token.
fn maybe<'a, C>(inp: &mut Input<'a, C>) -> PResult<'a, ParseAttempt<usize>, C>
where
  C: Context<'a, Lexer = Lex, Error = Told, Lang = ()>,
{
  match inp.peek()? {
    Some(K::Word | K::Loud | K::Bad | K::Stands) => word(inp).map(ParseAttempt::Accept),
    _ => Ok(ParseAttempt::Decline),
  }
}

// ── the model ──────────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
  Refused,
  Allowed,
  Required,
}

/// The rules of a repetition as values.
#[derive(Debug, Clone, Copy)]
struct Rules {
  /// With separators, and with these ends.
  separated: Option<(End, End)>,
  min: usize,
  max: usize,
  within: bool,
  /// A look says whether an element comes.
  looks: bool,
}

/// What a repetition makes of a text: what it tells, and either its elements, the end of the last
/// token that it takes and its own place, or the error that ends it.
#[derive(Debug, PartialEq, Eq)]
struct Read {
  told: Vec<Told>,
  out: Result<(Vec<usize>, usize, At), Told>,
}

/// Reads tokens of which each is a byte with a blank behind it: token `i` stands at `2 * i`.
fn read(rules: Rules, text: &[K]) -> Read {
  use SeparatorPosition::{Element, Leading, Trailing};
  const COMMA: &str = "COMMA";
  let place = |i: usize| (2 * i, 2 * i + 1);
  let end_of_text = (2 * text.len()).saturating_sub(1);
  let mut told = vec![];
  let begin = match (rules.within, text.first()) {
    (true, None) => {
      let out = Err(Told::End(end_of_text));
      return Read { told, out };
    }
    (true, Some(K::Open)) => 1,
    (true, Some(other)) => {
      told.push(Told::Unexpected(K::Open, Some(*other), place(0)));
      0
    }
    _ => 0,
  };
  // The elements and separators are one run of tokens, and each has one before it. An element that is
  // broken where it stands is the last one, and its token is none of the run.
  let belongs = |kind: &&K| match kind {
    K::Word | K::Loud | K::Bad => true,
    K::Comma => rules.separated.is_some(),
    _ => false,
  };
  let run = text[begin..].iter().take_while(belongs).count();
  let stands = text.get(begin + run) == Some(&K::Stands);
  let whole = |end: usize| {
    if end == 0 {
      (0, 0)
    } else {
      (0, place(end - 1).1)
    }
  };
  let (mut elements, mut before, mut broken) = (vec![], None, 0);
  for (i, &kind) in text
    .iter()
    .enumerate()
    .skip(begin)
    .take(run + usize::from(stands))
  {
    let (start, mut end) = place(i);
    if kind == K::Stands {
      end = start;
    }
    let is_broken = matches!(kind, K::Bad | K::Stands);
    let found = Some(K::Comma);
    match (kind, before, rules.separated) {
      (K::Comma, None, Some((End::Refused, _))) => {
        told.push(Told::Separator(Leading, COMMA.into(), found, (start, end)));
      }
      (K::Comma, Some(K::Comma), _) => told.push(Told::NoElement(start)),
      (K::Comma, ..) => {}
      (_, None, Some((End::Required, _))) => {
        told.push(Told::NoSeparator(Leading, COMMA.into(), start));
      }
      (_, Some(K::Word), Some(_)) => {
        told.push(Told::NoSeparator(Element, COMMA.into(), start));
      }
      _ => {}
    }
    if is_broken && rules.looks {
      let out = Err(Told::Broken((start, end)));
      return Read { told, out };
    }
    match kind {
      // An element was there. It is told as broken, and leads to no other report.
      K::Bad | K::Stands => {
        told.push(Told::Broken((start, end)));
        broken += 1;
      }
      K::Word | K::Loud => {
        if kind == K::Loud {
          told.push(Told::Loud((start, end)));
        }
        if elements.len() == rules.max {
          told.push(Told::TooMany(rules.max + 1, rules.max, whole(i + 1)));
        }
        elements.push(start);
      }
      _ => {}
    }
    before = Some(if kind == K::Comma { kind } else { K::Word });
  }
  let behind = begin + run;
  let mut taken = behind;
  let commas = text[begin..behind].iter().filter(|kind| **kind == K::Comma);
  let last = (begin..behind)
    .rev()
    .find(|i| text[*i] == K::Comma)
    .map(place);
  match (before, rules.separated) {
    (Some(K::Word), Some((_, End::Required))) => {
      told.push(Told::NoSeparator(Trailing, COMMA.into(), whole(behind).1));
    }
    (Some(K::Comma), Some((leading, trailing))) => {
      if elements.is_empty() && broken == 0 && commas.count() == 1 {
        if leading != End::Refused {
          told.push(Told::NoElement(whole(behind).1));
        }
      } else if trailing == End::Refused {
        let last = last.expect("there is one");
        told.push(Told::Separator(
          Trailing,
          COMMA.into(),
          Some(K::Comma),
          last,
        ));
      }
    }
    _ => {}
  }
  if rules.within {
    match (text.get(behind), begin) {
      (Some(K::Close), _) => taken += 1,
      // It was told already, where the opening mark is wanted.
      (Some(_), 0) if run == 0 => {}
      (Some(other), _) => {
        told.push(Told::Unexpected(K::Close, Some(*other), place(behind)));
      }
      (None, 0) => {}
      (None, _) => told.push(Told::Unclosed("()".into(), place(0))),
    }
  }
  if elements.len() + broken < rules.min {
    let n = elements.len() + broken;
    told.push(Told::TooFew(n, rules.min, whole(taken)));
  }
  let out = Ok((elements, whole(taken).1, whole(taken)));
  Read { told, out }
}

/// How long the texts are, and which of them are read. Miri takes seconds for each text under all rules.
const LONGEST: usize = if cfg!(miri) { 3 } else { 4 };
const EACH: usize = if cfg!(miri) { 83 } else { 1 };

/// Each text of up to [`LONGEST`] tokens, and each with an element that is broken where it stands, or that
/// tells something, in the place of a broken one that is taken.
fn texts() -> Vec<Vec<K>> {
  let kinds = [K::Word, K::Comma, K::Close, K::Other, K::Bad];
  let mut all = vec![vec![]];
  let mut from = 0;
  for _ in 0..LONGEST {
    let to = all.len();
    for i in from..to {
      for kind in kinds {
        let mut text = all[i].clone();
        text.push(kind);
        all.push(text);
      }
    }
    from = to;
  }
  for i in 0..all.len() {
    let Some(place) = all[i].iter().position(|kind| *kind == K::Bad) else {
      continue;
    };
    for other in [K::Stands, K::Loud] {
      let mut text = all[i].clone();
      text[place] = other;
      all.push(text);
    }
  }
  let opened: Vec<_> = all
    .iter()
    .map(|text| {
      core::iter::once(K::Open)
        .chain(text.iter().copied())
        .collect()
    })
    .collect();
  all.extend(opened);
  all
}

fn written(text: &[K]) -> String {
  let bytes = text.iter().map(|kind| match kind {
    K::Word => "w",
    K::Bad => "b",
    K::Stands => "s",
    K::Loud => "l",
    K::Comma => ",",
    K::Open => "(",
    K::Close => ")",
    K::Other => "x",
  });
  bytes.collect::<Vec<_>>().join(" ")
}

/// Runs both sides over each text, with an emitter that goes on and with one that does not.
fn check<R, Q>(rules: Rules, texts: &[(Vec<K>, String)], lenient: R, strict: Q)
where
  R: for<'a> Fn(&mut Input<'a, Lenient<'a>>) -> PResult<'a, Vec<usize>, Lenient<'a>>,
  Q: for<'a> Fn(&mut Input<'a, Strict<'a>>) -> PResult<'a, Vec<usize>, Strict<'a>>,
{
  for (text, src) in texts {
    let src = src.as_str();
    let model = read(rules, text);
    let mut inp = Input::<Lenient<'_>>::new(src, Verbose::new());
    let out = lenient(&mut inp).map(|elements| {
      let end = inp.offset();
      (elements, end, at(&inp.since(0)))
    });
    let mine = Read {
      told: told(&inp),
      out: out.map_err(|failure| failure.error().expect("no stop")),
    };
    assert_eq!(mine, model, "{src:?} by {rules:?}");
    // The first thing that is told is the error of a parse that does not go on.
    let first = match model.told.into_iter().next() {
      Some(first) => Err(first),
      None => model.out.map(|(elements, ..)| elements),
    };
    let out = strict(&mut Input::new(src, Fatal));
    assert_eq!(
      out.map_err(|failure| failure.error().expect("no stop")),
      first,
      "{src:?} by {rules:?}, and the emitter ends the parse"
    );
  }
}

/// One rule after the other: the ends, how many, and what is around it.
macro_rules! rules {
  (@run $texts:ident, $rules:expr, [$($made:tt)*]) => {
    check(
      $rules,
      &$texts,
      |inp| $($made)*.collect().parse_input(inp),
      |inp| $($made)*.collect().parse_input(inp),
    );
  };
  (@around $texts:ident, $rules:expr, [$($made:tt)*]) => {
    rules!(@run $texts, $rules, [$($made)*]);
    rules!(@run $texts, Rules { within: true, ..$rules }, [$($made)*.delimited_by_parens()]);
  };
  (@count $texts:ident, $rules:expr, [$($made:tt)*]) => {
    rules!(@around $texts, $rules, [$($made)*]);
    rules!(@around $texts, Rules { min: 2, ..$rules }, [$($made)*.at_least(2)]);
    rules!(@around $texts, Rules { max: 1, ..$rules }, [$($made)*.at_most(1)]);
    rules!(@around $texts, Rules { min: 1, max: 2, ..$rules }, [$($made)*.bounded(1, 2)]);
  };
  (@trailing $texts:ident, $rules:expr, $leading:expr, [$($made:tt)*]) => {
    rules!(@count $texts, Rules { separated: Some(($leading, End::Refused)), ..$rules }, [$($made)*]);
    rules!(@count $texts, Rules { separated: Some(($leading, End::Allowed)), ..$rules }, [$($made)*.allow_trailing()]);
    rules!(@count $texts, Rules { separated: Some(($leading, End::Required)), ..$rules }, [$($made)*.require_trailing()]);
  };
  (@leading $texts:ident, $rules:expr, [$($made:tt)*]) => {
    rules!(@trailing $texts, $rules, End::Refused, [$($made)*]);
    rules!(@trailing $texts, $rules, End::Allowed, [$($made)*.allow_leading()]);
    rules!(@trailing $texts, $rules, End::Required, [$($made)*.require_leading()]);
  };
}

const PLAIN: Rules = Rules {
  separated: None,
  min: 0,
  max: usize::MAX,
  within: false,
  looks: false,
};

fn prepared() -> Vec<(Vec<K>, String)> {
  texts()
    .into_iter()
    .step_by(EACH)
    .map(|text| {
      let src = written(&text);
      (text, src)
    })
    .collect()
}

fn is_element(token: &Tok<'_>) -> bool {
  matches!(token.0, K::Word | K::Loud | K::Bad | K::Stands)
}

#[test]
fn each_rule_with_each_other_without_a_separator() {
  let texts = prepared();
  rules!(@count texts, PLAIN, [maybe.repeated()]);
  let looks = Rules {
    looks: true,
    ..PLAIN
  };
  rules!(@count texts, looks, [word.repeated_while(while_head(is_element))]);
}

#[test]
fn each_rule_with_each_other_with_a_separator() {
  let texts = prepared();
  rules!(@leading texts, PLAIN, [maybe.separated::<Comma>()]);
}

#[test]
fn each_rule_with_each_other_with_a_separator_and_a_look() {
  let texts = prepared();
  let looks = Rules {
    looks: true,
    ..PLAIN
  };
  rules!(@leading texts, looks, [word.separated_by_comma_while(while_head(is_element))]);
}

/// A text that the lexer refuses in an element is told behind the separator that is missing in front of
/// that element. So a parse that does not go on ends with the separator.
#[test]
fn a_missing_separator_is_told_before_what_the_element_meets() {
  /// A word, and another one if it comes.
  fn words<'a, C>(inp: &mut Input<'a, C>) -> PResult<'a, ParseAttempt<usize>, C>
  where
    C: Context<'a, Lexer = Lex, Error = Told, Lang = ()>,
  {
    let Some(first) = inp.eat(K::Word)? else {
      return Ok(ParseAttempt::Decline);
    };
    inp.eat(K::Word)?;
    Ok(ParseAttempt::Accept(first.start()))
  }
  let src = "w w w ! w";
  let missing = Told::NoSeparator(SeparatorPosition::Element, "COMMA".into(), 4);
  let mut inp = Input::<Lenient<'_>>::new(src, Verbose::new());
  let out = words.separated_by_comma().collect().parse_input(&mut inp);
  assert_eq!(out, Ok(vec![0, 4]));
  assert_eq!(told(&inp), [missing.clone(), Told::Lexer]);
  let mut inp = Input::<Strict<'_>>::new(src, Fatal);
  let mut list = words.separated_by_comma().collect::<Vec<_>>();
  assert_eq!(list.parse_input(&mut inp), Err(Failure::Error(missing)));
}

/// A parser that takes a token and declines loses it. No list can mend that, and none hides it: a debug
/// build says where, in a list and in a fold.
#[cfg(all(debug_assertions, feature = "std"))]
#[test]
fn who_declines_behind_a_token_is_told() {
  fn loses<'a>(inp: &mut Input<'a, Strict<'a>>) -> PResult<'a, ParseAttempt<usize>, Strict<'a>> {
    let word = inp.eat(K::Word)?;
    let another = inp.eat(K::Word)?;
    Ok(word.zip(another).map(|(word, _)| word.start()).into())
  }
  type Loop = for<'inp> fn(&mut Input<'inp, Strict<'inp>>) -> PResult<'inp, usize, Strict<'inp>>;
  let loops: [Loop; 4] = [
    |inp| {
      let list = loses.repeated().collect::<Vec<_>>();
      list.map(|list| list.len()).parse_input(inp)
    },
    |inp| {
      let list = loses.separated_by_comma().collect::<Vec<_>>();
      list.map(|list| list.len()).parse_input(inp)
    },
    |inp| loses.fold(|| 0, |n, _| n + 1).parse_input(inp),
    |inp| {
      loses
        .try_fold_with(|| 0, |n, _, _| Ok(n + 1))
        .parse_input(inp)
    },
  ];
  for (i, each) in loops.into_iter().enumerate() {
    // Two words are one, and the last one is lost.
    let text = if i == 1 { "w w , w" } else { "w w w" };
    let went = std::panic::catch_unwind(|| each(&mut Input::new(text, Fatal)));
    let why = went.expect_err("one is lost");
    let why = why.downcast::<String>().expect("a formatted message");
    assert!(why.contains("declines at"), "{why}");
    assert!(why.contains("loses"), "it names the parser: {why}");
  }
}

/// The emitter stops the parse at a separator that is missing. It is asked in a branch, and once more when
/// the element is known to be there; what it says then changes nothing.
#[test]
fn a_stop_at_a_missing_separator_stands() {
  /// Stops at the first thing that it is ever told, and takes all others.
  #[derive(Default)]
  struct First {
    has_stopped: bool,
    told: Vec<Told>,
  }
  impl Emitter<'_, Lex, Told> for First {
    type Mark = usize;
    fn mark(&mut self) -> usize {
      self.told.len()
    }
    fn rewind(&mut self, _: &usize, mark: usize) {
      self.told.truncate(mark);
    }
    fn error(&mut self, _: SimpleSpan, error: Told) -> Answer<Told> {
      self.told.push(error);
      if core::mem::replace(&mut self.has_stopped, true) {
        return Ok(());
      }
      Err(Ending::Stopped(3))
    }
    fn lexer_error(&mut self, span: SimpleSpan, (): ()) -> Answer<Told> {
      Emitter::<Lex, Told>::error(self, span, Told::Lexer)
    }
  }
  type Cx<'a> = ParserContext<'a, Lex, Told, First>;
  let list = |src| {
    let mut inp = Input::<Cx<'_>>::new(src, First::default());
    let out = maybe
      .separated_by_comma()
      .collect::<Vec<_>>()
      .parse_input(&mut inp);
    (out, inp.peek().err(), inp.into_emitter().told)
  };
  let missing = Told::NoSeparator(SeparatorPosition::Element, "COMMA".into(), 2);
  let stop = Failure::Halt(crate::Halt::stopped(1, 3));
  assert_eq!(list("w w"), (Err(stop.clone()), Some(stop), vec![missing]));
  // No element, so nothing is missing.
  assert_eq!(list("w )"), (Ok(vec![0]), None, vec![]));
}

/// An emitter that has no memory for what an element tells stops the parse there, as one that has heard
/// enough does. So it keeps the separator that is missing in front of the element, and the next read gives
/// the stop.
#[test]
fn a_full_emitter_stops_at_the_element() {
  /// Has room for one.
  #[derive(Default)]
  struct Small(Option<Told>);
  impl Emitter<'_, Lex, Told> for Small {
    type Mark = bool;
    fn mark(&mut self) -> bool {
      self.0.is_some()
    }
    fn rewind(&mut self, _: &usize, is_full: bool) {
      if !is_full {
        self.0 = None;
      }
    }
    fn error(&mut self, _: SimpleSpan, error: Told) -> Answer<Told> {
      if self.0.is_some() {
        return Err(Ending::Memory);
      }
      self.0 = Some(error);
      Ok(())
    }
    fn lexer_error(&mut self, span: SimpleSpan, (): ()) -> Answer<Told> {
      Emitter::<Lex, Told>::error(self, span, Told::Lexer)
    }
  }
  let mut inp = Input::<ParserContext<'_, Lex, Told, Small>>::new("w l", Small::default());
  let list = maybe.separated_by_comma().collect::<Vec<_>>();
  let out = { list }.parse_input(&mut inp);
  let stop = Failure::Halt(crate::Halt::Memory { at: 3 });
  assert_eq!((out, inp.peek()), (Err(stop.clone()), Err(stop)));
  let missing = Told::NoSeparator(SeparatorPosition::Element, "COMMA".into(), 2);
  assert_eq!(inp.into_emitter().0, Some(missing));
}

/// Whether there is an element at all is not known before more of the source is there. So nobody is told
/// that a separator is missing in front of it.
#[test]
fn a_source_that_goes_on_hides_no_missing_separator() {
  /// A word, or a `b` that an `l` follows.
  fn sure<'a, C>(inp: &mut Input<'a, C>) -> PResult<'a, ParseAttempt<usize>, C>
  where
    C: Context<'a, Lexer = Lex, Error = Told, Lang = ()>,
  {
    match inp.kinds::<2>()? {
      [Some(K::Word), _] | [Some(K::Bad), Some(K::Loud)] => {
        Ok(ParseAttempt::Accept(inp.take().start()))
      }
      _ => Ok(ParseAttempt::Decline),
    }
  }
  fn list<'a, M>(src: &'a str, emitter: M) -> (Result<Vec<usize>, Failure<Told>>, M)
  where
    M: Emitter<'a, Lex, Told>,
  {
    let more = crate::Limits::DEFAULT.with_is_final(false);
    let mut inp = Input::<ParserContext<'a, Lex, Told, M>>::with(src, false, emitter, more);
    let list = sure.separated_by_comma().collect::<Vec<_>>();
    let out = { list }.parse_input(&mut inp);
    (out, inp.into_emitter())
  }
  let waits = Err(Failure::Halt(crate::Halt::incomplete(2)));
  assert_eq!(list("wb?", Fatal).0, waits);
  let (out, verbose) = list("wb?", Verbose::<Told>::new());
  assert_eq!((out, verbose.errors().count()), (waits.clone(), 0));
  let enough = Enough {
    told: vec![],
    most: 0,
    stops: true,
  };
  let (out, enough) = list("wb?", enough);
  assert_eq!((out, enough.told.len()), (waits, 0));

  // Nor before a limit of the lexer's is passed, also where the emitter makes an error of it.
  let limit = Failure::Halt(crate::Halt::Lexer { at: 2 });
  assert_eq!(list("wb<w", Fatal).0, Err(Failure::Error(Told::Lexer)));
  assert_eq!(list("wb<w", crate::Silent).0, Err(limit));

  // An element that stops the parse itself is one. Its stop goes before the error in front of it.
  let mut inp = Input::<Strict<'_>>::new("w b", Fatal);
  fn stops<'a>(inp: &mut Input<'a, Strict<'a>>) -> PResult<'a, ParseAttempt<usize>, Strict<'a>> {
    match inp.at(K::Bad)? {
      true => Err(inp.stop(3)),
      false => maybe(inp),
    }
  }
  let list = TryParseInput::separated_by_comma(stops).collect::<Vec<_>>();
  let out = { list }.parse_input(&mut inp);
  assert_eq!(out, Err(Failure::Halt(crate::Halt::stopped(1, 3))));
}

/// An element that fails at a limit of the lexer's ends the list with it, and the emitter has it from the
/// lexer alone: it is no error of the element's. The next read gives the stop, also where a separator is
/// missing in front of the element.
#[test]
fn a_limit_in_an_element_is_told_once() {
  /// Ends the parse at a limit. After any other error it goes on, or it stops.
  #[derive(Default)]
  struct Once {
    stops: bool,
    limits: usize,
    told: Vec<Told>,
  }
  impl Emitter<'_, Lex, Told> for Once {
    type Mark = (usize, usize);
    fn mark(&mut self) -> (usize, usize) {
      (self.limits, self.told.len())
    }
    fn rewind(&mut self, _: &usize, (limits, told): (usize, usize)) {
      self.limits = limits;
      self.told.truncate(told);
    }
    fn error(&mut self, _: SimpleSpan, error: Told) -> Answer<Told> {
      self.told.push(error);
      if self.stops {
        return Err(Ending::Stopped(7));
      }
      Ok(())
    }
    fn lexer_error(&mut self, _: SimpleSpan, (): ()) -> Answer<Told> {
      self.limits += 1;
      Err(Ending::Error(Told::Lexer))
    }
  }
  type Cx<'a> = ParserContext<'a, Lex, Told, Once>;
  fn two<'a>(inp: &mut Input<'a, Cx<'a>>) -> PResult<'a, ParseAttempt<usize>, Cx<'a>> {
    if !inp.at(K::Word)? {
      return Ok(ParseAttempt::Decline);
    }
    let at = inp.take().start();
    inp.next()?;
    Ok(ParseAttempt::Accept(at))
  }
  let limit = || (Err(Failure::Error(Told::Lexer)), 1, vec![]);
  let mut inp = Input::<Cx<'_>>::new("www<", Once::default());
  let out = two.repeated().collect::<Vec<_>>().parse_input(&mut inp);
  let heard = inp.into_emitter();
  assert_eq!((out, heard.limits, heard.told), limit());
  for (src, stops) in [("ww,w<", false), ("www<", false), ("www<", true)] {
    let emitter = Once {
      stops,
      ..Once::default()
    };
    let mut inp = Input::<Cx<'_>>::new(src, emitter);
    let list = two.separated_by_comma().collect::<Vec<_>>();
    let out = { list }.parse_input(&mut inp);
    let stop = Failure::Halt(crate::Halt::Lexer { at: src.len() - 1 });
    assert_eq!(inp.peek(), Err(stop), "{src} {stops}");
    let heard = inp.into_emitter();
    assert_eq!((out, heard.limits, heard.told), limit(), "{src} {stops}");
  }
}

/// Has heard enough when it was told so many things: it stops the parse, or ends it with the last of
/// them, which it does not keep then.
struct Enough {
  told: Vec<Told>,
  most: usize,
  stops: bool,
}

impl Emitter<'_, Lex, Told> for Enough {
  type Mark = usize;

  fn mark(&mut self) -> usize {
    self.told.len()
  }

  fn rewind(&mut self, _: &usize, mark: usize) {
    self.told.truncate(mark);
  }

  fn error(&mut self, _: SimpleSpan, error: Told) -> Answer<Told> {
    if self.told.len() + 1 == self.most && !self.stops {
      return Err(error.into());
    }
    self.told.push(error);
    if self.told.len() < self.most {
      Ok(())
    } else {
      Err(Ending::Stopped(7))
    }
  }

  fn lexer_error(&mut self, span: SimpleSpan, error: ()) -> Answer<Told> {
    Emitter::<Lex, Told>::error(self, span, error.into())
  }
}

/// Lists in lists, with separators missing at every level: each mistake is told once, in the order of
/// the text. A parse that does not go on ends with the first, and one whose emitter ends it does so where
/// that has heard enough. Each element is parsed once.
#[test]
fn lists_in_lists_tell_in_the_order_of_the_text() {
  struct Item<'r>(&'r core::cell::Cell<usize>);
  impl<'a, C> TryParseInput<'a, C> for Item<'_>
  where
    C: Context<'a, Lexer = Lex, Error = Told, Lang = ()>,
  {
    type Output = usize;

    /// A word, or a list of them in brackets. What closes that is no business of the list's.
    fn try_parse_input(&mut self, inp: &mut Input<'a, C>) -> PResult<'a, ParseAttempt<usize>, C> {
      if inp.at(K::Open)? {
        self.0.set(self.0.get() + 1);
        let open = inp.take();
        let mut list = TryParseInput::<C>::separated_by_comma(Item(self.0));
        list.collect_into(&mut ()).parse_input(inp)?;
        if inp.eat(K::Close)?.is_none() {
          return Err(Failure::Error(Told::Broken((open.start(), inp.offset()))));
        }
        return Ok(ParseAttempt::Accept(open.start()));
      }
      let word = maybe(inp);
      let is_one = !matches!(word, Ok(ParseAttempt::Decline));
      self.0.set(self.0.get() + usize::from(is_one));
      word
    }
  }
  fn whole<'a, C>(runs: &core::cell::Cell<usize>, inp: &mut Input<'a, C>) -> PResult<'a, (), C>
  where
    C: Context<'a, Lexer = Lex, Error = Told, Lang = ()>,
  {
    let list = TryParseInput::<C>::separated_by_comma(Item(runs));
    list.collect().parse_input(inp)
  }
  /// What a list tells that begins at token `i`, how many elements it has with those of the lists in it,
  /// and the token that it ends at.
  fn read(text: &[u8], mut i: usize, told: &mut Vec<Told>, items: &mut usize) -> usize {
    use SeparatorPosition::{Element, Leading, Trailing};
    const COMMA: &str = "COMMA";
    let place = |i: usize| (2 * i, 2 * i + 1);
    let separator = |position, i| Told::Separator(position, COMMA.into(), Some(K::Comma), place(i));
    let (begin, mut comma) = (i, None);
    loop {
      match text.get(i) {
        Some(b',') => {
          match comma {
            None if i == begin => told.push(separator(Leading, i)),
            None => {}
            Some(_) => told.push(Told::NoElement(place(i).0)),
          }
          comma = Some(i);
          i += 1;
          continue;
        }
        None | Some(b')') => break,
        Some(_) if i != begin && comma.is_none() => {
          told.push(Told::NoSeparator(Element, COMMA.into(), place(i).0));
        }
        Some(_) => {}
      }
      comma = None;
      let open = i;
      i += 1;
      *items += 1;
      match text[open] {
        b'l' => told.push(Told::Loud(place(open))),
        b'b' => told.push(Told::Broken(place(open))),
        b'(' => {
          i = read(text, i, told, items);
          if text.get(i) == Some(&b')') {
            i += 1;
          } else {
            told.push(Told::Broken((place(open).0, place(i - 1).1)));
          }
        }
        _ => {}
      }
    }
    if let Some(comma) = comma
      && comma != begin
    {
      told.push(separator(Trailing, comma));
    }
    i
  }
  let runs = core::cell::Cell::new(0);
  let check = |src: &str| {
    runs.set(0);
    let mut inp = Input::<Lenient<'_>>::new(src, Verbose::new());
    let out = whole(&runs, &mut inp);
    out.expect("the emitter goes on");
    let text: Vec<_> = src.bytes().filter(|byte| *byte != b' ').collect();
    let (mut wanted, mut items) = (vec![], 0);
    read(&text, 0, &mut wanted, &mut items);
    assert_eq!(runs.get(), items, "{src:?}: each is parsed once");
    assert_eq!(told(&inp), wanted, "{src:?}");
    let mut inp = Input::<Strict<'_>>::new(src, Fatal);
    let out = whole(&runs, &mut inp);
    let first = out.err().and_then(|failure| failure.error());
    assert_eq!(first.as_ref(), wanted.first(), "{src:?}");
    for most in 1..=wanted.len() + 1 {
      for stops in [false, true] {
        let told = Enough {
          told: vec![],
          most,
          stops,
        };
        let mut inp = Input::<ParserContext<'_, Lex, Told, Enough>>::new(src, told);
        let out = whole(&runs, &mut inp).map_err(|failure| failure.error());
        // A stop has no error of the grammar's in it.
        let last = wanted
          .get(most - 1)
          .map(|last| (!stops).then(|| last.clone()));
        assert_eq!(out.err(), last, "{src:?}, {most}");
        let end = wanted.len().min(most - usize::from(!stops));
        assert_eq!(inp.emitter().told, wanted[..end], "{src:?}, {most}");
      }
    }
  };
  let mut state = 7_u64;
  let mut below = |n: u64| {
    state = state
      .wrapping_mul(6_364_136_223_846_793_005)
      .wrapping_add(1_442_695_040_888_963_407);
    ((state >> 33) % n) as usize
  };
  for _ in 0..if cfg!(miri) { 12 } else { 4_000 } {
    let kinds = ["w", "w", "l", "b", ",", ",", "(", "(", ")", ")"];
    let tokens: Vec<_> = (0..below(14)).map(|_| kinds[below(10)]).collect();
    check(&tokens.join(" "));
  }
  let deep = if cfg!(miri) { 8 } else { 30 };
  check(&format!("{}{}", "w ( ".repeat(deep), ") ".repeat(deep)));
}

// ── what a type says ───────────────────────────────────────────────────────────────────────────

/// The chain may be written in any order: the type is the same, and so is what it holds.
#[test]
fn the_order_of_the_rules_is_nothing() {
  fn same<R: fmt::Debug>(one: R, other: R) {
    assert_eq!(format!("{one:?}"), format!("{other:?}"));
  }
  let list = || just::<_, Strict<'_>>(K::Word).separated_by_comma();
  same(
    list()
      .at_least(1)
      .at_most(3)
      .allow_trailing()
      .delimited_by_parens(),
    list().delimited_by_parens().allow_trailing().bounded(1, 3),
  );
  same(
    list()
      .require_leading()
      .at_most(3)
      .require_trailing()
      .at_least(1),
    list()
      .at_least(1)
      .require_trailing()
      .require_leading()
      .at_most(3),
  );
}

/// An error that covers nothing at all is enough for a list that can find nothing wrong: only what a
/// rule tells asks for a conversion.
#[test]
fn a_rule_asks_for_its_own_problem_alone() {
  fn plain<'a, C, P>(item: P, inp: &mut Input<'a, C>) -> PResult<'a, Vec<P::Output, C::Alloc>, C>
  where
    C: Context<'a>,
    P: TryParseInput<'a, C>,
  {
    item.repeated().collect().parse_input(inp)
  }

  fn at_most<'a, C, P>(item: P, inp: &mut Input<'a, C>) -> PResult<'a, (), C>
  where
    C: Context<'a, Error: From<crate::problem::TooManyOf<'a, C>>>,
    P: TryParseInput<'a, C>,
  {
    item.repeated().at_most(1).collect().parse_input(inp)
  }

  fn separated<'a, C, P>(
    item: P,
    inp: &mut Input<'a, C>,
  ) -> PResult<'a, Vec<P::Output, C::Alloc>, C>
  where
    C: Context<'a>,
    C::Error: From<crate::problem::MissingElementOf<'a, C>>
      + From<crate::problem::MissingSeparatorOf<'a, C>>,
    KindOf<'a, C::Lexer>: From<Comma>,
    P: TryParseInput<'a, C>,
  {
    let list = item.separated_by_comma().allow_leading().allow_trailing();
    list.collect().parse_input(inp)
  }

  use crate::lexer::KindOf;
  let new = || Input::<Strict<'_>>::new("w w", Fatal);
  assert_eq!(plain(maybe, &mut new()), Ok(vec![0, 2]));
  let too_many = Told::TooMany(2, 1, (0, 3));
  assert_eq!(at_most(maybe, &mut new()), Err(Failure::Error(too_many)));
  let mut inp = Input::<Strict<'_>>::new(", w , w ,", Fatal);
  assert_eq!(separated(maybe, &mut inp), Ok(vec![2, 6]));
}

// ── where the elements go ──────────────────────────────────────────────────────────────────────

/// A container that is full is told once, the elements go on being parsed and counted, and one too
/// many is told before that it does not fit.
#[test]
fn a_container_may_be_full() {
  fn run<K>(src: &str) -> (Option<K>, [Vec<Told>; 2])
  where
    K: Container<usize> + Capacity<Room: for<'a> Room<'a, Lenient<'a>>> + NewIn<DefaultAlloc>,
  {
    let mut inp = Input::<Lenient<'_>>::new(src, Verbose::new());
    let out = maybe.repeated().at_least(4).collect::<K>();
    let few = out.map(drop).parse_input(&mut inp).map(|()| told(&inp));
    let mut inp = Input::<Lenient<'_>>::new(src, Verbose::new());
    let out = maybe.repeated().at_most(1).collect().parse_input(&mut inp);
    (out.ok(), [few.expect("it goes on"), told(&inp)])
  }
  let full = |n, capacity, end| Told::Full(n, capacity, (0, end));
  let many = Told::TooMany(2, 1, (0, 3));
  let few = Told::TooFew(3, 4, (0, 5));
  let (out, told) = run::<crate::utils::ArrayDeque<usize, crate::utils::typenum::U2>>("w w w");
  assert_eq!(
    told,
    [
      vec![full(3, 2, 5), few.clone()],
      vec![many.clone(), full(3, 2, 5)]
    ]
  );
  assert_eq!(out.map(|two| two.into_iter().collect()), Some(vec![0, 2]));
  let (out, told) = run::<Option<usize>>("w w w");
  assert_eq!(
    told,
    [
      vec![full(2, 1, 3), few.clone()],
      vec![many.clone(), full(2, 1, 3)]
    ]
  );
  assert_eq!(out, Some(Some(0)));
  assert_eq!(run::<()>("w w w"), (Some(()), [vec![few], vec![many]]));
}

/// What a container sees of the marks, if it wants to.
#[derive(Debug, Default, PartialEq, Eq)]
struct Seen(Vec<(char, usize)>);

impl Container<usize> for Seen {
  fn push(&mut self, item: usize) -> Result<(), usize> {
    self.0.push(('w', item));
    Ok(())
  }

  fn first(&self) -> Option<&usize> {
    self.0.first().map(|(_, at)| at)
  }

  fn last(&self) -> Option<&usize> {
    self.0.last().map(|(_, at)| at)
  }

  fn len(&self) -> usize {
    self.0.len()
  }

  fn max_capacity(&self) -> usize {
    usize::MAX
  }
}

impl Capacity for Seen {
  type Room = Endless;
}

impl<'a, C: Context<'a, Lexer = Lex>> SeparatorHandler<'a, C> for Seen {
  const OBSERVES_SEPARATORS: bool = true;

  fn on_separator(&mut self, separator: Spanned<Tok<'a>, SimpleSpan>) {
    assert_eq!(separator.data, Tok(K::Comma, ","));
    self.0.push((',', separator.span.start()));
  }
}

impl<'a, C: Context<'a, Lexer = Lex>> DelimiterHandler<'a, C> for Seen {
  const OBSERVES_DELIMITERS: bool = true;

  fn on_open_delimiter(&mut self, open: Spanned<Tok<'a>, SimpleSpan>) {
    assert_eq!(open.data, Tok(K::Open, "("));
    self.0.push(('(', open.span.start()));
  }

  fn on_close_delimiter(&mut self, close: Spanned<Tok<'a>, SimpleSpan>) {
    assert_eq!(close.data, Tok(K::Close, ")"));
    self.0.push((')', close.span.start()));
  }
}

#[test]
fn a_container_may_look_at_the_marks() {
  let list = || {
    maybe
      .separated_by_comma()
      .allow_trailing()
      .delimited_by_parens()
  };
  let mut inp = Input::<Strict<'_>>::new("( w , w , )", Fatal);
  let all = vec![('(', 0), ('w', 2), (',', 4), ('w', 6), (',', 8), (')', 10)];
  assert_eq!(
    list()
      .collect_with(|_| Ok(Seen::default()))
      .parse_input(&mut inp),
    Ok(Seen(all.clone()))
  );
  // The same into a container that stays the caller's, also when the list fails.
  let (mut list, mut seen) = (list(), Seen::default());
  let mut inp = Input::<Strict<'_>>::new("( w , w , )", Fatal);
  let whole = list.collect_into(&mut seen).parse_input(&mut inp);
  assert_eq!((whole, &seen.0), (Ok(SimpleSpan::new(0, 11)), &all));
  let mut inp = Input::<Strict<'_>>::new("( w w )", Fatal);
  assert!(list.collect_into(&mut seen).parse_input(&mut inp).is_err());
  assert_eq!(seen.0[all.len()..], [('(', 0), ('w', 2)]);
}

/// A list may be filled that lies in a memory which is not shared.
#[test]
fn a_container_need_not_share_its_memory() {
  use core::alloc::{AllocError, Allocator, Layout};
  use core::ptr::NonNull;
  use std::alloc::Global;
  /// The heap, and no `Clone`.
  struct Own;
  // SAFETY: every piece is the heap's, and goes back there.
  unsafe impl Allocator for Own {
    fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
      Global.allocate(layout)
    }
    unsafe fn deallocate(&self, piece: NonNull<u8>, layout: Layout) {
      // SAFETY: the caller's promise is about a piece of the heap.
      unsafe { Global.deallocate(piece, layout) }
    }
  }
  let mut list = Vec::new_in(Own);
  let mut inp = Input::<Strict<'_>>::new("( w , w )", Fatal);
  let whole = maybe
    .separated_by_comma()
    .delimited_by_parens()
    .collect_into(&mut list)
    .parse_input(&mut inp);
  assert_eq!((whole, &list[..]), (Ok(SimpleSpan::new(0, 9)), &[2, 6][..]));
}

/// A minimum above the maximum refuses every list. That is the grammar's mistake, and it is told where
/// the list is made.
#[cfg(feature = "std")]
#[test]
fn a_minimum_above_the_maximum_is_refused() {
  let list = || TryParseInput::<Strict<'_>>::repeated(maybe);
  let refused =
    |make: &dyn Fn()| std::panic::catch_unwind(std::panic::AssertUnwindSafe(make)).is_err();
  assert!(refused(&|| {
    let _ = list().bounded(5, 2);
  }));
  assert!(refused(&|| {
    let _ = list().at_least(5).at_most(2);
  }));
  assert!(refused(&|| {
    let _ = list().at_most(2).at_least(5);
  }));
  let one = list().bounded(2, 2);
  assert_eq!((one.minimum(), one.maximum()), (2, Some(2)));
}

#[test]
fn a_container_is_made_for_each_run() {
  let mut list = maybe.repeated().at_most(2).collect_with(|_| Ok(vec![7]));
  let mut inp = Input::<Strict<'_>>::new("w x w", Fatal);
  assert_eq!(list.parse_input(&mut inp), Ok(vec![7, 0]));
  drop(inp.next());
  assert_eq!(list.parse_input(&mut inp), Ok(vec![7, 4]));

  // One that is there once is taken out of its place by the first run.
  let mut once = vec![7];
  let list = maybe.repeated().at_most(2);
  let mut list = list.collect_with(|_| Ok(core::mem::take(&mut once)));
  let mut inp = Input::<Strict<'_>>::new("w x w", Fatal);
  assert_eq!(list.parse_input(&mut inp), Ok(vec![7, 0]));
  drop(inp.next());
  assert_eq!(list.parse_input(&mut inp), Ok(vec![4]));
}

// ── the end ────────────────────────────────────────────────────────────────────────────────────

/// An element that takes nothing comes once, whoever says that there is one.
#[test]
fn an_element_that_takes_nothing_ends_it() {
  fn nothing<'a>(_: &mut Input<'a, Strict<'a>>) -> PResult<'a, ParseAttempt<()>, Strict<'a>> {
    Ok(ParseAttempt::Accept(()))
  }
  fn sure<'a>(_: &mut Input<'a, Strict<'a>>) -> PResult<'a, (), Strict<'a>> {
    Ok(())
  }
  fn go_on<'a>(_: &mut Ahead<'_, 'a, Strict<'a>>) -> PResult<'a, Action, Strict<'a>> {
    Ok(Action::Continue)
  }
  let new = || Input::<Strict<'_>>::new("w", Fatal);
  let mut inp = new();
  let mut list = nothing.repeated().collect::<Vec<_>>();
  assert_eq!(list.parse_input(&mut inp), Ok(vec![()]));
  let mut list = sure.repeated_while(go_on).collect::<Vec<_>>();
  assert_eq!(list.parse_input(&mut inp), Ok(vec![()]));
  let mut list = nothing.separated_by_comma().collect::<Vec<_>>();
  assert_eq!(list.parse_input(&mut inp), Ok(vec![()]));
  assert_eq!(inp.offset(), 0);
}

/// Without separators the look, or the element, is asked at the end of the source too. So the end can
/// be an error of the element: `repeated_while` a closing word has not come.
#[test]
fn who_is_asked_at_the_end_of_the_source() {
  fn not_yet<'a>(ahead: &mut Ahead<'_, 'a, Strict<'a>>) -> PResult<'a, Action, Strict<'a>> {
    let closed = ahead.next()? == Some(K::Other);
    Ok(if closed {
      Action::Stop
    } else {
      Action::Continue
    })
  }
  let mut list = word.repeated_while(not_yet).collect::<Vec<_>>();
  let mut inp = Input::<Strict<'_>>::new("w w x", Fatal);
  assert_eq!(list.parse_input(&mut inp), Ok(vec![0, 2]));
  let mut inp = Input::<Strict<'_>>::new("w w", Fatal);
  let failed = list.parse_input(&mut inp);
  assert_eq!(failed, Err(Failure::Error(Told::Broken((3, 3)))));
  // With separators the end of the source is the end of the list.
  let mut list = word.separated_by_comma_while(not_yet).collect::<Vec<_>>();
  let mut inp = Input::<Strict<'_>>::new("w , w", Fatal);
  assert_eq!(list.parse_input(&mut inp), Ok(vec![0, 4]));
}

/// The token that stands for the opening mark is told once, and not again where the closing mark is
/// wanted, unless it is another token by then.
#[test]
fn a_wrong_opening_mark_is_told_once() {
  let new = || Input::<Lenient<'_>>::new("x", Verbose::new());
  let open = Told::Unexpected(K::Open, Some(K::Other), (0, 1));
  let mut inp = new();
  let mut list = maybe.repeated().delimited_by_parens().collect::<Vec<_>>();
  assert!(list.parse_input(&mut inp).is_ok());
  assert_eq!(told(&inp), std::slice::from_ref(&open));
  // An element that takes it, and gives it back.
  let mut inp = new();
  fn undone<'a>(inp: &mut Input<'a, Lenient<'a>>) -> PResult<'a, ParseAttempt<()>, Lenient<'a>> {
    inp.look_ahead(|inp| inp.next())?;
    Ok(ParseAttempt::Decline)
  }
  let mut list = undone.repeated().delimited_by_parens().collect::<Vec<_>>();
  assert!(list.parse_input(&mut inp).is_ok());
  assert_eq!(told(&inp), std::slice::from_ref(&open));
  // One that changes the lexer's state: the token is read again, and is told as what it is now.
  let mut inp = Input::<Lenient<'_>>::new("w", Verbose::new());
  fn changed<'a>(inp: &mut Input<'a, Lenient<'a>>) -> PResult<'a, ParseAttempt<()>, Lenient<'a>> {
    inp.set_state(true);
    Ok(ParseAttempt::Decline)
  }
  let mut list = changed.repeated().delimited_by_parens().collect::<Vec<_>>();
  assert!(list.parse_input(&mut inp).is_ok());
  let open = Told::Unexpected(K::Open, Some(K::Word), (0, 1));
  let close = Told::Unexpected(K::Close, Some(K::Other), (0, 1));
  assert_eq!(told(&inp), [open, close]);
}

// ── the ready-made lists ───────────────────────────────────────────────────────────────────────

#[test]
fn lists_in_one_call() {
  let mut inp = Input::<Strict<'_>>::new("w w )", Fatal);
  let mut words = list(word, |token: &Tok<'_>| token.0 == K::Close);
  assert_eq!(words.parse_input(&mut inp), Ok(vec![0, 2]));
  assert_eq!(words.parse_input(&mut inp), Ok(vec![]), "the `)` stays");
  let mut again = word::<Strict<'_>>.list_until(|token: &Tok<'_>| token.0 == K::Close);
  assert_eq!(
    again.parse_input(&mut Input::new("w w", Fatal)),
    Ok(vec![0, 2])
  );
  let mut inp = Input::<Strict<'_>>::new("w w )", Fatal);
  let mut until_close = word.repeated_while(until(K::Close)).collect::<Vec<_>>();
  assert_eq!(until_close.parse_input(&mut inp), Ok(vec![0, 2]));

  let run = |src: &'static str| {
    let mut inp = Input::<Strict<'_>>::new(src, Fatal);
    let one = separated1::<Comma, _, _, _>(word, is_element).parse_input(&mut inp);
    let mut inp = Input::<Strict<'_>>::new(src, Fatal);
    let other = word::<Strict<'_>>
      .separated1_by::<Comma, _>(is_element)
      .parse_input(&mut inp);
    assert_eq!(one, other, "{src}");
    one.map_err(|failure| failure.error().expect("no stop"))
  };
  assert_eq!(run(", w , w x"), Ok(vec![2, 6]));
  let trailing = Told::Separator(
    SeparatorPosition::Trailing,
    "COMMA".into(),
    Some(K::Comma),
    (2, 3),
  );
  assert_eq!(run("w , x"), Err(trailing));
  assert_eq!(run("x"), Err(Told::TooFew(0, 1, (0, 0))));
}

// ── what is right for a reader ──

/// What a list tells of a text, by an emitter that lets it go on.
macro_rules! tells {
  ($src:literal, $list:expr) => {{
    let mut inp = Input::<Lenient<'_>>::new($src, Verbose::new());
    let out: PResult<'_, Vec<usize>, Lenient<'_>> = $list.collect().parse_input(&mut inp);
    assert!(out.is_ok(), "{:?}: {out:?}", $src);
    told(&inp)
  }};
}

const COMMA: &str = "COMMA";

#[test]
fn one_mistake_is_told_once() {
  use SeparatorPosition::Leading;
  let alone = |allowed| {
    let lone = Told::Separator(Leading, COMMA.into(), Some(K::Comma), (0, 1));
    assert_eq!(allowed, [lone], "one comma, and nothing beside it");
  };
  alone(tells!(",", maybe.separated_by_comma()));
  alone(tells!(",", maybe.separated_by_comma().allow_trailing()));
  alone(tells!(",", maybe.separated_by_comma().require_trailing()));
  alone(tells!(
    ",",
    maybe.separated_by_comma().require_trailing().at_least(0)
  ));
}

#[test]
fn a_missing_element_is_told_where_it_would_stand_behind_the_separator() {
  let behind_the_comma = [Told::NoElement(1)];
  assert_eq!(
    tells!(",", maybe.separated_by_comma().allow_leading()),
    behind_the_comma
  );
  let both = maybe.separated_by_comma().allow_leading().allow_trailing();
  assert_eq!(tells!(",", both), behind_the_comma);
  // Between two commas, it is where the second one begins: there an element would.
  assert_eq!(
    tells!("w , , w", maybe.separated_by_comma()),
    [Told::NoElement(4)]
  );
}

#[test]
fn the_closing_mark_is_looked_for_before_an_element_is() {
  // Every token is an element here, the closing mark too.
  fn any<'a>(inp: &mut Input<'a, Lenient<'a>>) -> PResult<'a, ParseAttempt<usize>, Lenient<'a>> {
    Ok(match inp.next()? {
      Some(token) => ParseAttempt::Accept(token.span.start()),
      None => ParseAttempt::Decline,
    })
  }
  fn sure<'a>(inp: &mut Input<'a, Lenient<'a>>) -> PResult<'a, usize, Lenient<'a>> {
    let start = inp.here()?;
    inp.next().map(|_| start)
  }
  fn go_on<'a>(_: &mut Ahead<'_, 'a, Lenient<'a>>) -> PResult<'a, Action, Lenient<'a>> {
    Ok(Action::Continue)
  }
  let nothing: [Told; 0] = [];
  assert_eq!(
    tells!("( w w )", any.repeated().delimited_by_parens()),
    nothing
  );
  assert_eq!(
    tells!("( w w )", sure.repeated_while(go_on).delimited_by_parens()),
    nothing
  );
  assert_eq!(
    tells!("( w , w )", any.separated_by_comma().delimited_by_parens()),
    nothing
  );
  let look = sure.separated_by_comma_while(go_on);
  assert_eq!(tells!("( w , w )", look.delimited_by_parens()), nothing);
}

#[test]
fn a_missing_trailing_separator_is_told_behind_the_last_element() {
  let list = maybe.separated_by_comma().require_trailing();
  let missing = Told::NoSeparator(SeparatorPosition::Trailing, COMMA.into(), 5);
  assert_eq!(tells!("w , w", list), [missing]);
  // Not behind the closing mark, and not in front of it either.
  let missing = Told::NoSeparator(SeparatorPosition::Trailing, COMMA.into(), 7);
  assert_eq!(tells!("( w , w )", list.delimited_by_parens()), [missing]);
}

#[test]
fn a_broken_element_leads_to_no_other_report() {
  let broken = [Told::Broken((4, 5))];
  assert_eq!(tells!("w , b , w", maybe.separated_by_comma()), broken);
  assert_eq!(
    tells!("w , b", maybe.separated_by_comma().at_least(2)),
    broken
  );
  assert_eq!(tells!("w w b", maybe.repeated().at_least(3)), broken);
}

/// A container that grows may have no room all the same: a deque of units ends where their number does.
#[test]
fn a_growing_container_that_refuses_stops_the_parse() {
  let mut full = std::collections::VecDeque::from(vec![(); usize::MAX]);
  let mut inp = Input::<Strict<'_>>::new("w", Fatal);
  let unit = |inp: &mut Input<'static, Strict<'static>>| maybe(inp).map(|word| word.map(drop));
  let mut list = TryParseInput::<Strict<'_>>::repeated(unit);
  let out = list.collect_into(&mut full).parse_input(&mut inp);
  assert!(
    matches!(out, Err(Failure::Halt(Halt::Memory { .. }))),
    "{out:?}"
  );
}
