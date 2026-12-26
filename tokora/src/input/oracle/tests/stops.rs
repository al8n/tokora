//! Stops, one by one: what the programs do by chance.

use super::*;
use crate::{
  Answer, Emitter, Ending, SimpleSpan,
  parse::{Action, ParseInput as _},
};

/// A look stops the parse at each stop, and goes on giving it.
#[test]
fn a_stop_that_a_look_meets_is_the_parses() {
  type Out = Result<Option<K>, Failed<Lex>>;
  fn look<M: Holds<Lex>>(src: &'static str, limits: Limits) -> (Vec<Out>, Out, Option<usize>) {
    let mut inp = In::<Lex, M, ()>::with(src, Mode::default(), M::new(), limits);
    let mut ahead = inp.ahead();
    let seen = (0..4).map(|_| ahead.next()).collect();
    (seen, inp.peek(), inp.emitter().log().map(Vec::len))
  }
  let a = || Ok(Some(K::Name));
  let stop = |halt| Err(Failure::Halt(halt));
  let two = Limits {
    items: 2,
    ..Limits::DEFAULT
  };
  let spent = || stop(Halt::Budget { at: 3, limit: 2 });
  let seen = (vec![a(), a(), spent(), spent()], spent(), Some(0));
  assert_eq!(look::<Hooked<Lex>>("a b c d", two), seen);
  let open = Limits {
    is_final: false,
    ..Limits::DEFAULT
  };
  let waits = || stop(Halt::Incomplete { at: 1 });
  let seen = (vec![a(), waits(), waits(), waits()], waits(), Some(0));
  assert_eq!(look::<Hooked<Lex>>("a b", open), seen);

  // Which limit the lexer has met is told there, once. An emitter that ends the parse with it has the
  // error given before the stop.
  let limit = || stop(Halt::Lexer { at: 6 });
  let seen = (vec![a(), a(), limit(), limit()], limit(), Some(1));
  assert_eq!(look::<Hooked<Lex>>("a ! b <", Limits::DEFAULT), seen);
  let error = || Err(Failure::Error(Oops::Lexer(6)));
  let seen = (vec![a(), a(), error(), limit()], limit(), None);
  assert_eq!(look::<Fatal>("a ! b <", Limits::DEFAULT), seen);
}

/// A decision that hands the stop on with `?`, or makes nothing of it: the parse is stopped, and the
/// emitter holds the reason once. In an attempt that declines, too.
#[test]
fn a_decision_that_meets_a_limit_stops_the_parse() {
  type I = In<Lex, Hooked<Lex>, Heap<T>>;
  type Out = Result<(), Failed<Lex>>;
  let looks: [fn(&mut I) -> Out; 5] = [
    |inp| {
      let word = |inp: &mut I| inp.next().map(drop);
      let two = |ahead: &mut Ahead<'_, 'static, _>| {
        ahead.next()?;
        ahead.next()?;
        Ok(Action::Continue)
      };
      word.repeated_while(two).collect::<()>().parse_input(inp)
    },
    |inp| {
      let word = |inp: &mut I| inp.next().map(drop);
      let far = |ahead: &mut Ahead<'_, 'static, _>| {
        while ahead.next()?.is_some() {}
        Ok(())
      };
      word.peek_then(far).parse_input(inp)
    },
    |inp| inp.kinds::<4>().map(drop),
    |inp| {
      let mut ahead = inp.ahead();
      while ahead.next().is_ok_and(|kind| kind.is_some()) {}
      Err(ahead.next().expect_err("the stop"))
    },
    |inp| {
      let mut ahead = inp.ahead();
      while ahead.head()?.is_some() {
        ahead.next()?;
      }
      Ok(())
    },
  ];
  let stop = || Err(Failure::Halt(Halt::Lexer { at: 4 }));
  let log = vec![(SimpleSpan::new(4, 5), Oops::Lexer(4))];
  for (i, look) in looks.into_iter().enumerate() {
    let mut inp = input::<Hooked<Lex>>("a b < c");
    assert_eq!(look(&mut inp), stop(), "{i}");
    assert_eq!(inp.emitter().log(), Some(&log), "{i}");
    assert_eq!(inp.peek().map(drop), stop(), "{i}");
    let mut inp = input::<Hooked<Lex>>("a b < c");
    assert_eq!(inp.attempt(|inp| look(inp).ok()), None);
    assert_eq!(inp.emitter().log(), Some(&log), "{i}, and back");
    assert_eq!(inp.peek().map(drop), stop(), "{i}, and back");
  }
}

