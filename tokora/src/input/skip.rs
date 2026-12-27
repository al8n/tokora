//! Passing over tokens: while they fit, until a place to go on at, and into a value.

use super::*;
use crate::{
  error::UnexpectedToken,
  input::{Balance, DelimClass, Hole},
  problem::UnexpectedTokenOf,
  utils::Expected,
};

/// A search for a place to go on at came to the end of the source and found none.
///
/// It says how far that was. A caller that remembers it does not search the same text once more for
/// the same thing: a grammar that recovers in each of many nested parts would do so in each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Missed<O = usize> {
  /// The end of the source, up to which there is no such place.
  pub scanned_to: O,
}

/// A search for a place to go on at: what was found there, or how far there was none.
type Found<'inp, T, C> = PResult<'inp, Result<T, Missed<Offset<'inp, C>>>, C>;

type Shown<'a, 'inp, C> = Spanned<&'a Tok<'inp, C>, &'a Sp<'inp, C>>;
type Spelled<'inp, C> = Spanned<Tok<'inp, C>, Sp<'inp, C>>;

/// # Passing over tokens
impl<'inp, C: Context<'inp>> Input<'inp, C> {
  /// Takes tokens while `pred` accepts them, and says how many.
  #[inline]
  pub fn skip_while<P>(&mut self, mut pred: P) -> PResult<'inp, usize, C>
  where
    P: FnMut(Shown<'_, 'inp, C>) -> bool,
  {
    let mut n = 0;
    while let Some(kind) = self.peek()? {
      if !self.show(kind, &mut pred) {
        break;
      }
      self.take();
      n += 1;
    }
    Ok(n)
  }

  /// Takes tokens until `stop` accepts the next one, which stays, and gives its kind.
  ///
  /// Each token that is taken is told as an unexpected one, with what `expected` says.
  ///
  /// - The end of the source comes first: `Err(Missed)`, and all tokens up to it are taken.
  /// - The emitter ends the parse with a token: that token is taken.
  /// - The source ends too early, and more may come: nothing is taken and nothing told.
  pub fn sync_to<P, X>(&mut self, mut stop: P, mut expected: X) -> Found<'inp, Kind<'inp, C>, C>
  where
    P: FnMut(Shown<'_, 'inp, C>) -> bool,
    X: FnMut() -> Option<Expected<'inp, Kind<'inp, C>>>,
    C::Error: From<UnexpectedTokenOf<'inp, C>>,
  {
    if self.is_final() {
      return self.skip_told(&mut stop, &mut expected);
    }
    let mut branch = self.begin();
    let out = branch.skip_told(&mut stop, &mut expected);
    if !is_incomplete(&out) {
      branch.commit();
    }
    out
  }

  /// Takes tokens until `stop` accepts one, and gives that one, taken.
  ///
  /// Each token before it is told as an unexpected one, with what `expected` says.
  ///
  /// - The end of the source comes first: `Err(Missed)`. Nothing is taken and nothing told: a text
  ///   without such a token is the caller's to deal with.
  /// - The emitter ends the parse with a token: that token is taken.
  /// - The source ends too early, and more may come: nothing is taken and nothing told.
  pub fn sync_through<P, X>(
    &mut self,
    mut stop: P,
    mut expected: X,
  ) -> Found<'inp, Spelled<'inp, C>, C>
  where
    P: FnMut(Shown<'_, 'inp, C>) -> bool,
    X: FnMut() -> Option<Expected<'inp, Kind<'inp, C>>>,
    C::Error: From<UnexpectedTokenOf<'inp, C>>,
  {
    let mut branch = self.begin();
    let out = match branch.skip_told(&mut stop, &mut expected) {
      Ok(Ok(kind)) => Ok(Ok(branch.take_token(kind))),
      Ok(Err(missed)) => return Ok(Err(missed)),
      Err(failure) => Err(failure),
    };
    if !is_incomplete(&out) {
      branch.commit();
    }
    out
  }

  /// Takes tokens until `stop` accepts the next one outside of all pairs, which stays, and gives the
  /// region that was passed over.
  ///
  /// `classifier` says which kinds open and close a pair. A token is asked about in this order:
  ///
  /// - outside of all pairs `stop` comes first, so a `}` that ends a block is a place to go on at,
  ///   and no closing one;
  /// - else the token is taken, an opening one goes in, and a closing one goes out. A closing one too
  ///   many does nothing, and which pair it closes is not checked: in a broken text they need not
  ///   match.
  ///
  /// The tokens are not told one by one: the emitter hears of the region, through
  /// [`skipped`](Emitter::skipped), if there is a token in it.
  ///
  /// - The end of the source comes first: `Err(Missed)`. Nothing is taken and nothing told.
  /// - The source ends too early, and more may come: nothing is taken and nothing told.
  pub fn sync_balanced<D, P>(
    &mut self,
    mut classifier: D,
    mut stop: P,
  ) -> Found<'inp, Hole<Sp<'inp, C>>, C>
  where
    D: DelimClass<Kind<'inp, C>>,
    P: FnMut(Shown<'_, 'inp, C>) -> bool,
  {
    self.sync_balanced_from(&mut classifier, &mut stop, true)
  }

  /// [`sync_balanced`](Self::sync_balanced). If the next token `may_stop`, `stop` is asked about it, too;
  /// else it is passed over as any other.
  pub(crate) fn sync_balanced_from<D, P>(
    &mut self,
    classifier: &mut D,
    stop: &mut P,
    may_stop: bool,
  ) -> Found<'inp, Hole<Sp<'inp, C>>, C>
  where
    D: DelimClass<Kind<'inp, C>>,
    P: FnMut(Shown<'_, 'inp, C>) -> bool,
  {
    let mut branch = self.begin();
    let out = match branch.skip_balanced(classifier, stop, may_stop) {
      Ok(Err(missed)) => return Ok(Err(missed)),
      out => out,
    };
    if !is_incomplete(&out) {
      branch.commit();
    }
    out
  }

  fn missed(&self) -> Missed<Offset<'inp, C>> {
    Missed {
      scanned_to: self.start.clone(),
    }
  }

  fn skip_told<P, X>(&mut self, stop: &mut P, expected: &mut X) -> Found<'inp, Kind<'inp, C>, C>
  where
    P: FnMut(Shown<'_, 'inp, C>) -> bool,
    X: FnMut() -> Option<Expected<'inp, Kind<'inp, C>>>,
    C::Error: From<UnexpectedTokenOf<'inp, C>>,
  {
    while let Some(kind) = self.peek()? {
      if self.show(kind, &mut *stop) {
        return Ok(Ok(kind));
      }
      let expected = expected();
      let token = self.take_token(kind);
      let unexpected = UnexpectedToken::maybe_expected_of(token.span.clone(), expected);
      self.problem::<UnexpectedTokenOf<'inp, C>>(token.span, unexpected.with_found(token.data))?;
    }
    Ok(Err(self.missed()))
  }

  fn skip_balanced<D, P>(
    &mut self,
    classifier: &mut D,
    stop: &mut P,
    may_stop: bool,
  ) -> Found<'inp, Hole<Sp<'inp, C>>, C>
  where
    D: DelimClass<Kind<'inp, C>>,
    P: FnMut(Shown<'_, 'inp, C>) -> bool,
  {
    let start = self.begins_at()?;
    let (mut depth, mut tokens) = (0_usize, 0);
    while let Some(kind) = self.peek()? {
      if depth == 0 && (may_stop || tokens != 0) && self.show(kind, &mut *stop) {
        let hole = Hole::new(self.since(start), tokens);
        if tokens != 0 {
          self.skipped(hole.span_ref().clone(), tokens)?;
        }
        return Ok(Ok(hole));
      }
      match classifier.classify(&kind) {
        Balance::Open(_) => depth += 1,
        Balance::Close(_) => depth = depth.saturating_sub(1),
        Balance::Neutral => {}
      }
      self.take();
      tokens += 1;
    }
    Ok(Err(self.missed()))
  }
}

