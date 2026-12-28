//! Today's `cst_resource_trips` tests over the next layer. There is no count of trips beside the
//! tree: the stop is the parse's answer, and the tree of what was read is still made.

use tokora::{
  Aside, Lexer, Scan,
  cst::{Cst, CstProfile, KindValidator, LosslessContext, parse_lossless},
};

use crate::support::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Kind(u8);

impl core::fmt::Display for Kind {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    write!(f, "{}", self.0 as char)
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Byte(u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Refused;

impl TokenT<'_> for Byte {
  type Kind = Kind;
  type Error = Refused;

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;
  const SURFACES_TRIVIA: bool = true;

  fn kind(&self) -> Kind {
    Kind(self.0)
  }

  fn is_trivia(&self) -> bool {
    self.0 == b' '
  }
}

impl From<Refused> for E {
  fn from(_: Refused) -> Self {
    E
  }
}

/// A token for each byte.
pub(super) struct Bytes;

impl<'inp> Lexer<'inp> for Bytes {
  type Offset = usize;
  type Source = str;
  type Token = Byte;
  type State = ();
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    src: &'inp str,
    at: usize,
    (): &mut (),
    out: &mut Aside<Byte, Refused>,
    (): &mut (),
  ) -> Scan<Kind> {
    let Some(&byte) = src.as_bytes().get(at) else {
      return Scan::End { at };
    };
    out.token(Byte(byte));
    Scan::Token {
      kind: Kind(byte),
      start: at,
      end: at + 1,
    }
  }

  fn token(kind: Kind, _: &'inp str) -> Byte {
    Byte(kind.0)
  }
}

pub(super) type Cx<'a> = LosslessContext<'a, Bytes, E, Silent>;

const TOKEN: u16 = 1;
pub(super) const ROOT: u16 = 2;

pub(super) fn profile() -> CstProfile<Kind> {
  CstProfile::new(|_, _| TOKEN, KindValidator::new(|kind| kind <= 4), 3, 4)
}

/// Reads to the end, a level deeper behind each `(`.
pub(super) fn nest<'a>(inp: &mut Input<'a, Cx<'a>>) -> PResult<'a, (), Cx<'a>> {
  while let Some(token) = inp.next()? {
    match token.data.0 {
      b'(' => inp.descend(nest)?,
      b')' => return Ok(()),
      _ => {}
    }
  }
  Ok(())
}

fn run(src: &str, limits: Limits) -> (Cst<'_, Bytes, Silent>, PResult<'_, (), Cx<'_>>) {
  parse_lossless::<Cx<'_>, _, _>(src, (), Silent, profile(), limits, nest)
}

#[test]
fn a_parse_inside_the_budget_reports_no_trip() {
  for src in ["a (b) c", "((()))"] {
    let (cst, out) = run(src, Limits::DEFAULT.with_levels(3));
    assert!(matches!(out, Ok(())), "{src:?}: {out:?}");
    let tree = cst.finish(ROOT).0.expect("a tree");
    assert_eq!(tree.to_string(), src);
  }
}

/// So many levels open as the limit says, and the next one stops the parse. The tree of what was
/// read holds the whole source.
#[test]
fn the_boundary_is_limitation_minus_one_nested_constructs() {
  for src in ["(((( a", "(((((((( a"] {
    let (cst, out) = run(src, Limits::DEFAULT.with_levels(3));
    assert!(
      matches!(
        out,
        Err(Failure::Halt(Halt::Depth {
          at: 4,
          limit: 3,
          ..
        }))
      ),
      "{src:?}: {out:?}"
    );
    let tree = cst.finish_partial(ROOT).0.expect("a tree");
    assert_eq!(tree.to_string(), src);
  }
}

#[test]
fn a_lossless_parse_of_a_part_waits() {
  let (cst, out) = run("a (b", Limits::DEFAULT.with_is_final(false));
  assert!(
    matches!(&out, Err(Failure::Halt(halt)) if halt.is_incomplete()),
    "{out:?}"
  );
  drop(cst);
  let (cst, out) = run("a (b)", Limits::DEFAULT);
  assert!(matches!(out, Ok(())), "{out:?}");
  assert_eq!(cst.finish(ROOT).0.expect("a tree").to_string(), "a (b)");
}
