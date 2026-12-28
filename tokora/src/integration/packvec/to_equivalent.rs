macro_rules! impl_packvec_to_equivalent {
  ($packvec:ident) => {
    #[allow(single_use_lifetimes)]
    mod to_equivalent {
      use crate::utils::{IntoEquivalent, ToEquivalent, to_equivalent::sealed};

      // Each conversion copies the input through `copy_from_slice` or `copy_from_str`, which cannot fail
      // for lack of capacity on a `SharedSize` budget: an input that fits inline is stored inline, and a
      // longer one is copied into shared storage. The bound makes a conversion total, and a budget
      // outside it, such as a one-word `Utf8BytesN<8>`, has no impl instead of a panic on its first long
      // input. No budget is `SharedSize` without packvec's `alloc` or `std` and a target with atomic
      // compare-and-swap, so these impls exist only where packvec has shared storage.
      const _: () = {
        use sealed::Sealed;
        use $packvec::{SharedSize, Utf8Vec, Vec as PackVec};

        impl<S: SharedSize> Sealed<PackVec<u8, S>> for [u8] {}

        impl<S: SharedSize> ToEquivalent<PackVec<u8, S>> for [u8] {
          #[cfg_attr(test, inline)]
          #[cfg_attr(not(test), inline(always))]
          fn to_equivalent(&self) -> PackVec<u8, S> {
            PackVec::copy_from_slice(self)
          }
        }

        impl<S: SharedSize> IntoEquivalent<PackVec<u8, S>> for &[u8] {
          #[cfg_attr(test, inline)]
          #[cfg_attr(not(test), inline(always))]
          fn into_equivalent(self) -> PackVec<u8, S> {
            PackVec::copy_from_slice(self)
          }
        }

        impl<S: SharedSize> Sealed<Utf8Vec<S>> for str {}

        impl<S: SharedSize> ToEquivalent<Utf8Vec<S>> for str {
          #[cfg_attr(test, inline)]
          #[cfg_attr(not(test), inline(always))]
          fn to_equivalent(&self) -> Utf8Vec<S> {
            Utf8Vec::copy_from_str(self)
          }
        }

        impl<S: SharedSize> IntoEquivalent<Utf8Vec<S>> for &str {
          #[cfg_attr(test, inline)]
          #[cfg_attr(not(test), inline(always))]
          fn into_equivalent(self) -> Utf8Vec<S> {
            Utf8Vec::copy_from_str(self)
          }
        }

        // The impls are resolved for every `SharedSize` budget, not for named ones: where packvec has
        // no shared storage no budget qualifies, and a named budget would not compile there.
        fn __assert_packvec_to_equivalent_impl<S: SharedSize>() {
          fn _assert_bytes<T: ToEquivalent<PackVec<u8, S>> + ?Sized, S: SharedSize>() {}
          fn _assert_utf8<T: ToEquivalent<Utf8Vec<S>> + ?Sized, S: SharedSize>() {}

          _assert_bytes::<[u8], S>();
          _assert_bytes::<&[u8], S>();
          _assert_utf8::<str, S>();
          _assert_utf8::<&str, S>();
        }

        fn __assert_packvec_into_equivalent_impl<S: SharedSize>() {
          fn _assert_bytes<T: IntoEquivalent<PackVec<u8, S>> + ?Sized, S: SharedSize>() {}
          fn _assert_utf8<T: IntoEquivalent<Utf8Vec<S>> + ?Sized, S: SharedSize>() {}

          _assert_bytes::<&[u8], S>();
          _assert_utf8::<&str, S>();
        }
      };
    }
  };
}
