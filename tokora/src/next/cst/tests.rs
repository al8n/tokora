//! A tree against a model of it: random programs of takes, nodes, marks, attempts and recoveries over
//! random texts, of which some bytes are no tokens.

use std::{
  borrow::ToOwned,
  boxed::Box,
  panic::{AssertUnwindSafe, catch_unwind},
  string::{String, ToString},
  vec,
  vec::Vec,
};

mod moved;

use rowan::{GreenNode, NodeOrToken};

use super::*;
use crate::{
  ScanLookahead, SimpleSpan, Token,
  emitter::Verbose,
  input::Balance,
  next::{
    Failure, Fatal, Halt, Limits, PResult, ParseAttempt, ParseInput, Silent, TryParseInput,
    combinator::{node, node_at, node_opt},
    lexer::{Aside, Lexer, Scan},
  },
};

// ── the text ──

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum K {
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
struct Tok(K);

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
struct Lex;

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

const WORD: u16 = 0;
const KEYWORD: u16 = 1;
const BLANK: u16 = 2;
const MARK: u16 = 3;
const GAP: u16 = 4;
const ERROR: u16 = 5;
const ROOT: u16 = 6;
/// Nodes: this kind, and some behind it.
const NODE: u16 = 7;
const KINDS: u16 = 12;

/// `if` is a keyword of the tree, and a word for the lexer.
fn kind_of(kind: K, text: &str) -> u16 {
  match kind {
    K::Word if text == "if" => KEYWORD,
    K::Word => WORD,
    K::Blank => BLANK,
    K::Open | K::Close | K::Semi => MARK,
  }
}

fn profile() -> CstProfile<K> {
  CstProfile::new(kind_of, KindValidator::new(|kind| kind < KINDS), ERROR, GAP)
}

type Cx<'a, M> = LosslessContext<'a, Lex, (), M>;
type In<'a, M> = Input<'a, Cx<'a, M>>;
type Out<'a, T, M> = PResult<'a, T, Cx<'a, M>>;

fn lossless<'a, M, P>(src: &'a str, emitter: M, limits: Limits, parser: P) -> Tree<'a, P::Output, M>
where
  M: crate::next::Emitter<'a, Lex, ()> + 'a,
  P: ParseInput<'a, Cx<'a, M>>,
{
  parse_lossless::<Cx<'a, M>, _, _>(src, (), emitter, profile(), limits, parser)
}

type Tree<'a, T, M> = (Cst<'a, Lex, M>, Out<'a, T, M>);

// ── the model ──

#[derive(Debug, Clone, PartialEq, Eq)]
enum T {
  Node(u16, Vec<T>),
  Token(u16, String),
}

fn model_of(node: &rowan::GreenNodeData) -> T {
  let children = node.children().map(|child| match child {
    NodeOrToken::Node(node) => model_of(node),
    NodeOrToken::Token(token) => T::Token(token.kind().0, token.text().to_owned()),
  });
  T::Node(node.kind().0, children.collect())
}

/// Something in a node: a token by its borders, or a node.
#[derive(Debug, Clone)]
enum Held {
  Token(u16, usize, usize),
  Node(u16, Vec<Held>),
}

/// The open nodes, from the root on, each with what it holds.
#[derive(Debug, Clone)]
struct Model<'a> {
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

fn borders(held: &[Held], out: &mut Vec<(usize, usize)>) {
  for held in held {
    match held {
      Held::Token(_, start, end) => out.push((*start, *end)),
      Held::Node(_, held) => borders(held, out),
    }
  }
}

fn grown(src: &str, held: &[Held], tokens: &[(usize, usize)]) -> Vec<T> {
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

struct Rng(u64);

impl Rng {
  fn below(&mut self, n: u64) -> u64 {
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
struct Place {
  mark: EventMark,
  depth: usize,
  at: usize,
}

struct Program<'m, 'a> {
  model: &'m mut Model<'a>,
  rng: &'m mut Rng,
  marks: Vec<Place>,
}

impl<'a> Program<'_, 'a> {
  fn take<M: crate::next::Emitter<'a, Lex, ()> + 'a>(&mut self, inp: &mut In<'a, M>) -> bool {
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

  fn steps<M: crate::next::Emitter<'a, Lex, ()> + 'a>(&mut self, inp: &mut In<'a, M>, depth: u32) {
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

  fn step<M: crate::next::Emitter<'a, Lex, ()> + 'a>(&mut self, inp: &mut In<'a, M>, depth: u32) {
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
          let tokens = crate::next::Tokens::<Lex>::resume(self.model.src, begin, ());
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
            self.model.wrap(at, ERROR);
          }
        } else {
          *self.model = before;
        }
      }
      14 if deeper => {
        // By hand, and perhaps not ended before the parse is.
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
        let (before, marks) = (self.model.clone(), self.marks.clone());
        inp.look_ahead(|inp| self.steps(inp, depth + 1));
        (*self.model, self.marks) = (before, marks);
      }
      _ => {}
    }
  }
}

