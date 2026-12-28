use tokora::SimpleSpan;
/// Tests for `utils` module traits: `IsAsciiChar`, `CharLen`, and `Lexeme` methods.
use tokora::utils::{IsAsciiChar, Lexeme, PositionedChar};

// ── IsAsciiChar for char ──────────────────────────────────────────────────────

#[test]
fn char_is_ascii_char_match() {
  use ascii::AsciiChar;
  let c = 'a';
  assert!(c.is_ascii_char(AsciiChar::a));
}

#[test]
fn char_is_ascii_char_no_match() {
  use ascii::AsciiChar;
  let c = 'b';
  assert!(!c.is_ascii_char(AsciiChar::a));
}

#[test]
fn char_is_ascii_char_non_ascii() {
  use ascii::AsciiChar;
  let c = 'é';
  assert!(!c.is_ascii_char(AsciiChar::a));
}

#[test]
fn char_is_ascii_digit_true() {
  let c = '7';
  assert!(c.is_ascii_digit());
}

#[test]
fn char_is_ascii_digit_false() {
  let c = 'a';
  assert!(!c.is_ascii_digit());
}

#[test]
fn char_one_of_match() {
  use ascii::AsciiChar;
  let c = 'b';
  assert!(c.one_of(&[AsciiChar::a, AsciiChar::b, AsciiChar::c]));
}

#[test]
fn char_one_of_no_match() {
  use ascii::AsciiChar;
  let c = 'z';
  assert!(!c.one_of(&[AsciiChar::a, AsciiChar::b, AsciiChar::c]));
}

// ── IsAsciiChar for u8 ────────────────────────────────────────────────────────

#[test]
fn u8_is_ascii_char_match() {
  use ascii::AsciiChar;
  let b: u8 = b'x';
  assert!(b.is_ascii_char(AsciiChar::x));
}

#[test]
fn u8_is_ascii_char_no_match() {
  use ascii::AsciiChar;
  let b: u8 = b'y';
  assert!(!b.is_ascii_char(AsciiChar::x));
}

#[test]
fn u8_is_ascii_digit_true() {
  let b: u8 = b'5';
  assert!(b.is_ascii_digit());
}

#[test]
fn u8_is_ascii_digit_false() {
  let b: u8 = b'Z';
  assert!(!b.is_ascii_digit());
}

// ── IsAsciiChar for str ───────────────────────────────────────────────────────

#[test]
fn str_is_ascii_char_single_match() {
  use ascii::AsciiChar;
  let s: &str = "x";
  assert!(s.is_ascii_char(AsciiChar::x));
}

#[test]
fn str_is_ascii_char_single_no_match() {
  use ascii::AsciiChar;
  let s: &str = "y";
  assert!(!s.is_ascii_char(AsciiChar::x));
}

#[test]
fn str_is_ascii_char_multi_char() {
  use ascii::AsciiChar;
  let s: &str = "ab";
  assert!(!s.is_ascii_char(AsciiChar::a));
}

#[test]
fn str_is_ascii_digit_single() {
  let s: &str = "3";
  assert!(s.is_ascii_digit());
}

#[test]
fn str_is_ascii_digit_multi() {
  let s: &str = "12";
  assert!(!s.is_ascii_digit());
}

// ── IsAsciiChar for [u8] ──────────────────────────────────────────────────────

#[test]
fn bytes_is_ascii_char_single_match() {
  use ascii::AsciiChar;
  let b: &[u8] = b"x";
  assert!(b.is_ascii_char(AsciiChar::x));
}

#[test]
fn bytes_is_ascii_char_single_no_match() {
  use ascii::AsciiChar;
  let b: &[u8] = b"y";
  assert!(!b.is_ascii_char(AsciiChar::x));
}

#[test]
fn bytes_is_ascii_char_multi() {
  use ascii::AsciiChar;
  let b: &[u8] = b"ab";
  assert!(!b.is_ascii_char(AsciiChar::a));
}

#[test]
fn bytes_is_ascii_digit_single() {
  let b: &[u8] = b"9";
  assert!(b.is_ascii_digit());
}

#[test]
fn bytes_is_ascii_digit_multi() {
  let b: &[u8] = b"99";
  assert!(!b.is_ascii_digit());
}

