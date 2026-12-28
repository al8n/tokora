macro_rules! packvec_equivalent_impls {
  ($([$($generics:tt)*] $ty:ty = $view:ident;)+) => {$(
    impl<$($generics)*, Other: AsRef<[u8]> + ?Sized> crate::utils::Equivalent<Other> for $ty {
      #[cfg_attr(test, inline)]
      #[cfg_attr(not(test), inline(always))]
      fn equivalent(&self, other: &Other) -> bool {
        self.$view().eq(other.as_ref())
      }
    }
  )+};
}

macro_rules! impl_packvec_equivalent {
  ($packvec:ident) => {
    mod equivalent {
      use crate::utils::cmp::__assert_equivalent_impl;

      const _: () = {
        #[cfg(any(feature = "std", feature = "alloc"))]
        use $packvec::LocalVec;
        use $packvec::{Allocator, InlineSize, Utf8Vec, Vec as PackVec};

        // The bytes decide, not where they are stored: two budgets compare, and so do two allocators.
        packvec_equivalent_impls! {
          [S: InlineSize, A: Allocator] PackVec<u8, S, A> = as_slice;
          [S: InlineSize, A: Allocator] Utf8Vec<S, A> = as_bytes;
        }

        #[cfg(any(feature = "std", feature = "alloc"))]
        packvec_equivalent_impls! {
          [S: InlineSize, A: Allocator] LocalVec<u8, S, A> = as_slice;
        }

        // One budget the handle fills with inline bytes, and one that disables them, so that the
        // impls are resolved for a pair of different budgets as well as for equal ones.
        type Inline = $packvec::DefaultSize;
        type Heap = $packvec::typenum::U0;

        __assert_equivalent_impl::<PackVec<u8, Inline>, str>();
        __assert_equivalent_impl::<PackVec<u8, Inline>, &str>();
        __assert_equivalent_impl::<PackVec<u8, Inline>, [u8]>();
        __assert_equivalent_impl::<str, PackVec<u8, Inline>>();
        __assert_equivalent_impl::<[u8], PackVec<u8, Inline>>();
        __assert_equivalent_impl::<PackVec<u8, Inline>, PackVec<u8, Heap>>();

        __assert_equivalent_impl::<Utf8Vec<Heap>, str>();
        __assert_equivalent_impl::<Utf8Vec<Heap>, &str>();
        __assert_equivalent_impl::<Utf8Vec<Heap>, [u8]>();
        __assert_equivalent_impl::<str, Utf8Vec<Heap>>();
        __assert_equivalent_impl::<[u8], Utf8Vec<Heap>>();
        __assert_equivalent_impl::<Utf8Vec<Heap>, Utf8Vec<Inline>>();
      };
    }
  };
}
