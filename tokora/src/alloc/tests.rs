use core::{
  alloc::{AllocError, Allocator, Layout},
  cell::Cell,
  ptr::NonNull,
  sync::atomic::{AtomicUsize, Ordering::Relaxed},
};
use std::{alloc::Global, vec::Vec};

use super::try_box_in;

/// Counts up when it is dropped.
struct Counted<'a>(&'a Cell<usize>);

impl Drop for Counted<'_> {
  fn drop(&mut self) {
    self.0.set(self.0.get() + 1);
  }
}

/// The heap, if there is one. It counts the blocks that are out, and is counted when it is dropped.
struct Blocks<'a> {
  has_memory: bool,
  out: &'a Cell<usize>,
  _counted: Counted<'a>,
}

// SAFETY: every block is the heap's, and goes back there.
unsafe impl Allocator for Blocks<'_> {
  fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
    if !self.has_memory {
      return Err(AllocError);
    }
    self.out.set(self.out.get() + 1);
    Global.allocate(layout)
  }

  unsafe fn deallocate(&self, block: NonNull<u8>, layout: Layout) {
    self.out.set(self.out.get() - 1);
    // SAFETY: the caller's promise is about a block of this allocator, which is one of the heap's.
    unsafe { Global.deallocate(block, layout) }
  }
}

#[derive(Default)]
struct Counts {
  out: Cell<usize>,
  values: Cell<usize>,
  allocators: Cell<usize>,
}

impl Counts {
  fn alloc(&self, has_memory: bool) -> Blocks<'_> {
    Blocks {
      has_memory,
      out: &self.out,
      _counted: Counted(&self.allocators),
    }
  }

  /// Blocks that are out, values and allocators that were dropped.
  fn get(&self) -> [usize; 3] {
    [&self.out, &self.values, &self.allocators].map(Cell::get)
  }
}

#[test]
fn a_box_gives_all_back_once() {
  let counts = Counts::default();
  let boxed = try_box_in((7, Counted(&counts.values)), counts.alloc(true));
  let boxed = boxed.expect("there is memory");
  assert_eq!((boxed.0, counts.get()), (7, [1, 0, 0]));
  drop(boxed);
  assert_eq!(counts.get(), [0, 1, 1]);
}

#[test]
fn without_memory_the_value_and_the_allocator_are_dropped_once() {
  let counts = Counts::default();
  assert!(try_box_in((7, Counted(&counts.values)), counts.alloc(false)).is_err());
  assert_eq!(counts.get(), [0, 1, 1]);
}

#[test]
fn a_value_without_a_size_takes_no_memory() {
  static DROPPED: AtomicUsize = AtomicUsize::new(0);
  #[repr(align(64))]
  struct Nothing;
  impl Drop for Nothing {
    fn drop(&mut self) {
      DROPPED.fetch_add(1, Relaxed);
    }
  }
  let counts = Counts::default();
  let boxed = try_box_in(Nothing, counts.alloc(false)).expect("nothing is asked for");
  assert_eq!((&raw const *boxed).addr() % 64, 0);
  assert_eq!((DROPPED.load(Relaxed), counts.get()), (0, [0, 0, 0]));
  drop(boxed);
  assert_eq!((DROPPED.load(Relaxed), counts.get()), (1, [0, 0, 1]));
}

#[test]
fn a_box_lies_as_its_value_asks() {
  #[repr(align(64))]
  struct Wide<'a> {
    value: u8,
    _counted: Counted<'a>,
  }
  let counts = Counts::default();
  let wide = |value| Wide {
    value,
    _counted: Counted(&counts.values),
  };
  let boxes = (0..9).map(|i| try_box_in(wide(i), counts.alloc(true)));
  let boxes: Result<Vec<_>, _> = boxes.collect();
  let boxes = boxes.expect("there is memory");
  for (i, boxed) in boxes.iter().enumerate() {
    assert_eq!(
      (usize::from(boxed.value), (&raw const **boxed).addr() % 64),
      (i, 0)
    );
  }
  drop(boxes);
  assert_eq!(counts.get(), [0, 9, 9]);
}
