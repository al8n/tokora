//! A parser over each backing that a source may be: an attempt that is taken back, and slices that
//! are there when the input is gone.
//!
//! A name is taken by its kind here, and its text asked of the input. `ident()` does not build over
//! any of these backings: it wants their slices to compare with a `&str`, which only `str` and
//! `[u8]` do, though it compares with no word.

use crate::{support::*, surface_words::*};

/// One lexer and one grammar, `name(name, ..)`, over one kind of source.
///
/// The attempt reads a name and finds no `=` behind it, so the input goes back and the call is read
/// from the beginning. What stands after `outlives` is done between the parse and the look at the
/// slices: a backing whose slices are its own lets the source go there.
macro_rules! over {
  (
    $test:ident, $source:ty, source: $make:expr, lent: |$whole:ident| $lent:expr,
    bytes: |$src:ident| $bytes:expr, slice: $show:expr,
    outlives: $after:ident
  ) => {
    mod $test {
      use super::*;

      word_lexer!(Backed, $source, |$src| $bytes);

      type Cx<'a> = FatalContext<'a, Backed, ()>;

      fn name<'inp>(
        inp: &mut Input<'inp, Cx<'inp>>,
      ) -> PResult<'inp, ParseAttempt<tokora::next::SliceOf<'inp, Backed>>, Cx<'inp>> {
        let token = inp.try_expect(|token| token.data.0 == K::Name)?;
        Ok(token.map(|token| inp.text(&token.span)).into())
      }

      #[test]
      fn an_attempt_goes_back_and_the_slices_stay() {
        let src = $make("call(alpha, beta)");
        let (head, args) = {
          let lent: &$source = {
            let $whole = &src;
            $lent
          };
          let mut inp = Input::<Cx<'_>>::new(lent, Fatal);
          let assigned = inp.attempt(|inp| {
            let target = name(inp).ok()?.into_option()?;
            inp.eat(K::Eq).ok()??;
            Some(target)
          });
          assert!(assigned.is_none(), "a call is no assignment");
          assert_eq!(inp.offset(), 0);

          let head = name(&mut inp)
            .expect("no error")
            .into_option()
            .expect("the name");
          let args = name
            .separated_by_comma()
            .delimited_by_parens()
            .collect::<Vec<_>>()
            .parse_input(&mut inp)
            .expect("the arguments");
          assert_eq!(inp.is_end(), Ok(true));
          (head, args)
        };
        over!(@$after src);
        let show = $show;
        assert_eq!(show(&head), b"call");
        assert_eq!(args.len(), 2);
        assert_eq!(show(&args[0]), b"alpha");
        assert_eq!(show(&args[1]), b"beta");
      }
    }
  };
  (@the_source $src:ident) => {
    drop($src);
  };
  (@the_input $src:ident) => {};
}

#[cfg(feature = "bytes_1")]
over!(
  bytes,
  bytes_1::Bytes,
  source: |s: &str| bytes_1::Bytes::copy_from_slice(s.as_bytes()),
  lent: |src| src,
  bytes: |src| &src[..],
  slice: |slice: &bytes_1::Bytes| slice.to_vec(),
  outlives: the_source
);

#[cfg(feature = "bstr_1")]
over!(
  bstr,
  bstr_1::BStr,
  source: |s: &str| s.as_bytes().to_vec(),
  lent: |src| bstr_1::BStr::new(src),
  bytes: |src| &src[..],
  slice: |slice: &&bstr_1::BStr| slice.to_vec(),
  outlives: the_input
);

#[cfg(feature = "hipstr_0_8")]
over!(
  hipstr,
  hipstr_0_8::HipStr<'static>,
  source: |s: &str| hipstr_0_8::HipStr::from(std::string::String::from(s)),
  lent: |src| src,
  bytes: |src| src.as_bytes(),
  slice: |slice: &hipstr_0_8::HipStr<'static>| slice.as_bytes().to_vec(),
  outlives: the_source
);

#[cfg(feature = "hipstr_0_8")]
over!(
  hipbyt,
  hipstr_0_8::HipByt<'static>,
  source: |s: &str| hipstr_0_8::HipByt::from(std::vec::Vec::from(s.as_bytes())),
  lent: |src| src,
  bytes: |src| &src[..],
  slice: |slice: &hipstr_0_8::HipByt<'static>| slice.to_vec(),
  outlives: the_source
);

#[cfg(feature = "packvec_0_1")]
over!(
  packvec_bytes,
  packvec_0_1::Vec<u8>,
  source: |s: &str| packvec_0_1::Vec::<u8>::copy_from_slice(s.as_bytes()),
  lent: |src| src,
  bytes: |src| &src[..],
  slice: |slice: &packvec_0_1::Vec<u8>| slice.to_vec(),
  outlives: the_source
);

#[cfg(feature = "packvec_0_1")]
over!(
  packvec_text,
  packvec_0_1::Utf8Vec,
  source: |s: &str| packvec_0_1::Utf8Vec::copy_from_str(s),
  lent: |src| src,
  bytes: |src| src.as_str().as_bytes(),
  slice: |slice: &packvec_0_1::Utf8Vec| slice.as_str().as_bytes().to_vec(),
  outlives: the_source
);
