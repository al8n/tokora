//! The containers of `heapless`, `smallvec` and `tinyvec`: a list's elements, and an expression's
//! pending operators.

use crate::support::*;

fn number<'inp>(
  inp: &mut Input<'inp, Cx<'inp, E>>,
) -> PResult<'inp, ParseAttempt<i64>, Cx<'inp, E>> {
  Ok(
    try_expect(|t: &Token| matches!(t, Token::Num(_)))
      .try_parse_input(inp)?
      .map(|t| match t {
        Token::Num(n) => n,
        _ => unreachable!("a number"),
      }),
  )
}

/// `[n, n, ..]` into a `K`.
macro_rules! list_into {
  ($into:ty, $src:expr) => {{
    fn list<'inp>(inp: &mut Input<'inp, Cx<'inp, E>>) -> PResult<'inp, $into, Cx<'inp, E>> {
      number
        .separated_by_comma()
        .delimited_by_brackets()
        .collect::<$into>()
        .parse_input(inp)
    }
    run::<E, _>(list, $src)
  }};
}

/// One that has an end takes what fits, and the list says that it is full.
macro_rules! bounded {
  ($test:ident, $into:ty) => {
    #[test]
    fn $test() {
      let two = list_into!($into, "[1, 2]").expect("they fit");
      assert_eq!(two.len(), 2);
      assert_eq!(two.iter().copied().collect::<Vec<_>>(), [1, 2]);
      assert!(
        list_into!($into, "[1, 2, 3]").is_err(),
        "the third does not fit"
      );
    }
  };
}

/// One that grows takes all.
macro_rules! growing {
  ($test:ident, $into:ty) => {
    #[test]
    fn $test() {
      let all = list_into!($into, "[1, 2, 3, 4, 5]").expect("it grows");
      assert_eq!(all.iter().copied().collect::<Vec<_>>(), [1, 2, 3, 4, 5]);
    }
  };
}

#[cfg(feature = "heapless_0_9")]
bounded!(a_list_into_a_heapless_vec, heapless_0_9::Vec<i64, 2>);
#[cfg(feature = "heapless_0_9")]
bounded!(a_list_into_a_heapless_deque, heapless_0_9::Deque<i64, 2>);
#[cfg(feature = "tinyvec_1")]
bounded!(a_list_into_an_array_vec, tinyvec_1::ArrayVec<[i64; 2]>);
#[cfg(feature = "smallvec_1")]
growing!(a_list_into_a_small_vec, smallvec_1::SmallVec<[i64; 2]>);
#[cfg(feature = "tinyvec_1")]
growing!(a_list_into_a_tiny_vec, tinyvec_1::TinyVec<[i64; 2]>);

// ── an expression's pending operators ───────────────────────────────────────

#[cfg(all(
  feature = "pratt",
  any(feature = "heapless_0_9", feature = "smallvec_1")
))]
mod stacks {
  use crate::{
    flat_fixture::{Operand, TABLE, Tk, fatal, fold_infix, fold_postfix, fold_prefix},
    support::*,
  };
  use tokora::next::pratt::{PrattFrame, flat};

  type Frame = PrattFrame<String, Tk, Tk, Tk, Tk, u8>;

  /// A right chain keeps a pending operator for each level: on the storage that is lent.
  macro_rules! on_a_stack {
    ($test:ident, $stack:ty) => {
      #[test]
      fn $test() {
        let mut stack: $stack = Default::default();
        for _ in 0..2 {
          let parsed = fatal::<true, _>("1^2^3^4;", |input| {
            Ok(
              flat(TABLE, Operand::STRICT)
                .with_stack(&mut stack)
                .folding(fold_prefix, fold_infix, fold_postfix)
                .parse_input(input),
            )
          });
          assert_eq!(parsed.ok().as_deref(), Some("(1^(2^(3^4)))"));
          assert!(stack.is_empty(), "nothing is left on it");
        }
      }
    };
  }

  #[cfg(feature = "heapless_0_9")]
  on_a_stack!(operators_wait_in_a_heapless_vec, heapless_0_9::Vec<Frame, 8>);
  #[cfg(feature = "smallvec_1")]
  on_a_stack!(
    operators_wait_in_a_small_vec,
    smallvec_1::SmallVec<[Frame; 2]>
  );

  /// A storage with an end is the limit of the expression: a stop, and no error of the grammar.
  #[cfg(feature = "heapless_0_9")]
  #[test]
  fn a_full_heapless_vec_stops_the_expression() {
    let mut stack: heapless_0_9::Vec<Frame, 2> = Default::default();
    let parsed = fatal::<true, _>("1^2^3^4;", |input| {
      Ok(
        flat(TABLE, Operand::STRICT)
          .with_stack(&mut stack)
          .folding(fold_prefix, fold_infix, fold_postfix)
          .parse_input(input),
      )
    });
    assert!(matches!(
      parsed,
      Err(Failure::Halt(Halt::Operators { limit: 2, .. }))
    ));
    assert!(stack.is_empty());
  }
}
