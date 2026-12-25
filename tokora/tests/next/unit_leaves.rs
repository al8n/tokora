//! Today's unit tests of `combinator/ident` and `combinator/punct`, over `ident`, `ident_except`
//! and `punct`.

use tokora::{
  next::punct::Punct,
  punct::{At, PlusEqual, ShiftLeft, Spread},
};

use crate::support::*;

#[derive(Debug, Clone, Logos, PartialEq)]
#[logos(crate = logos, skip r"[ \t\r\n]+")]
enum Tok {
  #[token("...")]
  Spread,
  #[token("<<")]
  ShiftLeft,
  #[token("+=")]
  PlusEqual,
  #[regex(r"[0-9]+")]
  Num,
  #[regex(r"[a-z]+")]
  Ident,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
  Spread,
  At,
  ShiftLeft,
  PlusEqual,
  Num,
  Ident,
}

impl core::fmt::Display for Kind {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    write!(f, "{self:?}")
  }
}

impl TokenT<'_> for Tok {
  type Kind = Kind;
  type Error = ();

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::Unbounded;

  fn kind(&self) -> Kind {
    match self {
      Tok::Spread => Kind::Spread,
      Tok::ShiftLeft => Kind::ShiftLeft,
      Tok::PlusEqual => Kind::PlusEqual,
      Tok::Num => Kind::Num,
      Tok::Ident => Kind::Ident,
    }
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

impl IdentifierToken<'_> for Tok {
  fn is_identifier(&self) -> bool {
    matches!(self, Tok::Ident)
  }
}

macro_rules! kinds {
  ($($mark:ident)+) => {$(
    impl From<$mark> for Kind {
      fn from(_: $mark) -> Self {
        Kind::$mark
      }
    }
  )+};
}

kinds!(At Spread ShiftLeft PlusEqual);

#[derive(Debug, PartialEq)]
enum Failed {
  Lex,
  Eot,
  Unexpected { found: Option<Kind> },
}

impl From<()> for Failed {
  fn from(_: ()) -> Self {
    Failed::Lex
  }
}

impl<O, Lang: ?Sized, Set: Clone + 'static> From<UnexpectedEot<O, Lang, Set>> for Failed {
  fn from(_: UnexpectedEot<O, Lang, Set>) -> Self {
    Failed::Eot
  }
}

impl<'a, S, Lang: ?Sized> From<UnexpectedToken<'a, Tok, Kind, S, Lang>> for Failed {
  fn from(error: UnexpectedToken<'a, Tok, Kind, S, Lang>) -> Self {
    let (_, found, _) = error.into_components();
    Failed::Unexpected {
      found: found.map(|t| t.kind()),
    }
  }
}

type Cx<'a> = FatalContext<'a, LogosLexer<'a, Tok>, Failed>;
type Name<'a> = Ident<&'a str, SimpleSpan>;

fn input(src: &str) -> Input<'_, Cx<'_>> {
  Input::new(src, Fatal)
}

fn parsed<'inp>(
  mut parser: impl ParseInput<'inp, Cx<'inp>, Output = Name<'inp>>,
  src: &'inp str,
) -> Result<(&'inp str, SimpleSpan), Failed> {
  parser
    .parse_input(&mut input(src))
    .map(|name| (*name.source_ref(), name.span()))
    .map_err(|failure| failure.error().expect("no stop"))
}

fn span(start: usize, end: usize) -> SimpleSpan {
  SimpleSpan::new(start, end)
}

#[test]
fn parse_accepts_identifier_with_span() {
  assert_eq!(parsed(ident(), "foo"), Ok(("foo", span(0, 3))));
}

#[test]
fn parse_accepts_identifier() {
  assert_eq!(parsed(ident(), "bar").map(|(text, _)| text), Ok("bar"));
}

#[test]
fn parse_errors_on_non_identifier() {
  let found = Some(Kind::Num);
  assert_eq!(parsed(ident(), "123"), Err(Failed::Unexpected { found }));
}

#[test]
fn parse_errors_on_empty_input() {
  assert_eq!(parsed(ident(), ""), Err(Failed::Eot));
}

#[test]
fn try_parse_twice_slices_each_current_ident() {
  let mut inp = input("foo bar");
  let mut names = Vec::new();
  for _ in 0..2 {
    let Ok(ParseAttempt::Accept(name)) = ident().try_parse_input(&mut inp) else {
      panic!("a name");
    };
    names.push(*name.source_ref());
  }
  assert_eq!(names, ["foo", "bar"]);
}

#[test]
fn try_parse_except_declines_an_excluded_spelling_without_consuming_it() {
  let mut inp = input("on after");
  let attempt = ident_except(&["on"]).try_parse_input(&mut inp);
  assert!(matches!(attempt, Ok(ParseAttempt::Decline)));
  let follow = ident().parse_input(&mut inp);
  assert_eq!(follow.map(|name| *name.source_ref()).ok(), Some("on"));
}

#[test]
fn try_parse_except_accepts_a_spelling_outside_the_exclusion_set() {
  let attempt = ident_except(&["on"]).try_parse_input(&mut input("onto"));
  let Ok(ParseAttempt::Accept(name)) = attempt else {
    panic!("`onto` is not `on`");
  };
  assert_eq!(*name.source_ref(), "onto");
}

#[test]
fn try_parse_except_declines_a_non_identifier_too() {
  let attempt = ident_except(&["on"]).try_parse_input(&mut input("123"));
  assert!(matches!(attempt, Ok(ParseAttempt::Decline)));
}

#[test]
fn parse_except_errors_with_the_found_token_on_an_excluded_spelling() {
  let found = Some(Kind::Ident);
  assert_eq!(
    parsed(ident_except(&["on"]), "on"),
    Err(Failed::Unexpected { found })
  );
  let name = parsed(ident_except(&["on"]), "name");
  assert_eq!(name.map(|(text, _)| text), Ok("name"));
}

/// Is `M` taken from `src`, and what stands next if it is not?
fn taken<M>(src: &str) -> (bool, Option<Kind>)
where
  M: for<'inp> Punct<'inp, Tok>,
{
  let mut inp = input(src);
  let attempt = punct::<M, _>().try_parse_input(&mut inp);
  let accepted = matches!(attempt, Ok(ParseAttempt::Accept(_)));
  (accepted, inp.peek().expect("a token"))
}

#[test]
fn spread_try_parse_accepts_spread_token() {
  assert_eq!(taken::<Spread>("..."), (true, None));
}

#[test]
fn spread_try_parse_declines_non_spread_token() {
  assert_eq!(taken::<Spread>("42"), (false, Some(Kind::Num)));
}

#[test]
fn shift_left_try_parse_accepts_shl_token() {
  assert_eq!(taken::<ShiftLeft>("<<"), (true, None));
}

#[test]
fn shift_left_try_parse_declines_non_shl_token() {
  assert_eq!(taken::<ShiftLeft>("42"), (false, Some(Kind::Num)));
}

#[test]
fn plus_equal_try_parse_accepts_plus_equal_token() {
  assert_eq!(taken::<PlusEqual>("+="), (true, None));
}

#[test]
fn plus_equal_try_parse_declines_non_plus_equal_token() {
  assert_eq!(taken::<PlusEqual>("42"), (false, Some(Kind::Num)));
}

#[test]
fn punctuator_name_returns_screaming_snake() {
  assert_eq!(<At as Punct<'_, Tok>>::name(), "AT");
  assert_eq!(<Spread as Punct<'_, Tok>>::name(), "SPREAD");
}
