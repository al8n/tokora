use packvec_0_1::{DefaultSize, Utf8Vec, Vec as PackVec, typenum::U64};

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
  let result: Utf8Vec<DefaultSize> = IntoEquivalent::<Utf8Vec<DefaultSize>>::into_equivalent(s);
  assert_eq!(result.as_str(), s);
}

#[test]
fn into_equivalent_packvec_utf8_wide_budget() {
  let s: &str = "world";
  let result: Utf8Vec<U64> = IntoEquivalent::<Utf8Vec<U64>>::into_equivalent(s);
  assert_eq!(result.as_str(), s);
}

// A conversion that cannot fit inline is exercised only where heap storage exists.
#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn to_equivalent_packvec_past_the_inline_capacity() {
  let data: std::vec::Vec<u8> = std::vec![b'x'; 4096];
  let bytes: PackVec<u8, DefaultSize> =
    ToEquivalent::<PackVec<u8, DefaultSize>>::to_equivalent(data.as_slice());
  assert_eq!(bytes.as_slice(), data.as_slice());

  let text = "y".repeat(4096);
  let utf8: Utf8Vec<DefaultSize> = ToEquivalent::<Utf8Vec<DefaultSize>>::to_equivalent(&*text);
  assert_eq!(utf8.as_str(), text);
}
