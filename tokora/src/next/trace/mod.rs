//! What a parse does, line by line: the `trace` feature.
//!
//! [`traced`] names a parser. Each run of it prints to stderr where it begins, what the input did
//! meanwhile, and how it ended:
//!
//! ```text
//! > sum  @0 "1 + 2"
//!   > term  @0 "1 + 2"
//!     · next Num 0..1
//!     · take Num 0..1
//!   < term  ok  0..1
//!   · next Plus 2..3
//! ..
//! < sum  ok  0..5
//! ```
//!
//! | line | what happened |
//! |---|---|
//! | `next` | the next token was read. A parser that declines has seen this one |
//! | `look` | a look went further than the next token |
//! | `take` | the next token was taken |
//! | `begin`, `keep`, `back to` | a place was marked, and settled |
//! | `problem`, `error`, `warning`, `skipped` | the emitter was told something |
//! | `stop` | the parse was stopped |
//! | `label` | a [named part](super::combinator::labelled()) of the text begins |
//!
//! The lines are no part of what an emitter holds, so a branch that is taken back leaves them. Without
//! the feature nothing of this is in the program: `traced(name, parser)` is `parser`.

/// Something happened at the input's place. Without the feature it is nothing at all.
#[cfg(feature = "trace")]
macro_rules! trace {
  ($input:expr, $($what:tt)+) => {
    $input.trace(format_args!($($what)+))
  };
}

#[cfg(not(feature = "trace"))]
macro_rules! trace {
  ($($what:tt)+) => {};
}

mod line;

pub use line::traced;

#[cfg(feature = "trace")]
#[cfg_attr(docsrs, doc(cfg(feature = "trace")))]
pub use line::Traced;
#[cfg(all(test, feature = "trace"))]
pub(crate) use line::capture;
#[cfg(feature = "trace")]
pub(crate) use line::write_line;

#[cfg(feature = "trace")]
mod on;

#[cfg(all(test, feature = "trace"))]
mod tests;
