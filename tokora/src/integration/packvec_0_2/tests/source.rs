use packvec_0_2::{
  DefaultSize, InlineSize, Utf8Vec, Vec as PackVec,
  typenum::{U0, U64},
};

use crate::Source;

// The same matrix runs against three budgets: the default, a wide one, and `U0`, which keeps
// every byte out of the handle.

// ── Byte-shaped sources (`PackVec<u8, S>`) ─────────────────────────
//
// They mirror the `bytes_1::Bytes` source matrix: the bound-checked
// `slice` body returns `None` for out-of-bounds ranges, and
// `is_boundary` uses byte (not char) semantics.

macro_rules! byte_source_tests {
  ($modname:ident, $ty:ty) => {
    mod $modname {
      use super::*;

      #[test]
      fn is_empty_on_empty() {
        let src = <$ty>::new();
        assert!(Source::is_empty(&src));
      }

      #[test]
      fn is_empty_on_non_empty() {
        let src = <$ty>::copy_from_slice(b"abc");
        assert!(!Source::is_empty(&src));
      }

      #[test]
      fn len() {
        let src = <$ty>::copy_from_slice(b"hello");
        assert_eq!(Source::len(&src), 5);
      }

      #[test]
      fn len_empty() {
        let src = <$ty>::new();
        assert_eq!(Source::len(&src), 0);
      }

      #[test]
      fn slice_full_range() {
        let src = <$ty>::copy_from_slice(b"abcde");
        let result = Source::slice(&src, 0..5);
        assert_eq!(result.as_deref(), Some(b"abcde".as_slice()));
      }

      #[test]
      fn slice_partial() {
        let src = <$ty>::copy_from_slice(b"abcde");
        let result = Source::slice(&src, 1..3);
        assert_eq!(result.as_deref(), Some(b"bc".as_slice()));
      }

      #[test]
      fn slice_empty_range() {
        let src = <$ty>::copy_from_slice(b"abc");
        let result = Source::slice(&src, 1..1);
        assert_eq!(result.as_deref(), Some(b"".as_slice()));
      }

      #[test]
      fn slice_out_of_bounds() {
        let src = <$ty>::copy_from_slice(b"abc");
        let result = Source::slice(&src, 0..10);
        assert!(result.is_none());
      }

      #[test]
      fn slice_inclusive_range() {
        let src = <$ty>::copy_from_slice(b"abcde");
        let result = Source::slice(&src, 1..=3);
        assert_eq!(result.as_deref(), Some(b"bcd".as_slice()));
      }

      #[test]
      fn slice_unbounded_start() {
        let src = <$ty>::copy_from_slice(b"abcde");
        let result = Source::slice(&src, ..3);
        assert_eq!(result.as_deref(), Some(b"abc".as_slice()));
      }

      #[test]
      fn slice_unbounded_end() {
        let src = <$ty>::copy_from_slice(b"abcde");
        let result = Source::slice(&src, 2..);
        assert_eq!(result.as_deref(), Some(b"cde".as_slice()));
      }

      #[test]
      fn slice_fully_unbounded() {
        let src = <$ty>::copy_from_slice(b"abcde");
        let result = Source::slice(&src, ..);
        assert_eq!(result.as_deref(), Some(b"abcde".as_slice()));
      }

      #[test]
      fn slice_empty_source() {
        let src = <$ty>::new();
        let result = Source::slice(&src, 0..0);
        assert_eq!(result.as_deref(), Some(b"".as_slice()));
      }

      #[test]
      fn slice_empty_source_out_of_range() {
        let src = <$ty>::new();
        let result = Source::slice(&src, 0..1);
        assert!(result.is_none());
      }

      #[test]
      fn is_boundary_valid() {
        let src = <$ty>::copy_from_slice(b"abc");
        assert!(Source::is_boundary(&src, 0));
        assert!(Source::is_boundary(&src, 1));
        assert!(Source::is_boundary(&src, 3));
      }

      #[test]
      fn is_boundary_beyond_len() {
        let src = <$ty>::copy_from_slice(b"abc");
        assert!(!Source::is_boundary(&src, 4));
      }

      #[test]
      fn is_boundary_empty() {
        let src = <$ty>::new();
        assert!(Source::is_boundary(&src, 0));
        assert!(!Source::is_boundary(&src, 1));
      }

      #[test]
      fn find_boundary_returns_index() {
        // Byte sources leave the index unchanged.
        let src = <$ty>::copy_from_slice(b"abc");
        assert_eq!(Source::find_boundary(&src, 2), 2);
      }
    }
  };
}

byte_source_tests!(default_budget_bytes, PackVec<u8, DefaultSize>);
byte_source_tests!(wide_budget_bytes, PackVec<u8, U64>);
byte_source_tests!(heap_budget_bytes, PackVec<u8, U0>);

// ── Str-shaped sources (`Utf8Vec<S>`) ──────────────────────────────
//
// They mirror the `&str` / `HipStr` source matrix: `slice` returns `None`
// for out-of-bounds ranges AND for ranges that split a code point, and
// `is_boundary` / `find_boundary` use char-boundary semantics.

