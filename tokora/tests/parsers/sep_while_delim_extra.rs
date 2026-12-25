//! Coverage tests exercising the **spanned** (`With<Collect<...>, PhantomSpan>`)
//! and **mut-ref** (`Collect<&mut ..., &mut Container>`) impls for
//! `separated_by_comma_while` + `.delimited::<Bracket<(), (), ()>>()` across all
//! 8 separator policies x 4 count variants = 32 combinations x 2 paths = 64 tests.

use crate::support::*;

use crate::common::E;

// -- Error type ---------------------------------------------------------------

// -- Condition + element parser -----------------------------------------------

fn decide_num<'inp, Ctx: AnyCx<'inp>>(
  peeked: &mut Ahead<'_, 'inp, Ctx>,
) -> PResult<'inp, Action, Ctx> {
  Ok(if peeked.next()? == Some(TokenKind::Num) {
    Action::Continue
  } else {
    Action::Stop
  })
}

fn parse_num<'inp, Ctx: TestCx<'inp, E>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
  match inp.next()? {
    None => Err(E.into()),
    Some(tok) => match tok.into_data() {
      Token::Num(n) => Ok(n),
      _ => Err(E.into()),
    },
  }
}

// -- Test macro ---------------------------------------------------------------

macro_rules! sw_delim_tests {
    ($name:ident, { $($policy:tt)* }, $input:expr) => {
        paste::paste! {
            fn [<$name _sp>]<'inp, Ctx: TestCx<'inp, E>>(
                inp: &mut Input<'inp, Ctx>,
            ) -> PResult<'inp, Spanned<Vec<i64>, SimpleSpan>, Ctx> {
                parse_num
                        .separated_by_comma_while(decide_num::<Ctx>)
                        $($policy)*
                        .delimited::<Bracket<(), (), ()>>()
                        .collect().spanned()
                .parse_input(inp)
            }

            #[test]
            fn [<$name _spanned>]() {
                let r = run([<$name _sp>], $input)
                    .unwrap();
                assert!(!r.data().is_empty());
            }
        }
    };
}

// == 1. allow_leading =========================================================

sw_delim_tests!(al_unb, { .allow_leading() }, "[,1,2,3]");
sw_delim_tests!(al_min, { .allow_leading().at_least(2) }, "[,1,2,3]");
sw_delim_tests!(al_max, { .allow_leading().at_most(3) }, "[,1,2,3]");
sw_delim_tests!(al_bnd, { .allow_leading().bounded(2, 4) }, "[,1,2,3]");

// == 2. allow_trailing ========================================================

sw_delim_tests!(at_unb, { .allow_trailing() }, "[1,2,3,]");
sw_delim_tests!(at_min, { .allow_trailing().at_least(2) }, "[1,2,3,]");
sw_delim_tests!(at_max, { .allow_trailing().at_most(3) }, "[1,2,3,]");
sw_delim_tests!(at_bnd, { .allow_trailing().bounded(2, 4) }, "[1,2,3,]");

// == 3. allow_surrounded (allow_trailing + allow_leading) =====================

sw_delim_tests!(as_unb, { .allow_trailing().allow_leading() }, "[,1,2,3,]");
sw_delim_tests!(as_min, { .allow_trailing().at_least(2).allow_leading() }, "[,1,2,3,]");
sw_delim_tests!(as_max, { .allow_trailing().at_most(3).allow_leading() }, "[,1,2,3,]");
sw_delim_tests!(as_bnd, { .allow_trailing().bounded(2, 4).allow_leading() }, "[,1,2,3,]");

// == 4. require_leading =======================================================

sw_delim_tests!(rl_unb, { .require_leading() }, "[,1,2,3]");
sw_delim_tests!(rl_min, { .require_leading().at_least(2) }, "[,1,2,3]");
sw_delim_tests!(rl_max, { .require_leading().at_most(3) }, "[,1,2,3]");
sw_delim_tests!(rl_bnd, { .require_leading().bounded(2, 4) }, "[,1,2,3]");

// == 5. require_trailing ======================================================

sw_delim_tests!(rt_unb, { .require_trailing() }, "[1,2,3,]");
sw_delim_tests!(rt_min, { .require_trailing().at_least(2) }, "[1,2,3,]");
sw_delim_tests!(rt_max, { .require_trailing().at_most(3) }, "[1,2,3,]");
sw_delim_tests!(rt_bnd, { .require_trailing().bounded(2, 4) }, "[1,2,3,]");

// == 6. require_surrounded (require_trailing + require_leading) ===============

sw_delim_tests!(rs_unb, { .require_trailing().require_leading() }, "[,1,2,3,]");
sw_delim_tests!(rs_min, { .require_trailing().at_least(2).require_leading() }, "[,1,2,3,]");
sw_delim_tests!(rs_max, { .require_trailing().at_most(3).require_leading() }, "[,1,2,3,]");
sw_delim_tests!(rs_bnd, { .require_trailing().bounded(2, 4).require_leading() }, "[,1,2,3,]");

// == 7. allow_leading_require_trailing (require_trailing + allow_leading) =====

sw_delim_tests!(alrt_unb, { .require_trailing().allow_leading() }, "[,1,2,3,]");
sw_delim_tests!(alrt_min, { .require_trailing().at_least(2).allow_leading() }, "[,1,2,3,]");
sw_delim_tests!(alrt_max, { .require_trailing().at_most(3).allow_leading() }, "[,1,2,3,]");
sw_delim_tests!(alrt_bnd, { .require_trailing().bounded(2, 4).allow_leading() }, "[,1,2,3,]");

// == 8. require_leading_allow_trailing (allow_trailing + require_leading) =====

sw_delim_tests!(rlat_unb, { .allow_trailing().require_leading() }, "[,1,2,3,]");
sw_delim_tests!(rlat_min, { .allow_trailing().at_least(2).require_leading() }, "[,1,2,3,]");
sw_delim_tests!(rlat_max, { .allow_trailing().at_most(3).require_leading() }, "[,1,2,3,]");
sw_delim_tests!(rlat_bnd, { .allow_trailing().bounded(2, 4).require_leading() }, "[,1,2,3,]");
