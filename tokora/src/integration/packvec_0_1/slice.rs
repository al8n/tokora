use packvec_0_1::{InlineSize, Utf8Vec, Vec as PackVec};

use crate::Slice;

impl<S: InlineSize> Slice<'_> for PackVec<u8, S> {
  type Char = u8;

  type Iter<'a>
    = core::iter::Copied<core::slice::Iter<'a, u8>>
  where
    Self: 'a;

  type PositionedIter<'a>
    = core::iter::Enumerate<Self::Iter<'a>>
  where
    Self: 'a;

  #[inline(always)]
  fn iter<'a>(&'a self) -> Self::Iter<'a>
  where
    Self: 'a,
  {
    <[u8]>::iter(self).copied()
  }

  #[inline(always)]
  fn positioned_iter<'a>(&'a self) -> Self::PositionedIter<'a>
  where
    Self: 'a,
  {
    <[u8]>::iter(self).copied().enumerate()
  }

  #[inline(always)]
  fn len(&self) -> usize {
    <PackVec<u8, S>>::len(self)
  }
}

impl<S: InlineSize> Slice<'_> for Utf8Vec<S> {
  type Char = char;

  type Iter<'a>
    = core::str::Chars<'a>
  where
    Self: 'a;

  type PositionedIter<'a>
    = core::str::CharIndices<'a>
  where
    Self: 'a;

  #[inline(always)]
  fn iter<'a>(&'a self) -> Self::Iter<'a>
  where
    Self: 'a,
  {
    self.chars()
  }

  #[inline(always)]
  fn positioned_iter<'a>(&'a self) -> Self::PositionedIter<'a>
  where
    Self: 'a,
  {
    self.char_indices()
  }

  #[inline(always)]
  fn len(&self) -> usize {
    <Utf8Vec<S>>::len(self)
  }
}
