//! Says which input layer the sibling `tokora/` has: see `src/input_rows.rs`, `src/list_rows.rs`,
//! `src/pratt_next.rs` and `src/cst_next.rs`.

fn main() {
  println!("cargo::rustc-check-cfg=cfg(next_input)");
  println!("cargo::rustc-check-cfg=cfg(next_repetition)");
  println!("cargo::rustc-check-cfg=cfg(next_pratt)");
  println!("cargo::rustc-check-cfg=cfg(next_cst)");
  println!("cargo::rerun-if-changed=build.rs");
  println!("cargo::rerun-if-changed=../tokora/src");
  if std::path::Path::new("../tokora/src/next/input").is_dir() {
    println!("cargo::rustc-cfg=next_input");
  }
  if std::path::Path::new("../tokora/src/next/combinator/repetition").is_dir() {
    println!("cargo::rustc-cfg=next_repetition");
  }
  if std::path::Path::new("../tokora/src/next/pratt").is_dir() {
    println!("cargo::rustc-cfg=next_pratt");
  }
  if std::path::Path::new("../tokora/src/next/cst").is_dir() {
    println!("cargo::rustc-cfg=next_cst");
  }
}
