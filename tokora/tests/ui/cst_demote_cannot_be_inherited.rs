// An emitter that builds a tree says itself how a node is taken back. There is no default for it: one
// that did nothing would be silent wherever a parser succeeds, and leave the node of each that fails.
#![allow(dead_code)]

use tokora::{Answer, CstEmitter, Emitter, LexErrorOf, Lexer, cst::EventMark};

struct Wrapper<E>(E);

impl<'inp, L: Lexer<'inp>, T, E: Emitter<'inp, L, T>> Emitter<'inp, L, T> for Wrapper<E> {
  type Mark = E::Mark;

  fn mark(&mut self) -> E::Mark {
    self.0.mark()
  }

  fn rewind(&mut self, to: &L::Offset, mark: E::Mark) {
    self.0.rewind(to, mark);
  }

  fn error(&mut self, span: L::Span, error: T) -> Answer<T> {
    self.0.error(span, error)
  }

  fn lexer_error(&mut self, span: L::Span, error: LexErrorOf<'inp, L>) -> Answer<T> {
    self.0.lexer_error(span, error)
  }
}

impl<'inp, L: Lexer<'inp>, T, E: CstEmitter<'inp, L, T>> CstEmitter<'inp, L, T> for Wrapper<E> {
  fn cst_start(&mut self, kind: u16) -> EventMark {
    self.0.cst_start(kind)
  }

  fn cst_finish(&mut self, kind: u16) {
    self.0.cst_finish(kind);
  }

  fn cst_mark(&mut self) -> EventMark {
    self.0.cst_mark()
  }

  fn cst_start_at(&mut self, mark: EventMark, kind: u16) {
    self.0.cst_start_at(mark, kind);
  }
}

fn main() {}
