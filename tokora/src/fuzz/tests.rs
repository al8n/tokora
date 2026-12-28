use std::{collections::BTreeSet, format, string::String, vec, vec::Vec};

use super::*;

/// The seeds that a user runs are enough to do everything once.
#[test]
#[cfg_attr(
  miri,
  ignore = "the number of seeds is the point, and `input::oracle` runs a few of these programs"
)]
fn the_default_corpus_does_everything() {
  let coverage = run_seeds(0..DEFAULT_CORPUS);
  assert_eq!(coverage.missing(), []);
  assert!(coverage.is_complete());
}

#[test]
fn a_case_is_its_seed() {
  // Miri takes minutes for the seventh. This one is short, and does half of what there is.
  let seed = if cfg!(miri) { 139 } else { 7 };
  let case = Case::from_seed(seed);
  assert_eq!(case.seed(), seed);
  assert_eq!(run_case(case), run_case(case));
}

#[test]
fn a_coverage_says_what_is_missing() {
  let (mut some, mut others) = (Coverage::new(), Coverage::new());
  assert_eq!(some.missing(), Op::ALL);
  some.mark(Op::Peek);
  others.mark(Op::Next);
  some.merge(&others);
  let left = some.missing();
  assert_eq!(left.len(), Op::COUNT - 2);
  assert!(!left.contains(&Op::Peek) && !left.contains(&Op::Next));
  assert!(!some.is_complete());
  let labels: BTreeSet<_> = Op::ALL.iter().map(|op| op.label()).collect();
  assert_eq!(labels.len(), Op::COUNT, "two are called the same");
}

/// The public functions in `source`.
fn doors(source: &str) -> impl Iterator<Item = &str> {
  let lines = source.lines().map(str::trim_start);
  let bodies = lines.filter_map(|line| {
    let line = line.strip_prefix("pub ")?;
    let line = line.strip_prefix("const ").unwrap_or(line);
    line.strip_prefix("fn ")
  });
  bodies.map(|body| body.split(['(', '<']).next().expect("a name"))
}

/// A method of the input that comes later is driven by the programs, or stands here with the reason
/// why it is not.
#[test]
#[cfg_attr(miri, ignore = "it searches the source as a text")]
fn every_door_of_the_input_is_driven() {
  let sources = [
    include_str!("../input/mod.rs"),
    include_str!("../input/look.rs"),
    include_str!("../input/ahead.rs"),
    include_str!("../input/skip.rs"),
    include_str!("../input/session.rs"),
    include_str!("../input/back/mod.rs"),
    include_str!("../input/back/raw.rs"),
    include_str!("../input/back/stacked.rs"),
  ];
  let driver = [
    include_str!("../input/oracle/mod.rs"),
    include_str!("../input/oracle/tests/looks.rs"),
    #[cfg(feature = "rowan_0_17")]
    include_str!("../cst/programs.rs"),
  ];
  let not_driven: &[(&str, &[&str])] = &[
    (
      "`expect` and `try_expect` are made of it",
      &[
        "unexpected",
        "unexpected_head",
        "unexpected_end",
        "try_expect_is",
      ],
    ),
    (
      "heeded as `problem` is: see `combinator::tests::an_error_of_the_lexers_is_told_by_a_parser`",
      &["lexer_error"],
    ),
    ("made of `Ahead::next`", &["kinds"]),
    ("a view of the input for a callback", &["parse_state"]),
    (
      "the emitter's alone: see `conformance::emitter_forgets`",
      &["enter_label", "exit_label"],
    ),
    (
      "who is told, and nothing that is read: see `trace::tests`",
      &["with_tracer"],
    ),
    (
      "numbers that are handed on",
      &["limits", "with_items", "with_levels", "with_is_final"],
    ),
    (
      "the ways in and out with an allocator of the caller's: see `tests/no_heap.rs`",
      &[
        "new_in",
        "starting_in",
        "from_parts",
        "into_parts",
        "parse_in",
        "alloc",
        "boxed",
        "boxed_in",
        "list_with_capacity",
        "push_into",
        "out_of_memory",
      ],
    ),
  ];
  let known: Vec<&str> = not_driven
    .iter()
    .flat_map(|(_, names)| *names)
    .copied()
    .collect();
  let driven = |name: &str| {
    let called = [
      format!(".{name}("),
      format!(".{name}::<"),
      format!("::{name}("),
    ];
    let in_one = |source: &&str| called.iter().any(|call| source.contains(call.as_str()));
    driver.iter().any(in_one)
  };
  let mut left: Vec<String> = vec![];
  for name in sources.into_iter().flat_map(doors) {
    assert!(
      !(driven(name) && known.contains(&name)),
      "`{name}` is driven, and the list says that it is not"
    );
    if !driven(name) && !known.contains(&name) {
      left.push(name.into());
    }
  }
  assert_eq!(left, Vec::<String>::new(), "the programs never call these");
}
