//! Lossless parsing inside a [`PartialSession`]:
//!
//! 1. Tree-building grammars in `tests/parsers` cut at every boundary and byte-by-byte match
//!    whole-source `parse_lossless` in text, syntax kinds, parse result, and diagnostics.
//! 2. Byte-by-byte parsing over `Budget::Bytes` stops with `Halt::Bytes`, reports exact `spent`,
//!    returns an unbound `Cst` (`FinishError::NoSource`) with zero inner `bind` calls, and refuses
//!    subsequent attempts without calling the lexer.
//! 3. Unliftable stops latch in lossless mode identically to normal mode, and both modes share one
//!    latch and one budget inside a single session.
//! 4. A refusing allocator (`NoHeap`) halts with `Halt::Memory` without aborting and latches the
//!    session.

use core::cell::Cell;
use std::rc::Rc;

use tokora::{
  Answer, Aside, Context, CstEmitter, Emitter, Failure, Fatal, FatalContext, Halt, Input, Lexer,
  Limits, PResult, ParseInput as _, Problem, Scan, ScanLookahead, Silent, SimpleSpan, Token,
  Verbose,
  alloc::NoHeap,
  combinator::node,
  cst::{CstProfile, FinishError, KindValidator, LosslessContext, parse_lossless},
  emitter::ReplaySafeEmitter,
  input::{Budget, PartialSession},
  rowan::{GreenNode, GreenNodeData, NodeOrToken},
};

use crate::{
  cst_resource_trips, flat_fixture::Mode as FlatMode, parser_node, pratt_flat_cst, tree_of_modes,
};

/// Walks every green node and token recursively into `(kind, text)` so equality asserts both
/// structure/kinds and byte-for-byte text.
fn flatten_green(node: &GreenNodeData) -> Vec<(u16, String)> {
  let mut out = vec![(node.kind().0, node.to_string())];
  for child in node.children() {
    match child {
      NodeOrToken::Node(inner) => out.extend(flatten_green(inner)),
      NodeOrToken::Token(tok) => out.push((tok.kind().0, tok.text().to_owned())),
    }
  }
  out
}

