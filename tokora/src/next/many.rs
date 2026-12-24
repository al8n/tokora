//! One repetition: an item, a separator or none, how the list may begin and end, and how many
//! items it has. The rules are values; the builder's constants fold where it is inlined.

use core::marker::PhantomData;

use super::{
  context::{Context, Kind},
  emitter::Problem,
  fail::PResult,
  input::Input,
  parse::ParseInput,
};
use crate::{container::Container, error::TooFew, error::TooMany, error::UnexpectedToken};

/// Whether a separator stands at an end of the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
  /// It is an error there.
  Refused,
  /// It may.
  Allowed,
  /// It must, unless the list is empty.
  Required,
}

/// The rules of a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rules {
  leading: Edge,
  trailing: Edge,
  min: usize,
  max: usize,
}

/// When a list goes on.
pub trait Decide<'inp, C: Context<'inp>> {
  /// Is there one more item?
  fn more(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, bool, C>;
}
/// Items up to a token of this kind.
pub struct Until<K>(K);
impl<'inp, C: Context<'inp>> Decide<'inp, C> for Until<Kind<'inp, C>> {
  #[inline(always)]
  fn more(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, bool, C> {
    Ok(!inp.at(self.0)?)
  }
}
/// Items while the head's kind satisfies the predicate.
pub struct While<F>(F);
impl<'inp, C: Context<'inp>, F: FnMut(Kind<'inp, C>) -> bool> Decide<'inp, C> for While<F> {
  #[inline(always)]
  fn more(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, bool, C> {
    Ok(inp.peek()?.is_some_and(&mut self.0))
  }
}

/// An item, again and again.
pub struct Repeated<P, K, G> {
  item: P,
  separator: Option<K>,
  go: G,
  rules: Rules,
}

/// A repetition of `item`, as [`Repeated`]'s methods refine it.
#[inline(always)]
pub const fn repeated_until<P, K>(item: P, close: K) -> Repeated<P, K, Until<K>> {
  Repeated { item, separator: None, go: Until(close), rules: Rules { leading: Edge::Refused, trailing: Edge::Refused, min: 0, max: usize::MAX } }
}
/// A repetition of `item` while the kind of the head satisfies `go`.
#[inline(always)]
pub const fn repeated_while<P, K, F>(item: P, go: F) -> Repeated<P, K, While<F>> {
  Repeated { item, separator: None, go: While(go), rules: Rules { leading: Edge::Refused, trailing: Edge::Refused, min: 0, max: usize::MAX } }
}

impl<P, K, G> Repeated<P, K, G> {
  /// With this kind between the items.
  #[inline(always)]
  pub fn separated_by(mut self, separator: K) -> Self {
    self.separator = Some(separator);
    self
  }
  /// How the list may begin.
  #[inline(always)]
  pub const fn leading(mut self, edge: Edge) -> Self {
    self.rules.leading = edge;
    self
  }
  /// How the list may end.
  #[inline(always)]
  pub const fn trailing(mut self, edge: Edge) -> Self {
    self.rules.trailing = edge;
    self
  }
  /// At least `n` items.
  #[inline(always)]
  pub const fn at_least(mut self, n: usize) -> Self {
    self.rules.min = n;
    self
  }
  /// At most `n` items.
  #[inline(always)]
  pub const fn at_most(mut self, n: usize) -> Self {
    self.rules.max = n;
    self
  }
  /// Into a container of the caller's making.
  #[inline(always)]
  pub const fn collect_with<W, F: FnMut() -> W>(self, make: F) -> Collect<Self, F> {
    Collect { list: self, make }
  }
}

/// A repetition with its container.
pub struct Collect<R, F> {
  list: R,
  make: F,
}

impl<'inp, C, P, G, W, F> ParseInput<'inp, C> for Collect<Repeated<P, Kind<'inp, C>, G>, F>
where
  C: Context<'inp>,
  P: ParseInput<'inp, C>,
  G: Decide<'inp, C>,
  W: Container<P::Output>,
  F: FnMut() -> W,
{
  type Output = W;

  #[inline(always)]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, W, C> {
    let mut all = (self.make)();
    let Repeated { item, separator, go, rules } = &mut self.list;
    let start = inp.offset();
    let mut n = 0;
    if let Some(separator) = *separator {
      edge(inp, separator, rules.leading)?;
    }
    while go.more(inp)? {
      if n == rules.max {
        too_many(inp, start, rules.max)?;
      }
      let one = item.parse_input(inp)?;
      let _ = all.push(one);
      n += 1;
      if let Some(separator) = *separator {
        if inp.eat(separator)?.is_some() {
          if rules.trailing == Edge::Refused && !go.more(inp)? {
            unexpected(inp, separator)?;
          }
        } else {
          if go.more(inp)? {
            missing(inp, separator)?;
            continue;
          }
          if rules.trailing == Edge::Required {
            missing(inp, separator)?;
          }
          break;
        }
      }
    }
    if n < rules.min {
      too_few(inp, start, n, rules.min)?;
    }
    Ok(all)
  }
}

#[inline(always)]
fn edge<'inp, C: Context<'inp>>(inp: &mut Input<'inp, C>, separator: Kind<'inp, C>, edge: Edge) -> PResult<'inp, (), C> {
  match (edge, inp.at(separator)?) {
    (Edge::Refused, true) => {
      unexpected(inp, separator)?;
      inp.take();
    }
    (Edge::Allowed | Edge::Required, true) => {
      inp.take();
    }
    (Edge::Required, false) => missing(inp, separator)?,
    (_, false) => {}
  }
  Ok(())
}

#[cold]
#[inline(never)]
fn too_few<'inp, C: Context<'inp>>(inp: &mut Input<'inp, C>, start: usize, n: usize, min: usize) -> PResult<'inp, (), C> {
  let span = inp.since(start);
  inp.problem(span.clone(), Problem::TooFew(TooFew::of(span, n, min)))
}
#[cold]
#[inline(never)]
fn too_many<'inp, C: Context<'inp>>(inp: &mut Input<'inp, C>, start: usize, max: usize) -> PResult<'inp, (), C> {
  let span = inp.since(start);
  inp.problem(span.clone(), Problem::TooMany(TooMany::of(span, max + 1, max)))
}
#[cold]
#[inline(never)]
fn unexpected<'inp, C: Context<'inp>>(inp: &mut Input<'inp, C>, _: Kind<'inp, C>) -> PResult<'inp, (), C> {
  let span = inp.since(inp.offset());
  inp.problem(span.clone(), Problem::UnexpectedToken(UnexpectedToken::of(span)))
}
#[cold]
#[inline(never)]
fn missing<'inp, C: Context<'inp>>(inp: &mut Input<'inp, C>, separator: Kind<'inp, C>) -> PResult<'inp, (), C> {
  let span = inp.since(inp.offset());
  inp.problem(span.clone(), Problem::UnexpectedToken(UnexpectedToken::with_expected_of(span, crate::utils::Expected::one(separator))))
}

/// Between two parsers.
pub struct Between<A, P, B, C>(A, P, B, PhantomData<fn(C)>);
/// `parser` between `open` and `close`; keeps what `parser` gives.
#[inline(always)]
pub const fn between<A, P, B, C>(open: A, parser: P, close: B) -> Between<A, P, B, C> {
  Between(open, parser, close, PhantomData)
}
impl<'inp, C, A, P, B> ParseInput<'inp, C> for Between<A, P, B, C>
where
  C: Context<'inp>,
  A: ParseInput<'inp, C>,
  P: ParseInput<'inp, C>,
  B: ParseInput<'inp, C>,
{
  type Output = P::Output;
  #[inline(always)]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, P::Output, C> {
    self.0.parse_input(inp)?;
    let out = self.1.parse_input(inp)?;
    self.2.parse_input(inp)?;
    Ok(out)
  }
}
