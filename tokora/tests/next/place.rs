//! Where a parser stood: `spanned`, `sliced`, `located` and `spanning`, from the first token that is
//! taken to the end of the last. The cases and their numbers are those of today's `*_trimmed` forms.

use crate::support::*;
use tokora::next::{alloc::NewIn, memory::Memory};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fail {
  Lex,
  Grammar,
}

impl From<()> for Fail {
  fn from(_: ()) -> Self {
    Self::Lex
  }
}

type Strict<'inp, M> = ParserContext<'inp, TestLexer<'inp>, Fail, Fatal, (), DefaultAlloc, M>;
type Lenient<'inp, M> =
  ParserContext<'inp, TestLexer<'inp>, Fail, Verbose<Fail>, (), DefaultAlloc, M>;
type One<'inp> = Ring<Slot<'inp, TestLexer<'inp>>, 1>;
type Many<'inp> = Heap<Slot<'inp, TestLexer<'inp>>>;

/// One identifier.
fn word<'inp, Ctx: TestCx<'inp, Fail>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, (), Ctx> {
  match inp.next()? {
    Some(token) if token.data == Token::Ident => Ok(()),
    _ => Err(Fail::Grammar.into()),
  }
}

/// One identifier and an optional `;`: without one, this looks past its own last token.
fn word_opt_semi<'inp, Ctx: TestCx<'inp, Fail>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, (), Ctx> {
  word(inp)?;
  inp.eat(TokenKind::Semi).map(drop)
}

