//! Stops, one by one: what the programs do by chance.

use super::*;
use crate::{
  SimpleSpan,
  next::{combinator::Action, parse::ParseInput as _},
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
