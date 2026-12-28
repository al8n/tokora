//! The rules of a repetition, each as a type.
//!
//! What a rule can find wrong stands in the `where` clause of its own impl. So a grammar whose list
//! has no maximum never has to say how it reports one element too many.
//!
//! The rules are those of this page: the loop rests on what each of them does, so their traits are
//! sealed, and what the loop asks of a rule is not shown in the docs.

use core::marker::PhantomData;

use hybrid_arraydeque::{ArrayDeque, ArraySize};

use super::*;
use crate::{
  combinator::peek::{Action, Decide},
  error::{FullContainer, MissingSyntax, MissingToken, TooFew, TooMany, UnexpectedToken},
  problem::{
    self, Edge, FullContainerOf, MissingElementOf, MissingSeparatorOf, Position, TooFewOf,
    TooManyOf, UnexpectedSeparatorOf,
  },
};

mod sealed {
  use super::*;

  pub trait Rule {}

  impl Rule for Unbounded {}
  impl Rule for AtLeast {}
  impl Rule for AtMost {}
  impl Rule for Bounded {}
  impl Rule for Refuse {}
  impl Rule for Allow {}
  impl Rule for Require {}
  impl Rule for Adjacent {}
  impl<Sep> Rule for By<Sep> {}
  impl Rule for Declines {}
  impl<D> Rule for While<D> {}
  impl Rule for Bare {}
  impl<D> Rule for Within<D> {}
  impl Rule for Limited {}
  impl Rule for Allocated {}
  impl Rule for Endless {}
}
use sealed::Rule;

// ── how many ───────────────────────────────────────────────────────────────────────────────────

/// How many elements there may be: [`Unbounded`], [`AtLeast`], [`AtMost`] or [`Bounded`]. The trait is
/// sealed.
#[diagnostic::on_unimplemented(
  message = "the error of `{C}` does not cover what `{Self}` finds wrong",
  note = "`AtLeast` needs `From<TooFewOf<'_, C>>`, `AtMost` needs `From<TooManyOf<'_, C>>`, and `Bounded` needs both"
)]
pub trait Count<'inp, C: Context<'inp>>: Rule {
  /// Another element was parsed, behind `n` others. It is not in the container yet.
  #[doc(hidden)]
  #[inline(always)]
  fn element(
    &self,
    n: usize,
    start: &Offset<'inp, C>,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, (), C> {
    let _ = (n, start, inp);
    Ok(())
  }

  /// These were all.
  #[doc(hidden)]
  #[inline(always)]
  fn end(
    &self,
    n: usize,
    start: &Offset<'inp, C>,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, (), C> {
    let _ = (n, start, inp);
    Ok(())
  }
}

/// How many elements a rule of how many asks for and allows: what a built [`Repetition`] says of
/// itself. The trait is sealed.
pub trait Bounds: Rule {
  /// Fewer are an error.
  #[inline(always)]
  fn minimum(&self) -> usize {
    0
  }

  /// More are an error. `None` is any number.
  #[inline(always)]
  fn maximum(&self) -> Option<usize> {
    None
  }
}

impl Bounds for Unbounded {}

impl Bounds for AtLeast {
  #[inline(always)]
  fn minimum(&self) -> usize {
    self.0
  }
}

impl Bounds for AtMost {
  #[inline(always)]
  fn maximum(&self) -> Option<usize> {
    Some(self.0)
  }
}

impl Bounds for Bounded {
  #[inline(always)]
  fn minimum(&self) -> usize {
    self.0.0
  }

  #[inline(always)]
  fn maximum(&self) -> Option<usize> {
    Some(self.1.0)
  }
}

/// Any number of elements, also none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Unbounded;

/// At least so many elements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AtLeast(pub(super) usize);

/// At most so many elements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AtMost(pub(super) usize);

/// At least so many elements, and at most so many.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Bounded(AtLeast, AtMost);

impl Bounded {
  /// # Panics
  ///
  /// If no number of elements is right.
  #[inline(always)]
  pub(super) const fn new(min: AtLeast, max: AtMost) -> Self {
    assert!(
      min.0 <= max.0,
      "a repetition with a minimum above its maximum: no list is right"
    );
    Self(min, max)
  }
}

