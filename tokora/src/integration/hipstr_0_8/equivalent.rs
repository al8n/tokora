use crate::utils::{Equivalent, cmp::__assert_equivalent_impl};

const _: () = {
  use hipstr_0_8::{HipByt, HipStr};

  // `HipStr` implements both `AsRef<str>` and `AsRef<[u8]>`, so `self.as_ref()`
  // is ambiguous; the byte view is selected explicitly to mirror the `Bytes` impl in
  // `integration/bytes_1/equivalent.rs`.
  impl<Other: AsRef<[u8]> + ?Sized> Equivalent<Other> for HipStr<'_> {
    #[cfg_attr(test, inline)]
    #[cfg_attr(not(test), inline(always))]
    fn equivalent(&self, other: &Other) -> bool {
      AsRef::<[u8]>::as_ref(self).eq(other.as_ref())
    }
  }

  impl<Other: AsRef<[u8]> + ?Sized> Equivalent<Other> for HipByt<'_> {
    #[cfg_attr(test, inline)]
    #[cfg_attr(not(test), inline(always))]
    fn equivalent(&self, other: &Other) -> bool {
      AsRef::<[u8]>::as_ref(self).eq(other.as_ref())
    }
  }

  __assert_equivalent_impl::<HipStr<'_>, str>();
  __assert_equivalent_impl::<HipStr<'_>, &str>();
  __assert_equivalent_impl::<HipStr<'_>, [u8]>();
  __assert_equivalent_impl::<str, HipStr<'_>>();
  __assert_equivalent_impl::<[u8], HipStr<'_>>();

  __assert_equivalent_impl::<HipByt<'_>, str>();
  __assert_equivalent_impl::<HipByt<'_>, &str>();
  __assert_equivalent_impl::<HipByt<'_>, [u8]>();
  __assert_equivalent_impl::<str, HipByt<'_>>();
  __assert_equivalent_impl::<[u8], HipByt<'_>>();
};
