#![allow(single_use_lifetimes)]

use crate::utils::{IntoEquivalent, ToEquivalent, to_equivalent::sealed};

// Each conversion copies the input, so it is as infallible as `copy_from_slice` and
// `copy_from_str`: it panics on an input the budget cannot hold. That is an input the handle
// has no storage for, such as one past `INLINE_CAPACITY` when neither `std` nor `alloc` is on, or
// one past the two-word limit of a budget under three machine words.
const _: () = {
  use packvec_0_1::{InlineSize, Utf8Vec, Vec as PackVec};
  use sealed::Sealed;

  impl<S: InlineSize> Sealed<PackVec<u8, S>> for [u8] {}

  impl<S: InlineSize> ToEquivalent<PackVec<u8, S>> for [u8] {
    #[cfg_attr(test, inline)]
    #[cfg_attr(not(test), inline(always))]
    fn to_equivalent(&self) -> PackVec<u8, S> {
      PackVec::copy_from_slice(self)
    }
  }

  impl<S: InlineSize> IntoEquivalent<PackVec<u8, S>> for &[u8] {
    #[cfg_attr(test, inline)]
    #[cfg_attr(not(test), inline(always))]
    fn into_equivalent(self) -> PackVec<u8, S> {
      PackVec::copy_from_slice(self)
    }
  }

  impl<S: InlineSize> Sealed<Utf8Vec<S>> for str {}

  impl<S: InlineSize> ToEquivalent<Utf8Vec<S>> for str {
    #[cfg_attr(test, inline)]
    #[cfg_attr(not(test), inline(always))]
    fn to_equivalent(&self) -> Utf8Vec<S> {
      Utf8Vec::copy_from_str(self)
    }
  }

  impl<S: InlineSize> IntoEquivalent<Utf8Vec<S>> for &str {
    #[cfg_attr(test, inline)]
    #[cfg_attr(not(test), inline(always))]
    fn into_equivalent(self) -> Utf8Vec<S> {
      Utf8Vec::copy_from_str(self)
    }
  }

  // The impls are resolved for one budget with inline bytes and one without.
  fn __assert_packvec_to_equivalent_impl() {
    fn _assert_bytes<T: ToEquivalent<PackVec<u8, S>> + ?Sized, S: InlineSize>() {}
    fn _assert_utf8<T: ToEquivalent<Utf8Vec<S>> + ?Sized, S: InlineSize>() {}

    _assert_bytes::<[u8], packvec_0_1::DefaultSize>();
    _assert_bytes::<&[u8], packvec_0_1::typenum::U0>();
    _assert_utf8::<str, packvec_0_1::DefaultSize>();
    _assert_utf8::<&str, packvec_0_1::typenum::U0>();
  }

  fn __assert_packvec_into_equivalent_impl() {
    fn _assert_bytes<T: IntoEquivalent<PackVec<u8, S>> + ?Sized, S: InlineSize>() {}
    fn _assert_utf8<T: IntoEquivalent<Utf8Vec<S>> + ?Sized, S: InlineSize>() {}

    _assert_bytes::<&[u8], packvec_0_1::DefaultSize>();
    _assert_utf8::<&str, packvec_0_1::typenum::U0>();
  }
};
