//! The kit for a lexer.

use core::{fmt, marker::PhantomData};
use std::vec::Vec;

use crate::{
  Source, Token,
  alloc::DefaultAlloc,
  context::ParserContext,
  emitter::{Answer, Emitter},
  failure::{Failure, Halt},
  input::{Input, Limits, Resume},
  lexer::{Aside, KindOf, LexErrorOf, Lexer, OffsetOf, Scan},
  memory::{Heap, Slot},
  span::Span as _,
};

/// Drives a lexer over a text, and panics at the first clause of [its contract](Lexer#contract) that
/// it breaks.
///
/// - [`run`](Self::run): each place answers the same when it is scanned again, with a scratch that is
///   fresh too; borders are borders of the source, and nothing goes back; a token has the kind that
///   its scan said; a lexer that says that it gives trivia leaves no byte out; and an [`Input`] gives
///   the items that the scans gave, also to a parse that looks far ahead and to one that goes back.
/// - [`run_cut`](Self::run_cut): cut anywhere, the text gives the beginning of its items, and nothing
///   that more text would change. A parse that goes on over the whole gives the rest, and one that
///   gets the text piece by piece gives all of it. It says at [how many places](Cuts) more was held
///   back than the text asked for.
/// - [`run_moved`](Self::run_moved): the same where the rest is read out of another buffer.
///
/// It checks what a text shows, and fails over a text on which every run stops at a limit before the
/// first item. So give it texts that show something: a string that is not closed, a
/// comment in a comment, a number that ends in a dot, a letter of several bytes, nothing at all.
/// Tokens and errors are compared, so their types have to be `Eq` in what a text shows: one that is
/// not equal to itself, as a `NaN` is not, cannot be in the texts.
///
/// Give it short texts: its work grows with the square of the length of a text.
pub struct Harness<'inp, L: Lexer<'inp>> {
  state: L::State,
  _source: PhantomData<&'inp ()>,
}

/// A source that may end before its end: `str`, `[u8]`, and one's own.
pub trait Cut<O>: Source<O> {
  /// The places where it may be cut, from the first to its end.
  fn cuts(&self) -> impl Iterator<Item = O> + '_;

  /// The source up to `at`, which is one of them.
  fn cut(&self, at: &O) -> &Self;
}

/// What [`Harness::run_cut`] found where it cut.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Cuts {
  /// How many places the text was cut at.
  pub places: usize,
  /// At how many of them the parse waited for more although its next item ends in front of the cut,
  /// and the cut text read as a whole one gives that item as the whole does.
  ///
  /// It is no failure: a lexer that looked past an item has to hold it back there. But a number far
  /// above what its lookahead explains says that it claims to look further than it does, as one
  /// that gives nothing before the end of the source does.
  pub held_back: usize,
}

impl Cut<usize> for str {
  fn cuts(&self) -> impl Iterator<Item = usize> + '_ {
    (0..=str::len(self)).filter(|at| self.is_char_boundary(*at))
  }

  fn cut(&self, at: &usize) -> &Self {
    &self[..*at]
  }
}

impl Cut<usize> for [u8] {
  fn cuts(&self) -> impl Iterator<Item = usize> + '_ {
    0..=<[u8]>::len(self)
  }

  fn cut(&self, at: &usize) -> &Self {
    &self[..*at]
  }
}

/// An item of a text.
enum Item<'inp, L: Lexer<'inp>> {
  Token(L::Token, L::Offset, L::Offset),
  Error(LexErrorOf<'inp, L>, L::Offset, L::Offset),
}

impl<'inp, L: Lexer<'inp>> Item<'inp, L> {
  const fn end(&self) -> &L::Offset {
    match self {
      Self::Token(_, _, end) | Self::Error(_, _, end) => end,
    }
  }
}

impl<'inp, L> PartialEq for Item<'inp, L>
where
  L: Lexer<'inp>,
  L::Token: PartialEq,
  LexErrorOf<'inp, L>: PartialEq,
{
  fn eq(&self, other: &Self) -> bool {
    match (self, other) {
      (Self::Token(a, start, end), Self::Token(b, from, to)) => (a, start, end) == (b, from, to),
      (Self::Error(a, start, end), Self::Error(b, from, to)) => (a, start, end) == (b, from, to),
      _ => false,
    }
  }
}

