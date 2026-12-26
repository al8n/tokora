//! A tree against a model of it: random programs of takes, nodes, marks, attempts and recoveries over
//! random texts, of which some bytes are no tokens.

use std::{
  borrow::ToOwned,
  boxed::Box,
  string::{String, ToString},
  vec,
  vec::Vec,
};

use rowan::NodeOrToken;

use super::*;
use crate::{
  Limits, PResult, ParseAttempt, ParseInput, ScanLookahead, Silent, SimpleSpan, Token,
  TryParseInput, Verbose,
  combinator::{node, node_at, node_opt},
  fuzz::{Coverage, Op},
  input::Balance,
  lexer::{Aside, Lexer, Scan},
};

// ── the text ──

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum K {
  Word,
  Blank,
  Open,
  Close,
  Semi,
}

impl core::fmt::Display for K {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    write!(f, "{self:?}")
  }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tok(pub K);

impl Token<'_> for Tok {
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

/// Words, blanks and marks. A run of other characters is refused as a whole.
#[derive(Debug)]
pub struct Lex;

impl<'a> Lexer<'a> for Lex {
  type Offset = usize;
  type Source = str;
  type Token = Tok;
  type State = ();
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(src: &'a str, at: usize, _: &mut (), out: &mut Aside<Tok, ()>, _: &mut ()) -> Scan<K> {
    let rest = &src[at..];
    let Some(first) = rest.chars().next() else {
      return Scan::End { at };
    };
    let class = |c: char| match c {
      'a'..='z' => Some(K::Word),
      ' ' | '\n' => Some(K::Blank),
      '(' => Some(K::Open),
      ')' => Some(K::Close),
      ';' => Some(K::Semi),
      _ => None,
    };
    let kind = class(first);
    let long = matches!(kind, None | Some(K::Word | K::Blank));
    let run = rest.find(|c| !long || class(c) != kind);
    let end = match run {
      Some(0) => at + first.len_utf8(),
      Some(run) => at + run,
      None => src.len(),
    };
    match kind {
      Some(kind) => Scan::Token {
        kind,
        start: at,
        end,
      },
      None => out.error((), at, end),
    }
  }

  fn token(kind: K, _: &'a str) -> Tok {
    Tok(kind)
  }
}

pub const WORD: u16 = 0;
pub const KEYWORD: u16 = 1;
pub const BLANK: u16 = 2;
pub const MARK: u16 = 3;
pub const GAP: u16 = 4;
pub const ERROR: u16 = 5;
pub const ROOT: u16 = 6;
/// Nodes: this kind, and some behind it.
pub const NODE: u16 = 7;
pub const KINDS: u16 = 12;

/// `if` is a keyword of the tree, and a word for the lexer.
pub fn kind_of(kind: K, text: &str) -> u16 {
  match kind {
    K::Word if text == "if" => KEYWORD,
    K::Word => WORD,
    K::Blank => BLANK,
    K::Open | K::Close | K::Semi => MARK,
  }
}

pub fn profile() -> CstProfile<K> {
  CstProfile::new(kind_of, KindValidator::new(|kind| kind < KINDS), ERROR, GAP)
}

pub type Cx<'a, M> = LosslessContext<'a, Lex, (), M>;
pub type In<'a, M> = Input<'a, Cx<'a, M>>;
pub type Out<'a, T, M> = PResult<'a, T, Cx<'a, M>>;

pub fn lossless<'a, M, P>(
  src: &'a str,
  emitter: M,
  limits: Limits,
  parser: P,
) -> Tree<'a, P::Output, M>
where
  M: crate::Emitter<'a, Lex, ()> + 'a,
  P: ParseInput<'a, Cx<'a, M>>,
{
  parse_lossless::<Cx<'a, M>, _, _>(src, (), emitter, profile(), limits, parser)
}

pub type Tree<'a, T, M> = (Cst<'a, Lex, M>, Out<'a, T, M>);

// ── the model ──

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum T {
  Node(u16, Vec<T>),
  Token(u16, String),
}

pub fn model_of(node: &rowan::GreenNodeData) -> T {
  let children = node.children().map(|child| match child {
    NodeOrToken::Node(node) => model_of(node),
    NodeOrToken::Token(token) => T::Token(token.kind().0, token.text().to_owned()),
  });
  T::Node(node.kind().0, children.collect())
}

/// Something in a node: a token by its borders, or a node.
#[derive(Debug, Clone)]
pub enum Held {
  Token(u16, usize, usize),
  Node(u16, Vec<Held>),
}

/// The open nodes, from the root on, each with what it holds.
#[derive(Debug, Clone)]
pub struct Model<'a> {
  src: &'a str,
  open: Vec<(u16, Vec<Held>)>,
}

