//! What a mark or a pair of one's own says of itself, and a token that says its mark.

use tokora::{delimiter::DelimiterKind, next::punct::ExpectPunct};

use crate::support::*;

// ── A token that has been taken ─────────────────────────────────────────────

fn first<'inp>(src: &'inp str) -> Spanned<Token, SimpleSpan> {
  Input::<Cx<'inp>>::new(src, Fatal)
    .next()
    .expect("a lawful text")
    .expect("a token")
}

#[test]
fn a_token_is_asked_to_be_a_mark() {
  let Ok(comma) = first(",").expect_punct::<Comma>() else {
    panic!("a comma");
  };
  assert_eq!(comma.data, Token::Comma);

  let Err(wrong) = first(";").expect_punct::<Comma>() else {
    panic!("no comma");
  };
  assert_eq!(wrong.expected(), Some(&Expected::one(TokenKind::Comma)));
  assert_eq!(wrong.found(), Some(&Token::Semi));
  assert_eq!(wrong.span(), SimpleSpan::new(0, 1));
}

/// A grammar of a named language gets its own error.
#[test]
fn the_error_of_a_token_that_is_no_mark_may_name_its_language() {
  struct Sql;
  let asked: Result<_, tokora::error::UnexpectedToken<'_, Token, TokenKind, SimpleSpan, Sql>> =
    first("1").expect_punct_of::<Semicolon, Sql>();
  let Err(wrong) = asked else {
    panic!("no semicolon");
  };
  assert_eq!(wrong.expected(), Some(&Expected::one(TokenKind::Semi)));
}

/// The ready marks are described as they are today; the unit test beside them compares each.
#[test]
fn a_ready_mark_is_described() {
  let said = <Comma as Punct<'_, Token>>::description();
  assert_eq!(
    said.as_ref().map(CowStr::as_str),
    Some("The `,` punctuator.")
  );
}

// ── A mark that two kinds stand for ─────────────────────────────────────────

/// Ends a statement: `;`, or `,`.
struct Terminator;

impl<'inp> Punct<'inp, Token> for Terminator {
  type At<S, Lang: ?Sized> = S;

  fn name() -> CowStr {
    CowStr::from_static("TERMINATOR")
  }

  fn kind() -> TokenKind {
    TokenKind::Semi
  }

  fn eval(kind: &TokenKind) -> bool {
    matches!(kind, TokenKind::Semi | TokenKind::Comma)
  }

  fn at<S, Lang: ?Sized>(span: S) -> S {
    span
  }
}

fn number<'inp>(
  inp: &mut Input<'inp, Cx<'inp, E>>,
) -> PResult<'inp, ParseAttempt<Token>, Cx<'inp, E>> {
  try_expect(|t: &Token| matches!(t, Token::Num(_))).try_parse_input(inp)
}

#[test]
fn a_separator_of_two_kinds_separates() {
  fn list<'inp>(inp: &mut Input<'inp, Cx<'inp, E>>) -> PResult<'inp, usize, Cx<'inp, E>> {
    let numbers = number.separated::<Terminator>().collect::<Vec<_>>();
    Ok({ numbers }.parse_input(inp)?.len())
  }
  assert!(matches!(run::<E, _>(list, "1; 2, 3"), Ok(3)));
}

#[test]
fn a_parser_of_a_mark_takes_each_of_its_kinds() {
  fn two<'inp>(inp: &mut Input<'inp, Cx<'inp, E>>) -> PResult<'inp, bool, Cx<'inp, E>> {
    punct::<Terminator, _>().parse_input(inp)?;
    let second = punct::<Terminator, _>().try_parse_input(inp)?;
    Ok(matches!(second, ParseAttempt::Accept(_)))
  }
  assert!(matches!(run::<E, _>(two, ", ;"), Ok(true)));
  assert!(matches!(
    first(",").expect_punct::<Terminator>(),
    Ok(Spanned {
      data: Token::Comma,
      ..
    })
  ));
}

// ── A pair whose marks are each one of two ──────────────────────────────────

/// `(` or `[`, and `)` or `]`.
struct Round;
struct Open;
struct Close;

macro_rules! either {
  ($mark:ident, $one:ident, $other:ident) => {
    impl<'inp> Punct<'inp, Token> for $mark {
      type At<S, Lang: ?Sized> = S;

      fn name() -> CowStr {
        CowStr::from_static(stringify!($mark))
      }

      fn kind() -> TokenKind {
        TokenKind::$one
      }

      fn eval(kind: &TokenKind) -> bool {
        matches!(kind, TokenKind::$one | TokenKind::$other)
      }

      fn at<S, Lang: ?Sized>(span: S) -> S {
        span
      }
    }
  };
}

either!(Open, LParen, LBracket);
either!(Close, RParen, RBracket);

