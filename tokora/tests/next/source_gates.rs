//! Today's `bytes_gate`, `bstr_gate` and `hipstr_gate`: a parse runs over each backing that stands
//! for bytes, or for a text. Today each has its own method of `Parse`; the next layer's
//! `parse_slice` and `parse_str` take what derefs to them.

use tokora::next::Parser;

use crate::support::*;

#[derive(Debug, Clone, PartialEq, Logos)]
#[logos(crate = logos, utf8 = false, skip r"[ ]+")]
enum Byte {
  #[regex(r"[a-z]+")]
  Word,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Word;

impl core::fmt::Display for Word {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    f.write_str("word")
  }
}

impl TokenT<'_> for Byte {
  type Kind = Word;
  type Error = ();

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::Unbounded;

  fn kind(&self) -> Word {
    Word
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

type Bytes<'a> = FatalContext<'a, LogosLexer<'a, Byte>, ()>;
type Text<'a> = Cx<'a, ()>;

fn one_word<'inp>(inp: &mut Input<'inp, Text<'inp>>) -> PResult<'inp, bool, Text<'inp>> {
  Ok(inp.next()?.is_some())
}

fn one_byte<'inp>(inp: &mut Input<'inp, Bytes<'inp>>) -> PResult<'inp, bool, Bytes<'inp>> {
  Ok(inp.next()?.is_some())
}

#[cfg(feature = "bytes_1")]
#[test]
fn parse_bytes_available_under_bytes_1() {
  let src = bytes_1::Bytes::from_static(b"abc");
  let out = Parser::<_, Bytes<'_>>::new(one_byte).parse_slice(&src);
  assert_eq!(out, Ok(true));
}

#[cfg(feature = "bstr_1")]
#[test]
fn parse_bstr_available_under_bstr_1() {
  let src = bstr_1::BStr::new(b"abc");
  let out = Parser::<_, Bytes<'_>>::new(one_byte).parse_slice(src);
  assert_eq!(out, Ok(true));
}

#[cfg(feature = "hipstr_0_8")]
#[test]
fn parse_hipstr_available_under_hipstr_0_8() {
  let src = hipstr_0_8::HipStr::borrowed("abc");
  let out = Parser::<_, Text<'_>>::new(one_word).parse_str(&src);
  assert_eq!(out, Ok(true));
}
