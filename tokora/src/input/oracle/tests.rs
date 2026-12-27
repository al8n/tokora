//! The programs over each memory, in tests that run beside each other.

use core::ops::Range;

use super::*;
use crate::memory::{Heap, Ring};

/// The seeds of a test: `count` of them. Miri takes seconds for each, and runs three that do all of
/// [`Op`] but one between them.
fn seeds(count: u64) -> Range<u64> {
  if cfg!(miri) {
    return 143..146;
  }
  crate::fuzz::seeds(count)
}

fn every<S, W>(bomb: bool)
where
  S: Subject,
  W: Window<S>,
{
  for seed in seeds(4_000) {
    case::<S, W>(seed, bomb);
  }
}

mod cut;
mod looks;
mod stops;

type T = Slot<'static, Lex>;
type B = Slot<'static, Before>;

#[test]
fn a_text_with_no_memory() {
  every::<Lex, ()>(false);
}

#[test]
fn a_text_with_a_small_memory() {
  every::<Lex, Ring<T, 1>>(false);
  every::<Lex, Ring<T, 4>>(false);
}

#[test]
fn a_text_with_the_heap() {
  every::<Lex, Heap<T, 3>>(false);
  every::<Lex, Heap<T>>(false);
}

/// A memory of a user's own, through the trait alone: two places, and a refusal of the rest.
struct Own<T>(Vec<T>);

impl<T, A> NewIn<A> for Own<T> {
  fn new_in(_: A) -> Self {
    Self(Vec::new())
  }
}

impl<T> Memory<T> for Own<T> {
  fn push(&mut self, make: impl FnOnce() -> T) -> bool {
    let room = self.0.len() < 2;
    if room {
      self.0.push(make());
    }
    room
  }

  fn pop_front(&mut self) -> Option<T> {
    (!self.0.is_empty()).then(|| self.0.remove(0))
  }

  fn truncate(&mut self, len: usize) {
    self.0.truncate(len);
  }

  fn len(&self) -> usize {
    self.0.len()
  }

  fn get_mut(&mut self, i: usize) -> Option<&mut T> {
    self.0.get_mut(i)
  }
}

/// One of the user's that refuses an item now and then, and takes the next.
struct Moody<T> {
  kept: Own<T>,
  pushes: u32,
}

impl<T, A> NewIn<A> for Moody<T> {
  fn new_in(alloc: A) -> Self {
    Self {
      kept: Own::new_in(alloc),
      pushes: 0,
    }
  }
}

impl<T> Memory<T> for Moody<T> {
  fn push(&mut self, make: impl FnOnce() -> T) -> bool {
    self.pushes += 1;
    let takes = !self.pushes.is_multiple_of(4);
    if takes {
      self.kept.0.push(make());
    }
    takes
  }

  fn pop_front(&mut self) -> Option<T> {
    self.kept.pop_front()
  }

  fn truncate(&mut self, len: usize) {
    self.kept.truncate(len);
  }

  fn len(&self) -> usize {
    self.kept.len()
  }

  fn get_mut(&mut self, i: usize) -> Option<&mut T> {
    self.kept.get_mut(i)
  }
}

/// What the head's place in front of the others costs is refused in the middle: no item is lost.
#[test]
fn a_memory_that_refuses_one_item_loses_none() {
  let mut inp = In::<Lex, Fatal, Moody<T>>::new("a 1 ( b", Fatal);
  assert_eq!(
    inp.kinds::<3>().unwrap(),
    [Some(K::Name), Some(K::Int), Some(K::Open)]
  );
  let _ = inp.stop(7);
  inp.lift_stop();
  let kinds = core::iter::from_fn(|| inp.next().unwrap());
  let kinds: Vec<_> = kinds.map(|token| token.data.kind()).collect();
  assert_eq!(kinds, [K::Name, K::Int, K::Open, K::Name]);
}

#[test]
fn a_text_with_a_memory_of_the_users() {
  every::<Lex, Own<T>>(false);
  every::<Lex, Moody<T>>(false);
}

