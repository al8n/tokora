//! Tests exercising the **mut-ref** (`Collect<&mut ..., &mut Container>`) code
//! path for every separator-policy x count-modifier combination in the
//! `sep_while/parse` directory (non-delimited).
//!
//! 8 policies x 4 count variants + 4 base (no policy) = 36 tests.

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

macro_rules! sw_mr {
  ($name:ident, |$s:ident| $build:expr, $input:expr) => {
    paste::paste! {
      fn [<$name _mr>]<'inp, Ctx: TestCx<'inp, E>>(
        inp: &mut Input<'inp, Ctx>,
      ) -> PResult<'inp, Vec<i64>, Ctx> {
        let $s = parse_num.separated_while::<Comma, _>(decide_num::<Ctx>);
        let mut inner = $build;
        let mut container = Vec::<i64>::new();
        let mut collect = inner.collect_into(&mut container);
        let _span = collect.parse_input(inp)?;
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

// == Base (no policy) -- 4 tests ==

sw_mr!(base_unb, |sw| sw, "1,2,3");
sw_mr!(base_min, |sw| sw.at_least(2), "1,2,3");
sw_mr!(base_max, |sw| sw.at_most(3), "1,2,3");
sw_mr!(base_bnd, |sw| sw.bounded(2, 4), "1,2,3");

// == 1. allow_leading (4 count variants) ==

sw_mr!(al_unb, |sw| sw.allow_leading(), ",1,2,3");
sw_mr!(al_min, |sw| sw.at_least(2).allow_leading(), ",1,2,3");
sw_mr!(al_max, |sw| sw.at_most(3).allow_leading(), ",1,2,3");
sw_mr!(al_bnd, |sw| sw.bounded(2, 4).allow_leading(), ",1,2,3");

// == 2. allow_trailing (4 count variants) ==

sw_mr!(at_unb, |sw| sw.allow_trailing(), "1,2,3,");
sw_mr!(at_min, |sw| sw.at_least(2).allow_trailing(), "1,2,3,");
sw_mr!(at_max, |sw| sw.at_most(3).allow_trailing(), "1,2,3,");
sw_mr!(at_bnd, |sw| sw.bounded(2, 4).allow_trailing(), "1,2,3,");

// == 3. allow_surrounded (allow_leading + allow_trailing) (4 count variants) ==

sw_mr!(as_unb, |sw| sw.allow_trailing().allow_leading(), ",1,2,3,");
sw_mr!(
  as_min,
  |sw| sw.at_least(2).allow_trailing().allow_leading(),
  ",1,2,3,"
);
sw_mr!(
  as_max,
  |sw| sw.at_most(3).allow_trailing().allow_leading(),
  ",1,2,3,"
);
sw_mr!(
  as_bnd,
  |sw| sw.bounded(2, 4).allow_trailing().allow_leading(),
  ",1,2,3,"
);

// == 4. require_leading (4 count variants) ==

sw_mr!(rl_unb, |sw| sw.require_leading(), ",1,2,3");
sw_mr!(rl_min, |sw| sw.at_least(2).require_leading(), ",1,2,3");
sw_mr!(rl_max, |sw| sw.at_most(3).require_leading(), ",1,2,3");
sw_mr!(rl_bnd, |sw| sw.bounded(2, 4).require_leading(), ",1,2,3");

// == 5. require_trailing (4 count variants) ==

sw_mr!(rt_unb, |sw| sw.require_trailing(), "1,2,3,");
sw_mr!(rt_min, |sw| sw.at_least(2).require_trailing(), "1,2,3,");
sw_mr!(rt_max, |sw| sw.at_most(3).require_trailing(), "1,2,3,");
sw_mr!(rt_bnd, |sw| sw.bounded(2, 4).require_trailing(), "1,2,3,");

// == 6. require_surrounded (require_leading + require_trailing) (4 count variants) ==

sw_mr!(
  rs_unb,
  |sw| sw.require_trailing().require_leading(),
  ",1,2,3,"
);
sw_mr!(
  rs_min,
  |sw| sw.at_least(2).require_trailing().require_leading(),
  ",1,2,3,"
);
sw_mr!(
  rs_max,
  |sw| sw.at_most(3).require_trailing().require_leading(),
  ",1,2,3,"
);
sw_mr!(
  rs_bnd,
  |sw| sw.bounded(2, 4).require_trailing().require_leading(),
  ",1,2,3,"
);

// == 7. allow_leading_require_trailing (4 count variants) ==

sw_mr!(
  alrt_unb,
  |sw| sw.require_trailing().allow_leading(),
  ",1,2,3,"
);
sw_mr!(
  alrt_min,
  |sw| sw.at_least(2).require_trailing().allow_leading(),
  ",1,2,3,"
);
sw_mr!(
  alrt_max,
  |sw| sw.at_most(3).require_trailing().allow_leading(),
  ",1,2,3,"
);
sw_mr!(
  alrt_bnd,
  |sw| sw.bounded(2, 4).require_trailing().allow_leading(),
  ",1,2,3,"
);

// == 8. require_leading_allow_trailing (4 count variants) ==

sw_mr!(
  rlat_unb,
  |sw| sw.allow_trailing().require_leading(),
  ",1,2,3,"
);
sw_mr!(
  rlat_min,
  |sw| sw.at_least(2).allow_trailing().require_leading(),
  ",1,2,3,"
);
sw_mr!(
  rlat_max,
  |sw| sw.at_most(3).allow_trailing().require_leading(),
  ",1,2,3,"
);
sw_mr!(
  rlat_bnd,
  |sw| sw.bounded(2, 4).allow_trailing().require_leading(),
  ",1,2,3,"
);
