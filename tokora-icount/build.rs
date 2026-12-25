//! Says which input layer the sibling `tokora/` has: the one that 0.14 brings, or the one before it.
//!
//! The counts build this package on both sides of a comparison. Where the sides differ in how a loop is
//! spelled, the rows have an arm for each.

fn main() {
  println!("cargo::rustc-check-cfg=cfg(since_0_14)");
  println!("cargo::rerun-if-changed=build.rs");
  println!("cargo::rerun-if-changed=../tokora/src");
  // `Failure` and `Halt` came with that layer.
  if std::path::Path::new("../tokora/src/failure").is_dir() {
    println!("cargo::rustc-cfg=since_0_14");
  }
}
