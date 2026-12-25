//! The kit for a memory.

use core::cell::Cell;
use std::{collections::VecDeque, format, rc::Rc, vec::Vec};

use super::Chance;
use crate::next::memory::Memory;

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

/// Checks a memory against a plain queue: what goes in first comes out first, `truncate` keeps the
/// oldest, an item that is refused is never made, and each one that is let go of is dropped once.
///
#[cfg_attr(
  feature = "std",
  doc = "The queue is right also if the drop of an item panics on its way out."
)]
#[cfg_attr(feature = "std", doc = "")]
/// How many items it takes is its own to say. One that takes none is right, too.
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
          let len = chance.below(6) as usize;
          program.push(format!("truncate {len}"));
          memory.truncate(len);
          queue.truncate(len);
        }
        _ => {
          let i = chance.below(6) as usize;
          let (item, wanted) = (memory.get_mut(i), queue.get(i).copied());
          let item = item.map(|item| item.number);
          assert!(
            item == wanted,
            "memory kit: the item at {i} is {wanted:?}, and {item:?} came. {program:?}"
          );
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
  #[cfg(feature = "std")]
  a_drop_may_panic(new);
}

/// `truncate` over items of which one panics when it is dropped: what is left is the beginning of
/// what was there, and nothing is dropped twice.
#[cfg(feature = "std")]
#[track_caller]
fn a_drop_may_panic<W: Memory<Counted>>(new: impl Fn() -> W) {
  use std::panic::{AssertUnwindSafe, catch_unwind};

  for bomb in 0..5 {
    for keep in 0..5 {
      let alive = Rc::new(Cell::new(0));
      let mut memory = new();
      for number in 0..5 {
        memory.push(|| {
          let mut item = Counted::new(number, &alive);
          item.bomb = number == bomb;
          item
        });
      }
      let went = catch_unwind(AssertUnwindSafe(|| memory.truncate(keep)));
      let left = memory.len();
      for i in 0..left {
        let number = memory.get_mut(i).map(|item| {
          item.bomb = false;
          item.number
        });
        assert!(
          number == Some(i as u64),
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