/// Runs a grammar over every 2-piece split (`0..=src.len()`) and byte-by-byte through
/// `PartialSession::parse_lossless`, comparing the final tree (text + kinds), result, and
/// diagnostics against a whole-source `parse_lossless` reference.
macro_rules! check_session_matches_whole {
  (
    cx: $cx:ty,
    texts: $texts:expr,
    root: $root:expr,
    state0: $state0:expr,
    limits: $limits:expr,
    emitter: $make_emitter:expr,
    profile: $make_profile:expr,
    diags: $extract_diags:expr,
    parser: $parser:expr $(,)?
  ) => {{
    let root: u16 = $root;
    let state0 = $state0;
    let limits: Limits = $limits;
    let make_emitter = $make_emitter;
    let make_profile = $make_profile;
    let extract_diags = $extract_diags;
    let parser = $parser;

    for &src in $texts {
      let (ref_cst, ref_out) = parse_lossless::<$cx, _, _>(
        src,
        state0.clone(),
        make_emitter(),
        make_profile(),
        limits,
        &parser,
      );
      let (ref_green, ref_em) = ref_cst.finish(root);
      let ref_green: GreenNode = ref_green.expect("whole reference parse materializes");
      assert_eq!(ref_green.to_string(), src, "whole tree round-trips {src:?}");
      let ref_shape = flatten_green(&ref_green);
      let ref_diags = extract_diags(&ref_em);

      let boundaries: Vec<usize> = src
        .char_indices()
        .map(|(idx, _)| idx)
        .chain(core::iter::once(src.len()))
        .collect();

      // Every single cut point: prefix (non-final), then whole (final).
      for &cut in &boundaries {
        let mut session =
          PartialSession::new(state0.clone(), Budget::Unbounded).with_limits(limits);
        let (prefix_cst, prefix_out) = session.parse_lossless::<$cx, _, _>(
          &src[..cut],
          false,
          make_emitter(),
          make_profile(),
          &parser,
        );
        if matches!(prefix_out, Err(Failure::Halt(Halt::Incomplete { .. }))) {
          let (partial, _) = prefix_cst.finish_partial(root);
          assert_eq!(
            partial.expect("partial tree").to_string(),
            &src[..cut],
            "partial tree round-trips prefix cut={cut} of {src:?}"
          );
        } else {
          drop(prefix_cst);
        }

        let (cst, out) =
          session.parse_lossless::<$cx, _, _>(src, true, make_emitter(), make_profile(), &parser);
        let (green, em) = cst.finish(root);
        let green = green.expect("final tree after cut");
        assert_eq!(
          format!("{out:?}"),
          format!("{ref_out:?}"),
          "result mismatch at cut={cut} for {src:?}"
        );
        assert_eq!(
          green, ref_green,
          "green tree mismatch at cut={cut} for {src:?}"
        );
        assert_eq!(
          flatten_green(&green),
          ref_shape,
          "kinds/text mismatch at cut={cut} for {src:?}"
        );
        assert_eq!(
          extract_diags(&em),
          ref_diags,
          "diagnostics mismatch at cut={cut} for {src:?}"
        );
      }

      // Byte-by-byte (char boundary by char boundary), then final whole source.
      let mut session = PartialSession::new(state0.clone(), Budget::Unbounded).with_limits(limits);
      let mut expected_spent = 0u64;
      for &end in &boundaries {
        let prefix = &src[..end];
        let (cst, out) = session.parse_lossless::<$cx, _, _>(
          prefix,
          false,
          make_emitter(),
          make_profile(),
          &parser,
        );
        expected_spent += prefix.len() as u64;
        assert_eq!(session.spent(), expected_spent);
        if matches!(out, Err(Failure::Halt(Halt::Incomplete { .. }))) {
          let (partial, _) = cst.finish_partial(root);
          assert_eq!(partial.expect("partial tree").to_string(), prefix);
        } else {
          drop(cst);
        }
      }
      let (cst, out) =
        session.parse_lossless::<$cx, _, _>(src, true, make_emitter(), make_profile(), &parser);
      expected_spent += src.len() as u64;
      assert_eq!(session.spent(), expected_spent);
      let (green, em) = cst.finish(root);
      let green = green.expect("final tree after byte-by-byte stream");
      assert_eq!(
        format!("{out:?}"),
        format!("{ref_out:?}"),
        "byte-by-byte result mismatch for {src:?}"
      );
      assert_eq!(green, ref_green, "byte-by-byte green mismatch for {src:?}");
      assert_eq!(
        flatten_green(&green),
        ref_shape,
        "byte-by-byte kinds/text mismatch for {src:?}"
      );
      assert_eq!(
        extract_diags(&em),
        ref_diags,
        "byte-by-byte diagnostics mismatch for {src:?}"
      );
    }
  }};
}

