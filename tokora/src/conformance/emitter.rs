//! The kits for an emitter.

use core::fmt;
use std::{vec, vec::Vec};

use super::Chance;
use crate::cst::EventMark;
use crate::{
  emitter::{Answer, CstEmitter, Emitter, Ending},
  lexer::{Aside, Empties, KindOf, LexErrorOf, Lexer, Scan},
  problem::Problem,
};

/// What an emitter is told: one for each method of [`Emitter`] and of [`CstEmitter`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Heard {
  /// [`Emitter::mark`].
  Mark,
  /// [`Emitter::rewind`].
  Rewind,
  /// [`Emitter::error`].
  Error,
  /// [`Emitter::lexer_error`].
  LexerError,
  /// [`Emitter::problem`].
  Problem,
  /// [`Emitter::warning`].
  Warning,
  /// [`Emitter::skipped`].
  Skipped,
  /// [`Emitter::enter_label`].
  EnterLabel,
  /// [`Emitter::exit_label`].
  ExitLabel,
  /// [`Emitter::bind`].
  Bind,
  /// [`Emitter::token`].
  Token,
  /// [`CstEmitter::cst_start`].
  CstStart,
  /// [`CstEmitter::cst_finish`].
  CstFinish,
  /// [`CstEmitter::cst_demote`].
  CstDemote,
  /// [`CstEmitter::cst_mark`].
  CstMark,
  /// [`CstEmitter::cst_start_at`].
  CstStartAt,
}

/// An emitter that keeps which of its methods were called, in their order. It takes every error, or
/// none, or stops the parse at each, or has no memory for any.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Recorder {
  heard: Vec<Heard>,
  says: Says,
}

/// What a [`Recorder`] answers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Says {
  #[default]
  GoOn,
  Error,
  /// For this reason.
  Stop(u32),
  Memory,
}

impl Says {
  fn of<E>(answer: &Answer<E>) -> Self {
    match answer {
      Ok(()) => Self::GoOn,
      Err(Ending::Error(_)) => Self::Error,
      Err(Ending::Stopped(reason)) => Self::Stop(*reason),
      Err(Ending::Memory) => Self::Memory,
    }
  }
}

impl Recorder {
  /// What it was told.
  #[inline]
  pub fn heard(&self) -> &[Heard] {
    &self.heard
  }

  fn hears<E>(&mut self, what: Heard, error: impl FnOnce() -> E) -> Answer<E> {
    self.heard.push(what);
    match self.says {
      Says::GoOn => Ok(()),
      Says::Error => Err(Ending::Error(error())),
      Says::Stop(reason) => Err(Ending::Stopped(reason)),
      Says::Memory => Err(Ending::Memory),
    }
  }
}

impl<'inp, L, E> Emitter<'inp, L, E> for Recorder
where
  L: Lexer<'inp>,
  E: From<LexErrorOf<'inp, L>>,
{
  type Mark = ();

  fn mark(&mut self) {
    self.heard.push(Heard::Mark);
  }

  fn rewind(&mut self, _: &L::Offset, (): ()) {
    self.heard.push(Heard::Rewind);
  }

  fn error(&mut self, _: L::Span, error: E) -> Answer<E> {
    self.hears(Heard::Error, || error)
  }

  fn lexer_error(&mut self, _: L::Span, error: LexErrorOf<'inp, L>) -> Answer<E> {
    self.hears(Heard::LexerError, || E::from(error))
  }

  fn problem<P: Problem<'inp, L>>(&mut self, _: L::Span, problem: P) -> Answer<E>
  where
    E: From<P>,
  {
    self.hears(Heard::Problem, || E::from(problem))
  }

  fn warning(&mut self, _: L::Span, warning: E) -> Answer<E> {
    self.hears(Heard::Warning, || warning)
  }

  fn skipped(&mut self, _: L::Span, _: usize) -> Answer<E> {
    self.heard.push(Heard::Skipped);
    match self.says {
      // A region is no error, so there is none to end the parse with.
      Says::GoOn | Says::Error => Ok(()),
      Says::Stop(reason) => Err(Ending::Stopped(reason)),
      Says::Memory => Err(Ending::Memory),
    }
  }

  fn enter_label(&mut self, _: &'static str) {
    self.heard.push(Heard::EnterLabel);
  }

  fn exit_label(&mut self) {
    self.heard.push(Heard::ExitLabel);
  }

  fn bind(&mut self, _: &'inp L::Source) {
    self.heard.push(Heard::Bind);
  }

  fn token(&mut self, _: KindOf<'inp, L>, _: &L::Offset, _: &L::Offset) {
    self.heard.push(Heard::Token);
  }
}