impl<'a> Model<'a> {
  fn new(src: &'a str) -> Self {
    Self {
      src,
      open: vec![(ROOT, vec![])],
    }
  }

  fn here(&mut self) -> &mut Vec<Held> {
    &mut self.open.last_mut().expect("the root").1
  }

  fn take(&mut self, kind: K, start: usize, end: usize) {
    let kind = kind_of(kind, &self.src[start..end]);
    self.here().push(Held::Token(kind, start, end));
  }

  fn start(&mut self, kind: u16) {
    self.open.push((kind, vec![]));
  }

  fn finish(&mut self) {
    let (kind, held) = self.open.pop().expect("an open node");
    self.here().push(Held::Node(kind, held));
  }

  fn demote(&mut self) {
    let (_, held) = self.open.pop().expect("an open node");
    self.here().extend(held);
  }

  /// All that this node holds from the `at`th child on becomes a node.
  fn wrap(&mut self, at: usize, kind: u16) {
    let held = self.here().split_off(at);
    self.here().push(Held::Node(kind, held));
  }

  /// The tree. Open nodes end. What no token covers is a gap: it stands behind the token in front of
  /// it, in the same node, or at the beginning in front of the first token. Without a token it stands
  /// where the parse has ended.
  fn tree(mut self) -> T {
    let mut tokens = vec![];
    for (_, held) in &self.open {
      borders(held, &mut tokens);
    }
    if tokens.is_empty() && !self.src.is_empty() {
      let all = (0, self.src.len());
      self.here().push(Held::Token(GAP, all.0, all.1));
      tokens.push(all);
    }
    while self.open.len() > 1 {
      self.finish();
    }
    let (kind, held) = self.open.pop().expect("the root");
    T::Node(kind, grown(self.src, &held, &tokens))
  }
}

pub fn borders(held: &[Held], out: &mut Vec<(usize, usize)>) {
  for held in held {
    match held {
      Held::Token(_, start, end) => out.push((*start, *end)),
      Held::Node(_, held) => borders(held, out),
    }
  }
}

pub fn grown(src: &str, held: &[Held], tokens: &[(usize, usize)]) -> Vec<T> {
  let mut out = vec![];
  for held in held {
    match held {
      Held::Node(kind, held) => out.push(T::Node(*kind, grown(src, held, tokens))),
      Held::Token(kind, start, end) => {
        let place = tokens.iter().position(|token| token.0 == *start);
        let place = place.expect("one of them");
        if place == 0 && *start > 0 {
          out.push(T::Token(GAP, src[..*start].to_owned()));
        }
        out.push(T::Token(*kind, src[*start..*end].to_owned()));
        let next = tokens.get(place + 1).map_or(src.len(), |token| token.0);
        if next > *end {
          out.push(T::Token(GAP, src[*end..next].to_owned()));
        }
      }
    }
  }
  out
}

// ── the programs ──

pub struct Rng(pub u64);

impl Rng {
  pub fn below(&mut self, n: u64) -> u64 {
    self.0 ^= self.0 << 13;
    self.0 ^= self.0 >> 7;
    self.0 ^= self.0 << 17;
    self.0 % n
  }

  fn text(&mut self) -> String {
    const PARTS: [&str; 10] = ["ab", "if", " ", "\n ", "(", ")", ";", "@", "\u{e9}#", " c "];
    let len = self.below(14);
    (0..len).map(|_| PARTS[self.below(10) as usize]).collect()
  }

  fn node(&mut self) -> u16 {
    NODE + self.below(u64::from(KINDS - NODE)) as u16
  }
}

/// A place in a node that may become the beginning of one.
#[derive(Clone, Copy)]
pub struct Place {
  mark: EventMark,
  depth: usize,
  at: usize,
}

pub struct Program<'m, 'a> {
  model: &'m mut Model<'a>,
  rng: &'m mut Rng,
  marks: Vec<Place>,
  coverage: Coverage,
}

impl Program<'_, '_> {
  fn did(&mut self, op: Op) {
    self.coverage.mark(op);
  }
}