macro_rules! utf8_source_tests {
  ($modname:ident, $ty:ty) => {
    mod $modname {
      use super::*;

      #[test]
      fn is_empty_on_empty() {
        let src = <$ty>::new();
        assert!(Source::is_empty(&src));
      }

      #[test]
      fn is_empty_on_non_empty() {
        let src = <$ty>::copy_from_str("abc");
        assert!(!Source::is_empty(&src));
      }

      #[test]
      fn len() {
        let src = <$ty>::copy_from_str("hello");
        assert_eq!(Source::len(&src), 5);
      }

      #[test]
      fn len_empty() {
        let src = <$ty>::new();
        assert_eq!(Source::len(&src), 0);
      }

      #[test]
      fn len_multibyte() {
        // Each emoji is 4 bytes in UTF-8.
        let src = <$ty>::copy_from_str("\u{1F600}");
        assert_eq!(Source::len(&src), 4);
      }

      #[test]
      fn slice_full_range() {
        let src = <$ty>::copy_from_str("abcde");
        let result = Source::slice(&src, 0..5);
        assert_eq!(result.as_deref(), Some("abcde"));
      }

      #[test]
      fn slice_partial() {
        let src = <$ty>::copy_from_str("abcde");
        let result = Source::slice(&src, 1..3);
        assert_eq!(result.as_deref(), Some("bc"));
      }

      #[test]
      fn slice_empty() {
        let src = <$ty>::copy_from_str("abc");
        let result = Source::slice(&src, 1..1);
        assert_eq!(result.as_deref(), Some(""));
      }

      #[test]
      fn slice_out_of_bounds() {
        let src = <$ty>::copy_from_str("abc");
        let result = Source::slice(&src, 0..10);
        assert!(result.is_none());
      }

      #[test]
      fn slice_on_non_boundary_returns_none() {
        // 2-byte char: the second byte is not a valid boundary.
        let src = <$ty>::copy_from_str("\u{00E9}abc"); // e-acute (2 bytes) + abc
        let result = Source::slice(&src, 0..1);
        assert!(result.is_none());
      }

      #[test]
      fn is_boundary_at_char_boundaries() {
        let src = <$ty>::copy_from_str("\u{00E9}a"); // 2-byte char + 1-byte char
        assert!(Source::is_boundary(&src, 0));
        assert!(!Source::is_boundary(&src, 1)); // middle of 2-byte char
        assert!(Source::is_boundary(&src, 2)); // start of 'a'
        assert!(Source::is_boundary(&src, 3)); // end
      }

      #[test]
      fn is_boundary_at_end() {
        let src = <$ty>::copy_from_str("abc");
        assert!(Source::is_boundary(&src, 3));
      }

      #[test]
      fn is_boundary_beyond_len() {
        let src = <$ty>::copy_from_str("abc");
        assert!(!Source::is_boundary(&src, 4));
      }

      #[test]
      fn find_boundary_rounds_down_multibyte() {
        // "é" is a single 2-byte code point occupying 0..2.
        let src = <$ty>::copy_from_str("\u{00E9}");
        assert_eq!(Source::find_boundary(&src, 1), 0);
      }

      #[test]
      fn find_boundary_rounds_down_after_ascii() {
        // 'a' at 0, "é" at 1..3.
        let src = <$ty>::copy_from_str("a\u{00E9}");
        assert_eq!(Source::find_boundary(&src, 2), 1);
      }

      #[test]
      fn find_boundary_passes_through_boundaries() {
        let src = <$ty>::copy_from_str("a\u{00E9}"); // boundaries at 0, 1, and 3 (== len)
        assert_eq!(Source::find_boundary(&src, 0), 0);
        assert_eq!(Source::find_boundary(&src, 1), 1);
        assert_eq!(Source::find_boundary(&src, 3), 3);
      }

      #[test]
      fn find_boundary_at_and_beyond_len() {
        // index >= len is returned unchanged, symmetric with the byte sources.
        let src = <$ty>::copy_from_str("a\u{00E9}"); // len 3
        assert_eq!(Source::find_boundary(&src, 3), 3);
        assert_eq!(Source::find_boundary(&src, 10), 10);
      }
    }
  };
}

utf8_source_tests!(default_budget_utf8, Utf8Vec<DefaultSize>);
utf8_source_tests!(wide_budget_utf8, Utf8Vec<U64>);
utf8_source_tests!(heap_budget_utf8, Utf8Vec<U0>);

// A source of one budget slices into a source of the same budget.
fn assert_slice_keeps_budget<S: InlineSize>(src: &PackVec<u8, S>) {
  let sliced: Option<PackVec<u8, S>> = Source::slice(src, 1..3);
  assert_eq!(sliced.as_deref(), Some(b"bc".as_slice()));
}

#[test]
fn slice_keeps_the_budget() {
  assert_slice_keeps_budget(&PackVec::<u8, DefaultSize>::copy_from_slice(b"abcde"));
  assert_slice_keeps_budget(&PackVec::<u8, U0>::copy_from_slice(b"abcde"));
}

// Text past the inline capacity of the default budget is held on the heap, and every
// operation of the source still agrees with the string.
#[test]
fn long_text_slices_like_the_string() {
  let text: std::string::String = "\u{00E9}abc".repeat(40);
  let src = Utf8Vec::<DefaultSize>::copy_from_str(&text);
  assert!(text.len() > Utf8Vec::<DefaultSize>::INLINE_CAPACITY);
  assert_eq!(Source::len(&src), text.len());
  for end in 0..=text.len() {
    assert_eq!(Source::is_boundary(&src, end), text.is_char_boundary(end));
    let sliced = Source::slice(&src, 0..end);
    if text.is_char_boundary(end) {
      assert_eq!(sliced.as_deref(), Some(&text[..end]));
    } else {
      assert!(sliced.is_none());
    }
  }
}
