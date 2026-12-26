#![cfg(feature = "std")]
// Excluded from miri entirely, and not by three `ignore`s: every test in this target reads
// `tests/ui/` off disk or spawns a compiler, and miri can do neither — `read_dir`/`open` are
// refused by its isolation and a process spawn aborts on `posix_spawnattr_init`. That abort is
// not a test failure; it takes the whole `cargo miri test --tests` run down before any other
// target is reached, which is how six miri jobs were failing while producing no result about
// the crate at all. Nothing here has a UB surface for miri to have an opinion about.
#![cfg(not(miri))]

//! What does not compile, and what the compiler says then.
//!
//! Each `tests/ui/*.rs` case fails to compile on purpose; the `.stderr` beside it is the message, byte
//! for byte. Most of them hold something that no test at run time can: that a rule of the types is there.
//! One of them, [`CASES`], holds a message that is written by hand, with
//! `#[diagnostic::on_unimplemented]`.
//!
//! **The `.stderr` files are generated, never hand-edited.** Regenerate with
//! `TRYBUILD=overwrite cargo +<MSRV> test -p tokora --all-features --test diagnostics` (the
//! MSRV declared in the workspace `Cargo.toml`) and review the diff.
//!
//! # The toolchain pin, and its honest cost
//!
//! rustc's diagnostic rendering churns between releases — note ordering, `help:` wording,
//! and the underline art all move — so a `.stderr` committed against stable would go red
//! on a schedule nobody controls. The files here are therefore generated on the crate's
//! **MSRV toolchain** (currently 1.100; see [`PINNED_RUSTC`]), and the test **skips itself on
//! any other rustc**.
//!
//! The cost of that is exact and worth stating rather than glossing: **this rail proves
//! the message only on the pinned MSRV.** A change that keeps that rendering intact while
//! breaking a later one passes here. What it does catch is the thing it was built for —
//! somebody deleting or rewriting an `on_unimplemented` attribute and the curated message
//! silently reverting to rustc's default, which is a source change, not a rustc change.
//!
//! Because the default gates run on a newer toolchain, this rail is only live where the MSRV
//! is: CI's `msrv` job runs it explicitly, on whatever toolchain `Cargo.toml`'s `rust-version`
//! currently declares. A bump to that declaration must regenerate the `.stderr` files and move
//! [`PINNED_RUSTC`] in the same change, or this rail goes back to skipping itself everywhere.

/// The toolchain the committed `.stderr` files were generated on. A rustc that does not
/// report this version skips the cases rather than diffing against another release's
/// rendering. Kept in step with the workspace `Cargo.toml`'s `rust-version` — see the module
/// docs above.
const PINNED_RUSTC: &str = "1.100.1";

/// The rustc trybuild's inner `cargo` will use: the `RUSTC` override if the environment
/// sets one, otherwise whatever `rustc` resolves to on `PATH` — which is the rustup shim,
/// and so honours `+<MSRV>` / `RUSTUP_TOOLCHAIN` exactly as the inner build will.
fn rustc_version() -> Option<String> {
  let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
  let out = std::process::Command::new(rustc)
    .arg("--version")
    .output()
    .ok()?;
  if !out.status.success() {
    return None;
  }
  // `rustc 1.100.1 (<commit> <date>)` -> `1.100.1`
  String::from_utf8(out.stdout)
    .ok()?
    .split_whitespace()
    .nth(1)
    .map(str::to_owned)
}

/// The line CI greps for. A skip must be **loud where it runs**, not merely printed: without
/// this the msrv job is green whether the harness compiled four cases or none, and a toolchain
/// bump would silently retire every compile-time rail routed through here.
///
/// Format is deliberately machine-shaped and deliberately not a doc-test: the CI step asserts
/// on the count, not on exit 0.
const LIVENESS_MARKER: &str = "TOKORA_TRYBUILD_EXECUTED_CASES";

#[test]
fn on_unimplemented_messages_match_their_committed_stderr() {
  match rustc_version() {
    Some(version) if version == PINNED_RUSTC => {}
    other => {
      // Report ZERO explicitly. The marker is always emitted, so "the job never printed it"
      // and "the job printed 0" are different observations, and CI can tell them apart.
      println!("{LIVENESS_MARKER}=0");
      eprintln!(
        "R8 skipped: the committed .stderr is pinned to rustc {PINNED_RUSTC}, this is {}. \
         Run under the toolchain the workspace Cargo.toml declares as `rust-version` (e.g. \
         `cargo +1.100 test -p tokora --all-features --test diagnostics`).",
        other.as_deref().unwrap_or("unknown")
      );
      return;
    }
  }

  let t = trybuild::TestCases::new();
  let mut executed = 0usize;
  for (case, _, _) in CASES {
    t.compile_fail(case);
    executed += 1;
  }
  for case in BOUND_CASES {
    t.compile_fail(case);
    executed += 1;
  }

  println!("{LIVENESS_MARKER}={executed}");
  assert!(
    executed > 0,
    "the trybuild harness handed zero cases to trybuild on the pinned toolchain — every \
     compile-time rail routed through this file is inert, and the test would otherwise have \
     passed by doing nothing"
  );
}

