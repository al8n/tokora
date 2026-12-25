//! Coverage tests exercising the **mut-ref** (`Collect<&mut DelimitedBy<...>, &mut Container>`)
//! path (Impl #3) for `SeparatedWhile` delimited combinations across all
//! 8 separator policies × 4 count variants = 32 tests.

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

// -- Comma type alias (zero-sized punctuator) ---------------------------------

// -- Test macro ---------------------------------------------------------------

macro_rules! sw_delim_mutref_tests {
  ($name:ident, |$s:ident| $build:expr, $input:expr) => {
    paste::paste! {
      fn [<$name _mr>]<'inp, Ctx: TestCx<'inp, E>>(
        inp: &mut Input<'inp, Ctx>,
      ) -> PResult<'inp, Vec<i64>, Ctx> {
        let $s = parse_num.separated_while::<Comma, _>(decide_num::<Ctx>);
        let inner = $build;
        let mut delim = inner.delimited::<Bracket<(), (), ()>>();
        let mut container = Vec::<i64>::new();
        let mut collect = delim.collect_into(&mut container);
        let _span: SimpleSpan = collect.parse_input(inp)?;
        Ok(core::mem::take(&mut container))
      }

      #[test]
      fn [<$name _mutref>]() {
        let r = run([<$name _mr>], $input)
          .unwrap();
        assert!(!r.is_empty());
      }
    }
  };
}

// == 1. No policy (plain) =====================================================

sw_delim_mutref_tests!(plain_unb, |sw| sw, "[1,2,3]");
sw_delim_mutref_tests!(plain_min, |sw| sw.at_least(2), "[1,2,3]");
sw_delim_mutref_tests!(plain_max, |sw| sw.at_most(3), "[1,2,3]");
sw_delim_mutref_tests!(plain_bnd, |sw| sw.bounded(2, 4), "[1,2,3]");

// == 2. allow_leading =========================================================

sw_delim_mutref_tests!(al_unb, |sw| sw.allow_leading(), "[,1,2,3]");
sw_delim_mutref_tests!(al_min, |sw| sw.at_least(2).allow_leading(), "[,1,2,3]");
sw_delim_mutref_tests!(al_max, |sw| sw.at_most(3).allow_leading(), "[,1,2,3]");
sw_delim_mutref_tests!(al_bnd, |sw| sw.bounded(2, 4).allow_leading(), "[,1,2,3]");

// == 3. allow_trailing ========================================================

sw_delim_mutref_tests!(at_unb, |sw| sw.allow_trailing(), "[1,2,3,]");
sw_delim_mutref_tests!(at_min, |sw| sw.at_least(2).allow_trailing(), "[1,2,3,]");
sw_delim_mutref_tests!(at_max, |sw| sw.at_most(3).allow_trailing(), "[1,2,3,]");
sw_delim_mutref_tests!(at_bnd, |sw| sw.bounded(2, 4).allow_trailing(), "[1,2,3,]");

// == 4. allow_surrounded (allow_leading + allow_trailing) =====================

sw_delim_mutref_tests!(
  as_unb,
  |sw| sw.allow_trailing().allow_leading(),
  "[,1,2,3,]"
);
sw_delim_mutref_tests!(
  as_min,
  |sw| sw.at_least(2).allow_trailing().allow_leading(),
  "[,1,2,3,]"
);
sw_delim_mutref_tests!(
  as_max,
  |sw| sw.at_most(3).allow_trailing().allow_leading(),
  "[,1,2,3,]"
);
sw_delim_mutref_tests!(
  as_bnd,
  |sw| sw.bounded(2, 4).allow_trailing().allow_leading(),
  "[,1,2,3,]"
);

// == 5. require_leading =======================================================

sw_delim_mutref_tests!(rl_unb, |sw| sw.require_leading(), "[,1,2,3]");
sw_delim_mutref_tests!(rl_min, |sw| sw.at_least(2).require_leading(), "[,1,2,3]");
sw_delim_mutref_tests!(rl_max, |sw| sw.at_most(3).require_leading(), "[,1,2,3]");
sw_delim_mutref_tests!(rl_bnd, |sw| sw.bounded(2, 4).require_leading(), "[,1,2,3]");

// == 6. require_trailing ======================================================

sw_delim_mutref_tests!(rt_unb, |sw| sw.require_trailing(), "[1,2,3,]");
sw_delim_mutref_tests!(rt_min, |sw| sw.at_least(2).require_trailing(), "[1,2,3,]");
sw_delim_mutref_tests!(rt_max, |sw| sw.at_most(3).require_trailing(), "[1,2,3,]");
sw_delim_mutref_tests!(rt_bnd, |sw| sw.bounded(2, 4).require_trailing(), "[1,2,3,]");

// == 7. require_surrounded (require_leading + require_trailing) ===============

sw_delim_mutref_tests!(
  rs_unb,
  |sw| sw.require_trailing().require_leading(),
  "[,1,2,3,]"
);
sw_delim_mutref_tests!(
  rs_min,
  |sw| sw.at_least(2).require_trailing().require_leading(),
  "[,1,2,3,]"
);
sw_delim_mutref_tests!(
  rs_max,
  |sw| sw.at_most(3).require_trailing().require_leading(),
  "[,1,2,3,]"
);
sw_delim_mutref_tests!(
  rs_bnd,
  |sw| sw.bounded(2, 4).require_trailing().require_leading(),
  "[,1,2,3,]"
);

// == 8. allow_leading_require_trailing ========================================

sw_delim_mutref_tests!(
  alrt_unb,
  |sw| sw.require_trailing().allow_leading(),
  "[,1,2,3,]"
);
sw_delim_mutref_tests!(
  alrt_min,
  |sw| sw.at_least(2).require_trailing().allow_leading(),
  "[,1,2,3,]"
);
sw_delim_mutref_tests!(
  alrt_max,
  |sw| sw.at_most(3).require_trailing().allow_leading(),
  "[,1,2,3,]"
);
sw_delim_mutref_tests!(
  alrt_bnd,
  |sw| sw.bounded(2, 4).require_trailing().allow_leading(),
  "[,1,2,3,]"
);

// == 9. require_leading_allow_trailing ========================================

sw_delim_mutref_tests!(
  rlat_unb,
  |sw| sw.allow_trailing().require_leading(),
  "[,1,2,3,]"
);
sw_delim_mutref_tests!(
  rlat_min,
  |sw| sw.at_least(2).allow_trailing().require_leading(),
  "[,1,2,3,]"
);
sw_delim_mutref_tests!(
  rlat_max,
  |sw| sw.at_most(3).allow_trailing().require_leading(),
  "[,1,2,3,]"
);
sw_delim_mutref_tests!(
  rlat_bnd,
  |sw| sw.bounded(2, 4).allow_trailing().require_leading(),
  "[,1,2,3,]"
);