fn input<M: Holds<Lex>>(src: &'static str) -> In<Lex, M, Heap<T>> {
  Input::with(src, Mode::default(), M::new(), Limits::DEFAULT)
}

/// The ways to read a text up to its end, and to go back.
fn ways<M: Holds<Lex>>() -> [fn(&mut In<Lex, M, Heap<T>>); 5] {
  fn all<M: Holds<Lex>>(inp: &mut In<Lex, M, Heap<T>>) -> Result<(), Failed<Lex>> {
    while inp.next()?.is_some() {}
    Ok(())
  }
  [
    |inp| {
      inp.attempt(|inp| all(inp).ok().and(None::<()>));
    },
    |inp| {
      let _ = inp.attempt_parse(|inp| all(inp).map(|()| ParseAttempt::Accept(())));
    },
    |inp| {
      let _ = inp.look_ahead(all);
    },
    |inp| {
      let mut branch = inp.begin();
      let _ = all(&mut branch);
    },
    |inp| {
      inp.attempt(|inp| {
        inp.attempt(|inp| all(inp).ok());
        None::<()>
      });
    },
  ]
}

/// Which limit the lexer has met is told once, and stays told, whoever goes back over it.
#[test]
fn a_limit_of_the_lexers_is_told_outside_of_the_branch_too() {
  let stop = || Err(Failure::Halt(Halt::Lexer { at: 4 }));
  let log = vec![(SimpleSpan::new(4, 5), Oops::Lexer(4))];
  for way in ways::<Hooked<Lex>>() {
    let mut inp = input("a b < c");
    for _ in 0..2 {
      way(&mut inp);
      assert_eq!(inp.emitter().log(), Some(&log));
      assert_eq!(inp.peek(), stop());
    }
  }
  // An emitter that ends the parse with the error: it is given to the first who is not in a branch.
  for way in ways::<Hooked<Lex, true>>() {
    let mut inp = input("a b < c");
    way(&mut inp);
    way(&mut inp);
    assert_eq!(inp.emitter().log(), Some(&log));
    assert_eq!(inp.peek(), Err(Failure::Error(Oops::Lexer(4))));
    assert_eq!(inp.peek(), stop());
  }
}

/// An emitter that has enough stops the parse. In a branch that goes back it has not: what it was told
/// there is gone.
#[test]
fn a_stop_that_the_emitter_raises_goes_with_the_branch() {
  let stop = || Err(Failure::Halt(Halt::stopped(7, ENOUGH)));
  for way in ways::<Hooked<Lex, false, 3>>() {
    let mut inp = input("a ! ! b ! c");
    way(&mut inp);
    assert_eq!(inp.emitter().log(), Some(&vec![]));
    assert_eq!(inp.peek(), Ok(Some(K::Name)));
    // One that was there before the branch stays there.
    while inp.next().is_ok() {}
    assert_eq!(inp.emitter().log().map(Vec::len), Some(3));
    way(&mut inp);
    assert_eq!(inp.emitter().log().map(Vec::len), Some(3));
    assert_eq!(inp.peek(), stop());
  }
}

