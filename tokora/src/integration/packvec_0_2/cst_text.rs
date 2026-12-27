use core::str::Utf8Error;

use packvec_0_2::{Allocator, InlineSize, ThinVec, Utf8Vec, Utf8VecMut, Vec as PackVec, VecMut};
#[cfg(any(feature = "std", feature = "alloc"))]
use packvec_0_2::{LocalThinVec, LocalVec};

use crate::cst::CstText;

macro_rules! bytes {
  ($([$($generics:tt)*] $ty:ty;)+) => {$(
    impl<$($generics)*> CstText for $ty {
      #[inline(always)]
      fn cst_text(&self) -> Result<&str, Utf8Error> {
        core::str::from_utf8(self.as_slice())
      }
    }
  )+};
}

bytes! {
  [S: InlineSize, A: Allocator] PackVec<u8, S, A>;
  [S: InlineSize, A: Allocator] VecMut<u8, S, A>;
  [A: Allocator] ThinVec<u8, A>;
}

#[cfg(any(feature = "std", feature = "alloc"))]
bytes! {
  [S: InlineSize, A: Allocator] LocalVec<u8, S, A>;
  [A: Allocator] LocalThinVec<u8, A>;
}

macro_rules! text {
  ($([$($generics:tt)*] $ty:ty;)+) => {$(
    impl<$($generics)*> CstText for $ty {
      #[inline(always)]
      fn cst_text(&self) -> Result<&str, Utf8Error> {
        Ok(self.as_str())
      }
    }
  )+};
}

text! {
  [S: InlineSize, A: Allocator] Utf8Vec<S, A>;
  [S: InlineSize, A: Allocator] Utf8VecMut<S, A>;
}
