//! Stops, one by one: what the programs do by chance.

use super::*;
use crate::SimpleSpan;

/// A look stops the parse at each stop but one, and goes on giving it.
#[test]
fn a_stop_that_a_look_meets_is_the_parses() {
  fn look(
    src: &'static str,
    limits: Limits,
  ) -> (
    Vec<Result<Option<K>, Failed<Lex>>>,
    Result<Option<K>, Failed<Lex>>,
  ) {
    let mut inp = In::<Lex, Hooked<Lex>, ()>::with(src, Mode::default(), Holds::new(), limits);
    let mut ahead = inp.ahead();
    let seen = (0..4).map(|_| ahead.next()).collect();
    assert_eq!(inp.emitter().log(), Some(&vec![]), "a look tells nothing");
    (seen, inp.peek())
  }
  let (a, stop) = (Ok(Some(K::Name)), |halt| Err(Failure::Halt(halt)));
  let two = Limits {
    items: 2,
    ..Limits::DEFAULT
  };
  let spent = || stop(Halt::Budget { at: 3, limit: 2 });
  let seen = (vec![a.clone(), a.clone(), spent(), spent()], spent());
  assert_eq!(look("a b c d", two), seen);
  let open = Limits {
    is_final: false,
    ..Limits::DEFAULT
  };
  let waits = || stop(Halt::Incomplete { at: 1 });
  assert_eq!(
    look("a b", open),
    (vec![a.clone(), waits(), waits(), waits()], waits())
  );

  // A limit of the lexer's own stands in its place, and what is before it is parsed.
  let limit = || stop(Halt::Lexer { at: 2 });
  let (seen, next) = look("a <", Limits::DEFAULT);
  assert_eq!(
    (seen, next),
    (vec![a.clone(), limit(), limit(), limit()], a)
  );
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
  let stop = || Err(Failure::Halt(Halt::Stopped { at: 0 }));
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
