macro_rules! packvec_cst_bytes {
  ($([$($generics:tt)*] $ty:ty;)+) => {$(
    impl<$($generics)*> crate::cst::CstText for $ty {
      #[inline(always)]
      fn cst_text(&self) -> Result<&str, core::str::Utf8Error> {
        core::str::from_utf8(self.as_slice())
      }
    }
  )+};
}

macro_rules! packvec_cst_text {
  ($([$($generics:tt)*] $ty:ty;)+) => {$(
    impl<$($generics)*> crate::cst::CstText for $ty {
      #[inline(always)]
      fn cst_text(&self) -> Result<&str, core::str::Utf8Error> {
        Ok(self.as_str())
      }
    }
  )+};
}

macro_rules! impl_packvec_cst_text {
  ($packvec:ident) => {
    mod cst_text {
      use $packvec::{Allocator, InlineSize, ThinVec, Utf8Vec, Utf8VecMut, Vec as PackVec, VecMut};
      #[cfg(any(feature = "std", feature = "alloc"))]
      use $packvec::{LocalThinVec, LocalVec};

      packvec_cst_bytes! {
        [S: InlineSize, A: Allocator] PackVec<u8, S, A>;
        [S: InlineSize, A: Allocator] VecMut<u8, S, A>;
        [A: Allocator] ThinVec<u8, A>;
      }

      #[cfg(any(feature = "std", feature = "alloc"))]
      packvec_cst_bytes! {
        [S: InlineSize, A: Allocator] LocalVec<u8, S, A>;
        [A: Allocator] LocalThinVec<u8, A>;
      }

      packvec_cst_text! {
        [S: InlineSize, A: Allocator] Utf8Vec<S, A>;
        [S: InlineSize, A: Allocator] Utf8VecMut<S, A>;
      }
    }
  };
}