/// The harness's own census: the number of `.rs` cases in `tests/ui/` must equal the number
/// this file hands to trybuild.
///
/// A floor cannot detect a missing member — only an exact total can. A case file added to
/// `tests/ui/` and never registered in [`CASES`] or [`BOUND_CASES`] compiles nothing, proves
/// nothing, and is invisible to a `>= 1` check. This runs on **every** toolchain, because it
/// reads a directory rather than compiling anything.
#[test]
fn every_ui_case_file_is_registered() {
  let mut on_disk: std::vec::Vec<String> = std::fs::read_dir("tests/ui")
    .expect("tests/ui is readable")
    .filter_map(|e| {
      let name = e.ok()?.file_name().into_string().ok()?;
      name.ends_with(".rs").then_some(name)
    })
    .collect();
  on_disk.sort();

  let mut registered: std::vec::Vec<String> = CASES
    .iter()
    .map(|(c, _, _)| *c)
    .chain(BOUND_CASES.iter().copied())
    .map(|c| c.trim_start_matches("tests/ui/").to_owned())
    .collect();
  registered.sort();

  assert_eq!(
    on_disk, registered,
    "tests/ui/ and the harness's case lists disagree. A file on disk but not registered is a \
     rail that compiles nothing; a registered file not on disk is a rail that cannot run."
  );
}

/// The cases whose message is rustc's own.
///
/// - `problem_without_from`, `problem_not_listed`: the error of a grammar is checked exactly. A
///   combinator asks by std's `From` for each problem that it can meet, and a dialect lists them once.
///   The first is the user's half, a listed problem without a conversion, and the second the dialect's,
///   a production that uses a combinator beyond the list. Both messages name the problem.
/// - `repetition_problem`, `repetition_twice`: a maximum asks for its own problem, a list without one
///   does not, and a rule is said once.
/// - `pair_of_other_tokens`: what keeps the marks of two languages apart is their types of token.
/// - `cst_demote_cannot_be_inherited`: an emitter that builds a tree says itself how a node is taken
///   back. A default would be silent wherever a parser succeeds.
/// - `tracker_combined_check_cannot_be_narrowed`: what updates and checks at once comes from one blanket
///   impl, so no tracker can check less there than its `check` does (#265).
/// - `errors_has_no_structural_mutation_door`: nobody takes the container out of an `Errors` (#247).
/// - `diagnose_adapters_are_not_exact_size`: the iterators over a diagnostic do not claim a length.
/// - `node_brand_mismatch`: a node of one language is none of another.
const BOUND_CASES: &[&str] = &[
  "tests/ui/problem_without_from.rs",
  "tests/ui/problem_not_listed.rs",
  "tests/ui/repetition_problem.rs",
  "tests/ui/repetition_twice.rs",
  "tests/ui/pair_of_other_tokens.rs",
  "tests/ui/cst_demote_cannot_be_inherited.rs",
  "tests/ui/tracker_combined_check_cannot_be_narrowed.rs",
  "tests/ui/errors_has_no_structural_mutation_door.rs",
  "tests/ui/diagnose_adapters_are_not_exact_size.rs",
  "tests/ui/node_brand_mismatch.rs",
];

/// For each: the case, what the message says, and what rustc would say without the attribute.
///
/// `list_elsewhere`: no list goes to the heap of the program unseen. In a context with an allocator of
/// its own, a `Vec` without that allocator is refused.
const CASES: &[(&str, &str, &str)] = &[(
  "tests/ui/list_elsewhere.rs",
  "is not made with the allocator",
  "the trait bound `Vec",
)];

/// The half of this suite that does not need the pinned toolchain — and the half that closes the
/// golden-file rail's own hole.
///
/// A `.stderr` regenerated after an attribute was accidentally dropped is still a
/// perfectly valid rustc rendering, so the trybuild half above would bless it and go
/// green. This one would not: each golden file has to carry its trait's curated headline
/// and must not carry rustc's default phrasing for the same obligation. It reads files
/// only, so unlike the trybuild half it runs on **every** toolchain and in the default
/// gates.
#[test]
fn committed_stderr_carries_the_curated_message_not_rustcs_default() {
  for (case, curated, rustc_default) in CASES {
    let golden = case.replace(".rs", ".stderr");
    let text = std::fs::read_to_string(&golden)
      .unwrap_or_else(|err| panic!("{golden} is missing or unreadable: {err}"));

    assert!(
      text.contains(curated),
      "{golden} no longer carries the curated headline {curated:?} — either the \
       `on_unimplemented` attribute changed or the file was regenerated without it"
    );
    assert!(
      !text.contains(rustc_default),
      "{golden} carries rustc's default phrasing {rustc_default:?}, which means the \
       curated attribute is not reaching this obligation"
    );
  }
}