impl<'inp, L: Lexer<'inp>> fmt::Debug for Item<'inp, L> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Token(token, start, end) => write!(f, "{token:?} at {start:?}..{end:?}"),
      Self::Error(error, start, end) => write!(f, "{error:?} at {start:?}..{end:?}"),
    }
  }
}

/// What a parse does before it takes a token.
#[derive(Clone, Copy)]
enum Way {
  Straight,
  Looking,
  GoingBack,
}

impl fmt::Display for Way {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match self {
      Self::Straight => "from the beginning to the end",
      Self::Looking => "that looks far ahead",
      Self::GoingBack => "that reads to the end and goes back",
    })
  }
}

/// How a text ended: at its end, or at a limit of the lexer's own, with what that says and of which text.
enum Ended<'inp, L: Lexer<'inp>> {
  AtItsEnd,
  Limit(Option<Item<'inp, L>>),
  /// Another stop, and where.
  Halted(OffsetOf<'inp, L>),
  /// More may come.
  Waits,
}

impl<'inp, L> PartialEq for Ended<'inp, L>
where
  L: Lexer<'inp>,
  L::Token: PartialEq,
  LexErrorOf<'inp, L>: PartialEq,
{
  fn eq(&self, other: &Self) -> bool {
    match (self, other) {
      (Self::AtItsEnd, Self::AtItsEnd) | (Self::Waits, Self::Waits) => true,
      (Self::Limit(a), Self::Limit(b)) => a == b,
      (Self::Halted(a), Self::Halted(b)) => a == b,
      _ => false,
    }
  }
}

impl<'inp, L: Lexer<'inp>> fmt::Debug for Ended<'inp, L> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::AtItsEnd => f.write_str("at its end"),
      Self::Limit(limit) => write!(f, "at a limit: {limit:?}"),
      Self::Halted(at) => write!(f, "stopped at {at:?}"),
      Self::Waits => f.write_str("waiting for more"),
    }
  }
}

/// A run that stops at a limit before it gives an item has compared nothing.
#[track_caller]
fn compared_something<'inp, T, L: Lexer<'inp>>(items: &[T], ended: &Ended<'inp, L>) {
  assert!(
    !(items.is_empty() && matches!(ended, Ended::Limit(_) | Ended::Halted(_))),
    "lexer kit: every run over this text stops at a limit before it gives an item, so nothing was \
     compared. Give it a text in which something comes first, or a state in which the limit is not yet \
     met"
  );
}

/// The grammar's error of the kit: what the lexer said.
struct Refused<E>(E);

impl<E> From<E> for Refused<E> {
  fn from(error: E) -> Self {
    Self(error)
  }
}

/// Keeps the lexer's errors for the kit, and goes on.
struct Keep<'inp, L: Lexer<'inp>>(Vec<Item<'inp, L>>);

impl<'inp, L: Lexer<'inp>> Emitter<'inp, L, Refused<LexErrorOf<'inp, L>>> for Keep<'inp, L> {
  type Mark = usize;

  fn mark(&mut self) -> usize {
    self.0.len()
  }

  fn rewind(&mut self, _: &L::Offset, mark: usize) {
    self.0.truncate(mark);
  }

  fn error(
    &mut self,
    _: L::Span,
    _: Refused<LexErrorOf<'inp, L>>,
  ) -> Answer<Refused<LexErrorOf<'inp, L>>> {
    Ok(())
  }

  fn lexer_error(
    &mut self,
    span: L::Span,
    error: LexErrorOf<'inp, L>,
  ) -> Answer<Refused<LexErrorOf<'inp, L>>> {
    let (start, end) = (span.start(), span.end());
    self.0.push(Item::Error(error, start, end));
    Ok(())
  }
}

type Cx<'inp, L> = ParserContext<
  'inp,
  L,
  Refused<LexErrorOf<'inp, L>>,
  Keep<'inp, L>,
  (),
  DefaultAlloc,
  Heap<Slot<'inp, L>>,
>;

/// So many items in a row may take nothing from the source.
const EMPTY: usize = 1 << 16;

