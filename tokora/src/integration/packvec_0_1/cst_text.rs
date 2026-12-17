use core::str::Utf8Error;

use packvec_0_1::{InlineSize, Utf8Vec, Vec as PackVec};

use crate::cst::CstText;

impl<S: InlineSize> CstText for PackVec<u8, S> {
  #[inline(always)]
  fn cst_text(&self) -> Result<&str, Utf8Error> {
    core::str::from_utf8(self)
  }
}

impl<S: InlineSize> CstText for Utf8Vec<S> {
  #[inline(always)]
  fn cst_text(&self) -> Result<&str, Utf8Error> {
    Ok(self.as_str())
  }
}