/// Takes nothing, and reads nothing.
fn nothing<'inp, Ctx: TestCx<'inp, Fail>>(_: &mut Input<'inp, Ctx>) -> PResult<'inp, (), Ctx> {
  Ok(())
}

/// Reaches three words far, gives them back, and is content with one.
fn reach_then_settle<'inp, Ctx: TestCx<'inp, Fail>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, (), Ctx> {
  let mut branch = inp.begin();
  word(&mut branch)?;
  word(&mut branch)?;
  word(&mut branch)?;
  branch.rollback();
  word_opt_semi(inp)
}

fn pair<'inp, Ctx: TestCx<'inp, Fail>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, (SimpleSpan, SimpleSpan), Ctx> {
  let first = word.spanned().parse_input(inp)?.span;
  Ok((first, word_opt_semi.spanned().parse_input(inp)?.span))
}

/// The span and the text of `parser` behind `skip` tokens of `src`, once for each form, and with each
/// memory. They have to agree.
macro_rules! place {
  ($src:expr, $skip:expr, $parser:expr) => {{
    fn with<'inp, M>(src: &'inp str) -> Result<(SimpleSpan, &'inp str), Failure<Fail>>
    where
      M: Memory<Slot<'inp, TestLexer<'inp>>> + NewIn<DefaultAlloc> + 'inp,
    {
      let new = || {
        let mut inp = Input::<Strict<'inp, M>>::new(src, Fatal);
        for _ in 0..$skip {
          inp.next().expect("a token to skip");
        }
        inp
      };
      let located = $parser.located().parse_input(&mut new())?;
      let place = (located.span(), located.slice());
      assert_eq!($parser.spanned().parse_input(&mut new())?.span, place.0);
      assert_eq!($parser.sliced().parse_input(&mut new())?.slice(), place.1);
      assert_eq!(new().spanning($parser)?.span, place.0);
      Ok(place)
    }
    let place = with::<Many<'_>>($src);
    assert_eq!(with::<One<'_>>($src), place, "a memory of one");
    assert_eq!(with::<()>($src), place, "no memory");
    place
  }};
}

fn at(start: usize, end: usize) -> SimpleSpan {
  SimpleSpan::new(start, end)
}

#[test]
fn a_look_past_the_last_token_is_outside() {
  assert_eq!(place!("a   b", 0, word_opt_semi), Ok((at(0, 1), "a")));
}

#[test]
fn blanks_in_front_are_outside() {
  assert_eq!(place!("a   b", 1, word), Ok((at(4, 5), "b")));
  assert_eq!(place!("+a+", 1, word_opt_semi), Ok((at(1, 2), "a")));
}

#[test]
fn one_that_takes_nothing_stands_at_the_next_token() {
  assert_eq!(place!("a   b", 1, nothing), Ok((at(4, 4), "")));
}

#[test]
fn one_that_takes_nothing_at_the_end_stands_behind_the_last_token() {
  assert_eq!(place!("a   ", 1, nothing), Ok((at(1, 1), "")));
}

#[test]
fn nested_places_are_each_their_own() {
  let mut inp = Input::<Strict<'_, Many<'_>>>::new(" a  b  c", Fatal);
  let outer = pair.spanned().parse_input(&mut inp).expect("two words");
  assert_eq!((outer.span, outer.data), (at(1, 5), (at(1, 2), at(4, 5))));
}

#[test]
fn a_reach_that_is_given_back_is_outside() {
  assert_eq!(place!("a b c d", 0, reach_then_settle), Ok((at(0, 1), "a")));
}

#[test]
fn a_token_that_was_declined_is_the_start() {
  let mut inp = Input::<Strict<'_, ()>>::new("a   b", Fatal);
  inp.next().expect("`a`");
  let declined = inp.try_expect(|token| *token.data == Token::Semi);
  assert_eq!(declined, Ok(None));
  assert_eq!(word.spanned().parse_input(&mut inp).unwrap().span, at(4, 5));
}

/// An error of the lexer at the start ends a parser that reads there. One that reads nothing has not met
/// it, with a place or without: whoever reads next does.
#[test]
fn an_error_of_the_lexer_at_the_start() {
  assert_eq!(place!("@ a", 0, word), Err(Failure::Error(Fail::Lex)));
  assert_eq!(place!("@ a", 0, nothing), Ok((at(0, 0), "")));
  let mut inp = Input::<Strict<'_, ()>>::new("@ a", Fatal);
  assert_eq!(nothing(&mut inp), Ok(()));
  assert_eq!(
    nothing.spanned().parse_input(&mut inp).unwrap().span,
    at(0, 0)
  );
  assert_eq!(word(&mut inp), Err(Failure::Error(Fail::Lex)));
  assert!(word(&mut inp).is_ok(), "it is met once");
}

#[test]
fn an_error_of_the_lexer_that_is_told_is_told_once() {
  fn told<'inp, M>(src: &'inp str)
  where
    M: Memory<Slot<'inp, TestLexer<'inp>>> + NewIn<DefaultAlloc> + 'inp,
  {
    let mut inp = Input::<Lenient<'inp, M>>::new(src, Verbose::new());
    assert_eq!(word.spanned().parse_input(&mut inp).unwrap().span, at(2, 3));
    assert_eq!(inp.emitter().errors().count(), 1);
    let mut inp = Input::<Lenient<'inp, M>>::new(src, Verbose::new());
    assert_eq!(
      nothing.spanned().parse_input(&mut inp).unwrap().span,
      at(2, 2)
    );
    assert_eq!(inp.emitter().errors().count(), 1);
  }
  told::<()>("@ a");
  told::<Many<'_>>("@ a");
}

#[test]
fn a_token_that_is_held_back_is_no_start() {
  let limits = Limits::DEFAULT.with_is_final(false);
  let new = || Input::<Strict<'_, Many<'_>>>::with("  a", (), Fatal, limits);
  fn place<'inp>(
    inp: &mut Input<'inp, Strict<'inp, Many<'inp>>>,
  ) -> Result<SimpleSpan, Failure<Fail>> {
    Ok(nothing.spanned().parse_input(inp)?.span)
  }
  let stop = Halt::incomplete(0);
  assert_eq!(word(&mut new()), Err(Failure::Halt(stop)));
  // Where the next token begins is not known yet, and a parser that takes none does not ask.
  let mut inp = new();
  assert_eq!(place(&mut inp), Ok(at(0, 0)));
  assert_eq!(word(&mut inp), Err(Failure::Halt(stop)));
  inp = inp.seal();
  assert_eq!(place(&mut inp), Ok(at(2, 2)));
}

#[test]
fn padding_that_is_no_token_is_outside() {
  let mut inp = Input::<Strict<'_, Many<'_>>>::new("a  ", Fatal);
  let padded = word.padded().spanned().parse_input(&mut inp).unwrap();
  assert_eq!(padded.span, at(0, 1));
}

#[test]
fn the_same_by_hand() {
  let mut inp = Input::<Strict<'_, Many<'_>>>::new("a   b   c", Fatal);
  inp.next().expect("`a`");
  let start = inp.here().expect("`b`");
  assert_eq!(
    (start, inp.since(start), inp.text_since(&start)),
    (4, at(4, 4), "")
  );
  word_opt_semi(&mut inp).expect("`b`");
  assert_eq!((inp.since(start), inp.text_since(&start)), (at(4, 5), "b"));
}
