//! The kit for a memory.

use core::cell::Cell;
use std::{collections::VecDeque, format, rc::Rc, string::String, vec::Vec};

use super::Chance;
use crate::memory::Memory;

/// An item of the kit. It counts how many of its like are alive.
#[derive(Debug)]
pub struct Counted {
  number: u64,
  alive: Rc<Cell<usize>>,
  /// Its drop panics.
  bomb: bool,
}

impl Counted {
  fn new(number: u64, alive: &Rc<Cell<usize>>) -> Self {
    alive.set(alive.get() + 1);
    Self {
      number,
      alive: alive.clone(),
      bomb: false,
    }
  }
}

impl Drop for Counted {
  fn drop(&mut self) {
    self.alive.set(self.alive.get() - 1);
    assert!(!self.bomb, "the drop of an item panics");
  }
}

/// How many items the kit gives a memory at most: twice what the usual one holds.
const FAR: usize = 8_192;

/// Checks a memory against a plain queue: what goes in first comes out first, `truncate` keeps the
/// oldest, an item that is refused is never made, and each one that is let go of is dropped once.
/// `truncate` and `get_mut` are also asked with `usize::MAX`.
///
#[cfg_attr(
  feature = "std",
  doc = "The queue is right also if the drop of an item panics on its way out."
)]
#[cfg_attr(feature = "std", doc = "")]
/// How many items it takes is its own to say. One that takes none is right, too. It is filled until it
/// refuses one, or holds 8,192, so what goes wrong only in one that holds more is not seen.
///
/// ```ignore
/// memory_keeps_order(MyRing::new);
/// ```
///
/// # Panics
///
/// If it does something else. The message has the program.
#[track_caller]
pub fn memory_keeps_order<W: Memory<Counted>>(new: impl Fn() -> W) {
  for seed in 0..2_000 {
    let mut chance = Chance::new(seed);
    let alive = Rc::new(Cell::new(0));
    let (mut memory, mut queue, mut numbers) = (new(), VecDeque::new(), 0);
    let mut program = Vec::new();
    for _ in 0..chance.below(64) {
      match chance.below(8) {
        0..=3 => {
          numbers += 1;
          let mut made = false;
          let took = memory.push(|| {
            made = true;
            Counted::new(numbers, &alive)
          });
          program.push(format!("push {numbers}: {took}"));
          assert!(
            made == took,
            "memory kit: a push that answers {took} {} the item. {program:?}",
            if made { "made" } else { "did not make" }
          );
          if took {
            queue.push_back(numbers);
          }
        }
        4 | 5 => {
          let (oldest, wanted) = (memory.pop_front(), queue.pop_front());
          program.push(format!("pop_front: {wanted:?}"));
          let oldest = oldest.map(|item| item.number);
          assert!(
            oldest == wanted,
            "memory kit: the oldest item is {wanted:?}, and {oldest:?} came. {program:?}"
          );
        }
        6 => {
          let len = chance.below(queue.len() as u64 + 2) as usize;
          program.push(format!("truncate {len}"));
          memory.truncate(len);
          queue.truncate(len);
        }
        _ => {
          program.push(String::from("get_mut, of each"));
          each_is_there(&mut memory, &queue, &program);
        }
      }
      let (len, wanted) = (memory.len(), queue.len());
      assert!(
        len == wanted && memory.is_empty() == queue.is_empty(),
        "memory kit: it says that it holds {len} items, and it is {wanted}. {program:?}"
      );
      let alive = alive.get();
      assert!(
        alive == wanted,
        "memory kit: {alive} items are alive, and {wanted} are held. {program:?}"
      );
    }
    drop(memory);
    assert!(
      alive.get() == 0,
      "memory kit: {} items outlive the memory. {program:?}",
      alive.get()
    );
  }
  a_full_one_keeps_order(&new);
  // Where a panic ends the program, there is nothing to catch.
  #[cfg(all(feature = "std", panic = "unwind"))]
  a_drop_may_panic(new);
}