/// Test 1: all tree-building grammars in `tests/parsers` cut at every place and byte-by-byte.
#[test]
fn tree_building_grammars_match_whole_at_every_cut_and_byte_by_byte() {
  // 1. Stateful modal lexer (`tree_of_modes`).
  check_session_matches_whole! {
    cx: tree_of_modes::Cx<'_>,
    texts: &[
      "if a {{ if f(a b) if }} if",
      "{{ a b }}",
      "plain",
      "if {{ f(x) }} end",
    ],
    root: tree_of_modes::ROOT,
    state0: tree_of_modes::Mode::default(),
    limits: Limits::DEFAULT,
    emitter: || Fatal,
    profile: tree_of_modes::profile,
    diags: |_: &Fatal| (),
    parser: tree_of_modes::template,
  };

  // 2. Recursive nested parentheses (`cst_resource_trips`).
  check_session_matches_whole! {
    cx: cst_resource_trips::Cx<'_>,
    texts: &["a (b) c", "((()))", "()a(b(c))"],
    root: cst_resource_trips::ROOT,
    state0: (),
    limits: Limits::DEFAULT.with_levels(8),
    emitter: || Silent,
    profile: cst_resource_trips::profile,
    diags: |_: &Silent| (),
    parser: cst_resource_trips::nest,
  };

  // 3. `node()` + typed `pratt().with_cst_kinds(...)` + `Verbose` diagnostics (`parser_node`).
  check_session_matches_whole! {
    cx: parser_node::Ctx<'_>,
    texts: &["1+2*3", "9*2+4*5", "1+2!+3"],
    root: parser_node::K_ROOT,
    state0: (),
    limits: Limits::DEFAULT,
    emitter: Verbose::new,
    profile: parser_node::profile,
    diags: |em: &Verbose<parser_node::TestErr>| {
      em.diagnostics()
        .map(|d| (*d.span(), format!("{:?}", d.kind())))
        .collect::<Vec<_>>()
    },
    parser: parser_node::pratt_expr,
  };

  // 4. Flat Pratt driver with trivia and error-recovery holes (`pratt_flat_cst`).
  let recovering = pratt_flat_cst::Lit {
    recovering: true,
    failing: false,
  };
  check_session_matches_whole! {
    cx: pratt_flat_cst::Ctx<'_>,
    texts: &["1 + 2 * 3 - -4", "7", "-7", "1 + ;", "1+-;"],
    root: pratt_flat_cst::K_ROOT,
    state0: FlatMode(0),
    limits: Limits::DEFAULT,
    emitter: Verbose::new,
    profile: pratt_flat_cst::profile,
    diags: |em: &Verbose<crate::flat_fixture::Fail>| {
      em.diagnostics()
        .map(|d| (*d.span(), format!("{:?}", d.kind())))
        .collect::<Vec<_>>()
    },
    parser: |inp: &mut pratt_flat_cst::Ir<'_>| pratt_flat_cst::checked(inp, pratt_flat_cst::PLAIN, 0),
  };
  check_session_matches_whole! {
    cx: pratt_flat_cst::Ctx<'_>,
    texts: &["1 + + 2", " 1 + ; 2 "],
    root: pratt_flat_cst::K_ROOT,
    state0: FlatMode(0),
    limits: Limits::DEFAULT,
    emitter: Verbose::new,
    profile: pratt_flat_cst::profile,
    diags: |em: &Verbose<crate::flat_fixture::Fail>| {
      em.diagnostics()
        .map(|d| (*d.span(), format!("{:?}", d.kind())))
        .collect::<Vec<_>>()
    },
    parser: |inp: &mut pratt_flat_cst::Ir<'_>| pratt_flat_cst::checked(inp, recovering, 0),
  };
}

// ── Shared fixture for tests 2, 3, and 4 ──────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ByteTok(u8);

impl Token<'_> for ByteTok {
  type Kind = u8;
  type Error = ();

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;
  const SURFACES_TRIVIA: bool = true;

  fn kind(&self) -> u8 {
    self.0
  }

  fn is_trivia(&self) -> bool {
    self.0 == b' '
  }
}

#[derive(Debug, Clone, Default)]
struct ScanCounter(Rc<Cell<usize>>);

impl ScanCounter {
  fn get(&self) -> usize {
    self.0.get()
  }
}

struct CountingLexer;

impl<'inp> Lexer<'inp> for CountingLexer {
  type Offset = usize;
  type Source = str;
  type Token = ByteTok;
  type State = ScanCounter;
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    src: &'inp str,
    at: usize,
    counter: &mut ScanCounter,
    out: &mut Aside<ByteTok, ()>,
    (): &mut (),
  ) -> Scan<u8> {
    counter.0.set(counter.0.get() + 1);
    let Some(&byte) = src.as_bytes().get(at) else {
      return Scan::End { at };
    };
    if byte == b'!' {
      return out.error((), at, at + 1);
    }
    Scan::Token {
      kind: byte,
      start: at,
      end: at + 1,
    }
  }

  fn token(kind: u8, _: &'inp str) -> ByteTok {
    ByteTok(kind)
  }
}

#[derive(Debug, Default)]
struct BindCountingEmitter {
  binds: usize,
  diags: usize,
}

impl ReplaySafeEmitter for BindCountingEmitter {}

impl<'inp> Emitter<'inp, CountingLexer, ()> for BindCountingEmitter {
  type Mark = usize;

  fn mark(&mut self) -> Self::Mark {
    self.diags
  }

