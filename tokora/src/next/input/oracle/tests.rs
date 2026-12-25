//! The programs over each memory, in tests that run beside each other.

use super::*;
use crate::next::{
  fuzz::seeds,
  memory::{Heap, Ring},
};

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

#[test]
fn a_text_with_a_memory_of_the_users() {
  every::<Lex, Own<T>>(false);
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
  every::<Before, Heap<B>>(true);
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
