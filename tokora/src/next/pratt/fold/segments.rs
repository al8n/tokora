//! The loop that lays segments of the call stack over a full one. It is there where the crate
//! cannot allocate, and in these tests in every build: at segments of one, two and four operators,
//! every short text comes to what it does over a stack that never refuses.

#[cfg(any(feature = "std", feature = "alloc"))]
use hybrid_arraydeque::typenum::{U1, U2};
use hybrid_arraydeque::{ArrayDeque, typenum::U16};

use super::*;
use crate::{
  ScanLookahead, SimpleSpan, Token,
  error::{NonAssociativeChain, PrattStackFull, UnexpectedEoLhs, UnexpectedEoRhs},
  next::{
    Fatal, FatalContext,
    lexer::{Aside, Lexer, Scan},
    pratt::{PrattTable, flat},
  },
};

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

/// One token for each byte.
struct Bytes;

impl<'inp> Lexer<'inp> for Bytes {
  type Offset = usize;
  type Source = str;
  type Token = Tok;
  type State = ();
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(src: &'inp str, at: usize, _: &mut (), _: &mut Aside<Tok, ()>, _: &mut ()) -> Scan<u8> {
    match src.as_bytes().get(at) {
      Some(&kind) => Scan::Token {
        kind,
        start: at,
        end: at + 1,
      },
      None => Scan::End { at },
    }
  }

  fn token(kind: u8, _: &'inp str) -> Tok {
    Tok(kind)
  }
}

struct Expr;

const TABLE: PrattTable<Expr, u8> = PrattTable::new();

/// | sign | in front of an operand | behind one |
/// |---|---|---|
/// | `1` | operand | |
/// | `-` | prefix, 4 | infix, left, 1 |
/// | `~` | prefix, 1 | |
/// | `*` | | infix, left, 2 |
/// | `^` | | infix, right, 3 |
/// | `<` | | infix that does not associate, 2 |
/// | `!` | | postfix, 5 |
/// | `?` | | postfix, 2 |
impl PrattToken<'_, Expr, u8> for Tok {
  fn try_pratt_lhs(&self) -> Option<PrattLHS<(), (), u8>> {
    match self.0 {
      b'1' => Some(PrattLHS::Operand(())),
      b'-' => Some(PrattLHS::Prefix(Precedenced::new((), 4))),
      b'~' => Some(PrattLHS::Prefix(Precedenced::new((), 1))),
      _ => None,
    }
  }

  fn try_pratt_rhs(&self) -> Option<PrattRHS<(), (), (), (), u8>> {
    let (how, power) = match self.0 {
      b'-' => (PrattInfix::Left(()), 1),
      b'*' => (PrattInfix::Left(()), 2),
      b'^' => (PrattInfix::Right(()), 3),
      b'<' => (PrattInfix::Neither(()), 2),
      b'!' => return Some(PrattRHS::Postfix(Precedenced::new((), 5))),
      b'?' => return Some(PrattRHS::Postfix(Precedenced::new((), 2))),
      _ => return None,
    };
    Some(PrattRHS::Infix(Precedenced::new(how, power)))
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fail {
  Left(usize),
  Right(usize),
  Chain(usize),
  Full { at: usize, capacity: usize },
}

impl From<()> for Fail {
  fn from(_: ()) -> Self {
    unreachable!("every byte is a token")
  }
}

impl From<UnexpectedEoLhs> for Fail {
  fn from(missing: UnexpectedEoLhs) -> Self {
    Self::Left(missing.offset())
  }
}

impl From<UnexpectedEoRhs> for Fail {
  fn from(missing: UnexpectedEoRhs) -> Self {
    Self::Right(missing.offset())
  }
}

impl From<NonAssociativeChain> for Fail {
  fn from(chain: NonAssociativeChain) -> Self {
    Self::Chain(chain.offset())
  }
}

impl From<PrattStackFull> for Fail {
  fn from(full: PrattStackFull) -> Self {
    Self::Full {
      at: full.offset(),
      capacity: full.capacity(),
    }
  }
}

type Cx<'a> = FatalContext<'a, Bytes, Fail>;
type In<'a> = Input<'a, Cx<'a>>;
type Out<'a, T> = PResult<'a, T, Cx<'a>>;
type Signed<'a> = Spelled<'a, Cx<'a>>;
type Frame1<'a> = Frame<'a, Cx<'a>, u64, u8>;

/// Values that need no allocator: a number that says of each fold what it was, and in which order
/// they came.
fn one<'a>(inp: &mut In<'a>) -> Out<'a, ParseAttempt<u64>> {
  Ok(match inp.try_expect(|token| token.data.0 == b'1')? {
    Some(token) => ParseAttempt::Accept(token.span.end() as u64),
    None => ParseAttempt::Decline,
  })
}

