use core::{
  alloc::{AllocError, Allocator, Layout},
  cell::Cell,
  ptr::NonNull,
};
use std::{
  alloc::Global,
  collections::HashSet,
  format,
  panic::{AssertUnwindSafe, catch_unwind},
  string::{String, ToString},
  vec,
  vec::Vec,
};

use super::{oracle::lexers::*, *};
use crate::{
  ScanLookahead, SimpleSpan, Token,
  alloc::{DefaultAlloc, NewIn, few::Few},
  context::{FatalContext, ParserContext},
  emitter::Fatal,
  memory::{Heap, Ring, UpTo},
  parse::parse_in,
  problem::{UnexpectedEndOf, UnexpectedTokenOf},
  utils::Expected,
};

mod old;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Oops;

impl From<Bad> for Oops {
  fn from(_: Bad) -> Self {
    Self
  }
}

type Cx<'a, W = Heap<Slot<'a, Lex>>> = ParserContext<'a, Lex, Oops, Fatal, (), DefaultAlloc, W>;

/// No place is scanned twice while the memory suffices, no token owns anything, and nothing is
/// refused: neither by a rollback nor by a look ahead.
#[test]
fn nothing_is_scanned_twice() {
  fn go<'a>(inp: &mut Input<'a, Cx<'a>>, rng: &mut Rng, depth: u32) {
    for _ in 0..rng.below(8) {
      match rng.below(8) {
        0 => drop(inp.peek()),
        1 | 2 => drop(inp.next()),
        3 => {
          let mut ahead = inp.ahead();
          for _ in 0..rng.below(6) {
            drop(ahead.next());
          }
        }
        4 => {
          let point = inp.begin_point();
          if depth < 4 {
            go(inp, rng, depth + 1);
          }
          if rng.below(2) == 0 {
            inp.commit_point(point)
          } else {
            inp.rollback_point(point)
          }
        }
        5 if depth < 4 => inp.look_ahead(|inp| go(inp, rng, depth + 1)),
        _ if depth < 4 => {
          let keep = rng.below(2) == 0;
          inp.attempt(|inp| {
            go(inp, rng, depth + 1);
            keep.then_some(())
          });
        }
        _ => {}
      }
    }
  }
  for seed in crate::fuzz::seeds(if cfg!(miri) { 8 } else { 4_000 }) {
    let mut rng = Rng::new(seed);
    let parts = ["ab ", "12 ", "7. ", "%", "~", ") ", " "];
    let src: String = (0..rng.below(30)).map(|_| rng.pick(&parts)).collect();
    let mut inp = Input::<Cx<'_>>::new(&src, Fatal);
    PLACES.with_borrow_mut(Vec::clear);
    go(&mut inp, &mut rng, 0);
    while let Ok(Some(_)) = inp.next() {}
    assert_eq!(inp.look_ahead_spent(), 0, "the parse came to everything");
    PLACES.with_borrow(|places| {
      let mut seen = HashSet::new();
      for place in places {
        assert!(
          seen.insert(*place),
          "seed {seed}: {place:?} was scanned twice in {src:?}"
        );
      }
    });
  }
}

/// A run that a parser looks over, to know where it belongs, and then takes: lexed once and paid for once,
/// however long it is and however often it was looked over (#401).
#[test]
fn a_long_run_that_was_looked_over_is_lexed_once() {
  fn take<'a>(inp: &mut Input<'a, Cx<'a>>) -> usize {
    core::iter::from_fn(|| inp.next().ok().flatten()).count()
  }
  const RUN: usize = 300;
  let src = "a ".repeat(RUN);
  let limits = Limits::DEFAULT.with_items(RUN);
  let mut inp = Input::<Cx<'_>>::with(&src, Mode::default(), Fatal, limits);
  PLACES.with_borrow_mut(Vec::clear);
  for _ in 0..3 {
    assert_eq!(inp.look_ahead(take), RUN);
  }
  assert_eq!(take(&mut inp), RUN);
  assert!(inp.is_end().unwrap(), "no item was paid for twice");
  assert_eq!(PLACES.with_borrow(Vec::len), RUN + 1, "and the end");
}

/// A look-ahead takes tokens, and the parse still finds them in the memory.
#[test]
fn what_a_look_ahead_takes_is_there_for_the_parse() {
  fn take_all<'a>(inp: &mut Input<'a, Cx<'a>>) -> Vec<Lexeme> {
    let tokens = core::iter::from_fn(|| inp.next().ok().flatten());
    tokens.map(|token| token.data).collect()
  }
  let mut inp = Input::<Cx<'_>>::new("\"one\" \"two\" a", Fatal);
  let seen = inp.look_ahead(take_all);
  assert_eq!((inp.spent(), inp.look_ahead_spent()), (3, 3));
  assert_eq!(inp.look_ahead(take_all), seen);
  assert_eq!((inp.spent(), inp.look_ahead_spent()), (3, 3));
  assert!(matches!(inp.next(), Ok(Some(_))));
  assert_eq!((inp.spent(), inp.look_ahead_spent()), (3, 2));
  assert_eq!(take_all(&mut inp), seen[1..]);
  assert_eq!((inp.spent(), inp.look_ahead_spent()), (3, 0));
}

