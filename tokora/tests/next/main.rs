#![cfg(all(feature = "std", feature = "combinators", feature = "logos_0_16"))]
#![allow(clippy::type_complexity, clippy::result_unit_err)]

//! Today's tests of parsers and combinators, over `tokora::next`.
//!
//! They were moved by `tools/port_tests.py`, and by hand where that says so.

#[path = "../common/mod.rs"]
#[allow(dead_code)]
mod common;
mod support;

mod atoms;
mod combinators;
mod dispatch;
mod expect;
mod fold;
mod misc_parsers;
mod padded;
mod recover;
mod small;
