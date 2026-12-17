use crate::utils::{Equivalent, cmp::__assert_equivalent_impl};

const _: () = {
  use packvec_0_1::{InlineSize, Utf8Vec, Vec as PackVec};

  // `Utf8Vec` implements both `AsRef<str>` and `AsRef<[u8]>`, so `self.as_ref()`
  // is ambiguous; the byte view is selected explicitly to mirror the `HipStr` impls in
  // `integration/hipstr_0_8/equivalent.rs`.
  impl<S: InlineSize> Equivalent<str> for PackVec<u8, S> {
    #[cfg_attr(test, inline)]
    #[cfg_attr(not(test), inline(always))]
    fn equivalent(&self, other: &str) -> bool {
      AsRef::<[u8]>::as_ref(self).eq(other.as_bytes())
    }
  }

  impl<S: InlineSize> Equivalent<[u8]> for PackVec<u8, S> {
    #[cfg_attr(test, inline)]
    #[cfg_attr(not(test), inline(always))]
    fn equivalent(&self, other: &[u8]) -> bool {
      AsRef::<[u8]>::as_ref(self).eq(other)
    }
  }

  // The two budgets are independent: the bytes decide, not where they are stored.
  impl<S: InlineSize, R: InlineSize> Equivalent<PackVec<u8, R>> for PackVec<u8, S> {
    #[cfg_attr(test, inline)]
    #[cfg_attr(not(test), inline(always))]
    fn equivalent(&self, other: &PackVec<u8, R>) -> bool {
      AsRef::<[u8]>::as_ref(self).eq(AsRef::<[u8]>::as_ref(other))
    }
  }

  impl<S: InlineSize> Equivalent<str> for Utf8Vec<S> {
    #[cfg_attr(test, inline)]
    #[cfg_attr(not(test), inline(always))]
    fn equivalent(&self, other: &str) -> bool {
      AsRef::<[u8]>::as_ref(self).eq(other.as_bytes())
    }
  }

  impl<S: InlineSize> Equivalent<[u8]> for Utf8Vec<S> {
    #[cfg_attr(test, inline)]
    #[cfg_attr(not(test), inline(always))]
    fn equivalent(&self, other: &[u8]) -> bool {
      AsRef::<[u8]>::as_ref(self).eq(other)
    }
  }

  impl<S: InlineSize, R: InlineSize> Equivalent<Utf8Vec<R>> for Utf8Vec<S> {
    #[cfg_attr(test, inline)]
    #[cfg_attr(not(test), inline(always))]
    fn equivalent(&self, other: &Utf8Vec<R>) -> bool {
      AsRef::<[u8]>::as_ref(self).eq(AsRef::<[u8]>::as_ref(other))
    }
  }

  // One budget the handle fills with inline bytes, and one that disables them, so that the
  // impls are resolved for a pair of different budgets as well as for equal ones.
  type Inline = packvec_0_1::DefaultSize;
  type Heap = packvec_0_1::typenum::U0;

  __assert_equivalent_impl::<PackVec<u8, Inline>, str>();
  __assert_equivalent_impl::<PackVec<u8, Inline>, [u8]>();
  __assert_equivalent_impl::<str, PackVec<u8, Inline>>();
  __assert_equivalent_impl::<[u8], PackVec<u8, Inline>>();
  __assert_equivalent_impl::<PackVec<u8, Inline>, PackVec<u8, Heap>>();

  __assert_equivalent_impl::<Utf8Vec<Heap>, str>();
  __assert_equivalent_impl::<Utf8Vec<Heap>, [u8]>();
  __assert_equivalent_impl::<str, Utf8Vec<Heap>>();
  __assert_equivalent_impl::<[u8], Utf8Vec<Heap>>();
  __assert_equivalent_impl::<Utf8Vec<Heap>, Utf8Vec<Inline>>();
};
