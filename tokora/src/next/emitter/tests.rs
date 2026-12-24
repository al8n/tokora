use std::{vec, vec::Vec};

use super::*;
use crate::{
  ScanLookahead, SimpleSpan, Token,
  emitter::Verbose,
  next::lexer::{Aside, Scan},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Kind;

impl core::fmt::Display for Kind {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    f.write_str("token")
  }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Tok;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Refused;

impl Token<'_> for Tok {
  type Kind = Kind;
  type Error = Refused;

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

  fn kind(&self) -> Kind {
    Kind
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

struct Lex;

impl<'inp> Lexer<'inp> for Lex {
  type Offset = usize;
  type Source = str;
  type Token = Tok;
  type State = ();
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    _: &'inp str,
    at: usize,
    (): &mut (),
    _: &mut Aside<Tok, Refused>,
    (): &mut (),
  ) -> Scan<Kind> {
    Scan::End { at }
  }

  fn token(_: Kind, _: &'inp str) -> Tok {
    Tok
  }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Wrong {
  Own(u8),
  Lexer,
  Found(u8),
}

impl From<Refused> for Wrong {
  fn from(_: Refused) -> Self {
    Self::Lexer
  }
}

struct Found(u8);

impl Problem for Found {}

impl From<Found> for Wrong {
  fn from(found: Found) -> Self {
    Self::Found(found.0)
  }
}

fn at(start: usize) -> SimpleSpan {
  SimpleSpan::new(start, start + 1)
}

/// What each of the three ways to tell something answers.
fn tell<M: for<'a> Emitter<'a, Lex, Wrong>>(emitter: &mut M) -> [Result<(), Wrong>; 3] {
  [
    emitter.error(at(1), Wrong::Own(1)),
    emitter.lexer_error(at(2), Refused),
    emitter.problem(at(3), Found(3)),
  ]
}

#[test]
fn fatal_ends_with_the_first() {
  let told = [Err(Wrong::Own(1)), Err(Wrong::Lexer), Err(Wrong::Found(3))];
  assert_eq!(tell(&mut Fatal), told);
  assert_eq!(tell(&mut &mut Fatal), told, "and so does a borrowed one");
}

#[test]
fn silent_goes_on() {
  assert_eq!(tell(&mut Silent), [Ok(()), Ok(()), Ok(())]);
  assert_eq!(
    tell(&mut Ignored::<()>::default()),
    [Ok(()), Ok(()), Ok(())]
  );
}

fn errors(verbose: &Verbose<Wrong>) -> Vec<(usize, Vec<Wrong>)> {
  verbose
    .errors()
    .iter()
    .map(|(span, errors)| (span.start(), errors.clone()))
    .collect()
}

#[test]
fn verbose_keeps_what_was_told_and_forgets_what_came_after_a_mark() {
  type E = Wrong;
  let mut verbose = Verbose::<Wrong>::new();
  assert_eq!(tell(&mut verbose), [Ok(()), Ok(()), Ok(())]);
  let all = vec![
    (1, vec![Wrong::Own(1)]),
    (2, vec![Wrong::Lexer]),
    (3, vec![Wrong::Found(3)]),
  ];
  assert_eq!(errors(&verbose), all);

  let mark = Emitter::<Lex, E>::mark(&mut verbose);
  Emitter::<Lex, E>::enter_label(&mut verbose, "a list");
  assert_eq!(
    Emitter::<Lex, E>::error(&mut verbose, at(1), Wrong::Own(9)),
    Ok(())
  );
  Emitter::<Lex, E>::exit_label(&mut verbose);
  assert_eq!(
    Emitter::<Lex, E>::warning(&mut verbose, at(4), Wrong::Own(4)),
    Ok(())
  );
  assert_eq!(Emitter::<Lex, E>::skipped(&mut verbose, at(5), 2), Ok(()));
  assert_eq!(errors(&verbose)[0], (1, vec![Wrong::Own(1), Wrong::Own(9)]));
  assert_eq!(verbose.labels()[&at(1)], vec![vec![], vec!["a list"]]);
  assert_eq!(
    (verbose.warnings().len(), verbose.skipped_regions().len()),
    (1, 1)
  );

  Emitter::<Lex, E>::rewind(&mut verbose, &0, mark);
  assert_eq!(
    errors(&verbose),
    all,
    "the one at the same place that is older stays"
  );
  assert_eq!(
    (verbose.warnings().len(), verbose.skipped_regions().len()),
    (0, 0)
  );
}

/// Hears of everything, in order.
#[derive(Default)]
struct Hears(Vec<&'static str>);

impl<'inp, L: Lexer<'inp>, E> Emitter<'inp, L, E> for Hears {
  type Mark = usize;

  fn mark(&mut self) -> usize {
    self.0.push("mark");
    self.0.len()
  }

  fn rewind(&mut self, _: &L::Offset, _: usize) {
    self.0.push("rewind");
  }

  fn error(&mut self, _: L::Span, _: E) -> Result<(), E> {
    self.0.push("error");
    Ok(())
  }

  fn lexer_error(&mut self, _: L::Span, _: LexErrorOf<'inp, L>) -> Result<(), E> {
    self.0.push("lexer_error");
    Ok(())
  }

  fn problem<P: Problem>(&mut self, _: L::Span, _: P) -> Result<(), E>
  where
    E: From<P>,
  {
    self.0.push("problem");
    Ok(())
  }

  fn warning(&mut self, _: L::Span, _: E) -> Result<(), E> {
    self.0.push("warning");
    Ok(())
  }

  fn skipped(&mut self, _: L::Span, _: usize) -> Result<(), E> {
    self.0.push("skipped");
    Ok(())
  }

  fn enter_label(&mut self, _: &'static str) {
    self.0.push("enter_label");
  }

  fn exit_label(&mut self) {
    self.0.push("exit_label");
  }

  fn bind(&mut self, _: &'inp L::Source) {
    self.0.push("bind");
  }

  fn token(&mut self, _: KindOf<'inp, L>, _: &L::Offset, _: &L::Offset) {
    self.0.push("token");
  }

  fn refused(&mut self, _: &L::Offset, _: &L::Offset) {
    self.0.push("refused");
  }
}

fn each_once<M: Emitter<'static, Lex, Wrong>>(mut emitter: M) {
  emitter.bind("");
  let mark = emitter.mark();
  assert_eq!(emitter.error(at(0), Wrong::Lexer), Ok(()));
  assert_eq!(emitter.lexer_error(at(0), Refused), Ok(()));
  assert_eq!(emitter.problem(at(0), Found(0)), Ok(()));
  assert_eq!(emitter.warning(at(0), Wrong::Lexer), Ok(()));
  assert_eq!(emitter.skipped(at(0), 1), Ok(()));
  emitter.enter_label("");
  emitter.exit_label();
  emitter.token(Kind, &0, &1);
  emitter.refused(&0, &1);
  emitter.rewind(&0, mark);
}

#[test]
fn a_borrowed_emitter_hears_of_all() {
  let (mut own, mut borrowed) = (Hears::default(), Hears::default());
  each_once(&mut own);
  each_once(&mut &mut borrowed);
  assert_eq!(own.0.len(), 12);
  assert_eq!(own.0, borrowed.0);
}