// ── IsAsciiChar via &T delegation ─────────────────────────────────────────────

#[test]
fn ref_char_is_ascii_char() {
  use ascii::AsciiChar;
  let c = 'a';
  let r = &c;
  assert!(r.is_ascii_char(AsciiChar::a));
}

#[test]
fn ref_char_is_ascii_digit() {
  let c = '5';
  let r = &c;
  assert!(r.is_ascii_digit());
}

#[test]
#[allow(clippy::needless_borrow)]
fn ref_char_one_of() {
  use ascii::AsciiChar;
  let c = 'b';
  assert!((&c).one_of(&[AsciiChar::a, AsciiChar::b]));
}

#[test]
fn ref_u8_is_ascii_char() {
  use ascii::AsciiChar;
  let b: u8 = b'z';
  let r = &b;
  assert!(r.is_ascii_char(AsciiChar::z));
}

#[test]
#[allow(clippy::needless_borrow)]
fn ref_u8_is_ascii_digit() {
  let b: u8 = b'3';

  assert!((&b).is_ascii_digit());
}

// ── IsAsciiChar via &mut T delegation ────────────────────────────────────────

#[test]
fn ref_mut_char_is_ascii_char() {
  use ascii::AsciiChar;
  let mut c = 'a';
  let r = &mut c;
  assert!(r.is_ascii_char(AsciiChar::a));
}

#[test]
fn ref_mut_char_is_ascii_digit() {
  let mut c = '5';
  let r = &mut c;
  assert!(r.is_ascii_digit());
}

#[test]
#[allow(clippy::unnecessary_mut_passed)]
fn ref_mut_char_one_of() {
  use ascii::AsciiChar;
  let mut c = 'b';
  assert!((&mut c).one_of(&[AsciiChar::a, AsciiChar::b]));
}

// ── Lexeme methods ────────────────────────────────────────────────────────────

#[test]
fn lexeme_from_char_constructor() {
  let l: Lexeme<char, usize> = Lexeme::from_char(5, 'x');
  assert!(l.is_char());
  assert_eq!(l.start(), 5);
}

#[test]
fn lexeme_from_range_constructor() {
  let l: Lexeme<char, usize> = Lexeme::from_range(5..10);
  assert!(l.is_range());
  assert_eq!(l.start(), 5);
  assert_eq!(l.end(), 10);
}

#[test]
fn lexeme_from_range_const_constructor() {
  let l: Lexeme<char, usize> = Lexeme::from_range_const(SimpleSpan::new(5, 10));
  assert!(l.is_range());
  assert_eq!(l.start(), 5);
}

#[test]
fn lexeme_start_ref_char() {
  let l: Lexeme<char, usize> = Lexeme::from(PositionedChar::with_position('x', 5usize));
  assert_eq!(l.start_ref(), &5usize);
}

#[test]
fn lexeme_start_ref_range() {
  let l: Lexeme<char, usize> = Lexeme::from(SimpleSpan::new(10usize, 15usize));
  assert_eq!(l.start_ref(), &10usize);
}

#[test]
fn lexeme_end_char() {
  let l: Lexeme<char, usize> = Lexeme::from(PositionedChar::with_position('x', 5usize));
  assert_eq!(l.end(), 6); // 'x' is 1 byte
}

#[test]
fn lexeme_end_char_multibyte() {
  // '€' is 3 bytes in UTF-8
  let l: Lexeme<char, usize> = Lexeme::from(PositionedChar::with_position('€', 10usize));
  assert_eq!(l.end(), 13);
}

#[test]
fn lexeme_map_char_variant() {
  let l: Lexeme<char, usize> = Lexeme::from(PositionedChar::with_position('a', 5usize));
  let upper = l.map(|c| c.to_ascii_uppercase());
  assert_eq!(upper.unwrap_char().char(), 'A');
}

#[test]
fn lexeme_map_range_variant_unchanged() {
  let l: Lexeme<char, usize> = Lexeme::from(SimpleSpan::new(5usize, 10usize));
  let mapped = l.map(|c: char| c.to_ascii_uppercase());
  assert!(mapped.is_range());
}