#[test]
fn tokens_that_were_lexed_before() {
  every::<Before, Ring<B, 2>>(false);
  every::<Before, Heap<B>>(false);
}

#[test]
fn a_text_that_comes_in_pieces() {
  for seed in seeds(4_000) {
    pieces(seed);
  }
}

/// Each hook of the user's panics in turn: the drop of a token, the lexer, the emitter.
#[test]
fn a_panic_skips_no_token() {
  every::<Lex, ()>(true);
  every::<Lex, Ring<T, 4>>(true);
  every::<Lex, Heap<T>>(true);
  every::<Lex, Moody<T>>(true);
  every::<Before, Heap<B>>(true);
}

/// One token whose `Drop` panics while the input goes back takes no other one with it (#408).
#[test]
fn a_drop_on_the_way_back_skips_no_token() {
  const TEXT: &str = "\"a\" \"b\" \"c\" d";
  fn rest<W: Window<Lex>>(inp: &mut In<Lex, Fatal, W>) -> Vec<Lexeme> {
    core::iter::from_fn(|| inp.next().unwrap())
      .map(|token| token.data)
      .collect()
  }
  fn each<W: Window<Lex>>(panics: usize) {
    let new = || In::<Lex, Fatal, W>::new(TEXT, Fatal);
    let all = rest(&mut new());
    let mut met = 0;
    for taken in 0..4 {
      let mut inp = new();
      let point = inp.begin_point();
      for _ in 0..taken {
        drop(inp.next());
      }
      // The next one lies aside when the input goes back.
      assert!(inp.peek().unwrap().is_some());
      arm(1);
      met +=
        usize::from(catch_unwind(AssertUnwindSafe(|| real(|| inp.rollback_point(point)))).is_err());
      disarm();
      assert_eq!(rest(&mut inp), all, "after {taken}");
    }
    assert_eq!(met, panics, "so many of them were dropped there");
  }
  each::<()>(2);
  each::<Ring<T, 2>>(1);
  each::<Heap<T>>(0);
}

/// A lexer that gives the items of a list, whatever the text says.
struct Listed;

impl<'inp> Lexer<'inp> for Listed {
  type Offset = usize;
  type Source = str;
  type Token = Lexeme;
  type State = usize;
  type Scratch = ();
  type Span = crate::SimpleSpan;

  fn scan(
    src: &'inp str,
    at: usize,
    state: &mut usize,
    out: &mut crate::lexer::Aside<Lexeme, Bad>,
    (): &mut (),
  ) -> crate::lexer::Scan<K> {
    let items: &[(Option<K>, usize, usize)] = match src {
      "a" => &[(Some(K::Dedent), 0, 0), (Some(K::Name), 0, 1)],
      _ => &[
        (Some(K::Dedent), 0, 0),
        (None, 0, 1),
        (Some(K::Dedent), 1, 1),
        (Some(K::Name), 1, 2),
      ],
    };
    let Some((kind, start, end)) = items.get(*state).copied() else {
      return crate::lexer::Scan::End { at };
    };
    *state += 1;
    match kind {
      Some(kind) => crate::lexer::Scan::Token { kind, start, end },
      None => out.error(Bad(start), start, end),
    }
  }

  fn token(kind: K, text: &'inp str) -> Lexeme {
    Lex::token(kind, text)
  }
}

