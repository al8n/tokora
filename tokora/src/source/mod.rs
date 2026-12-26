use core::ops::RangeBounds;

use crate::Slice;

/// The source trait for lexers.
pub trait Source<Cursor>: core::fmt::Debug {
  /// A type this `Source` can be sliced into.
  type Slice<'source>: Slice<'source>
  where
    Self: 'source;

  /// Returns `true` if the source is empty.
  fn is_empty(&self) -> bool;

  /// Length of the source
  fn len(&self) -> Cursor;

  /// Returns the entire source as a slice — the same contents as `slice(..)`.
  fn as_slice(&self) -> Self::Slice<'_>;

  /// Get a slice of the source at given range. This is analogous to
  /// `slice::get(range)`.
  fn slice<R>(&self, range: R) -> Option<Self::Slice<'_>>
  where
    R: RangeBounds<Cursor>;

  /// For `&str` sources, rounds `index` **down** to the closest `char` boundary at or below it,
  /// so the result is a position the source can be sliced at.
  ///
  /// "Closest" is *downward*, not nearest-in-either-direction: rounding up could move past a
  /// caller's intended cut. For binary sources (`&[u8]`) this returns `index` unchanged.
  ///
  /// An index **at or beyond** the end is returned unchanged in every implementation, so the
  /// result is a valid slice position only when the input was in range or exactly `len`. This
  /// is not a bounds check.
  #[inline]
  fn find_boundary(&self, index: Cursor) -> Cursor {
    index
  }

  /// Check if `index` is valid for this `Source`, that is:
  ///
  /// + It's not larger than the byte length of the `Source`.
  /// + (`str` only) It doesn't land in the middle of a UTF-8 code point.
  fn is_boundary(&self, index: Cursor) -> bool;
}

impl Source<usize> for [u8] {
  // Unsized: `&[u8]` addresses the bytes, so an unequal reference proves an unequal source.
  type Slice<'source>
    = &'source [u8]
  where
    Self: 'source;

  #[inline(always)]
  fn is_empty(&self) -> bool {
    <[u8]>::is_empty(self)
  }

  #[inline(always)]
  fn len(&self) -> usize {
    self.len()
  }

  #[inline(always)]
  fn as_slice(&self) -> Self::Slice<'_> {
    self
  }

  #[inline(always)]
  fn slice<R>(&self, range: R) -> Option<Self::Slice<'_>>
  where
    R: RangeBounds<usize>,
  {
    self.get((
      range.start_bound().map(|s| *s),
      range.end_bound().map(|s| *s),
    ))
  }

  #[inline(always)]
  fn is_boundary(&self, index: usize) -> bool {
    index <= self.len()
  }
}

impl Source<usize> for str {
  // Unsized: `&str` addresses the bytes, so an unequal reference proves an unequal source.
  type Slice<'source>
    = &'source str
  where
    Self: 'source;

  #[inline(always)]
  fn is_empty(&self) -> bool {
    <str>::is_empty(self)
  }

  #[inline(always)]
  fn len(&self) -> usize {
    <str>::len(self)
  }

  #[inline(always)]
  fn as_slice(&self) -> Self::Slice<'_> {
    self
  }

  #[inline(always)]
  fn slice<R>(&self, range: R) -> Option<Self::Slice<'_>>
  where
    R: RangeBounds<usize>,
  {
    self.get((
      range.start_bound().map(|s| *s),
      range.end_bound().map(|s| *s),
    ))
  }

  /// Rounds `index` **down** to the nearest UTF-8 code point boundary.
  ///
  /// For an index **inside** the source the result is a valid slice position.
  /// Indices at or beyond the end are returned unchanged, matching the byte
  /// sources — and such a result is a valid slice position only when it is exactly `len`. The
  /// previous wording claimed the result is "always a valid slice position" *and* that
  /// out-of-range indices come back unchanged, which cannot both be true: `len + 1` comes back
  /// unchanged and is not a slice position.
  ///
  /// Callers that may hold an out-of-range index check it (`is_boundary`, or a bound against
  /// `len`) rather than relying on this to clamp.
  #[inline(always)]
  fn find_boundary(&self, index: usize) -> usize {
    if index >= <str>::len(self) {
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

macro_rules! impl_source_for_borrowed {
  ($target:ty) => {
    impl<'data> Source<usize> for &'data $target {
      type Slice<'source>
        = <$target as Source<usize>>::Slice<'data>
      where
        Self: 'source;

      #[inline(always)]
      fn is_empty(&self) -> bool {
        <$target as Source<usize>>::is_empty(*self)
      }

      #[inline(always)]
      fn len(&self) -> usize {
        <$target as Source<usize>>::len(*self)
      }

      #[inline(always)]
      fn as_slice(&self) -> Self::Slice<'_> {
        <$target as Source<usize>>::as_slice(*self)
      }

      #[inline(always)]
      fn slice<R>(&self, range: R) -> Option<Self::Slice<'_>>
      where
        R: RangeBounds<usize>,
      {
        <$target as Source<usize>>::slice(*self, range)
      }

      #[inline(always)]
      fn find_boundary(&self, index: usize) -> usize {
        <$target as Source<usize>>::find_boundary(*self, index)
      }

      #[inline(always)]
      fn is_boundary(&self, index: usize) -> bool {
        <$target as Source<usize>>::is_boundary(*self, index)
      }
    }
  };
}

impl_source_for_borrowed!([u8]);
impl_source_for_borrowed!(str);

#[cfg(test)]
#[cfg(any(feature = "std", feature = "alloc"))]
mod tests;