impl<'inp, C: Context<'inp>> Count<'inp, C> for Unbounded {}

impl<'inp, C> Count<'inp, C> for AtLeast
where
  C: Context<'inp>,
  C::Error: From<TooFewOf<'inp, C>>,
{
  #[inline(always)]
  fn end(
    &self,
    n: usize,
    start: &Offset<'inp, C>,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, (), C> {
    if n >= self.0 {
      return Ok(());
    }
    let span = inp.since(start.clone());
    inp.problem::<TooFewOf<'inp, C>>(span.clone(), TooFew::of(span, n, self.0))
  }
}

impl<'inp, C> Count<'inp, C> for AtMost
where
  C: Context<'inp>,
  C::Error: From<TooManyOf<'inp, C>>,
{
  /// The first one too many is told, and no other.
  #[inline(always)]
  fn element(
    &self,
    n: usize,
    start: &Offset<'inp, C>,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, (), C> {
    if n != self.0 {
      return Ok(());
    }
    let span = inp.since(start.clone());
    inp.problem::<TooManyOf<'inp, C>>(span.clone(), TooMany::of(span, n + 1, n))
  }
}

impl<'inp, C> Count<'inp, C> for Bounded
where
  C: Context<'inp>,
  AtLeast: Count<'inp, C>,
  AtMost: Count<'inp, C>,
{
  #[inline(always)]
  fn element(
    &self,
    n: usize,
    start: &Offset<'inp, C>,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, (), C> {
    self.1.element(n, start, inp)
  }

  #[inline(always)]
  fn end(
    &self,
    n: usize,
    start: &Offset<'inp, C>,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, (), C> {
    self.0.end(n, start, inp)
  }
}

// ── a separator at an end of the list ──────────────────────────────────────────────────────────

/// What a rule needs of a separator to speak of it.
#[derive(Debug, Clone, Copy)]
pub struct Called<K> {
  /// How it is called in an error.
  pub name: fn() -> CowStr,
  /// The kind of its token.
  pub kind: fn() -> K,
}

#[inline(always)]
const fn called<'inp, C, Sep>() -> Called<Kind<'inp, C>>
where
  C: Context<'inp>,
  Sep: Punct<'inp, Tok<'inp, C>>,
{
  Called {
    name: Sep::name,
    kind: Sep::kind,
  }
}

/// Whether a separator stands at the end `At` of a list, which is [`Leading`](problem::Leading) or
/// [`Trailing`](problem::Trailing): [`Refuse`], [`Allow`] or [`Require`]. The trait is sealed.
#[diagnostic::on_unimplemented(
  message = "the error of `{C}` does not cover what `{Self}` finds wrong with a separator",
  note = "`Refuse` needs `From<UnexpectedSeparatorOf<'_, C, {At}>>`, and `Require` needs `From<MissingSeparatorOf<'_, C, {At}>>`"
)]
pub trait AtEdge<'inp, C: Context<'inp>, At: Edge>: Rule {
  /// Does it ask for the token of a separator that stands there?
  #[doc(hidden)]
  const REFUSES: bool = false;

  /// Does it tell that none stands there?
  #[doc(hidden)]
  const REQUIRES: bool = false;

  /// A separator stands there.
  #[doc(hidden)]
  #[inline(always)]
  fn stands(
    called: Called<Kind<'inp, C>>,
    separator: Mark<'inp, C>,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, (), C> {
    let _ = (called, separator, inp);
    Ok(())
  }

  /// None stands there, and `at` is where it would.
  #[doc(hidden)]
  #[inline(always)]
  fn is_missing(
    called: Called<Kind<'inp, C>>,
    at: Offset<'inp, C>,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, (), C> {
    let _ = (called, at, inp);
    Ok(())
  }
}

/// A separator there is one too many.
pub enum Refuse {}

/// A separator may stand there.
pub enum Allow {}

/// A separator has to stand there, if there is an element.
pub enum Require {}

impl<'inp, C, At> AtEdge<'inp, C, At> for Refuse
where
  C: Context<'inp>,
  C::Error: From<UnexpectedSeparatorOf<'inp, C, At>>,
  At: Edge,
{
  const REFUSES: bool = true;

  #[inline(always)]
  fn stands(
    called: Called<Kind<'inp, C>>,
    separator: Mark<'inp, C>,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, (), C> {
    let token = UnexpectedToken::of(separator.span.clone()).maybe_found(separator.data);
    inp.problem(
      separator.span,
      UnexpectedSeparatorOf::<C, At>::new((called.name)(), token),
    )
  }
}

