use std::env::{self, var};

fn main() {
  // Don't rerun this on changes other than build.rs, as we only depend on
  // the rustc version.
  println!("cargo:rerun-if-changed=build.rs");

  sanitizers();
  unoptimized();

  // Check for `--features=tarpaulin`.
  let tarpaulin = var("CARGO_FEATURE_TARPAULIN").is_ok();

  if tarpaulin {
    use_feature("tarpaulin");
  } else {
    // Always rerun if these env vars change.
    println!("cargo:rerun-if-env-changed=CARGO_TARPAULIN");
    println!("cargo:rerun-if-env-changed=CARGO_CFG_TARPAULIN");

    // Detect tarpaulin by environment variable
    if env::var("CARGO_TARPAULIN").is_ok() || env::var("CARGO_CFG_TARPAULIN").is_ok() {
      use_feature("tarpaulin");
    }
  }

  // Rerun this script if any of our features or configuration flags change,
  // or if the toolchain we used for feature detection changes.
  println!("cargo:rerun-if-env-changed=CARGO_FEATURE_TARPAULIN");
}

fn use_feature(feature: &str) {
  println!("cargo:rustc-cfg={}", feature);
}

/// Records whether this build is sanitizer-instrumented, as reported by the compiler.
///
/// # Why the tests cannot answer this themselves
///
/// Two integration tests read the address of a local and difference two of them —
/// `stack_per_level`'s bytes-per-nesting-level figure and `pratt_limit_unit_sink`'s frame-release
/// witness. Differencing addresses is a stack measurement only while they are offsets into one
/// contiguous native stack, and under a sanitizer they need not be: ASan's
/// `detect_stack_use_after_return` machinery can relocate a frame's locals onto a heap-backed fake
/// stack, and even with that off it inserts redzones that change every frame's size.
///
/// The fact wanted is `cfg(sanitize = "address")`, which needs `feature(cfg_sanitize)` — a
/// stable-compiled integration test cannot carry a feature gate. So both tests used to decide it
/// from `TOKORA_SANITIZER`, which nothing but `ci/sanitizer.sh` exports.
/// `RUSTFLAGS=-Zsanitizer=address cargo test`, the way anyone would actually reach for a
/// sanitizer, leaves it unset — and an unset variable read as "native stack" makes the probe print
/// heap-allocation spacing as bytes per nesting level. **Absence of an announcement is not
/// evidence of absence of instrumentation.**
///
/// A build script needs no feature gate to get the real answer: run the compiler with the flags
/// this build uses and read the cfgs it reports back. The answer then comes from rustc rather than
/// from a pattern match on flag text, so it covers every spelling of the flag and any sanitizer
/// added later. It is a property of the produced binary, so it is exported as a compile-time
/// value rather than left to be re-read from an environment the binary may not be running in.
///
/// # What it does when it cannot answer
///
/// It says so, and the readers refuse on that too. `TOKORA_BUILD_FLAGS_OPAQUE` is set whenever
/// there are rustflags and the compiler would not produce a cfg list for them; a build whose flags
/// cannot be interrogated is a build whose instrumentation cannot be excluded.
///
/// The compiler is only asked when there are rustflags at all, so an ordinary downstream build
/// pays nothing for this.
fn sanitizers() {
  // Without these the recorded answers outlive the flags they describe:
  // `rerun-if-changed=build.rs` alone would keep a sanitizer build's answer for the next
  // uninstrumented one, and the reverse, and would keep what `unoptimized` read of an opt-level
  // among the flags after the flags changed.
  println!("cargo:rerun-if-env-changed=CARGO_ENCODED_RUSTFLAGS");
  println!("cargo:rerun-if-env-changed=RUSTFLAGS");

  let encoded = var("CARGO_ENCODED_RUSTFLAGS").unwrap_or_default();
  let flags: Vec<&str> = encoded.split('\u{1f}').filter(|f| !f.is_empty()).collect();
  if flags.is_empty() {
    return;
  }

  let rustc = var("RUSTC").unwrap_or_else(|_| String::from("rustc"));
  let mut cmd = std::process::Command::new(rustc);
  cmd.arg("--print").arg("cfg");
  if let Ok(target) = var("TARGET") {
    cmd.arg("--target").arg(target);
  }
  cmd.args(&flags);

  match cmd.output() {
    Ok(out) if out.status.success() => {
      let text = String::from_utf8_lossy(&out.stdout);
      let mut found: Vec<&str> = text
        .lines()
        .filter_map(|line| line.trim().strip_prefix("sanitize=\""))
        .filter_map(|rest| rest.strip_suffix('"'))
        .collect();
      found.sort_unstable();
      found.dedup();
      if !found.is_empty() {
        println!(
          "cargo:rustc-env=TOKORA_BUILD_SANITIZERS={}",
          found.join(",")
        );
      }
    }
    _ => println!("cargo:rustc-env=TOKORA_BUILD_FLAGS_OPAQUE=1"),
  }
}