impl<'inp, L, E> CstEmitter<'inp, L, E> for Recorder
where
  L: Lexer<'inp>,
  E: From<LexErrorOf<'inp, L>>,
{
  fn cst_start(&mut self, _: u16) -> EventMark {
    self.heard.push(Heard::CstStart);
    EventMark::inert()
  }

  fn cst_finish(&mut self, _: u16) {
    self.heard.push(Heard::CstFinish);
  }

  fn cst_demote(&mut self, _: EventMark, _: u16) {
    self.heard.push(Heard::CstDemote);
  }

  fn cst_mark(&mut self) -> EventMark {
    self.heard.push(Heard::CstMark);
    EventMark::inert()
  }

  fn cst_start_at(&mut self, _: EventMark, _: u16) {
    self.heard.push(Heard::CstStartAt);
  }
}

/// What a text has for the kits: its tokens, and an error of its lexer.
struct Text<'inp, L: Lexer<'inp>> {
  src: &'inp L::Source,
  tokens: Vec<(KindOf<'inp, L>, L::Offset, L::Offset)>,
  refused: LexErrorOf<'inp, L>,
}

impl<'inp, L: Lexer<'inp, State: Default>> Text<'inp, L> {
  #[track_caller]
  fn of(src: &'inp L::Source) -> Self {
    let (mut at, mut state) = (L::Offset::default(), L::State::default());
    let (mut scratch, mut tokens, mut refused) = (L::Scratch::default(), Vec::new(), None);
    let mut empties = Empties::NONE;
    loop {
      let (mut aside, from) = (Aside::Empty, at.clone());
      match L::scan(src, at, &mut state, &mut aside, &mut scratch) {
        Scan::Token { kind, start, end }
        | Scan::Looked {
          kind, start, end, ..
        } => {
          at = end.clone();
          tokens.push((kind, start, end));
        }
        Scan::Error { end, .. } => at = end,
        Scan::End { .. } | Scan::Halt { .. } => break,
      }
      if let Aside::Error(error) = aside {
        refused = Some(error);
      }
      empties = empties.then(&from, &at);
      assert!(
        !empties.too_many(),
        "emitter kit: the lexer goes no further at {from:?}, or goes back"
      );
    }
    match refused {
      Some(refused) if !tokens.is_empty() => Self {
        src,
        tokens,
        refused,
      },
      _ => panic!("emitter kit: the text needs a token, and something that the lexer refuses"),
    }
  }

  fn span(&self, token: usize) -> L::Span {
    let (_, start, end) = &self.tokens[token % self.tokens.len()];
    L::span(self.src, start.clone(), end.clone())
  }

  /// The end of the last of the first `taken` tokens.
  fn behind(&self, taken: usize) -> L::Offset {
    let last = taken.checked_sub(1).map(|last| &self.tokens[last].2);
    last.cloned().unwrap_or_default()
  }
}