/// A memory that is full, or that gets no more, refuses an item: that is counted, the item is scanned
/// again when it is wanted, and the answer is the same.
#[test]
fn what_the_memory_refuses_is_counted() {
  fn go<C>(memory: C::Memory, alloc: C::Alloc) -> (Vec<Lexeme>, usize, u64)
  where
    C: Context<'static, Lexer = Lex, Error = Oops, Emitter = Fatal>,
  {
    let parts = Parts {
      memory,
      ..Parts::new_in(Fatal, alloc)
    };
    let mut inp = Input::<C>::from_parts("a b c d", parts);
    inp.look_ahead(|inp| while let Ok(Some(_)) = inp.next() {});
    let tokens = core::iter::from_fn(|| inp.next().ok().flatten());
    let tokens = tokens.map(|token| token.data).collect();
    (tokens, inp.spent(), inp.refused_items())
  }
  type Bounded = UpTo<Heap<Slot<'static, Lex>>>;
  let bounded = |most| {
    let memory = UpTo::new(Heap::new_in(Global), most);
    go::<Cx<'static, Bounded>>(memory, Global)
  };
  let (whole, spent, refused) = bounded(usize::MAX);
  assert_eq!((whole.len(), spent, refused), (4, 4, 0));
  for most in 0..4 {
    let (tokens, spent, refused) = bounded(most);
    assert_eq!(tokens, whole);
    assert!(spent > 4 && refused > 0, "{most}: {spent}, {refused}");
  }

  type InFew = ParserContext<'static, Lex, Oops, Fatal, (), Few<'static>>;
  let none = std::boxed::Box::leak(std::boxed::Box::new(Cell::new(0)));
  let few = Few(none);
  let (tokens, spent, refused) = go::<InFew>(Heap::new_in(few), few);
  assert_eq!(tokens, whole);
  assert!(spent > 4 && refused > 0, "{spent}, {refused}");
}

/// What a small memory refuses is paid for again. So a budget that is enough over a large one may stop
/// the parse here, and what the parse gives back says why.
#[test]
fn a_small_memory_spends_the_budget_sooner() {
  fn go<W>() -> (Result<usize, Option<Halt>>, bool)
  where
    W: Memory<Slot<'static, Lex>> + NewIn<Global>,
  {
    fn twice<C>(inp: &mut Input<'static, C>) -> PResult<'static, usize, C>
    where
      C: Context<'static, Lexer = Lex>,
    {
      let all = |inp: &mut Input<'static, C>| -> PResult<'static, usize, C> {
        let mut n = 0;
        while inp.next()?.is_some() {
          n += 1;
        }
        Ok(n)
      };
      inp.look_ahead(all)?;
      all(inp)
    }
    let parts = Parts {
      limits: Limits::DEFAULT.with_items(6),
      ..Parts::new(Fatal)
    };
    let (out, parts) = parse_in::<Cx<'static, W>, _>(twice, "a b c d", parts);
    let out = out.map_err(|failure| failure.halt().cloned());
    (out, parts.refused_items > 0)
  }
  assert_eq!(go::<Heap<_>>(), (Ok(4), false));
  assert_eq!(go::<Ring<_, 2>>(), (Ok(4), true));
  assert_eq!(go::<()>(), (Err(Some(Halt::budget(3, 6))), true));
}

/// A token that was passed over, and that nobody took out, is there after a rollback. One that was
/// handed out is scanned again.
#[test]
fn a_token_that_nobody_took_out_is_not_scanned_again() {
  let scans = || PLACES.with_borrow(Vec::len);
  for handed_out in [false, true] {
    let mut inp = Input::<Cx<'_>>::new("\"one\" \"two\" a", Fatal);
    PLACES.with_borrow_mut(Vec::clear);
    inp.attempt(|inp| {
      assert_eq!(
        inp.skip_while(|_| !handed_out),
        Ok(if handed_out { 0 } else { 3 })
      );
      while let Ok(Some(_)) = inp.next() {}
      None::<()>
    });
    assert_eq!(scans(), 4, "three tokens and the end");
    for text in ["one", "two"] {
      let token = inp.next().ok().flatten().expect("a token");
      assert_eq!(token.data, Lexeme::Str(Owned(text.into())));
    }
    assert_eq!(scans(), if handed_out { 6 } else { 4 });
  }
}

/// The `Drop` of a token panics while the state is changed: the token is still the next one, and not
/// one that was looked at behind it.
#[test]
fn a_panic_while_the_state_changes_moves_nothing() {
  let mut inp = Input::<Cx<'_>>::new("\"one\" a b", Fatal);
  let kinds = [K::Str, K::Name, K::Name].map(Some);
  assert_eq!(inp.kinds(), Ok(kinds));
  arm(1);
  let went = catch_unwind(AssertUnwindSafe(|| real(|| inp.set_state(Mode::default()))));
  assert!(disarm() && went.is_err());
  assert_eq!(inp.kinds(), Ok(kinds));
}

/// A token was given away in an attempt that went back, and is then taken by its kind alone. The one
/// behind it lost nothing, and is scanned once.
#[test]
fn a_token_that_was_given_away_costs_the_next_one_nothing() {
  let mut inp = Input::<Cx<'_>>::new("\"a\" \"b\" c", Fatal);
  assert_eq!(inp.peek(), Ok(Some(K::Str)));
  let gone: Option<()> = inp.attempt(|inp| {
    assert!(matches!(inp.next(), Ok(Some(_))));
    None
  });
  assert_eq!(gone, None);
  assert!(matches!(inp.eat(K::Str), Ok(Some(_))));
  let next = inp.next().map(|token| token.map(|token| token.data));
  assert_eq!(next, Ok(Some(Lexeme::Str(Owned("b".into())))));
  assert_eq!(inp.spent(), 2);
}

/// Inside of something that ends whole, the parse goes back by hand to a point that stood at a stop,
/// and a token's `Drop` panics on the way. What was begun as a whole is as if it had not been, and the
/// stop is one again.
#[cfg(feature = "pratt")]
#[test]
fn a_panic_on_the_way_back_to_a_stop_leaves_the_stop() {
  // Without a memory the token goes with the branch.
  let mut inp = Input::<Cx<'_, ()>>::new("a \"one\" b", Fatal);
  let went = catch_unwind(AssertUnwindSafe(|| {
    inp.whole(|inp| {
      inp.stop(7);
      let point = inp.begin_point();
      assert_eq!(inp.lift_stop(), Some(Halt::stopped(0, 7)));
      assert!(matches!(inp.next(), Ok(Some(_))));
      assert_eq!(inp.peek(), Ok(Some(K::Str)));
      arm(1);
      real(|| inp.rollback_point(point));
    });
  }));
  assert!(disarm() && went.is_err());
  assert_eq!(inp.peek(), Err(Failure::Halt(Halt::stopped(0, 7))));
  assert_eq!(inp.lift_stop(), Some(Halt::stopped(0, 7)));
  assert_eq!(inp.kinds(), Ok([K::Name, K::Str, K::Name].map(Some)));
}

/// Gives an empty token for ever.
struct Stands;

impl<'inp> Lexer<'inp> for Stands {
  type Offset = usize;
  type Source = str;
  type Token = Lexeme;
  type State = ();
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    _: &'inp str,
    at: usize,
    (): &mut (),
    _: &mut Aside<Lexeme, Bad>,
    (): &mut (),
  ) -> Scan<K> {
    Scan::Token {
      kind: K::Dedent,
      start: at,
      end: at,
    }
  }

  fn token(kind: K, text: &'inp str) -> Lexeme {
    Lexeme::Plain(kind, text.into())
  }
}

