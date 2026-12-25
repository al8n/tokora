// A production may use what its dialect lists. This one uses a combinator that can meet another
// problem: it is refused where it is used, and the message names the problem.
#![allow(dead_code)]

use tokora::next::{
  Context, Emitter, Lexer, PResult,
  problem::{TooManyOf, UnclosedOf},
};

trait Dialect<'inp>: Context<'inp, Error: From<UnclosedOf<'inp, Self>>> {}

fn delimited<'inp, C>(_: &mut C::Emitter) -> PResult<'inp, (), C>
where
  C: Context<'inp>,
  C::Error: From<UnclosedOf<'inp, C>>,
{
  Ok(())
}

fn at_most<'inp, C>(
  emitter: &mut C::Emitter,
  span: <C::Lexer as Lexer<'inp>>::Span,
  problem: TooManyOf<'inp, C>,
) -> PResult<'inp, (), C>
where
  C: Context<'inp>,
  C::Error: From<TooManyOf<'inp, C>>,
{
  emitter.problem(span, problem)
}

fn production<'inp, C: Dialect<'inp>>(
  emitter: &mut C::Emitter,
  span: <C::Lexer as Lexer<'inp>>::Span,
  problem: TooManyOf<'inp, C>,
) -> PResult<'inp, (), C> {
  delimited::<C>(emitter)?;
  at_most::<C>(emitter, span, problem)
}

fn main() {}
