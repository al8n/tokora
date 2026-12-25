//! Today's `trimmed_span` tests. A span, a slice and a place of the next layer are what today's
//! trimmed ones are: from the first token that was taken to the end of the last. The lines of those
//! tests that showed the other rule, a span closed where a look stood, have nothing to show: that
//! rule is gone.

use std::{cell::RefCell, rc::Rc};

use tokora::next::Answer;

use tokora::next::emitter::Ending;

use crate::support::*;

/// What a parse here fails with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fail {
  /// The lexer refused the bytes at this span.
  Lex(SimpleSpan),
  /// A production refused what it found, or found nothing.
  Grammar,
  /// A source that may go on ran out where it stands.
  Incomplete,
}

/// Ends the parse at each diagnostic. A lexer error carries the lexeme's span.
struct Strict;

impl<'inp> Emitter<'inp, TestLexer<'inp>, Fail> for Strict {
  type Mark = ();

  fn mark(&mut self) {}

  fn rewind(&mut self, _: &usize, (): ()) {}

  fn error(&mut self, _: SimpleSpan, error: Fail) -> Answer<Fail> {
    Err(Ending::Error(error))
  }

  fn lexer_error(&mut self, span: SimpleSpan, (): ()) -> Answer<Fail> {
    Err(Ending::Error(Fail::Lex(span)))
  }
}

/// Records each lexer error's span and goes on.
struct Lenient(Rc<RefCell<Vec<SimpleSpan>>>);

impl<'inp> Emitter<'inp, TestLexer<'inp>, Fail> for Lenient {
  type Mark = ();

  fn mark(&mut self) {}

  fn rewind(&mut self, _: &usize, (): ()) {}

  fn error(&mut self, _: SimpleSpan, error: Fail) -> Answer<Fail> {
    Err(Ending::Error(error))
  }

  fn lexer_error(&mut self, span: SimpleSpan, (): ()) -> Answer<Fail> {
    self.0.borrow_mut().push(span);
    Ok(())
  }
}

/// The memory that keeps what it can. The other one these tests run, `()`, keeps nothing.
type Retaining<'inp> = tokora::next::DefaultMemory<'inp, TestLexer<'inp>, DefaultAlloc>;

type StrictCx<'inp, W> = ParserContext<'inp, TestLexer<'inp>, Fail, Strict, (), DefaultAlloc, W>;
type LenientCx<'inp, W> = ParserContext<'inp, TestLexer<'inp>, Fail, Lenient, (), DefaultAlloc, W>;

fn failed(failure: Failure<Fail>) -> Fail {
  match failure {
    Failure::Error(error) => error,
    Failure::Halt(Halt::Incomplete { .. }) => Fail::Incomplete,
    Failure::Halt(halt) => panic!("{halt}"),
  }
}

fn run_over<'inp, W, O>(
  src: &'inp str,
  f: impl FnOnce(&mut Input<'inp, StrictCx<'inp, W>>) -> PResult<'inp, O, StrictCx<'inp, W>>,
) -> Result<O, Fail>
where
  StrictCx<'inp, W>:
    Context<'inp, Lexer = TestLexer<'inp>, Error = Fail, Emitter = Strict, Alloc = DefaultAlloc>,
{
  f(&mut Input::<StrictCx<'inp, W>>::new(src, Strict)).map_err(failed)
}

/// Over [`Lenient`]: what `f` gives, and the spans of the lexer errors it was told.
fn run_lenient<'inp, W, O>(
  src: &'inp str,
  f: impl FnOnce(&mut Input<'inp, LenientCx<'inp, W>>) -> PResult<'inp, O, LenientCx<'inp, W>>,
) -> (Result<O, Fail>, Vec<SimpleSpan>)
where
  LenientCx<'inp, W>:
    Context<'inp, Lexer = TestLexer<'inp>, Error = Fail, Emitter = Lenient, Alloc = DefaultAlloc>,
{
  let log = Rc::new(RefCell::new(Vec::new()));
  let out = f(&mut Input::<LenientCx<'inp, W>>::new(
    src,
    Lenient(Rc::clone(&log)),
  ));
  (out.map_err(failed), log.take())
}

/// Over a source that may go on, unless `is_final`.
fn run_partial<'inp, O>(
  src: &'inp str,
  is_final: bool,
  f: impl FnOnce(
    &mut Input<'inp, StrictCx<'inp, Retaining<'inp>>>,
  ) -> PResult<'inp, O, StrictCx<'inp, Retaining<'inp>>>,
) -> Result<O, Fail> {
  let mut limits = Limits::DEFAULT;
  limits.is_final = is_final;
  let mut inp =
    Input::<StrictCx<'inp, Retaining<'inp>>>::with(src, Default::default(), Strict, limits);
  f(&mut inp).map_err(failed)
}