/// A lexer that never advances ends the parse after the same number of tokens, however the parser
/// reads, and at whatever memory.
#[test]
#[cfg_attr(
  miri,
  ignore = "65,536 tokens that take nothing: a count, and no smaller one is the limit"
)]
fn a_lexer_that_stands_still_is_stopped() {
  const MOST: usize = 65_536;
  type Cx<W> = ParserContext<'static, Stands, Oops, Fatal, (), DefaultAlloc, W>;

  fn ends<W>(name: &str, is_final: bool, step: impl Fn(&mut Input<'static, Cx<W>>, usize) -> bool)
  where
    W: Memory<Slot<'static, Stands>> + NewIn<DefaultAlloc> + 'static,
  {
    let limits = Limits {
      is_final,
      ..Limits::DEFAULT
    };
    let mut inp = Input::<Cx<W>>::with("some text", (), Fatal, limits);
    let steps = (0..2 * MOST).take_while(|&i| step(&mut inp, i)).count();
    assert_eq!(
      steps,
      MOST,
      "{name}, {is_final}, {}",
      std::any::type_name::<W>()
    );
    assert_eq!(inp.peek(), Err(Failure::Halt(Halt::Stuck { at: 0 })));
  }

  fn each<W: Memory<Slot<'static, Stands>> + NewIn<DefaultAlloc> + 'static>() {
    for is_final in [true, false] {
      ends::<W>("next", is_final, |inp, _| inp.next().is_ok());
      ends::<W>("kept", is_final, |inp, _| {
        inp.attempt(|inp| inp.next().ok()).is_some()
      });
      ends::<W>("declined, then next", is_final, |inp, _| {
        inp.attempt(|inp| inp.next().ok().and(None::<()>));
        inp.next().is_ok()
      });
      ends::<W>("by turns", is_final, |inp, i| match i % 2 {
        0 => inp.next().is_ok(),
        _ => inp.attempt(|inp| inp.next().ok()).is_some(),
      });
    }
    let mut inp = Input::<Cx<W>>::new("some text", Fatal);
    let mut ahead = inp.ahead();
    let seen = (0..2 * MOST).take_while(|_| ahead.next().is_ok()).count();
    assert_eq!(seen, MOST, "a look ahead, {}", std::any::type_name::<W>());
    let stuck = Err(Failure::Halt(Halt::Stuck { at: 0 }));
    assert_eq!(inp.peek(), stuck, "the stop is the parse's");
  }

  each::<()>();
  each::<Ring<Slot<'static, Stands>, 2>>();
  each::<Heap<Slot<'static, Stands>>>();
  each::<Heap<Slot<'static, Stands>, { usize::MAX }>>();
}

/// Gives as many empty tokens as its state says, and then a letter.
struct Rows;

impl<'inp> Lexer<'inp> for Rows {
  type Offset = usize;
  type Source = str;
  type Token = Lexeme;
  type State = usize;
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    src: &'inp str,
    at: usize,
    left: &mut usize,
    _: &mut Aside<Lexeme, Bad>,
    (): &mut (),
  ) -> Scan<K> {
    let (kind, end) = match *left {
      0 if at == src.len() => return Scan::End { at },
      0 => (K::Name, at + 1),
      _ => (K::Dedent, at),
    };
    *left = left.saturating_sub(1);
    Scan::Token {
      kind,
      start: at,
      end,
    }
  }

  fn token(kind: K, text: &'inp str) -> Lexeme {
    Lexeme::Plain(kind, text.into())
  }
}

/// A token with a width ends a row of empty ones, also if a checkpoint is open: when the token behind it
/// is given back, the next row is counted from its own beginning.
#[test]
#[cfg_attr(
  miri,
  ignore = "65,536 tokens that take nothing: a count, and no smaller one is the limit"
)]
fn a_row_of_empty_tokens_ends_at_a_letter() {
  const ROW: usize = 40_000;
  type I = Input<'static, ParserContext<'static, Rows, Oops, Fatal>>;
  let looks: [fn(&mut I); 4] = [
    |inp| drop(inp.peek()),
    |inp| {
      let mut branch = inp.begin();
      drop(branch.peek());
      branch.commit();
    },
    |inp| {
      let mut branch = inp.begin();
      drop(branch.peek());
      branch.rollback();
    },
    |inp| drop(inp.look_ahead(|inp| inp.peek())),
  ];
  for (way, look) in looks.into_iter().enumerate() {
    let mut inp = I::with("ab", ROW, Fatal, Limits::DEFAULT);
    let row = |inp: &mut I| {
      let is_empty =
        |inp: &mut I| matches!(inp.next(), Ok(Some(token)) if token.data.kind() == K::Dedent);
      let empty = (0..=ROW).take_while(|_| is_empty(inp)).count();
      assert_eq!(empty, ROW, "{way}");
    };
    row(&mut inp);
    look(&mut inp);
    inp.set_state(ROW);
    row(&mut inp);
  }
}