/// On a source that may go on, nothing that more text could lift ends the parse for good: neither the
/// budget at the end of what is there, nor a limit of the lexer's at the last item. And what is held
/// back is not paid for.
#[test]
fn a_source_that_may_go_on_waits_before_any_other_stop() {
  let kinds = |inp: &mut In<Lex, Fatal, ()>| {
    let mut kinds = vec![];
    loop {
      match inp.next() {
        Ok(Some(token)) => kinds.push(token.data.kind()),
        end => return (kinds.len(), end.map(drop)),
      }
    }
  };
  let run = |src, items, is_final| {
    let limits = Limits {
      items,
      is_final,
      ..Limits::DEFAULT
    };
    In::<Lex, Fatal, ()>::with(src, Mode::default(), Fatal, limits)
  };
  let stop = |halt| Err(Failure::Halt(halt));
  let waits = |at| stop(Halt::Incomplete { at });
  let spent = |at| stop(Halt::Budget { at, limit: 2 });

  for (src, whole, open) in [
    ("a b ", (2, Ok(())), (2, waits(3))),
    ("a b", (2, Ok(())), (1, waits(1))),
    // The third word may be a longer one, and is one too many in any case. Nobody asks for that.
    ("a b c", (2, spent(3)), (2, waits(3))),
    ("a b c ", (2, spent(3)), (2, spent(3))),
  ] {
    assert_eq!(kinds(&mut run(src, 2, true)), whole, "{src:?}");
    let mut inp = run(src, 2, false);
    let first = kinds(&mut inp);
    assert_eq!(first, open, "{src:?}, and more may come");
    for _ in 0..3 {
      // Asked again, the held-back item is lexed again, and costs nothing.
      inp.lift_stop();
      assert_eq!(
        kinds(&mut inp),
        (0, first.1.clone()),
        "{src:?}, asked again"
      );
    }
    assert_eq!(inp.spent(), first.0, "{src:?}");
    let rest = kinds(&mut inp.seal());
    assert_eq!((first.0 + rest.0, rest.1), whole, "{src:?}, sealed");
  }

  let limit = || Err(Failure::Error(Oops::Lexer(2)));
  assert_eq!(kinds(&mut run("a <", 9, true)), (1, limit()));
  assert_eq!(kinds(&mut run("a <", 9, false)), (1, waits(1)));
  assert_eq!(kinds(&mut run("a < ", 9, false)), (1, limit()));
  assert_eq!(kinds(&mut run("a <= ", 9, false)), (2, waits(4)));
}

/// The parse goes back to a stop, and another one was met since. Whoever goes back further has the first
/// one still, and the emitter hears of that one and not of the other.
#[test]
fn a_stop_brings_its_own_error_after_another() {
  let mut inp = In::<Lex, Hooked<Lex>, ()>::new("(((( (((((", Hooked::new());
  let to_the_limit = |inp: &mut In<Lex, Hooked<Lex>, ()>| {
    let mut ahead = inp.ahead();
    while let Ok(Some(_)) = ahead.next() {}
  };
  let raw = |raw| Mode {
    raw,
    ..Mode::default()
  };
  inp.attempt(|inp| {
    to_the_limit(inp);
    inp.attempt(|inp| {
      inp.set_state(raw(true));
      for _ in 0..5 {
        drop(inp.next());
      }
      inp.set_state(raw(false));
      to_the_limit(inp);
      inp.lift_stop();
      None::<()>
    });
    None::<()>
  });
  assert!(matches!(
    inp.peek(),
    Err(Failure::Halt(Halt::Lexer { at: 3 }))
  ));
  assert_eq!(
    inp.emitter().log().unwrap(),
    &[(SimpleSpan::new(3, 4), Oops::Lexer(3))]
  );
}

/// The same, and the first limit is met in no other state than the one that is gone. So it cannot be found
/// out again: the stop itself knows it.
#[test]
fn a_stop_knows_a_limit_that_was_met_in_another_state() {
  let mut inp = In::<Lex, Hooked<Lex>, Heap<T>>::new("( (", Hooked::new());
  let deep = Mode {
    depth: 3,
    ..Mode::default()
  };
  inp.attempt(|inp| {
    inp.attempt(|inp| {
      drop(inp.next());
      inp.set_state(deep);
      drop(inp.peek());
      None::<()>
    });
    inp.attempt(|inp| {
      inp.lift_stop();
      inp.set_state(deep);
      drop(inp.peek());
      inp.lift_stop();
      None::<()>
    });
    None::<()>
  });
  assert!(matches!(
    inp.peek(),
    Err(Failure::Halt(Halt::Lexer { at: 2 }))
  ));
  assert_eq!(
    inp.emitter().log().unwrap(),
    &[(SimpleSpan::new(2, 3), Oops::Lexer(2))]
  );
}

