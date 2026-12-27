//! Expressions whose tokens say what they are, folded into one token.

use super::{flat::chain, *};
use crate::{
  error::{UnexpectedEoLhs, UnexpectedEoRhs},
  input::{HeadMark, LexerOf},
  lexer::Lexer,
  pratt::PrattFloor,
  problem::{NonAssociativeChainOf, UnexpectedEndOfLhsOf, UnexpectedEndOfRhsOf},
};

/// How an expression of tokens becomes one token: see [`Input::pratt_by`].
///
/// Three functions are one: `(prefix, infix, postfix)`, as [`Input::pratt`] takes them. A type of
/// one's own can have what its folds share as fields.
pub trait PrattFoldTokens<'inp, C: Context<'inp>> {
  /// A prefix operator and its operand.
  fn fold_prefix(
    &mut self,
    operator: Spelled<'inp, C>,
    operand: Spelled<'inp, C>,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, Spelled<'inp, C>, C>;

  /// An operator between its operands. It says how it associates.
  fn fold_infix(
    &mut self,
    left: Spelled<'inp, C>,
    right: Spelled<'inp, C>,
    operator: SpelledSides<'inp, C>,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, Spelled<'inp, C>, C>;

  /// An operand and a postfix operator.
  fn fold_postfix(
    &mut self,
    operand: Spelled<'inp, C>,
    operator: Spelled<'inp, C>,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, Spelled<'inp, C>, C>;
}

/// The token of an infix operator, by how it associates, with its span.
pub type SpelledSides<'inp, C> =
  Spanned<PrattInfix<Tok<'inp, C>, Tok<'inp, C>, Tok<'inp, C>>, Sp<'inp, C>>;

impl<'inp, C, Prefix, Infix, Postfix> PrattFoldTokens<'inp, C> for (Prefix, Infix, Postfix)
where
  C: Context<'inp>,
  Prefix: FnMut(
    Spelled<'inp, C>,
    Spelled<'inp, C>,
    &mut Input<'inp, C>,
  ) -> PResult<'inp, Spelled<'inp, C>, C>,
  Infix: FnMut(
    Spelled<'inp, C>,
    Spelled<'inp, C>,
    SpelledSides<'inp, C>,
    &mut Input<'inp, C>,
  ) -> PResult<'inp, Spelled<'inp, C>, C>,
  Postfix: FnMut(
    Spelled<'inp, C>,
    Spelled<'inp, C>,
    &mut Input<'inp, C>,
  ) -> PResult<'inp, Spelled<'inp, C>, C>,
{
  #[inline(always)]
  fn fold_prefix(
    &mut self,
    operator: Spelled<'inp, C>,
    operand: Spelled<'inp, C>,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, Spelled<'inp, C>, C> {
    (self.0)(operator, operand, inp)
  }

  #[inline(always)]
  fn fold_infix(
    &mut self,
    left: Spelled<'inp, C>,
    right: Spelled<'inp, C>,
    operator: SpelledSides<'inp, C>,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, Spelled<'inp, C>, C> {
    (self.1)(left, right, operator, inp)
  }

  #[inline(always)]
  fn fold_postfix(
    &mut self,
    operand: Spelled<'inp, C>,
    operator: Spelled<'inp, C>,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, Spelled<'inp, C>, C> {
    (self.2)(operand, operator, inp)
  }
}

/// # Expressions
#[cfg_attr(docsrs, doc(cfg(feature = "pratt")))]
impl<'inp, C: Context<'inp>> Input<'inp, C> {
  /// Folds an expression into one token, by what `table` says of each. `None` if the next token is
  /// neither an operand nor a prefix operator; it stays.
  ///
  /// The folds are functions:
  ///
  /// - `prefix(operator, operand, inp)`,
  /// - `infix(left, right, operator, inp)`, where the operator says how it associates,
  /// - `postfix(operand, operator, inp)`.
  ///
  /// An operator without an operand is told as [`UnexpectedEoLhs`] or [`UnexpectedEoRhs`]. If the
  /// emitter goes on, a prefix operator stands alone, and an infix one is dropped.
  ///
  /// A trivia token ends the expression, as every other one that the table says nothing of. [`flat()`],
  /// [`PrattTable::lhs`] and [`PrattTable::rhs`] take trivia.
  #[inline]
  pub fn pratt<Expr: ?Sized, Power, Prefix, Infix, Postfix>(
    &mut self,
    table: PrattTable<Expr, Power>,
    prefix: Prefix,
    infix: Infix,
    postfix: Postfix,
  ) -> PResult<'inp, Option<Spelled<'inp, C>>, C>
  where
    C::Error: From<UnexpectedEndOfLhsOf<'inp, C>>
      + From<UnexpectedEndOfRhsOf<'inp, C>>
      + From<NonAssociativeChainOf<'inp, C>>,
    Tok<'inp, C>: PrattToken<'inp, Expr, Power>,
    Power: PrattPower,
    Prefix:
      FnMut(Spelled<'inp, C>, Spelled<'inp, C>, &mut Self) -> PResult<'inp, Spelled<'inp, C>, C>,
    Infix: FnMut(
      Spelled<'inp, C>,
      Spelled<'inp, C>,
      SpelledSides<'inp, C>,
      &mut Self,
    ) -> PResult<'inp, Spelled<'inp, C>, C>,
    Postfix:
      FnMut(Spelled<'inp, C>, Spelled<'inp, C>, &mut Self) -> PResult<'inp, Spelled<'inp, C>, C>,
  {
    self.pratt_with_min_precedence(table, prefix, infix, postfix, Power::default())
  }

  /// [`pratt`](Self::pratt) that ends in front of an operator which binds more weakly than
  /// `min_precedence`.
  #[inline]
  pub fn pratt_with_min_precedence<Expr: ?Sized, Power, Prefix, Infix, Postfix>(
    &mut self,
    table: PrattTable<Expr, Power>,
    prefix: Prefix,
    infix: Infix,
    postfix: Postfix,
    min_precedence: Power,
  ) -> PResult<'inp, Option<Spelled<'inp, C>>, C>
  where
    C::Error: From<UnexpectedEndOfLhsOf<'inp, C>>
      + From<UnexpectedEndOfRhsOf<'inp, C>>
      + From<NonAssociativeChainOf<'inp, C>>,
    Tok<'inp, C>: PrattToken<'inp, Expr, Power>,
    Power: PrattPower,
    Prefix:
      FnMut(Spelled<'inp, C>, Spelled<'inp, C>, &mut Self) -> PResult<'inp, Spelled<'inp, C>, C>,
    Infix: FnMut(
      Spelled<'inp, C>,
      Spelled<'inp, C>,
      SpelledSides<'inp, C>,
      &mut Self,
    ) -> PResult<'inp, Spelled<'inp, C>, C>,
    Postfix:
      FnMut(Spelled<'inp, C>, Spelled<'inp, C>, &mut Self) -> PResult<'inp, Spelled<'inp, C>, C>,
  {
    self.pratt_by(table, &mut (prefix, infix, postfix), min_precedence)
  }

  /// [`pratt_with_min_precedence`](Self::pratt_with_min_precedence) with the three folds as one type.
  /// It is lent, so what it keeps can be read when the expression has ended.
  #[inline]
  pub fn pratt_by<Expr: ?Sized, Power, Folds>(
    &mut self,
    _: PrattTable<Expr, Power>,
    folds: &mut Folds,
    min_precedence: Power,
  ) -> PResult<'inp, Option<Spelled<'inp, C>>, C>
  where
    C::Error: From<UnexpectedEndOfLhsOf<'inp, C>>
      + From<UnexpectedEndOfRhsOf<'inp, C>>
      + From<NonAssociativeChainOf<'inp, C>>,
    Tok<'inp, C>: PrattToken<'inp, Expr, Power>,
    Power: PrattPower,
    Folds: PrattFoldTokens<'inp, C>,
  {
    self.pratt_in::<Expr, Power, Folds>(&PrattFloor::Inclusive(min_precedence), folds, &mut None)
  }

  /// `told` is the head of which a frame has told that something is missing in front of it. The frames
  /// around it have the same head before them, and tell nothing more.
  fn pratt_in<Expr: ?Sized, Power, Folds>(
    &mut self,
    floor: &PrattFloor<Power>,
    folds: &mut Folds,
    told: &mut Option<HeadMark<Offset<'inp, C>>>,
  ) -> PResult<'inp, Option<Spelled<'inp, C>>, C>
  where
    C::Error: From<UnexpectedEndOfLhsOf<'inp, C>>
      + From<UnexpectedEndOfRhsOf<'inp, C>>
      + From<NonAssociativeChainOf<'inp, C>>,
    Tok<'inp, C>: PrattToken<'inp, Expr, Power>,
    Power: PrattPower,
    Folds: PrattFoldTokens<'inp, C>,
  {
    self.descend(|inp| {
      crate::native_stack::maybe_grow(|| {
        let Some(kind) = inp.peek()? else {
          return Ok(None);
        };
        let (term, power) = inp.show(kind, |token| term::<_, Expr, Power>(token.data));
        let mut expression = match term {
          Term::Operand => inp.take_token(kind),
          Term::Prefix => {
            let operator = inp.take_token(kind);
            let below = PrattFloor::Inclusive(power);
            match inp.pratt_in::<Expr, Power, Folds>(&below, folds, told)? {
              Some(operand) => folds.fold_prefix(operator, operand, inp)?,
              None => {
                let at = inp.offset();
                let problem = UnexpectedEoLhs::eolhs_of(at.clone());
                inp.problem::<UnexpectedEndOfLhsOf<'inp, C>>(empty(inp, at), problem)?;
                *told = Some(inp.mark_head()?);
                return Ok(Some(operator));
              }
            }
          }
          Term::Trivia | Term::Other => return Ok(None),
        };
        // The precedence of the last operator, if it does not associate.
        let mut neither: Option<Power> = None;
        loop {
          let Some(kind) = inp.peek()? else {
            return Ok(Some(expression));
          };
          let (sign, power) = inp.show(kind, |token| sign::<_, Expr, Power>(token.data));
          let below = match sign {
            Sign::End | Sign::Trivia => return Ok(Some(expression)),
            _ if !floor.admits(&power) => return Ok(Some(expression)),
            Sign::Postfix => {
              let operator = inp.take_token(kind);
              expression = folds.fold_postfix(expression, operator, inp)?;
              continue;
            }
            _ if neither.as_ref() == Some(&power) => return Err(chain(inp)),
            Sign::Adjacent => {
              if !matches!(told, Some(head) if inp.is_same_head(head)) {
                no_right(inp)?;
                *told = Some(inp.mark_head()?);
              }
              return Ok(Some(expression));
            }
            Sign::Right => PrattFloor::Inclusive(power),
            Sign::Left | Sign::Neither => PrattFloor::Exclusive(power),
          };
          let operator = inp.take_token(kind);
          let Some(right) = inp.pratt_in::<Expr, Power, Folds>(&below, folds, told)? else {
            no_right(inp)?;
            *told = Some(inp.mark_head()?);
            return Ok(Some(expression));
          };
          let operator = Spanned::new(operator.span, sign.infix(operator.data));
          expression = folds.fold_infix(expression, right, operator, inp)?;
          neither = match below {
            PrattFloor::Exclusive(power) if sign == Sign::Neither => Some(power),
            _ => None,
          };
        }
      })
    })
  }
}

/// The span of nothing at `at`.
#[inline]
fn empty<'inp, C: Context<'inp>>(inp: &Input<'inp, C>, at: Offset<'inp, C>) -> Sp<'inp, C> {
  LexerOf::<'inp, C>::span(inp.source(), at.clone(), at)
}

/// Tells that an operator has nothing on its right.
#[cold]
fn no_right<'inp, C>(inp: &mut Input<'inp, C>) -> PResult<'inp, (), C>
where
  C: Context<'inp>,
  C::Error: From<UnexpectedEndOfRhsOf<'inp, C>>,
{
  let at = inp.offset();
  let problem = UnexpectedEoRhs::eorhs_of(at.clone());
  inp.problem::<UnexpectedEndOfRhsOf<'inp, C>>(empty(inp, at), problem)
}
