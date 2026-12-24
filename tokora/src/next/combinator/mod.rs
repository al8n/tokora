//! Parsers made of others.
//!
//! Most of them are made by a method of [`ParseInput`](super::ParseInput); the types here are what
//! those methods give. A parser that is no function and holds none names its context, so that
//! `expect(Comma).spanned()` leaves nothing open.

mod attempt;
mod label;
mod map;
mod place;
mod then;

pub use attempt::{Accepted, Empty, Fail, FailWith, Opt, Todo, empty, fail, fail_with, opt, todo};
pub use label::{Labelled, labelled};
pub use map::{AndThen, AndThenWith, Ignored, Map, MapWith, Unwrapped, Validate, ValidateWith};
pub use place::{InPlace, InSpan, InText, Padded, PaddedLeft, PaddedRight};
pub use then::{ByRef, IgnoreThen, Then, ThenIgnore, ThenValue};

use super::{
  context::Context,
  failure::{Failure, PResult},
  input::Input,
  parse::{ParseAttempt, ParseInput, ParseState, TryParseInput},
};

#[cfg(all(test, feature = "std", feature = "logos_0_16"))]
mod tests;