impl<'a> Program<'_, 'a> {
  fn take<M: crate::Emitter<'a, Lex, ()> + 'a>(&mut self, inp: &mut In<'a, M>) -> bool {
    match inp.next() {
      Ok(Some(token)) => {
        self
          .model
          .take(token.data.0, token.span.start(), token.span.end());
        true
      }
      Ok(None) => false,
      Err(failure) => panic!("this emitter lets a parse go on: {failure:?}"),
    }
  }

  fn steps<M: crate::Emitter<'a, Lex, ()> + 'a>(&mut self, inp: &mut In<'a, M>, depth: u32) {
    for _ in 0..self.rng.below(6) {
      self.step(inp, depth);
    }
  }

  /// Marks that lie in what is gone, or in a node that has ended, are nobody's any more.
  fn forget(&mut self) {
    let depth = self.model.open.len();
    let here = self.model.here().len();
    self
      .marks
      .retain(|place| place.depth < depth || place.depth == depth && place.at <= here);
  }

  fn step<M: crate::Emitter<'a, Lex, ()> + 'a>(&mut self, inp: &mut In<'a, M>, depth: u32) {
    let deeper = depth < 5;
    let op = self.rng.below(16);
    if std::env::var_os("TOKORA_SEED").is_some() {
      let marks = self
        .marks
        .iter()
        .map(|place| (place.mark.index(), place.depth, place.at));
      std::eprintln!(
        "{:indent$}{op} {:?} at {} {:?}",
        "",
        marks.collect::<Vec<_>>(),
        inp.offset(),
        self.model.open,
        indent = 2 * depth as usize
      );
    }
    match op {
      0..=3 => {
        self.take(inp);
      }
      4 | 5 if deeper => {
        // A node that is one, or not.
        self.did(Op::Node);
        let (kind, fails) = (self.rng.node(), self.rng.below(3) == 0);
        self.model.start(kind);
        let out = node(kind, |inp: &mut In<'a, M>| {
          self.steps(inp, depth + 1);
          if fails { Err(().into()) } else { Ok(()) }
        })
        .parse_input(inp);
        assert_eq!(out.is_err(), fails);
        if fails {
          self.model.demote();
        } else {
          self.model.finish();
        }
        self.forget();
      }
      6 | 7 if deeper => {
        // One that is tried: an attempt that goes back, inside of a node that then is none.
        self.did(Op::NodeOpt);
        let (kind, declines) = (self.rng.node(), self.rng.below(2) == 0);
        let (before, at) = (self.model.clone(), self.model.here().len());
        // The node may begin at each mark that was made before it, and none of them is its own.
        let marks = std::mem::take(&mut self.marks);
        let mut parser = |inp: &mut In<'a, M>| {
          inp.attempt_parse(|inp| {
            self.steps(inp, depth + 1);
            Ok(if declines {
              ParseAttempt::Decline
            } else {
              ParseAttempt::Accept(())
            })
          })
        };
        let accepted = if kind % 2 == 0 {
          node_opt(kind, &mut parser)
            .parse_input(inp)
            .map(|out| out.is_some())
        } else {
          let tried = node(kind, &mut parser).try_parse_input(inp);
          tried.map(|out| matches!(out, ParseAttempt::Accept(())))
        };
        assert_eq!(accepted, Ok(!declines));
        self.marks = marks;
        if declines {
          *self.model = before;
        } else {
          self.model.wrap(at, kind);
        }
      }
      8 | 9 => {
        self.did(Op::Mark);
        let mark = inp.cst_mark();
        let place = Place {
          mark,
          depth: self.model.open.len(),
          at: self.model.here().len(),
        };
        self.marks.push(place);
      }
      10 | 11 => {
        // A node from a mark on, in the same node. Marks behind it lie in the new one.
        let depth = self.model.open.len();
        let here = |place: &&Place| place.depth == depth;
        let marks = self.marks.iter().filter(here).copied().collect::<Vec<_>>();
        if marks.is_empty() {
          return;
        }
        self.did(Op::NodeAt);
        let place = marks[self.rng.below(marks.len() as u64) as usize];
        let kind = self.rng.node();
        if self.rng.below(2) == 0 {
          let marker = Marker { mark: place.mark };
          let done = marker.complete(inp, kind);
          self.model.wrap(place.at, kind);
          if self.rng.below(2) == 0 {
            done.precede().complete(inp, NODE);
            self.model.wrap(place.at, NODE);
          }
        } else {
          let mut nothing = node_at(place.mark, kind, |_: &mut In<'a, M>| Ok(()));
          assert_eq!(nothing.parse_input(inp), Ok(()));
          self.model.wrap(place.at, kind);
        }
        let first = place.mark.index();
        self.marks.retain(|other| other.mark.index() <= first);
      }
      12 | 13 => {
        // A recovery: what is passed over lies in one error node.
        let before = self.model.clone();
        if self.rng.below(3) == 0 {
          // By hand, token by token: some are tried first, and some are taken in a branch that is kept.
          let at = self.model.here().len();
          let start = inp.begins_at().expect("this emitter lets a parse go on");
          let mut tokens = 0;
          for _ in 0..self.rng.below(5) {
            if self.rng.below(3) == 0 {
              let before = self.model.clone();
              inp.attempt(|inp| {
                self.take(inp);
                None::<()>
              });
              *self.model = before;
            }
            let is_taken = if self.rng.below(2) == 0 {
              self.take(inp)
            } else {
              let taken = inp.attempt(|inp| self.take(inp).then_some(()));
              taken.is_some()
            };
            if !is_taken {
              break;
            }
            tokens += 1;
          }
          let span = inp.since(start);
          let told = inp.skipped(span, tokens);
          told.expect("this emitter lets a parse go on");
          if tokens != 0 {
            self.did(Op::Hole);
            self.model.wrap(at, ERROR);
          }
          return;
        }
        let mut passed = vec![];
        let pairs = |kind: &K| match kind {
          K::Open => Balance::Open(()),
          K::Close => Balance::Close(()),
          _ => Balance::Neutral,
        };
        let at = self.model.here().len();
        let begin = inp.offset();
        let found = inp.sync_balanced(pairs, |token| token.data.0 == K::Semi);
        if let Ok(Ok(hole)) = found {
          // The tokens again, from the text.
          let tokens = crate::Tokens::<Lex>::resume(self.model.src, begin, ());
          for lexed in tokens.take_while(|lexed| lexed.span.start() < inp.offset()) {
            if let crate::lexer::Lexed::Token(token) = lexed.data {
              passed.push((token.0, lexed.span.start(), lexed.span.end()));
            }
          }
          assert_eq!(passed.len(), hole.skipped());
          for (kind, start, end) in passed.iter().copied() {
            self.model.take(kind, start, end);
          }
          if !passed.is_empty() {
            self.did(Op::Hole);
            self.model.wrap(at, ERROR);
          }
        } else {
          *self.model = before;
        }
      }
      14 if deeper => {
        // By hand, and perhaps not ended before the parse is.
        self.did(Op::Start);
        let kind = self.rng.node();
        let mark = inp.cst_start(kind);
        self.model.start(kind);
        self.steps(inp, depth + 1);
        if self.rng.below(3) == 0 {
          inp.cst_demote(mark, kind);
          self.model.demote();
        } else {
          inp.cst_finish(kind);
          self.model.finish();
        }
        self.forget();
      }
      _ if deeper => {
        // Everything is taken back.
        self.did(Op::NodesTakenBack);
        let (before, marks) = (self.model.clone(), self.marks.clone());
        inp.look_ahead(|inp| self.steps(inp, depth + 1));
        (*self.model, self.marks) = (before, marks);
      }
      _ => {}
    }
  }
}

