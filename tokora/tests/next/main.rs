#![cfg(all(feature = "std", feature = "combinators", feature = "logos_0_16"))]
#![allow(dead_code, single_use_lifetimes)]
#![allow(
  clippy::type_complexity,
  clippy::result_unit_err,
  clippy::unit_arg,
  clippy::useless_conversion,
  clippy::byte_char_slices,
  clippy::reversed_empty_ranges
)]

//! Today's tests of parsers and combinators, over `tokora::next`.
//!
//! They were moved by `tools/port_tests.py`, and by hand where that says so.

#[path = "../common/mod.rs"]
#[allow(dead_code)]
mod common;
mod support;

mod atoms;
mod combinators;
mod combinators_old;
mod dispatch;
mod expect;
mod expect_with_cache;
mod fold;
mod handler;
mod input_ref;
mod keyword;
mod misc;
mod misc_parsers;
mod nonparser;
mod padded;
mod parse_input;
mod parser_basic;
mod parser_extra;
mod place;
mod punct;
mod recover;
mod sep_delim;
mod sep_parse;
mod sep_require;
mod sep_while_parse;
mod session_points;
mod small;
mod sync;
