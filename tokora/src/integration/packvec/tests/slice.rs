macro_rules! packvec_byte_slice_tests {
  ($modname:ident, $ty:ty) => {
    mod $modname {
      use super::*;

      #[test]
      fn len() {
        let b = <$ty>::copy_from_slice(b"hello");
        assert_eq!(Slice::len(&b), 5);
      }

      #[test]
      fn is_empty() {
        let empty = <$ty>::new();
        assert!(Slice::is_empty(&empty));
        let non_empty = <$ty>::copy_from_slice(b"a");
        assert!(!Slice::is_empty(&non_empty));
      }

      #[test]
      fn iter() {
        let b = <$ty>::copy_from_slice(b"abc");
        let bytes: std::vec::Vec<u8> = Slice::iter(&b).collect();
        assert_eq!(bytes, std::vec![b'a', b'b', b'c']);
      }

      #[test]
      fn positioned_iter() {
        let b = <$ty>::copy_from_slice(b"ab");
        let items: std::vec::Vec<(usize, u8)> = Slice::positioned_iter(&b).collect();
        assert_eq!(items, std::vec![(0, b'a'), (1, b'b')]);
      }

      #[test]
      fn borrowed_slice_forwarding() {
        let b = <$ty>::copy_from_slice(b"abc");
        let b_ref = &b;
        assert_eq!(<&$ty as Slice<'_>>::len(&b_ref), 3);
      }
    }
  };
}

macro_rules! packvec_utf8_slice_tests {
  ($modname:ident, $ty:ty) => {
    mod $modname {
      use super::*;

      #[test]
      fn len() {
        let s = <$ty>::copy_from_str("hello");
        assert_eq!(Slice::len(&s), 5);
      }

      #[test]
      fn is_empty() {
        let empty = <$ty>::new();
        assert!(Slice::is_empty(&empty));
        let non_empty = <$ty>::copy_from_str("a");
        assert!(!Slice::is_empty(&non_empty));
      }

      #[test]
      fn iter() {
        let s = <$ty>::copy_from_str("abc");
        let chars: std::vec::Vec<char> = Slice::iter(&s).collect();
        assert_eq!(chars, std::vec!['a', 'b', 'c']);
      }

      #[test]
      fn positioned_iter() {
        let s = <$ty>::copy_from_str("a\u{00E9}b");
        let items: std::vec::Vec<(usize, char)> = Slice::positioned_iter(&s).collect();
        assert_eq!(items, std::vec![(0, 'a'), (1, '\u{00E9}'), (3, 'b')]);
      }

      #[test]
      fn borrowed_slice_forwarding() {
        let s = <$ty>::copy_from_str("abc");
        let s_ref = &s;
        assert_eq!(<&$ty as Slice<'_>>::len(&s_ref), 3);
      }
    }
  };
}

macro_rules! packvec_slice_tests {
  ($packvec:ident) => {
    mod slice {
      use $packvec::{
        DefaultSize, Utf8Vec, Vec as PackVec,
        typenum::{U0, U64},
      };

      use crate::Slice;

      packvec_byte_slice_tests!(default_budget_bytes, PackVec<u8, DefaultSize>);
      packvec_byte_slice_tests!(wide_budget_bytes, PackVec<u8, U64>);
      packvec_byte_slice_tests!(heap_budget_bytes, PackVec<u8, U0>);

      packvec_utf8_slice_tests!(default_budget_utf8, Utf8Vec<DefaultSize>);
      packvec_utf8_slice_tests!(wide_budget_utf8, Utf8Vec<U64>);
      packvec_utf8_slice_tests!(heap_budget_utf8, Utf8Vec<U0>);
    }
  };
}
