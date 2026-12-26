//! Today's `delim_branded_lang` tests over the next layer: the ready pairs work in a grammar of a
//! language of its own, and the marks that come out are that language's.
//!
//! A pair of the next layer is not tied to a language, so it is a pair at each one: the mark takes
//! the language of the parse.

use tokora::punct::Bracket;

use crate::support::*;

/// A language of its own.
struct TestLang;

#[derive(Debug, PartialEq)]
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

impl<O, Lang: ?Sized, Set: Clone + 'static> From<UnexpectedEot<O, Lang, Set>> for BE {
  fn from(_: UnexpectedEot<O, Lang, Set>) -> Self {
    BE
  }
}

impl<S, Lang: ?Sized> From<TooFew<S, Lang>> for BE {
  fn from(_: TooFew<S, Lang>) -> Self {
    BE
  }
}

impl<D, S, Lang: ?Sized> From<tokora::error::Unclosed<D, S, Lang>> for BE {
  fn from(_: tokora::error::Unclosed<D, S, Lang>) -> Self {
    BE
  }
}

type BrandedCtx<'inp> = FatalContext<'inp, TestLexer<'inp>, BE, TestLang>;

fn assert_pair<'inp, D: Pair<'inp, Token>>() {}

#[test]
fn a_pair_is_a_delimiter_at_its_own_lang() {
  assert_pair::<Bracket<(), (), TestLang>>();
  assert_pair::<Bracket>();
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

fn try_num<'inp>(
  inp: &mut Input<'inp, BrandedCtx<'inp>>,
) -> PResult<'inp, ParseAttempt<i64>, BrandedCtx<'inp>> {
  inp
    .try_expect(|t| matches!(t.data(), Token::Num(_)))
    .map(|opt| match opt {
      None => ParseAttempt::Decline,
      Some(tok) => ParseAttempt::Accept(match tok.into_data() {
        Token::Num(n) => n,
        _ => unreachable!(),
      }),
    })
}

fn run<'inp, P: ParseInput<'inp, BrandedCtx<'inp>>>(
  mut parser: P,
  src: &'inp str,
) -> Result<P::Output, BE> {
  parser
    .parse_input(&mut Input::<BrandedCtx<'inp>>::new(src, Fatal))
    .map_err(|failure| failure.error().expect("no stop"))
}

#[test]
fn fluent_delimited_by_brackets_runs_at_a_branded_lang() {
  let parse = |src| run(parse_num.delimited::<Bracket>(), src).map(|delimited| *delimited.data());
  assert_eq!(parse("[1]"), Ok(1));
  // The closer never arrives: the pair's `Unclosed`.
  assert_eq!(parse("[1"), Err(BE));
}

#[test]
fn fluent_try_delimited_by_brackets_runs_at_a_branded_lang() {
  let parse = |src| {
    run(try_brackets(parse_num), src).and_then(|found| match found {
      Some(delimited) => Ok(*delimited.data()),
      None => Err(BE),
    })
  };
  assert_eq!(parse("[1]"), Ok(1));
  // No opening mark: the attempt declines.
  assert_eq!(parse("1"), Err(BE));
}

#[test]
fn fluent_repeated_delimited_by_brackets_runs_at_a_branded_lang() {
  let list = try_num
    .repeated()
    .delimited_by_brackets()
    .collect::<Vec<_>>();
  assert_eq!(run(list, "[1 2 3]"), Ok(vec![1, 2, 3]));
}

#[test]
fn fluent_at_least_delimited_by_brackets_runs_at_a_branded_lang() {
  let list = try_num
    .repeated()
    .at_least(1)
    .delimited_by_brackets()
    .collect::<Vec<_>>();
  assert_eq!(run(list, "[1 2]"), Ok(vec![1, 2]));
}
