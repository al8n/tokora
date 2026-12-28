//! What the old preview's tests ask of the new one.

extern crate std as host;

use core::fmt;
use host::{format, string::String};

use super::Preview;

struct Fails(&'static str);

impl fmt::Debug for Fails {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(self.0)?;
    Err(fmt::Error)
  }
}

/// A text whose own `Debug` fails is marked so, behind what it wrote.
#[test]
fn a_text_that_cannot_be_shown_is_marked() {
  let shown: String = format!("{}", Preview(Fails("abc")));
  assert_eq!(shown, "abc <fmt error>");
}

/// A text that goes on failing behind the window is one that was cut.
#[test]
fn a_failure_behind_the_window_reads_as_a_cut() {
  let shown = format!("{}", Preview(Fails("0123456789012345678901234567890")));
  assert_eq!(shown, "012345678901234567890123…");
}