/// One identifier.
fn word<'inp, C: TestCx<'inp, Fail>>(inp: &mut Input<'inp, C>) -> PResult<'inp, (), C> {
  match inp.next()? {
    Some(tok) if tok.data == Token::Ident => Ok(()),
    _ => Err(Failure::Error(Fail::Grammar)),
  }
}

/// One identifier and an optional `;`. Deciding on the `;` means looking at the token behind the
/// identifier, so with none this looks past its own last token.
fn word_opt_semi<'inp, C: TestCx<'inp, Fail>>(inp: &mut Input<'inp, C>) -> PResult<'inp, (), C> {
  word(inp)?;
  inp.try_expect(|t| matches!(t.data, Token::Semi))?;
  Ok(())
}

/// Takes nothing.
fn nothing<'inp, C: TestCx<'inp, Fail>>(_: &mut Input<'inp, C>) -> PResult<'inp, (), C> {
  Ok(())
}

/// Reads three identifiers ahead, goes back, and settles for [`word_opt_semi`].
fn reach_then_settle<'inp, C: TestCx<'inp, Fail>>(
  inp: &mut Input<'inp, C>,
) -> PResult<'inp, (), C> {
  let mut txn = inp.begin();
  word(&mut txn)?;
  word(&mut txn)?;
  word(&mut txn)?;
  txn.rollback();
  word_opt_semi(inp)
}

/// Two identifiers, each with a span of its own.
fn pair<'inp, C: TestCx<'inp, Fail>>(
  inp: &mut Input<'inp, C>,
) -> PResult<'inp, (SimpleSpan, SimpleSpan), C> {
  let first = word.spanned().parse_input(inp)?.span;
  let second = word_opt_semi.spanned().parse_input(inp)?.span;
  Ok((first, second))
}

fn span(start: usize, end: usize) -> SimpleSpan {
  SimpleSpan::new(start, end)
}

#[test]
fn a_peek_past_the_last_token_is_outside_the_trimmed_span() {
  let trimmed = run_over::<Retaining<'_>, _>("a   b", |inp| {
    Ok(word_opt_semi.spanned().parse_input(inp)?.span)
  });
  assert_eq!(trimmed, Ok(span(0, 1)));
}

#[test]
fn a_peek_past_the_last_token_is_outside_the_trimmed_slice() {
  let trimmed = run_over::<Retaining<'_>, _>("a   b", |inp| {
    Ok(*word_opt_semi.sliced().parse_input(inp)?.slice_ref())
  });
  assert_eq!(trimmed, Ok("a"));
}

#[test]
fn a_peek_past_the_last_token_is_outside_the_trimmed_location() {
  let trimmed = run_over::<Retaining<'_>, _>("a   b", |inp| {
    let located = word_opt_semi.located().parse_input(inp)?;
    Ok((located.span(), *located.slice_ref()))
  });
  assert_eq!(trimmed, Ok((span(0, 1), "a")));
}

#[test]
fn skipped_bytes_in_front_of_a_cold_entry_are_outside_the_trimmed_span() {
  let trimmed = run_over::<Retaining<'_>, _>("a   b", |inp| {
    inp.next()?;
    Ok(word.spanned().parse_input(inp)?.span)
  });
  assert_eq!(trimmed, Ok(span(4, 5)));
}

#[test]
fn skipped_bytes_in_front_of_a_cold_entry_are_outside_the_trimmed_slice() {
  let trimmed = run_over::<Retaining<'_>, _>("a   b", |inp| {
    inp.next()?;
    Ok(*word.sliced().parse_input(inp)?.slice_ref())
  });
  assert_eq!(trimmed, Ok("b"));
}

#[test]
fn skipped_bytes_in_front_of_a_cold_entry_are_outside_the_trimmed_location() {
  let trimmed = run_over::<Retaining<'_>, _>("a   b", |inp| {
    inp.next()?;
    let located = word.located().parse_input(inp)?;
    Ok((located.span(), *located.slice_ref()))
  });
  assert_eq!(trimmed, Ok((span(4, 5), "b")));
}