fn run<M: crate::next::Emitter<'static, Lex, ()> + 'static>(seed: u64, make: fn() -> M) {
  let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
  let text: &'static str = Box::leak(rng.text().into_boxed_str());
  let whole = rng.below(4) != 0;
  let mut model = Model::new(text);
  let (cst, out) = lossless(text, make(), Limits::DEFAULT, |inp: &mut In<'static, M>| {
    let mut program = Program {
      model: &mut model,
      rng: &mut rng,
      marks: vec![],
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
    return;
  }
  let tree = tree.unwrap_or_else(|error| panic!("seed {seed}, {text:?}: {error}"));
  assert_eq!(
    tree.to_string(),
    text,
    "seed {seed}: the text of the tree is the source"
  );
  assert_eq!(model_of(&tree), model.tree(), "seed {seed}, {text:?}");
}

/// Twenty thousand programs; more with `TOKORA_ORACLE`, one alone with `TOKORA_SEED`.
#[test]
fn a_tree_is_what_the_programs_say() {
  let number = |name| std::env::var(name).ok().and_then(|n| n.parse().ok());
  let seeds = match number("TOKORA_SEED") {
    Some(seed) => seed..seed + 1,
    None => 0..number("TOKORA_ORACLE").unwrap_or(20_000),
  };
  for seed in seeds {
    run::<Silent>(seed, || Silent);
    run::<Verbose<()>>(seed, Verbose::new);
  }
}

// ── what is refused ──

fn finished<T>(tree: Tree<'_, T, Fatal>) -> Result<GreenNode, FinishError> {
  tree.0.finish(ROOT).0
}

fn all<'a, M>(inp: &mut In<'a, M>) -> Out<'a, (), M>
where
  M: crate::next::Emitter<'a, Lex, ()> + 'a,
{
  while inp.next()?.is_some() {}
  Ok(())
}

#[test]
fn a_text_that_nobody_read_is_no_tree() {
  let first = |inp: &mut In<'static, Fatal>| inp.next().map(drop);
  let tree = finished(lossless("ab ( c", Fatal, Limits::DEFAULT, first));
  assert_eq!(tree, Err(FinishError::UncoveredGap { start: 2, end: 6 }));
  // The rest is a gap if the caller takes the tree as it is.
  let (cst, _) = lossless("ab ( c", Fatal, Limits::DEFAULT, first);
  let tree = cst.finish_partial(ROOT).0.expect("a tree");
  let word = T::Token(WORD, "ab".into());
  let rest = T::Token(GAP, " ( c".into());
  assert_eq!(model_of(&tree), T::Node(ROOT, vec![word, rest]));
}

/// The emitter ends the parse with the lexer's error. The text that was refused is covered all the
/// same, and the text behind it is not.
#[test]
fn an_error_that_ends_the_parse_has_its_place_in_the_tree() {
  let (cst, out) = lossless("ab@ c", Fatal, Limits::DEFAULT, all::<Fatal>);
  assert_eq!(out, Err(Failure::Error(())));
  assert_eq!(
    cst.finish(ROOT).0,
    Err(FinishError::UncoveredGap { start: 3, end: 5 })
  );
  assert!(finished(lossless("ab@", Fatal, Limits::DEFAULT, all::<Fatal>)).is_ok());
}

#[test]
fn a_node_is_ended_once_and_by_its_own_kind() {
  let open = |inp: &mut In<'static, Fatal>| {
    inp.cst_start(NODE);
    all(inp)
  };
  let tree = finished(lossless("a", Fatal, Limits::DEFAULT, open));
  assert_eq!(tree, Err(FinishError::UnclosedNodes { open: 1 }));
  let other = |inp: &mut In<'static, Fatal>| {
    inp.cst_start(NODE);
    all(inp)?;
    inp.cst_finish(NODE + 1);
    Ok(())
  };
  let tree = finished(lossless("a", Fatal, Limits::DEFAULT, other));
  let (expected, found) = (NODE, NODE + 1);
  assert_eq!(
    tree,
    Err(FinishError::MismatchedFinish {
      index: 2,
      expected,
      found
    })
  );
}

