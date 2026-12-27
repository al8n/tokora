use std::{collections::VecDeque, format};

use super::*;

struct Rng(u64);

impl Rng {
  fn below(&mut self, n: u64) -> u64 {
    self.0 ^= self.0 << 13;
    self.0 ^= self.0 >> 7;
    self.0 ^= self.0 << 17;
    (self.0 >> 11) % n
  }
}

/// It is a queue of at most `cap` items, against one from the standard library.
fn is_a_queue<W: Memory<u32> + NewIn<DefaultAlloc>>(cap: usize) {
  let mut memory = W::new_in(DefaultAlloc::default());
  let mut model = VecDeque::new();
  let mut rng = Rng(77);
  for i in 0..if cfg!(miri) { 200 } else { 20_000 } {
    match rng.below(7) {
      0..=3 => {
        let taken = memory.push(|| i);
        assert_eq!(taken, model.len() < cap);
        if taken {
          model.push_back(i);
        }
      }
      4 | 5 => assert_eq!(memory.pop_front(), model.pop_front()),
      _ => {
        let len = rng.below(12) as usize;
        memory.truncate(len);
        model.truncate(len);
      }
    }
    assert_eq!(memory.len(), model.len());
    assert_eq!(memory.is_empty(), model.is_empty());
    for j in 0..14 {
      assert_eq!(memory.get_mut(j).copied(), model.get(j).copied());
    }
  }
}

#[test]
fn each_is_a_queue() {
  is_a_queue::<()>(0);
  is_a_queue::<Ring<u32, 1>>(1);
  is_a_queue::<Ring<u32, 5>>(5);
  is_a_queue::<Heap<u32, 3>>(3);
  is_a_queue::<Heap<u32>>(usize::MAX);
}

fn keeps_a_queue_after<W: Memory<u32>>(mut memory: W, check: impl FnOnce(&mut W)) {
  for item in [1, 2, 3] {
    assert!(memory.push(|| item));
  }
  assert_eq!(memory.pop_front(), Some(1));
  assert_eq!(memory.pop_front(), Some(2));

  check(&mut memory);
  assert_eq!(memory.len(), 1);
  assert_eq!(memory.get_mut(0).copied(), Some(3));
  assert!(memory.push(|| 4));
  assert_eq!(memory.pop_front(), Some(3));
  assert_eq!(memory.pop_front(), Some(4));
  assert_eq!(memory.pop_front(), None);
}

#[test]
fn an_oversized_index_does_not_change_the_queue() {
  for index in [usize::MAX, usize::MAX - 1] {
    keeps_a_queue_after(Ring::<u32, 4>::default(), |memory| {
      assert!(memory.get_mut(index).is_none())
    });
    let mut slots = [None; 4];
    keeps_a_queue_after(Lent::new(&mut slots), |memory| {
      assert!(memory.get_mut(index).is_none())
    });
    keeps_a_queue_after(Heap::<u32, 4>::default(), |memory| {
      assert!(memory.get_mut(index).is_none())
    });
  }
}

#[test]
fn an_oversized_truncation_does_not_change_the_queue() {
  for len in [usize::MAX, usize::MAX - 1] {
    keeps_a_queue_after(Ring::<u32, 4>::default(), |memory| memory.truncate(len));
    let mut slots = [None; 4];
    keeps_a_queue_after(Lent::new(&mut slots), |memory| memory.truncate(len));
    keeps_a_queue_after(Heap::<u32, 4>::default(), |memory| memory.truncate(len));
  }
}

#[test]
fn a_refusal_does_not_ask_for_the_item() {
  let mut ring: Ring<u32, 1> = Ring::default();
  assert!(ring.push(|| 1));
  assert!(!ring.push(|| unreachable!()));
  assert!(!Memory::<u32>::push(&mut (), || unreachable!()));
}

/// What unwinds, which takes the standard library to catch.
#[cfg(feature = "std")]
mod unwinding {
  use core::cell::Cell;
  use std::{
    boxed::Box,
    panic::{AssertUnwindSafe, catch_unwind},
    rc::Rc,
    vec::Vec,
  };

  use super::*;

  /// Panics when it is dropped, once.
  struct Bomb(Rc<Cell<bool>>);

  impl Drop for Bomb {
    fn drop(&mut self) {
      if self.0.replace(false) {
        std::panic::resume_unwind(Box::new("bomb"));
      }
    }
  }

  /// An item whose `Drop` panics is gone, and those that stay are the right ones.
  fn stays_right<W: Memory<Bomb> + NewIn<DefaultAlloc>>(items: usize) {
    for keep in 0..items {
      for armed in keep..items {
        let mut memory = W::new_in(DefaultAlloc::default());
        let fuses: Vec<_> = (0..items).map(|_| Rc::new(Cell::new(false))).collect();
        for fuse in &fuses {
          assert!(memory.push(|| Bomb(fuse.clone())));
        }
        fuses[armed].set(true);
        assert!(catch_unwind(AssertUnwindSafe(|| memory.truncate(keep))).is_err());
        let left = memory.len();
        for (i, fuse) in fuses.iter().enumerate().take(left) {
          let item = memory.get_mut(i).expect("an item");
          assert!(Rc::ptr_eq(&item.0, fuse));
        }
        assert!(memory.get_mut(left).is_none());
        memory.truncate(keep);
        assert_eq!(memory.len(), keep);
      }
    }
  }

  #[test]
  fn a_panic_leaves_the_queue_right() {
    stays_right::<Ring<Bomb, 4>>(4);
    stays_right::<Heap<Bomb>>(6);
  }
}

#[test]
fn they_show_themselves() {
  let mut ring: Ring<u32, 2> = Ring::default();
  assert!(ring.push(|| 1));
  assert!(format!("{ring:?}").contains("Some(1)"));
  let heap: Heap<u32> = Heap::default();
  assert!(format!("{heap:?}").contains("items"));
}