fn mix(parts: [u64; 3]) -> u64 {
  let grow = |sum: u64, part: u64| {
    (sum ^ part)
      .wrapping_mul(0x9e37_79b9_7f4a_7c15)
      .rotate_left(23)
  };
  parts.into_iter().fold(7, grow)
}

fn on_prefix<'a>(
  _: &mut In<'a>,
  operand: u64,
  operator: Precedenced<Signed<'a>, u8>,
) -> Out<'a, u64> {
  Ok(mix([operand, operator.token_ref().span.end() as u64, 1]))
}

fn on_infix<'a>(
  _: &mut In<'a>,
  left: u64,
  right: u64,
  operator: Precedenced<PrattInfix<Signed<'a>, Signed<'a>, Signed<'a>>, u8>,
) -> Out<'a, u64> {
  let (PrattInfix::Left(token) | PrattInfix::Right(token) | PrattInfix::Neither(token)) =
    operator.token_ref();
  Ok(mix([left, right, token.span.end() as u64]))
}

fn on_postfix<'a>(
  _: &mut In<'a>,
  operand: u64,
  operator: Precedenced<Signed<'a>, u8>,
) -> Out<'a, u64> {
  Ok(mix([operand, 2, operator.token_ref().span.end() as u64]))
}

fn error<T>(out: Result<T, Failure<Fail>>) -> Result<T, Fail> {
  out.map_err(|failure| match failure {
    Failure::Error(error) => error,
    Failure::Halt(halt) => panic!("{halt}"),
  })
}

/// What a parser comes to over `text`, and where it ends.
macro_rules! over {
  ($text:expr, $inp:ident => $parse:expr) => {{
    let mut inp = In::new($text, Fatal);
    let $inp = &mut inp;
    let out = error($parse);
    (out, inp.offset())
  }};
}