/// Checks that an emitter around another one passes on all that it is told, and what the inner one
/// answers.
///
/// `wrap` makes the emitter around a [`Recorder`], and `inner` shows it again. `src` is a text with a
/// token and with something that the lexer refuses, and `problem` something that a combinator finds.
///
/// Most methods of [`Emitter`] have a body, so a wrapper that leaves one out compiles, and its inner
/// emitter never hears. This is what notices it, for the methods of today and for those that come.
///
/// ```ignore
/// wrapper_forwards::<MyLexer, MyError, _, _>("1 $", || TooFew::new(span, 0, 1), Loud::new, |loud| &loud.inner);
/// ```
///
/// # Panics
///
/// If the inner emitter did not hear exactly what the outer one was told, or if its answer did not
/// come through.
#[track_caller]
pub fn wrapper_forwards<'inp, L, E, P, W>(
  src: &'inp L::Source,
  problem: impl Fn() -> P,
  wrap: impl Fn(Recorder) -> W,
  inner: impl Fn(&W) -> &Recorder,
) where
  L: Lexer<'inp, State: Default>,
  E: From<LexErrorOf<'inp, L>> + From<P>,
  P: Problem<'inp, L>,
  W: Emitter<'inp, L, E>,
{
  let text = Text::<L>::of(src);
  for says in [Says::GoOn, Says::Error, Says::Stop(42), Says::Memory] {
    let recorder = Recorder {
      heard: Vec::new(),
      says,
    };
    let mut wrapper = wrap(recorder);
    let mut told = inner(&wrapper).heard.clone();
    let mut check = |wrapper: &W, what: Heard, answer: Option<Says>| {
      told.push(what);
      let heard = &inner(wrapper).heard;
      assert!(
        *heard == told,
        "emitter kit: the wrapper was told {what:?}, and its inner emitter did not hear just that. It \
         heard {heard:?}, and should have heard {told:?}"
      );
      if let Some(answer) = answer {
        let says = match says {
          Says::Error if what == Heard::Skipped => Says::GoOn,
          says => says,
        };
        assert!(
          answer == says,
          "emitter kit: the inner emitter answers {what:?} with {says:?}, and the wrapper with \
           {answer:?}"
        );
      }
    };
    let error = || E::from(text.refused.clone());
    let (kind, start, end) = &text.tokens[0];

    wrapper.bind(src);
    check(&wrapper, Heard::Bind, None);
    let mark = wrapper.mark();
    check(&wrapper, Heard::Mark, None);
    wrapper.token(*kind, start, end);
    check(&wrapper, Heard::Token, None);
    let out = Says::of(&wrapper.error(text.span(0), error()));
    check(&wrapper, Heard::Error, Some(out));
    let out = Says::of(&wrapper.lexer_error(text.span(0), text.refused.clone()));
    check(&wrapper, Heard::LexerError, Some(out));
    let out = Says::of(&wrapper.problem(text.span(0), problem()));
    check(&wrapper, Heard::Problem, Some(out));
    let out = Says::of(&wrapper.warning(text.span(0), error()));
    check(&wrapper, Heard::Warning, Some(out));
    let out = Says::of(&wrapper.skipped(text.span(0), 1));
    check(&wrapper, Heard::Skipped, Some(out));
    wrapper.enter_label("a part");
    check(&wrapper, Heard::EnterLabel, None);
    wrapper.exit_label();
    check(&wrapper, Heard::ExitLabel, None);
    wrapper.rewind(&L::Offset::default(), mark);
    check(&wrapper, Heard::Rewind, None);
  }
}

/// [`wrapper_forwards`] for the nodes of a tree: checks that an emitter around a [`CstEmitter`]
/// passes on where they begin and end.
///
/// # Panics
///
/// If the inner emitter did not hear exactly what the outer one was told.
#[track_caller]
pub fn tree_wrapper_forwards<'inp, L, E, W>(
  wrap: impl Fn(Recorder) -> W,
  inner: impl Fn(&W) -> &Recorder,
) where
  L: Lexer<'inp>,
  E: From<LexErrorOf<'inp, L>>,
  W: CstEmitter<'inp, L, E>,
{
  let mut wrapper = wrap(Recorder::default());
  let mut told = inner(&wrapper).heard.clone();
  let mut check = |wrapper: &W, what: Heard| {
    told.push(what);
    let heard = &inner(wrapper).heard;
    assert!(
      *heard == told,
      "emitter kit: the wrapper was told {what:?}, and its inner emitter did not hear just that. It \
       heard {heard:?}, and should have heard {told:?}"
    );
  };
  let mark = wrapper.cst_mark();
  check(&wrapper, Heard::CstMark);
  wrapper.cst_start_at(mark, 1);
  check(&wrapper, Heard::CstStartAt);
  let start = wrapper.cst_start(1);
  check(&wrapper, Heard::CstStart);
  wrapper.cst_demote(start, 1);
  check(&wrapper, Heard::CstDemote);
  wrapper.cst_finish(1);
  check(&wrapper, Heard::CstFinish);
}

/// Something that an emitter is told in a program of the kit.
#[derive(Debug, Clone, Copy)]
enum Tells {
  Token(usize),
  Error(usize),
  LexerError(usize),
  Problem(usize),
  Warning(usize),
  Skipped(usize, usize),
  EnterLabel,
  ExitLabel,
}

/// Something that ends before what was begun earlier.
enum Open<M> {
  /// A branch: its mark, how much was told before it, and how many tokens were taken.
  Branch(M, usize, usize),
  Part,
}

