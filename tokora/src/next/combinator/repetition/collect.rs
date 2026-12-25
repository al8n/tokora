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
///   Collect::with(rows, |_| Ok(Page::default()))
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

/// A repetition with a container for its elements, which it gives: see [`Repetition::collect`].
///
/// `M` says how the container is made when a run begins: [`FromContext`], [`FromAlloc`] or
/// [`MadeBy`].
pub struct Collect<R, K, M = FromContext> {
  repetition: R,
  make: M,
  _container: PhantomData<fn() -> K>,
}

/// A container that is made with the context's allocator: see [`Repetition::collect`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FromContext;

/// A container that is made with this allocator: see [`Repetition::collect_in`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FromAlloc<A>(pub(in crate::next) A);

/// A container that a function makes: see [`Repetition::collect_with`].
#[derive(Clone, Copy)]
pub struct MadeBy<F>(F);

impl<F> fmt::Debug for MadeBy<F> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("MadeBy(..)")
  }
}

/// How a `K` is made when a run of a list begins: [`FromContext`], [`FromAlloc`] or [`MadeBy`].
pub trait Make<'inp, C: Context<'inp>, K> {
  /// Makes one, or stops the parse: there may be no memory for it.
  fn make(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, K, C>;
}

impl<'inp, C, K> Make<'inp, C, K> for FromContext
where
  C: Context<'inp>,
  K: NewIn<C::Alloc>,
{
  #[inline(always)]
  fn make(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, K, C> {
    Ok(K::new_in(inp.alloc()))
  }
}

impl<'inp, C, K, A> Make<'inp, C, K> for FromAlloc<A>
where
  C: Context<'inp>,
  K: NewIn<A>,
  A: Clone,
{
  #[inline(always)]
  fn make(&mut self, _: &mut Input<'inp, C>) -> PResult<'inp, K, C> {
    Ok(K::new_in(self.0.clone()))
  }
}

impl<'inp, C, K, F> Make<'inp, C, K> for MadeBy<F>
where
  C: Context<'inp>,
  F: FnMut(&mut Input<'inp, C>) -> PResult<'inp, K, C>,
{
  #[inline(always)]
  fn make(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, K, C> {
    (self.0)(inp)
  }
}

/// A repetition that fills a container which stays the caller's: see
/// [`Repetition::collect_into`].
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
  /// `repetition` into a `K` that is made with the context's allocator.
  #[inline(always)]
  pub const fn new(repetition: R) -> Self {
    Self::made(repetition, FromContext)
  }
}

impl<R, K, A> Collect<R, K, FromAlloc<A>> {
  /// `repetition` into a `K` that is made with `alloc`.
  #[inline(always)]
  pub const fn new_in(repetition: R, alloc: A) -> Self {
    Self::made(repetition, FromAlloc(alloc))
  }
}

impl<R, K, F> Collect<R, K, MadeBy<F>> {
  /// `repetition` into what `make` gives when a run begins.
  #[inline(always)]
  pub const fn with<'inp, C>(repetition: R, make: F) -> Self
  where
    C: Context<'inp>,
    F: FnMut(&mut Input<'inp, C>) -> PResult<'inp, K, C>,
  {
    Self::made(repetition, MadeBy(make))
  }
}

impl<R, K, M> Collect<R, K, M> {
  #[inline(always)]
  const fn made(repetition: R, make: M) -> Self {
    Self {
      repetition,
      make,
      _container: PhantomData,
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
}

impl<R: Clone, K, M: Clone> Clone for Collect<R, K, M> {
  #[inline]
  fn clone(&self) -> Self {
    Self::made(self.repetition.clone(), self.make.clone())
  }
}

impl<R: Copy, K, M: Copy> Copy for Collect<R, K, M> {}

impl<R: fmt::Debug, K, M: fmt::Debug> fmt::Debug for Collect<R, K, M> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Collect")
      .field("repetition", &self.repetition)
      .field("make", &self.make)
      .finish()
  }
}

impl<'inp, C, R, K, M> ParseInput<'inp, C> for Collect<R, K, M>
where
  C: Context<'inp>,
  R: Accumulate<'inp, C, K>,
  M: Make<'inp, C, K>,
{
  type Output = K;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, K, C> {
    let mut container = self.make.make(inp)?;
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
