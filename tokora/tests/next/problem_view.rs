#![cfg(all(feature = "std", feature = "combinators"))]

//! What a combinator finds wrong, read by those who hear of it: an emitter with words of its own,
//! written once for the error of any grammar, and an error that takes every problem.

use core::fmt;

use tokora::{
  ScanLookahead, SimpleSpan, Token,
  next::{
    Answer, Aside, BuiltIn, Context, Emitter, Input, LexErrorOf, Lexer, Limits, PResult,
    ParseAttempt, ParseInput, ParserContext, Problem, ProblemKind, ProblemView, Scan,
    TryParseInput,
    alloc::DefaultAlloc,
    parse::parse_with,
    problem::{
      Leading, MissingElementOf, MissingSeparatorOf, TooFewOf, Trailing, UnclosedOf,
      UnexpectedEndOf, UnexpectedSeparatorOf, UnexpectedTokenOf,
    },
  },
  punct::{CloseParen, Comma, OpenParen},
};

// ── a text of one byte a token, between blanks ──

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Tok(u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Kind(u8);

impl fmt::Display for Kind {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    char::from(self.0).fmt(f)
  }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Refused;

impl Token<'_> for Tok {
  type Kind = Kind;
  type Error = Refused;

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

  fn kind(&self) -> Kind {
    Kind(self.0)
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

macro_rules! marks {
  ($($mark:ident $byte:literal)+) => {$(
    impl From<$mark> for Kind {
      fn from(_: $mark) -> Self {
        Self($byte)
      }
    }
  )+};
}

marks!(Comma b',' OpenParen b'(' CloseParen b')');

struct Bytes;

impl<'inp> Lexer<'inp> for Bytes {
  type Offset = usize;
  type Source = str;
  type Token = Tok;
  type State = ();
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    src: &'inp str,
    mut at: usize,
    (): &mut (),
    _: &mut Aside<Tok, Refused>,
    (): &mut (),
  ) -> Scan<Kind> {
    while src.as_bytes().get(at) == Some(&b' ') {
      at += 1;
    }
    match src.as_bytes().get(at) {
      Some(&byte) => Scan::Token {
        kind: Kind(byte),
        start: at,
        end: at + 1,
      },
      None => Scan::End { at },
    }
  }

  fn token(kind: Kind, _: &'inp str) -> Tok {
    Tok(kind.0)
  }
}

// ── an emitter with words of its own ──

/// Writes a line for each problem, and lets the parse go on.
#[derive(Debug, Default)]
struct Words(Vec<String>);

impl<'inp, L, E> Emitter<'inp, L, E> for Words
where
  L: Lexer<'inp, Offset = usize, Span = SimpleSpan>,
  E: From<LexErrorOf<'inp, L>>,
{
  type Mark = usize;

  fn mark(&mut self) -> usize {
    self.0.len()
  }

  fn rewind(&mut self, _: &usize, mark: usize) {
    self.0.truncate(mark);
  }

  fn error(&mut self, _: SimpleSpan, error: E) -> Answer<'inp, L, E> {
    Err(error.into())
  }

  fn lexer_error(&mut self, _: SimpleSpan, error: LexErrorOf<'inp, L>) -> Answer<'inp, L, E> {
    Err(E::from(error).into())
  }

  fn problem<P: Problem<'inp, L>>(&mut self, span: SimpleSpan, problem: P) -> Answer<'inp, L, E>
  where
    E: From<P>,
  {
    let line = match problem.view() {
      Some(ProblemView::MissingSeparator {
        expected: Some(expected),
        ..
      }) => format!("{expected} between two arguments"),
      Some(ProblemView::MissingElement { .. }) => "an argument is missing".into(),
      Some(ProblemView::UnexpectedSeparator {
        position,
        found: Some(found),
        ..
      }) => format!("no {position} {found:?}"),
      Some(ProblemView::Unclosed { open, name, .. }) => {
        format!("{name} opens at {} and is never closed", open.start())
      }
      Some(ProblemView::TooFew { found, least, .. }) => {
        format!("{found} arguments, where {least} are wanted")
      }
      _ => return Err(E::from(problem).into()),
    };
    self.0.push(format!("{}: {line}", span.start()));
    Ok(())
  }
}

// ── a grammar, whatever its error is ──

trait Calls<'inp>:
  Context<
    'inp,
    Lexer = Bytes,
    Lang = (),
    Error: From<UnexpectedTokenOf<'inp, Self>>
             + From<UnexpectedEndOf<'inp, Self>>
             + From<UnclosedOf<'inp, Self>>
             + From<TooFewOf<'inp, Self>>
             + From<MissingElementOf<'inp, Self>>
             + From<MissingSeparatorOf<'inp, Self>>
             + From<UnexpectedSeparatorOf<'inp, Self, Leading>>
             + From<UnexpectedSeparatorOf<'inp, Self, Trailing>>,
  >
{
}

fn number<'inp, C: Calls<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, ParseAttempt<u8>, C> {
  let digit = inp.try_expect(|token| token.data.0.is_ascii_digit())?;
  Ok(match digit {
    Some(token) => ParseAttempt::Accept(token.data.0 - b'0'),
    None => ParseAttempt::Decline,
  })
}