/// Sets `cfg(tokora_unoptimized)` when rustc compiles this crate at opt-level 0.
///
/// # What reads it
///
/// `InputRef::try_expect_map_or_stop`, the read every Pratt driver's loop makes for each head, is
/// forced inline where the build optimises and is a call under this cfg. Under it, too, the flat
/// driver's loop reads its heads through two functions of its own, `term_head` and
/// `after_operand`, where an optimised build reads them inline. At opt-level 0 LLVM's
/// always-inliner still runs, but rustc emits no lifetime markers and nothing colours the stack,
/// so no two slots of a frame share storage: a forced inline adds every slot of the callee's
/// inline tree to the caller's frame, for as long as the caller runs. The flat driver's loop
/// frame is live while its operand parser runs, and an operand parser that re-enters an
/// expression runs the next level's whole parse inside it, so each level of a nested expression
/// paid for both reads forced into that loop, and for the tokens they returned. As calls, their
/// frames are gone before the operand parser is asked.
///
/// # Where the level comes from
///
/// `OPT_LEVEL` is the level of the profile that compiles this package, a per-package override
/// included. Flags in `CARGO_ENCODED_RUSTFLAGS` (or `RUSTFLAGS` when `CARGO_ENCODED_RUSTFLAGS` is
/// unset) reach rustc after the profile's level and win in argument order, with the last flag
/// deciding across `-C`/`--codegen` `opt-level=N` and `opt_level=N`, `-O` (alone or in a combined
/// short-flag cluster such as `-gO`), and `@response-file` arguments expanded in place.
///
/// Because the Pratt drivers are generic and monomorphized in the crate that instantiates them,
/// this cfg reflects `tokora`'s own optimisation level rather than a downstream caller's; build
/// `tokora` and the crate instantiating its parsers at the same optimisation level.
fn unoptimized() {
  println!("cargo:rustc-check-cfg=cfg(tokora_unoptimized)");

  let profile_level_zero = var("OPT_LEVEL").is_ok_and(|level| level == "0");
  let encoded = var("CARGO_ENCODED_RUSTFLAGS").ok();
  let raw = var("RUSTFLAGS").ok();
  let flags = decode_rustflags(encoded.as_deref(), raw.as_deref());
  let scan = scan_unoptimized_flags(profile_level_zero, &flags);

  for path in &scan.response_files {
    println!("cargo:rerun-if-changed={path}");
  }
  if scan.unoptimized {
    println!("cargo:rustc-cfg=tokora_unoptimized");
  }
}

/// Decodes rustc flags from `CARGO_ENCODED_RUSTFLAGS` (`\x1f`-separated) when set, falling back
/// to whitespace-separated `RUSTFLAGS` when `CARGO_ENCODED_RUSTFLAGS` is absent.
fn decode_rustflags(encoded: Option<&str>, raw: Option<&str>) -> Vec<String> {
  match encoded {
    Some("") => Vec::new(),
    Some(encoded) => encoded.split('\u{1f}').map(String::from).collect(),
    None => raw
      .map(|raw| raw.split_whitespace().map(String::from).collect())
      .unwrap_or_default(),
  }
}

#[derive(Debug, PartialEq, Eq)]
struct FlagScan {
  unoptimized: bool,
  response_files: Vec<String>,
}

