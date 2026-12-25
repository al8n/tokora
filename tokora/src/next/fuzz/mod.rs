//! The input under programs of random operations, each checked against an oracle.
//!
//! A program takes tokens, looks ahead, begins branches in branches and keeps them or takes them back,
//! recovers, stops, and goes on. The oracle does the same in the plainest way: it keeps no token and
//! scans every place afresh. After each step both have to agree about the tokens, the errors, the
//! stops, the place, and what the emitter holds. A second kind of program builds a tree, against a
//! model of the tree.
//!
//! A program follows from one number, its seed. When one fails, its seed is printed, and it can be
//! run again alone:
//!
//! ```
//! use tokora::next::fuzz::{Case, run_case, run_seeds};
//!
//! run_seeds(0..32);
//! run_case(Case::from_seed(7));
//! ```
//!
//! [`Op`] is the list of what the programs do, and [`Coverage`] says what a run has done of it.
//! There is no nightly fuzzer behind it: it runs in ordinary tests.

use core::ops::Range;

use super::{
  input::oracle::{
    self,
    lexers::{Before, Lex},
  },
  memory::{Heap, Ring, Slot},
};

mod ops;
#[cfg(test)]
mod tests;

pub use ops::{Coverage, Op};

/// How many seeds are enough to do each [`Op`].
pub const DEFAULT_CORPUS: u64 = 256;

/// The programs of one seed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Case {
  seed: u64,
}

impl Case {
  /// The programs of `seed`.
  #[inline]
  #[must_use]
  pub const fn from_seed(seed: u64) -> Self {
    Self { seed }
  }

  /// Their seed.
  #[inline]
  #[must_use]
  pub const fn seed(self) -> u64 {
    self.seed
  }
}

/// Runs the programs of one seed, and says what they did: over a text and over tokens that were lexed
/// before, with no memory, a small one and a large one, with an emitter that lets the parse go on and
/// one that ends it, and then again with hooks that panic. With the feature `rowan` a tree is built,
/// too.
///
/// # Panics
///
/// If the input and the oracle differ.
pub fn run_case(case: Case) -> Coverage {
  type OfText = Slot<'static, Lex>;
  type OfTokens = Slot<'static, Before>;

  let seed = case.seed;
  let mut coverage = Coverage::new();
  for panics in [false, true] {
    for done in [
      oracle::case::<Lex, ()>(seed, panics),
      oracle::case::<Lex, Ring<OfText, 1>>(seed, panics),
      oracle::case::<Lex, Ring<OfText, 4>>(seed, panics),
      oracle::case::<Lex, Heap<OfText, 3>>(seed, panics),
      oracle::case::<Lex, Heap<OfText>>(seed, panics),
      oracle::case::<Before, Ring<OfTokens, 2>>(seed, panics),
      oracle::case::<Before, Heap<OfTokens>>(seed, panics),
    ] {
      coverage.merge(&done);
    }
  }
  coverage.merge(&oracle::pieces(seed));
  #[cfg(feature = "rowan_0_17")]
  coverage.merge(&super::cst::programs::case(seed));
  coverage
}

/// [`run_case`] for each of `seeds`, and what all of them did.
///
/// # Panics
///
/// At the first seed where the input and the oracle differ.
pub fn run_seeds(seeds: Range<u64>) -> Coverage {
  let mut coverage = Coverage::new();
  for seed in seeds {
    coverage.merge(&run_case(Case::from_seed(seed)));
  }
  coverage
}

/// The seeds of a test: `count` of them, more with `TOKORA_ORACLE`, others with `TOKORA_FROM`, one
/// alone with `TOKORA_SEED`.
#[cfg(test)]
pub(super) fn seeds(count: u64) -> Range<u64> {
  let number = |name| std::env::var(name).ok().and_then(|n| n.parse::<u64>().ok());
  if let Some(seed) = number("TOKORA_SEED") {
    return seed..seed + 1;
  }
  let from = number("TOKORA_FROM").unwrap_or(0);
  from..from + number("TOKORA_ORACLE").unwrap_or(count)
}
