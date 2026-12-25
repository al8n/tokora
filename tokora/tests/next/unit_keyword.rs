//! Today's unit tests of `combinator/keyword`, over `keyword` and `keyword_exact`. Today's sliced
//! forms, which give the word where the others give the token, are the span's text.


use crate::support::*;

#[derive(Debug, Clone, Logos, PartialEq)]
#[logos(crate = logos, skip r"[ \t\r\n]+")]
enum Tok {
  #[token("if")]
  If,
  #[token("else")]
  Else,
  #[regex(r"[a-zA-Z_][a-zA-Z0-9_]*")]
  Ident,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
  If,
  Else,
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
      Tok::If => Kind::If,
      Tok::Else => Kind::Else,
      Tok::Ident => Kind::Ident,
    }
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

impl KeywordToken<'_> for Tok {
  fn keyword(&self) -> Option<&'static str> {
    match self {
      Tok::If => Some("if"),
      Tok::Else => Some("else"),
      Tok::Ident => None,
    }
  }
}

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

/// What a parser makes of `src`: the word's token and its span, or the error.
fn parsed<'inp, P>(mut parser: P, src: &'inp str) -> Result<(Tok, SimpleSpan), Failed>
where
  P: ParseInput<'inp, Cx<'inp>, Output = Keyword<Tok, SimpleSpan>>,
{
  let mut inp = Input::<Cx<'inp>>::new(src, Fatal);
  let word = parser
    .parse_input(&mut inp)
    .map_err(|failure| failure.error().expect("no stop"))?;
  let span = word.span();
  Ok((word.into_components().payload, span))
}

/// The same, with the text in place of the token.
fn written<'inp, P>(parser: P, src: &'inp str) -> Result<(&'inp str, SimpleSpan), Failed>
where
  P: ParseInput<'inp, Cx<'inp>, Output = Keyword<Tok, SimpleSpan>>,
{
  parsed(parser, src).map(|(_, span)| (&src[span.start()..span.end()], span))
}

fn span(start: usize, end: usize) -> SimpleSpan {
  SimpleSpan::new(start, end)
}

fn found(kind: Kind) -> Failed {
  Failed::Unexpected { found: Some(kind) }
}

#[test]
fn parse_accepts_any_keyword() {
  assert_eq!(parsed(keyword(), "if"), Ok((Tok::If, span(0, 2))));
}

#[test]
fn parse_accepts_else_keyword() {
  assert_eq!(parsed(keyword(), "else"), Ok((Tok::Else, span(0, 4))));
}

#[test]
fn parse_errors_on_non_keyword() {
  assert_eq!(parsed(keyword(), "foo"), Err(found(Kind::Ident)));
}

#[test]
fn parse_errors_on_empty_input() {
  assert_eq!(parsed(keyword(), ""), Err(Failed::Eot));
}

#[test]
fn parse_exact_accepts_matching_keyword() {
  assert_eq!(parsed(keyword_exact("if"), "if"), Ok((Tok::If, span(0, 2))));
}

#[test]
fn parse_exact_errors_on_wrong_keyword() {
  assert_eq!(parsed(keyword_exact("if"), "else"), Err(found(Kind::Else)));
}

#[test]
fn parse_exact_errors_on_empty_input() {
  assert_eq!(parsed(keyword_exact("if"), ""), Err(Failed::Eot));
}

#[test]
fn parse_sliced_accepts_any_keyword() {
  assert_eq!(written(keyword(), "if"), Ok(("if", span(0, 2))));
}

#[test]
fn parse_sliced_accepts_else_keyword() {
  assert_eq!(written(keyword(), "else"), Ok(("else", span(0, 4))));
}

#[test]
fn parse_sliced_errors_on_non_keyword() {
  assert_eq!(written(keyword(), "foo"), Err(found(Kind::Ident)));
}

#[test]
fn parse_sliced_errors_on_empty_input() {
  assert_eq!(written(keyword(), ""), Err(Failed::Eot));
}

#[test]
fn parse_exact_sliced_accepts_matching_keyword() {
  assert_eq!(written(keyword_exact("if"), "if"), Ok(("if", span(0, 2))));
}

#[test]
fn parse_exact_sliced_accepts_matching_keyword_with_span() {
  assert_eq!(written(keyword_exact("if"), "if"), Ok(("if", span(0, 2))));
}

#[test]
fn parse_exact_sliced_errors_on_wrong_keyword() {
  assert_eq!(written(keyword_exact("if"), "else"), Err(found(Kind::Else)));
}

#[test]
fn parse_exact_sliced_errors_on_empty_input() {
  assert_eq!(written(keyword_exact("if"), ""), Err(Failed::Eot));
}

/// Each word is its own, not the text in front of it.
#[test]
fn try_parse_sliced_slices_each_current_keyword() {
  let mut inp = Input::<Cx<'_>>::new("if else", Fatal);
  let mut words = Vec::new();
  for _ in 0..2 {
    let Ok(ParseAttempt::Accept(word)) = keyword().try_parse_input(&mut inp) else {
      panic!("a keyword");
    };
    let span = word.span();
    words.push(inp.text(&span));
  }
  assert_eq!(words, ["if", "else"]);
}