/// An empty token moves no offset, and it was taken all the same: whatever a parser has looked at since,
/// a loop knows that its element took something.
#[test]
fn a_loop_goes_on_behind_an_empty_token() {
  use crate::parse::{ParseInput as _, TryParseInput as _};
  type C = ParserContext<'static, Listed, Oops, crate::Silent>;
  type I = Input<'static, C>;
  let read = |src, one: fn(&mut I) -> PResult<'static, ParseAttempt<K>, C>| {
    let mut inp = I::new(src, crate::Silent);
    let kinds = one
      .repeated()
      .collect::<Vec<_>>()
      .parse_input(&mut inp)
      .unwrap();
    (kinds, inp.next().unwrap().map(|token| token.data.kind()))
  };
  // The look-ahead reads past it, and goes back.
  let looks = |inp: &mut I| {
    let Some(token) = inp.next()? else {
      return Ok(ParseAttempt::Decline);
    };
    inp.look_ahead(|inp| drop(inp.peek()));
    Ok(ParseAttempt::Accept(token.data.kind()))
  };
  assert_eq!(read("a", looks), (vec![K::Dedent, K::Name], None));
  // The look reads over an error to another empty one.
  let peeks = |inp: &mut I| {
    if !inp.at(K::Dedent)? {
      return Ok(ParseAttempt::Decline);
    }
    inp.take();
    inp.peek()?;
    Ok(ParseAttempt::Accept(K::Dedent))
  };
  let both = vec![K::Dedent, K::Dedent];
  assert_eq!(read("?x", peeks), (both, Some(K::Name)));
}

/// A lexer that stands still is stopped, whatever a parser looks at in between: the end of the source, or
/// a token that another state of the lexer gives at the same place.
#[test]
#[cfg_attr(
  miri,
  ignore = "65,536 tokens that take nothing: a count, and no smaller one is the limit"
)]
fn a_look_does_not_hide_that_the_lexer_stands_still() {
  use crate::parse::{ParseInput as _, TryParseInput as _};
  /// An empty token in this state, and then the text, byte by byte.
  struct Still;
  impl<'inp> Lexer<'inp> for Still {
    type Offset = usize;
    type Source = str;
    type Token = Lexeme;
    type State = bool;
    type Scratch = ();
    type Span = crate::SimpleSpan;

    fn scan(
      src: &'inp str,
      at: usize,
      is_over: &mut bool,
      _: &mut crate::lexer::Aside<Lexeme, Bad>,
      (): &mut (),
    ) -> crate::lexer::Scan<K> {
      let (kind, start, end) = match core::mem::replace(is_over, true) {
        false => (K::Dedent, at, at),
        true if at < src.len() => (K::Name, at, at + 1),
        true => return crate::lexer::Scan::End { at },
      };
      crate::lexer::Scan::Token { kind, start, end }
    }

    fn token(kind: K, text: &'inp str) -> Lexeme {
      Lex::token(kind, text)
    }
  }
  type C<W> = ParserContext<'static, Still, Oops, Fatal, (), crate::alloc::DefaultAlloc, W>;
  fn each<W: Memory<Slot<'static, Still>> + NewIn<crate::alloc::DefaultAlloc> + 'static>() {
    for src in ["", "a"] {
      let mut runs = 0;
      let element = |inp: &mut Input<'static, C<W>>| {
        runs += 1;
        assert!(runs < 100_000, "{src:?}: it goes on for ever");
        assert_eq!(inp.next()?.map(|token| token.data.kind()), Some(K::Dedent));
        // In a branch that is kept it lies in the window, and is replayed.
        let mut branch = inp.begin();
        branch.peek()?;
        branch.rollback();
        inp.peek()?;
        inp.set_state(false);
        Ok(ParseAttempt::Accept(()))
      };
      let mut inp = Input::<C<W>>::new(src, Fatal);
      let out = element.repeated().collect::<()>().parse_input(&mut inp);
      assert!(
        matches!(out, Err(Failure::Halt(Halt::Stuck { .. }))),
        "{src:?}: {out:?}"
      );
    }
  }
  each::<()>();
  each::<Heap<Slot<'static, Still>>>();
}

/// What stands at the head is another item in another state of the lexer, at the same place too. So nobody
/// who has looked at it takes it for the same when that state goes with a branch.
#[test]
fn a_head_goes_with_the_state_that_it_was_read_in() {
  let mut inp = In::<Lex, Fatal, Heap<T>>::new("ab c", Fatal);
  let before = inp.mark_head().unwrap();
  let point = inp.begin_point();
  inp.set_state(Mode {
    raw: true,
    ..Mode::default()
  });
  assert!(!inp.is_same_head(&before));
  let raw = inp.mark_head().unwrap();
  assert_eq!(inp.peek().unwrap(), Some(K::Raw));
  assert!(inp.is_same_head(&raw));
  inp.rollback_point(point);
  assert_eq!(inp.peek().unwrap(), Some(K::Name));
  assert!(
    !inp.is_same_head(&raw),
    "that one was read in the other state"
  );
}