/// Scans rustc flags in argument order, starting from `profile_level_zero`, with the last
/// optimisation flag winning.
fn scan_unoptimized_flags<I, S>(profile_level_zero: bool, raw_flags: I) -> FlagScan
where
  I: IntoIterator<Item = S>,
  S: AsRef<str>,
{
  let (expanded, response_files) = expand_response_files(raw_flags);
  let mut level_zero = profile_level_zero;
  let mut flags = expanded.iter().map(String::as_str);

  while let Some(flag) = flags.next() {
    if flag == "--" {
      break;
    }

    if let Some(long) = flag.strip_prefix("--") {
      let codegen = if long == "codegen" {
        flags.next()
      } else if let Some(rest) = long.strip_prefix("codegen=") {
        Some(rest)
      } else {
        if !long.contains('=') && long_option_takes_value(long) {
          let _ = flags.next();
        }
        None
      };
      if let Some(level) = codegen.and_then(codegen_opt_level) {
        level_zero = level == "0";
      }
      continue;
    }

    if let Some(shorts) = flag.strip_prefix('-') {
      for (idx, ch) in shorts.char_indices() {
        match ch {
          'O' => level_zero = false,
          'C' => {
            let rest = &shorts[idx + ch.len_utf8()..];
            let codegen = if rest.is_empty() {
              flags.next()
            } else {
              Some(rest)
            };
            if let Some(level) = codegen.and_then(codegen_opt_level) {
              level_zero = level == "0";
            }
            break;
          }
          // Short options in rustc's getopts table that consume a required argument: either the
          // remainder of this cluster or the next argument in the stream.
          'A' | 'D' | 'F' | 'L' | 'W' | 'Z' | 'j' | 'l' | 'o' => {
            let rest = &shorts[idx + ch.len_utf8()..];
            if rest.is_empty() {
              let _ = flags.next();
            }
            break;
          }
          _ => {}
        }
      }
    }
  }

  FlagScan {
    unoptimized: level_zero,
    response_files,
  }
}

/// Expands top-level `@response-file` arguments in place, mirroring `rustc_driver_impl::args`:
/// one argument per line by default, or POSIX shell words for `@shell:<path>` once
/// `-Z shell-argfiles` / `-Zshell-argfiles` has appeared earlier in the argument stream.
fn expand_response_files<I, S>(raw_flags: I) -> (Vec<String>, Vec<String>)
where
  I: IntoIterator<Item = S>,
  S: AsRef<str>,
{
  let mut expanded = Vec::new();
  let mut response_files = Vec::new();
  let mut shell_argfiles = false;
  let mut pending_z = false;

  for raw in raw_flags {
    let flag = raw.as_ref();
    if let Some(spec) = flag.strip_prefix('@') {
      let (is_shell, path) = if shell_argfiles && let Some(path) = spec.strip_prefix("shell:") {
        (true, path)
      } else {
        (false, spec)
      };
      if !path.is_empty()
        && !path.contains(['\n', '\r'])
        && !response_files.iter().any(|seen| seen == path)
      {
        response_files.push(String::from(path));
      }
      match std::fs::read_to_string(path) {
        Ok(contents) if is_shell => {
          if let Some(words) = shlex_split(&contents) {
            for word in words {
              push_expanded_arg(word, &mut expanded, &mut shell_argfiles, &mut pending_z);
            }
          } else {
            pending_z = false;
          }
        }
        Ok(contents) => {
          for line in contents.lines() {
            push_expanded_arg(
              String::from(line),
              &mut expanded,
              &mut shell_argfiles,
              &mut pending_z,
            );
          }
        }
        Err(_) => {
          pending_z = false;
        }
      }
    } else {
      push_expanded_arg(
        String::from(flag),
        &mut expanded,
        &mut shell_argfiles,
        &mut pending_z,
      );
    }
  }

  (expanded, response_files)
}

fn push_expanded_arg(
  item: String,
  expanded: &mut Vec<String>,
  shell_argfiles: &mut bool,
  pending_z: &mut bool,
) {
  if item == "-Zshell-argfiles" || (*pending_z && item == "shell-argfiles") {
    *shell_argfiles = true;
  }
  *pending_z = item == "-Z";
  expanded.push(item);
}

/// Extracts `<level>` from `opt-level=<level>` or its underscore alias `opt_level=<level>`.
fn codegen_opt_level(option: &str) -> Option<&str> {
  option
    .strip_prefix("opt-level=")
    .or_else(|| option.strip_prefix("opt_level="))
}

/// Long options in rustc's `getopts` table (besides `--codegen`) that consume the next argument
/// when written without `=`.
fn long_option_takes_value(name: &str) -> bool {
  matches!(
    name,
    "allow"
      | "cap-lints"
      | "cfg"
      | "check-cfg"
      | "color"
      | "crate-name"
      | "crate-type"
      | "deny"
      | "diagnostic-width"
      | "edition"
      | "emit"
      | "error-format"
      | "explain"
      | "extern"
      | "forbid"
      | "force-warn"
      | "json"
      | "out-dir"
      | "print"
      | "remap-path-prefix"
      | "remap-path-scope"
      | "sysroot"
      | "target"
      | "warn"
  )
}