/// A token that a branch took out and gave back comes again for nothing, also when it has to be lexed
/// again: whatever the grammar does, five tokens cost five.
#[test]
fn a_token_is_paid_for_once() {
  const TEXT: &str = "\"a\" b \"c\" d \"e\"";
  let run = |items| {
    let limits = Limits {
      items,
      levels: 0,
      ..Limits::DEFAULT
    };
    Input::<Cx<'_>>::with(TEXT, Mode::default(), Fatal, limits)
  };
  let all = |inp: &mut Input<'static, Cx<'static>>| {
    let tokens = core::iter::from_fn(|| inp.next().transpose());
    let tokens: Vec<_> = tokens.take_while(Result::is_ok).collect();
    tokens.len()
  };
  let mut inp = run(5);
  for _ in 0..3 {
    let declined = inp.attempt(|inp| {
      inp.attempt(|inp| (all(inp) == 5).then_some(()))?;
      None::<()>
    });
    assert_eq!((declined, inp.spent()), (None, 5));
  }
  // A stop that is lifted: what was read behind it is still there, and the token in front of it.
  let too_deep = inp.attempt(|inp| {
    let _ = inp.kinds::<4>();
    let _ = inp.descend(|_| Ok(()));
    None::<()>
  });
  assert_eq!(too_deep, None);
  assert!(matches!(inp.lift_stop(), Some(Halt::Depth { at: 0, .. })));
  assert_eq!((all(&mut inp), inp.spent()), (5, 5));
  assert_eq!(inp.is_end(), Ok(true));

  // With less, as many come again as were paid for.
  let mut inp = run(3);
  inp.attempt(|inp| (all(inp) == 9).then_some(()));
  inp.lift_stop();
  assert_eq!((all(&mut inp), inp.spent()), (3, 3));
  assert_eq!(
    inp.peek(),
    Err(Failure::Halt(Halt::Budget { at: 9, limit: 3 }))
  );
}

/// After a rollback, items that were paid for come again, also when the budget is spent. What has to
/// be scanned anew is charged, and stops.
#[test]
fn a_spent_budget_gives_again_what_was_paid_for() {
  fn go<W: Memory<Slot<'static, Lex>> + NewIn<DefaultAlloc> + 'static>(
    items: usize,
  ) -> (usize, Option<Halt>) {
    let limits = Limits {
      items,
      ..Limits::DEFAULT
    };
    let mut inp = Input::<Cx<'static, W>>::with("a b c d e", Mode::default(), Fatal, limits);
    let read = |inp: &mut Input<'static, Cx<'static, W>>| (0..3).all(|_| inp.next().is_ok());
    inp.attempt(|inp| {
      assert!(read(inp), "three items are within the budget");
      None::<()>
    });
    let mut again = 0;
    loop {
      match inp.next() {
        Ok(Some(_)) => again += 1,
        Ok(None) => return (again, None),
        Err(failure) => return (again, failure.halt().cloned()),
      }
    }
  }
  // The memory holds them: they come again, and the fourth is one too many.
  assert_eq!(
    go::<Heap<Slot<'static, Lex>>>(3),
    (3, Some(Halt::Budget { at: 5, limit: 3 }))
  );
  assert_eq!(
    go::<Heap<Slot<'static, Lex>>>(5),
    (5, None),
    "the end is no item"
  );
  // No memory: each of the three is scanned and paid for once more.
  assert_eq!(go::<()>(3), (0, Some(Halt::Budget { at: 0, limit: 3 })));
  assert_eq!(go::<()>(5), (2, Some(Halt::Budget { at: 3, limit: 5 })));
  assert_eq!(go::<()>(8), (5, None));
}

/// The same holds for a look: it sees the end on a budget that is spent just there.
#[test]
fn a_look_sees_the_end_behind_a_spent_budget() {
  for items in 0..4 {
    let limits = Limits {
      items,
      ..Limits::DEFAULT
    };
    let mut inp = Input::<Cx<'_>>::with("a b", Mode::default(), Fatal, limits);
    let kinds = inp.kinds::<3>();
    if items < 2 {
      assert!(
        matches!(kinds, Err(Failure::Halt(Halt::Budget { .. }))),
        "{items}: {kinds:?}"
      );
    } else {
      assert_eq!(kinds, Ok([Some(K::Name), Some(K::Name), None]));
    }
    assert!(inp.spent() <= items);
  }
}

/// What stands next is the wrong one, or nothing does: each error names all that was wanted, and nothing
/// is taken.
#[test]
fn what_is_unexpected_names_what_was_wanted() {
  const WANTED: &[K] = &[K::Close, K::Dot];
  let all = Expected::one_of(WANTED);
  let mut inp = Input::<Cx<'_>>::new("  ab ", Fatal);
  let token = inp.unexpected_head(WANTED).expect("no stop");
  let token = token.expect("a token stands there");
  assert_eq!(
    (token.span(), token.expected()),
    (SimpleSpan::new(2, 4), Some(&all))
  );
  assert!(token.found().is_some());
  assert!(matches!(inp.next(), Ok(Some(_))), "it stays");

  assert_eq!(inp.unexpected_head(K::Close), Ok(None));
  let end = inp.unexpected_end(K::Close);
  assert_eq!(
    (end.offset(), end.expected()),
    (5, Some(&Expected::one(K::Close)))
  );
  let end = inp.unexpected_end(&[K::Close, K::Dot]);
  assert_eq!(end.expected(), Some(&all));
  // A set that is worked out where it is wanted.
  let end = inp.unexpected_end(WANTED.to_vec());
  assert_eq!(end.expected(), Some(&all));
}

