//! Looks that decide: whether a parser runs, whether a loop goes on, and which parser it is.

use super::*;
use crate::{
  error::{TokenHint, UnexpectedEot, UnexpectedToken},
  next::{
    input::{Ahead, Kind, Tok},
    parse::{Branch, ParseChoice, ParseTokenChoice},
    problem::{UnexpectedEndOf, UnexpectedTokenOf},
  },
  span::Spanned,
  utils::Expected,
};

pub use crate::parse::Action;

/// Whether something goes on, decided by a look as far as it takes. It takes no token.
///
/// A closure from `&mut Ahead<'_, 'inp, C>` to [`Action`] is one, and so are [`while_kind`],
/// [`while_head`], [`until`] and [`until_head`], which look at the next token alone.
pub trait Decide<'inp, C: Context<'inp>> {
  /// Looks, and says.
  fn decide(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Action, C>;
}

impl<'inp, C, F> Decide<'inp, C> for F
where
  C: Context<'inp>,
  F: FnMut(&mut Ahead<'_, 'inp, C>) -> PResult<'inp, Action, C>,
{
  #[inline(always)]
  fn decide(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Action, C> {
    self(&mut inp.ahead())
  }
}

#[inline(always)]
const fn go_on(yes: bool) -> Action {
  if yes { Action::Continue } else { Action::Stop }
}

/// See [`while_kind`].
#[derive(Debug, Clone, Copy)]
pub struct WhileKind<K>(K);

/// See [`until`].
#[derive(Debug, Clone, Copy)]
pub struct Until<K>(K);

/// See [`while_head`].
#[derive(Debug, Clone, Copy)]
pub struct WhileHead<F>(F);

/// See [`until_head`].
#[derive(Debug, Clone, Copy)]
pub struct UntilHead<F>(F);

/// As long as the next token is of this kind.
#[inline]
pub const fn while_kind<K>(kind: K) -> WhileKind<K> {
  WhileKind(kind)
}

/// As long as there is a next token and it is not of this kind.
#[inline]
pub const fn until<K>(kind: K) -> Until<K> {
  Until(kind)
}

/// As long as there is a next token and `pred` accepts it.
#[inline]
pub const fn while_head<F>(pred: F) -> WhileHead<F> {
  WhileHead(pred)
}

/// As long as there is a next token and `pred` does not accept it.
#[inline]
pub const fn until_head<F>(pred: F) -> UntilHead<F> {
  UntilHead(pred)
}

impl<'inp, C: Context<'inp>> Decide<'inp, C> for WhileKind<Kind<'inp, C>> {
  #[inline(always)]
  fn decide(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Action, C> {
    inp.at(self.0).map(go_on)
  }
}

impl<'inp, C: Context<'inp>> Decide<'inp, C> for Until<Kind<'inp, C>> {
  #[inline(always)]
  fn decide(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Action, C> {
    let head = inp.peek()?;
    Ok(go_on(head.is_some_and(|kind| kind != self.0)))
  }
}

impl<'inp, C, F> Decide<'inp, C> for WhileHead<F>
where
  C: Context<'inp>,
  F: FnMut(&Tok<'inp, C>) -> bool,
{
  #[inline(always)]
  fn decide(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Action, C> {
    inp.head_satisfies(&mut self.0).map(go_on)
  }
}

impl<'inp, C, F> Decide<'inp, C> for UntilHead<F>
where
  C: Context<'inp>,
  F: FnMut(&Tok<'inp, C>) -> bool,
{
  #[inline(always)]
  fn decide(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Action, C> {
    let stop = inp.peek_head_map(|token| (self.0)(token.data))?;
    Ok(go_on(stop == Some(false)))
  }
}

// ── before one parser ──────────────────────────────────────────────────────────────────────────

/// See [`ParseInput::peek_then`] and [`ParseInput::peek_then_try`].
#[derive(Debug, Clone, Copy)]
pub struct PeekThen<P, F> {
  pub(in crate::next) parser: P,
  pub(in crate::next) look: F,
}

impl<'inp, C, P, F> ParseInput<'inp, C> for PeekThen<P, F>
where
  C: Context<'inp>,
  P: ParseInput<'inp, C>,
  F: FnMut(&mut Ahead<'_, 'inp, C>) -> PResult<'inp, (), C>,
{
  type Output = P::Output;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, P::Output, C> {
    (self.look)(&mut inp.ahead())?;
    self.parser.parse_input(inp)
  }
}

impl<'inp, C, P, F> TryParseInput<'inp, C> for PeekThen<P, F>
where
  C: Context<'inp>,
  P: ParseInput<'inp, C>,
  F: Decide<'inp, C>,
{
  type Output = P::Output;

  #[inline]
  fn try_parse_input(
    &mut self,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, ParseAttempt<P::Output>, C> {
    // At the end there is nothing to decide about.
    if inp.is_end()? {
      return Ok(ParseAttempt::Decline);
    }
    match self.look.decide(inp)? {
      Action::Continue => self.parser.parse_input(inp).map(ParseAttempt::Accept),
      Action::Stop => Ok(ParseAttempt::Decline),
    }
  }
}

// ── one of several ─────────────────────────────────────────────────────────────────────────────

/// One of several parsers, which a look ahead picks: see [`ParseChoice::peek_then_choice`].
#[derive(Debug, Clone, Copy)]
pub struct PeekThenChoice<P, F> {
  pub(in crate::next) choices: P,
  pub(in crate::next) pick: F,
}

impl<'inp, C, P, F> ParseInput<'inp, C> for PeekThenChoice<P, F>
where
  C: Context<'inp>,
  P: ParseChoice<'inp, C>,
  F: FnMut(&mut Ahead<'_, 'inp, C>) -> PResult<'inp, P::Id, C>,
{
  type Output = P::Output;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, P::Output, C> {
    let id = (self.pick)(&mut inp.ahead())?;
    self.choices.parse_choice(inp, &id)
  }
}

impl<'inp, C, P, F> TryParseInput<'inp, C> for PeekThenChoice<P, F>
where
  C: Context<'inp>,
  P: ParseChoice<'inp, C>,
  F: FnMut(&mut Ahead<'_, 'inp, C>) -> PResult<'inp, Option<P::Id>, C>,
{
  type Output = P::Output;

  #[inline]
  fn try_parse_input(
    &mut self,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, ParseAttempt<P::Output>, C> {
    let id = (self.pick)(&mut inp.ahead())?;
    self.choices.try_parse_choice(inp, id.as_ref())
  }
}

/// One of several parsers, which the next token's kind picks: see
/// [`ParseChoice::dispatch_on_kind`].
#[derive(Debug, Clone, Copy)]
pub struct DispatchOnKind<P, K: 'static> {
  pub(in crate::next) choices: P,
  pub(in crate::next) table: &'static [K],
}

/// One of several parsers, which the next token's kind picks, and which is handed that token: see
/// [`ParseTokenChoice::fused_dispatch_on_kind`].
#[derive(Debug, Clone, Copy)]
pub struct FusedDispatchOnKind<P, K: 'static> {
  pub(in crate::next) choices: P,
  pub(in crate::next) table: &'static [K],
}

/// Which branch the next token's kind picks. The token stays.
#[inline(always)]
fn branch<'inp, C: Context<'inp>, const N: usize>(
  inp: &mut Input<'inp, C>,
  table: &[Kind<'inp, C>],
) -> PResult<'inp, Option<(Branch<N>, Kind<'inp, C>)>, C> {
  debug_assert!(
    table.len() <= N + 1,
    "a table with more kinds than there are parsers"
  );
  let Some(kind) = inp.peek()? else {
    return Ok(None);
  };
  let place = table.iter().position(|wanted| *wanted == kind);
  let place = place.filter(|place| *place <= N);
  Ok(place.map(|place| (Branch::from_index(place), kind)))
}

/// The error for a head that no kind of the table is.
#[cold]
#[inline(never)]
fn missed<'inp, C>(inp: &mut Input<'inp, C>, table: &'static [Kind<'inp, C>]) -> FailureOf<'inp, C>
where
  C: Context<'inp>,
  C::Error: From<UnexpectedTokenOf<'inp, C>> + From<UnexpectedEndOf<'inp, C>>,
{
  let found = inp.peek_head_map(|token| Spanned::new(token.span.clone(), token.data.clone()));
  match found {
    Ok(Some(found)) => {
      let token = UnexpectedToken::expected_one_of(found.span, table).with_found(found.data);
      Failure::new::<UnexpectedTokenOf<'inp, C>>(token)
    }
    Ok(None) => {
      let (at, expected) = (inp.end_of_source(), Expected::one_of(table));
      let end = UnexpectedEot::maybe_expected_of(at, None, TokenHint, Some(expected));
      Failure::new::<UnexpectedEndOf<'inp, C>>(end)
    }
    Err(failure) => failure,
  }
}

impl<'inp, C, P, const N: usize> ParseInput<'inp, C> for DispatchOnKind<P, Kind<'inp, C>>
where
  C: Context<'inp>,
  C::Error: From<UnexpectedTokenOf<'inp, C>> + From<UnexpectedEndOf<'inp, C>>,
  P: ParseChoice<'inp, C, Id = Branch<N>>,
{
  type Output = P::Output;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, P::Output, C> {
    match branch(inp, self.table)? {
      Some((id, _)) => self.choices.parse_choice(inp, &id),
      None => Err(missed(inp, self.table)),
    }
  }
}

impl<'inp, C, P, const N: usize> TryParseInput<'inp, C> for DispatchOnKind<P, Kind<'inp, C>>
where
  C: Context<'inp>,
  P: ParseChoice<'inp, C, Id = Branch<N>>,
{
  type Output = P::Output;

  #[inline]
  fn try_parse_input(
    &mut self,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, ParseAttempt<P::Output>, C> {
    let id = branch(inp, self.table)?.map(|(id, _)| id);
    self.choices.try_parse_choice(inp, id.as_ref())
  }
}

impl<'inp, C, P, const N: usize> ParseInput<'inp, C> for FusedDispatchOnKind<P, Kind<'inp, C>>
where
  C: Context<'inp>,
  C::Error: From<UnexpectedTokenOf<'inp, C>> + From<UnexpectedEndOf<'inp, C>>,
  P: ParseTokenChoice<'inp, C, Id = Branch<N>>,
{
  type Output = P::Output;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, P::Output, C> {
    match branch(inp, self.table)? {
      Some((id, kind)) => {
        let head = inp.take_token(kind)?;
        self.choices.parse_token_choice(inp, &id, head)
      }
      None => Err(missed(inp, self.table)),
    }
  }
}

impl<'inp, C, P, const N: usize> TryParseInput<'inp, C> for FusedDispatchOnKind<P, Kind<'inp, C>>
where
  C: Context<'inp>,
  P: ParseTokenChoice<'inp, C, Id = Branch<N>>,
{
  type Output = P::Output;

  #[inline]
  fn try_parse_input(
    &mut self,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, ParseAttempt<P::Output>, C> {
    match branch(inp, self.table)? {
      Some((id, kind)) => {
        let head = inp.take_token(kind)?;
        let out = self.choices.parse_token_choice(inp, &id, head)?;
        Ok(ParseAttempt::Accept(out))
      }
      None => Ok(ParseAttempt::Decline),
    }
  }
}