/// An emitter that ends the parse makes an error of a limit of the lexer's, and the stop stands behind it.
/// No recovery takes that error for one of the text.
#[test]
fn no_recovery_takes_a_limit_for_an_error() {
  type I = In<Lex, Fatal, Heap<T>>;
  type Out = PResult<'static, u8, Cx<Lex, Fatal, Heap<T>>>;
  fn all(inp: &mut I) -> Out {
    while inp.next()?.is_some() {}
    Ok(1)
  }
  fn each(src: &'static str, want: [Out; 3]) {
    let new = || I::new(src, Fatal);
    let recover = |_: &mut I, _: Oops| -> Out { Ok(0) };
    let in_place = |_: &mut I, _: usize, _: Oops| -> Out { Ok(0) };
    let neutral = |_: &K| Balance::<K>::Neutral;
    let out = [
      all.recover(recover).parse_input(&mut new()),
      all.inplace_recover(in_place).parse_input(&mut new()),
      all
        .skip_then_retry(neutral, |_: Spanned<&Lexeme, &SimpleSpan>| true)
        .parse_input(&mut new()),
    ];
    assert_eq!(out, want, "{src}");
  }
  let limit = || Err(Failure::Error(Oops::Lexer(3)));
  each("(((( a", [limit(), limit(), limit()]);
  // What is no token is an error of the text.
  each("a ! b", [Ok(0), Ok(0), Err(Failure::Error(Oops::Lexer(2)))]);
}

/// What a limit of the lexer's answers is given by the first call of a recovery that comes to it, and each
/// later one gives the stop, whatever the parser makes of the two. So a loop that keeps each error and goes
/// on comes to an end.
#[test]
fn a_recovery_gives_the_answer_of_a_limit_once() {
  type I<M> = In<Lex, M, Heap<T>>;
  type Out<M> = PResult<'static, u8, Cx<Lex, M, Heap<T>>>;
  fn all<M: Holds<Lex>>(inp: &mut I<M>) -> Out<M> {
    while inp.next()?.is_some() {}
    Ok(1)
  }
  /// Makes an error of its own of whatever it meets.
  fn own<M: Holds<Lex>>(inp: &mut I<M>) -> Out<M> {
    let all = inp.attempt(|inp| all(inp).ok());
    all.ok_or(Failure::Error(Oops::Own(0)))
  }
  fn each<M: Holds<Lex>>(first: fn(usize) -> Failed<Lex>) {
    let recoveries: [fn(&mut I<M>) -> Out<M>; 8] = [
      |inp| all.recover(|_, _| Ok(0)).parse_input(inp),
      |inp| own.recover(|_, _| Ok(0)).parse_input(inp),
      |inp| {
        let inner = all.recover(|_, _| Ok(0));
        { inner }.recover(|_, _| Ok(0)).parse_input(inp)
      },
      |inp| all.inplace_recover(|_, _, _| Ok(0)).parse_input(inp),
      |inp| own.inplace_recover(|_, _, _| Ok(0)).parse_input(inp),
      |inp| {
        let neutral = |_: &K| Balance::<K>::Neutral;
        all.skip_then_retry(neutral, |_| true).parse_input(inp)
      },
      |inp| {
        let neutral = |_: &K| Balance::<K>::Neutral;
        own.skip_then_retry(neutral, |_| true).parse_input(inp)
      },
      |inp| {
        // Here it is the skipping that comes to the limit.
        let neutral = |_: &K| Balance::<K>::Neutral;
        let never = |_: &mut I<M>| -> Out<M> { Err(Failure::Error(Oops::Own(0))) };
        never.skip_then_retry(neutral, |_| true).parse_input(inp)
      },
    ];
    for (src, at) in [("<", 0), ("a ((((", 5)] {
      let stop = || Err(Failure::Halt(Halt::Lexer { at }));
      for (i, recovery) in recoveries.into_iter().enumerate() {
        let mut inp = I::<M>::new(src, M::new());
        let calls = [(); 4].map(|()| recovery(&mut inp));
        assert_eq!(calls, [Err(first(at)), stop(), stop(), stop()], "{i} {src}");
        if let Some(log) = inp.emitter().log() {
          let limits = log.iter().filter(|(_, told)| *told == Oops::Lexer(at));
          assert_eq!(limits.count(), 1, "{i} {src}");
        }
      }
    }
  }
  each::<Fatal>(|at| Failure::Error(Oops::Lexer(at)));
  each::<Hooked<Lex, true>>(|at| Failure::Error(Oops::Lexer(at)));
  each::<Hooked<Lex>>(|at| Failure::Halt(Halt::Lexer { at }));
}

