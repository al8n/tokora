//! A token that is nothing, for tests of what every token has.

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, derive_more::Display)]
#[display("DummyToken")]
pub(crate) struct DummyToken;

impl Token<'_> for DummyToken {
  type Kind = Self;
  type Error = ();

  const SCAN_LOOKAHEAD: crate::ScanLookahead = crate::ScanLookahead::Unbounded;

  #[inline(always)]
  fn kind(&self) -> Self::Kind {
    *self
  }

  #[inline(always)]
  fn is_trivia(&self) -> bool {
    true
  }
}

impl PunctuatorToken<'_> for DummyToken {}
impl LitToken<'_> for DummyToken {}
