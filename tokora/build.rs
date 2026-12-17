use std::{
  env::{self, var},
  ffi::{OsStr, OsString},
  path::{Path, PathBuf},
};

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

/// Exact override for `tokora`'s optimisation-level detection when the best-effort automatic
/// reading is not enough — for example, when flags reach `rustc` through a route Cargo withholds
/// from build scripts (such as nightly Cargo's `profile-rustflags`) or through an untrackable or
/// symlinked `@response-file`.
///
/// Accepted non-empty values match `rustc`'s `-C opt-level`: `"0"`, `"1"`, `"2"`, `"3"`, `"s"`,
/// and `"z"`. An unset or whitespace-only value leaves detection to the best-effort reading of
/// `OPT_LEVEL` and `CARGO_ENCODED_RUSTFLAGS` / `RUSTFLAGS`; any other value fails the build with
/// `cargo::error=`.
const EFFECTIVE_OPT_LEVEL_ENV: &str = "TOKORA_OPT_LEVEL";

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
/// `cfg(tokora_unoptimized)` is a best-effort reading of the optimisation level, and
/// [`EFFECTIVE_OPT_LEVEL_ENV`] (`TOKORA_OPT_LEVEL`) is the exact override. When
/// `TOKORA_OPT_LEVEL` is set to a non-empty value (`0`, `1`, `2`, `3`, `s`, or `z`), it overrides
/// automatic detection (for compiler flags Cargo withholds from build scripts, such as nightly
/// Cargo's `profile-rustflags`, or when a `@response-file` cannot be tracked cleanly); an invalid
/// explicit `TOKORA_OPT_LEVEL` is the only condition that fails the build with `cargo::error=`.
///
/// Otherwise `OPT_LEVEL` supplies the level of the profile that compiles this package, a
/// per-package override included, and flags in `CARGO_ENCODED_RUSTFLAGS` (or `RUSTFLAGS` when
/// `CARGO_ENCODED_RUSTFLAGS` is unset) reach rustc after the profile's level across
/// `-C`/`--C`/`--codegen` `opt-level=N` and `opt_level=N`, `-O`/`--O` (and combined short-flag
/// clusters such as `-gO`), and `@response-file` arguments expanded in place relative to rustc's
/// working directory, resolved with rustc's own `parse_opt_level` precedence. Any problem while
/// reading ambient environment variables or tracking/scanning `@response-file` arguments emits
/// `cargo:warning=` and continues on a best-effort basis rather than failing the build: a
/// symlinked or untrackable response-file path is still read and scanned (with
/// `cargo:rerun-if-changed=` emitted whenever the path allows it), and an unreadable or malformed
/// response file is skipped so `rustc` reports its own error. Prefer absolute `@/path/to/file`
/// response-file paths (or `TOKORA_OPT_LEVEL`), because Cargo does not expose `--manifest-path`
/// or `SourceId` to build scripts when resolving relative `@file` arguments across nested or
/// cross-workspace invocations.
///
/// Because the Pratt drivers are generic and monomorphized in the crate that instantiates them,
/// this cfg reflects `tokora`'s own optimisation level rather than a downstream caller's; build
/// `tokora` and the crate instantiating its parsers at the same optimisation level.
fn unoptimized() {
  let plan = resolve_unoptimized_in(
    env::var_os(EFFECTIVE_OPT_LEVEL_ENV).as_deref(),
    env::var_os("OPT_LEVEL"),
    env::var_os("CARGO_ENCODED_RUSTFLAGS"),
    env::var_os("RUSTFLAGS"),
    rustc_working_dir,
  );
  emit_unoptimized_directives(&plan, |line| println!("{line}"));
}

#[derive(Debug, PartialEq, Eq)]
struct UnoptimizedPlan {
  unoptimized: bool,
  response_files: Vec<String>,
  warnings: Vec<String>,
  error: Option<String>,
}

fn resolve_unoptimized_in<F>(
  override_env: Option<&OsStr>,
  opt_level_env: Option<OsString>,
  encoded_rustflags_env: Option<OsString>,
  rustflags_env: Option<OsString>,
  base_dir: F,
) -> UnoptimizedPlan
where
  F: FnMut() -> PathBuf,
{
  match parse_opt_level_override(override_env) {
    Ok(Some(unoptimized)) => {
      return UnoptimizedPlan {
        unoptimized,
        response_files: Vec::new(),
        warnings: Vec::new(),
        error: None,
      };
    }
    Ok(None) => {}
    Err(err) => {
      return UnoptimizedPlan {
        unoptimized: false,
        response_files: Vec::new(),
        warnings: Vec::new(),
        error: Some(err),
      };
    }
  }

  let mut warnings = Vec::new();
  let profile_level_zero = match decode_utf8_env("OPT_LEVEL", opt_level_env) {
    Ok(level) => level.is_some_and(|level| level == "0"),
    Err(warning) => {
      push_scan_warning(&mut warnings, warning);
      false
    }
  };
  let encoded_is_set = encoded_rustflags_env.is_some();
  let encoded = match decode_utf8_env("CARGO_ENCODED_RUSTFLAGS", encoded_rustflags_env) {
    Ok(val) => val,
    Err(warning) => {
      push_scan_warning(&mut warnings, warning);
      None
    }
  };
  let raw = if encoded_is_set {
    None
  } else {
    match decode_utf8_env("RUSTFLAGS", rustflags_env) {
      Ok(val) => val,
      Err(warning) => {
        push_scan_warning(&mut warnings, warning);
        None
      }
    }
  };
  let flags = decode_rustflags(encoded.as_deref(), raw.as_deref());
  let scan = scan_unoptimized_flags_in(profile_level_zero, base_dir, &flags);
  for warning in scan.warnings {
    push_scan_warning(&mut warnings, warning);
  }

  UnoptimizedPlan {
    unoptimized: scan.unoptimized,
    response_files: scan.response_files,
    warnings,
    error: None,
  }
}

fn emit_unoptimized_directives(plan: &UnoptimizedPlan, mut emit: impl FnMut(&str)) {
  emit("cargo:rustc-check-cfg=cfg(tokora_unoptimized)");
  emit(&format!(
    "cargo:rerun-if-env-changed={EFFECTIVE_OPT_LEVEL_ENV}"
  ));
  for path in &plan.response_files {
    emit(&format!("cargo:rerun-if-changed={path}"));
  }
  for warning in &plan.warnings {
    emit(&format!("cargo:warning={warning}"));
  }
  if let Some(err) = &plan.error {
    emit(&format!("cargo::error={err}"));
    return;
  }
  if plan.unoptimized {
    emit("cargo:rustc-cfg=tokora_unoptimized");
  }
}

fn decode_utf8_env(name: &str, raw: Option<OsString>) -> Result<Option<String>, String> {
  let Some(raw) = raw else {
    return Ok(None);
  };
  match raw.into_string() {
    Ok(text) => Ok(Some(text)),
    Err(raw) => Err(format!(
      "{name}={raw:?} is not valid UTF-8; set {EFFECTIVE_OPT_LEVEL_ENV} to override"
    )),
  }
}

fn parse_opt_level_override(raw: Option<&OsStr>) -> Result<Option<bool>, String> {
  let Some(raw) = raw else {
    return Ok(None);
  };
  let Some(text) = raw.to_str() else {
    return Err(format!(
      "{EFFECTIVE_OPT_LEVEL_ENV}={raw:?}: expected one of 0, 1, 2, 3, s, or z"
    ));
  };
  match text.trim() {
    "" => Ok(None),
    "0" => Ok(Some(true)),
    "1" | "2" | "3" | "s" | "z" => Ok(Some(false)),
    _ => Err(format!(
      "{EFFECTIVE_OPT_LEVEL_ENV}={text:?}: expected one of 0, 1, 2, 3, s, or z"
    )),
  }
}

