//! A repetition with the container for its elements.

use super::*;

/// A parser whose outputs go into a container that somebody else names.
///
/// A [`Repetition`] is one, for each container that its rules can fill. A type of one's own that is
/// one collects by [`Collect::new`], and a function that takes any of them names this trait:
///
/// ```ignore
/// fn at_most_a_page<'inp, C, R>(rows: R) -> impl ParseInput<'inp, C, Output = Page>
/// where
///   C: Context<'inp>,
///   R: Accumulate<'inp, C, Page>,
/// {
///   Collect::new(rows, Page::default())
/// }
/// ```
pub trait Accumulate<'inp, C: Context<'inp>, K> {
  /// Puts what it parses into `into`, behind what is there, and gives the span of it. If it fails,
  /// what was parsed so far is in `into`.
  fn accumulate(&mut self, into: &mut K, inp: &mut Input<'inp, C>)
  -> PResult<'inp, Sp<'inp, C>, C>;
}

impl<'inp, C, P, S, N, L, T, U, D, K> Accumulate<'inp, C, K> for Repetition<P, S, N, L, T, U, D>
where
  C: Context<'inp>,
  S: Separation<'inp, C, L, T, K>,
  N: Count<'inp, C>,
  U: Elements<'inp, C, P>,
  D: Enclosure<'inp, C, K>,
  K: Container<U::Output> + Capacity<Room: Room<'inp, C>>,
{
  #[inline]
  fn accumulate(
    &mut self,
    into: &mut K,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, Sp<'inp, C>, C> {
    self.run(into, inp)
  }
}

/// See [`Repetition::collect`] and [`Repetition::collect_with`]. Gives the container.
#[derive(Debug, Clone, Copy)]
pub struct Collect<R, K> {
  repetition: R,
  container: K,
}

/// A repetition that fills a container which stays the caller's: see
/// [`Repetition::collect_into`] and [`Collect::as_mut`].
///
/// Gives the span of the whole. A run that fails leaves in the container what was parsed so far.
#[derive(Debug)]
pub struct CollectInto<'a, R, K> {
  repetition: &'a mut R,
  container: &'a mut K,
}

impl<'a, R, K> CollectInto<'a, R, K> {
  /// `repetition` into `container`.
  #[inline(always)]
  pub const fn new(repetition: &'a mut R, container: &'a mut K) -> Self {
    Self {
      repetition,
      container,
    }
  }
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

  /// A parser that fills the container in here and leaves it here.
  #[inline(always)]
  pub const fn as_mut(&mut self) -> CollectInto<'_, R, K> {
    CollectInto::new(&mut self.repetition, &mut self.container)
  }
}

impl<'inp, C, R, K> ParseInput<'inp, C> for Collect<R, K>
where
  C: Context<'inp>,
  R: Accumulate<'inp, C, K>,
  K: Default,
{
  type Output = K;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, K, C> {
    let mut container = core::mem::take(&mut self.container);
    self.repetition.accumulate(&mut container, inp)?;
    Ok(container)
  }
}

impl<'inp, C, R, K> ParseInput<'inp, C> for CollectInto<'_, R, K>
where
  C: Context<'inp>,
  R: Accumulate<'inp, C, K>,
{
  type Output = Sp<'inp, C>;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Sp<'inp, C>, C> {
    self.repetition.accumulate(self.container, inp)
  }
}