/// What a dialect does not know is refused: a node where it begins, a token when the tree is made.
#[test]
fn a_kind_that_the_dialect_does_not_know_is_refused() {
  let odd = CstProfile::new(
    |_, _| KINDS,
    KindValidator::new(|kind| kind < KINDS),
    ERROR,
    GAP,
  );
  let (cst, _) =
    parse_lossless::<Cx<'_, Fatal>, _, _>("a", (), Fatal, odd, Limits::DEFAULT, all::<Fatal>);
  assert_eq!(
    cst.finish(ROOT).0,
    Err(FinishError::InvalidDialectKind {
      index: 0,
      kind: KINDS
    })
  );
  let node = |inp: &mut In<'static, Fatal>| {
    inp.cst_start(KINDS);
    Ok(())
  };
  let went = catch_unwind(|| lossless("a", Fatal, Limits::DEFAULT, node).1);
  assert!(went.is_err());
}

/// A mark whose branch was given up, one that was made in another parse, and one that is a node
/// already.
#[test]
fn a_dead_mark_begins_no_node() {
  fn refused(parser: impl FnOnce(&mut In<'static, Fatal>)) -> String {
    let mut parser = Some(parser);
    let went = catch_unwind(AssertUnwindSafe(|| {
      lossless(
        "a b",
        Fatal,
        Limits::DEFAULT,
        |inp: &mut In<'static, Fatal>| {
          parser.take().expect("one run")(inp);
          Ok(())
        },
      )
      .1
    }));
    let why = went.expect_err("it is refused");
    let text = why.downcast_ref::<&str>().map(|text| (*text).to_owned());
    text
      .or_else(|| why.downcast_ref::<String>().cloned())
      .expect("a text")
  }
  let gone = refused(|inp| {
    let mark = inp.look_ahead(|inp| {
      let _ = inp.next();
      inp.cst_mark()
    });
    // The log grows over its place.
    let _ = inp.next();
    inp.cst_mark();
    inp.cst_start_at(mark, NODE);
  });
  assert!(gone.contains("stale EventMark"), "{gone}");
  let mut other = None;
  let _ = lossless(
    "a",
    Fatal,
    Limits::DEFAULT,
    |inp: &mut In<'static, Fatal>| {
      other = Some(inp.cst_mark());
      Ok(())
    },
  );
  let foreign = refused(|inp| {
    inp.cst_mark();
    inp.cst_start_at(other.expect("a mark"), NODE);
  });
  assert!(foreign.contains("minted by a different sink"), "{foreign}");
  let node = refused(|inp| {
    let mark = inp.cst_start(NODE);
    inp.cst_start_at(mark, NODE);
  });
  assert!(node.contains("stale EventMark"), "{node}");
}

/// Over an emitter that builds no tree the same grammar runs.
#[test]
fn a_grammar_with_nodes_needs_no_tree() {
  fn pair<'a, C>(inp: &mut Input<'a, C>) -> PResult<'a, usize, C>
  where
    C: Context<'a, Lexer = Lex, Error = (), Lang = ()>,
    C::Emitter: CstEmitter<'a, Lex, ()>,
  {
    node(NODE, |inp: &mut Input<'a, C>| {
      let marker = Marker::begin(inp);
      let word = inp.next()?.map_or(0, |token| token.span.end());
      marker.complete(inp, NODE + 1).precede().abandon();
      Ok(word)
    })
    .parse_input(inp)
  }
  let mut inp = Input::<crate::next::FatalContext<'_, Lex, ()>>::new("ab c", Fatal);
  assert_eq!(pair(&mut inp), Ok(2));
  let (cst, out) = lossless("ab", Fatal, Limits::DEFAULT, pair::<Cx<'_, Fatal>>);
  assert_eq!(out, Ok(2));
  let word = T::Token(WORD, "ab".into());
  let inner = T::Node(NODE + 1, vec![word]);
  let tree = cst.finish(ROOT).0.expect("a tree");
  assert_eq!(
    model_of(&tree),
    T::Node(ROOT, vec![T::Node(NODE, vec![inner])])
  );
}