/// A driver over a stack of `$n` operators, with segments of `$n` above it.
#[cfg(any(feature = "std", feature = "alloc"))]
macro_rules! grown {
  ($text:expr, $n:ty) => {{
    let mut driver = flat(TABLE, one)
      .folding(on_prefix, on_infix, on_postfix)
      .with_stack(ArrayDeque::<Frame1<'_>, $n>::new());
    driver.grows = true;
    let came = over!($text, inp => driver.parse_at::<$n>(inp));
    assert_eq!(
      crate::container::Container::len(&driver.stack),
      0,
      "{:?}: the stack is empty",
      $text
    );
    came
  }};
}

/// `N - 2` prefix operators, an operand, and a sign that is in no table.
const fn prefixed<const N: usize>() -> [u8; N] {
  let mut bytes = [b'-'; N];
  bytes[N - 2] = b'1';
  bytes[N - 1] = b';';
  bytes
}

fn text(bytes: &[u8]) -> &str {
  core::str::from_utf8(bytes).expect("the texts are ASCII")
}

/// A cap of a hundred holds a hundred pending operators, and refuses the next. Without an allocator
/// all but four of them lie in segments on the call stack.
#[test]
fn a_cap_holds_what_it_says_in_every_build() {
  let (hundred, more) = (prefixed::<102>(), prefixed::<103>());
  let mut driver = flat(TABLE, one)
    .max_depth(100)
    .folding(on_prefix, on_infix, on_postfix);
  let came = over!(text(&hundred), inp => driver.parse_input(inp));
  assert!(came.0.is_ok());
  let deepest = driver.growth.deepest;
  let allocates = cfg!(any(feature = "std", feature = "alloc"));
  assert_eq!(deepest, if allocates { 0 } else { 24 });
  let mut driver = flat(TABLE, one)
    .max_depth(100)
    .folding(on_prefix, on_infix, on_postfix);
  let came = over!(text(&more), inp => driver.parse_input(inp));
  let full = Fail::Full {
    at: 101,
    capacity: 100,
  };
  assert_eq!(came, (Err(full), 101));
}

/// A stack that the caller gave is the caller's to size.
#[test]
fn a_stack_of_the_caller_is_not_grown() {
  for (n, came) in [
    (16, None),
    (
      17,
      Some(Fail::Full {
        at: 17,
        capacity: 16,
      }),
    ),
  ] {
    let bytes = prefixed::<40>();
    let mut driver = flat(TABLE, one)
      .max_depth(100)
      .folding(on_prefix, on_infix, on_postfix)
      .with_stack(ArrayDeque::<Frame1<'_>, U16>::new());
    let out = over!(text(&bytes[38 - n..]), inp => driver.parse_input(inp));
    assert_eq!(out.0.err(), came);
    assert_eq!(driver.growth.grown, 0);
  }
}

/// What the call stack holds is as deep as the text, and not as long: a chain that crosses the
/// border of a segment again and again lays it and leaves it each time.
#[test]
fn a_long_chain_lays_one_segment_at_a_time() {
  // Each `1^1^1^1^1^1` waits with five `^` over one `-`.
  const CHAIN: &str = "1^1^1^1^1^1-1^1^1^1^1^1-1^1^1^1^1^1-1^1^1^1^1^1-1^1^1^1^1^1;";
  let mut driver = flat(TABLE, one)
    .folding(on_prefix, on_infix, on_postfix)
    .with_stack(ArrayDeque::<Frame1<'_>, U4>::new());
  driver.grows = true;
  let (out, at) = over!(CHAIN, inp => driver.parse_at::<U4>(inp));
  assert!(out.is_ok());
  assert_eq!(at, CHAIN.len() - 1);
  assert_eq!(driver.growth.deepest, 1);
  assert_eq!((driver.growth.grown, driver.growth.returned), (5, 5));
}

/// Every text of at most five signs, over stacks of one, two and four operators that grow: the same
/// value, so the same folds in the same order, or the same error at the same place.
#[test]
#[cfg(any(feature = "std", feature = "alloc"))]
fn a_stack_that_grows_comes_to_what_one_with_room_does() {
  const SIGNS: &[u8] = b"1-~*^<!?;";
  let mut at = [0usize; 5];
  let mut grown = 0;
  for len in 1..=5 {
    at = [0; 5];
    'texts: loop {
      let mut bytes = [0; 5];
      for (byte, at) in bytes.iter_mut().zip(&at) {
        *byte = SIGNS[*at];
      }
      let text = text(&bytes[..len]);
      let mut driver = flat(TABLE, one).folding(on_prefix, on_infix, on_postfix);
      let came = over!(text, inp => driver.parse_input(inp));
      assert_eq!(grown!(text, U1), came, "{text:?} by one");
      assert_eq!(grown!(text, U2), came, "{text:?} by two");
      assert_eq!(grown!(text, U4), came, "{text:?} by four");
      grown += 1;
      let mut place = 0;
      loop {
        at[place] += 1;
        if at[place] < SIGNS.len() {
          break;
        }
        at[place] = 0;
        place += 1;
        if place == len {
          break 'texts;
        }
      }
    }
  }
  assert_eq!(at, [0; 5]);
  assert_eq!(grown, 66_429);
}

/// Without an allocator, a driver holds 32 pending operators if nobody says otherwise.
#[cfg(not(any(feature = "std", feature = "alloc")))]
#[test]
fn without_an_allocator_32_operators_wait_and_no_more() {
  let (all, more) = (prefixed::<34>(), prefixed::<35>());
  let full = |at| Err::<u64, _>(Fail::Full { at, capacity: 32 });
  let mut driver = flat(TABLE, one).folding(on_prefix, on_infix, on_postfix);
  assert!(over!(text(&all), inp => driver.parse_input(inp)).0.is_ok());
  assert_eq!(driver.growth.deepest, 7);
  let mut driver = flat(TABLE, one).folding(on_prefix, on_infix, on_postfix);
  let came = over!(text(&more), inp => driver.parse_input(inp));
  assert_eq!(came, (full(33), 33));
  let mut driver = flat(TABLE, one).max_depth(100);
  let came = over!(text(&more), inp => driver
    .parse_into(inp, &mut ()));
  assert_eq!(came.0, full(33).map(drop));
}