  fn rewind(&mut self, _: &usize, mark: Self::Mark) {
    self.diags = mark;
  }

  fn error(&mut self, _: SimpleSpan, (): ()) -> Answer<()> {
    self.diags += 1;
    Ok(())
  }

  fn lexer_error(&mut self, _: SimpleSpan, (): ()) -> Answer<()> {
    self.diags += 1;
    Ok(())
  }

  fn problem<P: Problem<'inp, CountingLexer>>(&mut self, _: SimpleSpan, _: P) -> Answer<()>
  where
    (): From<P>,
  {
    self.diags += 1;
    Ok(())
  }

  fn warning(&mut self, _: SimpleSpan, (): ()) -> Answer<()> {
    Ok(())
  }

  fn skipped(&mut self, _: SimpleSpan, _: usize) -> Answer<()> {
    Ok(())
  }

  fn bind(&mut self, _: &'inp str) {
    self.binds += 1;
  }
}

const ROOT: u16 = 1;
const ITEM: u16 = 2;
const ERR: u16 = 90;
const GAP: u16 = 91;

fn counting_profile() -> CstProfile<u8> {
  CstProfile::new(
    |b, _| 100 + u16::from(b),
    KindValidator::new(|k| matches!(k, ROOT | ITEM | ERR | GAP) || k >= 100),
    ERR,
    GAP,
  )
}

type CountingLossless<'inp> = LosslessContext<'inp, CountingLexer, (), BindCountingEmitter>;
type CountingPlain<'inp> = FatalContext<'inp, CountingLexer, ()>;
type CountingNoHeap<'inp> =
  LosslessContext<'inp, CountingLexer, (), Verbose<(), SimpleSpan, NoHeap>, (), NoHeap>;

fn parse_items<'inp, C>(inp: &mut Input<'inp, C>) -> PResult<'inp, usize, C>
where
  C: Context<'inp, Lexer = CountingLexer, Error = ()>,
  C::Emitter: CstEmitter<'inp, CountingLexer, ()>,
{
  let mut count = 0;
  while inp.peek()?.is_some() {
    node(ITEM, |inp: &mut Input<'inp, C>| {
      inp.take();
      Ok(())
    })
    .parse_input(inp)?;
    count += 1;
  }
  Ok(count)
}

/// Test 2: byte-by-byte over a budget stops with `Halt::Bytes`, reports exact `spent`, returns
/// `FinishError::NoSource` without binding the inner emitter, and refuses the next call with zero
/// lexer invocations.
#[test]
fn byte_by_byte_over_budget_stops_and_refuses_without_reading() {
  let text = "abcdefgh";
  let scans = ScanCounter::default();
  // Prefix lengths 1 + 2 + 3 + 4 = 10 fit; length 5 would reach 15 > 10.
  let mut session = PartialSession::new(scans.clone(), Budget::Bytes(10));

  for end in 1..=4 {
    let before = scans.get();
    let (cst, out) = session.parse_lossless::<CountingLossless<'_>, _, _>(
      &text[..end],
      false,
      BindCountingEmitter::default(),
      counting_profile(),
      parse_items,
    );
    assert!(matches!(out, Err(Failure::Halt(Halt::Incomplete { .. }))));
    assert!(scans.get() > before, "accepted attempt {end} calls lexer");
    let (tree, em) = cst.finish_partial(ROOT);
    assert_eq!(em.binds, 1);
    assert_eq!(tree.expect("partial tree").to_string(), &text[..end]);
  }
  assert_eq!(session.spent(), 10);
  // Non-final prefix `"abcd"` (len 4) withholds the token touching `src.len()`, committing 3 bytes.
  assert_eq!(*session.committed(), 3);

  let scans_at_limit = scans.get();
  let (cst, out) = session.parse_lossless::<CountingLossless<'_>, _, _>(
    &text[..5],
    false,
    BindCountingEmitter::default(),
    counting_profile(),
    parse_items,
  );
  assert_eq!(out, Err(Failure::Halt(Halt::bytes(3, 10))));
  assert_eq!(session.spent(), 10);
  assert_eq!(
    scans.get(),
    scans_at_limit,
    "refused attempt calls lexer 0 times"
  );
  let (tree, em) = cst.finish_partial(ROOT);
  assert_eq!(tree, Err(FinishError::NoSource));
  assert_eq!(em.binds, 0, "refused attempt never binds inner emitter");
  assert_eq!(em.diags, 0);

  // Next call is also refused and reads nothing.
  let (cst, out) = session.parse_lossless::<CountingLossless<'_>, _, _>(
    text,
    true,
    BindCountingEmitter::default(),
    counting_profile(),
    parse_items,
  );
  assert_eq!(out, Err(Failure::Halt(Halt::bytes(3, 10))));
  assert_eq!(session.spent(), 10);
  assert_eq!(
    scans.get(),
    scans_at_limit,
    "subsequent refused call calls lexer 0 times"
  );
  let (tree, em) = cst.finish(ROOT);
  assert_eq!(tree, Err(FinishError::NoSource));
  assert_eq!(em.binds, 0);
  assert_eq!(em.diags, 0);
}