/// The source ended, and more may come: the whole of it is done again then.
fn is_incomplete<T, E, O>(out: &Result<T, Failure<E, O>>) -> bool {
  matches!(out, Err(Failure::Halt(halt)) if halt.is_incomplete())
}

/// # Tokens into a value
impl<'inp, C: Context<'inp>> Input<'inp, C> {
  /// Takes tokens while `pred` accepts them, and folds them from the left.
  #[inline]
  pub fn fold<O, P, I, F>(&mut self, mut pred: P, init: I, mut f: F) -> PResult<'inp, O, C>
  where
    P: FnMut(Shown<'_, 'inp, C>) -> bool,
    I: FnOnce() -> O,
    F: FnMut(O, Spelled<'inp, C>) -> O,
  {
    let mut out = init();
    while let Some(token) = self.try_expect(&mut pred)? {
      out = f(out, token);
    }
    Ok(out)
  }

  /// Takes at most `n` tokens, and folds them from the left.
  #[inline]
  pub fn foldn<O, I, F>(&mut self, init: I, mut f: F, n: usize) -> PResult<'inp, O, C>
  where
    I: FnOnce() -> O,
    F: FnMut(O, Spelled<'inp, C>) -> O,
  {
    let mut out = init();
    for _ in 0..n {
      let Some(token) = self.next()? else { break };
      out = f(out, token);
    }
    Ok(out)
  }

  /// Takes tokens while `pred` accepts them, at most `N`, and folds them from the right.
  pub fn foldr_within<const N: usize, O, P, I, F>(
    &mut self,
    mut pred: P,
    init: I,
    f: F,
  ) -> PResult<'inp, O, C>
  where
    P: FnMut(Shown<'_, 'inp, C>) -> bool,
    I: FnOnce() -> O,
    F: FnMut(O, Spelled<'inp, C>) -> O,
  {
    let out = init();
    let mut tokens = [const { None }; N];
    for slot in &mut tokens {
      *slot = self.try_expect(&mut pred)?;
      if slot.is_none() {
        break;
      }
    }
    Ok(tokens.into_iter().flatten().rfold(out, f))
  }

  /// Takes at most `n` tokens, and folds them from the right. The [context's allocator](Context::Alloc)
  /// keeps them until then.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  pub fn foldrn<O, I, F>(&mut self, init: I, f: F, n: usize) -> PResult<'inp, O, C>
  where
    I: FnOnce() -> O,
    F: FnMut(O, Spelled<'inp, C>) -> O,
  {
    let out = init();
    // `n` may be `usize::MAX`, so nothing is reserved.
    let mut tokens = std::vec::Vec::new_in(self.alloc());
    while tokens.len() < n
      && let Some(token) = self.next()?
    {
      self.push_into(&mut tokens, token)?;
    }
    Ok(tokens.into_iter().rfold(out, f))
  }
}