impl<'inp, C: Context<'inp>, At: Edge> AtEdge<'inp, C, At> for Allow {}

impl<'inp, C, At> AtEdge<'inp, C, At> for Require
where
  C: Context<'inp>,
  C::Error: From<MissingSeparatorOf<'inp, C, At>>,
  At: Edge,
{
  const REQUIRES: bool = true;

  #[inline(always)]
  fn is_missing(
    called: Called<Kind<'inp, C>>,
    at: Offset<'inp, C>,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, (), C> {
    missing::<C, At>(called, at, inp)
  }
}

/// Tells that a separator is missing.
#[inline]
fn missing<'inp, C, At>(
  called: Called<Kind<'inp, C>>,
  at: Offset<'inp, C>,
  inp: &mut Input<'inp, C>,
) -> PResult<'inp, (), C>
where
  C: Context<'inp>,
  C::Error: From<MissingSeparatorOf<'inp, C, At>>,
  At: Position,
{
  let span = LexerOf::<'inp, C>::span(inp.source(), at.clone(), at.clone());
  let token = MissingToken::expected_one(at, (called.kind)());
  inp.problem(
    span,
    MissingSeparatorOf::<C, At>::new((called.name)(), token),
  )
}

// ── between two elements ───────────────────────────────────────────────────────────────────────

/// What stands between two elements: nothing, [`Adjacent`], or a separator, [`By<Sep>`](By).
///
/// `L` and `T` are the rules for a separator before the first element and behind the last, and `K` is
/// the container, which may want to see separators. The trait is sealed.
pub trait Separation<'inp, C: Context<'inp>, L, T, K>: Rule {
  /// Is there a separator at all?
  #[doc(hidden)]
  const SEPARATES: bool;

  /// What stood in front of the next element.
  #[doc(hidden)]
  type Row;

  /// Nothing yet.
  #[doc(hidden)]
  fn begin() -> Self::Row;

  /// Is this the separator's kind?
  #[doc(hidden)]
  fn is(kind: Kind<'inp, C>) -> bool;

  /// Takes the separator at the head.
  #[doc(hidden)]
  fn separator(
    row: &mut Self::Row,
    kind: Kind<'inp, C>,
    into: &mut K,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, (), C>;

  /// Which separator would an element lack here in front of it?
  #[doc(hidden)]
  fn lacks(row: &Self::Row) -> Option<Lack>;

  /// Tells that separator. The element begins at `at`.
  #[doc(hidden)]
  fn tell(lack: Lack, at: Offset<'inp, C>, inp: &mut Input<'inp, C>) -> PResult<'inp, (), C>;

  /// An element was here.
  #[doc(hidden)]
  fn found(row: &mut Self::Row);

  /// Nothing comes any more. The last element or separator ends at `at`.
  #[doc(hidden)]
  fn end(row: Self::Row, at: Offset<'inp, C>, inp: &mut Input<'inp, C>) -> PResult<'inp, (), C>;
}

/// A separator that is not there.
#[derive(Debug, Clone, Copy)]
pub enum Lack {
  /// Before the first element.
  Leading,
  /// Between two of them.
  Between,
}

/// One element directly behind the other.
pub enum Adjacent {}

/// A separator `Sep` between two elements.
pub struct By<Sep>(PhantomData<fn(Sep)>);

impl<'inp, C: Context<'inp>, L, T, K> Separation<'inp, C, L, T, K> for Adjacent {
  const SEPARATES: bool = false;

  type Row = ();

  #[inline(always)]
  fn begin() {}

  #[inline(always)]
  fn is(_: Kind<'inp, C>) -> bool {
    false
  }

  #[inline(always)]
  fn separator(
    (): &mut (),
    _: Kind<'inp, C>,
    _: &mut K,
    _: &mut Input<'inp, C>,
  ) -> PResult<'inp, (), C> {
    Ok(())
  }

  #[inline(always)]
  fn lacks((): &()) -> Option<Lack> {
    None
  }

