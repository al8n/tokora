// A production may use what its dialect lists. This one uses a combinator that can meet another
// problem: it is refused where it is used, and the message names the problem.
#![allow(dead_code)]

use tokora::next::{
  Context, Input, PResult,
  problem::{TooManyOf, UnclosedOf},
};

trait Dialect<'inp>: Context<'inp, Error: From<UnclosedOf<'inp, Self>>> {}

fn delimited<'inp, C>(_: &mut Input<'inp, C>) -> PResult<'inp, (), C>
where
  C: Context<'inp>,
  C::Error: From<UnclosedOf<'inp, C>>,
{
  Ok(())
}

fn at_most<'inp, C>(inp: &mut Input<'inp, C>, problem: TooManyOf<'inp, C>) -> PResult<'inp, (), C>
where
  C: Context<'inp>,
  C::Error: From<TooManyOf<'inp, C>>,
{
  inp.problem(inp.span(), problem)
}

fn production<'inp, C: Dialect<'inp>>(
  inp: &mut Input<'inp, C>,
  problem: TooManyOf<'inp, C>,
) -> PResult<'inp, (), C> {
  delimited(inp)?;
  at_most(inp, problem)
}

fn main() {}
