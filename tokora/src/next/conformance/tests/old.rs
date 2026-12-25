//! What the old conformance kit's tests ask that the clauses beside this do not show.

use super::*;

/// A value that is not equal to itself.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Odd(f64);

impl Token<'_> for Odd {
  type Kind = Kind;
  type Error = Bad;

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

  fn kind(&self) -> Kind {
    Kind::Number
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

/// A letter each; `n` is one whose value is no number.
struct Odds;

impl<'inp> Lexer<'inp> for Odds {
  type Offset = usize;
  type Source = str;
  type Token = Odd;
  type State = ();
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    src: &'inp str,
    at: usize,
    (): &mut (),
    out: &mut Aside<Odd, Bad>,
    (): &mut (),
  ) -> Scan<Kind> {
    let Some(&byte) = src.as_bytes().get(at) else {
      return Scan::End { at };
    };
    out.token(Odd(if byte == b'n' { f64::NAN } else { 1.0 }));
    Scan::Token {
      kind: Kind::Number,
      start: at,
      end: at + 1,
    }
  }

  fn token(_: Kind, _: &'inp str) -> Odd {
    Odd(1.0)
  }
}

/// Nothing can be compared with such a token, and the kit says so and does not blame the lexer's
/// scans.
#[test]
fn a_token_that_is_not_equal_to_itself_is_refused() {
  Harness::<Odds>::new().run("aa");
  let told = told(|| Harness::<Odds>::new().run("ana"));
  assert!(
    told.contains("is not equal to itself") && told.contains("`Eq`"),
    "{told}"
  );
}

/// Numbers that stop at the byte before the last one: a whole text that ends elsewhere does not.
struct StopsWhenCut;

impl<'inp> Lexer<'inp> for StopsWhenCut {
  type Offset = usize;
  type Source = str;
  type Token = Tok;
  type State = ();
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    src: &'inp str,
    at: usize,
    (): &mut (),
    out: &mut Aside<Tok, Bad>,
    (): &mut (),
  ) -> Scan<Kind> {
    match src.as_bytes().get(at) {
      None => Scan::End { at },
      Some(b'(') if src.len() == at + 2 => out.halt(Bad(b'('), at, at + 1),
      Some(_) => Scan::Token {
        kind: Kind::Sign,
        start: at,
        end: at + 1,
      },
    }
  }

  fn token(kind: Kind, _: &'inp str) -> Tok {
    Tok(kind, 0)
  }
}

#[test]
fn a_lexer_that_stops_only_where_the_text_is_cut_is_told() {
  let kit = Harness::<StopsWhenCut>::new();
  kit.run("a(bcd");
  let told = told(|| {
    kit.run_cut("a(bcd");
  });
  assert!(told.contains("the text ends as"), "{told}");
}

/// The crate's adapter keeps the contract at a limit of the lexer's too, with a closer that nobody
/// reads behind it. A state that is over its limit from the start gives the kit nothing to compare.
#[cfg(feature = "logos_0_16")]
#[test]
fn a_logos_lexer_at_its_limit_keeps_its_contract() {
  use crate::{
    logos::Logos,
    next::lexer::logos::LogosLexer,
    state::{RecursionLimitExceeded, RecursionLimiter},
  };

  #[derive(Debug, Clone, Default, PartialEq)]
  struct Deep;

  impl From<RecursionLimitExceeded> for Deep {
    fn from(_: RecursionLimitExceeded) -> Self {
      Self
    }
  }

  #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Logos)]
  #[logos(crate = crate::logos, extras = RecursionLimiter, error = Deep)]
  enum Paren {
    #[token("(", |lex| lex.extras.increase())]
    Open,
    #[token(")", |lex| lex.extras.decrease())]
    Close,
  }

  impl core::fmt::Display for Paren {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
      write!(f, "{self:?}")
    }
  }

  impl Token<'_> for Paren {
    type Kind = Self;
    type Error = Deep;

    const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

    fn kind(&self) -> Self {
      *self
    }

    fn is_trivia(&self) -> bool {
      false
    }
  }

  let src: &'static str = "((((((((((((((((((((((((()";
  let limit = RecursionLimiter::with_limitation(24);
  let kit = Harness::<LogosLexer<'_, Paren>>::starting_in(limit);
  kit.run(src);
  kit.run_cut(src);
  let mut tripped = RecursionLimiter::with_limitation(1);
  tripped.increase();
  tripped.increase();
  let kit = Harness::<LogosLexer<'_, Paren>>::starting_in(tripped);
  let told = told(|| kit.run(src));
  assert!(told.contains("nothing was compared"), "{told}");
}

/// The same of a token that the scan does not leave aside, but that is made from its text.
#[test]
fn a_token_made_from_its_text_that_is_not_equal_to_itself_is_refused() {
  let told = told(|| Harness::<Made>::new().run("ana"));
  assert!(
    told.contains("is not equal to itself") && told.contains("`Eq`"),
    "{told}"
  );
}

/// As `Odds`, with the tokens made by [`Lexer::token`].
struct Made;

impl<'inp> Lexer<'inp> for Made {
  type Offset = usize;
  type Source = str;
  type Token = Odd;
  type State = ();
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    src: &'inp str,
    at: usize,
    (): &mut (),
    _: &mut Aside<Odd, Bad>,
    (): &mut (),
  ) -> Scan<Kind> {
    if at == src.len() {
      return Scan::End { at };
    }
    Scan::Token {
      kind: Kind::Number,
      start: at,
      end: at + 1,
    }
  }

  fn token(_: Kind, text: &'inp str) -> Odd {
    Odd(if text == "n" { f64::NAN } else { 1.0 })
  }
}

/// Where every run stops at a limit before it gives an item, nothing has been compared, and a pass
/// would say that something had.
#[test]
fn a_text_on_which_every_run_stops_before_an_item_is_refused() {
  for text in ["%", "%12"] {
    let kit = Harness::<Numbers<NOTHING>>::new();
    let whole = catch_unwind(AssertUnwindSafe(|| kit.run(text)));
    assert!(whole.is_err(), "`run` passes {text:?}");
    let cut = catch_unwind(AssertUnwindSafe(|| kit.run_cut(text)));
    assert!(cut.is_err(), "`run_cut` passes {text:?}");
  }
}