/// Test 3: unliftable stops latch identically in lossless and plain modes, and both modes share
/// one latch and one budget in one session.
#[test]
fn unliftable_stop_latches_and_both_modes_share_latch_and_budget() {
  // Lossless item-budget stop latches for both lossless and plain attempts.
  let scans = ScanCounter::default();
  let mut session = PartialSession::new(scans.clone(), Budget::Bytes(30))
    .with_limits(Limits::DEFAULT.with_items(2));
  let (cst, out) = session.parse_lossless::<CountingLossless<'_>, _, _>(
    "abc",
    true,
    BindCountingEmitter::default(),
    counting_profile(),
    parse_items,
  );
  let expected_halt = Halt::budget(2, 2);
  assert_eq!(out, Err(Failure::Halt(expected_halt)));
  assert_eq!(session.latched(), Some(&expected_halt));
  assert_eq!(session.spent(), 3);
  let (partial, em) = cst.finish_partial(ROOT);
  assert_eq!(em.binds, 1);
  assert_eq!(
    partial.expect("partial tree up to item budget").to_string(),
    "abc"
  );

  let scans_after_latch = scans.get();
  let (cst, lossless_again) = session.parse_lossless::<CountingLossless<'_>, _, _>(
    "abcd",
    true,
    BindCountingEmitter::default(),
    counting_profile(),
    parse_items,
  );
  assert_eq!(lossless_again, Err(Failure::Halt(expected_halt)));
  assert_eq!(session.spent(), 3);
  assert_eq!(scans.get(), scans_after_latch);
  let (tree, em) = cst.finish_partial(ROOT);
  assert_eq!(tree, Err(FinishError::NoSource));
  assert_eq!(em.binds, 0);

  let plain_again = session.parse::<CountingPlain<'_>, _>("abcd", true, Fatal, |inp| {
    while inp.next()?.is_some() {}
    Ok(())
  });
  assert_eq!(plain_again, Err(Failure::Halt(expected_halt)));
  assert_eq!(session.spent(), 3);
  assert_eq!(scans.get(), scans_after_latch);

  // Plain and lossless share one byte budget, and a plain stop latches lossless too.
  let scans = ScanCounter::default();
  let mut session = PartialSession::new(scans.clone(), Budget::Bytes(10));
  let out = session.parse::<CountingPlain<'_>, _>("abc", false, Fatal, |inp| {
    while inp.next()?.is_some() {}
    Ok(())
  });
  assert!(matches!(out, Err(Failure::Halt(Halt::Incomplete { .. }))));
  assert_eq!(session.spent(), 3);

  let (cst, out) = session.parse_lossless::<CountingLossless<'_>, _, _>(
    "abcd",
    false,
    BindCountingEmitter::default(),
    counting_profile(),
    parse_items,
  );
  assert!(matches!(out, Err(Failure::Halt(Halt::Incomplete { .. }))));
  assert_eq!(session.spent(), 7);
  assert_eq!(*session.committed(), 3);
  assert_eq!(cst.finish_partial(ROOT).1.binds, 1);

  // 7 + 4 = 11 > 10: refused in lossless mode because plain already spent 3.
  let scans_before = scans.get();
  let (cst, out) = session.parse_lossless::<CountingLossless<'_>, _, _>(
    "abcd",
    true,
    BindCountingEmitter::default(),
    counting_profile(),
    parse_items,
  );
  assert_eq!(out, Err(Failure::Halt(Halt::bytes(3, 10))));
  assert_eq!(session.spent(), 7);
  assert_eq!(scans.get(), scans_before);
  let (tree, em) = cst.finish(ROOT);
  assert_eq!(tree, Err(FinishError::NoSource));
  assert_eq!(em.binds, 0);

  // Plain stop latches the shared session so lossless is refused without reading.
  let mut session = PartialSession::new(scans.clone(), Budget::Unbounded);
  let stopped =
    session.parse::<CountingPlain<'_>, _>("ab", false, Fatal, |inp| Err::<(), _>(inp.stop(77)));
  assert_eq!(stopped, Err(Failure::Halt(Halt::stopped(0, 77))));
  assert_eq!(session.latched(), Some(&Halt::stopped(0, 77)));
  let scans_before = scans.get();
  let (cst, lossless) = session.parse_lossless::<CountingLossless<'_>, _, _>(
    "abc",
    true,
    BindCountingEmitter::default(),
    counting_profile(),
    parse_items,
  );
  assert_eq!(lossless, Err(Failure::Halt(Halt::stopped(0, 77))));
  assert_eq!(scans.get(), scans_before);
  let (tree, em) = cst.finish_partial(ROOT);
  assert_eq!(tree, Err(FinishError::NoSource));
  assert_eq!(em.binds, 0);
}