impl<'inp> Pair<'inp, Token> for Round {
  type Open = Open;
  type Close = Close;

  const KIND: DelimiterKind = DelimiterKind::Custom("round");

  fn name() -> CowStr {
    CowStr::from_static("round")
  }

  fn unexpected_open_token<S, Lang: ?Sized>(
    token: Spanned<Token, S>,
  ) -> tokora::error::UnexpectedToken<'inp, Token, TokenKind, S, Lang> {
    let (span, token) = token.into_components();
    tokora::error::UnexpectedToken::expected_one_of(span, &[TokenKind::LParen, TokenKind::LBracket])
      .with_found(token)
  }

  fn unexpected_close_token<S, Lang: ?Sized>(
    token: Spanned<Token, S>,
  ) -> tokora::error::UnexpectedToken<'inp, Token, TokenKind, S, Lang> {
    let (span, token) = token.into_components();
    tokora::error::UnexpectedToken::expected_one_of(span, &[TokenKind::RParen, TokenKind::RBracket])
      .with_found(token)
  }
}

/// What was expected where the pair was wrong.
#[derive(Debug, PartialEq)]
struct Wanted(Vec<TokenKind>);

impl From<()> for Wanted {
  fn from((): ()) -> Self {
    Wanted(Vec::new())
  }
}

impl<'a, S, Lang: ?Sized> From<tokora::error::UnexpectedToken<'a, Token, TokenKind, S, Lang>>
  for Wanted
{
  fn from(e: tokora::error::UnexpectedToken<'a, Token, TokenKind, S, Lang>) -> Self {
    Wanted(match e.expected() {
      Some(Expected::One(kind)) => vec![*kind],
      Some(Expected::OneOf(kinds)) => kinds.iter().copied().collect(),
      _ => Vec::new(),
    })
  }
}

impl<Hint, O, Lang: ?Sized, Set: Clone + 'static> From<UnexpectedEnd<Hint, O, Lang, Set>>
  for Wanted
{
  fn from(_: UnexpectedEnd<Hint, O, Lang, Set>) -> Self {
    Wanted(Vec::new())
  }
}

impl<D, S, Lang: ?Sized> From<Unclosed<D, S, Lang>> for Wanted {
  fn from(_: Unclosed<D, S, Lang>) -> Self {
    Wanted(Vec::new())
  }
}

impl<S, Lang: ?Sized> From<FullContainer<S, Lang>> for Wanted {
  fn from(_: FullContainer<S, Lang>) -> Self {
    Wanted(Vec::new())
  }
}

fn digit<'inp>(
  inp: &mut Input<'inp, Cx<'inp, Wanted>>,
) -> PResult<'inp, ParseAttempt<Token>, Cx<'inp, Wanted>> {
  try_expect(|t: &Token| matches!(t, Token::Num(_))).try_parse_input(inp)
}

fn inside<'inp>(inp: &mut Input<'inp, Cx<'inp, Wanted>>) -> PResult<'inp, (), Cx<'inp, Wanted>> {
  digit(inp).map(drop)
}

/// The pair's own marks, and its own errors, in the combinator and in a repetition.
#[test]
fn a_pair_of_two_kinds_encloses() {
  fn alone<'inp>(inp: &mut Input<'inp, Cx<'inp, Wanted>>) -> PResult<'inp, (), Cx<'inp, Wanted>> {
    let _ = inside.delimited::<Round>().parse_input(inp)?;
    Ok(())
  }
  fn tried<'inp>(inp: &mut Input<'inp, Cx<'inp, Wanted>>) -> PResult<'inp, (), Cx<'inp, Wanted>> {
    let _ = inside.try_delimited::<Round>().parse_input(inp)?;
    Ok(())
  }
  fn many<'inp>(inp: &mut Input<'inp, Cx<'inp, Wanted>>) -> PResult<'inp, (), Cx<'inp, Wanted>> {
    let _ = digit
      .repeated()
      .delimited::<Round>()
      .collect::<Vec<_>>()
      .parse_input(inp)?;
    Ok(())
  }

  for grammar in [alone, tried, many] {
    assert_eq!(run(grammar, "(1]"), Ok::<_, Wanted>(()));
    assert_eq!(run(grammar, "[1)"), Ok::<_, Wanted>(()));
    // A token that stands where the pair has to close: the pair's own error.
    assert_eq!(
      run(grammar, "(1}"),
      Err(Wanted(vec![TokenKind::RParen, TokenKind::RBracket]))
    );
  }
  for grammar in [alone, many] {
    // And where it has to open.
    assert_eq!(
      run(grammar, "{1)"),
      Err(Wanted(vec![TokenKind::LParen, TokenKind::LBracket]))
    );
  }
}