#[test]
fn lexeme_span_with_char() {
  let l: Lexeme<char, usize> = Lexeme::from(PositionedChar::with_position('€', 10usize));
  let span = l.span_with(|c: &char| c.len_utf8());
  assert_eq!(span.start(), 10);
  assert_eq!(span.end(), 13);
}

#[test]
fn lexeme_span_with_range() {
  let l: Lexeme<char, usize> = Lexeme::from(SimpleSpan::new(5usize, 10usize));
  let span = l.span_with(|_: &char| 1);
  assert_eq!(span, SimpleSpan::new(5, 10));
}

#[test]
fn lexeme_span_char() {
  let l: Lexeme<char, usize> = Lexeme::from(PositionedChar::with_position('x', 5usize));
  assert_eq!(l.span(), SimpleSpan::new(5, 6));
}

#[test]
fn lexeme_span_range() {
  let l: Lexeme<char, usize> = Lexeme::from(SimpleSpan::new(10usize, 15usize));
  assert_eq!(l.span(), SimpleSpan::new(10, 15));
}

#[test]
fn lexeme_display_char() {
  let l: Lexeme<char, usize> = Lexeme::from(PositionedChar::with_position('n', 11usize));
  let s = format!("{l}");
  assert!(s.contains('n'));
}

#[test]
fn lexeme_display_range() {
  let l: Lexeme<char, usize> = Lexeme::from(SimpleSpan::new(5usize, 9usize));
  let s = format!("{l}");
  assert!(!s.is_empty());
}

#[test]
fn lexeme_bump_char() {
  let mut l: Lexeme<char, usize> = Lexeme::from(PositionedChar::with_position('n', 5usize));
  l.bump(&10usize);
  assert_eq!(l.start(), 15);
}

#[test]
fn lexeme_bump_range() {
  let mut l: Lexeme<char, usize> = Lexeme::from(SimpleSpan::new(5usize, 9usize));
  l.bump(&10usize);
  assert_eq!(l.start(), 15);
  assert_eq!(l.end(), 19);
}

// ── std-only tests (CowStr, CowSlice) ─────────────────────────────────────────

#[cfg(feature = "std")]
mod std_utils {
  use std::borrow::Cow;
  use tokora::utils::{CowSlice, CowStr, Expected};

  #[test]
  fn cowstr_ref_into_cow() {
    let s = CowStr::from_static("test");
    let cow: Cow<'static, str> = (&s).into();
    assert_eq!(&*cow, "test");
  }

  #[test]
  fn cowslice_from_ref_borrows() {
    let items: &[i32] = &[1, 2, 3];
    let s = CowSlice::<i32>::from_ref(items);
    assert!(s.is_borrowed());
    assert_eq!(s.as_slice(), &[1, 2, 3]);
  }

  #[test]
  fn cowslice_owns_a_vec() {
    let s = CowSlice::<i32>::Owned(vec![1, 2, 3]);
    assert!(s.is_owned());
    assert_eq!(s.as_slice(), &[1, 2, 3]);
  }

  #[test]
  fn cowslice_to_mut_takes_ownership_once() {
    let items: &[i32] = &[1, 2];
    let mut s = CowSlice::<i32>::from_ref(items);
    s.to_mut().push(3);
    assert!(s.is_owned());
    assert_eq!(s.as_slice(), &[1, 2, 3]);
    assert_eq!(items, &[1, 2]);
  }

  #[test]
  fn cowslice_converts_to_and_from_the_standard_cow() {
    let owned: CowSlice<'_, i32> = vec![1, 2].into();
    assert!(owned.is_owned());
    let copied: Cow<'_, [i32]> = (&owned).into();
    assert_eq!(&*copied, &[1, 2]);

    let borrowed: CowSlice<'_, i32> = Cow::Borrowed(&[3][..]).into();
    assert!(borrowed.is_borrowed());
    let moved: Cow<'_, [i32]> = borrowed.into();
    assert_eq!(&*moved, &[3]);
  }

  #[test]
  fn cowslice_debug_prints_the_slice() {
    let s = CowSlice::<i32>::from_ref(&[1, 2]);
    assert_eq!(format!("{s:?}"), "[1, 2]");
  }

