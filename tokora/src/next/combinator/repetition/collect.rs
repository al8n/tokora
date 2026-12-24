//! A repetition with the container for its elements.

use super::*;

/// See [`Repetition::collect`] and [`Repetition::collect_with`].
///
/// - Over a repetition and a container of its own it gives the container.
/// - Over `&mut` of both, by [`as_mut`](Self::as_mut), it fills a container that stays the caller's,
///   and gives the span of the whole. A run that fails leaves in it what was parsed so far.
#[derive(Debug, Clone, Copy)]
pub struct Collect<R, K> {
  repetition: R,
  container: K,
}

impl<R, K> Collect<R, K> {
  /// `repetition` into `container`.
  #[inline(always)]
  pub const fn new(repetition: R, container: K) -> Self {
    Self {
      repetition,
      container,
    }
  }

  /// The repetition: its [`parser`](Repetition::parser) and its bounds are asked there.
  #[inline]
  pub const fn repetition(&self) -> &R {
    &self.repetition
  }

  /// The repetition.
  #[inline]
  pub const fn repetition_mut(&mut self) -> &mut R {
    &mut self.repetition
  }

  /// The same over `&mut` of both.
  #[inline(always)]
  pub const fn as_mut(&mut self) -> Collect<&mut R, &mut K> {
    Collect {
      repetition: &mut self.repetition,
      container: &mut self.container,
    }
  }
}

impl<'inp, C, P, S, N, L, T, U, D, K> ParseInput<'inp, C>
  for Collect<Repetition<P, S, N, L, T, U, D>, K>
where
  C: Context<'inp>,
  S: Separation<'inp, C, L, T, K>,
  N: Count<'inp, C>,
  U: Elements<'inp, C, P>,
  D: Enclosure<'inp, C, K>,
  K: Container<U::Output> + Capacity<Room: Room<'inp, C>> + Default,
{
  type Output = K;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, K, C> {
    let mut container = core::mem::take(&mut self.container);
    self.repetition.run(&mut container, inp)?;
    Ok(container)
  }
}

impl<'inp, C, P, S, N, L, T, U, D, K> ParseInput<'inp, C>
  for Collect<&mut Repetition<P, S, N, L, T, U, D>, &mut K>
where
  C: Context<'inp>,
  S: Separation<'inp, C, L, T, K>,
  N: Count<'inp, C>,
  U: Elements<'inp, C, P>,
  D: Enclosure<'inp, C, K>,
  K: Container<U::Output> + Capacity<Room: Room<'inp, C>>,
{
  type Output = Sp<'inp, C>;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Sp<'inp, C>, C> {
    self.repetition.run(self.container, inp)
  }
}