#[test]
fn compact_input_measures_the_same_under_both_rules() {
  let spans = run_over::<Retaining<'_>, _>("+a+", |inp| {
    inp.next()?;
    Ok(word_opt_semi.spanned().parse_input(inp)?.span)
  });
  assert_eq!(spans, Ok(span(1, 2)));

  let slices = run_over::<Retaining<'_>, _>("+a+", |inp| {
    inp.next()?;
    Ok(*word_opt_semi.sliced().parse_input(inp)?.slice_ref())
  });
  assert_eq!(slices, Ok("a"));

  let locations = run_over::<Retaining<'_>, _>("+a+", |inp| {
    inp.next()?;
    let located = word_opt_semi.located().parse_input(inp)?;
    Ok((located.span(), *located.slice_ref()))
  });
  assert_eq!(locations, Ok((span(1, 2), "a")));
}

#[test]
fn consuming_nothing_is_the_empty_trimmed_span_at_the_next_token() {
  let at = run_over::<Retaining<'_>, _>("a   b", |inp| {
    inp.next()?;
    Ok(nothing.spanned().parse_input(inp)?.span)
  });
  assert_eq!(at, Ok(span(4, 4)));

  let slice = run_over::<Retaining<'_>, _>("a   b", |inp| {
    inp.next()?;
    Ok(*nothing.sliced().parse_input(inp)?.slice_ref())
  });
  assert_eq!(slice, Ok(""));

  let location = run_over::<Retaining<'_>, _>("a   b", |inp| {
    inp.next()?;
    let located = nothing.located().parse_input(inp)?;
    Ok((located.span(), *located.slice_ref()))
  });
  assert_eq!(location, Ok((span(4, 4), "")));
}

#[test]
fn consuming_nothing_at_end_of_input_is_empty_at_the_committed_position() {
  let at = run_over::<Retaining<'_>, _>("a   ", |inp| {
    inp.next()?;
    Ok(nothing.spanned().parse_input(inp)?.span)
  });
  assert_eq!(at, Ok(span(1, 1)));

  let slice = run_over::<Retaining<'_>, _>("a   ", |inp| {
    inp.next()?;
    Ok(*nothing.sliced().parse_input(inp)?.slice_ref())
  });
  assert_eq!(slice, Ok(""));
}

#[test]
fn nested_trimmed_spans_are_each_their_own() {
  let out = run_over::<Retaining<'_>, _>(" a  b  c", |inp| {
    let outer = pair.spanned().parse_input(inp)?;
    Ok((outer.span, outer.data))
  });
  assert_eq!(out, Ok((span(1, 5), (span(1, 2), span(4, 5)))));
}

#[test]
fn a_rolled_back_reach_is_outside_the_trimmed_span() {
  let trimmed = run_over::<Retaining<'_>, _>("a b c d", |inp| {
    Ok(reach_then_settle.spanned().parse_input(inp)?.span)
  });
  assert_eq!(trimmed, Ok(span(0, 1)));
}

#[test]
fn a_zero_capacity_cache_takes_the_start_from_the_peeked_token() {
  let trimmed = run_over::<(), _>("a   b", |inp| {
    inp.next()?;
    Ok(word.spanned().parse_input(inp)?.span)
  });
  assert_eq!(trimmed, Ok(span(4, 5)));

  let trimmed = run_over::<(), _>("a   b", |inp| {
    Ok(word_opt_semi.spanned().parse_input(inp)?.span)
  });
  assert_eq!(trimmed, Ok(span(0, 1)));
}

#[test]
fn a_parked_head_is_the_start() {
  let trimmed = run_over::<(), _>("a   b", |inp| {
    inp.next()?;
    let declined = inp.try_expect(|t| matches!(t.data, Token::Semi))?;
    assert!(declined.is_none(), "`b` is not a `;`");
    Ok(word.spanned().parse_input(inp)?.span)
  });
  assert_eq!(trimmed, Ok(span(4, 5)));
}

#[test]
fn a_fatal_lexer_error_at_the_start_is_the_wrapped_parsers_error() {
  let bare = run_over::<Retaining<'_>, _>("@ a", word);
  let wrapped =
    run_over::<Retaining<'_>, _>("@ a", |inp| Ok(word.spanned().parse_input(inp)?.span));
  assert!(matches!(bare, Err(Fail::Lex(_))), "a lexer error: {bare:?}");
  assert_eq!(wrapped.err(), bare.err());
}

#[test]
fn a_fatal_lexer_error_at_the_start_waits_for_a_parser_that_reads() {
  let bare = run_over::<Retaining<'_>, _>("@ a", nothing);
  assert_eq!(bare, Ok(()), "on its own the parser never lexes `@`");

  // With a place it asks for no token either.
  let wrapped =
    run_over::<Retaining<'_>, _>("@ a", |inp| Ok(nothing.spanned().parse_input(inp)?.span));
  assert_eq!(wrapped, Ok(span(0, 0)));

  let behind = run_over::<Retaining<'_>, _>("@ a", |inp| {
    nothing.spanned().parse_input(inp)?;
    word(inp)
  });
  let reading = run_over::<Retaining<'_>, _>("@ a", word);
  assert!(
    matches!(behind, Err(Fail::Lex(_))),
    "a lexer error: {behind:?}"
  );
  assert_eq!(behind.err(), reading.err());
}

