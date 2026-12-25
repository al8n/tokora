//! A text that is cut off, against the whole one: a parser makes of it what it makes of the whole, or
//! it is stopped until more comes.

use super::*;

/// A small grammar. What it gives follows from the text alone. It makes nothing of a failure, like a
/// closure that can only say `None`.
#[derive(Debug)]
enum Rule {
  Is(K),
  Any,
  All(Vec<Rule>),
  /// The first one that fits.
  First(Vec<Rule>),
  /// What to do if the next tokens are of these kinds, and if not. They are asked for at once, or one
  /// after the other.
  If(Vec<K>, bool, Box<[Rule; 2]>),
  /// The same if the first rule fits here.
  Sees(Box<[Rule; 3]>),
  Many(Box<Rule>),
}

const COMMON: [K; 7] = [
  K::Name,
  K::Int,
  K::Dot,
  K::Open,
  K::Close,
  K::Str,
  K::Dedent,
];

fn rule(rng: &mut Rng, depth: u32) -> Rule {
  let some = |rng: &mut Rng, most| -> Vec<Rule> {
    let n = 1 + rng.below(most);
    (0..n).map(|_| rule(rng, depth + 1)).collect()
  };
  match rng.below(if depth < 4 { 12 } else { 4 }) {
    0..=2 => Rule::Is(rng.pick(&COMMON)),
    3 => Rule::Any,
    4 | 5 => Rule::All(some(rng, 3)),
    6 | 7 => Rule::First(some(rng, 3)),
    8 | 9 => {
      let kinds = (0..1 + rng.below(3)).map(|_| rng.pick(&COMMON)).collect();
      let at_once = rng.below(2) == 0;
      let ways = [rule(rng, depth + 1), rule(rng, depth + 1)];
      Rule::If(kinds, at_once, ways.into())
    }
    10 => {
      let ways = [(); 3].map(|()| rule(rng, depth + 1));
      Rule::Sees(ways.into())
    }
    _ => Rule::Many(rule(rng, depth + 1).into()),
  }
}

fn fits<M, W>(rule: &Rule, inp: &mut In<Lex, M, W>, out: &mut Vec<String>) -> Option<()>
where
  M: Holds<Lex>,
  W: Window<Lex>,
{
  match rule {
    Rule::Is(kind) => {
      let span = inp.eat(*kind).ok()??;
      out.push(format!("{kind:?} {span:?}"));
    }
    Rule::Any => {
      let token = inp.next().ok()??;
      out.push(format!("{token:?}"));
    }
    Rule::All(rules) => {
      for rule in rules {
        fits(rule, inp, out)?;
      }
    }
    Rule::First(rules) => {
      let len = out.len();
      let first = rules.iter().find_map(|rule| {
        out.truncate(len);
        inp.attempt(|inp| fits(rule, inp, out))
      });
      return first;
    }
    Rule::If(kinds, at_once, ways) => {
      let is = if *at_once {
        let seen = inp.kinds::<3>().unwrap_or([None; 3]);
        kinds
          .iter()
          .zip(seen)
          .all(|(kind, seen)| Some(*kind) == seen)
      } else {
        let mut ahead = inp.ahead();
        let mut is = |kind: &K| ahead.next().is_ok_and(|seen| seen == Some(*kind));
        kinds.iter().all(&mut is)
      };
      fits(&ways[usize::from(!is)], inp, out)?;
    }
    Rule::Sees(ways) => {
      let is = inp.look_ahead(|inp| fits(&ways[0], inp, &mut vec![]).is_some());
      fits(&ways[1 + usize::from(!is)], inp, out)?;
    }
    Rule::Many(rule) => loop {
      let len = out.len();
      let is = inp.attempt(|inp| fits(rule, inp, out)).is_some();
      if !is {
        out.truncate(len);
      }
      // One that takes nothing would fit for ever.
      if out.len() == len {
        break;
      }
    },
  }
  Some(())
}

/// What the grammar gives, where it ends, what the emitter holds, and the stop.
type Outcome = (Vec<String>, usize, String, Option<Halt>);

fn outcome<M, W>(rule: &Rule, src: &'static str, is_final: bool) -> Outcome
where
  M: Holds<Lex>,
  W: Window<Lex>,
{
  let limits = Limits {
    is_final,
    ..Limits::DEFAULT
  };
  let mut inp = In::<Lex, M, W>::with(src, Mode::default(), M::new(), limits);
  let mut out = vec![];
  let fit = fits(rule, &mut inp, &mut out);
  out.push(format!("{fit:?}"));
  (
    out,
    inp.offset(),
    format!("{:?}", inp.emitter().log()),
    inp.stopped(),
  )
}

fn cuts<M, W>(seed: u64)
where
  M: Holds<Lex>,
  W: Window<Lex>,
{
  let mut rng = Rng::new(seed);
  let src = Lex::source(&mut rng);
  let grammar = Rule::All((0..1 + rng.below(4)).map(|_| rule(&mut rng, 0)).collect());
  let whole = outcome::<M, W>(&grammar, src, true);
  for len in 0..=src.len() {
    let cut = outcome::<M, W>(&grammar, &src[..len], false);
    if !cut.3.as_ref().is_some_and(Halt::is_incomplete) {
      assert_eq!(cut, whole, "seed {seed}: {src:?} cut at {len}, {grammar:?}");
    }
  }
}

#[test]
fn a_cut_text_is_as_the_whole_one_or_waits() {
  for seed in seeds(1_500) {
    cuts::<Hooked<Lex>, Heap<T>>(seed);
    cuts::<Fatal, Ring<T, 2>>(seed);
  }
}

/// `item = long | short`: three words, or one. A look that comes to the end of what is there does not
/// know that the third word is missing.
#[test]
fn a_look_that_waits_is_no_answer() {
  fn item(inp: &mut In<Lex, Fatal, Heap<T>>) -> Result<&'static str, Failed<Lex>> {
    let long = inp.attempt(|inp| {
      (inp.kinds::<3>().ok()? == [Some(K::Name); 3]).then_some(())?;
      inp.ahead().accept(0).ok()?;
      inp.skip_while(|token| token.data.kind() == K::Name).ok()?;
      Some("long")
    });
    match long {
      Some(long) => Ok(long),
      None => inp.expect(K::Name).map(|_| "short"),
    }
  }
  let run = |src, is_final| {
    let limits = Limits {
      is_final,
      ..Limits::DEFAULT
    };
    item(&mut In::with(src, Mode::default(), Fatal, limits))
  };
  assert_eq!(run("a b c", true), Ok("long"));
  assert_eq!(run("a b ", true), Ok("short"));
  for (cut, at) in [("a b ", 3), ("a b c", 3), ("a", 0)] {
    let waits = Err(Failure::Halt(Halt::Incomplete { at }));
    assert_eq!(run(cut, false), waits, "{cut:?}");
  }
}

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
