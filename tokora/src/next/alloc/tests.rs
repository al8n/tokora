use core::cell::Cell;
use std::rc::Rc;

use super::{few::Few, *};

#[test]
fn a_box_is_given_or_the_value_is_dropped() {
  let pieces = Cell::new(1);
  let value = Rc::new(7);
  let boxed = try_box_in(value.clone(), Few(&pieces)).expect("one piece is left");
  assert_eq!((**boxed, Rc::strong_count(&value)), (7, 2));

  assert!(try_box_in(value.clone(), Few(&pieces)).is_none());
  assert_eq!(Rc::strong_count(&value), 2);
  drop(boxed);
  assert_eq!(Rc::strong_count(&value), 1);
}

#[test]
fn a_value_without_a_size_needs_no_memory() {
  let none = Cell::new(0);
  assert_eq!(try_box_in((), Few(&none)).as_deref(), Some(&()));
  let boxed = try_box_in([0_u64; 0], Few(&none)).expect("no piece is asked for");
  assert!(boxed.is_empty() && boxed.as_ptr().is_aligned());
}

#[test]
fn a_box_is_aligned_as_its_value_asks() {
  #[repr(align(64))]
  struct Wide(u8);
  let boxed = try_box_in(Wide(3), DefaultAlloc::default()).expect("the heap has memory");
  assert_eq!((boxed.0, (&raw const *boxed).addr() % 64), (3, 0));
}