  #[inline(always)]
  fn tell(_: Lack, _: Offset<'inp, C>, _: &mut Input<'inp, C>) -> PResult<'inp, (), C> {
    Ok(())
  }

  #[inline(always)]
  fn found((): &mut ()) {}

  #[inline(always)]
  fn end((): (), _: Offset<'inp, C>, _: &mut Input<'inp, C>) -> PResult<'inp, (), C> {
    Ok(())
  }
}

/// A separator that was taken: its span, and its token where somebody asks for it.
pub type Mark<'inp, C> = Spanned<Option<Tok<'inp, C>>, Sp<'inp, C>>;

/// What stands in front of the next element of a list with separators.
#[derive(Debug)]
pub enum Row<M> {
  /// Nothing: it is the first.
  Nothing,
  /// Another element, and no separator behind it.
  Element,
  /// A separator, and nothing before that one.
  Leading(M),
  /// A separator behind an element, or behind another separator.
  Separator(M),
}

impl<'inp, C, Sep, L, T, K> Separation<'inp, C, L, T, K> for By<Sep>
where
  C: Context<'inp>,
  C::Error: From<MissingElementOf<'inp, C>> + From<MissingSeparatorOf<'inp, C>>,
  Sep: Punct<'inp, Tok<'inp, C>>,
  L: AtEdge<'inp, C, problem::Leading>,
  T: AtEdge<'inp, C, problem::Trailing>,
  K: SeparatorHandler<'inp, C>,
{
  const SEPARATES: bool = true;

  type Row = Row<Mark<'inp, C>>;

  #[inline(always)]
  fn begin() -> Self::Row {
    Row::Nothing
  }

  #[inline(always)]
  fn is(kind: Kind<'inp, C>) -> bool {
    Sep::eval(&kind)
  }

  #[inline(always)]
  fn separator(
    row: &mut Self::Row,
    kind: Kind<'inp, C>,
    into: &mut K,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, (), C> {
    let first = matches!(row, Row::Nothing);
    let mark = if T::REFUSES || K::OBSERVES_SEPARATORS || first && L::REFUSES {
      let token = inp.take_token(kind);
      Spanned::new(token.span, Some(token.data))
    } else {
      Spanned::new(inp.take(), None)
    };
    match row {
      Row::Element => {}
      Row::Nothing => L::stands(called::<C, Sep>(), mark.clone(), inp)?,
      Row::Leading(_) | Row::Separator(_) => {
        no_element::<C>(mark.span.start_ref().clone(), inp)?;
      }
    }
    if K::OBSERVES_SEPARATORS
      && let Some(token) = &mark.data
    {
      into.observe_separator(Spanned::new(&mark.span, token));
    }
    *row = match row {
      Row::Nothing => Row::Leading(mark),
      _ => Row::Separator(mark),
    };
    Ok(())
  }

  #[inline(always)]
  fn lacks(row: &Self::Row) -> Option<Lack> {
    match row {
      Row::Nothing if L::REQUIRES => Some(Lack::Leading),
      Row::Element => Some(Lack::Between),
      _ => None,
    }
  }

  #[cold]
  fn tell(lack: Lack, at: Offset<'inp, C>, inp: &mut Input<'inp, C>) -> PResult<'inp, (), C> {
    match lack {
      Lack::Leading => L::is_missing(called::<C, Sep>(), at, inp),
      Lack::Between => missing::<C, problem::Between>(called::<C, Sep>(), at, inp),
    }
  }

  #[inline(always)]
  fn found(row: &mut Self::Row) {
    *row = Row::Element;
  }

  #[inline(always)]
  fn end(row: Self::Row, at: Offset<'inp, C>, inp: &mut Input<'inp, C>) -> PResult<'inp, (), C> {
    match row {
      Row::Nothing => Ok(()),
      Row::Element => T::is_missing(called::<C, Sep>(), at, inp),
      Row::Separator(mark) => T::stands(called::<C, Sep>(), mark, inp),
      // Where none may lead, this one was told already.
      Row::Leading(_) if L::REFUSES => Ok(()),
      Row::Leading(_) => no_element::<C>(at, inp),
    }
  }
}

