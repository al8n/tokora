macro_rules! packvec_lends {
  ($([$($generics:tt)*] $ty:ty: $text:ty = $view:ident;)+) => {$(
    impl<$($generics)*> crate::Source<usize> for $ty {
      type Slice<'a>
        = &'a $text
      where
        Self: 'a;

      #[inline(always)]
      fn is_empty(&self) -> bool {
        <$ty>::is_empty(self)
      }

      #[inline(always)]
      fn len(&self) -> usize {
        <$ty>::len(self)
      }

      #[inline(always)]
      fn as_slice(&self) -> Self::Slice<'_> {
        self.$view()
      }

      #[inline(always)]
      fn slice<R>(&self, range: R) -> Option<Self::Slice<'_>>
      where
        R: core::ops::RangeBounds<usize>,
      {
        <$text as crate::Source<usize>>::slice(self.$view(), range)
      }

      #[inline(always)]
      fn find_boundary(&self, index: usize) -> usize {
        <$text as crate::Source<usize>>::find_boundary(self.$view(), index)
      }

      #[inline(always)]
      fn is_boundary(&self, index: usize) -> bool {
        <$text as crate::Source<usize>>::is_boundary(self.$view(), index)
      }
    }
  )+};
}

macro_rules! impl_packvec_source {
  ($packvec:ident) => {
    mod source {
      use core::ops::RangeBounds;

      use $packvec::{Allocator, InlineSize, ThinVec, Utf8Vec, Utf8VecMut, Vec as PackVec, VecMut};
      #[cfg(any(feature = "std", feature = "alloc"))]
      use $packvec::{LocalThinVec, LocalVec};

      use crate::Source;

      // These two share their bytes, so a slice is a handle of the same kind, and keeps the text alive.

      impl<S: InlineSize, A: Allocator> Source<usize> for PackVec<u8, S, A> {
        type Slice<'a>
          = PackVec<u8, S, A>
        where
          Self: 'a;

        #[inline(always)]
        fn is_empty(&self) -> bool {
          <PackVec<u8, S, A>>::is_empty(self)
        }

        #[inline(always)]
        fn len(&self) -> usize {
          <PackVec<u8, S, A>>::len(self)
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
          <PackVec<u8, S, A>>::try_slice(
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
          <[u8] as Source<usize>>::is_boundary(self, index)
        }
      }

      impl<S: InlineSize, A: Allocator> Source<usize> for Utf8Vec<S, A> {
        type Slice<'a>
          = Utf8Vec<S, A>
        where
          Self: 'a;

        #[inline(always)]
        fn is_empty(&self) -> bool {
          <Utf8Vec<S, A>>::is_empty(self)
        }

        #[inline(always)]
        fn len(&self) -> usize {
          <Utf8Vec<S, A>>::len(self)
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
          <Utf8Vec<S, A>>::try_slice(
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
          <str as Source<usize>>::find_boundary(self.as_str(), index)
        }

        #[inline(always)]
        fn is_boundary(&self, index: usize) -> bool {
          self.is_char_boundary(index)
        }
      }

      // One that cannot be sliced, that is still written to, or whose handles have no `Eq`, lends its text.
      packvec_lends! {
        [A: Allocator] ThinVec<u8, A>: [u8] = as_slice;
        [S: InlineSize, A: Allocator] VecMut<u8, S, A>: [u8] = as_slice;
        [S: InlineSize, A: Allocator] Utf8VecMut<S, A>: str = as_str;
      }

      #[cfg(any(feature = "std", feature = "alloc"))]
      packvec_lends! {
        [S: InlineSize, A: Allocator] LocalVec<u8, S, A>: [u8] = as_slice;
        [A: Allocator] LocalThinVec<u8, A>: [u8] = as_slice;
      }
    }
  };
}