/// POSIX shell word splitting matching the `shlex` rules rustc uses for `@shell:<path>`.
fn shlex_split(input: &str) -> Option<Vec<String>> {
  let mut words = Vec::new();
  let mut current = String::new();
  let mut in_word = false;
  let mut chars = input.chars();

  while let Some(ch) = chars.next() {
    match ch {
      ' ' | '\t' | '\r' | '\n' => {
        if in_word {
          words.push(std::mem::take(&mut current));
          in_word = false;
        }
      }
      '#' if !in_word => {
        let _ = chars.find(|&next| next == '\n');
      }
      '\'' => {
        in_word = true;
        loop {
          match chars.next() {
            Some('\'') => break,
            Some(c) => current.push(c),
            None => return None,
          }
        }
      }
      '"' => {
        in_word = true;
        loop {
          match chars.next() {
            Some('"') => break,
            Some('\\') => match chars.next() {
              Some('\n') => {}
              Some(escaped @ ('"' | '\\' | '$' | '`')) => current.push(escaped),
              Some(other) => {
                current.push('\\');
                current.push(other);
              }
              None => return None,
            },
            Some(c) => current.push(c),
            None => return None,
          }
        }
      }
      '\\' => match chars.next() {
        Some('\n') => {}
        Some(c) => {
          in_word = true;
          current.push(c);
        }
        None => return None,
      },
      c => {
        in_word = true;
        current.push(c);
      }
    }
  }

  if in_word {
    words.push(current);
  }
  Some(words)
}

#[cfg(test)]
mod tests {
  use std::fs;

  use super::{FlagScan, decode_rustflags, scan_unoptimized_flags};

  #[test]
  fn empty_flag_set_preserves_profile_level() {
    let empty: [&str; 0] = [];
    assert_eq!(
      scan_unoptimized_flags(true, empty),
      FlagScan {
        unoptimized: true,
        response_files: Vec::new(),
      }
    );
    assert_eq!(
      scan_unoptimized_flags(false, empty),
      FlagScan {
        unoptimized: false,
        response_files: Vec::new(),
      }
    );
  }

  #[test]
  fn decode_rustflags_prefers_encoded_and_falls_back_to_raw() {
    assert_eq!(decode_rustflags(None, None), Vec::<String>::new());
    assert_eq!(decode_rustflags(Some(""), Some("-O")), Vec::<String>::new());
    assert_eq!(
      decode_rustflags(Some("-C\u{1f}opt-level=2"), Some("-C opt-level=0")),
      vec!["-C", "opt-level=2"]
    );
    assert_eq!(
      decode_rustflags(None, Some("  -gO   -C opt_level=0\t")),
      vec!["-gO", "-C", "opt_level=0"]
    );
  }

