macro_rules! packvec_to_equivalent_tests {
  ($packvec:ident) => {
    mod to_equivalent {
      use $packvec::{
        DefaultSize, SharedSize, Utf8Vec, Vec as PackVec,
        typenum::{U0, U64},
      };

      use crate::utils::{IntoEquivalent, ToEquivalent};

      #[test]
      fn to_equivalent_packvec_bytes() {
        let data: &[u8] = b"hello";
        let result: PackVec<u8, DefaultSize> =
          ToEquivalent::<PackVec<u8, DefaultSize>>::to_equivalent(data);
        assert_eq!(result.as_slice(), data);
      }

      #[test]
      fn to_equivalent_packvec_bytes_wide_budget() {
        let data: &[u8] = b"hello";
        let result: PackVec<u8, U64> = ToEquivalent::<PackVec<u8, U64>>::to_equivalent(data);
        assert_eq!(result.as_slice(), data);
      }

      #[test]
      fn to_equivalent_packvec_utf8() {
        let s: &str = "hello";
        let result: Utf8Vec<DefaultSize> = ToEquivalent::<Utf8Vec<DefaultSize>>::to_equivalent(s);
        assert_eq!(result.as_str(), s);
      }

      #[test]
      fn to_equivalent_packvec_utf8_wide_budget() {
        let s: &str = "hello";
        let result: Utf8Vec<U64> = ToEquivalent::<Utf8Vec<U64>>::to_equivalent(s);
        assert_eq!(result.as_str(), s);
      }

      #[test]
      fn into_equivalent_packvec_bytes() {
        let data: &[u8] = b"world";
        let result: PackVec<u8, DefaultSize> =
          IntoEquivalent::<PackVec<u8, DefaultSize>>::into_equivalent(data);
        assert_eq!(result.as_slice(), data);
      }

      #[test]
      fn into_equivalent_packvec_bytes_wide_budget() {
        let data: &[u8] = b"world";
        let result: PackVec<u8, U64> = IntoEquivalent::<PackVec<u8, U64>>::into_equivalent(data);
        assert_eq!(result.as_slice(), data);
      }

      #[test]
      fn into_equivalent_packvec_utf8() {
        let s: &str = "world";
        let result: Utf8Vec<DefaultSize> =
          IntoEquivalent::<Utf8Vec<DefaultSize>>::into_equivalent(s);
        assert_eq!(result.as_str(), s);
      }

      #[test]
      fn into_equivalent_packvec_utf8_wide_budget() {
        let s: &str = "world";
        let result: Utf8Vec<U64> = IntoEquivalent::<Utf8Vec<U64>>::into_equivalent(s);
        assert_eq!(result.as_str(), s);
      }

      // A `SharedSize` budget takes an input past its inline capacity into shared storage, so none of
      // these conversions panics for lack of capacity: one at the capacity stays inline, and one past it,
      // by a byte or by a wide margin, is copied.
      fn convert_around_the_inline_capacity<S: SharedSize>() {
        for len in [
          PackVec::<u8, S>::INLINE_CAPACITY,
          PackVec::<u8, S>::INLINE_CAPACITY + 1,
          4096,
        ] {
          let bytes: std::vec::Vec<u8> = std::vec![b'x'; len];
          let by_ref: PackVec<u8, S> =
            ToEquivalent::<PackVec<u8, S>>::to_equivalent(bytes.as_slice());
          assert_eq!(by_ref.as_slice(), bytes.as_slice());
          let by_value: PackVec<u8, S> =
            IntoEquivalent::<PackVec<u8, S>>::into_equivalent(bytes.as_slice());
          assert_eq!(by_value.as_slice(), bytes.as_slice());
        }

        for len in [
          Utf8Vec::<S>::INLINE_CAPACITY,
          Utf8Vec::<S>::INLINE_CAPACITY + 1,
          4096,
        ] {
          let text = "y".repeat(len);
          let by_ref: Utf8Vec<S> = ToEquivalent::<Utf8Vec<S>>::to_equivalent(&*text);
          assert_eq!(by_ref.as_str(), text);
          let by_value: Utf8Vec<S> = IntoEquivalent::<Utf8Vec<S>>::into_equivalent(&*text);
          assert_eq!(by_value.as_str(), text);
        }
      }

      #[test]
      fn convert_past_the_inline_capacity_default_budget() {
        convert_around_the_inline_capacity::<DefaultSize>();
      }

      // `U0` has no inline bytes, so every non-empty input is past its capacity.
      #[test]
      fn convert_past_the_inline_capacity_empty_budget() {
        convert_around_the_inline_capacity::<U0>();
      }

      #[test]
      fn convert_past_the_inline_capacity_wide_budget() {
        convert_around_the_inline_capacity::<U64>();
      }
    }
  };
}
