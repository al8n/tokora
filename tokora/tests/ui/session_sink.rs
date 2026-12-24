// A redriving `PartialSession` refuses a RECORDING emitter at compile time. A session
// re-drives from base every attempt, so an emitter that records what it is told accumulates
// the replayed prefix; `Sink` is deliberately not a `ReplaySafeEmitter` — it builds a tree out of
// what it is told, and the prefix would be in it twice — and `PartialSession::parse`
// leans on exactly that fact.
#![allow(dead_code)]

use tokora::{
  Lexer,
  cst::Sink,
  emitter::{ReplaySafeEmitter, Verbose},
};

fn session_refuses_a_recording_sink<'inp, L: Lexer<'inp>>() {
  fn inner<E: ReplaySafeEmitter>() {}
  inner::<Sink<'inp, L, Verbose<()>>>();
}

fn main() {}
