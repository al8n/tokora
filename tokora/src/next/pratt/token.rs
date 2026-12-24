//! Expressions whose tokens say what they are, folded into one token.

use super::{flat::chain, *};
use crate::{
  error::{UnexpectedEoLhs, UnexpectedEoRhs},
  next::{
    input::LexerOf,
    lexer::Lexer,
    problem::{NonAssociativeChainOf, UnexpectedEndOfLhsOf, UnexpectedEndOfRhsOf},
  },
  pratt::PrattFloor,
};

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
      Spanned<PrattInfix<Tok<'inp, C>, Tok<'inp, C>, Tok<'inp, C>>, Sp<'inp, C>>,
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
    _: PrattTable<Expr, Power>,
    mut prefix: Prefix,
    mut infix: Infix,
    mut postfix: Postfix,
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
      Spanned<PrattInfix<Tok<'inp, C>, Tok<'inp, C>, Tok<'inp, C>>, Sp<'inp, C>>,
      &mut Self,
    ) -> PResult<'inp, Spelled<'inp, C>, C>,
    Postfix:
      FnMut(Spelled<'inp, C>, Spelled<'inp, C>, &mut Self) -> PResult<'inp, Spelled<'inp, C>, C>,
  {
    let floor = PrattFloor::Inclusive(min_precedence);
    self.pratt_in(&floor, &mut prefix, &mut infix, &mut postfix)
  }

  fn pratt_in<Expr: ?Sized, Power, Prefix, Infix, Postfix>(
    &mut self,
    floor: &PrattFloor<Power>,
    prefix: &mut Prefix,
    infix: &mut Infix,
    postfix: &mut Postfix,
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
      Spanned<PrattInfix<Tok<'inp, C>, Tok<'inp, C>, Tok<'inp, C>>, Sp<'inp, C>>,
      &mut Self,
    ) -> PResult<'inp, Spelled<'inp, C>, C>,
    Postfix:
      FnMut(Spelled<'inp, C>, Spelled<'inp, C>, &mut Self) -> PResult<'inp, Spelled<'inp, C>, C>,
  {
    self.descend(|inp| {
      crate::native_stack::maybe_grow(|| {
        let Some(kind) = inp.peek()? else {
          return Ok(None);
        };
        let (term, power) = inp.show(kind, |token| term::<_, Expr, Power>(token.data))?;
        let mut expression = match term {
          Term::Operand => inp.take_token(kind)?,
          Term::Prefix => {
            let operator = inp.take_token(kind)?;
            let below = PrattFloor::Inclusive(power);
            match inp.pratt_in(&below, prefix, infix, postfix)? {
              Some(operand) => prefix(operator, operand, inp)?,
              None => {
                let at = inp.offset();
                let problem = UnexpectedEoLhs::eolhs_of(at.clone());
                inp.problem::<UnexpectedEndOfLhsOf<'inp, C>>(empty(inp, at), problem)?;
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
          let (sign, power) = inp.show(kind, |token| sign::<_, Expr, Power>(token.data))?;
          let below = match sign {
            Sign::End | Sign::Trivia => return Ok(Some(expression)),
            _ if !floor.admits(&power) => return Ok(Some(expression)),
            Sign::Postfix => {
              let operator = inp.take_token(kind)?;
              expression = postfix(expression, operator, inp)?;
              continue;
            }
            _ if neither.as_ref() == Some(&power) => return Err(chain(inp)),
            Sign::Adjacent => {
              no_right(inp)?;
              return Ok(Some(expression));
            }
            Sign::Right => PrattFloor::Inclusive(power),
            Sign::Left | Sign::Neither => PrattFloor::Exclusive(power),
          };
          let operator = inp.take_token(kind)?;
          let Some(right) = inp.pratt_in(&below, prefix, infix, postfix)? else {
            no_right(inp)?;
            return Ok(Some(expression));
          };
          let operator = Spanned::new(operator.span, sign.infix(operator.data));
          expression = infix(expression, right, operator, inp)?;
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
