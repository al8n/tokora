macro_rules! impl_packvec_container {
  ($packvec:ident) => {
    mod container {
      use core::iter::once;

      use $packvec::{Allocator, SharedSize, VecMut};

      use crate::container::Container;

      // At a budget that is `SharedSize` the buffer reaches the heap whatever it holds, so a push is refused
      // only when the allocator has nothing. A smaller one may be full, and there is no saying which it was.
      impl<T, S: SharedSize, A: Allocator> Container<T> for VecMut<T, S, A> {
        #[inline(always)]
        fn max_capacity(&self) -> usize {
          usize::MAX
        }

        #[inline]
        fn push(&mut self, item: T) -> Result<(), T> {
          if self.try_reserve(1).is_err() {
            return Err(item);
          }
          self.extend(once(item));
          Ok(())
        }

        #[inline(always)]
        fn first(&self) -> Option<&T> {
          self.as_slice().first()
        }

        #[inline(always)]
        fn last(&self) -> Option<&T> {
          self.as_slice().last()
        }

        #[inline(always)]
        fn len(&self) -> usize {
          <VecMut<T, S, A>>::len(self)
        }
      }
    }
  };
}
