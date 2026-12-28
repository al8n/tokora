macro_rules! packvec_cst_text_tests {
  ($packvec:ident) => {
    mod cst_text {
      use $packvec::{
        DefaultSize, SharedSize, Utf8Vec, Vec as PackVec,
        typenum::{U0, U64},
      };

      use crate::cst::CstText;

      // Six bytes, with a two-byte character.
      const SHORT: &str = "h\u{e9}llo";

      fn bytes_are_validated<S: SharedSize>() {
        let valid = PackVec::<u8, S>::copy_from_slice(SHORT.as_bytes());
        assert_eq!(CstText::cst_text(&valid), Ok(SHORT));

        // Past every budget's inline capacity, so the bytes are in shared storage.
        let long = "\u{e9}".repeat(2048);
        let valid = PackVec::<u8, S>::copy_from_slice(long.as_bytes());
        assert_eq!(CstText::cst_text(&valid), Ok(long.as_str()));

        let invalid = PackVec::<u8, S>::copy_from_slice(&[b'a', 0xff, b'b']);
        let error = CstText::cst_text(&invalid).unwrap_err();
        assert_eq!(error.valid_up_to(), 1);
      }

      fn utf8_is_returned_as_is<S: SharedSize>() {
        let short = Utf8Vec::<S>::copy_from_str(SHORT);
        assert_eq!(CstText::cst_text(&short), Ok(SHORT));

        let long = "\u{e9}".repeat(2048);
        let long_text = Utf8Vec::<S>::copy_from_str(&long);
        assert_eq!(CstText::cst_text(&long_text), Ok(long.as_str()));

        let empty = Utf8Vec::<S>::new();
        assert_eq!(CstText::cst_text(&empty), Ok(""));
      }

      #[test]
      fn cst_text_bytes_default_budget() {
        bytes_are_validated::<DefaultSize>();
      }

      #[test]
      fn cst_text_bytes_empty_budget() {
        bytes_are_validated::<U0>();
      }

      #[test]
      fn cst_text_bytes_wide_budget() {
        bytes_are_validated::<U64>();
      }

      #[test]
      fn cst_text_utf8_default_budget() {
        utf8_is_returned_as_is::<DefaultSize>();
      }

      #[test]
      fn cst_text_utf8_empty_budget() {
        utf8_is_returned_as_is::<U0>();
      }

      #[test]
      fn cst_text_utf8_wide_budget() {
        utf8_is_returned_as_is::<U64>();
      }
    }
  };
}
