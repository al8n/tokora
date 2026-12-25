//! The programs over each memory, in tests that run beside each other.

use super::*;
use crate::next::{
  fuzz::seeds,
  memory::{Heap, Ring},
};

fn every<S, W>(bomb: bool)
where
  S: Subject,
  W: Memory<Slot<'static, S>> + 'static,
{
  for seed in seeds(4_000) {
    case::<S, W>(seed, bomb);
  }
}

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

/// Raw checkpoints settled in any order, or never: a place is always a place.
#[test]
fn raw_checkpoints_in_any_order() {
  fn each<S: Subject, W: Memory<Slot<'static, S>> + 'static>() {
    for seed in seeds(4_000) {
      let mut rng = Rng::new(seed ^ 0xD6E8_FEB8_6659_FD93);
      let src = S::source(&mut rng);
      let mut inp = In::<S, Fatal, W>::new(src, Fatal);
      let mut model = Model::<S>::new(src, true, false);
      model.raw = true;
      model.levels = Limits::DEFAULT.levels;
      model.most_levels = Limits::DEFAULT.levels;
      let mut open = vec![];
      for _ in 0..rng.below(40) {
        match rng.below(8) {
          0 | 1 => open.push((inp.save(), model.place())),
          2 | 3 if !open.is_empty() => {
            let (to, place) = open.swap_remove(rng.below(open.len() as u64) as usize);
            match rng.below(4) {
              0 => inp.commit(to),
              1 => drop(to),
              _ => {
                inp.restore(to);
                model.go_back(place, false);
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
