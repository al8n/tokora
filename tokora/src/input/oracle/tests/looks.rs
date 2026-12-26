//! The same program with its look-aheads and without them.

use super::*;

/// A step of a program that is written down before it runs, so that it runs twice: with its
/// look-aheads, and without them.
#[derive(Debug)]
enum Act {
  Next,
  Peek,
  Head,
  Eat(K),
  /// Looks so far ahead, and takes so many of them.
  Ahead(usize, usize),
  Raw(bool),
  Skip(K),
  Attempt(Vec<Act>, bool),
  Guard(Vec<Act>, bool),
  Save(Vec<Act>, bool),
  Look(Vec<Act>),
}

fn acts(rng: &mut Rng, depth: u32) -> Vec<Act> {
  (0..rng.below(8)).map(|_| act(rng, depth)).collect()
}

fn act(rng: &mut Rng, depth: u32) -> Act {
  match rng.below(if depth < 3 { 17 } else { 10 }) {
    0..=2 => Act::Next,
    3 => Act::Peek,
    4 => Act::Head,
    5 => Act::Eat(rng.pick(&KINDS)),
    6 => {
      let far = rng.below(6) as usize;
      Act::Ahead(far, rng.below(far as u64 + 1) as usize)
    }
    7 => Act::Raw(rng.below(2) == 0),
    8 => Act::Skip(rng.pick(&KINDS)),
    9 => Act::Peek,
    10 => Act::Attempt(acts(rng, depth + 1), rng.below(2) == 0),
    11 => Act::Guard(acts(rng, depth + 1), rng.below(2) == 0),
    12 => Act::Save(acts(rng, depth + 1), rng.below(2) == 0),
    _ => Act::Look(acts(rng, depth + 1)),
  }
}

/// The step without those that it holds.
fn name(act: &Act) -> String {
  match act {
    Act::Look(_) => "Look".into(),
    Act::Attempt(..) => "Attempt".into(),
    Act::Guard(..) => "Guard".into(),
    Act::Save(..) => "Save".into(),
    act => format!("{act:?}"),
  }
}

/// What a step outside of every look-ahead left behind.
struct Step {
  /// What it saw, and what the emitter holds.
  saw: String,
  /// What was spent outside the look-aheads.
  spent: usize,
  /// What the memory has refused so far.
  refused: u64,
  /// A look-ahead has stopped the parse: the two runs are compared up to here.
  is_over: bool,
}

/// Runs `acts`, and writes down each step outside of every look-ahead.
fn play<S, M, W>(
  inp: &mut In<S, M, W>,
  acts: &[Act],
  looks: bool,
  inside: bool,
  seen: &mut Vec<Step>,
) where
  S: Subject,
  M: Holds<S>,
  W: Window<S>,
{
  for act in acts {
    let saw = match act {
      Act::Next => format!("{:?}", inp.next()),
      Act::Peek => format!("{:?}", inp.peek()),
      Act::Head => format!(
        "{:?}",
        inp
          .head()
          .map(|head| head.map(|head| (head.kind(), head.span())))
      ),
      Act::Eat(kind) => format!("{:?}", inp.eat(*kind)),
      Act::Ahead(far, taken) => {
        let mut ahead = inp.ahead();
        let kinds: Vec<_> = (0..*far).map(|_| ahead.next()).collect();
        let taken = (*taken).min(ahead.given());
        format!("{kinds:?} {:?}", ahead.accept(taken))
      }
      Act::Raw(raw) => {
        inp.set_state(Mode {
          raw: *raw,
          ..*inp.state()
        });
        String::new()
      }
      Act::Skip(kind) => format!("{:?}", inp.skip_while(|token| token.data.kind() == *kind)),
      Act::Attempt(inner, keep) => {
        let kept = inp.attempt(|inp| {
          play(inp, inner, looks, inside, seen);
          keep.then_some(())
        });
        format!("{kept:?}")
      }
      Act::Guard(inner, keep) => {
        let mut guard = inp.begin();
        play(&mut guard, inner, looks, inside, seen);
        if *keep {
          guard.commit();
        } else {
          drop(guard);
        }
        String::new()
      }
      Act::Save(inner, back) => {
        let to = inp.save();
        play(inp, inner, looks, inside, seen);
        if *back {
          inp.restore(to);
        } else {
          inp.commit(to);
        }
        String::new()
      }
      Act::Look(inner) => {
        // A stop that is met stays, also behind a look-ahead: the program goes on without it, on
        // both sides.
        inp.lift_stop();
        if looks {
          inp.look_ahead(|inp| play(inp, inner, looks, true, seen));
          // A look-ahead that meets a stop changes what the parse does: nothing is promised then.
          if inp.lift_stop().is_some() {
            seen.push(Step {
              saw: String::new(),
              spent: 0,
              refused: 0,
              is_over: true,
            });
            return;
          }
        }
        String::new()
      }
    };
    if std::env::var_os("TOKORA_SEED").is_some() {
      let c = &inp.cold;
      std::eprintln!(
        "{} {} | {inp:?} spent {} looked {} window {} to {} of {}, unmet {}, lost {}, aside {}",
        if inside { "  in a look" } else { "" },
        name(act),
        inp.spent(),
        c.looked,
        c.first.wrapping_sub(FIRST) as i64,
        c.next.wrapping_sub(FIRST) as i64,
        c.window.len(),
        c.unmet.wrapping_sub(FIRST) as i64,
        c.lost,
        !inp.aside.is_empty(),
      );
    }
    if !inside {
      let (spent, looked) = (inp.spent(), inp.look_ahead_spent());
      assert!(looked <= spent);
      seen.push(Step {
        saw: format!("{}: {saw} {:?}", name(act), inp.emitter().log()),
        spent: spent - looked,
        refused: inp.refused_items(),
        is_over: false,
      });
    }
  }
}

