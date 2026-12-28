macro_rules! packvec_allocator_tests {
  ($packvec:ident) => {
    mod allocators {
      //! Every handle over an allocator that is not the default one, against the text itself.

      use std::{alloc::System, fmt::Debug, string::String};

      use $packvec::{
        DefaultSize, LocalThinVec, LocalVec, ThinVec, Utf8Vec, Utf8VecMut, Vec as PackVec, VecMut,
        typenum::U0,
      };

      use crate::{Slice, Source, container::Container, utils::Equivalent};

      const TEXT: &str = "h\u{E9}llo, a text that is too long to lie in the handle itself";

      /// Every range of `src` gives what the same range of the text gives, and so does every boundary.
      fn reads_as<'a, S>(src: &'a S, text: &str, view: impl Fn(&S::Slice<'a>) -> std::vec::Vec<u8>)
      where
        S: Source<usize>,
      {
        assert_eq!(
          (src.len(), Source::is_empty(src)),
          (text.len(), text.is_empty())
        );
        assert_eq!(view(&src.as_slice()), text.as_bytes());
        for start in 0..=text.len() + 1 {
          for end in 0..=text.len() + 1 {
            let slice = src.slice(start..end);
            if let Some(slice) = &slice {
              assert_eq!(view(slice), &text.as_bytes()[start..end]);
              assert_eq!(slice.len(), end - start);
            }
            let is_there = match src.is_boundary(1) && src.is_boundary(2) {
              // Bytes have a boundary everywhere.
              true => start <= end && end <= text.len(),
              false => text.get(start..end).is_some(),
            };
            assert_eq!(slice.is_some(), is_there, "{start}..{end}");
          }
        }
      }

      #[test]
      fn a_handle_slices_into_its_own_kind() {
        let bytes = PackVec::<u8, DefaultSize, _>::copy_from_slice_in(TEXT.as_bytes(), System);
        reads_as(&bytes, TEXT, |slice| slice.to_vec());
        let text = Utf8Vec::<U0, _>::copy_from_str_in(TEXT, System);
        reads_as(&text, TEXT, |slice| slice.as_bytes().to_vec());
        let part = Source::slice(&text, 0..1).expect("one byte");
        assert!(part.allocator().is_some(), "it lies in the same block");
      }

      #[test]
      fn a_handle_that_cannot_be_sliced_lends() {
        let thin = ThinVec::from_slice_in(TEXT.as_bytes(), System);
        reads_as(&thin, TEXT, |slice| slice.to_vec());
        let bytes = LocalVec::<u8, DefaultSize, _>::try_from_vec(heap(TEXT)).expect("it is new");
        reads_as(&bytes, TEXT, |slice| slice.to_vec());
        let thin = LocalThinVec::from_slice_in(TEXT.as_bytes(), System);
        reads_as(&thin, TEXT, |slice| slice.to_vec());
        let bytes = VecMut::<u8, DefaultSize, _>::try_copy_from_slice_in(TEXT.as_bytes(), System);
        reads_as(&bytes.expect("there is memory"), TEXT, |slice| {
          slice.to_vec()
        });
        let mut text = Utf8VecMut::<DefaultSize, _>::new_in(System);
        text.push_str(TEXT);
        reads_as(&text, TEXT, |slice| slice.as_bytes().to_vec());
      }

      /// The same bytes are equal, wherever they lie.
      #[test]
      fn two_allocators_compare() {
        let there = Utf8Vec::<DefaultSize, _>::copy_from_str_in(TEXT, System);
        let here = PackVec::<u8, U0>::copy_from_slice(TEXT.as_bytes());
        assert!(there.equivalent(TEXT) && there.equivalent(&here) && here.equivalent(&there));
        assert!(!there.equivalent("h"));
      }

      #[test]
      fn a_mutable_vector_collects() {
        let mut list = VecMut::<String, U0, _>::new_in(System);
        assert!(Container::first(&list).is_none());
        for n in 0..100 {
          assert_eq!(Container::push(&mut list, std::format!("{n}")), Ok(()));
        }
        assert_eq!(
          (Container::len(&list), list.max_capacity()),
          (100, usize::MAX)
        );
        assert_eq!(Container::first(&list).map(String::as_str), Some("0"));
        assert_eq!(Container::last(&list).map(String::as_str), Some("99"));
        let frozen: PackVec<String, U0, System> = list.freeze();
        assert_eq!(frozen.len(), 100);
      }

      fn heap(text: &str) -> std::vec::Vec<u8, System> {
        let mut bytes = std::vec::Vec::new_in(System);
        bytes.extend_from_slice(text.as_bytes());
        bytes
      }

      #[cfg(feature = "rowan_0_17")]
      #[test]
      fn each_has_the_text_of_a_tree() {
        use crate::cst::CstText;

        fn text(of: &(impl CstText + Debug)) -> &str {
          of.cst_text().expect("it is a text")
        }
        assert_eq!(text(&ThinVec::from_slice_in(TEXT.as_bytes(), System)), TEXT);
        assert_eq!(
          text(&Utf8Vec::<U0, _>::copy_from_str_in(TEXT, System)),
          TEXT
        );
        let bytes = PackVec::<u8, U0, _>::copy_from_slice_in(&[b'a', 0xFF], System);
        assert_eq!(
          bytes.cst_text().map_err(|error| error.valid_up_to()),
          Err(1)
        );
      }
    }
  };
}
