//! Says which input layer the sibling `tokora/` has: see `src/input_rows.rs` and
//! `src/list_rows.rs`.

fn main() {
  println!("cargo::rustc-check-cfg=cfg(next_input)");
  println!("cargo::rustc-check-cfg=cfg(next_repetition)");
  println!("cargo::rerun-if-changed=build.rs");
  println!("cargo::rerun-if-changed=../tokora/src");
  if std::path::Path::new("../tokora/src/next/input").is_dir() {
    println!("cargo::rustc-cfg=next_input");
  }
  if std::path::Path::new("../tokora/src/next/combinator/repetition").is_dir() {
    println!("cargo::rustc-cfg=next_repetition");
  }
}