/// A level is given back on every way out. A refused one stops the parse, until it goes back by hand.
#[test]
fn levels_come_back() {
  fn deep<'a>(inp: &mut Input<'a, Cx<'a>>, n: usize) -> PResult<'a, usize, Cx<'a>> {
    if n == 0 {
      Ok(inp.offset())
    } else {
      inp.descend(|inp| deep(inp, n - 1))
    }
  }
  let limits = Limits {
    levels: 2,
    ..Limits::DEFAULT
  };
  let mut inp = Input::<Cx<'_>>::with("a b c", Mode::default(), Fatal, limits);
  assert_eq!(inp.limits().levels, 2);
  assert_eq!(deep(&mut inp, 2), Ok(0));
  assert_eq!((inp.limits().levels, inp.levels_left()), (2, 2));
  let too_deep = Failure::Halt(Halt::Depth { at: 0, limit: 2 });
  let mut branch = inp.begin();
  assert_eq!(deep(&mut branch, 3), Err(too_deep.clone()));
  assert_eq!(branch.kinds::<1>(), Err(too_deep));
  branch.lift_stop();
  branch.rollback();
  let went = catch_unwind(AssertUnwindSafe(|| {
    let _ = inp.descend::<()>(|_| std::panic::resume_unwind(std::boxed::Box::new("bomb")));
  }));
  assert!(went.is_err());
  assert_eq!(deep(&mut inp, 2), Ok(0));
  assert_eq!(
    inp.kinds(),
    Ok([Some(K::Name), Some(K::Name), Some(K::Name), None])
  );
}

// ── guards and points ──

/// A panic that passes through a guard goes back, with either policy.
#[test]
fn a_guard_that_is_dropped_by_a_panic_goes_back() {
  fn go<P: DropPolicy>() {
    let mut inp = Input::<Cx<'_>>::new("a b c", Fatal);
    drop(inp.next());
    let went = catch_unwind(AssertUnwindSafe(|| {
      let mut guard = inp.begin_with::<P>();
      drop(guard.next());
      std::panic::resume_unwind(std::boxed::Box::new("bomb"));
    }));
    assert!(went.is_err());
    assert_eq!(inp.offset(), 1);
  }
  go::<Rollback>();
  go::<Commit>();
}

/// An error that leaves a guard's scope settles it by its policy.
#[test]
fn a_policy_says_what_a_drop_does() {
  fn go<P: DropPolicy>() -> usize {
    let mut inp = Input::<Cx<'_>>::new("a b c", Fatal);
    let branch = |inp: &mut Input<'static, Cx<'static>>| -> PResult<'static, (), Cx<'static>> {
      let mut guard = inp.begin_with::<P>();
      guard.next()?;
      Err(Oops.into())
    };
    assert!(branch(&mut inp).is_err());
    inp.offset()
  }
  assert_eq!((go::<Rollback>(), go::<Commit>()), (0, 1));
}

fn message(f: impl FnOnce()) -> String {
  let panic = catch_unwind(AssertUnwindSafe(f)).expect_err("a panic");
  match panic.downcast::<String>() {
    Ok(text) => *text,
    Err(other) => (*other.downcast::<&str>().expect("a text")).into(),
  }
}

/// A wrong name is refused, says why, and changes nothing.
#[test]
fn a_point_is_settled_by_its_own_name_and_in_order() {
  let mut inp = Input::<Cx<'_>>::new("a b c d", Fatal);
  let mut other = Input::<Cx<'_>>::new("a b c d", Fatal);
  let first = inp.begin_point();
  let foreign = other.begin_point();
  drop(inp.next());
  let second = inp.begin_point();
  drop(inp.next());
  assert!(message(|| inp.rollback_point(foreign)).starts_with("foreign session point"));
  assert!(message(|| inp.commit_point(first)).contains("a newer one is open"));
  let mut guard = inp.begin();
  assert!(message(|| guard.rollback_point(second)).contains("begun after it is open"));
  let inner = guard.begin_point();
  guard.rollback();
  assert!(message(|| inp.commit_point(inner)).starts_with("stale session point"));
  assert_eq!((inp.points(), inp.offset()), (2, 3));
  let mut moved = std::boxed::Box::new(inp);
  moved.rollback_point(second);
  assert_eq!(moved.offset(), 1);
  moved.commit_point(first);
  assert_eq!((moved.points(), moved.offset()), (0, 1));
  assert!(message(|| moved.commit_point(first)).starts_with("stale session point"));
  assert!(message(|| other.commit_point(first)).starts_with("foreign session point"));
}

/// Hands out the block again that came back last, as an arena does that is set back for each parse.
#[derive(Clone, Copy)]
struct Again<'a>(&'a Cell<Option<(NonNull<u8>, Layout)>>);

impl Again<'_> {
  fn put(self, block: Option<(NonNull<u8>, Layout)>) {
    if let Some((block, layout)) = self.0.replace(block) {
      // SAFETY: the block is the heap's and had this layout there, and it has left the cell.
      unsafe { Global.deallocate(block, layout) }
    }
  }
}

// SAFETY: every block is the heap's, and is nobody's while it lies in the cell, which all clones share.
unsafe impl Allocator for Again<'_> {
  fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
    match self.0.get() {
      Some((block, its)) if its == layout => {
        self.0.set(None);
        Ok(NonNull::slice_from_raw_parts(block, layout.size()))
      }
      _ => Global.allocate(layout),
    }
  }

  unsafe fn deallocate(&self, block: NonNull<u8>, layout: Layout) {
    self.put(Some((block, layout)));
  }
}

