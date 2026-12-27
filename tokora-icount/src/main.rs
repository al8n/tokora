//! Runs one workload a given number of times, and prints a checksum. A workload is a repetition
//! engine (`workloads.rs`), a Pratt driver (`pratt_rows.rs`), a loop over the input alone
//! (`input_rows.rs`), or, in the `cst` build, a tree built through a recording CST sink
//! (`cst_rows.rs`).
//!
//! It counts nothing. Everything that counts instructions is outside the compiled artefact,
//! in valgrind — `ci/icount/measure.py` runs this binary under `--tool=callgrind` at two
//! iteration counts and differences the two totals:
//!
//! ```text
//!     Ir(hi) - Ir(lo)  =  (hi - lo) x per-iteration cost
//! ```
//!
//! That subtraction is the reason the binary has no measurement framework, no timing, and no
//! setup/teardown markers. Every fixed cost of the process — the dynamic loader, `main`'s
//! prologue, building the fixture source, the allocator's first arena, the final `println!` —
//! appears identically in both runs and cancels EXACTLY. What is left is the loop body and
//! nothing else, with no client requests to place and no framework overhead inside the
//! measured region to argue about.
//!
//! It also makes the per-iteration figure independent of the environment the process was
//! started in. `envp` and `argv` are copied by the loader at a cost proportional to their size,
//! so a runner with a longer `PATH` shifts a whole-process count; it does not shift a
//! difference of two counts from the same process image.
//!
//! # Two builds
//!
//! The CST rows need tokora's `rowan_0_17`, and a feature applies to the whole build, so they
//! live behind this package's `cst` feature. Built without it, the binary lists the repetition
//! and Pratt rows, and it is the program those rows have always measured. Built with it, the
//! binary lists the CST rows and runs nothing else. `ci/icount/run.sh` makes both builds on
//! each side of a comparison, and `ci/icount/measure.py` reads each row from the binary that
//! lists it.
//!
//! The `cst` build still compiles the other modules, so that `cargo clippy --all-features`
//! lints them, but nothing in it reaches them, which is what their `dead_code` allowance below
//! is for. The build without the feature is the one whose dead-code lint covers them.
//!
//! # Usage
//!
//! ```text
//!     tokora-icount --list                 # one workload name per line
//!     tokora-icount <workload> <iterations>
//! ```

mod compat;
#[cfg(feature = "cst")]
#[cfg_attr(since_0_14, path = "cst_next.rs")]
mod cst_rows;
#[cfg_attr(feature = "cst", allow(dead_code))]
mod fixture;
#[cfg_attr(feature = "cst", allow(dead_code))]
mod input_rows;
#[cfg_attr(feature = "cst", allow(dead_code))]
mod list_rows;
#[cfg_attr(any(feature = "cst", since_0_14), allow(dead_code))]
mod pratt_fixture;
#[cfg_attr(feature = "cst", allow(dead_code))]
#[cfg_attr(since_0_14, path = "pratt_next.rs")]
mod pratt_rows;
#[cfg_attr(feature = "cst", allow(dead_code))]
#[cfg(not(since_0_14))]
mod workloads;
/// The repetitions of the layer before 0.14 have no rows here: `list_rows` has them.
#[cfg_attr(feature = "cst", allow(dead_code))]
#[cfg(since_0_14)]
mod workloads {
  pub(crate) const NAMES: &[&str] = &[];

  pub(crate) fn run(_: &str, _: u64) -> Option<usize> {
    None
  }
}

use std::process::ExitCode;

#[cfg(not(feature = "cst"))]
fn main() -> ExitCode {
  let args: Vec<String> = std::env::args().skip(1).collect();
  match args.as_slice() {
    [flag] if flag == "--list" => {
      let names = workloads::NAMES.iter().chain(pratt_rows::NAMES);
      let names = names.chain(input_rows::NAMES).chain(list_rows::NAMES);
      for name in names {
        println!("{name}");
      }
      ExitCode::SUCCESS
    }
    [name, iters] => match iters.parse::<u64>() {
      Ok(iters) => match workloads::run(name, iters)
        .or_else(|| pratt_rows::run(name, iters))
        .or_else(|| input_rows::run(name, iters))
        .or_else(|| list_rows::run(name, iters))
      {
        // The checksum is printed rather than discarded so that a run which parsed nothing is
        // distinguishable from one that parsed everything. `ci/icount/measure.py` requires the
        // two runs to report checksums in the ratio their iteration counts are in, which is a
        // cheap proof that the loop ran the number of times it was asked to.
        Some(acc) => {
          println!("{name} {iters} {acc}");
          ExitCode::SUCCESS
        }
        None => {
          eprintln!("tokora-icount: no workload named `{name}`");
          let known: Vec<&str> = workloads::NAMES
            .iter()
            .chain(pratt_rows::NAMES)
            .chain(input_rows::NAMES)
            .chain(list_rows::NAMES)
            .copied()
            .collect();
          eprintln!("tokora-icount: known workloads: {}", known.join(", "));
          ExitCode::FAILURE
        }
      },
      Err(e) => {
        eprintln!("tokora-icount: `{iters}` is not an iteration count: {e}");
        ExitCode::FAILURE
      }
    },
    _ => {
      eprintln!("usage: tokora-icount --list");
      eprintln!("       tokora-icount <workload> <iterations>");
      ExitCode::FAILURE
    }
  }
}

/// The `cst` build's entry: the same interface, over the CST rows alone. It is a second function
/// rather than a branch in the first, so that the build without the feature compiles the `main`
/// it always has, token for token.
#[cfg(feature = "cst")]
fn main() -> ExitCode {
  let args: Vec<String> = std::env::args().skip(1).collect();
  match args.as_slice() {
    [flag] if flag == "--list" => {
      for name in cst_rows::NAMES {
        println!("{name}");
      }
      ExitCode::SUCCESS
    }
    [name, iters] => match iters.parse::<u64>() {
      Ok(iters) => match cst_rows::run(name, iters) {
        // Printed for the reason the other build's `main` gives.
        Some(acc) => {
          println!("{name} {iters} {acc}");
          ExitCode::SUCCESS
        }
        None => {
          eprintln!("tokora-icount: no workload named `{name}` in the `cst` build");
          eprintln!(
            "tokora-icount: known workloads: {}",
            cst_rows::NAMES.join(", ")
          );
          ExitCode::FAILURE
        }
      },
      Err(e) => {
        eprintln!("tokora-icount: `{iters}` is not an iteration count: {e}");
        ExitCode::FAILURE
      }
    },
    _ => {
      eprintln!("usage: tokora-icount --list");
      eprintln!("       tokora-icount <workload> <iterations>");
      ExitCode::FAILURE
    }
  }
}