/// `(1, 2)`: at least two numbers.
fn arguments<'inp, C: Calls<'inp>>(
  inp: &mut Input<'inp, C>,
) -> PResult<'inp, Vec<u8, C::Alloc>, C> {
  let number = |inp: &mut Input<'inp, C>| number(inp);
  let list = number.separated_by_comma().at_least(2);
  list.delimited_by_parens().collect().parse_input(inp)
}

/// An error that says nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Wrong;

impl From<Refused> for Wrong {
  fn from(_: Refused) -> Self {
    Self
  }
}

impl<P: BuiltIn> From<P> for Wrong {
  fn from(_: P) -> Self {
    Self
  }
}

/// An error that says which problem it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Named {
  Lexer,
  Syntax(ProblemKind),
}

impl From<Refused> for Named {
  fn from(_: Refused) -> Self {
    Self::Lexer
  }
}

impl<P: BuiltIn> From<P> for Named {
  fn from(_: P) -> Self {
    Self::Syntax(P::KIND)
  }
}

type Cx<'inp, E, M> = ParserContext<'inp, Bytes, E, M>;

impl<'inp, M: Emitter<'inp, Bytes, Wrong> + 'inp> Calls<'inp> for Cx<'inp, Wrong, M> {}
impl<'inp, M: Emitter<'inp, Bytes, Named> + 'inp> Calls<'inp> for Cx<'inp, Named, M> {}

/// What the emitter writes under a grammar with this error.
fn written<'inp, E>(src: &'inp str) -> (Option<Vec<u8>>, Vec<String>)
where
  E: From<Refused> + 'inp,
  Cx<'inp, E, Words>:
    Calls<'inp> + Context<'inp, Lexer = Bytes, Emitter = Words, Error = E, Alloc = DefaultAlloc>,
{
  let (out, words) =
    parse_with::<Cx<'inp, E, Words>, _>(arguments, src, (), Words::default(), Limits::DEFAULT);
  (out.ok(), words.0)
}

/// Its lines name what was expected, the pair that is open and the numbers, and they are the same
/// under any error of the grammar.
#[test]
fn an_emitter_says_a_problem_in_its_own_words() {
  let cases: [(&str, &[&str]); 6] = [
    ("(1, 2)", &[]),
    ("(1 2)", &["3: expected ',' between two arguments"]),
    ("(1, , 2)", &["4: an argument is missing"]),
    ("(, 1, 2)", &["1: no leading Tok(44)"]),
    ("(1, 2", &["0: () opens at 0 and is never closed"]),
    ("(1)", &["0: 1 arguments, where 2 are wanted"]),
  ];
  for (src, lines) in cases {
    let (out, words) = written::<Wrong>(src);
    assert_eq!(words, lines, "{src}");
    assert!(out.is_some(), "{src}: the parse goes on");
    assert_eq!(written::<Named>(src), (out, words), "{src}");
  }
}

/// One conversion takes all that tokora can find wrong, and may keep which it was.
#[test]
fn one_conversion_takes_every_problem() {
  use tokora::next::{Fatal, parse::parse};

  let first = |src| {
    let out = parse::<Cx<'_, Named, Fatal>, _>(arguments, src);
    out.expect_err("not such a text").error()
  };
  assert_eq!(
    first("(1 2)"),
    Some(Named::Syntax(ProblemKind::MissingSeparator))
  );
  assert_eq!(first("(1, 2"), Some(Named::Syntax(ProblemKind::Unclosed)));
  assert_eq!(first("(1)"), Some(Named::Syntax(ProblemKind::TooFew)));
  let out = parse::<Cx<'_, Wrong, Fatal>, _>(arguments, "(1 2)");
  assert_eq!(out.expect_err("not such a text").error(), Some(Wrong));
}
