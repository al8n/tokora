//! The **spanned owning** destination on the two plain delimited families, `delim/repeated` and
//! `delim/repeated_while`, over all four count variants.
//!
//! Spelled `With<Collect<..>, PhantomSpan>`, the way every separated family spells it and the way
//! `sep_delim_extra.rs` and `sep_while_delim_extra.rs` exercise it. The wrapper is what makes the
//! destination a **choice of type** rather than a choice of `ParseInput` output parameter: written
//! straight onto `Collect<..>`, the spanned contract is a second impl on the same `Self` as the
//! owning one, and a caller who leaves that output parameter to inference — as any generic
//! `.spanned()`-shaped extension method does — gets `E0283` instead of a parser. `Collect<..>`
//! therefore carries exactly one output across all twelve delimited and undelimited families.
//!
//! These two families implement the spanned destination as well as the owning one (#259). The
//! borrowed destination's counterpart is `repetition_behavioural_matrix.rs`'s borrowed table,
//! with its eight `b_drep_*` / `b_drepw_*` rows.
//!
//! Eight impls, eight rows: the four `unbounded` / `at_least` / `at_most` / `bounded`
//! specialisations of each family. The bounds are chosen so every row lands on the SUCCESS arm —
//! an impl that returned the span of an empty collection would pass a smoke test that only asked
//! whether it returned, so each row asserts the container came back with the elements in it and
//! the span covers the delimiters.

use crate::support::*;

/// The `TryParseInput` element `delim/repeated` drives: a number, or a decline.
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

/// The `ParseInput` element `delim/repeated_while` drives, with `decide_num` as its condition.
fn parse_num<'inp, Ctx: TestCx<'inp, E>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, i64, Ctx> {
  match inp.next()? {
    None => Err(E.into()),
    Some(tok) => match tok.into_data() {
      Token::Num(n) => Ok(n),
      _ => Err(E.into()),
    },
  }
}

fn decide_num<'inp, Ctx: AnyCx<'inp>>(
  peeked: &mut Ahead<'_, 'inp, Ctx>,
) -> PResult<'inp, Action, Ctx> {
  Ok(if peeked.next()? == Some(TokenKind::Num) {
    Action::Continue
  } else {
    Action::Stop
  })
}

/// `[1 2 3]` — three elements, so it satisfies every bound spelled below.
const INPUT: &str = "[1 2 3]";

macro_rules! drep_spanned {
  ($name:ident, { $($bound:tt)* }) => {
    paste::paste! {
      fn [<$name _sp>]<'inp, Ctx: TestCx<'inp, E>>(
        inp: &mut Input<'inp, Ctx>,
      ) -> PResult<'inp, Spanned<Vec<i64>, SimpleSpan>, Ctx> {
        try_num
            .repeated()
            $($bound)*
            .delimited::<Bracket<(), (), ()>>()
            .collect().spanned()
        .parse_input(inp)
      }

      #[test]
      fn [<$name _spanned>]() {
        let r = run([<$name _sp>], INPUT)
          .unwrap();
        assert_eq!(r.data(), &vec![1, 2, 3]);
        assert_eq!(r.span().start(), 0);
        assert_eq!(r.span().end(), INPUT.len());
      }
    }
  };
}

macro_rules! drepw_spanned {
  ($name:ident, { $($bound:tt)* }) => {
    paste::paste! {
      fn [<$name _sp>]<'inp, Ctx: TestCx<'inp, E>>(
        inp: &mut Input<'inp, Ctx>,
      ) -> PResult<'inp, Spanned<Vec<i64>, SimpleSpan>, Ctx> {
        parse_num
            .repeated_while(decide_num::<Ctx>)
            $($bound)*
            .delimited::<Bracket<(), (), ()>>()
            .collect().spanned()
        .parse_input(inp)
      }

      #[test]
      fn [<$name _spanned>]() {
        let r = run([<$name _sp>], INPUT)
          .unwrap();
        assert_eq!(r.data(), &vec![1, 2, 3]);
        assert_eq!(r.span().start(), 0);
        assert_eq!(r.span().end(), INPUT.len());
      }
    }
  };
}

// ── delim/repeated ────────────────────────────────────────────────────────────

drep_spanned!(drep_unbounded, {});
drep_spanned!(drep_at_least, { .at_least(2) });
drep_spanned!(drep_at_most, { .at_most(3) });
drep_spanned!(drep_bounded, { .bounded(1, 3) });

// ── delim/repeated_while ──────────────────────────────────────────────────────

drepw_spanned!(drepw_unbounded, {});
drepw_spanned!(drepw_at_least, { .at_least(2) });
drepw_spanned!(drepw_at_most, { .at_most(3) });
drepw_spanned!(drepw_bounded, { .bounded(1, 3) });
