//! The rows of `pratt_rows.rs` over the engines of `tokora::next`: the same sources, the same table
//! and the same folds. The build script picks this file if the sibling `tokora/` has them.

use std::hint::black_box;

use tokora::{
  SimpleSpan,
  next::{
    Fatal, FatalContext, Input, Limits, PResult, ParseAttempt, ParseInput,
    lexer::logos::LogosLexer,
    pratt::{PrattHandler, PrattTable, SpelledInfix, flat, pratt},
  },
  pratt::{PrattInfix, PrattLHS, PrattRHS, Precedenced},
  span::Spanned,
  token::PrattToken,
};

use crate::pratt_fixture::{
  PErr, PExpr, PMixTok, PState, PTok, left_chain, mixed, right_chain, shallow,
};

type Cx<'a, T> = FatalContext<'a, LogosLexer<'a, T>, PErr>;
type In<'a, T = PTok> = Input<'a, Cx<'a, T>>;
type Out<'a, V, T = PTok> = PResult<'a, V, Cx<'a, T>>;
type Sign<T = PTok> = Spanned<T, SimpleSpan>;

const TABLE: PrattTable<PExpr> = PrattTable::new();

/// More levels than the longest chain on the right needs.
const LIMITS: Limits = Limits {
  levels: 256,
  ..Limits::DEFAULT
};

/// One expression after the other, each with its `;`, up to the end of the source.
macro_rules! drain {
  ($inp:ident, $semi:path, $step:expr) => {
    while !$inp.is_end()? {
      $step;
      if $inp
        .try_expect(|token| matches!(token.data, $semi))?
        .is_none()
      {
        return Err(PErr.into());
      }
    }
  };
}

fn operand<'a>(inp: &mut In<'a>) -> Out<'a, ParseAttempt<i64>> {
  Ok(
    match inp.try_expect(|token| matches!(token.data, PTok::Int(_)))? {
      Some(token) => match token.data {
        PTok::Int(n) => ParseAttempt::Accept(n),
        _ => unreachable!("the predicate admits only integers"),
      },
      None => ParseAttempt::Decline,
    },
  )
}

fn fold_prefix<'a>(_: &mut In<'a>, operand: i64, _: Precedenced<Sign, i64>) -> Out<'a, i64> {
  Ok(operand.wrapping_neg())
}

fn fold_infix<'a>(
  _: &mut In<'a>,
  left: i64,
  right: i64,
  _: Precedenced<PrattInfix<Sign, Sign, Sign>, i64>,
) -> Out<'a, i64> {
  Ok(left.wrapping_mul(31).wrapping_add(right))
}

fn fold_postfix<'a>(_: &mut In<'a>, operand: i64, _: Precedenced<Sign, i64>) -> Out<'a, i64> {
  Ok(operand)
}

fn typed<'a>(inp: &mut In<'a>) -> Out<'a, i64> {
  let mut driver = pratt(
    TABLE.lhs(operand),
    TABLE.rhs(),
    fold_prefix,
    fold_infix,
    fold_postfix,
  );
  let mut acc = 0i64;
  drain!(
    inp,
    PTok::Semi,
    acc = acc.wrapping_add(driver.parse_input(inp)?)
  );
  Ok(acc)
}

fn folding<'a>(inp: &mut In<'a>) -> Out<'a, i64> {
  let mut driver = flat(TABLE, operand).folding(fold_prefix, fold_infix, fold_postfix);
  let mut acc = 0i64;
  drain!(
    inp,
    PTok::Semi,
    acc = acc.wrapping_add(driver.parse_input(inp)?)
  );
  Ok(acc)
}

/// Adds the operands, and one for each operator.
#[derive(Default)]
struct Sum(i64);

impl<'a> PrattHandler<'a, i64, i64, Cx<'a, PTok>> for Sum {
  #[inline(always)]
  fn on_prefix(&mut self, _: &mut In<'a>, _: Precedenced<Sign, i64>) -> Out<'a, ()> {
    Ok(())
  }

  #[inline(always)]
  fn on_operand(&mut self, _: &mut In<'a>, operand: i64) -> Out<'a, ()> {
    self.0 = self.0.wrapping_add(operand);
    Ok(())
  }

  #[inline(always)]
  fn on_infix(
    &mut self,
    _: &mut In<'a>,
    _: Precedenced<SpelledInfix<'a, Cx<'a, PTok>>, i64>,
  ) -> Out<'a, ()> {
    self.0 = self.0.wrapping_add(1);
    Ok(())
  }

  #[inline(always)]
  fn on_postfix(&mut self, _: &mut In<'a>, _: Precedenced<Sign, i64>) -> Out<'a, ()> {
    Ok(())
  }
}

fn collect<'a>(inp: &mut In<'a>) -> Out<'a, i64> {
  let mut driver = flat(TABLE, operand);
  let mut sum = Sum::default();
  drain!(inp, PTok::Semi, driver.parse_into(inp, &mut sum)?);
  Ok(sum.0)
}

fn bare<'a>(inp: &mut In<'a>) -> Out<'a, i64> {
  let mut driver = flat(TABLE, operand).bare();
  let mut sum = Sum::default();
  drain!(inp, PTok::Semi, driver.parse_into(inp, &mut sum)?);
  Ok(sum.0)
}