/// A recovery hands a stop on. One that the emitter has raised stays where it was met, with what the emitter
/// was told, and the next read gives it, too. Behind any other the parser is taken back.
#[test]
fn a_recovery_stays_at_a_stop_that_the_emitter_raised() {
  type I<M> = In<Lex, M, Heap<T>>;
  type Out<M> = PResult<'static, u8, Cx<Lex, M, Heap<T>>>;
  /// All that comes, if that does not begin with a name.
  fn all<M: Holds<Lex>>(inp: &mut I<M>) -> Out<M> {
    if inp.at(K::Name)? {
      return Err(Failure::Error(Oops::Own(0)));
    }
    while inp.next()?.is_some() {}
    Ok(1)
  }
  fn recover<M: Holds<Lex>>(inp: &mut I<M>) -> Out<M> {
    all.recover(|_, _| Ok(0)).parse_input(inp)
  }
  fn retry<M: Holds<Lex>>(inp: &mut I<M>) -> Out<M> {
    let neutral = |_: &K| Balance::<K>::Neutral;
    all.skip_then_retry(neutral, |_| true).parse_input(inp)
  }
  /// The place where the input stands behind it, and how much the emitter was told.
  fn stops<M: Holds<Lex>>(
    recovery: fn(&mut I<M>) -> Out<M>,
    src: &'static str,
    limits: Limits,
    stop: Halt,
  ) -> (usize, usize) {
    let stop = Failure::Halt(stop);
    let mut inp = I::<M>::with(src, Mode::default(), M::new(), limits);
    assert_eq!(recovery(&mut inp), Err(stop.clone()), "{src}");
    assert_eq!(inp.peek(), Err(stop), "{src}: the next read");
    (inp.offset(), inp.emitter().log().map_or(0, Vec::len))
  }
  type Two = Hooked<Lex, false, 2>;
  type All = Hooked<Lex>;
  let limits = Limits::DEFAULT;
  for recovery in [recover, retry] {
    let enough = Halt::stopped(1, ENOUGH);
    assert_eq!(stops::<Two>(recovery, "( ! ! b", limits, enough), (1, 2));
  }
  for recovery in [recover, retry] {
    let limit = Halt::Lexer { at: 4 };
    assert_eq!(stops::<All>(recovery, "( ! <", limits, limit), (0, 1));
    let (two, spent) = (limits.with_items(2), Halt::budget(3, 2));
    assert_eq!(stops::<All>(recovery, "( ! b", two, spent), (0, 0));
    let (more, waits) = (limits.with_is_final(false), Halt::incomplete(3));
    assert_eq!(stops::<All>(recovery, "( ! b", more, waits), (0, 0));
  }
  // The second try meets it. That the first token was passed over is told, and stays so.
  let enough = Halt::stopped(3, ENOUGH);
  assert_eq!(stops::<Two>(retry, "a ( ! b", limits, enough), (3, 2));
  let limit = Halt::Lexer { at: 6 };
  assert_eq!(stops::<All>(retry, "a ( ! <", limits, limit), (1, 2));
  let (more, waits) = (limits.with_is_final(false), Halt::incomplete(5));
  assert_eq!(stops::<All>(retry, "a ( ! b", more, waits), (1, 1));
}

/// Panics when it is told to go back while the flag stands, which goes with it. `ends`: it ends the parse
/// with a limit of the lexer's.
struct Reluctant<'a> {
  panics: &'a Cell<bool>,
  ends: bool,
}

impl Emitter<'static, Lex, Oops> for Reluctant<'_> {
  type Mark = ();

  fn mark(&mut self) {}

  fn rewind(&mut self, _: &usize, (): ()) {
    if self.panics.replace(false) {
      std::panic::resume_unwind(Box::new("not back"));
    }
  }