/// The name of a point says which input it is of, also when that one is gone and the next one has its
/// memory.
#[test]
fn a_point_of_a_parse_that_is_over_is_refused() {
  type InOne<'a> = ParserContext<'static, Lex, Oops, Fatal, (), Again<'a>, ()>;
  fn block(point: SessionPointId<'_>) -> String {
    let text = format!("{point:?}");
    let (_, rest) = text.split_once("block: ").expect("the address");
    rest.split(',').next().expect("a number").to_string()
  }
  let cell = Cell::new(None);
  // The context has to live as long as the source.
  let again = Again(std::boxed::Box::leak(std::boxed::Box::new(cell)));
  let mut inp = Input::<InOne<'static>>::new_in("a b", Fatal, again);
  let old = inp.begin_point();
  drop(inp);
  let mut inp = Input::<InOne<'static>>::new_in("a b", Fatal, again);
  assert!(message(|| inp.commit_point(old)).starts_with("foreign session point"));
  let point = inp.begin_point();
  assert_eq!(block(old), block(point), "the memory is the same");
  assert!(message(|| inp.commit_point(old)).starts_with("foreign session point"));
  inp.commit_point(point);
  drop(inp);
  again.put(None);
}

/// A guard that stays leaves the points open that were begun in it.
#[test]
fn a_point_outlives_the_guard_that_it_was_begun_in() {
  let mut inp = Input::<Cx<'_>>::new("a b c d", Fatal);
  let mut outer = inp.begin();
  let mut inner = outer.begin();
  drop(inner.next());
  let point = inner.begin_point();
  drop(inner.next());
  inner.commit();
  drop(outer.next());
  outer.commit();
  assert_eq!((inp.points(), inp.offset()), (1, 5));
  inp.rollback_point(point);
  assert_eq!(inp.offset(), 1);
}

/// A point may be kept in a branch that was begun after it, and that stands whatever becomes of the
/// branch. The branch goes back to where it began, and what was begun in it goes.
#[test]
fn a_point_is_kept_in_a_younger_branch() {
  for keep in [false, true] {
    let mut inp = Input::<Cx<'_>>::new("a b c d", Fatal);
    let point = inp.begin_point();
    drop(inp.next());
    let _ = inp.attempt(|inp| {
      drop(inp.next());
      inp.commit_point(point);
      assert_eq!(inp.points(), 0);
      let _left_open = inp.begin_point();
      keep.then_some(())
    });
    assert_eq!(
      (inp.points(), inp.offset()),
      if keep { (1, 3) } else { (0, 1) }
    );
    assert!(message(|| inp.commit_point(point)).starts_with("stale session point"));
    let is_open = inp.cold.open != back::Level::NONE;
    assert_eq!(is_open, keep, "nothing else keeps what is lexed");
  }
}

/// A savepoint of a branch goes with an older point of the same branch.
#[test]
fn a_savepoint_goes_with_an_older_point() {
  let mut inp = Input::<Cx<'_>>::new("a b c d", Fatal);
  let mut txn = inp.begin_stacked();
  let kept = txn.savepoint();
  let point = txn.begin_point();
  drop(txn.next());
  let gone = txn.savepoint();
  drop(txn.next());
  txn.rollback_point(point);
  assert!(message(|| txn.rollback_to(gone)).contains("is stale"));
  assert_eq!(txn.offset(), 0);
  let point = txn.begin_point();
  drop(txn.next());
  let younger = txn.savepoint();
  drop(txn.next());
  txn.commit_point(point);
  txn.rollback_to(younger);
  assert_eq!(txn.offset(), 1, "a point that is kept takes nothing along");
  txn.rollback_to(kept);
  assert_eq!(txn.offset(), 0);
}

/// An older point is kept in something that a panic takes back as a whole: it stays so, and what was
/// begun in there goes.
#[cfg(feature = "pratt")]
#[test]
fn a_panic_leaves_no_point_of_what_it_takes_back() {
  let mut inp = Input::<Cx<'_>>::new("a b c d", Fatal);
  let point = inp.begin_point();
  drop(inp.next());
  let went = catch_unwind(AssertUnwindSafe(|| {
    inp.whole(|inp| {
      assert!(
        message(|| inp.rollback_point(point))
          .contains("an expression or a node that was begun after")
      );
      inp.commit_point(point);
      let _left_open = inp.begin_point();
      drop(inp.next());
      let _left_open = inp.begin_point();
      panic!("out of here");
    })
  }));
  assert!(went.is_err());
  assert_eq!((inp.points(), inp.offset()), (0, 1));
  assert_eq!(inp.cold.open, back::Level::NONE);
}

#[test]
fn a_savepoint_is_refused_once_it_is_gone() {
  let mut inp = Input::<Cx<'_>>::new("a b c d", Fatal);
  let mut other = Input::<Cx<'_>>::new("a b c d", Fatal);
  let mut txn = inp.begin_stacked_with::<Commit>();
  let mut foreign = other.begin_stacked();
  let first = txn.savepoint();
  drop(txn.next());
  let second = txn.savepoint();
  drop(txn.next());
  assert!(message(|| txn.rollback_to(foreign.savepoint())).contains("a different transaction"));
  txn.rollback_to(first);
  assert!(message(|| txn.release(second)).contains("is stale"));
  assert_eq!(txn.offset(), 0);
  drop(txn.next());
  txn.rollback_to(first);
  drop(txn.next());
  txn.release(first);
  drop((txn, foreign));
  assert_eq!(inp.offset(), 1, "the policy keeps it");
}

/// The longest match: a look that goes on, and remembers where the last match ended.
#[test]
fn a_longest_match_is_a_look() {
  let mut inp = Input::<Cx<'_>>::new("a.b.c+", Fatal);
  let mut ahead = inp.ahead();
  let mut best = 0;
  while let Ok(Some(K::Name)) = ahead.next() {
    best = ahead.given();
    if ahead.next() != Ok(Some(K::Dot)) {
      break;
    }
  }
  assert_eq!(ahead.accept(best), Ok(5));
}

