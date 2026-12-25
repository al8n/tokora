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

/// A look-ahead has stopped the parse: the two runs are compared up to here.
const STOPPED: &str = "a look met a stop";

/// Runs `acts`. Outside every look-ahead it writes down after each step what that saw, what the
/// emitter holds, and what was spent outside the look-aheads.
fn play<S, M, W>(
  inp: &mut In<S, M, W>,
  acts: &[Act],
  looks: bool,
  inside: bool,
  seen: &mut Vec<String>,
) where
  S: Subject,
  M: Holds<S>,
  W: Memory<Slot<'static, S>> + 'static,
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
            seen.push(STOPPED.into());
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
      seen.push(format!(
        "{}: {saw} {:?} spent {}",
        name(act),
        inp.emitter().log(),
        spent - looked
      ));
    }
  }
}

/// `spent() - look_ahead_spent()` is what the same program spends with its look-aheads left out,
/// and they change nothing that it sees.
fn without_looks<S, W>()
where
  S: Subject,
  W: Memory<Slot<'static, S>> + 'static,
{
  fn once<S, M, W>(seed: u64)
  where
    S: Subject,
    M: Holds<S>,
    W: Memory<Slot<'static, S>> + 'static,
  {
    let mut rng = Rng::new(seed);
    let src = S::source(&mut rng);
    let program: Vec<Act> = (0..rng.below(16)).map(|_| act(&mut rng, 0)).collect();
    let run = |looks| {
      let limits = Limits {
        levels: 8,
        ..Limits::DEFAULT
      };
      let mut inp = In::<S, M, W>::with(src, Mode::default(), M::new(), limits);
      let mut seen = vec![];
      play(&mut inp, &program, looks, false, &mut seen);
      seen
    };
    let (with, without) = (run(true), run(false));
    for (step, (with, without)) in with.iter().zip(&without).enumerate() {
      if with == STOPPED {
        return;
      }
      assert_eq!(
        with, without,
        "seed {seed}, step {step} of {program:?} over {src:?}"
      );
    }
    assert_eq!(with.len(), without.len());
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

#[test]
fn looks_are_counted_apart_with_no_memory() {
  without_looks::<Lex, ()>();
}

#[test]
fn looks_are_counted_apart_with_a_small_memory() {
  without_looks::<Lex, Ring<T, 1>>();
  without_looks::<Lex, Ring<T, 4>>();
  without_looks::<Lex, Own<T>>();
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
