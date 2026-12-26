//! A guided tour of tokora: from Calc fundamentals to maintained parser programs and lossless CSTs.
//!
//! The fundamentals build **Calc** through tokens and the lexer contract, first parsers and
//! typed errors, combinator composition, kind dispatch, Pratt expressions, backtracking,
//! diagnostics, recovery, partial input, and testing. The applied-parser section then explains
//! the maintained calculator, S-expression, JSON, and C-expression examples. An optional Rowan
//! chapter covers lossless CSTs. Every non-ignored Rust fence is a doctest, so the guide cannot
//! drift quietly from the API. Start at [`ch01_tokens`].
//!
//! Documentation-only: the module defines no items. It is there with `std`, `logos` and `pratt`, which the
//! repository's examples need as well.
//!
#![doc = include_str!("README.md")]
// Some chapters link to the trees and to the checkpoints by hand, which are there with their features and
// on docs.rs.
#![cfg_attr(
  not(all(feature = "rowan_0_17", feature = "unstable-raw")),
  allow(rustdoc::broken_intra_doc_links)
)]

// The chapters are markdown so the same source renders as rustdoc *and* as the mdbook book
// (`tokora/book.toml`); `include_str!` keeps every code block a compiled doctest. The files must
// live inside the package directory or `cargo package` would ship a crate that cannot build.
//
// Each chapter is included as an *inner* attribute of its module: an inner doc attribute resolves
// intra-doc links in the module's own scope, exactly as the `//!` comments it replaced did, so the
// chapters keep linking to each other as `super::chNN_name`.

pub mod ch01_tokens {
  #![doc = include_str!("ch01_tokens.md")]
}

pub mod ch02_parsers {
  #![doc = include_str!("ch02_parsers.md")]
}

pub mod ch03_combinators {
  #![doc = include_str!("ch03_combinators.md")]
}

pub mod ch04_dispatch {
  #![doc = include_str!("ch04_dispatch.md")]
}

pub mod ch05_pratt {
  #![doc = include_str!("ch05_pratt.md")]
}

pub mod ch06_backtracking {
  #![doc = include_str!("ch06_backtracking.md")]
}

pub mod ch07_diagnostics {
  #![doc = include_str!("ch07_diagnostics.md")]
}

pub mod ch08_recovery {
  #![doc = include_str!("ch08_recovery.md")]
}

pub mod ch09_streaming {
  #![doc = include_str!("ch09_streaming.md")]
}

#[cfg(feature = "conformance")]
#[cfg_attr(docsrs, doc(cfg(feature = "conformance")))]
pub mod ch10_testing {
  #![doc = include_str!("ch10_testing.md")]
}

pub mod arch_parsing_engine {
  #![doc = include_str!("arch_parsing_engine.md")]
}

pub mod arch_checkpoint_rewind {
  #![doc = include_str!("arch_checkpoint_rewind.md")]
}

pub mod arch_atomic_emitter {
  #![doc = include_str!("arch_atomic_emitter.md")]
}

#[cfg(feature = "rowan_0_17")]
#[cfg_attr(docsrs, doc(cfg(feature = "rowan_0_17")))]
pub mod arch_event_stream_cst {
  #![doc = include_str!("arch_event_stream_cst.md")]
}

pub mod arch_source_slice {
  #![doc = include_str!("arch_source_slice.md")]
}

pub mod ch11_real_parser {
  #![doc = include_str!("ch11_real_parser.md")]
}

pub mod recipe_custom_lexer {
  #![doc = include_str!("recipe_custom_lexer.md")]
}

pub mod ch12_calculator_example {
  #![doc = include_str!("ch12_calculator_example.md")]
}

pub mod ch13_s_expression_example {
  #![doc = include_str!("ch13_s_expression_example.md")]
}

pub mod ch14_json_example {
  #![doc = include_str!("ch14_json_example.md")]
}

pub mod ch15_c_expression_example {
  #![doc = include_str!("ch15_c_expression_example.md")]
}

#[cfg(feature = "rowan_0_17")]
#[cfg_attr(docsrs, doc(cfg(feature = "rowan_0_17")))]
pub mod ch16_lossless_cst {
  #![doc = include_str!("ch16_lossless_cst.md")]
}

pub mod ref_combinators {
  #![doc = include_str!("ref_combinators.md")]
}

pub mod ref_errors_emitters_context {
  #![doc = include_str!("ref_errors_emitters_context.md")]
}

pub mod ref_vocabulary_macros_features {
  #![doc = include_str!("ref_vocabulary_macros_features.md")]
}

pub mod ref_pratt {
  #![doc = include_str!("ref_pratt.md")]
}

pub mod ref_types_syntax {
  #![doc = include_str!("ref_types_syntax.md")]
}