/// Decodes rustc flags from `CARGO_ENCODED_RUSTFLAGS` (`\x1f`-separated) when set, falling back
/// to Cargo's space-separated `RUSTFLAGS` rule when `CARGO_ENCODED_RUSTFLAGS` is absent.
fn decode_rustflags(encoded: Option<&str>, raw: Option<&str>) -> Vec<String> {
  match encoded {
    Some("") => Vec::new(),
    Some(encoded) => encoded.split('\u{1f}').map(String::from).collect(),
    None => raw
      .map(|raw| {
        raw
          .split(' ')
          .map(str::trim)
          .filter(|part| !part.is_empty())
          .map(String::from)
          .collect()
      })
      .unwrap_or_default(),
  }
}

#[derive(Debug, PartialEq, Eq)]
struct FlagScan {
  unoptimized: bool,
  response_files: Vec<String>,
  warnings: Vec<String>,
}

/// Scans rustc flags using `base_dir` (evaluated lazily) to resolve relative `@response-file`
/// arguments, matching `getopts` option parsing and `rustc_session`'s `parse_opt_level` precedence.
fn scan_unoptimized_flags_in<I, S, F>(
  profile_level_zero: bool,
  base_dir: F,
  raw_flags: I,
) -> FlagScan
where
  I: IntoIterator<Item = S>,
  S: AsRef<str>,
  F: FnMut() -> PathBuf,
{
  let (expanded, response_files, warnings) = expand_response_files(raw_flags, base_dir);
  let mut opt_pos = 0usize;
  let mut last_o_pos = None;
  let mut last_hyphen_opt_level_pos = None;
  let mut cg_opt_level = None;
  let mut flags = expanded.iter().map(String::as_str);

  while let Some(flag) = flags.next() {
    if flag == "--" {
      break;
    }

    if let Some(long) = flag.strip_prefix("--") {
      // `getopts` splits `--name=value` at the first `=` and treats one-character names after `--`
      // as short options (`--O`, `--C=opt-level=0`, `--L -O`).
      let (name, inline_val) = match long.split_once('=') {
        Some((name, val)) => (name, Some(val)),
        None => (long, None),
      };
      match name {
        "O" => {
          if inline_val.is_none() {
            opt_pos += 1;
            last_o_pos = Some(opt_pos);
          }
        }
        "C" | "codegen" => {
          if let Some(codegen) = inline_val.or_else(|| flags.next()) {
            record_codegen_option(
              codegen,
              &mut opt_pos,
              &mut cg_opt_level,
              &mut last_hyphen_opt_level_pos,
            );
          }
        }
        _ => {
          if inline_val.is_none() && double_dash_option_takes_value(name) {
            let _ = flags.next();
          }
        }
      }
      continue;
    }

    if let Some(shorts) = flag.strip_prefix('-') {
      for (idx, ch) in shorts.char_indices() {
        match ch {
          'O' => {
            opt_pos += 1;
            last_o_pos = Some(opt_pos);
          }
          'C' => {
            let rest = &shorts[idx + ch.len_utf8()..];
            let codegen = if rest.is_empty() {
              flags.next()
            } else {
              Some(rest)
            };
            if let Some(codegen) = codegen {
              record_codegen_option(
                codegen,
                &mut opt_pos,
                &mut cg_opt_level,
                &mut last_hyphen_opt_level_pos,
              );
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

  // `rustc_session::config::parse_opt_level`: both `opt-level=` and `opt_level=` update
  // `cg.opt_level` (last `-C` wins), while `-O` overrides `cg.opt_level` unless a hyphenated
  // `opt-level=` appeared at a later `getopts` position than the last `-O`.
  let unoptimized = match (last_o_pos, cg_opt_level) {
    (None, None) => profile_level_zero,
    (None, Some(level)) => level == "0",
    (Some(_), None) => false,
    (Some(o_pos), Some(level)) => {
      last_hyphen_opt_level_pos.is_some_and(|c_pos| c_pos > o_pos) && level == "0"
    }
  };

  FlagScan {
    unoptimized,
    response_files,
    warnings,
  }
}

fn record_codegen_option<'a>(
  option: &'a str,
  opt_pos: &mut usize,
  cg_opt_level: &mut Option<&'a str>,
  last_hyphen_opt_level_pos: &mut Option<usize>,
) {
  *opt_pos += 1;
  if let Some(level) = option.strip_prefix("opt-level=") {
    *cg_opt_level = Some(level);
    *last_hyphen_opt_level_pos = Some(*opt_pos);
  } else if let Some(level) = option.strip_prefix("opt_level=") {
    *cg_opt_level = Some(level);
  }
}

/// Expands top-level `@response-file` arguments in place, mirroring `rustc_driver_impl::args`:
/// one argument per line by default, or POSIX shell words for `@shell:<path>` once
/// `-Z shell-argfiles` / `-Zshell-argfiles` has appeared earlier in the argument stream.
///
/// Relative paths are resolved against `base_dir` (the working directory Cargo uses for `rustc`).
/// Scanning is best-effort: a path that cannot round-trip verbatim through a single-line
/// `cargo:rerun-if-changed=` directive, or that traverses a symlink, records a warning while still
/// being read and scanned (with `cargo:rerun-if-changed=` emitted whenever the path allows it).
/// An unreadable or malformed file records a warning and is skipped so `rustc` can report its own
/// error.
fn expand_response_files<I, S, F>(
  raw_flags: I,
  mut base_dir: F,
) -> (Vec<String>, Vec<String>, Vec<String>)
where
  I: IntoIterator<Item = S>,
  S: AsRef<str>,
  F: FnMut() -> PathBuf,
{
  let mut expanded = Vec::new();
  let mut response_files = Vec::new();
  let mut warnings = Vec::new();
  let mut cached_base_dir = None;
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
      if path.is_empty() {
        pending_z = false;
        continue;
      }
      let is_explicit_abs = Path::new(path).is_absolute();
      let resolved = if is_explicit_abs {
        PathBuf::from(path)
      } else {
        cached_base_dir.get_or_insert_with(&mut base_dir).join(path)
      };
      match trackable_rerun_path(&resolved) {
        Ok(resolved_str) => {
          if let Err(warning) = check_symlink_components(&resolved, is_explicit_abs) {
            push_scan_warning(&mut warnings, warning);
          }
          if !response_files.iter().any(|seen| seen == &resolved_str) {
            response_files.push(resolved_str);
          }
        }
        Err(warning) => {
          push_scan_warning(&mut warnings, warning);
        }
      }
      match std::fs::read_to_string(&resolved) {
        Ok(contents) if is_shell => {
          if let Some(words) = shlex_split(&contents) {
            for word in words {
              push_expanded_arg(word, &mut expanded, &mut shell_argfiles, &mut pending_z);
            }
          } else {
            push_scan_warning(
              &mut warnings,
              format!(
                "failed to parse shell response file {resolved:?}: unclosed quote or trailing \
                 escape; fix the file or set {EFFECTIVE_OPT_LEVEL_ENV}"
              ),
            );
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
        Err(err) => {
          if is_explicit_abs || err.kind() != std::io::ErrorKind::NotFound {
            push_scan_warning(
              &mut warnings,
              format!(
                "failed to read response file {resolved:?}: {err}; fix the file or set \
                 {EFFECTIVE_OPT_LEVEL_ENV}"
              ),
            );
          }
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

  (expanded, response_files, warnings)
}

/// Validates that `resolved` is an absolute UTF-8 path that round-trips verbatim through Cargo's
/// `cargo:rerun-if-changed=` line parser (`cargo::core::compiler::custom_build`).
fn trackable_rerun_path(resolved: &Path) -> Result<String, String> {
  if !resolved.is_absolute() {
    return Err(format!(
      "response file {resolved:?} did not resolve to an absolute path for \
       cargo:rerun-if-changed; pass an absolute @/path/to/file or set {EFFECTIVE_OPT_LEVEL_ENV}"
    ));
  }
  let Some(resolved_str) = resolved.to_str() else {
    return Err(format!(
      "response file {resolved:?} is not valid UTF-8 and cannot be tracked via \
       cargo:rerun-if-changed; rename the file or set {EFFECTIVE_OPT_LEVEL_ENV}"
    ));
  };
  if resolved_str.contains(['\n', '\r', '\0'])
    || resolved_str.starts_with(char::is_whitespace)
    || resolved_str.ends_with(char::is_whitespace)
  {
    return Err(format!(
      "response file {resolved:?} cannot be tracked via cargo:rerun-if-changed because its path \
       contains control characters or leading/trailing whitespace; rename the file or set \
       {EFFECTIVE_OPT_LEVEL_ENV}"
    ));
  }
  Ok(String::from(resolved_str))
}

fn push_scan_warning(warnings: &mut Vec<String>, message: String) {
  let single_line = message.replace(['\r', '\n'], " ");
  if !warnings.iter().any(|seen| seen == &single_line) {
    warnings.push(single_line);
  }
}

/// Checks whether a response-file path traverses replaceable symlinks, because Cargo's
/// `rerun-if-changed` checks `fs::metadata` (target mtime) rather than `fs::symlink_metadata`
/// (link mtime) and can miss a symlink retargeted to an older existing file
/// (`cargo_util::paths::mtime`).
fn check_symlink_components(resolved: &Path, is_explicit_abs: bool) -> Result<(), String> {
  for ancestor in resolved.ancestors() {
    if is_immutable_system_root_symlink(ancestor) {
      continue;
    }
    match std::fs::symlink_metadata(ancestor) {
      Ok(meta) if meta.file_type().is_symlink() => {
        return Err(format!(
          "response file {resolved:?} traverses symlink {ancestor:?}, which Cargo's mtime \
           tracking does not watch for retargeting; pass a physical path or set \
           {EFFECTIVE_OPT_LEVEL_ENV}"
        ));
      }
      Ok(_) => {}
      Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
      Err(err) if is_explicit_abs => {
        return Err(format!(
          "failed to inspect response file path {ancestor:?} for {resolved:?}: {err}; pass a \
           readable physical path or set {EFFECTIVE_OPT_LEVEL_ENV}"
        ));
      }
      Err(_) => {}
    }
  }
  Ok(())
}

fn is_immutable_system_root_symlink(path: &Path) -> bool {
  #[cfg(target_os = "macos")]
  {
    let expected = if path == Path::new("/var") {
      Some(Path::new("private/var"))
    } else if path == Path::new("/tmp") {
      Some(Path::new("private/tmp"))
    } else if path == Path::new("/etc") {
      Some(Path::new("private/etc"))
    } else {
      None
    };
    if let Some(target) = expected {
      return std::fs::read_link(path).is_ok_and(|actual| actual == target);
    }
  }
  let _ = path;
  false
}

fn push_expanded_arg(
  item: String,
  expanded: &mut Vec<String>,
  shell_argfiles: &mut bool,
  pending_z: &mut bool,
) {
  if *pending_z {
    if item == "shell-argfiles" {
      *shell_argfiles = true;
    }
    *pending_z = false;
  } else if item == "-Z" {
    *pending_z = true;
  } else if item == "-Zshell-argfiles" {
    *shell_argfiles = true;
  }
  expanded.push(item);
}

/// Returns the working directory Cargo uses when invoking `rustc` for this crate: the active
/// workspace root when this crate is a local path package inside that workspace, and
/// `CARGO_MANIFEST_DIR` otherwise (`cargo::util::workspace::path_args`).
fn rustc_working_dir() -> PathBuf {
  let manifest_dir = match env::var_os("CARGO_MANIFEST_DIR").map(PathBuf::from) {
    Some(dir) if dir.is_relative() => env::current_dir().map(|cwd| cwd.join(&dir)).unwrap_or(dir),
    Some(dir) => dir,
    None => env::current_dir().unwrap_or_default(),
  };
  let pwd = env::var_os("PWD")
    .map(PathBuf::from)
    .filter(|path| path.is_absolute());
  resolve_rustc_working_dir(&manifest_dir, pwd.as_deref())
}

fn resolve_rustc_working_dir(manifest_dir: &Path, pwd: Option<&Path>) -> PathBuf {
  let canon_manifest =
    std::fs::canonicalize(manifest_dir).unwrap_or_else(|_| manifest_dir.to_path_buf());
  if canon_manifest.join(".cargo-ok").exists()
    || canon_manifest.join(".cargo-checksum.json").exists()
  {
    return manifest_dir.to_path_buf();
  }

  if let Some(ws_root) = locate_workspace_root(manifest_dir) {
    let canon_ws = std::fs::canonicalize(&ws_root).unwrap_or_else(|_| ws_root.clone());
    if !canon_ws.join(".cargo-ok").exists() && canon_manifest.starts_with(&canon_ws) {
      if let Some(pwd) = pwd
        && let Some(pwd_ws) = locate_workspace_root(pwd)
      {
        let canon_pwd_ws = std::fs::canonicalize(&pwd_ws).unwrap_or_else(|_| pwd_ws.clone());
        return if canon_manifest.starts_with(&canon_pwd_ws) {
          pwd_ws
        } else {
          manifest_dir.to_path_buf()
        };
      }
      return ws_root;
    }
  }

  manifest_dir.to_path_buf()
}

fn locate_workspace_root(dir: &Path) -> Option<PathBuf> {
  let cargo = env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo"));
  let out = std::process::Command::new(cargo)
    .current_dir(dir)
    .args(["locate-project", "--workspace", "--message-format=plain"])
    .output()
    .ok()?;
  if !out.status.success() {
    return None;
  }
  let text = std::str::from_utf8(&out.stdout)
    .ok()?
    .trim_end_matches(['\r', '\n']);
  if text.is_empty() {
    return None;
  }
  Path::new(text).parent().map(Path::to_path_buf)
}

/// Options in rustc's `getopts` table (long names and one-character short names besides
/// `C`/`codegen`) that consume the next argument when written as `--<name>` without `=`.
fn double_dash_option_takes_value(name: &str) -> bool {
  matches!(
    name,
    "A"
      | "D"
      | "F"
      | "L"
      | "W"
      | "Z"
      | "j"
      | "l"
      | "o"
      | "allow"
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
      | "env-set"
      | "error-format"
      | "explain"
      | "extern"
      | "forbid"
      | "force-warn"
      | "jobs"
      | "jobs-backend"
      | "jobs-frontend"
      | "jobs-linker"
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

/// POSIX shell word splitting matching the `shlex` crate rules rustc uses for `@shell:<path>`.
fn shlex_split(input: &str) -> Option<Vec<String>> {
  let mut words = Vec::new();
  let mut chars = input.chars();

  while let Some(mut ch) = chars.next() {
    // `shlex` treats only `' '`, `'\t'`, and `'\n'` as whitespace (`'\r'` is an ordinary word byte).
    loop {
      match ch {
        ' ' | '\t' | '\n' => {}
        '#' => {
          let _ = chars.find(|&next| next == '\n');
        }
        _ => break,
      }
      match chars.next() {
        Some(next) => ch = next,
        None => return Some(words),
      }
    }

    let mut word = String::new();
    loop {
      match ch {
        '"' => loop {
          match chars.next()? {
            '"' => break,
            '\\' => match chars.next()? {
              '\n' => {}
              escaped @ ('$' | '`' | '"' | '\\') => word.push(escaped),
              other => {
                word.push('\\');
                word.push(other);
              }
            },
            c => word.push(c),
          }
        },
        '\'' => loop {
          match chars.next()? {
            '\'' => break,
            c => word.push(c),
          }
        },
        '\\' => {
          let escaped = chars.next()?;
          if escaped != '\n' {
            word.push(escaped);
          }
        }
        ' ' | '\t' | '\n' => break,
        c => word.push(c),
      }
      let Some(next) = chars.next() else {
        break;
      };
      ch = next;
    }
    words.push(word);
  }

  Some(words)
}

#[cfg(test)]
mod tests {
  use std::{
    ffi::{OsStr, OsString},
    fs,
    path::PathBuf,
  };

  use super::{
    FlagScan, UnoptimizedPlan, decode_rustflags, decode_utf8_env, emit_unoptimized_directives,
    parse_opt_level_override, resolve_rustc_working_dir, resolve_unoptimized_in, rustc_working_dir,
    scan_unoptimized_flags_in,
  };

  fn scan_unoptimized_flags<I, S>(profile_level_zero: bool, raw_flags: I) -> FlagScan
  where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
  {
    scan_unoptimized_flags_in(profile_level_zero, rustc_working_dir, raw_flags)
  }

  fn collect_directives(plan: &UnoptimizedPlan) -> Vec<String> {
    let mut lines = Vec::new();
    emit_unoptimized_directives(plan, |line| lines.push(String::from(line)));
    lines
  }

  #[test]
  fn opt_level_override_accepts_rustc_levels_and_rejects_typos() {
    assert_eq!(parse_opt_level_override(None), Ok(None));
    assert_eq!(parse_opt_level_override(Some(OsStr::new(""))), Ok(None));
    assert_eq!(
      parse_opt_level_override(Some(OsStr::new("  \t\n "))),
      Ok(None)
    );

    assert_eq!(
      parse_opt_level_override(Some(OsStr::new("0"))),
      Ok(Some(true))
    );
    assert_eq!(
      parse_opt_level_override(Some(OsStr::new(" 0 "))),
      Ok(Some(true))
    );
    for level in ["1", "2", "3", "s", "z", " s "] {
      assert_eq!(
        parse_opt_level_override(Some(OsStr::new(level))),
        Ok(Some(false)),
        "level {level:?} should disable tokora_unoptimized"
      );
    }

    for invalid in ["true", "false", "4", "O", "-O", "0\ncargo:rustc-cfg=x"] {
      let err =
        parse_opt_level_override(Some(OsStr::new(invalid))).expect_err("invalid override value");
      assert!(err.contains("TOKORA_OPT_LEVEL="));
      assert!(!err.contains(['\n', '\r']));
    }

    #[cfg(unix)]
    {
      use std::os::unix::ffi::OsStrExt;
      let err = parse_opt_level_override(Some(OsStr::from_bytes(b"\xff\n")))
        .expect_err("non-utf8 override value");
      assert!(err.contains("TOKORA_OPT_LEVEL="));
      assert!(!err.contains(['\n', '\r']));
    }
  }

  #[test]
  fn empty_flag_set_preserves_profile_level() {
    let empty: [&str; 0] = [];
    assert_eq!(
      scan_unoptimized_flags(true, empty),
      FlagScan {
        unoptimized: true,
        response_files: Vec::new(),
        warnings: Vec::new(),
      }
    );
    assert_eq!(
      scan_unoptimized_flags(false, empty),
      FlagScan {
        unoptimized: false,
        response_files: Vec::new(),
        warnings: Vec::new(),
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
      decode_rustflags(None, Some("  -gO   -C opt_level=0\t -Cmetadata=a\tb ")),
      vec!["-gO", "-C", "opt_level=0", "-Cmetadata=a\tb"]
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

    // `--codegen` and `getopts` `--C` double-dash short-option spellings, hyphen and underscore
    assert!(!scan_unoptimized_flags(true, ["--codegen", "opt-level=2"]).unoptimized);
    assert!(scan_unoptimized_flags(false, ["--codegen", "opt-level=0"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["--codegen=opt-level=s"]).unoptimized);
    assert!(scan_unoptimized_flags(false, ["--codegen=opt-level=0"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["--codegen", "opt_level=z"]).unoptimized);
    assert!(scan_unoptimized_flags(false, ["--codegen", "opt_level=0"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["--codegen=opt_level=1"]).unoptimized);
    assert!(scan_unoptimized_flags(false, ["--codegen=opt_level=0"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["--C", "opt-level=2"]).unoptimized);
    assert!(scan_unoptimized_flags(false, ["--C=opt-level=0"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["--C", "opt_level=2"]).unoptimized);
    assert!(scan_unoptimized_flags(false, ["--C=opt_level=0"]).unoptimized);

    // `-O`, `--O`, and combined short-flag clusters, plus `-C` inside a cluster
    assert!(!scan_unoptimized_flags(true, ["-O"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["--O"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["-gO"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["-Og"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["-gvO"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["-gC", "opt_level=2"]).unoptimized);
    assert!(scan_unoptimized_flags(false, ["-gCopt_level=0"]).unoptimized);

    // Short and long options taking values (including `--L` double-dash short forms) must not
    // misread `O` or `-O` as `-O`.
    assert!(scan_unoptimized_flags(true, ["-oO", "-DO", "-LO", "-ZO", "-lO"]).unoptimized);
    assert!(
      scan_unoptimized_flags(
        true,
        [
          "-o",
          "-O",
          "--out-dir",
          "-O",
          "--L",
          "-O",
          "--jobs-frontend",
          "-O",
          "--env-set",
          "-Copt-level=3",
          "--env-set",
          "-O"
        ]
      )
      .unoptimized
    );
    assert!(!scan_unoptimized_flags(true, ["--env-set=-Copt-level=0", "--O"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["--L=-O", "--O"]).unoptimized);
    assert!(scan_unoptimized_flags(true, ["--", "-O"]).unoptimized);
  }

  #[test]
  fn override_order_matches_rustc_precedence() {
    // Hyphenated `opt-level` and `-O` / `--O`: last in argument order wins.
    assert!(scan_unoptimized_flags(true, ["-O", "-C", "opt-level=0"]).unoptimized);
    assert!(scan_unoptimized_flags(true, ["-O", "--C=opt-level=0"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["-C", "opt-level=0", "-gO"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["-C", "opt-level=0", "--O"]).unoptimized);
    assert!(scan_unoptimized_flags(true, ["-OCopt-level=0"]).unoptimized);

    // Without `-O`, hyphenated and underscore codegen options override each other in order.
    assert!(!scan_unoptimized_flags(true, ["-Copt-level=0", "-C", "opt_level=2"]).unoptimized);
    assert!(scan_unoptimized_flags(false, ["-C", "opt-level=2", "-Copt_level=0"]).unoptimized);
    assert!(
      scan_unoptimized_flags(false, ["-C", "opt_level=2", "--codegen=opt-level=0"]).unoptimized
    );

    // Against `-O`, rustc compares `-O`'s position only against hyphenated `opt-level=`.
    assert!(!scan_unoptimized_flags(true, ["-O", "-Copt_level=0"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["-gO", "-Copt_level=0"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["-OCopt_level=0"]).unoptimized);
    assert!(!scan_unoptimized_flags(true, ["-Copt-level=0", "-O", "-Copt_level=0"]).unoptimized);
    assert!(scan_unoptimized_flags(true, ["-O", "-Copt-level=2", "-Copt_level=0"]).unoptimized);
  }

  #[test]
  fn missing_or_malformed_response_file_warns_and_continues_scanning() {
    let dir = tempfile::tempdir().expect("tempdir");
    let missing = dir.path().join("missing.rsp");
    let missing_str = missing.to_str().expect("utf-8 temp path");
    let arg = format!("@{missing_str}");

    let scan = scan_unoptimized_flags(true, [arg.as_str()]);
    assert!(scan.unoptimized);
    assert_eq!(scan.response_files, vec![String::from(missing_str)]);
    assert_eq!(scan.warnings.len(), 1);
    assert!(!scan.warnings[0].contains(['\n', '\r']));

    let after_o = scan_unoptimized_flags(true, ["-gO", arg.as_str()]);
    assert!(!after_o.unoptimized);
    assert_eq!(after_o.response_files, vec![String::from(missing_str)]);
    assert_eq!(after_o.warnings.len(), 1);
    assert!(!after_o.warnings[0].contains(['\n', '\r']));

    let before_o = scan_unoptimized_flags(true, [arg.as_str(), "-gO"]);
    assert!(!before_o.unoptimized);
    assert_eq!(before_o.response_files, vec![String::from(missing_str)]);
    assert_eq!(before_o.warnings.len(), 1);
    assert!(!before_o.warnings[0].contains(['\n', '\r']));

    // Relative missing response files preserve the owner's ruling on ambiguous relative paths.
    let rel_missing =
      scan_unoptimized_flags_in(true, || dir.path().to_path_buf(), ["@missing.rsp"]);
    assert_eq!(
      rel_missing,
      FlagScan {
        unoptimized: true,
        response_files: vec![String::from(missing_str)],
        warnings: Vec::new(),
      }
    );

    // Unreadable / non-UTF-8 explicit response files and malformed `@shell:` files warn, are
    // skipped so rustc reports its own error, and let scanning continue on later flags.
    let non_utf8_contents = dir.path().join("binary.rsp");
    fs::write(&non_utf8_contents, b"\xff\n").expect("write binary.rsp");
    let binary_str = non_utf8_contents.to_str().expect("utf-8 path");
    let binary_arg = format!("@{binary_str}");
    let binary_scan = scan_unoptimized_flags(false, [binary_arg.as_str()]);
    assert!(!binary_scan.unoptimized);
    assert_eq!(binary_scan.response_files, vec![String::from(binary_str)]);
    assert_eq!(binary_scan.warnings.len(), 1);
    assert!(!binary_scan.warnings[0].contains(['\n', '\r']));

    let binary_continued = scan_unoptimized_flags(false, [binary_arg.as_str(), "-Copt-level=0"]);
    assert!(binary_continued.unoptimized);
    assert_eq!(
      binary_continued.response_files,
      vec![String::from(binary_str)]
    );
    assert_eq!(binary_continued.warnings.len(), 1);
    assert!(!binary_continued.warnings[0].contains(['\n', '\r']));

    let bad_shell = dir.path().join("unclosed.rsp");
    fs::write(&bad_shell, "-C \"opt-level=0\n").expect("write unclosed.rsp");
    let bad_shell_str = bad_shell.to_str().expect("utf-8 path");
    let bad_shell_arg = format!("@shell:{bad_shell_str}");
    let bad_shell_scan =
      scan_unoptimized_flags(false, ["-Zshell-argfiles", bad_shell_arg.as_str()]);
    assert!(!bad_shell_scan.unoptimized);
    assert_eq!(
      bad_shell_scan.response_files,
      vec![String::from(bad_shell_str)]
    );
    assert_eq!(bad_shell_scan.warnings.len(), 1);
    assert!(!bad_shell_scan.warnings[0].contains(['\n', '\r']));

    let bad_shell_continued = scan_unoptimized_flags(
      false,
      ["-Zshell-argfiles", bad_shell_arg.as_str(), "-Copt-level=0"],
    );
    assert!(bad_shell_continued.unoptimized);
    assert_eq!(
      bad_shell_continued.response_files,
      vec![String::from(bad_shell_str)]
    );
    assert_eq!(bad_shell_continued.warnings.len(), 1);
    assert!(!bad_shell_continued.warnings[0].contains(['\n', '\r']));

    // Bare `@` is ignored without watching the base directory.
    assert_eq!(
      scan_unoptimized_flags(true, ["@"]),
      FlagScan {
        unoptimized: true,
        response_files: Vec::new(),
        warnings: Vec::new(),
      }
    );
  }

  #[test]
  fn untrackable_and_symlinked_response_files_warn_and_continue_scanning() {
    let dir = tempfile::tempdir().expect("tempdir");

    for bad_name in [
      "bad\nname.rsp",
      "bad\rname.rsp",
      "trailing-space.rsp ",
      "trailing-tab.rsp\t",
      "trailing-nbsp.rsp\u{00a0}",
    ] {
      let path = dir.path().join(bad_name);
      let wrote = fs::write(&path, "-Copt-level=0\n").is_ok();
      let path_str = path.to_str().expect("utf-8 temp path");
      let arg = format!("@{path_str}");
      let scan = scan_unoptimized_flags(false, [arg.as_str()]);
      assert!(scan.response_files.is_empty());
      assert!(
        scan.warnings.iter().all(|w| !w.contains(['\n', '\r'])),
        "warnings for {bad_name:?} must be single-line"
      );
      if wrote {
        assert!(
          scan.unoptimized,
          "untrackable response file {bad_name:?} must still be read and scanned"
        );
        assert_eq!(scan.warnings.len(), 1);
        assert!(scan.warnings[0].contains("TOKORA_OPT_LEVEL"));
      } else {
        assert!(!scan.unoptimized);
        assert_eq!(scan.warnings.len(), 2);
      }
    }

    // Trailing NBSP is a valid filename on every platform, so this asserts untrackable-path
    // reading unconditionally even where control characters are rejected by the filesystem.
    let nbsp_path = dir.path().join("always-readable.rsp\u{00a0}");
    fs::write(&nbsp_path, "-Copt-level=0\n").expect("write nbsp path");
    let nbsp_arg = format!("@{}", nbsp_path.to_str().expect("utf-8 temp path"));
    let nbsp_scan = scan_unoptimized_flags(false, [nbsp_arg.as_str()]);
    assert!(nbsp_scan.unoptimized);
    assert!(nbsp_scan.response_files.is_empty());
    assert_eq!(nbsp_scan.warnings.len(), 1);
    assert!(!nbsp_scan.warnings[0].contains(['\n', '\r']));

    let rel_base =
      scan_unoptimized_flags_in(false, || PathBuf::from("relative_ws"), ["@flags.rsp"]);
    assert!(!rel_base.unoptimized);
    assert!(rel_base.response_files.is_empty());
    assert_eq!(rel_base.warnings.len(), 1);
    assert!(!rel_base.warnings[0].contains(['\n', '\r']));

    let rel_continued = scan_unoptimized_flags_in(
      false,
      || PathBuf::from("relative_ws"),
      ["@flags.rsp", "-Copt-level=0"],
    );
    assert!(rel_continued.unoptimized);
    assert!(rel_continued.response_files.is_empty());
    assert_eq!(rel_continued.warnings.len(), 1);
    assert!(!rel_continued.warnings[0].contains(['\n', '\r']));

    assert_eq!(
      decode_utf8_env("RUSTFLAGS", Some(OsString::from("-O"))),
      Ok(Some(String::from("-O")))
    );
    #[cfg(unix)]
    {
      use std::os::unix::ffi::{OsStrExt, OsStringExt};

      let non_utf8_dir = dir.path().join(OsStr::from_bytes(b"tokora-\xff"));
      if fs::create_dir(&non_utf8_dir).is_ok() {
        fs::write(non_utf8_dir.join("flags.rsp"), "-Copt-level=0\n")
          .expect("write non-utf8 dir flags.rsp");
        let non_utf8_read =
          scan_unoptimized_flags_in(false, || non_utf8_dir.clone(), ["@flags.rsp"]);
        assert!(non_utf8_read.unoptimized);
        assert!(non_utf8_read.response_files.is_empty());
        assert_eq!(non_utf8_read.warnings.len(), 1);
        assert!(!non_utf8_read.warnings[0].contains(['\n', '\r']));
      }

      let non_utf8_base = scan_unoptimized_flags_in(
        false,
        || PathBuf::from(OsStr::from_bytes(b"/tmp/tokora-\xff")),
        ["@flags.rsp"],
      );
      assert!(!non_utf8_base.unoptimized);
      assert!(non_utf8_base.response_files.is_empty());
      assert!(!non_utf8_base.warnings.is_empty());
      assert!(non_utf8_base.warnings[0].contains("not valid UTF-8"));
      assert!(
        non_utf8_base
          .warnings
          .iter()
          .all(|w| !w.contains(['\n', '\r']))
      );

      let env_err = decode_utf8_env(
        "CARGO_ENCODED_RUSTFLAGS",
        Some(OsString::from_vec(b"-Copt-level=0\n\xff".to_vec())),
      )
      .expect_err("non-utf8 env must report warning text");
      assert!(!env_err.contains(['\n', '\r']));

      // Leaf and directory symlinks emit a single-line warning while still emitting
      // `cargo:rerun-if-changed=` (since the path itself allows it) and reading the file.
      let target_rsp = dir.path().join("target.rsp");
      fs::write(&target_rsp, "-Copt-level=0\n").expect("write target.rsp");
      let link_rsp = dir.path().join("active.rsp");
      std::os::unix::fs::symlink(&target_rsp, &link_rsp).expect("create file symlink");
      let link_rsp_str = link_rsp.to_str().expect("utf-8 path");
      let link_arg = format!("@{link_rsp_str}");
      let link_scan = scan_unoptimized_flags(false, [link_arg.as_str()]);
      assert!(link_scan.unoptimized);
      assert_eq!(link_scan.response_files, vec![String::from(link_rsp_str)]);
      assert_eq!(link_scan.warnings.len(), 1);
      assert!(link_scan.warnings[0].contains("traverses symlink"));
      assert!(!link_scan.warnings[0].contains(['\n', '\r']));

      let opt_target_rsp = dir.path().join("opt_target.rsp");
      fs::write(&opt_target_rsp, "-O\n").expect("write opt_target.rsp");
      let opt_link_rsp = dir.path().join("opt_active.rsp");
      std::os::unix::fs::symlink(&opt_target_rsp, &opt_link_rsp).expect("create opt symlink");
      let opt_link_str = opt_link_rsp.to_str().expect("utf-8 path");
      let opt_link_arg = format!("@{opt_link_str}");
      let opt_link_scan = scan_unoptimized_flags(true, [opt_link_arg.as_str()]);
      assert!(!opt_link_scan.unoptimized);
      assert_eq!(
        opt_link_scan.response_files,
        vec![String::from(opt_link_str)]
      );
      assert_eq!(opt_link_scan.warnings.len(), 1);
      assert!(!opt_link_scan.warnings[0].contains(['\n', '\r']));

      let real_dir = dir.path().join("real_cfg");
      fs::create_dir(&real_dir).expect("create real_cfg");
      fs::write(real_dir.join("flags.rsp"), "-Copt-level=0\n").expect("write real_cfg/flags.rsp");
      let link_dir = dir.path().join("active_cfg");
      std::os::unix::fs::symlink(&real_dir, &link_dir).expect("create dir symlink");
      let dir_link_path = link_dir.join("flags.rsp");
      let dir_link_str = dir_link_path.to_str().expect("utf-8");
      let dir_link_arg = format!("@{dir_link_str}");
      let dir_link_scan = scan_unoptimized_flags(false, [dir_link_arg.as_str()]);
      assert!(dir_link_scan.unoptimized);
      assert_eq!(
        dir_link_scan.response_files,
        vec![String::from(dir_link_str)]
      );
      assert_eq!(dir_link_scan.warnings.len(), 1);
      assert!(dir_link_scan.warnings[0].contains("traverses symlink"));
      assert!(!dir_link_scan.warnings[0].contains(['\n', '\r']));

      // Pending `-Z` state survives a symlinked response file whose contents supply `shell-argfiles`.
      let z_target = dir.path().join("z_target.rsp");
      fs::write(&z_target, "shell-argfiles\n").expect("write z_target.rsp");
      let z_link = dir.path().join("z_link.rsp");
      std::os::unix::fs::symlink(&z_target, &z_link).expect("create z_link");
      let z_link_str = z_link.to_str().expect("utf-8 path");
      let z_link_arg = format!("@{z_link_str}");
      let shell_zero = dir.path().join("shell_zero.rsp");
      fs::write(&shell_zero, "-C \"opt-level=0\"\n").expect("write shell_zero.rsp");
      let shell_zero_str = shell_zero.to_str().expect("utf-8 path");
      let shell_zero_arg = format!("@shell:{shell_zero_str}");
      let z_link_scan =
        scan_unoptimized_flags(false, ["-Z", z_link_arg.as_str(), shell_zero_arg.as_str()]);
      assert!(z_link_scan.unoptimized);
      assert_eq!(
        z_link_scan.response_files,
        vec![String::from(z_link_str), String::from(shell_zero_str)]
      );
      assert_eq!(z_link_scan.warnings.len(), 1);
      assert!(!z_link_scan.warnings[0].contains(['\n', '\r']));

      // When `-Z` is already pending (`-L -Z -Zshell-argfiles`), rustc consumes `-Zshell-argfiles`
      // as the value of `-Z` and opens the literal filename `shell:pending.rsp` rather than
      // enabling `@shell:` expansion on `pending.rsp`.
      fs::write(dir.path().join("pending.rsp"), "-C \"opt-level=0\"\n").expect("write pending.rsp");
      let literal_shell = dir.path().join("shell:pending.rsp");
      fs::write(&literal_shell, "-O\n").expect("write shell:pending.rsp");
      let pending_scan = scan_unoptimized_flags_in(
        true,
        || dir.path().to_path_buf(),
        ["-L", "-Z", "-Zshell-argfiles", "@shell:pending.rsp"],
      );
      assert!(!pending_scan.unoptimized);
      assert_eq!(
        pending_scan.response_files,
        vec![String::from(literal_shell.to_str().expect("utf-8"))]
      );
      assert!(pending_scan.warnings.is_empty());
    }
  }

  #[test]
  fn resolve_unoptimized_emits_warnings_and_only_errors_on_invalid_override() {
    let dir = tempfile::tempdir().expect("tempdir");

    // Invalid explicit `TOKORA_OPT_LEVEL` emits `cargo::error=` and no cfg.
    let invalid_plan = resolve_unoptimized_in(
      Some(OsStr::new("bogus")),
      Some(OsString::from("0")),
      None,
      None,
      || panic!("base_dir must not run when TOKORA_OPT_LEVEL is invalid"),
    );
    assert!(!invalid_plan.unoptimized);
    assert!(invalid_plan.warnings.is_empty());
    assert!(invalid_plan.error.is_some());
    let invalid_lines = collect_directives(&invalid_plan);
    assert!(
      invalid_lines
        .iter()
        .any(|line| line.starts_with("cargo::error=TOKORA_OPT_LEVEL="))
    );
    assert!(
      !invalid_lines
        .iter()
        .any(|line| line.starts_with("cargo:warning="))
    );
    assert!(
      !invalid_lines
        .iter()
        .any(|line| line == "cargo:rustc-cfg=tokora_unoptimized")
    );

    // Valid explicit `TOKORA_OPT_LEVEL` overrides automatic detection cleanly.
    let override_zero = resolve_unoptimized_in(
      Some(OsStr::new("0")),
      Some(OsString::from("3")),
      Some(OsString::from("-O")),
      None,
      || panic!("base_dir must not run when TOKORA_OPT_LEVEL is set"),
    );
    let override_zero_lines = collect_directives(&override_zero);
    assert!(
      override_zero_lines
        .iter()
        .any(|line| line == "cargo:rustc-cfg=tokora_unoptimized")
    );
    assert!(
      !override_zero_lines
        .iter()
        .any(|line| line.starts_with("cargo:warning="))
    );
    assert!(
      !override_zero_lines
        .iter()
        .any(|line| line.starts_with("cargo::error="))
    );

    let override_two = resolve_unoptimized_in(
      Some(OsStr::new("2")),
      Some(OsString::from("0")),
      None,
      None,
      || panic!("base_dir must not run when TOKORA_OPT_LEVEL is set"),
    );
    let override_two_lines = collect_directives(&override_two);
    assert!(
      !override_two_lines
        .iter()
        .any(|line| line == "cargo:rustc-cfg=tokora_unoptimized")
    );
    assert!(
      !override_two_lines
        .iter()
        .any(|line| line.starts_with("cargo:warning="))
    );
    assert!(
      !override_two_lines
        .iter()
        .any(|line| line.starts_with("cargo::error="))
    );

    // Untrackable response file warns via `cargo:warning=`, omits `rerun-if-changed`, still
    // reads the file, and emits `cfg(tokora_unoptimized)`.
    let nbsp_path = dir.path().join("plan-readable.rsp\u{00a0}");
    fs::write(&nbsp_path, "-Copt-level=0\n").expect("write nbsp plan file");
    let nbsp_flag = format!("@{}", nbsp_path.to_str().expect("utf-8 temp path"));
    let nbsp_plan = resolve_unoptimized_in(
      None,
      Some(OsString::from("2")),
      Some(OsString::from(nbsp_flag)),
      None,
      || dir.path().to_path_buf(),
    );
    let nbsp_lines = collect_directives(&nbsp_plan);
    assert!(nbsp_plan.unoptimized);
    assert!(nbsp_plan.error.is_none());
    assert!(
      nbsp_lines
        .iter()
        .any(|line| line.starts_with("cargo:warning="))
    );
    assert!(
      !nbsp_lines
        .iter()
        .any(|line| line.starts_with("cargo::error="))
    );
    assert!(
      !nbsp_lines
        .iter()
        .any(|line| line.starts_with("cargo:rerun-if-changed="))
    );
    assert!(
      nbsp_lines
        .iter()
        .any(|line| line == "cargo:rustc-cfg=tokora_unoptimized")
    );
    assert!(nbsp_lines.iter().all(|line| !line.contains(['\n', '\r'])));

    // Missing explicit response file warns, emits `rerun-if-changed`, and preserves `OPT_LEVEL`.
    let missing = dir.path().join("missing-plan.rsp");
    let missing_str = missing.to_str().expect("utf-8 temp path");
    let missing_plan = resolve_unoptimized_in(
      None,
      Some(OsString::from("0")),
      Some(OsString::from(format!("@{missing_str}"))),
      None,
      || dir.path().to_path_buf(),
    );
    let missing_lines = collect_directives(&missing_plan);
    assert!(missing_lines.contains(&format!("cargo:rerun-if-changed={missing_str}")));
    assert!(
      missing_lines
        .iter()
        .any(|line| line.starts_with("cargo:warning=failed to read response file"))
    );
    assert!(
      !missing_lines
        .iter()
        .any(|line| line.starts_with("cargo::error="))
    );
    assert!(
      missing_lines
        .iter()
        .any(|line| line == "cargo:rustc-cfg=tokora_unoptimized")
    );

    #[cfg(unix)]
    {
      use std::os::unix::ffi::{OsStrExt, OsStringExt};

      // Symlinked response file emits `rerun-if-changed`, warns via `cargo:warning=`, reads the
      // file, and emits `cfg(tokora_unoptimized)` without failing the build.
      let target = dir.path().join("plan_target.rsp");
      fs::write(&target, "-Copt-level=0\n").expect("write plan_target.rsp");
      let link = dir.path().join("plan_link.rsp");
      std::os::unix::fs::symlink(&target, &link).expect("create plan_link.rsp");
      let link_str = link.to_str().expect("utf-8 path");
      let link_plan = resolve_unoptimized_in(
        None,
        Some(OsString::from("2")),
        Some(OsString::from(format!("@{link_str}"))),
        None,
        || dir.path().to_path_buf(),
      );
      let link_lines = collect_directives(&link_plan);
      assert!(link_lines.contains(&format!("cargo:rerun-if-changed={link_str}")));
      assert!(
        link_lines
          .iter()
          .any(|line| line.starts_with("cargo:warning=") && line.contains("traverses symlink"))
      );
      assert!(
        !link_lines
          .iter()
          .any(|line| line.starts_with("cargo::error="))
      );
      assert!(
        link_lines
          .iter()
          .any(|line| line == "cargo:rustc-cfg=tokora_unoptimized")
      );

      // Non-UTF-8 `OPT_LEVEL` warns via `cargo:warning=` and continues scanning rustflags.
      let bad_opt_level = resolve_unoptimized_in(
        None,
        Some(OsString::from_vec(b"\xff".to_vec())),
        None,
        Some(OsString::from("-Copt-level=0")),
        || dir.path().to_path_buf(),
      );
      let bad_opt_lines = collect_directives(&bad_opt_level);
      assert!(
        bad_opt_lines
          .iter()
          .any(|line| line.starts_with("cargo:warning=OPT_LEVEL="))
      );
      assert!(
        !bad_opt_lines
          .iter()
          .any(|line| line.starts_with("cargo::error="))
      );
      assert!(
        bad_opt_lines
          .iter()
          .any(|line| line == "cargo:rustc-cfg=tokora_unoptimized")
      );

      // Non-UTF-8 `CARGO_ENCODED_RUSTFLAGS` warns via `cargo:warning=`, does not fall back to
      // `RUSTFLAGS`, and keeps `OPT_LEVEL`.
      let bad_encoded = resolve_unoptimized_in(
        None,
        Some(OsString::from("0")),
        Some(OsString::from_vec(b"-L/tmp/\xff".to_vec())),
        Some(OsString::from("-O")),
        || dir.path().to_path_buf(),
      );
      let bad_encoded_lines = collect_directives(&bad_encoded);
      assert!(
        bad_encoded_lines
          .iter()
          .any(|line| line.starts_with("cargo:warning=CARGO_ENCODED_RUSTFLAGS="))
      );
      assert!(
        !bad_encoded_lines
          .iter()
          .any(|line| line.starts_with("cargo::error="))
      );
      assert!(
        bad_encoded_lines
          .iter()
          .any(|line| line == "cargo:rustc-cfg=tokora_unoptimized")
      );

      // Non-UTF-8 `RUSTFLAGS` (when `CARGO_ENCODED_RUSTFLAGS` is unset) warns and keeps `OPT_LEVEL`.
      let bad_raw = resolve_unoptimized_in(
        None,
        Some(OsString::from("0")),
        None,
        Some(OsString::from_vec(b"-L/tmp/\xff".to_vec())),
        || dir.path().to_path_buf(),
      );
      let bad_raw_lines = collect_directives(&bad_raw);
      assert!(
        bad_raw_lines
          .iter()
          .any(|line| line.starts_with("cargo:warning=RUSTFLAGS="))
      );
      assert!(
        !bad_raw_lines
          .iter()
          .any(|line| line.starts_with("cargo::error="))
      );
      assert!(
        bad_raw_lines
          .iter()
          .any(|line| line == "cargo:rustc-cfg=tokora_unoptimized")
      );

      // Non-UTF-8 explicit `TOKORA_OPT_LEVEL` still fails the build with `cargo::error=`.
      let bad_override = resolve_unoptimized_in(
        Some(OsStr::from_bytes(b"\xff")),
        Some(OsString::from("0")),
        None,
        None,
        || panic!("base_dir must not run when TOKORA_OPT_LEVEL is invalid"),
      );
      let bad_override_lines = collect_directives(&bad_override);
      assert!(
        bad_override_lines
          .iter()
          .any(|line| line.starts_with("cargo::error=TOKORA_OPT_LEVEL="))
      );
      assert!(
        !bad_override_lines
          .iter()
          .any(|line| line == "cargo:rustc-cfg=tokora_unoptimized")
      );
    }
  }

  #[test]
  fn resolve_rustc_working_dir_handles_workspace_and_external_path_deps() {
    let ws_dir = rustc_working_dir();
    assert!(ws_dir.join("Cargo.toml").is_file());

    let dir = tempfile::tempdir().expect("tempdir");
    let lib_ws = dir.path().join("lib_ws");
    let lib_pkg = lib_ws.join("tokora");
    let app_ws = dir.path().join("app_ws");
    fs::create_dir_all(lib_pkg.join("src")).expect("create lib_pkg");
    fs::create_dir_all(app_ws.join("src")).expect("create app_ws");

    fs::write(
      lib_ws.join("Cargo.toml"),
      "[workspace]\nmembers = [\"tokora\"]\nresolver = \"2\"\n",
    )
    .expect("write lib_ws Cargo.toml");
    fs::write(
      lib_pkg.join("Cargo.toml"),
      "[package]\nname = \"tokora\"\nversion = \"0.0.0\"\nedition = \"2021\"\n",
    )
    .expect("write lib_pkg Cargo.toml");
    fs::write(lib_pkg.join("src/lib.rs"), "").expect("write lib_pkg lib.rs");

    fs::write(
      app_ws.join("Cargo.toml"),
      "[package]\nname = \"app\"\nversion = \"0.0.0\"\nedition = \"2021\"\n",
    )
    .expect("write app_ws Cargo.toml");
    fs::write(app_ws.join("src/lib.rs"), "").expect("write app_ws lib.rs");

    // Building inside `lib_ws` (or its member directory) resolves relative to `lib_ws`.
    let in_ws = resolve_rustc_working_dir(&lib_pkg, Some(&lib_ws));
    assert_eq!(
      fs::canonicalize(&in_ws).expect("canon in_ws"),
      fs::canonicalize(&lib_ws).expect("canon lib_ws")
    );
    let in_member = resolve_rustc_working_dir(&lib_pkg, Some(&lib_pkg));
    assert_eq!(
      fs::canonicalize(&in_member).expect("canon in_member"),
      fs::canonicalize(&lib_ws).expect("canon lib_ws")
    );

    // Building `app_ws` with `tokora` as an external path dependency resolves against `lib_pkg`,
    // regardless of where `CARGO_TARGET_DIR` / `OUT_DIR` lives.
    let external = resolve_rustc_working_dir(&lib_pkg, Some(&app_ws));
    assert_eq!(
      fs::canonicalize(&external).expect("canon external"),
      fs::canonicalize(&lib_pkg).expect("canon lib_pkg")
    );

    // Vendored or registry packages (`.cargo-checksum.json` / `.cargo-ok`) always resolve against
    // their own package directory even if placed beneath another workspace.
    let vendored = app_ws.join("vendor").join("tokora");
    fs::create_dir_all(vendored.join("src")).expect("create vendored");
    fs::write(
      vendored.join("Cargo.toml"),
      "[package]\nname = \"tokora\"\nversion = \"0.0.0\"\nedition = \"2021\"\n",
    )
    .expect("write vendored Cargo.toml");
    fs::write(vendored.join("src/lib.rs"), "").expect("write vendored lib.rs");
    fs::write(vendored.join(".cargo-checksum.json"), "{}").expect("write checksum");
    let vendored_dir = resolve_rustc_working_dir(&vendored, Some(&app_ws));
    assert_eq!(
      fs::canonicalize(&vendored_dir).expect("canon vendored_dir"),
      fs::canonicalize(&vendored).expect("canon vendored")
    );
  }

  #[test]
  fn response_files_resolve_workspace_relative_and_shell_rules() {
    let dir = tempfile::tempdir().expect("tempdir");
    let ws_root = dir.path().join("ws");
    let crate_dir = ws_root.join("member");
    fs::create_dir_all(&crate_dir).expect("create workspace dirs");

    // Relative `@flags.rsp` lives at `ws_root/flags.rsp`, not `crate_dir/flags.rsp`.
    let root_rsp = ws_root.join("flags.rsp");
    fs::write(&root_rsp, "-Copt-level=0\n").expect("write root flags.rsp");
    let root_rsp_str = root_rsp.to_str().expect("utf-8 path");

    let rel_scan = scan_unoptimized_flags_in(false, || ws_root.clone(), ["@flags.rsp"]);
    assert_eq!(
      rel_scan,
      FlagScan {
        unoptimized: true,
        response_files: vec![String::from(root_rsp_str)],
        warnings: Vec::new(),
      }
    );

    let first = dir.path().join("first.rsp");
    let second = dir.path().join("second.rsp");
    let shell = dir.path().join("shell.rsp");
    let shell_cr = dir.path().join("shell_cr.rsp");

    fs::write(&first, "-gO\n-C\nopt_level=2\n").expect("write first.rsp");
    fs::write(&second, "-Copt-level=0\n").expect("write second.rsp");
    fs::write(&shell, "# comment\n-C \"opt-level=3\" '-gO'\n").expect("write shell.rsp");
    // Literal `\r` is not whitespace in `shlex`, so `-Cmetadata=part\r-O` is one metadata flag
    // rather than a separate `-O`, and `\\\n` at word start yields an empty word consumed by `-o`.
    fs::write(&shell_cr, "-Cmetadata=part\r-O\n-o \\\n -Copt-level=2\n")
      .expect("write shell_cr.rsp");

    let first_str = first.to_str().expect("utf-8 path");
    let second_str = second.to_str().expect("utf-8 path");
    let shell_str = shell.to_str().expect("utf-8 path");
    let shell_cr_str = shell_cr.to_str().expect("utf-8 path");
    let at_first = format!("@{first_str}");
    let at_second = format!("@{second_str}");
    let at_shell = format!("@shell:{shell_str}");
    let at_shell_cr = format!("@shell:{shell_cr_str}");

    let scan = scan_unoptimized_flags(true, [at_first.as_str(), at_second.as_str()]);
    assert_eq!(
      scan,
      FlagScan {
        unoptimized: true,
        response_files: vec![String::from(first_str), String::from(second_str)],
        warnings: Vec::new(),
      }
    );

    let overridden = scan_unoptimized_flags(true, [at_second.as_str(), "-gO"]);
    assert_eq!(
      overridden,
      FlagScan {
        unoptimized: false,
        response_files: vec![String::from(second_str)],
        warnings: Vec::new(),
      }
    );

    let cr_only = tempfile::NamedTempFile::new_in(dir.path()).expect("cr_only");
    fs::write(cr_only.path(), "-Cmetadata=part\r-O\n").expect("write cr_only");
    let cr_only_str = cr_only.path().to_str().expect("utf-8 path");
    let at_cr_only = format!("@shell:{cr_only_str}");
    assert!(
      scan_unoptimized_flags(true, ["-Z", "shell-argfiles", at_cr_only.as_str()]).unoptimized
    );
    assert!(
      !scan_unoptimized_flags(true, ["-Z", "shell-argfiles", at_shell_cr.as_str()]).unoptimized
    );

    let subdir = dir.path().join("dir with spaces");
    fs::create_dir(&subdir).expect("create subdir");
    let split_value = subdir.join("value.rsp");
    fs::write(&split_value, "opt-level=0\n").expect("write value.rsp");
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
        warnings: Vec::new(),
      }
    );
  }
}