/// Tells that a separator has no element beside it.
#[cold]
fn no_element<'inp, C>(at: Offset<'inp, C>, inp: &mut Input<'inp, C>) -> PResult<'inp, (), C>
where
  C: Context<'inp>,
  C::Error: From<MissingElementOf<'inp, C>>,
{
  let span = LexerOf::<'inp, C>::span(inp.source(), at.clone(), at.clone());
  inp.problem::<MissingElementOf<'inp, C>>(span, MissingSyntax::of(at))
}

// ── the elements ───────────────────────────────────────────────────────────────────────────────

/// Who says whether another element comes: the element's own parser, [`Declines`], or a look in
/// front of it, [`While<D>`](While). The trait is sealed.
pub trait Elements<'inp, C: Context<'inp>, P>: Rule {
  /// What an element is.
  type Output;

  /// Is it known before an element that there is one?
  ///
  /// If it is, the error of an element ends the repetition. If it is not, the error of one that is
  /// broken goes to the emitter: if that goes on, so does the repetition, behind what the element has
  /// taken.
  #[doc(hidden)]
  const DECIDES: bool;

  /// Does another element come? Where it is not known before, `true`.
  #[doc(hidden)]
  fn goes_on(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, bool, C>;

  /// The next element.
  #[doc(hidden)]
  fn element(
    &mut self,
    parser: &mut P,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, ParseAttempt<Self::Output>, C>;
}

/// The repetition ends where its element declines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Declines;

/// The repetition ends where a look says so. See [`Decide`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct While<D>(pub(crate) D);

impl<'inp, C, P> Elements<'inp, C, P> for Declines
where
  C: Context<'inp>,
  P: TryParseInput<'inp, C>,
{
  type Output = P::Output;

  const DECIDES: bool = false;

  #[inline(always)]
  fn goes_on(&mut self, _: &mut Input<'inp, C>) -> PResult<'inp, bool, C> {
    Ok(true)
  }

  #[inline(always)]
  fn element(
    &mut self,
    parser: &mut P,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, ParseAttempt<P::Output>, C> {
    parser.try_parse_input(inp)
  }
}

impl<'inp, C, P, D> Elements<'inp, C, P> for While<D>
where
  C: Context<'inp>,
  P: ParseInput<'inp, C>,
  D: Decide<'inp, C>,
{
  type Output = P::Output;

  const DECIDES: bool = true;

  #[inline(always)]
  fn goes_on(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, bool, C> {
    let action = self.0.decide(inp)?;
    Ok(matches!(action, Action::Continue))
  }

  #[inline(always)]
  fn element(
    &mut self,
    parser: &mut P,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, ParseAttempt<P::Output>, C> {
    parser.parse_input(inp).map(ParseAttempt::Accept)
  }
}

// ── around the whole ───────────────────────────────────────────────────────────────────────────

/// What encloses a repetition: nothing, [`Bare`], or a pair of marks, [`Within<D>`](Within). The trait
/// is sealed.
pub trait Enclosure<'inp, C: Context<'inp>, K>: Rule {
  /// The opening mark.
  #[doc(hidden)]
  type Open;

  /// Takes the opening mark.
  #[doc(hidden)]
  fn open(into: &mut K, inp: &mut Input<'inp, C>) -> PResult<'inp, Self::Open, C>;

  /// Is this the kind of the closing mark?
  #[doc(hidden)]
  fn closes(kind: Kind<'inp, C>) -> bool;

  /// Takes the closing mark.
  #[doc(hidden)]
  fn close(open: Self::Open, into: &mut K, inp: &mut Input<'inp, C>) -> PResult<'inp, (), C>;
}

/// Nothing encloses the repetition.
pub enum Bare {}

/// The marks of pair `D` enclose the repetition.
pub struct Within<D>(PhantomData<fn(D)>);

impl<'inp, C: Context<'inp>, K> Enclosure<'inp, C, K> for Bare {
  type Open = ();

  #[inline(always)]
  fn open(_: &mut K, _: &mut Input<'inp, C>) -> PResult<'inp, (), C> {
    Ok(())
  }

  #[inline(always)]
  fn closes(_: Kind<'inp, C>) -> bool {
    false
  }

  #[inline(always)]
  fn close((): (), _: &mut K, _: &mut Input<'inp, C>) -> PResult<'inp, (), C> {
    Ok(())
  }
}

impl<'inp, C, D, K> Enclosure<'inp, C, K> for Within<D>
where
  C: Context<'inp>,
  C::Error:
    From<UnexpectedTokenOf<'inp, C>> + From<UnexpectedEndOf<'inp, C>> + From<UnclosedOf<'inp, C>>,
  D: Pair<'inp, Tok<'inp, C>>,
  K: DelimiterHandler<'inp, C>,
{
  type Open = Opening<'inp, C>;

  #[inline(always)]
  fn open(into: &mut K, inp: &mut Input<'inp, C>) -> PResult<'inp, Self::Open, C> {
    if let Some(kind) = inp.at_if(D::is_open)? {
      return mark(kind, K::on_open_delimiter, into, inp).map(Opening::There);
    }
    if inp.is_end()? {
      return Err(inp.unexpected(D::Open::kind()));
    }
    unexpected_mark(D::unexpected_open_token, inp)?;
    Ok(Opening::Missing(inp.mark_head()?))
  }

  #[inline(always)]
  fn closes(kind: Kind<'inp, C>) -> bool {
    D::is_close(&kind)
  }

  #[inline(always)]
  fn close(open: Self::Open, into: &mut K, inp: &mut Input<'inp, C>) -> PResult<'inp, (), C> {
    if let Some(kind) = inp.at_if(D::is_close)? {
      return mark(kind, K::on_close_delimiter, into, inp).map(drop);
    }
    match open {
      // The token that stood for the opening mark still stands there, and was told then.
      Opening::Missing(head) if inp.is_same_head(&head) => Ok(()),
      _ if !inp.is_end()? => unexpected_mark(D::unexpected_close_token, inp),
      Opening::There(open) => {
        let problem = Unclosed::of(open.clone(), D::KIND, D::name());
        inp.problem::<UnclosedOf<'inp, C>>(open, problem)
      }
      Opening::Missing(_) => Ok(()),
    }
  }
}

/// An opening mark.
#[derive(Debug)]
pub enum Opening<'inp, C: Context<'inp>> {
  /// It was taken.
  There(Sp<'inp, C>),
  /// Another token stood there, and the emitter went on.
  Missing(HeadMark<Offset<'inp, C>>),
}

/// Takes the mark at the head, and shows it to a container that wants to see it.
#[inline(always)]
fn mark<'inp, C, K>(
  kind: Kind<'inp, C>,
  show: fn(&mut K, Spanned<Tok<'inp, C>, Sp<'inp, C>>),
  into: &mut K,
  inp: &mut Input<'inp, C>,
) -> PResult<'inp, Sp<'inp, C>, C>
where
  C: Context<'inp>,
  K: DelimiterHandler<'inp, C>,
{
  if !K::OBSERVES_DELIMITERS {
    return Ok(inp.take());
  }
  let token = inp.take_token(kind);
  let span = token.span.clone();
  show(into, token);
  Ok(span)
}

/// Another token stands where a mark is wanted. It stays.
#[cold]
#[inline(never)]
fn unexpected_mark<'inp, C>(
  error: fn(Spanned<Tok<'inp, C>, Sp<'inp, C>>) -> UnexpectedTokenOf<'inp, C>,
  inp: &mut Input<'inp, C>,
) -> PResult<'inp, (), C>
where
  C: Context<'inp>,
  C::Error: From<UnexpectedTokenOf<'inp, C>>,
{
  let found = inp.peek_head_map(|token| Spanned::new(token.span.clone(), token.data.clone()))?;
  let Some(found) = found else { return Ok(()) };
  inp.problem::<UnexpectedTokenOf<'inp, C>>(found.span.clone(), error(found))
}

// ── where the elements go ──────────────────────────────────────────────────────────────────────

/// Whether a container wants to see the separators of a list with separators.
///
/// The ready-made ones do not. One of one's own says which: with `OBSERVES_SEPARATORS = false` it is
/// shown none, no token is made for it, and its [`on_separator`](Self::on_separator) is empty.
pub trait SeparatorHandler<'inp, C: Context<'inp>> {
  /// Does it look at them?
  const OBSERVES_SEPARATORS: bool;

  /// A separator was taken.
  fn on_separator(&mut self, separator: Spanned<Tok<'inp, C>, Sp<'inp, C>>);

  /// A separator was taken, shown by reference. This is what a repetition calls. It gives
  /// [`on_separator`](Self::on_separator) a copy; one that only reads the separator overrides it,
  /// and no copy is made.
  #[inline(always)]
  fn observe_separator(&mut self, separator: Spanned<&Tok<'inp, C>, &Sp<'inp, C>>) {
    self.on_separator(Spanned::new(separator.span.clone(), separator.data.clone()));
  }
}

/// Whether a container wants to see the marks which enclose a repetition.
///
/// The ready-made ones do not. One of one's own says which, as with a [`SeparatorHandler`].
pub trait DelimiterHandler<'inp, C: Context<'inp>> {
  /// Does it look at them?
  const OBSERVES_DELIMITERS: bool;

  /// The opening mark was taken.
  fn on_open_delimiter(&mut self, open: Spanned<Tok<'inp, C>, Sp<'inp, C>>);

  /// The closing mark was taken.
  fn on_close_delimiter(&mut self, close: Spanned<Tok<'inp, C>, Sp<'inp, C>>);
}

/// Whether a container can be full, and what it means.
///
/// | `Room` | a push that is refused |
/// |---|---|
/// | [`Limited`] | is an error of the text, [`FullContainerOf`], which the grammar's error has to cover |
/// | [`Allocated`] | is the end of the memory: the parse stops with [`Halt::Memory`](crate::Halt::Memory) |
/// | [`Endless`] | does not happen, as where nothing is kept |
///
/// A container that grows is `Allocated`, also if it ends the program when it gets no memory, as most do
/// that know no allocator: the numbers of its elements end somewhere, too.
pub trait Capacity {
  /// [`Limited`], [`Allocated`] or [`Endless`].
  type Room;
}

/// There is an end to the room: see [`Capacity`].
pub enum Limited {}

/// There is always room for another element: see [`Capacity`].
pub enum Endless {}

/// There is room for another element as long as there is memory: see [`Capacity`]. A container that
/// asks its allocator and hands the element back when it gets nothing stops the parse with
/// [`Halt::Memory`](crate::Halt::Memory).
pub enum Allocated {}

/// What happens when a container has no room for an element. The trait is sealed.
#[diagnostic::on_unimplemented(
  message = "the error of `{C}` does not cover a container that is full",
  note = "it needs `From<FullContainerOf<'_, C>>`, or a container without an end such as `Vec`"
)]
pub trait Room<'inp, C: Context<'inp>>: Rule {
  /// The container refused element `n`, counted from one.
  #[doc(hidden)]
  fn is_full(
    n: usize,
    capacity: usize,
    start: &Offset<'inp, C>,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, (), C>;
}

impl<'inp, C> Room<'inp, C> for Limited
where
  C: Context<'inp>,
  C::Error: From<FullContainerOf<'inp, C>>,
{
  #[cold]
  fn is_full(
    n: usize,
    capacity: usize,
    start: &Offset<'inp, C>,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, (), C> {
    let span = inp.since(start.clone());
    let problem = FullContainer::of(span.clone(), n, capacity);
    inp.problem::<FullContainerOf<'inp, C>>(span, problem)
  }
}

impl<'inp, C: Context<'inp>> Room<'inp, C> for Allocated {
  #[cold]
  fn is_full(
    _: usize,
    _: usize,
    _: &Offset<'inp, C>,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, (), C> {
    Err(inp.out_of_memory())
  }
}

impl<'inp, C: Context<'inp>> Room<'inp, C> for Endless {
  #[cold]
  fn is_full(
    n: usize,
    capacity: usize,
    _: &Offset<'inp, C>,
    _: &mut Input<'inp, C>,
  ) -> PResult<'inp, (), C> {
    panic!("a container that is `Endless` refused element {n}, and holds {capacity}")
  }
}

macro_rules! sees_no_marks {
  ($([$($generics:tt)*] $ty:ty $(where [$($bound:tt)+])?: $room:ident;)+) => {$(
    impl<'inp, C: Context<'inp>, $($generics)*> SeparatorHandler<'inp, C> for $ty $(where $($bound)+)? {
      const OBSERVES_SEPARATORS: bool = false;

      #[inline(always)]
      fn on_separator(&mut self, _: Spanned<Tok<'inp, C>, Sp<'inp, C>>) {}
    }

    impl<'inp, C: Context<'inp>, $($generics)*> DelimiterHandler<'inp, C> for $ty $(where $($bound)+)? {
      const OBSERVES_DELIMITERS: bool = false;

      #[inline(always)]
      fn on_open_delimiter(&mut self, _: Spanned<Tok<'inp, C>, Sp<'inp, C>>) {}

      #[inline(always)]
      fn on_close_delimiter(&mut self, _: Spanned<Tok<'inp, C>, Sp<'inp, C>>) {}
    }

    impl<$($generics)*> Capacity for $ty $(where $($bound)+)? {
      type Room = $room;
    }
  )+};
}

sees_no_marks! {
  [] (): Endless;
  [O] PhantomData<O>: Endless;
  [O] crate::utils::Ignored<O>: Endless;
  [O] Option<O>: Limited;
  [O, N] ArrayDeque<O, N> where [N: ArraySize]: Limited;
}

#[cfg(any(feature = "std", feature = "alloc"))]
sees_no_marks! {
  [O, A: core::alloc::Allocator] std::vec::Vec<O, A>: Allocated;
  [O] std::collections::VecDeque<O>: Allocated;
}

#[cfg(any(feature = "packvec_0_2", feature = "packvec_0_3"))]
macro_rules! packvec_sees_no_marks {
  ($packvec:ident) => {
    sees_no_marks! {
      [O, S: $packvec::SharedSize, A: $packvec::Allocator] $packvec::VecMut<O, S, A>: Allocated;
    }
  };
}

#[cfg(feature = "packvec_0_2")]
packvec_sees_no_marks!(packvec_0_2);

#[cfg(feature = "packvec_0_3")]
packvec_sees_no_marks!(packvec_0_3);

#[cfg(feature = "heapless_0_9")]
sees_no_marks! {
  [O, N: heapless_0_9::LenType, const LEN: usize] heapless_0_9::Vec<O, LEN, N>: Limited;
  [O, const LEN: usize] heapless_0_9::Deque<O, LEN>: Limited;
}

#[cfg(feature = "tinyvec_1")]
sees_no_marks! {
  [O] tinyvec_1::SliceVec<'_, O>: Limited;
  [A: tinyvec_1::Array] tinyvec_1::ArrayVec<A>: Limited;
}

#[cfg(all(feature = "tinyvec_1", any(feature = "std", feature = "alloc")))]
sees_no_marks! {
  [A: tinyvec_1::Array] tinyvec_1::TinyVec<A>: Allocated;
}

#[cfg(all(feature = "smallvec_1", any(feature = "std", feature = "alloc")))]
sees_no_marks! {
  [A: smallvec_1::Array] smallvec_1::SmallVec<A>: Allocated;
}

impl<'inp, C, K> SeparatorHandler<'inp, C> for &mut K
where
  C: Context<'inp>,
  K: SeparatorHandler<'inp, C>,
{
  const OBSERVES_SEPARATORS: bool = K::OBSERVES_SEPARATORS;

  #[inline(always)]
  fn on_separator(&mut self, separator: Spanned<Tok<'inp, C>, Sp<'inp, C>>) {
    (**self).on_separator(separator);
  }

  #[inline(always)]
  fn observe_separator(&mut self, separator: Spanned<&Tok<'inp, C>, &Sp<'inp, C>>) {
    (**self).observe_separator(separator);
  }
}

impl<'inp, C, K> DelimiterHandler<'inp, C> for &mut K
where
  C: Context<'inp>,
  K: DelimiterHandler<'inp, C>,
{
  const OBSERVES_DELIMITERS: bool = K::OBSERVES_DELIMITERS;

  #[inline(always)]
  fn on_open_delimiter(&mut self, open: Spanned<Tok<'inp, C>, Sp<'inp, C>>) {
    (**self).on_open_delimiter(open);
  }

  #[inline(always)]
  fn on_close_delimiter(&mut self, close: Spanned<Tok<'inp, C>, Sp<'inp, C>>) {
    (**self).on_close_delimiter(close);
  }
}

impl<K: Capacity> Capacity for &mut K {
  type Room = K::Room;
}