/// The loop of `flat(..).bare()`, written by hand: what the library's is read against.
#[inline(always)]
fn control_expression<'a>(inp: &mut In<'a>, handler: &mut Sum) -> Out<'a, ()> {
  loop {
    match operand(inp)? {
      ParseAttempt::Accept(value) => handler.on_operand(inp, value)?,
      ParseAttempt::Decline => {
        let head = inp.try_expect_map(|token| {
          match PrattToken::<PExpr, i64>::try_pratt_lhs(token.data) {
            Some(PrattLHS::Prefix(prefix)) => Some(prefix.into_precedence()),
            _ => None,
          }
        })?;
        match head {
          Some((power, operator)) => handler.on_prefix(inp, Precedenced::new(operator, power))?,
          None => return Err(PErr.into()),
        }
        continue;
      }
    }
    loop {
      let head =
        inp.try_expect_map(
          |token| match PrattToken::<PExpr, i64>::try_pratt_rhs(token.data)? {
            PrattRHS::Infix(infix) => {
              let (how, power) = infix.into_components();
              Some((Some(how), power))
            }
            PrattRHS::Postfix(postfix) => Some((None, postfix.into_precedence())),
            PrattRHS::Adjacent(_) | PrattRHS::End => None,
          },
        )?;
      match head {
        Some(((Some(how), power), operator)) => {
          let operator = match how {
            PrattInfix::Left(()) => PrattInfix::Left(operator),
            PrattInfix::Right(()) => PrattInfix::Right(operator),
            PrattInfix::Neither(()) => PrattInfix::Neither(operator),
          };
          handler.on_infix(inp, Precedenced::new(operator, power))?;
          break;
        }
        Some(((None, power), operator)) => {
          handler.on_postfix(inp, Precedenced::new(operator, power))?;
        }
        None => return Ok(()),
      }
    }
  }
}

fn control<'a>(inp: &mut In<'a>) -> Out<'a, i64> {
  let mut sum = Sum::default();
  drain!(inp, PTok::Semi, control_expression(inp, &mut sum)?);
  Ok(sum.0)
}

/// A row over the tokens' own table, with the folds of the other rows.
macro_rules! token_row {
  ($name:ident, $token:ident) => {
    fn $name<'a>(inp: &mut In<'a, $token>) -> Out<'a, i64, $token> {
      fn int(token: &Sign<$token>) -> i64 {
        match token.data {
          $token::Int(n) => n,
          _ => 0,
        }
      }
      let mut acc = 0i64;
      drain!(inp, $token::Semi, {
        let folded = inp.pratt::<PExpr, i64, _, _, _>(
          |operator, operand, _| {
            let value = int(&operand).wrapping_neg();
            Ok(Spanned::new(operator.span, $token::Int(value)))
          },
          |left, right, _, _| {
            let value = int(&left).wrapping_mul(31).wrapping_add(int(&right));
            Ok(Spanned::new(left.span, $token::Int(value)))
          },
          |operand, _, _| Ok(operand),
        )?;
        match folded {
          Some(token) => acc = acc.wrapping_add(int(&token)),
          None => return Err(PErr.into()),
        }
      });
      Ok(acc)
    }
  };
}

token_row!(token, PTok);
token_row!(token_mixed, PMixTok);

macro_rules! rows {
  ($($name:literal => $row:ident($source:expr, $expect:ident)),* $(,)?) => {
    pub const NAMES: &[&str] = &[$($name),*];

    pub fn run(name: &str, iters: u64) -> Option<usize> {
      match name {
        $($name => {
          let source = $source;
          let mut acc = 0usize;
          for _ in 0..iters {
            let text = black_box(source.text.as_str());
            let mut inp = Input::with(text, PState::default(), Fatal, LIMITS);
            let got = $row(&mut inp).expect("the source has no error");
            assert_eq!(got, source.$expect, "{}: a fold was left out", $name);
            acc = acc.wrapping_add(black_box(got.rem_euclid(1_000_003) as usize + 1));
          }
          Some(acc)
        })*
        _ => None,
      }
    }
  };
}

rows! {
  "pratt_typed_left" => typed(left_chain(), fold),
  "pratt_typed_right" => typed(right_chain(), fold),
  "pratt_flat_fold_left" => folding(left_chain(), fold),
  "pratt_flat_fold_right" => folding(right_chain(), fold),
  "pratt_flat_collect_left" => collect(left_chain(), collect),
  "pratt_flat_collect_right" => collect(right_chain(), collect),
  "pratt_flat_bare_left" => bare(left_chain(), collect),
  "pratt_flat_bare_right" => bare(right_chain(), collect),
  "pratt_flat_bare_shallow" => bare(shallow(), collect),
  "pratt_flat_control_left" => control(left_chain(), collect),
  "pratt_flat_control_right" => control(right_chain(), collect),
  "pratt_flat_control_shallow" => control(shallow(), collect),
  "pratt_token_left" => token(left_chain(), fold),
  "pratt_token_right" => token(right_chain(), fold),
  "pratt_token_shallow" => token(shallow(), fold),
  "pratt_token_mixed" => token_mixed(mixed(), fold),
}