/// A callback knows of the node once its parser is done, and says it from there.
#[test]
fn a_marker_is_completed_from_a_callback() {
  let words = |inp: &mut In<'_, Fatal>| {
    let mut marker = Some(Marker::new(inp.cst_mark()));
    let two = |inp: &mut In<'_, Fatal>| Ok((inp.next()?.is_some(), inp.next()?.is_some()));
    let mut both = two.map_with(|both, mut state| {
      let marker = marker.take().expect("one run");
      let inner = marker.complete(&mut state, NODE);
      inner.precede().complete(&mut state, NODE + 1);
      Marker::begin(&mut state).abandon();
      both
    });
    both.parse_input(inp)
  };
  let (cst, out) = lossless("(;", Fatal, Limits::DEFAULT, words);
  assert_eq!(out, Ok((true, true)));
  let tree = model_of(&cst.finish(ROOT).0.expect("a tree"));
  let T::Node(ROOT, root) = tree else {
    unreachable!("a root")
  };
  let [T::Node(outer, held)] = &root[..] else {
    panic!("one node: {root:?}")
  };
  let [T::Node(inner, tokens)] = &held[..] else {
    panic!("one node in it: {held:?}")
  };
  assert_eq!((*outer, *inner, tokens.len()), (NODE + 1, NODE, 2));
}

/// A budget, a depth and a source that is not whole stop a lossless parse as they do any other, and
/// what was read until then makes a tree.
#[test]
fn a_stopped_parse_leaves_its_tree() {
  let limits = Limits {
    items: 2,
    ..Limits::DEFAULT
  };
  let (cst, out) = lossless("ab ( c", Fatal, limits, all::<Fatal>);
  assert_eq!(out, Err(Failure::Halt(Halt::Budget { at: 3, limit: 2 })));
  let tree = cst.finish_partial(ROOT).0.expect("a tree");
  assert_eq!(tree.to_string(), "ab ( c");
  let limits = Limits {
    is_final: false,
    ..Limits::DEFAULT
  };
  let (cst, out) = lossless("ab ( c", Fatal, limits, all::<Fatal>);
  assert_eq!(out, Err(Failure::Halt(Halt::Incomplete { at: 5 })));
  let tree = cst.finish_partial(ROOT).0.expect("a tree");
  let names = |kind, text: &str| T::Token(kind, text.into());
  let tokens = vec![
    names(WORD, "ab"),
    names(BLANK, " "),
    names(MARK, "("),
    names(BLANK, " "),
    names(GAP, "c"),
  ];
  assert_eq!(model_of(&tree), T::Node(ROOT, tokens));
}

// ── expressions ──

#[cfg(feature = "pratt")]
mod expressions {
  use super::*;
  use crate::next::pratt::{
    PrattFoldOp, PrattInfix, PrattLHS, PrattRHS, PrattTable, PrattToken, Precedenced, Spelled,
    SpelledInfix, flat, pratt,
  };

  struct Expr;

  /// `;` stands between two operands, `(` in front of one, and `)` behind one.
  const TABLE: PrattTable<Expr, u8> = PrattTable::new();

  impl PrattToken<'_, Expr, u8> for Tok {
    fn try_pratt_lhs(&self) -> Option<PrattLHS<(), (), u8>> {
      match self.0 {
        K::Word => Some(PrattLHS::Operand(())),
        K::Open => Some(PrattLHS::Prefix(Precedenced::new((), 2))),
        _ => None,
      }
    }