/// Test 4: a refusing allocator halts with `Halt::Memory` without aborting and latches the
/// session.
#[test]
fn refusing_allocator_halts_with_memory_without_abort_and_latches() {
  // Path A: parser/input allocation refused under `NoHeap`.
  let scans = ScanCounter::default();
  let mut session = PartialSession::new(scans.clone(), Budget::Unbounded);
  let (cst, out) = session.parse_lossless_in::<CountingNoHeap<'_>, _, _>(
    "abc",
    true,
    Verbose::new_in(NoHeap),
    counting_profile(),
    |inp| {
      let _ = inp.boxed(0u8)?;
      parse_items(inp)
    },
    NoHeap,
  );
  assert!(matches!(out, Err(Failure::Halt(Halt::Memory { .. }))));
  assert!(matches!(session.latched(), Some(Halt::Memory { .. })));
  let _ = cst.finish_partial(ROOT);

  let scans_before = scans.get();
  let (cst, again) = session.parse_lossless_in::<CountingNoHeap<'_>, _, _>(
    "abcd",
    true,
    Verbose::new_in(NoHeap),
    counting_profile(),
    parse_items,
    NoHeap,
  );
  assert_eq!(again, out);
  assert_eq!(scans.get(), scans_before);
  assert_eq!(cst.finish_partial(ROOT).0, Err(FinishError::NoSource));

  // Path B: sink log fills under `NoHeap` and a lexer error surfaces `Halt::Memory` without abort.
  let scans = ScanCounter::default();
  let mut session = PartialSession::new(scans.clone(), Budget::Unbounded);
  let (cst, out) = session.parse_lossless_in::<CountingNoHeap<'_>, _, _>(
    "a!b",
    true,
    Verbose::new_in(NoHeap),
    counting_profile(),
    parse_items,
    NoHeap,
  );
  assert!(matches!(out, Err(Failure::Halt(Halt::Memory { .. }))));
  assert!(matches!(session.latched(), Some(Halt::Memory { .. })));
  assert_eq!(cst.finish_partial(ROOT).0, Err(FinishError::OutOfMemory));

  let scans_before = scans.get();
  let (cst, again) = session.parse_lossless_in::<CountingNoHeap<'_>, _, _>(
    "a!bc",
    true,
    Verbose::new_in(NoHeap),
    counting_profile(),
    parse_items,
    NoHeap,
  );
  assert_eq!(again, out);
  assert_eq!(scans.get(), scans_before);
  assert_eq!(cst.finish_partial(ROOT).0, Err(FinishError::NoSource));
}
