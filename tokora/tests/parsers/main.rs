#![cfg(all(feature = "std", feature = "pratt", feature = "logos_0_16"))]
#![allow(dead_code, single_use_lifetimes)]
#![allow(
  clippy::type_complexity,
  clippy::result_unit_err,
  clippy::unit_arg,
  clippy::useless_conversion,
  clippy::byte_char_slices,
  clippy::reversed_empty_ranges,
  clippy::redundant_closure_call
)]

//! Parsers, combinators, lists, expressions and trees, as a grammar uses them.

#[path = "../common/mod.rs"]
#[allow(dead_code)]
mod common;
#[cfg(feature = "rowan_0_17")]
mod cst_resource_trips;
mod stack_per_level;
#[allow(unused_imports, unused_macros)]
mod support;
mod surface_words;

mod atoms;
mod atoms_lists;
mod boost;
mod bundle_elaboration;
mod capacity_report_timing;
mod cmpl_pins;
mod collector_reuse;
mod combinators;
mod combinators_old;
mod container;
#[cfg(feature = "tinyvec_1")]
mod container_contract;
mod delim_branded_lang;
mod delim_unclosed;
mod delim_wrong_opener_eoi;
mod delimited_edges;
mod delimited_errors;
mod dialect_anchor;
mod dispatch;
mod dropping_emitter_unclosed;
mod emitter;
mod end_state_parity;
mod entry;
mod expect;
mod expect_with_cache;
#[cfg(feature = "rowan_0_17")]
#[allow(dead_code)]
#[path = "../../examples/expr_recovery.rs"]
mod expr_recovery;
#[cfg(feature = "pratt")]
mod flat_fixture;
#[cfg(feature = "pratt")]
mod flat_items;
mod fold;
mod forwarding_discrimination;
mod handler;
mod handler_coverage;
mod handler_extra;
mod input_ref;
mod keyword;
mod languages;
mod lexer_error_paths;
#[cfg(feature = "rowan_0_17")]
mod lossless_session;
mod many;
mod misc;
mod misc_parsers;
mod misc_pratt;
mod missing_separator;
mod nonparser;
mod own_types;
mod padded;
mod parse_input;
mod parser_basic;
mod parser_delim;
mod parser_extra;
#[cfg(feature = "rowan_0_17")]
mod parser_node;
mod parser_pratt;
mod parser_repeated;
mod parser_repeated_delim;
mod parser_repeated_while;
mod place;
mod pratt_adjacent;
mod pratt_end;
mod pratt_flat;
#[cfg(feature = "rowan_0_17")]
mod pratt_flat_cst;
mod pratt_flat_depth;
mod pratt_flat_differential;
mod pratt_floor;
mod pratt_limit;
mod pratt_limit_unit_sink;
mod pratt_prefix_progress;
mod pratt_progress_guard;
#[cfg(feature = "rowan_0_17")]
mod pratt_recovery;
mod pratt_table_channels;
mod pratt_txn_retention;
mod pratt_unsized_lang;
mod probe_close_no_rescan;
mod problem_view;
mod punct;
mod punct_branded_lang;
#[cfg(feature = "unstable-raw")]
mod raw_checkpoints;
mod recover;
mod repeated_delim_extra;
mod repeated_while_max_hook_order;
mod repetition_behavioural_matrix;
mod repetition_diagnostic_order;
mod sep_delim;
mod sep_delim_extra;
mod sep_delim_mutref;
mod sep_parse;
mod sep_parse_extra;
mod sep_parse_mutref;
mod sep_require;
mod sep_while;
mod sep_while_delim;
mod sep_while_delim_extra;
mod sep_while_delim_mutref;
mod sep_while_parse;
mod sep_while_parse_extra;
mod sep_while_parse_mutref;
mod separated;
mod separator_delivery;
mod separator_position;
mod session_points;
mod shape_unclosed;
mod small;
#[cfg(any(feature = "bytes_1", feature = "bstr_1", feature = "hipstr_0_8"))]
mod source_gates;
mod state_machine;
#[cfg(any(
  feature = "heapless_0_9",
  feature = "smallvec_1",
  feature = "tinyvec_1"
))]
mod surface_collections;
mod surface_forms;
mod surface_marks;
#[cfg(any(
  feature = "bytes_1",
  feature = "bstr_1",
  feature = "hipstr_0_8",
  feature = "packvec_0_2",
  feature = "packvec_0_3"
))]
mod surface_sources;
mod surface_unit_error;
mod sync;
mod telling;
mod token_budget;
#[cfg(feature = "rowan_0_17")]
mod tree_of_modes;
#[cfg(feature = "rowan_0_17")]
mod tree_small;
mod trimmed_span;
mod tryshape_terminal_stop;
mod typed_unclosed;
mod unclosed_kind_dispatch;
mod unit_keyword;
mod unit_leaves;
mod unit_misc;
mod unit_recover;
mod unit_select;
mod wapi_b;
mod withheld_head;
