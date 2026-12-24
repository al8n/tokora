//! Expressions whose tokens say what they are, folded into one token.

use super::{table::associated, *};
use crate::{
  error::{NonAssociativeChain, UnexpectedEoLhs, UnexpectedEoRhs},
  next::{
    input::LexerOf,
    lexer::Lexer,
    problem::{NonAssociativeChainOf, UnexpectedEndOfLhsOf, UnexpectedEndOfRhsOf},
  },
  pratt::PrattFloor,
};

/// What stands behind an operand and binds tightly enough.
enum Behind<Power> {
  Postfix,
  Infix(PrattInfix<(), (), ()>, Power),
}

/// What ends the operators behind an operand.
enum Ending {
  Here,
  Chain,
  Adjacent,
}

/// # Expressions
#[cfg_attr(docsrs, doc(cfg(feature = "pratt")))]
impl<'inp, C: Context<'inp>> Input<'inp, C> {
  /// Folds an expression into one token, by what each token says of itself as [`PrattToken`]. `None`
  /// if the next token is neither an operand nor a prefix operator; it stays.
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
  pub fn pratt<Expr, Power, Prefix, Infix, Postfix>(
    &mut self,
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
    self.pratt_with_min_precedence(prefix, infix, postfix, Power::default())
  }

  /// [`pratt`](Self::pratt) that ends in front of an operator which binds more weakly than
  /// `min_precedence`.
  #[inline]
  pub fn pratt_with_min_precedence<Expr, Power, Prefix, Infix, Postfix>(
    &mut self,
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

  fn pratt_in<Expr, Power, Prefix, Infix, Postfix>(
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
        let Some((what, token)) = inp.try_expect_map(|token| token.data.try_pratt_lhs())? else {
          return Ok(None);
        };
        let mut expression = match what {
          PrattLHS::Operand(()) => token,
          PrattLHS::Prefix(power) => {
            let below = PrattFloor::Inclusive(power.into_precedence());
            match inp.pratt_in(&below, prefix, infix, postfix)? {
              Some(operand) => prefix(token, operand, inp)?,
              None => {
                let at = inp.offset();
                let problem = UnexpectedEoLhs::eolhs_of(at.clone());
                inp.problem::<UnexpectedEndOfLhsOf<'inp, C>>(empty(inp, at), problem)?;
                return Ok(Some(token));
              }
            }
          }
        };
        // The precedence of the last operator, if it does not associate.
        let mut neither: Option<Power> = None;
        loop {
          let mut ending = Ending::Here;
          let behind = inp.try_expect_map(|token| {
            let (associativity, power) = match token.data.try_pratt_rhs()? {
              PrattRHS::End => return None,
              PrattRHS::Postfix(postfix) => {
                let binds = floor.admits(postfix.precedence());
                return binds.then_some(Behind::Postfix);
              }
              PrattRHS::Infix(infix) => {
                let (associativity, power) = infix.into_components();
                (Some(associativity), power)
              }
              PrattRHS::Adjacent(adjacent) => (None, adjacent.into_precedence()),
            };
            if !floor.admits(&power) {
              return None;
            }
            if neither.as_ref() == Some(&power) {
              ending = Ending::Chain;
              return None;
            }
            match associativity {
              Some(associativity) => Some(Behind::Infix(associativity, power)),
              None => {
                ending = Ending::Adjacent;
                None
              }
            }
          })?;
          let Some((what, token)) = behind else {
            match ending {
              Ending::Here => {}
              Ending::Chain => {
                let chain = NonAssociativeChain::of(inp.offset());
                return Err(Failure::new::<NonAssociativeChainOf<'inp, C>>(chain));
              }
              Ending::Adjacent => no_right(inp)?,
            }
            return Ok(Some(expression));
          };
          match what {
            Behind::Postfix => expression = postfix(expression, token, inp)?,
            Behind::Infix(associativity, power) => {
              let below = match associativity {
                PrattInfix::Right(()) => PrattFloor::Inclusive(power.clone()),
                PrattInfix::Left(()) | PrattInfix::Neither(()) => {
                  PrattFloor::Exclusive(power.clone())
                }
              };
              let Some(right) = inp.pratt_in(&below, prefix, infix, postfix)? else {
                no_right(inp)?;
                return Ok(Some(expression));
              };
              let (span, token) = token.into_components();
              let operator = Spanned::new(span, associated(associativity, token));
              expression = infix(expression, right, operator, inp)?;
              neither = matches!(associativity, PrattInfix::Neither(())).then_some(power);
            }
          }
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