// ── a source that grows ──

/// A grammar of items, `name number`, that can go on behind any of them.
fn item<'a>(inp: &mut Input<'a, Cx<'a>>) -> PResult<'a, Option<(String, SimpleSpan)>, Cx<'a>> {
  let Some(name) = inp.eat(K::Name)? else {
    return Ok(None);
  };
  match inp.eat(K::Int)? {
    Some(_) => Ok(Some((inp.text(&name).into(), inp.since(name.start())))),
    None => Err(Oops.into()),
  }
}

/// Cut anywhere, a source gives the same items as the whole one, and nothing before a finished item
/// is read twice, though the buffer moves each time.
#[test]
fn a_parse_goes_on_from_where_it_stopped() {
  let whole = "ab 12 c 3 def 456 g 7";
  let expected = [("ab", 0, 5), ("c", 6, 9), ("def", 10, 17), ("g", 18, 21)];
  for step in 1..whole.len() {
    let mut items = vec![];
    let mut from = Resume {
      at: 0,
      state: Mode::default(),
    };
    for end in (step..whole.len() + step).step_by(step) {
      let buffer = String::from(&whole[..end.min(whole.len())]);
      let limits = Limits {
        is_final: end >= whole.len(),
        ..Limits::DEFAULT
      };
      let mut inp = Input::<Cx<'_>>::resume_at(&buffer, from, Fatal, limits);
      loop {
        match item(&mut inp) {
          Ok(Some((name, span))) => {
            items.push((name, span.start(), span.end()));
            from = inp.resume();
          }
          Ok(None) => break,
          Err(failure) => {
            let halt = failure.halt().expect("no error");
            assert!(halt.is_incomplete() && *halt.at() >= from.at, "{halt:?}");
            break;
          }
        }
      }
    }
    let items: Vec<_> = items
      .iter()
      .map(|(name, start, end)| (&**name, *start, *end))
      .collect();
    assert_eq!(items, expected, "in steps of {step}");
  }
}

/// A `.` says that it is decided by itself, so it is given though it is the last one.
#[test]
fn a_token_that_looked_at_nothing_is_not_held_back() {
  let limits = Limits {
    is_final: false,
    ..Limits::DEFAULT
  };
  let mut inp = Input::<Cx<'_>>::with("a.", Mode::default(), Fatal, limits);
  assert_eq!(inp.peek(), Ok(Some(K::Name)));
  inp.take();
  assert_eq!(inp.eat(K::Dot), Ok(Some(SimpleSpan::new(1, 2))));
  assert_eq!(inp.peek(), Err(Failure::Halt(Halt::Incomplete { at: 2 })));
  inp = inp.seal();
  assert_eq!((inp.is_final(), inp.peek()), (true, Ok(None)));
}

#[test]
fn a_session_adds_up_what_its_attempts_read() {
  fn names<'a>(inp: &mut Input<'a, Cx<'a>>) -> PResult<'a, usize, Cx<'a>> {
    let n = inp.skip_while(|token| token.data.kind() == K::Name)?;
    if inp.eat(K::Dot)?.is_some() {
      Err(inp.stop(7))
    } else {
      Ok(n)
    }
  }
  let mut session = PartialSession::new(Mode::default(), Budget::Bytes(20));
  let out = session.parse::<Cx<'_>, _>("ab c", false, Fatal, names);
  assert_eq!(out, Err(Failure::Halt(Halt::Incomplete { at: 2 })));
  assert_eq!((session.spent(), *session.committed()), (4, 2));
  let out = session.parse::<Cx<'_>, _>("ab cd e ", true, Fatal, names);
  assert_eq!((out, session.spent()), (Ok(3), 12));

  let short = catch_unwind(AssertUnwindSafe(|| {
    let _ = session.parse::<Cx<'_>, _>("ab", true, Fatal, names);
  }));
  assert!(short.is_err(), "a caller may only append");

  let refused = session.parse::<Cx<'_>, _>("ab cd e f", true, Fatal, names);
  assert_eq!(
    refused,
    Err(Failure::Halt(Halt::Bytes { at: 7, limit: 20 }))
  );
  assert_eq!(
    (session.spent(), session.latched()),
    (12, None),
    "it did nothing"
  );

  let mut session = PartialSession::new(Mode::default(), Budget::Unbounded);
  let stopped = session.parse::<Cx<'_>, _>("ab cd.", false, Fatal, names);
  assert_eq!(stopped, Err(Failure::Halt(Halt::stopped(6, 7))));
  let again = session.parse::<Cx<'_>, _>("ab cd e", true, Fatal, names);
  assert_eq!(again, stopped, "more text does not lift it");
}

/// Cut anywhere, a source that is said to be whole ends where it ends: no read, no look and no
/// search says that more may come.
#[test]
fn a_whole_source_is_never_incomplete() {
  let text = "ab.c 12 \"d e\" f";
  for end in 0..=text.len() {
    let cut = &text[..end];
    for way in 0..3 {
      let mut inp = Input::<Cx<'_>>::new(cut, Fatal);
      let stop = loop {
        let out = match way {
          0 => inp.next().map(|token| token.is_some()),
          1 => {
            let kinds = inp.kinds::<4>();
            kinds.and_then(|_| inp.next().map(|token| token.is_some()))
          }
          _ => inp.skip_while(|_| true).map(|tokens| tokens > 0),
        };
        match out {
          Ok(true) => {}
          Ok(false) => break None,
          Err(Failure::Error(_)) => {}
          Err(Failure::Halt(halt)) => break Some(halt),
        }
      };
      assert_eq!(stop, None, "{cut:?}, way {way}");
    }
  }
}

