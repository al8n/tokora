//! Tests exercising the **mut-ref** (`Collect<&mut ..., &mut Container>`) code
//! path for every separator-policy x count-modifier combination in the
//! `sep/parse` directory (non-delimited).
//!
//! 8 policies x 4 count variants + 4 base (no policy) = 36 tests.

use crate::support::*;

// -- Error type ---------------------------------------------------------------

// -- Element parser -----------------------------------------------------------

fn try_num<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, ParseAttempt<i64>, Ctx> {
  inp
    .try_expect(|t| matches!(t.data(), Token::Num(_)))
    .map(|opt| match opt {
      None => ParseAttempt::Decline,
      Some(tok) => ParseAttempt::Accept(match tok.into_data() {
        Token::Num(n) => n,
        _ => unreachable!(),
      }),
    })
}

// -- Test macro ---------------------------------------------------------------

macro_rules! sep_mr {
  ($name:ident, |$s:ident| $build:expr, $input:expr) => {
    paste::paste! {
      fn [<$name _mr>]<'inp, Ctx: TestCx<'inp, E>>(
        inp: &mut Input<'inp, Ctx>,
      ) -> PResult<'inp, Vec<i64>, Ctx> {
        let mut f = try_num;
        let $s = f.separated::<Comma>();
        let mut inner = $build;
        let mut container = Vec::<i64>::new();
        let mut collect = Collect::new(&mut inner, &mut container);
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

sep_mr!(base_unb, |sep| sep, "1,2,3");
sep_mr!(base_min, |sep| sep.at_least(2), "1,2,3");
sep_mr!(base_max, |sep| sep.at_most(3), "1,2,3");
sep_mr!(base_bnd, |sep| sep.bounded(2, 4), "1,2,3");

// == 1. allow_leading (4 count variants) ==

sep_mr!(al_unb, |sep| sep.allow_leading(), ",1,2,3");
sep_mr!(al_min, |sep| sep.at_least(2).allow_leading(), ",1,2,3");
sep_mr!(al_max, |sep| sep.at_most(3).allow_leading(), ",1,2,3");
sep_mr!(al_bnd, |sep| sep.bounded(2, 4).allow_leading(), ",1,2,3");

// == 2. allow_trailing (4 count variants) ==

sep_mr!(at_unb, |sep| sep.allow_trailing(), "1,2,3,");
sep_mr!(at_min, |sep| sep.at_least(2).allow_trailing(), "1,2,3,");
sep_mr!(at_max, |sep| sep.at_most(3).allow_trailing(), "1,2,3,");
sep_mr!(at_bnd, |sep| sep.bounded(2, 4).allow_trailing(), "1,2,3,");

// == 3. allow_surrounded (allow_leading + allow_trailing) (4 count variants) ==

sep_mr!(
  as_unb,
  |sep| sep.allow_trailing().allow_leading(),
  ",1,2,3,"
);
sep_mr!(
  as_min,
  |sep| sep.at_least(2).allow_trailing().allow_leading(),
  ",1,2,3,"
);
sep_mr!(
  as_max,
  |sep| sep.at_most(3).allow_trailing().allow_leading(),
  ",1,2,3,"
);
sep_mr!(
  as_bnd,
  |sep| sep.bounded(2, 4).allow_trailing().allow_leading(),
  ",1,2,3,"
);

// == 4. require_leading (4 count variants) ==

sep_mr!(rl_unb, |sep| sep.require_leading(), ",1,2,3");
sep_mr!(rl_min, |sep| sep.at_least(2).require_leading(), ",1,2,3");
sep_mr!(rl_max, |sep| sep.at_most(3).require_leading(), ",1,2,3");
sep_mr!(rl_bnd, |sep| sep.bounded(2, 4).require_leading(), ",1,2,3");

// == 5. require_trailing (4 count variants) ==

sep_mr!(rt_unb, |sep| sep.require_trailing(), "1,2,3,");
sep_mr!(rt_min, |sep| sep.at_least(2).require_trailing(), "1,2,3,");
sep_mr!(rt_max, |sep| sep.at_most(3).require_trailing(), "1,2,3,");
sep_mr!(rt_bnd, |sep| sep.bounded(2, 4).require_trailing(), "1,2,3,");

// == 6. require_surrounded (require_leading + require_trailing) (4 count variants) ==

sep_mr!(
  rs_unb,
  |sep| sep.require_trailing().require_leading(),
  ",1,2,3,"
);
sep_mr!(
  rs_min,
  |sep| sep.at_least(2).require_trailing().require_leading(),
  ",1,2,3,"
);
sep_mr!(
  rs_max,
  |sep| sep.at_most(3).require_trailing().require_leading(),
  ",1,2,3,"
);
sep_mr!(
  rs_bnd,
  |sep| sep.bounded(2, 4).require_trailing().require_leading(),
  ",1,2,3,"
);

// == 7. allow_leading_require_trailing (4 count variants) ==

sep_mr!(
  alrt_unb,
  |sep| sep.require_trailing().allow_leading(),
  ",1,2,3,"
);
sep_mr!(
  alrt_min,
  |sep| sep.at_least(2).require_trailing().allow_leading(),
  ",1,2,3,"
);
sep_mr!(
  alrt_max,
  |sep| sep.at_most(3).require_trailing().allow_leading(),
  ",1,2,3,"
);
sep_mr!(
  alrt_bnd,
  |sep| sep.bounded(2, 4).require_trailing().allow_leading(),
  ",1,2,3,"
);

// == 8. require_leading_allow_trailing (4 count variants) ==

sep_mr!(
  rlat_unb,
  |sep| sep.allow_trailing().require_leading(),
  ",1,2,3,"
);
sep_mr!(
  rlat_min,
  |sep| sep.at_least(2).allow_trailing().require_leading(),
  ",1,2,3,"
);
sep_mr!(
  rlat_max,
  |sep| sep.at_most(3).allow_trailing().require_leading(),
  ",1,2,3,"
);
sep_mr!(
  rlat_bnd,
  |sep| sep.bounded(2, 4).allow_trailing().require_leading(),
  ",1,2,3,"
);
