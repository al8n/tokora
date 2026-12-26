//! A probe answers only for the item that recorded it.

use super::*;

/// The state of a vocabulary that records how far it looked, also from a rule that it skips.
#[derive(Debug, Clone, Default)]
struct Seen(Option<Probe>);

impl State for Seen {
  type Error = Bad;

  fn check(&self) -> Result<(), Bad> {
    Ok(())
  }

  fn take_probe(&mut self) -> Option<Probe> {
    self.0.take()
  }
}

fn looks_far(lex: &mut logos::Lexer<'_, Gap>) {
  lex.extras.0 = Some(Probe::new(lex.span().start, lex.span().end + 5));
}

fn skips_and_looks_far(lex: &mut logos::Lexer<'_, Gap>) -> logos::Skip {
  looks_far(lex);
  logos::Skip
}

#[derive(Debug, Clone, PartialEq, logos::Logos)]
#[logos(crate = logos, extras = Seen, error = Bad)]
enum Gap {
  #[regex(" +", skips_and_looks_far)]
  Blank,
  #[regex("[a-z]+")]
  Word,
}

impl Token<'_> for Gap {
  type Kind = Kind;
  type Error = Bad;

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

  fn kind(&self) -> Kind {
    Kind::Word
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

/// A record that lies in the state from before, and one that a skipped rule left in front of the
/// item, say nothing about the item.
#[test]
fn a_probe_of_another_item_is_not_this_ones() {
  let token = |start, end| Scan::Token {
    kind: Kind::Word,
    start,
    end,
  };
  let scan = |src, mut state: Seen| {
    let mut out = Aside::Empty;
    LogosLexer::<Gap>::scan(src, 0, &mut state, &mut out, &mut ())
  };
  assert_eq!(scan("ab", Seen(Some(Probe::new(0, 40)))), token(0, 2));
  assert_eq!(scan(" ab", Seen::default()), token(1, 3));
  assert_eq!(scan(" %", Seen::default()), {
    let mut out = Aside::<Gap, Bad>::Empty;
    out.error(Bad::default(), 1, 2)
  });
}
