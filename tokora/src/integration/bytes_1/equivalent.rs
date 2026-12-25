use crate::utils::{Equivalent, cmp::__assert_equivalent_impl};

const _: () = {
  use bytes_1::Bytes;

  impl<Other: AsRef<[u8]> + ?Sized> Equivalent<Other> for Bytes {
    #[cfg_attr(test, inline)]
    #[cfg_attr(not(test), inline(always))]
    fn equivalent(&self, other: &Other) -> bool {
      self.as_ref().eq(other.as_ref())
    }
  }

  __assert_equivalent_impl::<Bytes, str>();
  __assert_equivalent_impl::<Bytes, &str>();
  __assert_equivalent_impl::<Bytes, [u8]>();
  __assert_equivalent_impl::<str, Bytes>();
  __assert_equivalent_impl::<[u8], Bytes>();
};