  fn error(&mut self, _: SimpleSpan, _: Oops) -> Answer<Oops> {
    Ok(())
  }

  fn lexer_error(&mut self, _: SimpleSpan, bad: Bad) -> Answer<Oops> {
    if self.ends {
      return Err(Ending::Error(bad.into()));
    }
    Ok(())
  }
}

/// The emitter panics when it is told to go back. The input has gone back all the same: what was begun in
/// the branch is over, and a stop that was met in it stands.
#[test]
fn a_way_back_is_whole_when_the_emitter_panics() {
  type I<'a> = Input<'static, ParserContext<'static, Lex, Oops, Reluctant<'a>>>;
  let panics = Cell::new(false);
  let new = || Reluctant {
    panics: &panics,
    ends: false,
  };
  let panics_in = |f: &mut dyn FnMut()| {
    panics.set(true);
    assert!(catch_unwind(AssertUnwindSafe(f)).is_err());
  };
  let stop = |inp: &mut I<'_>| drop(inp.stop(7));

  let mut inp = I::new("ab 1", new());
  let mut point = None;
  panics_in(&mut || {
    let mut branch = inp.begin();
    drop(branch.next());
    point = Some(branch.begin_point());
    stop(&mut branch);
    branch.rollback();
  });
  assert_eq!((inp.points(), inp.offset()), (0, 0));
  assert!(matches!(inp.lift_stop(), Some(Halt::Stopped { .. })));
  let point = point.unwrap();
  assert!(catch_unwind(AssertUnwindSafe(|| inp.rollback_point(point))).is_err());
  assert_eq!(inp.offset(), 0, "it was over");

  // A savepoint is gone back to more than once, so the stop is carried by hand there.
  let mut inp = I::new("ab 1", new());
  let mut branch = inp.begin_stacked_with::<Commit>();
  let save = branch.savepoint();
  drop(branch.next());
  stop(&mut branch);
  panics_in(&mut || branch.rollback_to(save));
  assert_eq!(branch.offset(), 0);
  assert!(matches!(branch.lift_stop(), Some(Halt::Stopped { .. })));
  // And it stays.
  assert!(matches!(branch.next(), Ok(Some(_))));
  branch.rollback_to(save);
  assert_eq!(branch.offset(), 0);
}

/// If the emitter panics before it was asked about a limit, the next read asks: what comes in front of the
/// stop comes there, too, as behind any way back.
#[test]
fn what_was_not_asked_on_the_way_is_asked_by_the_next_read() {
  type I<'a> = Input<'static, ParserContext<'static, Lex, Oops, Reluctant<'a>>>;
  let error = || Err(Failure::Error(Oops::Lexer(0)));
  let stop = || Err(Failure::Halt(Halt::Lexer { at: 0 }));
  for panic in [false, true] {
    let panics = Cell::new(false);
    let ends = true;
    let panics = &panics;
    let mut inp = I::new("<", Reluctant { panics, ends });
    // The first way back leaves an error that waits, and the second one has to bring it back.
    for _ in 0..2 {
      let mut branch = inp.begin();
      assert_eq!((branch.peek(), branch.peek()), (error(), stop()));
      panics.set(panic);
      let gone = catch_unwind(AssertUnwindSafe(|| branch.rollback()));
      assert_eq!(gone.is_err(), panic);
    }
    assert_eq!((inp.peek(), inp.peek()), (error(), stop()), "{panic}");
  }
}

/// Keeps how often it was told of a limit, and panics once when it is while the flag stands.
struct Strict<'a> {
  panics: &'a Cell<bool>,
  told: usize,
  told_in_a_panic: usize,
}

impl Emitter<'static, Lex, Oops> for Strict<'_> {
  type Mark = usize;

  fn mark(&mut self) -> usize {
    self.told
  }

  fn rewind(&mut self, _: &usize, told: usize) {
    self.told = told;
  }

  fn error(&mut self, _: SimpleSpan, _: Oops) -> Answer<Oops> {
    Ok(())
  }

