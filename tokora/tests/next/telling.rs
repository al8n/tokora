#![cfg(feature = "combinators")]

//! Who may tell something and move nothing: a decision about what it sees, and a helper that is lent
//! a view of what was parsed.

use crate::support::*;
use tokora::next::Parser;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Said(&'static str);

impl From<()> for Said {
  fn from((): ()) -> Self {
    Self("the lexer refuses it")
  }
}

impl<'a> From<UnexpectedTokenOf<'a, Cx<'a>>> for Said {
  fn from(_: UnexpectedTokenOf<'a, Cx<'a>>) -> Self {
    Self("unexpected")
  }
}

type Cx<'inp> = ParserContext<'inp, TestLexer<'inp>, Said, Verbose<Said>>;
type In<'inp> = Input<'inp, Cx<'inp>>;

fn token<'inp>(inp: &mut In<'inp>) -> PResult<'inp, Option<Token>, Cx<'inp>> {
  Ok(inp.next()?.map(|token| token.data))
}

/// Looks at two tokens. Two `;` are warned of, and a `,` is wrong and ends it.
fn decide<'inp>(ahead: &mut Ahead<'_, 'inp, Cx<'inp>>) -> PResult<'inp, Action, Cx<'inp>> {
  let Some(first) = ahead.head()?.map(|head| (head.kind(), head.span())) else {
    return Ok(Action::Stop);
  };
  ahead.next()?;
  let second = ahead.head()?.map(|head| (head.kind(), head.span()));
  match (first.0, second) {
    (TokenKind::Semi, Some((TokenKind::Semi, span))) => {
      ahead.warn(span, Said("an empty statement"))?;
      Ok(Action::Continue)
    }
    (TokenKind::Comma, _) => {
      ahead.problem(first.1, UnexpectedToken::of(first.1))?;
      ahead.emit(first.1, Said("a comma ends it"))?;
      Ok(Action::Stop)
    }
    _ => Ok(Action::Continue),
  }
}

/// A decision tells of what it sees, and takes none of it. That is told also where the repetition
/// ends with it.
#[test]
fn a_decision_tells_what_it_sees() {
  let (out, told) = Parser::new(token.repeated_while(decide).collect::<Vec<_>>())
    .with_emitter(Verbose::new())
    .run("1 ;; 2 ,");
  let taken = [Token::Num(1), Token::Semi, Token::Semi, Token::Num(2)];
  assert_eq!(out, Ok(taken.map(Some).to_vec()));
  let warned: Vec<_> = told.warnings().map(|(span, _)| *span).collect();
  assert_eq!(warned, [SimpleSpan::new(3, 4)]);
  let errors: Vec<_> = told.errors().map(|(_, error)| error).collect();
  assert_eq!(errors, [&Said("unexpected"), &Said("a comma ends it")]);
}

/// Told that a sum is written with blanks in it.
fn check<'inp>(state: &mut ParseState<'_, 'inp, Cx<'inp>>) -> PResult<'inp, (), Cx<'inp>> {
  if state.text().contains(' ') {
    state.warn(state.span(), Said("blanks"))?;
  }
  Ok(())
}

/// A helper is lent the view of what was parsed, by a function and by `map_with` alike.
#[test]
fn a_helper_reads_and_tells_and_moves_nothing() {
  let sum = |inp: &mut In<'_>| {
    let start = inp.here()?;
    inp.skip_while(|token| *token.data != Token::Semi)?;
    check(&mut inp.parse_state(start))?;
    inp.eat(TokenKind::Semi).map(|semi| semi.is_some())
  };
  let two = sum.then(sum.map_with(|out, mut state| {
    let _ = check(&mut state);
    out
  }));
  let (out, told) = Parser::new(two)
    .with_emitter(Verbose::new())
    .run("1+2; 3 + 4 ;");
  assert_eq!(out, Ok((true, true)));
  let spans: Vec<_> = told.warnings().map(|(span, _)| *span).collect();
  assert_eq!(spans, [SimpleSpan::new(5, 10), SimpleSpan::new(5, 12)]);
}