  #[test]
  fn expected_one_of_borrows_its_set() {
    let set: Expected<'_, &str> = Expected::one_of(&["if", "while"]);
    let Expected::OneOf(values) = set else {
      panic!("expected OneOf");
    };
    assert!(values.is_borrowed());
    assert_eq!(values.as_slice(), &["if", "while"]);
  }
}

// ── hipstr `Equivalent` (both directions) ───────────────────────────────────

#[cfg(feature = "hipstr_0_8")]
#[test]
fn hipstr_equivalent_both_directions() {
  use hipstr_0_8::{HipByt, HipStr};
  use tokora::utils::Equivalent;

  // A generic helper whose bound `A: Equivalent<B>` forces the *impl* to
  // exist for the concrete `A`. Plain `hipstr.equivalent(..)` would deref-coerce
  // `HipStr`->`str` and pass even without a `HipStr: Equivalent<_>` impl, so it
  // cannot detect the one-directional-impl bug: method-call syntax would deref-coerce
  // and silently test the blanket impl.
  fn equiv<A, B>(a: &A, b: &B) -> bool
  where
    A: Equivalent<B> + ?Sized,
    B: ?Sized,
  {
    a.equivalent(b)
  }

  let hs = HipStr::from("hello");
  // HipStr on the left (the previously-missing direction).
  assert!(equiv::<HipStr<'_>, str>(&hs, "hello"));
  assert!(!equiv::<HipStr<'_>, str>(&hs, "world"));
  assert!(equiv::<HipStr<'_>, [u8]>(&hs, b"hello"));
  assert!(equiv::<HipStr<'_>, HipStr<'_>>(&hs, &HipStr::from("hello")));
  // str/[u8] on the left (existing blanket direction).
  assert!(equiv::<str, HipStr<'_>>("hello", &hs));
  assert!(equiv::<[u8], HipStr<'_>>(b"hello", &hs));

  let hb = HipByt::from(b"hello".as_slice());
  // HipByt on the left (the previously-missing direction).
  assert!(equiv::<HipByt<'_>, [u8]>(&hb, b"hello"));
  assert!(!equiv::<HipByt<'_>, [u8]>(&hb, b"world"));
  assert!(equiv::<HipByt<'_>, str>(&hb, "hello"));
  assert!(equiv::<HipByt<'_>, HipByt<'_>>(
    &hb,
    &HipByt::from(b"hello".as_slice())
  ));
  // [u8]/str on the left (existing blanket direction).
  assert!(equiv::<[u8], HipByt<'_>>(b"hello", &hb));
  assert!(equiv::<str, HipByt<'_>>("hello", &hb));
}

// ── packvec `Equivalent` (both directions) ──────────────────────────────────

#[cfg(all(
  any(feature = "packvec_0_2", feature = "packvec_0_3"),
  any(feature = "std", feature = "alloc")
))]
macro_rules! packvec_bytes_equiv_matrix {
  ($packvec:ident, $size:ty, $equiv:ident) => {{
    type B = $packvec::Vec<u8, $size>;
    let b = B::copy_from_slice(b"hello");
    // `B` on the left (the previously-missing direction).
    assert!($equiv::<B, str>(&b, "hello"));
    assert!(!$equiv::<B, str>(&b, "world"));
    assert!($equiv::<B, [u8]>(&b, b"hello"));
    assert!(!$equiv::<B, [u8]>(&b, b"world"));
    assert!($equiv::<B, B>(&b, &B::copy_from_slice(b"hello")));
    assert!(!$equiv::<B, B>(&b, &B::copy_from_slice(b"world")));
    // The other budgets compare by their bytes.
    assert!($equiv::<B, $packvec::Vec<u8, $packvec::typenum::U0>>(
      &b,
      &$packvec::Vec::<u8, $packvec::typenum::U0>::copy_from_slice(b"hello")
    ));
    assert!(!$equiv::<B, $packvec::Vec<u8, $packvec::typenum::U64>>(
      &b,
      &$packvec::Vec::<u8, $packvec::typenum::U64>::copy_from_slice(b"world")
    ));
    // str/[u8] on the left (existing blanket direction).
    assert!($equiv::<str, B>("hello", &b));
    assert!($equiv::<[u8], B>(b"hello", &b));
  }};
}

#[cfg(all(
  any(feature = "packvec_0_2", feature = "packvec_0_3"),
  any(feature = "std", feature = "alloc")
))]
macro_rules! packvec_utf8_equiv_matrix {
  ($packvec:ident, $size:ty, $equiv:ident) => {{
    type U = $packvec::Utf8Vec<$size>;
    let u = U::copy_from_str("hello");
    // `U` on the left (the previously-missing direction).
    assert!($equiv::<U, str>(&u, "hello"));
    assert!(!$equiv::<U, str>(&u, "world"));
    assert!($equiv::<U, [u8]>(&u, b"hello"));
    assert!(!$equiv::<U, [u8]>(&u, b"world"));
    assert!($equiv::<U, U>(&u, &U::copy_from_str("hello")));
    assert!(!$equiv::<U, U>(&u, &U::copy_from_str("world")));
    // The other budgets compare by their bytes.
    assert!($equiv::<U, $packvec::Utf8Vec<$packvec::typenum::U0>>(
      &u,
      &$packvec::Utf8Vec::<$packvec::typenum::U0>::copy_from_str("hello")
    ));
    assert!(!$equiv::<U, $packvec::Utf8Vec<$packvec::typenum::U64>>(
      &u,
      &$packvec::Utf8Vec::<$packvec::typenum::U64>::copy_from_str("world")
    ));
    // str/[u8] on the left (existing blanket direction).
    assert!($equiv::<str, U>("hello", &u));
    assert!($equiv::<[u8], U>(b"hello", &u));
  }};
}

// The `U0` budget keeps its bytes on the heap, which `packvec` has under `std` or `alloc`.
#[cfg(all(
  any(feature = "packvec_0_2", feature = "packvec_0_3"),
  any(feature = "std", feature = "alloc")
))]
macro_rules! packvec_equivalent_test {
  ($test_name:ident, $packvec:ident) => {
    #[test]
    fn $test_name() {
      use tokora::utils::Equivalent;
      use $packvec::{
        DefaultSize,
        typenum::{U0, U64},
      };

      // Same rationale as `hipstr_equivalent_both_directions` above: this helper
      // forces the *impl* to be resolved for the concrete `A`, so method-call
      // syntax can't silently deref-coerce past a missing `A: Equivalent<B>` impl.
      fn equiv<A, B>(a: &A, b: &B) -> bool
      where
        A: Equivalent<B> + ?Sized,
        B: ?Sized,
      {
        a.equivalent(b)
      }

      // The byte vector, for a budget that holds the bytes inline, a wider one, and one that holds none.
      packvec_bytes_equiv_matrix!($packvec, DefaultSize, equiv);
      packvec_bytes_equiv_matrix!($packvec, U64, equiv);
      packvec_bytes_equiv_matrix!($packvec, U0, equiv);

      packvec_utf8_equiv_matrix!($packvec, DefaultSize, equiv);
      packvec_utf8_equiv_matrix!($packvec, U64, equiv);
      packvec_utf8_equiv_matrix!($packvec, U0, equiv);
    }
  };
}

#[cfg(all(feature = "packvec_0_2", any(feature = "std", feature = "alloc")))]
packvec_equivalent_test!(packvec_0_2_equivalent_both_directions, packvec_0_2);

#[cfg(all(feature = "packvec_0_3", any(feature = "std", feature = "alloc")))]
packvec_equivalent_test!(packvec_0_3_equivalent_both_directions, packvec_0_3);

#[cfg(all(
  feature = "packvec_0_2",
  feature = "packvec_0_3",
  any(feature = "std", feature = "alloc")
))]
#[test]
fn packvec_0_2_and_0_3_coexist() {
  use tokora::utils::Equivalent;

  let b2 = packvec_0_2::Bytes::copy_from_slice(b"hello");
  let b3 = packvec_0_3::Bytes::copy_from_slice(b"hello");
  let u2 = packvec_0_2::Utf8Bytes::copy_from_str("hello");
  let u3 = packvec_0_3::Utf8Bytes::copy_from_str("hello");

  assert!(b2.equivalent(&b3));
  assert!(b3.equivalent(&b2));
  assert!(u2.equivalent(&u3));
  assert!(u3.equivalent(&u2));
  assert!(b2.equivalent(&u3));
  assert!(u3.equivalent(&b2));
}
