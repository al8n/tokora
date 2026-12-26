//! Every macro that tokora exports, and the types that a grammar has to name, in a crate that depends on
//! tokora alone.

use core::fmt;

use tokora::{
  FatalContext, Input, PResult, ParseAttempt, ScanLookahead, Token,
  lexer::LogosLexer,
  logos::{self, Logos},
  problem::{UnexpectedEndOf, UnexpectedTokenOf},
};

tokora::keyword! {
  (If, "IF", "if"),
}

tokora::punctuator! {
  (PipeArrow, "PIPE_ARROW", "|>"),
}

tokora::syntax_kinds! {
  /// What stands in a tree.
  pub enum Syntax {
    /// All of it.
    Root,
    /// A number.
    Number,
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Logos)]
#[logos(crate = logos, skip " ")]
#[allow(missing_docs)]
pub enum Tok {
  #[token("if")]
  If,
  #[token("|>")]
  Arrow,
  #[regex("[0-9]")]
  Digit,
}

impl fmt::Display for Tok {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::Debug::fmt(self, f)
  }
}

impl From<If> for Tok {
  fn from(_: If) -> Self {
    Self::If
  }
}

impl From<PipeArrow> for Tok {
  fn from(_: PipeArrow) -> Self {
    Self::Arrow
  }
}

impl Token<'_> for Tok {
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

/// Something is wrong.
#[derive(Debug, PartialEq, Eq)]
pub struct Wrong;

impl From<()> for Wrong {
  fn from((): ()) -> Self {
    Self
  }
}

impl<'a> From<UnexpectedTokenOf<'a, Cx<'a>>> for Wrong {
  fn from(_: UnexpectedTokenOf<'a, Cx<'a>>) -> Self {
    Self
  }
}

impl<'a> From<UnexpectedEndOf<'a, Cx<'a>>> for Wrong {
  fn from(_: UnexpectedEndOf<'a, Cx<'a>>) -> Self {
    Self
  }
}

/// The context of this grammar.
pub type Cx<'a> = FatalContext<'a, LogosLexer<'a, Tok>, Wrong>;

/// `if` and a digit, or nothing of it.
pub fn condition<'a>(
  inp: &mut Input<'a, Cx<'a>>,
) -> PResult<'a, ParseAttempt<&'static str>, Cx<'a>> {
  let word = tokora::attempt!(tokora::try_select!(inp, {
    Tok::If => (_, Tok::If) => If::<()>::raw(),
  }));
  tokora::select!(inp, { Tok::Digit => (_, _) => () })?;
  Ok(ParseAttempt::Accept(word))
}

#[cfg(test)]
mod tests {
  use super::*;
  use tokora::{
    Ahead, Fatal, ParseInput,
    combinator::{just, punct},
    parse::{ArrayBranch, ParseChoice},
  };

  #[test]
  fn what_the_macros_make_works() {
    let mut inp = Input::<Cx<'_>>::new("if 1 |> 2", Fatal);
    assert_eq!(condition(&mut inp), Ok(ParseAttempt::Accept("if")));
    assert!(punct::<PipeArrow, _>().parse_input(&mut inp).is_ok());
    assert_eq!(condition(&mut inp), Ok(ParseAttempt::Decline));
    assert_eq!(Syntax::from_raw(1), Some(Syntax::Number));
  }

  #[test]
  fn a_function_says_which_parser_of_an_array() {
    fn which<'a>(ahead: &mut Ahead<'_, 'a, Cx<'a>>) -> PResult<'a, ArrayBranch<2>, Cx<'a>> {
      let number = if ahead.next()? == Some(Tok::If) { 1 } else { 2 };
      Ok(ArrayBranch::new(number).expect("one of the two"))
    }
    let mut inp = Input::<Cx<'_>>::new("1 if", Fatal);
    let mut either = [just(Tok::If), just(Tok::Digit)].peek_then_choice(which);
    assert!(either.parse_input(&mut inp).is_ok());
    assert!(either.parse_input(&mut inp).is_ok());
    assert_eq!(inp.is_end(), Ok(true));
  }
}