    fn try_pratt_rhs(&self) -> Option<PrattRHS<(), (), (), (), u8>> {
      match self.0 {
        K::Semi => {
          let left = Precedenced::new(PrattInfix::Left(()), 1);
          Some(PrattRHS::Infix(left))
        }
        K::Close => Some(PrattRHS::Postfix(Precedenced::new((), 3))),
        _ => None,
      }
    }
  }

  type C<'a> = Cx<'a, Fatal>;
  type I<'a> = In<'a, Fatal>;
  type R<'a, V> = Out<'a, V, Fatal>;

  const BINARY: u16 = NODE;
  const PREFIX: u16 = NODE + 1;
  const POSTFIX: u16 = NODE + 2;

  fn operand<'a>(inp: &mut I<'a>) -> R<'a, ParseAttempt<T>> {
    let word = inp.try_expect(|token| token.data.0 == K::Word)?;
    Ok(word.map_or(ParseAttempt::Decline, |word| {
      ParseAttempt::Accept(T::Token(WORD, inp.text(&word.span).to_owned()))
    }))
  }

  fn mark(text: &str) -> T {
    T::Token(MARK, text.to_owned())
  }

  fn on_prefix<'a>(_: &mut I<'a>, x: T, _: Precedenced<Spelled<'a, C<'a>>, u8>) -> R<'a, T> {
    Ok(T::Node(PREFIX, vec![mark("("), x]))
  }

  fn on_infix<'a>(
    _: &mut I<'a>,
    left: T,
    right: T,
    _: Precedenced<SpelledInfix<'a, C<'a>>, u8>,
  ) -> R<'a, T> {
    Ok(T::Node(BINARY, vec![left, mark(";"), right]))
  }

  fn on_postfix<'a>(_: &mut I<'a>, x: T, _: Precedenced<Spelled<'a, C<'a>>, u8>) -> R<'a, T> {
    Ok(T::Node(POSTFIX, vec![x, mark(")")]))
  }

  /// The tree without its blanks, and without what nobody read behind the expression.
  fn bare(tree: T) -> T {
    match tree {
      T::Node(kind, children) => {
        let nothing = |child: &T| matches!(child, T::Token(BLANK | GAP, _));
        let children = children.into_iter().filter(|child| !nothing(child));
        T::Node(kind, children.map(bare).collect())
      }
      token => token,
    }
  }

  fn texts() -> impl Iterator<Item = String> {
    const PARTS: [&str; 6] = ["a", "b", " ", ";", "(", ")"];
    (0..20_000_u64).map(|seed| {
      let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
      let mut text = String::new();
      for _ in 0..rng.below(12) {
        text.push_str(PARTS[rng.below(6) as usize]);
      }
      text
    })
  }

  /// What the folds make of an expression is what the tree holds, without its blanks: `kinds` gives
  /// each operator its node.
  #[test]
  fn a_tree_holds_what_the_folds_made() {
    let mut expressions = 0;
    for text in texts() {
      let kinds = |op: PrattFoldOp<'_, Spelled<'_, C<'_>>, _, _, _, Spelled<'_, C<'_>>>| {
        let _: &PrattInfix<Spelled<'_, C<'_>>, Spelled<'_, C<'_>>, Spelled<'_, C<'_>>> = match op {
          PrattFoldOp::Prefix(_) => return Some(PREFIX),
          PrattFoldOp::Postfix(_) => return Some(POSTFIX),
          PrattFoldOp::Infix(infix) => infix,
        };
        Some(BINARY)
      };
      let parser = pratt(
        TABLE.lhs(operand),
        TABLE.rhs(),
        on_prefix,
        on_infix,
        on_postfix,
      )
      .with_cst_kinds(kinds);
      let (cst, out) = lossless(&text, Fatal, Limits::DEFAULT, parser);
      let tree = cst.finish_partial(ROOT).0;
      let Ok(folded) = out else {
        continue;
      };
      expressions += 1;
      let tree = tree.expect("a tree");
      assert_eq!(tree.to_string(), text);
      let T::Node(ROOT, held) = bare(model_of(&tree)) else {
        unreachable!("the root")
      };
      assert_eq!(held, [folded], "{text:?}");
    }
    assert!(expressions > 2_000, "{expressions}");
  }

  /// An expression over a stack of its own is one node, without the blanks in front of it. One that
  /// fails is none.
  #[test]
  fn an_expression_of_flat_is_one_node() {
    let mut expressions = 0;
    for text in texts() {
      for folds in [false, true] {
        let parser = |inp: &mut I<'_>| {
          let expression = flat(TABLE, operand).with_cst_kind(BINARY);
          if folds {
            expression
              .folding(on_prefix, on_infix, on_postfix)
              .parse_input(inp)
              .map(drop)
          } else {
            let mut expression = expression;
            expression.parse_into(inp, &mut ())
          }
        };
        let (cst, out) = lossless(&text, Fatal, Limits::DEFAULT, parser);
        let tree = cst.finish_partial(ROOT).0;
        let Ok(tree) = tree else {
          assert!(out.is_err());
          continue;
        };
        assert_eq!(tree.to_string(), text);
        let T::Node(ROOT, held) = model_of(&tree) else {
          unreachable!("the root")
        };
        let nodes = held.iter().filter(|child| matches!(child, T::Node(..)));
        assert_eq!(nodes.count(), usize::from(out.is_ok()), "{text:?}");
        if out.is_ok() {
          expressions += 1;
          let at = held.iter().position(|child| matches!(child, T::Node(..)));
          let front = &held[..at.expect("the node")];
          assert!(
            front
              .iter()
              .all(|child| matches!(child, T::Token(BLANK, _))),
            "{text:?}"
          );
        }
      }
    }
    assert!(expressions > 4_000, "{expressions}");
  }
}