#[test]
fn a_lenient_lexer_error_is_emitted_once_and_the_trimmed_span_starts_after_it() {
  let (trimmed, told) =
    run_lenient::<Retaining<'_>, _>("@ a", |inp| Ok(word.spanned().parse_input(inp)?.span));
  assert_eq!(trimmed, Ok(span(2, 3)));
  assert_eq!(told.len(), 1, "one diagnostic: {told:?}");

  let (trimmed, told) =
    run_lenient::<(), _>("@ a", |inp| Ok(word.spanned().parse_input(inp)?.span));
  assert_eq!(trimmed, Ok(span(2, 3)));
  assert_eq!(
    told.len(),
    1,
    "what `()` lexes again is told once: {told:?}"
  );
}

#[test]
fn a_lenient_lexer_error_is_emitted_for_a_parser_that_reads_nothing() {
  let (bare, told) = run_lenient::<Retaining<'_>, _>("@ a", nothing);
  assert_eq!(bare, Ok(()));
  assert!(told.is_empty(), "on its own nothing is lexed: {told:?}");

  let (trimmed, told) =
    run_lenient::<Retaining<'_>, _>("@ a", |inp| Ok(nothing.spanned().parse_input(inp)?.span));
  assert_eq!(trimmed, Ok(span(2, 2)));
  assert_eq!(told.len(), 1, "{told:?}");
}

#[test]
fn a_withheld_head_starts_at_the_committed_position() {
  // The source may go on and `a` is held back: a parser that reads nothing needs no token.
  let open = run_partial("  a", false, |inp| {
    Ok(nothing.spanned().parse_input(inp)?.span)
  });
  assert_eq!(open, Ok(span(0, 0)));

  let sealed = run_partial("  a", true, |inp| {
    Ok(nothing.spanned().parse_input(inp)?.span)
  });
  assert_eq!(sealed, Ok(span(2, 2)));

  // A parser that takes meets the end as it does unwrapped.
  let bare = run_partial("  a", false, word);
  assert_eq!(bare, Err(Fail::Incomplete), "`a` is held back");
  let wrapped = run_partial("  a", false, |inp| {
    Ok(word.spanned().parse_input(inp)?.span)
  });
  assert_eq!(wrapped.err(), bare.err());
}

/// `padded` passes over trivia tokens, and the blank that the lexer skips is no token: the span ends
/// with the last token. The span with the blanks is [`spanned_padded`](ParseInput::spanned_padded).
#[test]
fn a_skip_to_end_of_input_ends_the_trimmed_span_at_the_input_end() {
  let control =
    run_over::<Retaining<'_>, _>("a  ", |inp| Ok(word.spanned().parse_input(inp)?.span));
  assert_eq!(control, Ok(span(0, 1)));

  let padded = run_over::<Retaining<'_>, _>("a  ", |inp| {
    Ok(word.padded().spanned().parse_input(inp)?.span)
  });
  assert_eq!(padded, Ok(span(0, 1)));

  let blanks = run_over::<Retaining<'_>, _>("a  ", |inp| {
    Ok(word.spanned_padded().parse_input(inp)?.span)
  });
  assert_eq!(blanks, Ok(span(0, 3)));
}

#[test]
fn the_imperative_pieces_measure_what_the_combinator_measures() {
  let out = run_over::<Retaining<'_>, _>("a   b   c", |inp| {
    inp.next()?;
    let start = inp.here()?;
    let empty = (inp.since(start), inp.text_since(&start));
    word_opt_semi(inp)?;
    let trimmed = (inp.since(start), inp.text_since(&start));
    Ok((start, empty, trimmed))
  });
  assert_eq!(out, Ok((4, (span(4, 4), ""), (span(4, 5), "b"))));

  let spanning = run_over::<Retaining<'_>, _>("a   b   c", |inp| {
    inp.next()?;
    Ok(inp.spanning(word_opt_semi)?.span)
  });
  let combinator = run_over::<Retaining<'_>, _>("a   b   c", |inp| {
    inp.next()?;
    Ok(word_opt_semi.spanned().parse_input(inp)?.span)
  });
  assert_eq!(spanning, Ok(span(4, 5)));
  assert_eq!(combinator, spanning);
}
