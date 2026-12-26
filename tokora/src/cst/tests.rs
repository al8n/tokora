//! A tree against a model of it, and what is refused.

use std::{
  borrow::ToOwned,
  panic::{AssertUnwindSafe, catch_unwind},
  string::{String, ToString},
  vec,
};

mod moved;

use rowan::GreenNode;

use super::{programs::*, *};
use crate::{
  Failure, Fatal, Halt, Limits, PResult, ParseInput, Silent, combinator::node, fuzz::seeds,
  input::Balance,
};

/// Twenty thousand programs; more with `TOKORA_ORACLE`, one alone with `TOKORA_SEED`.
#[test]
fn a_tree_is_what_the_programs_say() {
  for seed in seeds(20_000) {
    case(seed);
  }
}

// ── what is refused ──

fn finished<T>(tree: Tree<'_, T, Fatal>) -> Result<GreenNode, FinishError> {
  tree.0.finish(ROOT).0
}

fn all<'a, M>(inp: &mut In<'a, M>) -> Out<'a, (), M>
where
  M: crate::Emitter<'a, Lex, ()> + 'a,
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

fn whole(
  src: &'static str,
  parser: impl FnMut(&mut In<'static, Silent>) -> Out<'static, (), Silent>,
) -> T {
  let (cst, out) = lossless(src, Silent, Limits::DEFAULT, parser);
  out.expect("no error");
  model_of(&cst.finish(ROOT).0.expect("a tree"))
}

/// What a recovery has passed over is counted in tokens of the lexer, blanks among them. A text that it has
/// refused is none, and lies in the node all the same: between two of them, and behind the last one.
#[test]
fn a_hole_counts_tokens_and_no_gap() {
  let sync = |src, want: usize| {
    whole(src, |inp| {
      let found = inp.sync_balanced(
        |_: &K| Balance::<()>::Neutral,
        |token| token.data.0 == K::Semi,
      )?;
      assert_eq!(found.expect("a semicolon").skipped(), want, "{src}");
      all(inp)
    })
  };
  let [word, blank, gap, semi] = [(WORD, "ab"), (BLANK, " "), (GAP, "@"), (MARK, ";")]
    .map(|(kind, text)| T::Token(kind, text.into()));
  let tree = |inside: &[&T]| {
    let hole = T::Node(ERROR, inside.iter().copied().cloned().collect());
    T::Node(ROOT, vec![hole, semi.clone()])
  };
  assert_eq!(sync("ab@;", 1), tree(&[&word, &gap]));
  assert_eq!(sync("ab@ ;", 2), tree(&[&word, &gap, &blank]));
}

/// A recovery of the grammar's own: what it has passed over lies in one node, however it went. A branch that
/// was kept on the way is no border, and one that is open is none either: if that goes back, so does the
/// node.
#[test]
fn a_hole_goes_over_the_branches_in_it() {
  let word = |inp: &mut In<'static, Silent>| inp.attempt(|inp| inp.next().ok().flatten()).is_some();
  let [ab, blank, cd, semi] = [(WORD, "ab"), (BLANK, " "), (WORD, "cd"), (MARK, ";")]
    .map(|(kind, text)| T::Token(kind, text.into()));
  let hole = T::Node(ERROR, vec![ab.clone(), blank.clone(), cd.clone()]);
  let one = T::Node(ROOT, vec![hole, semi.clone()]);
  let none = T::Node(ROOT, vec![ab, blank, cd, semi]);
  let kept = whole("ab cd;", |inp| {
    let start = inp.begins_at()?;
    assert!(word(inp) && word(inp) && word(inp));
    inp.skipped(inp.since(start), 3)?;
    all(inp)
  });
  assert_eq!(kept, one);
  for keep in [true, false] {
    let tree = whole("ab cd;", |inp| {
      let start = inp.begins_at()?;
      let mut outer = inp.begin();
      assert!(word(&mut outer));
      let mut inner = outer.begin();
      assert!(word(&mut inner) && word(&mut inner));
      let span = inner.since(start);
      inner.skipped(span, 3)?;
      if keep {
        inner.commit();
      } else {
        inner.rollback();
      }
      outer.commit();
      all(inp)
    });
    assert_eq!(&tree, if keep { &one } else { &none });
  }
}

/// An emitter inside of the sink that panics has heard nothing, and the log holds nothing of it: what is
/// said again then stands in the tree once.
#[test]
fn what_the_inner_emitter_did_not_hear_is_not_in_the_log() {
  use crate::{Answer, Emitter, Input, ParserContext, SimpleSpan};
  /// Panics when it is told something, once if this says so.
  struct Nervous<'a>(&'a core::cell::Cell<bool>);
  impl Nervous<'_> {
    fn hear(&self) {
      if self.0.replace(false) {
        std::panic::resume_unwind(std::boxed::Box::new("not now"));
      }
    }
  }
  impl Emitter<'_, Lex, ()> for Nervous<'_> {
    type Mark = ();
    fn mark(&mut self) {}
    fn rewind(&mut self, _: &usize, (): ()) {}
    fn error(&mut self, _: SimpleSpan, (): ()) -> Answer<()> {
      Ok(())
    }
    fn lexer_error(&mut self, _: SimpleSpan, (): ()) -> Answer<()> {
      Ok(())
    }
    fn skipped(&mut self, _: SimpleSpan, _: usize) -> Answer<()> {
      self.hear();
      Ok(())
    }
    fn token(&mut self, _: K, _: &usize, _: &usize) {
      self.hear();
    }
  }
  let panics = core::cell::Cell::new(true);
  let sink = Sink::new(Nervous(&panics), profile());
  let mut inp = Input::<ParserContext<'_, Lex, (), Sink<'_, Lex, Nervous<'_>>>>::new("ab", sink);
  assert!(catch_unwind(AssertUnwindSafe(|| drop(inp.next()))).is_err());
  let word = inp.next().unwrap().unwrap().span;
  panics.set(true);
  assert!(catch_unwind(AssertUnwindSafe(|| inp.skipped(word, 1).is_ok())).is_err());
  inp.skipped(word, 1).unwrap();
  let tree = Cst::new(inp.into_emitter())
    .finish(ROOT)
    .0
    .expect("one token");
  let word = T::Token(WORD, "ab".into());
  assert_eq!(
    model_of(&tree),
    T::Node(ROOT, vec![T::Node(ERROR, vec![word])])
  );
}

/// A log that has no memory stops the parse at the next thing that is told, also where the emitter would
/// end the parse with that: there is no tree any more, and nothing to recover from.
#[test]
fn a_log_without_memory_goes_before_an_error() {
  use crate::{Input, ParserContext, alloc::NoHeap};
  type S<'a> = Sink<'a, Lex, Fatal, NoHeap>;
  let sink = S::new_in(Fatal, profile(), NoHeap);
  let mut inp = Input::<ParserContext<'_, Lex, (), S<'_>>>::new("ab c", sink);
  let word = inp.next().unwrap().unwrap();
  let told = inp.emit(word.span, ());
  assert!(
    matches!(told, Err(Failure::Halt(Halt::Memory { .. }))),
    "{told:?}"
  );
  assert!(matches!(
    inp.next(),
    Err(Failure::Halt(Halt::Memory { .. }))
  ));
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
  let mut inp = Input::<crate::FatalContext<'_, Lex, ()>>::new("ab c", Fatal);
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
  use crate::{
    ParseAttempt,
    pratt::{
      PrattFoldOp, PrattInfix, PrattLHS, PrattRHS, PrattTable, Precedenced, Spelled, SpelledInfix,
      flat, pratt,
    },
    token::PrattToken,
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
