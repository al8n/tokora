use core::ops::RangeBounds;

use packvec_0_1::{InlineSize, Utf8Vec, Vec as PackVec};

use crate::Source;

impl<S: InlineSize> Source<usize> for PackVec<u8, S> {
  type Slice<'a>
    = PackVec<u8, S>
  where
    Self: 'a;

  #[inline(always)]
  fn is_empty(&self) -> bool {
    <PackVec<u8, S>>::is_empty(self)
  }

  #[inline(always)]
  fn len(&self) -> usize {
    <PackVec<u8, S>>::len(self)
  }

  #[inline(always)]
  fn as_slice(&self) -> Self::Slice<'_> {
    self.clone()
  }

  #[inline(always)]
  fn slice<R>(&self, range: R) -> Option<Self::Slice<'_>>
  where
    R: RangeBounds<usize>,
  {
    // `try_slice` refuses the ranges the other byte sources refuse: one that starts after its
    // end, one past `len`, and one that cannot be written as a half-open range.
    <PackVec<u8, S>>::try_slice(
      self,
      (
        range.start_bound().map(|s| *s),
        range.end_bound().map(|s| *s),
      ),
    )
    .ok()
  }

  #[inline(always)]
  fn is_boundary(&self, index: usize) -> bool {
    <[u8]>::is_boundary(self, index)
  }
}

impl<S: InlineSize> Source<usize> for Utf8Vec<S> {
  type Slice<'a>
    = Utf8Vec<S>
  where
    Self: 'a;

  #[inline(always)]
  fn is_empty(&self) -> bool {
    <Utf8Vec<S>>::is_empty(self)
  }

  #[inline(always)]
  fn len(&self) -> usize {
    <Utf8Vec<S>>::len(self)
  }

  #[inline(always)]
  fn as_slice(&self) -> Self::Slice<'_> {
    self.clone()
  }

  #[inline(always)]
  fn slice<R>(&self, range: R) -> Option<Self::Slice<'_>>
  where
    R: RangeBounds<usize>,
  {
    // `try_slice` refuses a range that is out of bounds or that splits a code point.
    <Utf8Vec<S>>::try_slice(
      self,
      (
        range.start_bound().map(|s| *s),
        range.end_bound().map(|s| *s),
      ),
    )
    .ok()
  }

  /// Rounds `index` **down** to the nearest UTF-8 code point boundary.
  ///
  /// For an index **inside** the source the result is a valid slice position.
  /// Indices at or beyond the end are returned unchanged, matching the byte
  /// sources, and such a result is a valid slice position only when it is exactly `len`.
  ///
  /// Callers that may hold an out-of-range index check it (`is_boundary`, or a bound against
  /// `len`) rather than relying on this to clamp.
  #[inline(always)]
  fn find_boundary(&self, index: usize) -> usize {
    if index >= <Utf8Vec<S>>::len(self) {
      return index;
    }
    let mut index = index;
    while !self.is_char_boundary(index) {
      index -= 1;
    }
    index
  }

  #[inline(always)]
  fn is_boundary(&self, index: usize) -> bool {
    self.is_char_boundary(index)
  }
}
