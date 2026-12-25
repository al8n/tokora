//! What a kept driver holds between two parses. Its stack is of its own, so nobody else can look.

use std::{
  cell::RefCell,
  panic::{AssertUnwindSafe, catch_unwind},
  string::String,
  vec::Vec,
};

use super::*;
use crate::{
  ScanLookahead, SimpleSpan, Token,
  container::Container as _,
  next::{
    Fatal, FatalContext,
    lexer::{Aside, Lexer, Scan},
    pratt::mode::Pending,
  },
};

/// A digit, a `-` or a `^`, each one byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Tok(u8);

impl Token<'_> for Tok {
  type Kind = u8;
  type Error = ();

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::Unbounded;

  fn kind(&self) -> u8 {
    self.0
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

struct Bytes;

impl<'a> Lexer<'a> for Bytes {
  type Offset = usize;
  type Source = str;
  type Token = Tok;
  type State = ();
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(src: &'a str, at: usize, _: &mut (), _: &mut Aside<Tok, ()>, _: &mut ()) -> Scan<u8> {
    match src.as_bytes().get(at) {
      Some(&kind) => Scan::Token {
        kind,
        start: at,
        end: at + 1,
      },
      None => Scan::End { at },
    }
  }

  fn token(kind: u8, _: &'a str) -> Tok {
    Tok(kind)
  }
}

thread_local! {
  /// Each copy and each drop of a precedence.
  static LOG: RefCell<Vec<(char, u8)>> = const { RefCell::new(Vec::new()) };
}

/// A precedence that writes down when it is copied, `c`, and when it is dropped, `d`.
#[derive(Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Logged(u8);

impl Clone for Logged {
  fn clone(&self) -> Self {
    LOG.with_borrow_mut(|log| log.push(('c', self.0)));
    Self(self.0)
  }
}

impl Drop for Logged {
  fn drop(&mut self) {
    LOG.with_borrow_mut(|log| log.push(('d', self.0)));
  }
}

impl PrattPower for Logged {}

struct Expr;

const TABLE: PrattTable<Expr, Logged> = PrattTable::new();

impl PrattToken<'_, Expr, Logged> for Tok {
  fn try_pratt_lhs(&self) -> Option<PrattLHS<(), (), Logged>> {
    match self.0 {
      b'0'..=b'9' => Some(PrattLHS::Operand(())),
      b'-' => Some(PrattLHS::Prefix(Precedenced::new((), Logged(9)))),
      _ => None,
    }
  }

  fn try_pratt_rhs(&self) -> Option<PrattRHS<(), (), (), (), Logged>> {
    let power = Precedenced::new(PrattInfix::Right(()), Logged(7));
    (self.0 == b'^').then_some(PrattRHS::Infix(power))
  }
}

type Cx<'a> = FatalContext<'a, Bytes, ()>;

fn digit<'a>(inp: &mut Input<'a, Cx<'a>>) -> PResult<'a, ParseAttempt<u8>, Cx<'a>> {
  let digit = inp.try_expect(|token| token.data.0.is_ascii_digit())?;
  Ok(digit.map_or(ParseAttempt::Decline, |digit| {
    ParseAttempt::Accept(digit.data.0)
  }))
}

/// Writes the items down. It fails or panics at the item of a given number.
struct Until {
  items: String,
  fails: usize,
  panics: usize,
}

impl Until {
  fn new(fails: usize, panics: usize) -> Self {
    Self {
      items: String::new(),
      fails,
      panics,
    }
  }

  fn hear<'a>(&mut self, item: char) -> PResult<'a, (), Cx<'a>> {
    self.items.push(item);
    assert_ne!(self.items.len(), self.panics, "as asked");
    if self.items.len() == self.fails {
      return Err(().into());
    }
    Ok(())
  }
}

impl<'a> PrattHandler<'a, Logged, u8, Cx<'a>> for Until {
  fn on_prefix(
    &mut self,
    _: &mut Input<'a, Cx<'a>>,
    _: Precedenced<Spelled<'a, Cx<'a>>, Logged>,
  ) -> PResult<'a, (), Cx<'a>> {
    self.hear('-')
  }

  fn on_operand(&mut self, _: &mut Input<'a, Cx<'a>>, operand: u8) -> PResult<'a, (), Cx<'a>> {
    self.hear(char::from(operand))
  }

  fn on_infix(
    &mut self,
    _: &mut Input<'a, Cx<'a>>,
    _: Precedenced<SpelledInfix<'a, Cx<'a>>, Logged>,
  ) -> PResult<'a, (), Cx<'a>> {
    self.hear('^')
  }

  fn on_postfix(
    &mut self,
    _: &mut Input<'a, Cx<'a>>,
    _: Precedenced<Spelled<'a, Cx<'a>>, Logged>,
  ) -> PResult<'a, (), Cx<'a>> {
    unreachable!("there is none in the table")
  }
}

type OnAStack<P> =
  Flat<Expr, Logged, P, Checked<Logged, Open, Kept<DefaultPrattStack<Pending<Logged>>>>>;

fn kept() -> OnAStack<impl for<'a> TryParseInput<'a, Cx<'a>, Output = u8>> {
  flat(TABLE, digit).with_stack(PrattStack::new())
}

/// How many operators the driver holds.
fn held<P>(driver: &OnAStack<P>) -> usize {
  driver.mode.stack().0.len()
}

/// However a parse ends, the next one finds nothing of it.
#[test]
fn a_kept_driver_begins_anew() {
  const NEVER: usize = usize::MAX;
  const CHAIN: &str = "1^2^3^4^5^6^7;";
  let mut driver = kept();
  let mut parse = |text: &str, fails, panics| {
    let mut until = Until::new(fails, panics);
    let went = catch_unwind(AssertUnwindSafe(|| {
      driver.parse_into(&mut Input::new(text, Fatal), &mut until)
    }));
    (went, until.items, held(&driver))
  };
  let (went, items, held) = parse(CHAIN, 9, NEVER);
  assert_eq!(went.ok(), Some(Err(().into())));
  assert_eq!((items.len(), held), (9, 0), "an error empties the stack");
  // The operand `6`, with five operators pending: more than lie in the driver itself.
  let (went, items, held) = parse(CHAIN, NEVER, 11);
  assert!(went.is_err());
  assert_eq!(
    (items.len(), held),
    (11, 5),
    "a panic runs no code of the driver's"
  );
  let (went, items, held) = parse("-1^2;", NEVER, NEVER);
  assert_eq!(went.ok(), Some(Ok(())));
  assert_eq!((items.as_str(), held), ("-1^2", 0));
}

/// What a panic left is dropped before the next parse copies anything: no code of a precedence runs
/// while one of the last parse is still held.
#[test]
fn what_a_panic_left_goes_first() {
  let mut driver = kept();
  let went = catch_unwind(AssertUnwindSafe(|| {
    driver.parse_into(
      &mut Input::new("-1;", Fatal),
      &mut Until::new(usize::MAX, 1),
    )
  }));
  assert!(went.is_err());
  assert_eq!(held(&driver), 1, "the `-`");
  LOG.with_borrow_mut(Vec::clear);
  assert_eq!(
    driver.parse_into(&mut Input::new("1;", Fatal), &mut ()),
    Ok(())
  );
  let log = LOG.take();
  let dropped = log.iter().rposition(|event| *event == ('d', 9));
  let copied = log.iter().position(|event| *event == ('c', 0));
  assert!(dropped.is_some() && dropped < copied, "{log:?}");
}
