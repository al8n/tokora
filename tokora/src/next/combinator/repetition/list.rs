//! The lists that a grammar writes most often, each in one call.

use super::*;
use crate::{
  next::{
    combinator::{AnyName, ident},
    input::Text,
  },
  types::IdentList,
};
#[cfg(any(feature = "std", feature = "alloc"))]
use {
  crate::next::{
    alloc::DefaultAlloc,
    combinator::{UntilHead, WhileHead, until_head, while_head},
  },
  std::vec::Vec,
};

/// What [`list()`] makes.
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
pub type List<P, F, O, A = DefaultAlloc> =
  Collect<Repetition<P, Adjacent, Unbounded, Refuse, Refuse, While<UntilHead<F>>>, Vec<O, A>>;

/// What [`separated1()`] makes.
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
pub type Separated1<P, Sep, F, O, A = DefaultAlloc> =
  Collect<Repetition<P, By<Sep>, AtLeast, Allow, Refuse, While<WhileHead<F>>>, Vec<O, A>>;

/// `item`s one behind the other, until `until` accepts the next token, which stays, or the source
/// ends. None at all is fine.
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
#[inline]
pub fn list<'inp, C, P, F>(item: P, until: F) -> List<P, F, P::Output, C::Alloc>
where
  C: Context<'inp>,
  P: ParseInput<'inp, C>,
  F: FnMut(&Tok<'inp, C>) -> bool,
{
  item.repeated_while(until_head(until)).collect()
}

/// One or more `item`s with a `Sep` between two of them, as long as `peek` accepts the token that an
/// item begins with: `separated1::<Comma, _, _, _>(ident(), |token| token.is_identifier())`.
///
/// A `Sep` before the first is taken and counts as nothing. One behind the last is an error, and so
/// is no item at all.
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
#[inline]
pub fn separated1<'inp, Sep, C, P, F>(
  item: P,
  peek: F,
) -> Separated1<P, Sep, F, P::Output, C::Alloc>
where
  C: Context<'inp>,
  P: ParseInput<'inp, C>,
  F: FnMut(&Tok<'inp, C>) -> bool,
{
  item
    .separated_while(while_head(peek))
    .allow_leading()
    .at_least(1)
    .collect()
}

/// See [`try_ident_list()`].
#[derive(Debug)]
pub struct IdentLists<Sep, C, K>(Collect<Repetition<AnyName<C>, By<Sep>>, K>);

impl<Sep, C, K> Clone for IdentLists<Sep, C, K> {
  #[inline]
  fn clone(&self) -> Self {
    *self
  }
}

impl<Sep, C, K> Copy for IdentLists<Sep, C, K> {}

/// Names with a `Sep` between two of them, with the place of the whole: `a.b.c`.
///
/// It takes as many as there are, also none, and does not decline.
#[inline]
pub const fn try_ident_list<Sep, C, K>() -> IdentLists<Sep, C, K> {
  IdentLists(Repetition::new(ident(), Declines).collect())
}

impl<'inp, C, Sep, K> TryParseInput<'inp, C> for IdentLists<Sep, C, K>
where
  C: Context<'inp>,
  Collect<Repetition<AnyName<C>, By<Sep>>, K>: ParseInput<'inp, C, Output = K>,
{
  type Output = IdentList<Text<'inp, C>, Sp<'inp, C>, K, C::Lang>;

  #[inline]
  fn try_parse_input(
    &mut self,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, ParseAttempt<Self::Output>, C> {
    let start = inp.begins_at()?;
    let names = self.0.parse_input(inp)?;
    Ok(ParseAttempt::Accept(IdentList::new(
      inp.since(start),
      names,
    )))
  }
}
