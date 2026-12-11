#![cfg(not(miri))]

// Cargo compiles `build.rs` with `test = false`, so its `#[cfg(test)]` suite is compiled,
// clippy-linted and executed by pulling the script into an integration test target. Excluded
// from Miri because the response-file tests read temporary files off disk, which Miri's syscall
// isolation refuses.
#[allow(dead_code)]
#[path = "../build.rs"]
mod build_script;