  #[test]
  fn recognises_every_opt_level_and_short_o_spelling() {
    // `-C opt-level=N` and `-Copt-level=N`
    assert!(!scan_unoptimized_flags(true, ["-C", "opt-level=1"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["-C", "opt-level=2"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["-C", "opt-level=3"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["-C", "opt-level=s"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["-C", "opt-level=z"]).unoptimized);
    assert!(scan_unoptimized_flags(false, ["-C", "opt-level=0"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["-Copt-level=2"]).unoptimized);
    assert!(scan_unoptimized_flags(false, ["-Copt-level=0"]).unoptimized);

    // `-C opt_level=N` and `-Copt_level=N` (underscore alias)
    assert!(!scan_unoptimized_flags(true, ["-C", "opt_level=1"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["-C", "opt_level=2"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["-C", "opt_level=3"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["-C", "opt_level=s"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["-C", "opt_level=z"]).unoptimized);
    assert!(scan_unoptimized_flags(false, ["-C", "opt_level=0"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["-Copt_level=3"]).unoptimized);
    assert!(scan_unoptimized_flags(false, ["-Copt_level=0"]).unoptimized);

    // `--codegen` long spellings, hyphen and underscore
    assert!(!scan_unoptimized_flags(true, ["--codegen", "opt-level=2"]).unoptimized);
    assert!(scan_unoptimized_flags(false, ["--codegen", "opt-level=0"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["--codegen=opt-level=s"]).unoptimized);
    assert!(scan_unoptimized_flags(false, ["--codegen=opt-level=0"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["--codegen", "opt_level=z"]).unoptimized);
    assert!(scan_unoptimized_flags(false, ["--codegen", "opt_level=0"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["--codegen=opt_level=1"]).unoptimized);
    assert!(scan_unoptimized_flags(false, ["--codegen=opt_level=0"]).unoptimized);

    // `-O` standalone and in combined short-flag clusters, plus `-C` inside a cluster
    assert!(!scan_unoptimized_flags(true, ["-O"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["-gO"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["-Og"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["-gvO"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["-gC", "opt_level=2"]).unoptimized);
    assert!(scan_unoptimized_flags(false, ["-gCopt_level=0"]).unoptimized);

    // Short and long options taking values must not misread `O` or `-O` as `-O`.
    assert!(scan_unoptimized_flags(true, ["-oO", "-DO", "-LO", "-ZO", "-lO"]).unoptimized);
    assert!(scan_unoptimized_flags(true, ["-o", "-O", "--out-dir", "-O"]).unoptimized);
    assert!(scan_unoptimized_flags(true, ["--", "-O"]).unoptimized);
  }

  #[test]
  fn last_flag_wins_in_argument_order() {
    assert!(scan_unoptimized_flags(true, ["-O", "-C", "opt-level=0"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["-C", "opt-level=0", "-gO"]).unoptimized);
    assert!(scan_unoptimized_flags(false, ["-gO", "-Copt_level=0"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["-Copt-level=0", "-C", "opt_level=2"]).unoptimized);
    assert!(
      scan_unoptimized_flags(false, ["-C", "opt_level=2", "--codegen=opt-level=0"]).unoptimized
    );
    assert!(scan_unoptimized_flags(true, ["-OCopt-level=0"]).unoptimized);
    assert!(scan_unoptimized_flags(true, ["-OCopt_level=0"]).unoptimized);
  }

  #[test]
  fn missing_response_file_does_not_panic_and_is_recorded() {
    let dir = tempfile::tempdir().expect("tempdir");
    let missing = dir.path().join("missing.rsp");
    let missing_str = missing.to_str().expect("utf-8 temp path");
    let arg = format!("@{missing_str}");

    let scan = scan_unoptimized_flags(true, [arg.as_str()]);
    assert_eq!(
      scan,
      FlagScan {
        unoptimized: true,
        response_files: vec![String::from(missing_str)],
      }
    );

    let after_o = scan_unoptimized_flags(true, ["-gO", arg.as_str()]);
    assert_eq!(
      after_o,
      FlagScan {
        unoptimized: false,
        response_files: vec![String::from(missing_str)],
      }
    );
  }

  #[test]
  fn response_files_scan_in_place_and_emit_rerun_paths() {
    let dir = tempfile::tempdir().expect("tempdir");
    let first = dir.path().join("first.rsp");
    let second = dir.path().join("second.rsp");
    let shell = dir.path().join("shell.rsp");

    fs::write(&first, "-gO\n-C\nopt_level=2\n").expect("write first.rsp");
    fs::write(&second, "-Copt_level=0\n").expect("write second.rsp");
    fs::write(&shell, "# comment\n-C \"opt-level=3\" '-gO'\n").expect("write shell.rsp");

    let first_str = first.to_str().expect("utf-8 path");
    let second_str = second.to_str().expect("utf-8 path");
    let shell_str = shell.to_str().expect("utf-8 path");
    let at_first = format!("@{first_str}");
    let at_second = format!("@{second_str}");
    let at_shell = format!("@shell:{shell_str}");

    // `first.rsp` turns optimisation on; `second.rsp` overrides it back to 0.
    let scan = scan_unoptimized_flags(true, [at_first.as_str(), at_second.as_str()]);
    assert_eq!(
      scan,
      FlagScan {
        unoptimized: true,
        response_files: vec![String::from(first_str), String::from(second_str)],
      }
    );

    // Trailing `-gO` after `second.rsp` overrides back to optimised.
    let overridden = scan_unoptimized_flags(true, [at_second.as_str(), "-gO"]);
    assert_eq!(
      overridden,
      FlagScan {
        unoptimized: false,
        response_files: vec![String::from(second_str)],
      }
    );

    // `-C` split across a response-file boundary (`-C` then `@opt.rsp`) and a path with spaces
    // both work in place, and `@shell:<path>` under `-Z shell-argfiles` watches `<path>` and
    // splits shell words.
    let subdir = dir.path().join("dir with spaces");
    fs::create_dir(&subdir).expect("create subdir");
    let split_value = subdir.join("value.rsp");
    fs::write(&split_value, "opt_level=0\n").expect("write value.rsp");
    let split_str = split_value.to_str().expect("utf-8 path");
    let at_split = format!("@{split_str}");

    let shell_then_zero = scan_unoptimized_flags(
      true,
      [
        "-Z",
        "shell-argfiles",
        at_shell.as_str(),
        "-C",
        at_split.as_str(),
      ],
    );
    assert_eq!(
      shell_then_zero,
      FlagScan {
        unoptimized: true,
        response_files: vec![String::from(shell_str), String::from(split_str)],
      }
    );
  }
}
