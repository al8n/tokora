//! A lexer with modes, and the tree over it: the same letters are a text outside of `{{ }}` and a
//! name in it. The mode is in the lexer's kind, and by that in the tree's.

use core::fmt;

use tokora::{
  Aside, Lexer, Scan,
  combinator::{node, node_opt},
  cst::{CstProfile, KindValidator, LosslessContext, parse_lossless},
};

use crate::support::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum K {
  Text,
  Open,
  Close,
  Name,
  /// A name in parentheses. How deep they are is the mode's to know.
  Argument,
  Paren,
  Blank,
}

impl fmt::Display for K {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::Debug::fmt(self, f)
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Tok(K);

impl TokenT<'_> for Tok {
  type Kind = K;
  type Error = ();

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::Unbounded;
  const SURFACES_TRIVIA: bool = true;

  fn kind(&self) -> K {
    self.0
  }

  fn is_trivia(&self) -> bool {
    self.0 == K::Blank
  }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Mode {
  code: bool,
  parens: u32,
}

pub(super) struct Template;

impl<'inp> Lexer<'inp> for Template {
  type Offset = usize;
  type Source = str;
  type Token = Tok;
  type State = Mode;
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    src: &'inp str,
    at: usize,
    mode: &mut Mode,
    out: &mut Aside<Tok, ()>,
    (): &mut (),
  ) -> Scan<K> {
    let rest = &src[at..];
    let run = |is: fn(char) -> bool| rest.find(|c| !is(c)).unwrap_or(rest.len());
    let (kind, len) = match rest.chars().next() {
      None => return Scan::End { at },
      _ if !mode.code => match rest.find("{{") {
        Some(0) => {
          mode.code = true;
          (K::Open, 2)
        }
        hole => (K::Text, hole.unwrap_or(rest.len())),
      },
      Some('a'..='z') if mode.parens > 0 => (K::Argument, run(|c| c.is_ascii_lowercase())),
      Some('a'..='z') => (K::Name, run(|c| c.is_ascii_lowercase())),
      Some(' ') => (K::Blank, run(|c| c == ' ')),
      Some('(') => {
        mode.parens += 1;
        (K::Paren, 1)
      }
      Some(')') => {
        mode.parens = mode.parens.saturating_sub(1);
        (K::Paren, 1)
      }
      _ if rest.starts_with("}}") => {
        *mode = Mode::default();
        (K::Close, 2)
      }
      Some(other) => return out.error((), at, at + other.len_utf8()),
    };
    Scan::Token {
      kind,
      start: at,
      end: at + len,
    }
  }

  fn token(kind: K, _: &'inp str) -> Tok {
    Tok(kind)
  }
}

// The kinds of the tree. A keyword is one by its text, and only in code.
const TEXT: u16 = 0;
const MARK: u16 = 1;
const NAME: u16 = 2;
const IF: u16 = 3;
const ARGUMENT: u16 = 4;
const BLANK: u16 = 5;
const ERROR: u16 = 6;
const GAP: u16 = 7;
pub(super) const ROOT: u16 = 8;
const HOLE: u16 = 9;
const CALL: u16 = 10;

pub(super) fn profile() -> CstProfile<K> {
  let of = |kind: K, text: &str| match kind {
    K::Text => TEXT,
    K::Open | K::Close | K::Paren => MARK,
    K::Name if text == "if" => IF,
    K::Name => NAME,
    K::Argument => ARGUMENT,
    K::Blank => BLANK,
  };
  CstProfile::new(of, KindValidator::new(|kind| kind <= CALL), ERROR, GAP)
}

pub(super) type Cx<'inp> = LosslessContext<'inp, Template, (), Fatal>;
type In<'inp> = Input<'inp, Cx<'inp>>;

fn blanks<'inp>(inp: &mut In<'inp>) -> PResult<'inp, (), Cx<'inp>> {
  inp.skip_while(|token| token.data.0 == K::Blank).map(drop)
}

/// `name(..)`, or nothing.
fn call<'inp>(inp: &mut In<'inp>) -> PResult<'inp, ParseAttempt<()>, Cx<'inp>> {
  inp.attempt_parse(|inp| {
    if inp.eat(K::Name)?.is_none() || inp.eat(K::Paren)?.is_none() {
      return Ok(ParseAttempt::Decline);
    }
    while inp.eat(K::Argument)?.is_some() {
      blanks(inp)?;
    }
    inp.expect(K::Paren)?;
    Ok(ParseAttempt::Accept(()))
  })
}

fn hole<'inp>(inp: &mut In<'inp>) -> PResult<'inp, (), Cx<'inp>> {
  inp.expect(K::Open)?;
  blanks(inp)?;
  while inp.peek()? != Some(K::Close) {
    if node_opt(CALL, call).parse_input(inp)?.is_none() {
      inp.expect(K::Name)?;
    }
    blanks(inp)?;
  }
  inp.expect(K::Close).map(drop)
}

pub(super) fn template<'inp>(inp: &mut In<'inp>) -> PResult<'inp, (), Cx<'inp>> {
  // A look over the whole text goes through every mode, and back to the first one.
  inp.look_ahead(|inp| while let Ok(Some(_)) = inp.next() {});
  while let Some(kind) = inp.peek()? {
    match kind {
      K::Open => node(HOLE, hole).parse_input(inp)?,
      kind => inp.expect(kind).map(drop)?,
    }
  }
  Ok(())
}

#[test]
fn a_mode_says_the_kind_in_the_tree() {
  let text = "if a {{ if f(a b) if }} if";
  let (cst, out) = parse_lossless::<Cx<'_>, _, _>(
    text,
    Mode::default(),
    Fatal,
    profile(),
    Limits::DEFAULT,
    template,
  );
  assert_eq!(out, Ok(()));
  let tree = cst.finish(ROOT).0.expect("a tree");
  assert_eq!(tree.to_string(), text);

  let kinds = |node: &tokora::rowan::GreenNodeData| {
    node
      .children()
      .map(|child| (child.kind().0, child.to_string()))
      .collect::<Vec<_>>()
  };
  let held = |kind: u16, text: &str| (kind, String::from(text));
  assert_eq!(
    kinds(&tree),
    [
      held(TEXT, "if a "),
      held(HOLE, "{{ if f(a b) if }}"),
      held(TEXT, " if"),
    ]
  );
  let hole = tree.children().find_map(|child| child.into_node());
  let hole = hole.expect("the hole");
  assert_eq!(
    kinds(hole),
    [
      held(MARK, "{{"),
      held(BLANK, " "),
      held(IF, "if"),
      held(BLANK, " "),
      held(CALL, "f(a b)"),
      held(BLANK, " "),
      held(IF, "if"),
      held(BLANK, " "),
      held(MARK, "}}"),
    ]
  );
  let call = hole.children().find_map(|child| child.into_node());
  assert_eq!(
    kinds(call.expect("the call")),
    [
      held(NAME, "f"),
      held(MARK, "("),
      held(ARGUMENT, "a"),
      held(BLANK, " "),
      held(ARGUMENT, "b"),
      held(MARK, ")"),
    ]
  );
}
