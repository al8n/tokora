//! Parsers whose tokens become one node of a tree.
//!
//! What runs inside of a node runs whole: if it panics, the input goes back to where the node began, and
//! the tree with it. And nobody goes back from there to a point that was begun outside.

use super::*;
use crate::{cst::EventMark, next::emitter::CstEmitter};

/// `parser`, and what it takes is a node of `kind`. If it fails, there is no node, and what it had
/// taken lies in the one around it.
///
/// Tried, with a parser that may decline, there is a node only if it accepts.
#[inline(always)]
pub const fn node<P>(kind: u16, parser: P) -> Node<P> {
  Node { kind, parser }
}

/// `parser`, and all that was taken since `mark` is a node of `kind`. The mark comes from
/// [`cst_mark`](Input::cst_mark). If the parser fails or declines, there is no node.
#[inline(always)]
pub const fn node_at<P>(mark: EventMark, kind: u16, parser: P) -> NodeAt<P> {
  NodeAt { mark, kind, parser }
}

/// `Some` of what `parser` gives, in a node of `kind`, or `None` and no node if it declines.
#[inline(always)]
pub const fn node_opt<P>(kind: u16, parser: P) -> NodeOpt<P> {
  NodeOpt {
    node: Node { kind, parser },
  }
}

/// See [`node()`].
#[derive(Debug, Clone, Copy)]
pub struct Node<P> {
  kind: u16,
  parser: P,
}

/// See [`node_at`].
#[derive(Debug, Clone, Copy)]
pub struct NodeAt<P> {
  mark: EventMark,
  kind: u16,
  parser: P,
}

/// See [`node_opt`].
#[derive(Debug, Clone, Copy)]
pub struct NodeOpt<P> {
  node: Node<P>,
}

#[inline(always)]
fn wrap<'inp, C>(inp: &mut Input<'inp, C>, mark: EventMark, kind: u16)
where
  C: Context<'inp>,
  C::Emitter: CstEmitter<'inp, C::Lexer, C::Error>,
{
  inp.cst_start_at(mark, kind);
  inp.cst_finish(kind);
}

impl<'inp, C, P> ParseInput<'inp, C> for Node<P>
where
  C: Context<'inp>,
  C::Emitter: CstEmitter<'inp, C::Lexer, C::Error>,
  P: ParseInput<'inp, C>,
{
  type Output = P::Output;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, P::Output, C> {
    inp.whole(|inp| {
      let mark = inp.cst_start(self.kind);
      let out = self.parser.parse_input(inp);
      match out {
        Ok(_) => inp.cst_finish(self.kind),
        Err(_) => inp.cst_demote(mark, self.kind),
      }
      out
    })
  }
}

impl<'inp, C, P> TryParseInput<'inp, C> for Node<P>
where
  C: Context<'inp>,
  C::Emitter: CstEmitter<'inp, C::Lexer, C::Error>,
  P: TryParseInput<'inp, C>,
{
  type Output = P::Output;

  #[inline]
  fn try_parse_input(
    &mut self,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, ParseAttempt<P::Output>, C> {
    inp.whole(|inp| {
      let mark = inp.cst_mark();
      let out = self.parser.try_parse_input(inp);
      if matches!(out, Ok(ParseAttempt::Accept(_))) {
        wrap(inp, mark, self.kind);
      }
      out
    })
  }
}

impl<'inp, C, P> ParseInput<'inp, C> for NodeAt<P>
where
  C: Context<'inp>,
  C::Emitter: CstEmitter<'inp, C::Lexer, C::Error>,
  P: ParseInput<'inp, C>,
{
  type Output = P::Output;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, P::Output, C> {
    inp.whole(|inp| {
      let out = self.parser.parse_input(inp);
      if out.is_ok() {
        wrap(inp, self.mark, self.kind);
      }
      out
    })
  }
}

impl<'inp, C, P> TryParseInput<'inp, C> for NodeAt<P>
where
  C: Context<'inp>,
  C::Emitter: CstEmitter<'inp, C::Lexer, C::Error>,
  P: TryParseInput<'inp, C>,
{
  type Output = P::Output;

  #[inline]
  fn try_parse_input(
    &mut self,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, ParseAttempt<P::Output>, C> {
    inp.whole(|inp| {
      let out = self.parser.try_parse_input(inp);
      if matches!(out, Ok(ParseAttempt::Accept(_))) {
        wrap(inp, self.mark, self.kind);
      }
      out
    })
  }
}

impl<'inp, C, P> ParseInput<'inp, C> for NodeOpt<P>
where
  C: Context<'inp>,
  C::Emitter: CstEmitter<'inp, C::Lexer, C::Error>,
  P: TryParseInput<'inp, C>,
{
  type Output = Option<P::Output>;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Self::Output, C> {
    self.node.try_parse_input(inp).map(Option::from)
  }
}
