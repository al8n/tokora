//! Today's `punct_branded_lang` tests over the next layer: the ready marks separate the items of a
//! list in a grammar of a language of its own.

use tokora::{next::punct::Punct, punct::Comma};

use crate::support::*;

/// A language of its own.
struct TestLang;

#[derive(Debug)]
struct BE;

impl From<()> for BE {
  fn from(_: ()) -> Self {
    BE
  }
}

impl<'a, T, Kind: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, Kind, S, Lang>> for BE {
  fn from(_: UnexpectedToken<'a, T, Kind, S, Lang>) -> Self {
    BE
  }
}

impl<'a, Kind: Clone, O, At: Position, Lang: ?Sized> From<MissingSeparator<'a, Kind, O, At, Lang>>
  for BE
{
  fn from(_: MissingSeparator<'a, Kind, O, At, Lang>) -> Self {
    BE
  }
}

impl<'a, T, Kind: Clone, S, At: Edge, Lang: ?Sized>
  From<tokora::next::problem::UnexpectedSeparator<'a, T, Kind, S, At, Lang>> for BE
{
  fn from(_: tokora::next::problem::UnexpectedSeparator<'a, T, Kind, S, At, Lang>) -> Self {
    BE
  }
}

impl<O, Lang: ?Sized> From<MissingSyntax<O, Lang>> for BE {
  fn from(_: MissingSyntax<O, Lang>) -> Self {
    BE
  }
}

type BrandedCtx<'inp> = ParserContext<'inp, TestLexer<'inp>, BE, Silent, TestLang>;

fn assert_punct<'inp, P: Punct<'inp, Token>>() {}

#[test]
fn a_marker_is_a_punctuator_at_its_own_lang() {
  assert_punct::<Comma<(), (), TestLang>>();
  assert_punct::<Comma>();
}

fn parse_num<'inp>(
  inp: &mut Input<'inp, BrandedCtx<'inp>>,
) -> PResult<'inp, i64, BrandedCtx<'inp>> {
  match inp.next()? {
    None => Err(Failure::Error(BE)),
    Some(tok) => match tok.into_data() {
      Token::Num(n) => Ok(n),
      _ => Err(Failure::Error(BE)),
    },
  }
}

fn decide_num<'inp>(
  ahead: &mut Ahead<'_, 'inp, BrandedCtx<'inp>>,
) -> PResult<'inp, Action, BrandedCtx<'inp>> {
  Ok(if ahead.next()? == Some(TokenKind::Num) {
    Action::Continue
  } else {
    Action::Stop
  })
}

fn run_branded(src: &str) -> Result<Vec<i64>, BE> {
  let mut inp = Input::<BrandedCtx<'_>>::new(src, Silent);
  parse_num
    .separated_by_comma_while(decide_num)
    .allow_leading()
    .collect()
    .parse_input(&mut inp)
    .map_err(|failure| failure.error().expect("no stop"))
}

#[test]
fn fluent_separated_by_comma_runs_at_a_branded_lang() {
  assert_eq!(run_branded("1,2,3+").unwrap(), vec![1, 2, 3]);
}

#[test]
fn fluent_separated_by_comma_honours_allow_leading_at_a_branded_lang() {
  assert_eq!(run_branded(",1,2+").unwrap(), vec![1, 2]);
}