/// Checks that what an emitter is told in a branch that is taken back is as if it had never been told.
///
/// Programs by chance tell it errors, warnings and tokens in branches inside of branches, which are
/// kept or taken back. An answer that ends the parse takes the innermost branch back, too. What it
/// `holds` in the end has to be what a fresh one holds that was told only what stayed. `src` and
/// `problem` are as for [`wrapper_forwards`].
///
/// ```ignore
/// emitter_forgets::<MyLexer, MyError, _, _, _>("1 $", || TooFew::new(span, 0, 1), MyLog::new, |log| log.lines().to_vec());
/// ```
///
/// # Panics
///
/// If it holds something else. The message has the program.
#[track_caller]
pub fn emitter_forgets<'inp, L, E, P, M, T>(
  src: &'inp L::Source,
  problem: impl Fn() -> P,
  new: impl Fn() -> M,
  holds: impl Fn(&M) -> T,
) where
  L: Lexer<'inp, State: Default>,
  E: From<LexErrorOf<'inp, L>> + From<P>,
  P: Problem<'inp, L>,
  M: Emitter<'inp, L, E>,
  T: PartialEq + fmt::Debug,
{
  let text = Text::<L>::of(src);
  let tell = |emitter: &mut M, what: Tells| -> bool {
    match what {
      Tells::Token(at) => {
        let (kind, start, end) = &text.tokens[at];
        emitter.token(*kind, start, end);
        true
      }
      Tells::Error(at) => {
        let error = E::from(text.refused.clone());
        emitter.error(text.span(at), error).is_ok()
      }
      Tells::LexerError(at) => emitter
        .lexer_error(text.span(at), text.refused.clone())
        .is_ok(),
      Tells::Problem(at) => emitter.problem(text.span(at), problem()).is_ok(),
      Tells::Warning(at) => {
        let warning = E::from(text.refused.clone());
        emitter.warning(text.span(at), warning).is_ok()
      }
      Tells::Skipped(at, tokens) => emitter.skipped(text.span(at), tokens).is_ok(),
      Tells::EnterLabel => {
        emitter.enter_label("a part");
        true
      }
      Tells::ExitLabel => {
        emitter.exit_label();
        true
      }
    }
  };
  let fresh = || {
    let mut emitter = new();
    emitter.bind(src);
    emitter
  };
  for seed in 0..2_000 {
    let mut chance = Chance::new(seed);
    let (mut emitter, mut stayed, mut taken) = (fresh(), vec![], 0);
    let mut open: Vec<Open<M::Mark>> = vec![];
    let mut program = vec![];
    let steps = chance.below(24);
    for step in 0..steps {
      let at = chance.below(8) as usize;
      let what = match chance.below(12) {
        0..=2 if taken < text.tokens.len() => {
          taken += 1;
          Tells::Token(taken - 1)
        }
        3 => Tells::Error(at),
        4 => Tells::LexerError(at),
        5 => Tells::Problem(at),
        6 => Tells::Warning(at),
        7 => Tells::Skipped(at, at),
        8 => {
          open.push(Open::Part);
          Tells::EnterLabel
        }
        9 | 10 => {
          program.push(std::format!("{step}: a branch begins"));
          open.push(Open::Branch(emitter.mark(), stayed.len(), taken));
          continue;
        }
        _ => match open.pop() {
          None => continue,
          Some(Open::Part) => Tells::ExitLabel,
          Some(Open::Branch(mark, told, at)) => {
            let back = chance.below(3) != 0;
            program.push(std::format!(
              "{step}: the innermost branch is {}",
              if back { "taken back" } else { "kept" }
            ));
            if back {
              (stayed, taken) = (stayed[..told].to_vec(), at);
              emitter.rewind(&text.behind(taken), mark);
            }
            continue;
          }
        },
      };
      program.push(std::format!("{step}: {what:?}"));
      let goes_on = tell(&mut emitter, what);
      stayed.push(what);
      if goes_on {
        continue;
      }
      // Labels end before their enclosing branch goes back. Without a branch, they end with the parse
      // and their exits stay in the replay.
      let branch = loop {
        match open.pop() {
          Some(Open::Part) => {
            emitter.exit_label();
            stayed.push(Tells::ExitLabel);
          }
          Some(Open::Branch(mark, told, at)) => break Some((mark, told, at)),
          None => break None,
        }
      };
      let Some((mark, told, at)) = branch else {
        program.push(std::format!("{step}: the answer ends the parse"));
        break;
      };
      program.push(std::format!(
        "{step}: the answer ends the innermost branch, which is taken back"
      ));
      stayed.truncate(told);
      taken = at;
      emitter.rewind(&text.behind(taken), mark);
    }
    drop(open);
    let mut other = fresh();
    for what in stayed {
      tell(&mut other, what);
    }
    let (holds, wanted) = (holds(&emitter), holds(&other));
    assert!(
      holds == wanted,
      "emitter kit: what was taken back is still there. The emitter holds {holds:?}. One that was \
       told only what stayed holds {wanted:?}. The program: {program:#?}"
    );
  }
}
