//! Kits that check a part of one's own against what the input layer builds on.
//!
//! | a part | its kit | what is checked |
//! |---|---|---|
//! | a [`Lexer`](super::Lexer) | [`Harness`] | each clause of its contract, over texts of the caller's, whole and cut at every place |
//! | an [`Emitter`](super::Emitter) | [`emitter_forgets`] | what is taken back is as if it had never been told |
//! | an emitter around another | [`wrapper_forwards`], [`tree_wrapper_forwards`] | the inner one hears of all, whatever the trait gains |
//! | a [`Memory`](super::Memory) | [`memory_keeps_order`] | first in, first out, and what is refused stays the caller's |
//!
//! They are for tests: what is wrong is a panic that says which clause was broken, and where.
//!
//! ```ignore
//! #[test]
//! fn my_lexer_keeps_its_contract() {
//!   for text in ["1 + 2", "\"never closed", "", "é"] {
//!     Harness::<MyLexer>::new().run(text);
//!     Harness::<MyLexer>::new().run_cut(text);
//!   }
//! }
//! ```

mod emitter;
mod lexer;
mod memory;

pub use emitter::{Heard, Recorder, emitter_forgets, tree_wrapper_forwards, wrapper_forwards};
pub use lexer::{Cut, Cuts, Harness};
pub use memory::{Counted, memory_keeps_order};

#[cfg(all(test, feature = "std"))]
mod tests;

/// Pseudo-random numbers: the same for the same seed, on every machine.
struct Chance(u64);

impl Chance {
  const fn new(seed: u64) -> Self {
    Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
  }

  const fn below(&mut self, n: u64) -> u64 {
    self.0 ^= self.0 << 13;
    self.0 ^= self.0 >> 7;
    self.0 ^= self.0 << 17;
    self.0 % n
  }
}