/// The programs of `seed`, with an emitter that says nothing and with one that keeps the errors.
pub fn case(seed: u64) -> Coverage {
  let mut coverage = run::<Silent>(seed, || Silent);
  coverage.merge(&run::<Verbose<()>>(seed, Verbose::new));
  coverage
}

fn run<M: crate::Emitter<'static, Lex, ()> + 'static>(seed: u64, make: fn() -> M) -> Coverage {
  let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
  let text: &'static str = Box::leak(rng.text().into_boxed_str());
  let whole = rng.below(4) != 0;
  let (mut model, mut coverage) = (Model::new(text), Coverage::new());
  let (cst, out) = lossless(text, make(), Limits::DEFAULT, |inp: &mut In<'static, M>| {
    let mut program = Program {
      model: &mut model,
      rng: &mut rng,
      marks: vec![],
      coverage: Coverage::new(),
    };
    for _ in 0..4 {
      program.steps(inp, 0);
    }
    if whole {
      while program.take(inp) {}
    } else {
      // Nodes that nobody ends.
      for _ in 0..program.rng.below(3) {
        let kind = program.rng.node();
        inp.cst_start(kind);
        program.model.start(kind);
        program.steps(inp, 3);
      }
    }
    coverage = program.coverage;
    Ok(())
  });
  assert_eq!(out, Ok(()));
  let tree = if whole {
    cst.finish(ROOT).0
  } else {
    cst.finish_partial(ROOT).0
  };
  if tree == Err(FinishError::StructureWithoutTokens) {
    // Nodes, and not one token in or beside them: such a tree is refused.
    let mut tokens = vec![];
    model
      .open
      .iter()
      .for_each(|(_, held)| borders(held, &mut tokens));
    assert!(tokens.is_empty() && !whole, "seed {seed}, {text:?}");
    return coverage;
  }
  let tree = tree.unwrap_or_else(|error| panic!("seed {seed}, {text:?}: {error}"));
  assert_eq!(
    tree.to_string(),
    text,
    "seed {seed}: the text of the tree is the source"
  );
  assert_eq!(model_of(&tree), model.tree(), "seed {seed}, {text:?}");
  coverage
}