impl<'inp, L> Harness<'inp, L>
where
  L: Lexer<'inp>,
  L::Token: PartialEq,
  LexErrorOf<'inp, L>: PartialEq,
{
  /// The lexer in its first state.
  #[must_use]
  pub fn new() -> Self
  where
    L::State: Default,
  {
    Self::starting_in(L::State::default())
  }

  /// The lexer in `state`.
  #[must_use]
  pub const fn starting_in(state: L::State) -> Self {
    Self {
      state,
      _source: PhantomData,
    }
  }

  /// Checks the lexer over the whole of `src`.
  ///
  /// # Panics
  ///
  /// If it breaks a clause of its contract.
  #[track_caller]
  pub fn run(&self, src: &'inp L::Source) {
    let scanned = self.scans(src);
    compared_something(&scanned.0, &scanned.1);
    for way in [Way::Straight, Way::Looking, Way::GoingBack] {
      let (given, _) = self.given(src, None, true, way);
      assert!(
        given == scanned,
        "lexer kit: a parse {way} gets other items than the scans gave. They gave {scanned:?}, and it \
         got {given:?}"
      );
    }
  }

  /// Checks the lexer over `src` cut at every place where it may be: more may come, and then comes.
  ///
  /// # Panics
  ///
  /// If [`Cut::cut`] gives other than the beginning of the source up to the place, if an item is
  /// given that more text changes, or if a parse that goes on over the whole text gives other items
  /// than one that reads it at once. The lexer then looked further than its [scan](Scan::looked)
  /// says, or keeps something outside of its state.
  /// And if the lexer stands still, as [`run`](Self::run) says.
  #[track_caller]
  pub fn run_cut(&self, src: &'inp L::Source) -> Cuts
  where
    L::Source: Cut<L::Offset>,
  {
    self.cut(src, src)
  }

  /// [`run_cut`](Self::run_cut), and what comes is read out of `copy`: the same text in another
  /// place, as after a buffer has grown. A state that remembers where the text lies fails here.
  ///
  /// # Panics
  ///
  /// As [`run_cut`](Self::run_cut), and if `copy` lies where `src` does.
  #[track_caller]
  pub fn run_moved(&self, src: &'inp L::Source, copy: &'inp L::Source) -> Cuts
  where
    L::Source: Cut<L::Offset>,
  {
    assert!(
      src.is_empty() || !core::ptr::addr_eq(src, copy),
      "lexer kit: the copy is the text itself, so nothing has moved"
    );
    self.cut(src, copy)
  }

  #[track_caller]
  fn cut(&self, src: &'inp L::Source, copy: &'inp L::Source) -> Cuts
  where
    L::Source: Cut<L::Offset>,
  {
    let way = Way::Straight;
    let (all, ended) = self.given(copy, None, true, way).0;
    if let Ended::Halted(at) = &ended {
      panic!(
        "lexer kit: {EMPTY} items in a row take nothing at {at:?}, or one ends in front of where its \
         scan began"
      );
    }
    compared_something(&all, &ended);
    let mut found = Cuts::default();
    for at in src.cuts() {
      let part = src.cut(&at);
      assert!(
        part.len() == at && src.slice(..at.clone()) == Some(part.as_slice()),
        "lexer kit: cut at {at:?} the source gives {:?}, which is not its beginning up to there",
        part.as_slice()
      );
      found.places += 1;
      let ((mut items, stop), resume) = self.given(part, None, false, way);
      let begins = items.len() <= all.len() && items == all[..items.len()];
      assert!(
        begins,
        "lexer kit: cut at {at:?} the text gives {items:?}, and that is no beginning of what the \
         whole gives: {all:?}. The lexer decided something by a look at what it cut off, or did not \
         say how far it looked"
      );
      if stop == Ended::Waits {
        // The same text as a whole one: what it gives in front of the cut was to be had.
        let next = items.len();
        let ((sealed, _), _) = self.given(part, None, true, way);
        if let (Some(had), Some(whole)) = (sealed.get(next), all.get(next))
          && had == whole
          && *whole.end() < at
        {
          found.held_back += 1;
        }
      }
      if stop != Ended::Waits {
        assert!(
          stop == ended,
          "lexer kit: cut at {at:?} the text ends as {stop:?}, and the whole as {ended:?}"
        );
        continue;
      }
      let ((rest, stop), _) = self.given(copy, Some(resume), true, way);
      items.extend(rest);
      assert!(
        items == all && stop == ended,
        "lexer kit: a parse that stopped where the text was cut at {at:?} and went on gives {items:?} \
         and ends as {stop:?}. At once it is {all:?} and {ended:?}. The lexer keeps something outside \
         of its state"
      );
    }
    // Piece by piece: each cut goes on where the last one had to stop, in the two buffers by turns.
    let (mut pieces, mut goes_on) = (Vec::new(), None);
    for (turn, at) in src.cuts().enumerate() {
      let buffer = if turn % 2 == 0 { src } else { copy };
      let ((items, stop), resume) = self.given(buffer.cut(&at), goes_on.take(), false, way);
      pieces.extend(items);
      if stop != Ended::Waits {
        break;
      }
      goes_on = Some(resume);
    }
    if let Some(resume) = goes_on {
      pieces.extend(self.given(copy, Some(resume), true, way).0.0);
    }
    assert!(
      pieces == all,
      "lexer kit: a parse that gets the text piece by piece gives {pieces:?}, and one that has it at \
       once {all:?}. The lexer keeps something outside of its state"
    );
    found
  }

  /// Each scan of `src`, with all that one scan shows.
  #[track_caller]
  fn scans(&self, src: &'inp L::Source) -> Told<'inp, L> {
    let (mut at, mut state) = (L::Offset::default(), self.state.clone());
    let (mut scratch, mut items, mut empty) = (L::Scratch::default(), Vec::new(), 0);
    let len = src.len();
    loop {
      let once = one::<L>(src, &at, &state, &mut scratch);
      #[allow(clippy::eq_op)]
      let is_itself = once.1 == once.1;
      assert!(
        is_itself,
        "lexer kit: {:?} is not equal to itself: its type is not `Eq` as it claims to compare, and the \
         kit can compare nothing with it. Leave it out of the text",
        once.1
      );
      for scratch in [&mut L::Scratch::default(), &mut scratch] {
        let again = one::<L>(src, &at, &state, scratch);
        assert!(
          once.0 == again.0 && once.1 == again.1,
          "lexer kit: a scan at {at:?} answers {:?} and {:?}, and one with another scratch {:?} and \
           {:?}. What a scan answers follows from the source, the offset and the state",
          once.0,
          once.1,
          again.0,
          again.1
        );
      }
      let (scan, aside, after) = once;
      let (start, end) = match &scan {
        Scan::Token { start, end, .. }
        | Scan::Looked { start, end, .. }
        | Scan::Error { start, end, .. }
        | Scan::Halt { start, end, .. } => (start.clone(), end.clone()),
        Scan::End { at } => (at.clone(), at.clone()),
      };
      assert!(
        at <= start && start <= end && end <= len,
        "lexer kit: the scan at {at:?} answers {start:?}..{end:?}. An item lies between the offset \
         where its scan began and the end of the source, which is {len:?}"
      );
      let text = src.slice(start.clone()..end.clone());
      let Some(text) = text else {
        panic!("lexer kit: {start:?}..{end:?} are no borders of the source");
      };
      let trivia = L::SURFACES_TRIVIA && !matches!(scan, Scan::Halt { .. });
      assert!(
        !trivia || start == at,
        "lexer kit: nothing is said of {at:?}..{start:?}, by a lexer that says that it gives trivia \
         as tokens"
      );
      let item = match (scan, aside) {
        (Scan::End { .. }, aside) => {
          assert!(
            aside.is_empty(),
            "lexer kit: something lies aside at the end"
          );
          assert!(
            !L::SURFACES_TRIVIA || end == len,
            "lexer kit: the lexer ends at {end:?}, before the source does at {len:?}"
          );
          return (items, Ended::AtItsEnd);
        }
        (Scan::Halt { .. }, Aside::Error(error)) => {
          let span = L::span(src, start, end);
          let limit = Item::Error(error, span.start(), span.end());
          return (items, Ended::Limit(Some(limit)));
        }
        (Scan::Error { .. }, Aside::Error(error)) => {
          let span = L::span(src, start.clone(), end.clone());
          Item::Error(error, span.start(), span.end())
        }
        (Scan::Token { kind, .. } | Scan::Looked { kind, .. }, aside) => {
          let token = match aside {
            Aside::Token(token) => token,
            Aside::Empty => L::token(kind, text),
            Aside::Error(error) => {
              panic!("lexer kit: the token at {start:?}..{end:?} left an error aside: {error:?}")
            }
          };
          #[allow(clippy::eq_op)]
          let is_itself = token == token;
          assert!(
            is_itself,
            "lexer kit: the token {token:?} at {start:?}..{end:?} is not equal to itself: its type is \
             not `Eq`, and the kit compares tokens. Leave it out of the text"
          );
          assert!(
            token.kind() == kind,
            "lexer kit: the scan at {at:?} says {kind:?}, and its token is a {:?}: {token:?}",
            token.kind()
          );
          let span = L::span(src, start.clone(), end.clone());
          Item::Token(token, span.start(), span.end())
        }
        (scan, _) => panic!("lexer kit: {scan:?} left no error aside"),
      };
      items.push(item);
      empty = if end == at { empty + 1 } else { 0 };
      assert!(
        empty < EMPTY,
        "lexer kit: {EMPTY} items in a row take nothing at {at:?}"
      );
      (at, state) = (end, after);
    }
  }

  /// The items that an input gives, and where a later parse goes on.
  fn given(
    &self,
    src: &'inp L::Source,
    from: Option<Resume<L::Offset, L::State>>,
    is_final: bool,
    way: Way,
  ) -> (Told<'inp, L>, Resume<L::Offset, L::State>) {
    let limits = Limits {
      is_final,
      ..Limits::DEFAULT
    };
    let from = from.unwrap_or(Resume {
      at: L::Offset::default(),
      state: self.state.clone(),
    });
    let mut inp = Input::<Cx<'inp, L>>::resume_at(src, from, Keep(Vec::new()), limits);
    // The emitter keeps the errors in their order, and the tokens go between them.
    let mut items: Vec<Item<'inp, L>> = Vec::new();
    let mut told = 0;
    let ended = loop {
      match way {
        Way::Straight => {}
        // Both lift a stop that is met on the way: the parse has not come there yet.
        Way::Looking => {
          let mut branch = inp.begin();
          let mut ahead = branch.ahead();
          while ahead.given() < 6 && matches!(ahead.next(), Ok(Some(_))) {}
          branch.lift_stop();
          branch.rollback();
        }
        Way::GoingBack => {
          let mut branch = inp.begin();
          while branch.next().is_ok_and(|token| token.is_some()) {}
          branch.lift_stop();
          branch.rollback();
        }
      }
      let next = inp.next();
      let errors = &inp.emitter().0[told..];
      told += errors.len();
      items.extend(errors.iter().map(|item| match item {
        Item::Error(error, start, end) => Item::Error(error.clone(), start.clone(), end.clone()),
        Item::Token(..) => unreachable!("the emitter keeps errors"),
      }));
      match next {
        Ok(Some(token)) => {
          let (start, end) = (token.span.start(), token.span.end());
          items.push(Item::Token(token.data, start, end));
        }
        Ok(None) => break Ended::AtItsEnd,
        Err(Failure::Halt(Halt::Incomplete { .. })) => break Ended::Waits,
        // The limit was told as an error, and is no item.
        Err(Failure::Halt(Halt::Lexer { .. })) => break Ended::Limit(items.pop()),
        Err(Failure::Halt(halt)) => break Ended::Halted(halt.at().clone()),
        Err(Failure::Error(Refused(_))) => unreachable!("the emitter goes on"),
      }
    };
    ((items, ended), inp.resume())
  }
}

/// The items of a text, and how it ended.
type Told<'inp, L> = (Vec<Item<'inp, L>>, Ended<'inp, L>);

/// What one scan answers: the item, what it left aside, and the state behind it.
type One<'inp, L> = (
  Scan<KindOf<'inp, L>, OffsetOf<'inp, L>>,
  Aside<<L as Lexer<'inp>>::Token, LexErrorOf<'inp, L>>,
  <L as Lexer<'inp>>::State,
);

fn one<'inp, L: Lexer<'inp>>(
  src: &'inp L::Source,
  at: &L::Offset,
  state: &L::State,
  scratch: &mut L::Scratch,
) -> One<'inp, L> {
  let (mut state, mut aside) = (state.clone(), Aside::Empty);
  let scan = L::scan(src, at.clone(), &mut state, &mut aside, scratch);
  (scan, aside, state)
}

impl<'inp, L> Default for Harness<'inp, L>
where
  L: Lexer<'inp>,
  L::State: Default,
  L::Token: PartialEq,
  LexErrorOf<'inp, L>: PartialEq,
{
  fn default() -> Self {
    Self::new()
  }
}

impl<'inp, L: Lexer<'inp>> fmt::Debug for Harness<'inp, L> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Harness").finish_non_exhaustive()
  }
}