/// Another state mends a limit of the lexer's. If its change does not come about, since dropping what was
/// read ahead panics, the parse is stopped as before.
#[test]
fn a_state_that_was_not_changed_mends_nothing() {
  let mut inp = In::<Lex, Fatal, Heap<T>>::new("\"a\" ((((", Fatal);
  let mut ahead = inp.ahead();
  while let Ok(Some(_)) = ahead.next() {}
  drop(ahead);
  while inp.peek() == Err(Failure::Error(Oops::Lexer(7))) {
    drop(inp.next());
  }
  let stopped = inp.peek();
  assert!(
    matches!(stopped, Err(Failure::Halt(Halt::Lexer { at: 7 }))),
    "{stopped:?}"
  );
  let raw = Mode {
    raw: true,
    ..Mode::default()
  };
  arm(1);
  let went = catch_unwind(AssertUnwindSafe(|| real(|| inp.set_state(raw))));
  disarm();
  assert!(went.is_err());
  assert_eq!(inp.peek(), stopped);
  inp.set_state(raw);
  assert_eq!(inp.peek().unwrap(), Some(K::Raw));
}

/// Raw checkpoints settled in any order, or never. One is over when the input goes back behind the place
/// where it was made: then nobody goes back to it, and the input stands as before.
#[test]
fn raw_checkpoints_in_any_order() {
  fn is_refused<T>(f: impl FnOnce() -> T) {
    assert!(catch_unwind(AssertUnwindSafe(f)).is_err());
  }
  fn each<S: Subject, W: Window<S>>() {
    for seed in seeds(4_000) {
      let mut rng = Rng::new(seed ^ 0xD6E8_FEB8_6659_FD93);
      let src = S::source(&mut rng);
      let mut inp = In::<S, Fatal, W>::new(src, Fatal);
      let mut other = In::<S, Fatal, W>::new(src, Fatal);
      let purse = Purse::new(usize::MAX, false);
      let mut model = Model::<S>::new(src, true, Manner::FATAL, purse);
      model.raw = true;
      model.levels = Limits::DEFAULT.levels;
      model.most_levels = Limits::DEFAULT.levels;
      // Those that can be gone back to, and those that are over.
      let (mut open, mut over) = (vec![], vec![]);
      for made in 0..rng.below(40) {
        match rng.below(9) {
          0 | 1 => open.push((made, inp.save(), model.place())),
          2 | 3 if !open.is_empty() => {
            let (made, to, place) = open.swap_remove(rng.below(open.len() as u64) as usize);
            match rng.below(4) {
              0 => inp.commit(to),
              1 => drop(to),
              _ => {
                inp.restore(to);
                model.go_back(place);
                let younger = open.extract_if(.., |(other, ..)| *other > made);
                over.extend(younger.map(|(_, to, _)| to));
              }
            }
          }
          4 => {
            if let Some(to) = over.pop() {
              if rng.below(2) == 0 {
                inp.commit(to);
              } else {
                is_refused(|| inp.restore(to));
              }
            } else {
              let foreign = other.save();
              if rng.below(2) == 0 {
                is_refused(|| inp.commit(foreign));
              } else {
                is_refused(|| inp.restore(foreign));
              }
            }
          }
          _ => assert!(model.step(&mut inp, &mut rng, 3).is_ok(), "seed {seed}"),
        }
      }
      assert_eq!(inp.offset(), model.oracle.taken, "seed {seed}");
    }
  }
  each::<Lex, ()>();
  each::<Lex, Ring<T, 4>>();
  each::<Lex, Heap<T>>();
  each::<Before, Heap<B>>();
}
