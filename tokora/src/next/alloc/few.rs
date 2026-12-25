//! For tests: memory that runs out after so many pieces.

use core::{
  alloc::{AllocError, Allocator, Layout},
  cell::Cell,
  ptr::NonNull,
};
use std::alloc::Global;

/// Gives as many pieces of the heap as the cell says, and then no more. A list that grows takes a new
/// piece.
#[derive(Debug, Clone, Copy)]
pub(in crate::next) struct Few<'a>(pub(in crate::next) &'a Cell<usize>);

// SAFETY: every piece is the heap's, and goes back there. All clones do the same.
unsafe impl Allocator for Few<'_> {
  fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
    let left = self.0.get().checked_sub(1).ok_or(AllocError)?;
    self.0.set(left);
    Global.allocate(layout)
  }

  unsafe fn deallocate(&self, piece: NonNull<u8>, layout: Layout) {
    // SAFETY: the caller's promise is about a piece of this allocator, which is one of the heap's.
    unsafe { Global.deallocate(piece, layout) }
  }
}