/// The limits of a session hold for each attempt.
#[test]
fn a_session_has_limits() {
  let limits = Limits {
    items: 2,
    ..Limits::DEFAULT
  };
  let mut session = PartialSession::new(Mode::default(), Budget::Unbounded).with_limits(limits);
  for (src, is_final, out) in [
    ("a b", false, Err(Failure::Halt(Halt::Incomplete { at: 1 }))),
    ("a b", true, Ok(2)),
    (
      "a b c",
      true,
      Err(Failure::Halt(Halt::Budget { at: 3, limit: 2 })),
    ),
    (
      "a b",
      true,
      Err(Failure::Halt(Halt::Budget { at: 3, limit: 2 })),
    ),
  ] {
    let mine = session.parse::<Cx<'_>, _>(src, is_final, Fatal, |inp| inp.skip_while(|_| true));
    assert_eq!(mine, out, "{src:?}");
  }
}

// ── two dialects, one grammar ──

macro_rules! dialect {
  ($lexer:ident, $kind:ident, $token:ident, $lang:ident, $comma:literal) => {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    enum $kind {
      Word,
      Comma,
    }

    impl fmt::Display for $kind {
      fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
      }
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct $token($kind);

    impl Token<'_> for $token {
      type Kind = $kind;
      type Error = Bad;

      const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

      fn kind(&self) -> $kind {
        self.0
      }

      fn is_trivia(&self) -> bool {
        false
      }
    }

    struct $lexer;

    impl<'inp> Lexer<'inp> for $lexer {
      type Offset = usize;
      type Source = str;
      type Token = $token;
      type State = ();
      type Scratch = ();
      type Span = SimpleSpan;

      fn scan(
        src: &'inp str,
        mut at: usize,
        (): &mut (),
        out: &mut Aside<$token, Bad>,
        (): &mut (),
      ) -> Scan<$kind> {
        let b = src.as_bytes();
        while b.get(at) == Some(&b' ') {
          at += 1;
        }
        let (kind, len) = match b.get(at) {
          None => return Scan::End { at },
          Some(&$comma) => ($kind::Comma, 1),
          Some(c) if c.is_ascii_lowercase() => {
            let word = b[at..].iter().take_while(|c| c.is_ascii_lowercase());
            ($kind::Word, word.count())
          }
          Some(_) => return out.error(Bad(at), at, at + 1),
        };
        Scan::Token {
          kind,
          start: at,
          end: at + len,
        }
      }

      fn token(kind: $kind, _: &'inp str) -> $token {
        $token(kind)
      }
    }

    struct $lang;

    impl<'inp> Words<'inp> for FatalContext<'inp, $lexer, Said, $lang> {
      const WORD: $kind = $kind::Word;
      const COMMA: $kind = $kind::Comma;
    }

    /// One error type for both languages, and each with its own words.
    impl<'inp> From<UnexpectedTokenOf<'inp, FatalContext<'inp, $lexer, Said, $lang>>> for Said {
      fn from(token: UnexpectedTokenOf<'inp, FatalContext<'inp, $lexer, Said, $lang>>) -> Self {
        assert!(token.found().is_some());
        Self(stringify!($lang), "a token")
      }
    }

    impl<'inp> From<UnexpectedEndOf<'inp, FatalContext<'inp, $lexer, Said, $lang>>> for Said {
      fn from(_: UnexpectedEndOf<'inp, FatalContext<'inp, $lexer, Said, $lang>>) -> Self {
        Self(stringify!($lang), "the end")
      }
    }
  };
}

#[derive(Debug, PartialEq, Eq)]
struct Said(&'static str, &'static str);

impl From<Bad> for Said {
  fn from(_: Bad) -> Self {
    Self("", "a text")
  }
}

/// What the shared grammar needs of a dialect.
trait Words<'inp>:
  Context<
    'inp,
    Lexer: Lexer<'inp, Source = str, Offset = usize, State = ()>,
    Emitter: Default,
    Error: From<UnexpectedTokenOf<'inp, Self>> + From<UnexpectedEndOf<'inp, Self>>,
  >
{
  const WORD: Kind<'inp, Self>;
  const COMMA: Kind<'inp, Self>;
}

dialect!(LexA, KindA, TokenA, LangA, b',');
dialect!(LexB, KindB, TokenB, LangB, b';');

fn words<'inp, C: Words<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, Vec<&'inp str>, C> {
  let mut words = vec![];
  loop {
    let word = inp.expect(C::WORD)?;
    words.push(inp.text(&word));
    if inp.eat(C::COMMA)?.is_none() {
      return Ok(words);
    }
  }
}

#[test]
fn two_dialects_share_a_grammar() {
  fn go<'a, C: Words<'a, Alloc: Default>>(src: &'a str) -> PResult<'a, Vec<&'a str>, C> {
    words(&mut Input::<C>::new(src, C::Emitter::default()))
  }
  type A<'a> = FatalContext<'a, LexA, Said, LangA>;
  type B<'a> = FatalContext<'a, LexB, Said, LangB>;
  assert_eq!(go::<A<'_>>("a, bc, d"), Ok(vec!["a", "bc", "d"]));
  assert_eq!(go::<B<'_>>("a; bc; d"), Ok(vec!["a", "bc", "d"]));
  assert_eq!(
    go::<A<'_>>("a, , d"),
    Err(Failure::Error(Said("LangA", "a token")))
  );
  assert_eq!(
    go::<B<'_>>("; d"),
    Err(Failure::Error(Said("LangB", "a token")))
  );
  assert_eq!(
    go::<B<'_>>("a;"),
    Err(Failure::Error(Said("LangB", "the end")))
  );
  assert_eq!(
    go::<B<'_>>("a, b"),
    Err(Failure::Error(Said("", "a text"))),
    "a comma is no token of that language"
  );
}