/// A program sees the same with its look-aheads and without them. And `spent() - look_ahead_spent()` is
/// what it spends without them, `always` or as long as the memory refuses nothing.
fn same<S, M, W>(
  src: &'static Src<'static, Cx<S, M, W>>,
  program: &[Act],
  always: bool,
  name: impl core::fmt::Display,
) where
  S: Subject,
  M: Holds<S>,
  W: Window<S>,
{
  let run = |looks| {
    let limits = Limits {
      levels: 8,
      ..Limits::DEFAULT
    };
    let mut inp = In::<S, M, W>::with(src, Mode::default(), M::new(), limits);
    let mut seen = vec![];
    play(&mut inp, program, looks, false, &mut seen);
    seen
  };
  let (with, without) = (run(true), run(false));
  for (step, (with, without)) in with.iter().zip(&without).enumerate() {
    if with.is_over {
      return;
    }
    let name = || format!("{name}, step {step} of {program:?} over {src:?}");
    assert_eq!(with.saw, without.saw, "{}", name());
    if always || with.refused == 0 && without.refused == 0 {
      assert_eq!(with.spent, without.spent, "{} spends as much", name());
    }
  }
  assert_eq!(with.len(), without.len());
}

fn without_looks<S, W>()
where
  S: Subject,
  W: Window<S>,
{
  fn once<S, M, W>(seed: u64)
  where
    S: Subject,
    M: Holds<S>,
    W: Window<S>,
  {
    let mut rng = Rng::new(seed);
    let src = S::source(&mut rng);
    let program: Vec<Act> = (0..rng.below(16)).map(|_| act(&mut rng, 0)).collect();
    same::<S, M, W>(src, &program, false, format_args!("seed {seed}"));
  }

  for seed in seeds(4_000) {
    let told = catch_unwind(|| {
      once::<S, Hooked<S>, W>(seed);
      once::<S, Fatal, W>(seed);
    });
    if let Err(why) = told {
      std::eprintln!("seed {seed} with {}", std::any::type_name::<W>());
      std::panic::resume_unwind(why);
    }
  }
}

/// The head was read before anything was open, so the window has it not. A look-ahead that comes back to
/// it lexes it again, and has to leave the parse the room that it had.
#[test]
fn a_look_leaves_the_parse_its_room() {
  let look = vec![
    Act::Ahead(4, 0),
    Act::Guard(vec![], false),
    Act::Look(vec![Act::Next]),
  ];
  let branch = vec![Act::Look(look), Act::Next, Act::Head];
  let program = [
    Act::Skip(K::Raw),
    Act::Guard(branch, false),
    Act::Next,
    Act::Peek,
  ];
  same::<Lex, Fatal, Ring<T, 1>>("}\"\"<", &program, true, "by hand");
}

/// The parse goes back over an item that a look-ahead has lexed again for it, and comes to it without the
/// window. Then nothing of the look-ahead's is left there that the parse could come to.
#[test]
fn an_item_that_the_parse_went_over_is_not_met() {
  let branch = vec![Act::Ahead(5, 1), Act::Look(vec![Act::Peek])];
  let program = [
    Act::Peek,
    Act::Attempt(branch, false),
    Act::Guard(vec![Act::Ahead(2, 0), Act::Ahead(2, 0)], false),
    Act::Ahead(3, 2),
  ];
  same::<Lex, Hooked<Lex>, Ring<T, 1>>("!%?!).<abx\"\"  ?!", &program, true, "by hand");
}

/// The head's token was given away, and a look-ahead that a panic ends has made it once more for itself.
/// The parse still has to make its own, so its next read is not the short one.
#[test]
fn a_token_that_a_look_made_again_is_the_looks_own() {
  let mut inp = In::<Lex, Fatal, Heap<T>>::new("\"a\" b", Fatal);
  drop(inp.peek());
  inp.attempt(|inp| {
    drop(inp.next());
    None::<()>
  });
  assert!(inp.cold.lost);
  let went = catch_unwind(AssertUnwindSafe(|| {
    inp.look_ahead(|inp| {
      drop(inp.head());
      std::panic::resume_unwind(std::boxed::Box::new("out of here"))
    })
  }));
  assert!(went.is_err());
  assert!(inp.cold.lost && is_hot_by_right(&inp));
}

#[test]
fn looks_are_counted_apart_with_no_memory() {
  without_looks::<Lex, ()>();
}

#[test]
fn looks_are_counted_apart_with_a_small_memory() {
  without_looks::<Lex, Ring<T, 1>>();
  without_looks::<Lex, Ring<T, 4>>();
  without_looks::<Lex, Own<T>>();
  without_looks::<Lex, Moody<T>>();
}

#[test]
fn looks_are_counted_apart_with_the_heap() {
  without_looks::<Lex, Heap<T, 3>>();
  without_looks::<Lex, Heap<T>>();
}

#[test]
fn looks_are_counted_apart_over_tokens_lexed_before() {
  without_looks::<Before, Ring<B, 2>>();
  without_looks::<Before, Heap<B>>();
}
