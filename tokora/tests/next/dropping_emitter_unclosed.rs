//! Today's `dropping_emitter_unclosed` tests over the next layer. Today's per-class emitter
//! capabilities are one door, [`Emitter::problem`], and a parser asks the grammar's error for a
//! conversion from each problem that it can meet, whatever the emitter does with it.

use tokora::{
  delimiter::DelimiterKind,
  error::{MissingToken, Unclosed},
  next::problem::{Leading, Problem, Trailing, UnexpectedSeparator},
};

use tokora::next::emitter::Ending;

use crate::support::*;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Opaque;

impl From<()> for Opaque {
  fn from(_: ()) -> Self {
    Opaque
  }
}

impl<'a, T, Kind: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, Kind, S, Lang>> for Opaque {
  fn from(_: UnexpectedToken<'a, T, Kind, S, Lang>) -> Self {
    Opaque
  }
}

impl<O, Lang: ?Sized, Set: Clone + 'static> From<UnexpectedEot<O, Lang, Set>> for Opaque {
  fn from(_: UnexpectedEot<O, Lang, Set>) -> Self {
    Opaque
  }
}

impl<D, S, Lang: ?Sized> From<Unclosed<D, S, Lang>> for Opaque {
  fn from(_: Unclosed<D, S, Lang>) -> Self {
    Opaque
  }
}

type SilentCx<'inp> = ParserContext<'inp, TestLexer<'inp>, Opaque, Silent>;

fn unclosed_paren() -> Unclosed<(), SimpleSpan> {
  Unclosed::of(
    SimpleSpan::new(0usize, 1usize),
    DelimiterKind::Custom("paren"),
    CowStr::from_static("("),
  )
}

fn tell<'inp, M, E, P>(emitter: &mut M, problem: P) -> bool
where
  M: Emitter<'inp, TestLexer<'inp>, E>,
  P: Problem<'inp, TestLexer<'inp>>,
  E: From<P>,
{
  emitter
    .problem(SimpleSpan::new(0usize, 1usize), problem)
    .is_ok()
}

#[test]
fn silent_over_an_opaque_error_calls_its_own_no_op() {
  assert!(tell::<_, Opaque, _>(&mut Silent, unclosed_paren()));
}

/// Every problem of a delimited list goes through the one door.
#[test]
fn the_bundle_driver_runs_under_the_dropping_emitter() {
  let span = SimpleSpan::new(0usize, 1usize);
  let token =
    || UnexpectedToken::<Token, TokenKind, SimpleSpan>::expected_one(span, TokenKind::Num);
  let comma = || CowStr::from_static(",");
  let silent = &mut Silent;
  assert!(tell::<_, (), _>(silent, token()));
  assert!(tell::<_, (), _>(silent, FullContainer::new(span, 4, 4)));
  assert!(tell::<_, (), _>(silent, TooFew::new(span, 2, 1)));
  assert!(tell::<_, (), _>(
    silent,
    MissingSyntax::<usize>::new(0usize)
  ));
  let leading = UnexpectedSeparator::<_, _, _, Leading>::new(comma(), token());
  assert!(tell::<_, (), _>(silent, leading));
  let trailing = UnexpectedSeparator::<_, _, _, Trailing>::new(comma(), token());
  assert!(tell::<_, (), _>(silent, trailing));
  let missing = MissingSeparator::<TokenKind>::new(comma(), MissingToken::new(0usize));
  assert!(tell::<_, (), _>(silent, missing));
  assert!(tell::<_, (), _>(silent, unclosed_paren()));
}

fn try_num<'inp, C: TestCx<'inp, Opaque>>(
  inp: &mut Input<'inp, C>,
) -> PResult<'inp, ParseAttempt<i64>, C> {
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

fn bracketed_numbers(src: &str) -> Result<Vec<i64>, Failure<Opaque>> {
  let mut list = try_num
    .repeated()
    .delimited_by_brackets()
    .collect::<Vec<_>>();
  list.parse_input(&mut Input::<SilentCx<'_>>::new(src, Silent))
}

#[test]
fn a_delimited_driver_runs_under_the_dropping_emitter() {
  assert_eq!(bracketed_numbers("[1 2 3]"), Ok(vec![1, 2, 3]));
}

#[test]
fn the_dropping_emitter_absorbs_an_unclosed_list() {
  assert_eq!(bracketed_numbers("[1 2 3"), Ok(vec![1, 2, 3]));
}

#[test]
fn fatal_over_a_converting_error_still_fails_fast() {
  let out = <Fatal as Emitter<'_, TestLexer<'_>, Opaque>>::problem(
    &mut Fatal,
    SimpleSpan::new(0usize, 1usize),
    unclosed_paren(),
  );
  assert!(matches!(out, Err(Ending::Error(Opaque))));
}

#[test]
fn verbose_over_a_converting_error_still_records() {
  let mut emitter = Verbose::<Opaque>::new();
  assert!(tell(&mut emitter, unclosed_paren()));
  assert_eq!(emitter.errors().count(), 1);
}