/// Each item is where the queue has it, and there is none behind the last. The largest number cuts
/// nothing and finds nothing: a memory that adds it to another one must not wrap.
#[track_caller]
fn each_is_there(
  memory: &mut impl Memory<Counted>,
  queue: &VecDeque<u64>,
  program: &impl core::fmt::Debug,
) {
  memory.truncate(usize::MAX);
  let (len, wanted) = (memory.len(), queue.len());
  assert!(
    len == wanted,
    "memory kit: `truncate(usize::MAX)` is to change nothing, and {len} items are left of \
     {wanted}. {program:?}"
  );
  for i in (0..queue.len() + 2).chain([usize::MAX]) {
    let (item, wanted) = (memory.get_mut(i), queue.get(i).copied());
    let item = item.map(|item| item.number);
    assert!(
      item == wanted,
      "memory kit: the item at {i} is {wanted:?}, and {item:?} came. {program:?}"
    );
  }
}

/// A memory is filled, and then by turns half of it is let go of and it is filled again: a ring begins
/// again at its first place.
#[track_caller]
fn a_full_one_keeps_order<W: Memory<Counted>>(new: impl Fn() -> W) {
  let alive = Rc::new(Cell::new(0));
  let (mut memory, mut queue, mut numbers) = (new(), VecDeque::new(), 0);
  for turn in 0..4 {
    let program = format!("It was filled, and {turn} times halved and filled again");
    while queue.len() < FAR {
      numbers += 1;
      let mut made = false;
      let took = memory.push(|| {
        made = true;
        Counted::new(numbers, &alive)
      });
      assert!(
        made == took,
        "memory kit: a push that answers {took} {} the item. {program:?}",
        if made { "made" } else { "did not make" }
      );
      if !took {
        break;
      }
      queue.push_back(numbers);
    }
    each_is_there(&mut memory, &queue, &program);
    for _ in 0..queue.len().div_ceil(2) {
      let (oldest, wanted) = (memory.pop_front(), queue.pop_front());
      let oldest = oldest.map(|item| item.number);
      assert!(
        oldest == wanted,
        "memory kit: the oldest item is {wanted:?}, and {oldest:?} came. {program:?}"
      );
    }
    each_is_there(&mut memory, &queue, &program);
    let (len, alive, wanted) = (memory.len(), alive.get(), queue.len());
    assert!(
      len == wanted && alive == wanted,
      "memory kit: it says that it holds {len} items, {alive} are alive, and it is {wanted}. \
       {program:?}"
    );
  }
  let len = queue.len() / 2;
  memory.truncate(len);
  queue.truncate(len);
  let program = format!("It was filled and halved by turns, and then cut to {len}");
  each_is_there(&mut memory, &queue, &program);
  drop(memory);
  assert!(
    alive.get() == 0,
    "memory kit: {} items outlive the memory. {program:?}",
    alive.get()
  );
}

/// `truncate` over items of which one panics when it is dropped: what is left is the beginning of
/// what was there, and nothing is dropped twice.
#[cfg(all(feature = "std", panic = "unwind"))]
#[track_caller]
fn a_drop_may_panic<W: Memory<Counted>>(new: impl Fn() -> W) {
  use std::panic::{AssertUnwindSafe, catch_unwind};

  for bomb in 0..5 {
    for keep in 0..5 {
      let alive = Rc::new(Cell::new(0));
      let mut memory = new();
      // It may refuse one and take the next.
      let mut held = Vec::new();
      for number in 0..5 {
        let took = memory.push(|| {
          let mut item = Counted::new(number, &alive);
          item.bomb = number == bomb;
          item
        });
        if took {
          held.push(number);
        }
      }
      let went = catch_unwind(AssertUnwindSafe(|| memory.truncate(keep)));
      let left = memory.len();
      for i in 0..left {
        let number = memory.get_mut(i).map(|item| {
          item.bomb = false;
          item.number
        });
        assert!(
          number == held.get(i).copied(),
          "memory kit: the drop of item {bomb} panicked in `truncate({keep})`, and then {number:?} \
           stands at {i}"
        );
      }
      assert!(
        alive.get() == left && (went.is_err() || left <= keep),
        "memory kit: the drop of item {bomb} panicked in `truncate({keep})`. It says that {left} \
         items are left, and {} are alive",
        alive.get()
      );
    }
  }
}