  fn lexer_error(&mut self, _: SimpleSpan, _: Bad) -> Answer<Oops> {
    self.told_in_a_panic += usize::from(std::thread::panicking());
    if self.panics.replace(false) {
      std::panic::resume_unwind(Box::new("not told"));
    }
    self.told += 1;
    Ok(())
  }
}

/// A way back out of a panic tells the emitter of no limit: it may panic there, and a second panic ends
/// the program. The next read tells it.
#[test]
fn a_way_back_out_of_a_panic_tells_no_limit() {
  type I<'a> = Input<'static, ParserContext<'static, Lex, Oops, Strict<'a>>>;
  fn look(inp: &mut I<'_>) {
    drop(inp.next());
    drop(inp.peek());
    std::panic::resume_unwind(Box::new("the parser's"));
  }
  let ways: [fn(&mut I<'_>); 4] = [
    |inp| {
      inp
        .attempt(|inp| {
          look(inp);
          Some(())
        })
        .unwrap()
    },
    |inp| look(&mut inp.begin_with::<Commit>()),
    |inp| look(&mut inp.begin_stacked_with::<Commit>()),
    |inp| inp.whole(look),
  ];
  for (way, back) in ways.into_iter().enumerate() {
    for panics in [false, true] {
      let panics = &Cell::new(panics);
      let new = Strict {
        panics,
        told: 0,
        told_in_a_panic: 0,
      };
      let mut inp = I::new("a <", new);
      assert!(catch_unwind(AssertUnwindSafe(|| back(&mut inp))).is_err());
      assert_eq!(inp.offset(), 0, "{way}");
      assert_eq!(inp.emitter().told_in_a_panic, 0, "{way}");
      assert!(matches!(inp.next(), Err(Failure::Halt(Halt::Lexer { .. }))));
      assert_eq!(inp.emitter().told, 1, "{way}");
    }
  }
}

/// If a state panics when it is dropped, the input has not gone back. No savepoint takes the place where it
/// stands then for its own.
#[test]
fn a_savepoint_names_its_place_or_none() {
  use crate::{
    Silent,
    lexer::{Aside, Scan},
  };
  std::thread_local! {
    static PANICS: Cell<bool> = const { Cell::new(false) };
  }
  #[derive(Clone, Default)]
  struct Fuse;
  impl Drop for Fuse {
    fn drop(&mut self) {
      if PANICS.replace(false) {
        std::panic::resume_unwind(Box::new("not now"));
      }
    }
  }
  struct Fused;
  impl<'inp> Lexer<'inp> for Fused {
    type Offset = usize;
    type Source = str;
    type Token = Lexeme;
    type State = Fuse;
    type Scratch = ();
    type Span = SimpleSpan;

    fn scan(
      src: &'inp str,
      at: usize,
      _: &mut Fuse,
      _: &mut Aside<Lexeme, Bad>,
      (): &mut (),
    ) -> Scan<K> {
      let (kind, start, end) = (K::Name, at, at + 1);
      if at == src.len() {
        return Scan::End { at };
      }
      Scan::Token { kind, start, end }
    }

    fn token(kind: K, text: &'inp str) -> Lexeme {
      Lex::token(kind, text)
    }
  }
  let mut inp = Input::<ParserContext<'static, Fused, Oops, Silent, Heap<Slot<'_, Fused>>>>::new(
    "abcd", Silent,
  );
  let mut branch = inp.begin_stacked();
  let save = branch.savepoint();
  assert!(matches!(branch.next(), Ok(Some(_))));
  branch.set_state(Fuse);
  assert!(matches!(branch.next(), Ok(Some(_))));
  PANICS.set(true);
  assert!(catch_unwind(AssertUnwindSafe(|| branch.rollback_to(save))).is_err());
  let again = catch_unwind(AssertUnwindSafe(|| branch.rollback_to(save)));
  assert!(
    again.is_err() || branch.offset() == 0,
    "{}",
    branch.offset()
  );
}

/// Two limits at one place are two, if the lexer was in another state: the one that stops the parse last
/// goes back with the input. One that is only met again is the same, and is told once.
#[test]
fn a_limit_is_known_by_more_than_its_place() {
  use crate::Verbose;
  /// Stops everywhere, at a limit that its state names.
  struct Walls;
  impl<'inp> Lexer<'inp> for Walls {
    type Offset = usize;
    type Source = str;
    type Token = Lexeme;
    type State = usize;
    type Scratch = ();
    type Span = SimpleSpan;

    fn scan(
      _: &'inp str,
      at: usize,
      state: &mut usize,
      out: &mut crate::lexer::Aside<Lexeme, Bad>,
      (): &mut (),
    ) -> crate::lexer::Scan<K> {
      out.halt(Bad(*state), at, at + 1 + *state)
    }

    fn token(kind: K, text: &'inp str) -> Lexeme {
      Lex::token(kind, text)
    }
  }
  type I = Input<'static, ParserContext<'static, Walls, Oops, Verbose<Oops>>>;
  // Behind the inner way back, and behind both.
  let told = |between: fn(&mut I)| {
    let now = |inp: &I| {
      let told = inp.emitter().errors();
      told
        .map(|(span, error)| (*span, error.clone()))
        .collect::<Vec<_>>()
    };
    let mut inp = I::new("abcd", Verbose::new());
    let mut inner = vec![];
    inp.attempt(|inp| {
      drop(inp.peek());
      inp.attempt(|inp| {
        inp.lift_stop();
        between(inp);
        drop(inp.peek());
        None::<()>
      });
      inner = now(inp);
      None::<()>
    });
    assert!(matches!(
      inp.peek(),
      Err(Failure::Halt(Halt::Lexer { at: 0 }))
    ));
    (inner, now(&inp))
  };
  let first = (SimpleSpan::new(0, 1), Oops::Lexer(0));
  let second = (SimpleSpan::new(0, 3), Oops::Lexer(2));
  let both = vec![first.clone(), second.clone()];
  assert_eq!(told(|inp| inp.set_state(2)), (both, vec![second]));
  let once = (vec![first.clone()], vec![first]);
  assert_eq!(told(|_| ()), once);
  // Nor is it another one if a panic has taken the other state back.
  let out_of_a_panic = |inp: &mut I| {
    let gone = catch_unwind(AssertUnwindSafe(|| {
      inp.whole(|inp| {
        inp.set_state(2);
        std::panic::resume_unwind(Box::new(()));
      })
    }));
    assert!(gone.is_err());
  };
  assert_eq!(told(out_of_a_panic), once);
}

/// The error of a limit may panic when it is cloned. The place is not saved then, and nothing has begun:
/// what is open can still be settled.
#[test]
fn a_place_that_is_not_saved_is_not_open() {
  use crate::{
    ScanLookahead, Silent, Token,
    lexer::{Aside, Scan},
  };
  std::thread_local! {
    static PANICS: Cell<bool> = const { Cell::new(false) };
  }
  #[derive(Debug)]
  struct Brittle;
  impl Clone for Brittle {
    fn clone(&self) -> Self {
      if PANICS.replace(false) {
        std::panic::resume_unwind(Box::new("no clone"));
      }
      Self
    }
  }
  #[derive(Debug, Clone)]
  struct Nothing;
  impl Token<'_> for Nothing {
    type Kind = K;
    type Error = Brittle;

    const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

    fn kind(&self) -> K {
      K::Name
    }

    fn is_trivia(&self) -> bool {
      false
    }
  }
  struct Wall;
  impl<'inp> Lexer<'inp> for Wall {
    type Offset = usize;
    type Source = str;
    type Token = Nothing;
    type State = ();
    type Scratch = ();
    type Span = SimpleSpan;

    fn scan(
      _: &'inp str,
      at: usize,
      (): &mut (),
      out: &mut Aside<Nothing, Brittle>,
      (): &mut (),
    ) -> Scan<K> {
      out.halt(Brittle, at, at + 1)
    }

    fn token(_: K, _: &'inp str) -> Nothing {
      Nothing
    }
  }
  let mut inp = Input::<ParserContext<'static, Wall, (), Silent>>::new("a", Silent);
  let point = inp.begin_point();
  assert!(inp.peek().is_err());
  PANICS.set(true);
  assert!(catch_unwind(AssertUnwindSafe(|| drop(inp.begin()))).is_err());
  inp.rollback_point(point);
  assert_eq!(inp.points(), 0);
}
