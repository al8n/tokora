//! Today's unit tests of `combinator/select`, over `dispatch_take`, `try_dispatch_take`,
//! `next_select!` and `next_try_select!`.

use crate::support::*;
use tokora::{
  next::combinator::{dispatch_take, try_dispatch_take},
  next_select, next_try_select,
};

#[derive(Debug, Clone, PartialEq, Logos)]
#[logos(crate = logos, skip r"[ \t\r\n]+")]
enum SelTok {
  #[regex(r"[0-9]+", |lex| lex.slice().parse::<i64>().ok())]
  Int(i64),
  #[regex(r"[0-9]+\.[0-9]+", |lex| lex.slice().to_string(), priority = 4)]
  Float(String),
  #[regex(r"[a-zA-Z_][a-zA-Z0-9_]*")]
  Word,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum SelKind {
  Int,
  Float,
  Word,
}

impl core::fmt::Display for SelKind {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    write!(f, "{self:?}")
  }
}

impl TokenT<'_> for SelTok {
  type Kind = SelKind;
  type Error = ();

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::Unbounded;

  fn kind(&self) -> SelKind {
    match self {
      SelTok::Int(_) => SelKind::Int,
      SelTok::Float(_) => SelKind::Float,
      SelTok::Word => SelKind::Word,
    }
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

#[derive(Debug, Clone, PartialEq)]
enum SelErr {
  Eot,
  Unexpected {
    found: Option<SelKind>,
    expected: usize,
  },
  Lex,
}

impl From<()> for SelErr {
  fn from(_: ()) -> Self {
    SelErr::Lex
  }
}

impl<O, Lang: ?Sized, Set: Clone + 'static> From<UnexpectedEot<O, Lang, Set>> for SelErr {
  fn from(_: UnexpectedEot<O, Lang, Set>) -> Self {
    SelErr::Eot
  }
}

impl<'a, S, Lang: ?Sized> From<UnexpectedToken<'a, SelTok, SelKind, S, Lang>> for SelErr {
  fn from(error: UnexpectedToken<'a, SelTok, SelKind, S, Lang>) -> Self {
    let (_, found, expected) = error.into_components();
    SelErr::Unexpected {
      found: found.map(|t| t.kind()),
      expected: match expected {
        Some(Expected::OneOf(set)) => set.as_slice().len(),
        Some(Expected::One(_)) => 1,
        _ => 0,
      },
    }
  }
}

type Cx<'a> = FatalContext<'a, LogosLexer<'a, SelTok>, SelErr>;
type Out<'a, T> = Result<T, Failure<SelErr>>;

/// An input that may take two items, over a text that is whole or may go on.
fn within(src: &str, items: usize, is_final: bool) -> Input<'_, Cx<'_>> {
  let mut limits = Limits::DEFAULT;
  limits.items = items;
  limits.is_final = is_final;
  Input::with(src, Default::default(), Fatal, limits)
}

fn input(src: &str) -> Input<'_, Cx<'_>> {
  within(src, 2, true)
}

const NUMERIC: &[SelKind] = &[SelKind::Int, SelKind::Float];

#[test]
fn dispatch_take_hits_and_moves_the_payload_into_the_arm() {
  let out = dispatch_take(&mut input("7"), NUMERIC, |sp| match sp.into_components() {
    (_, SelTok::Int(v)) => Ok(v),
    (span, other) => Err(Spanned::new(span, other)),
  });
  assert!(matches!(out, Ok(7)));
}

/// A miss has the token that was found and the whole table.
#[test]
fn dispatch_take_miss_errors_with_the_whole_table_and_the_found_token() {
  let out: Out<'_, i64> = dispatch_take(&mut input("word"), NUMERIC, |sp| {
    Err(Spanned::new(sp.span, sp.data))
  });
  assert_eq!(
    out,
    Err(Failure::Error(SelErr::Unexpected {
      found: Some(SelKind::Word),
      expected: NUMERIC.len(),
    }))
  );
}

/// An arm narrower than its kind gives the token back, and that is a typed error.
#[test]
fn dispatch_take_give_back_arm_builds_a_typed_error_and_does_not_panic() {
  let out: Out<'_, i64> = next_select!(&mut input("7"), {
    SelKind::Int => (_span, SelTok::Int(0)) => 0i64,
    SelKind::Float => (_span, SelTok::Float(_)) => 1i64
  });
  assert_eq!(
    out,
    Err(Failure::Error(SelErr::Unexpected {
      found: Some(SelKind::Int),
      expected: 2,
    }))
  );
}

#[test]
fn dispatch_take_marks_terminal_only_at_a_latch() {
  let mut inp = input("1");
  assert!(inp.next().expect("a token").is_some());
  let out = dispatch_take(&mut inp, NUMERIC, |sp| Ok(sp.span.start()));
  assert!(
    matches!(out, Err(Failure::Error(SelErr::Eot))),
    "the end of the text is an error of the grammar"
  );

  let mut inp = input("1 2 3");
  assert!(inp.next().expect("a token").is_some());
  assert!(inp.next().expect("a token").is_some());
  assert!(inp.next().is_err(), "the third is refused");
  let out = dispatch_take(&mut inp, NUMERIC, |sp| Ok(sp.span.start()));
  assert!(
    matches!(out, Err(Failure::Halt(Halt::Budget { .. }))),
    "behind a stop it is the stop"
  );
}

#[test]
fn try_dispatch_take_declines_a_miss_without_consuming() {
  let mut inp = input("word 7");
  let out: Out<'_, ParseAttempt<i64>> =
    try_dispatch_take(&mut inp, NUMERIC, |sp| Err(Spanned::new(sp.span, sp.data)));
  assert_eq!(out, Ok(ParseAttempt::Decline));
  let head = inp.next().expect("a token").expect("still there");
  assert_eq!(head.data, SelTok::Word);
}

#[test]
fn try_dispatch_take_declines_genuine_eof_but_errs_on_a_terminal_stop() {
  let mut inp = input("1");
  assert!(inp.next().expect("a token").is_some());
  let out = try_dispatch_take(&mut inp, NUMERIC, |sp| Ok(sp.span.start()));
  assert!(matches!(out, Ok(ParseAttempt::Decline)));

  let mut inp = input("1 2 3");
  assert!(inp.next().expect("a token").is_some());
  assert!(inp.next().expect("a token").is_some());
  assert!(inp.next().is_err());
  let out = try_dispatch_take(&mut inp, NUMERIC, |sp| Ok(sp.span.start()));
  assert!(matches!(out, Err(Failure::Halt(Halt::Budget { .. }))));
}

/// A text that may go on and has no token yet is incomplete, not at its end.
#[test]
fn dispatch_take_surfaces_incomplete_at_an_open_partial_frontier() {
  let mut inp = within(" ", 64, false);
  let out: Out<'_, usize> = next_select!(&mut inp, {
    SelKind::Int => (span, SelTok::Int(_)) => span.start()
  });
  assert!(matches!(out, Err(Failure::Halt(Halt::Incomplete { .. }))));
}

#[test]
fn try_dispatch_take_surfaces_incomplete_at_an_open_partial_frontier() {
  let mut inp = within(" ", 64, false);
  let out: Out<'_, ParseAttempt<usize>> = next_try_select!(&mut inp, {
    SelKind::Int => (span, SelTok::Int(_)) => span.start()
  });
  assert!(matches!(out, Err(Failure::Halt(Halt::Incomplete { .. }))));
}

#[test]
fn a_sealed_chunk_is_eot_and_decline_not_incomplete() {
  let mut inp = within(" ", 64, false).seal();
  let out: Out<'_, usize> = next_select!(&mut inp, {
    SelKind::Int => (span, SelTok::Int(_)) => span.start()
  });
  assert_eq!(out, Err(Failure::Error(SelErr::Eot)));

  let mut inp = within(" ", 64, false).seal();
  let out: Out<'_, ParseAttempt<usize>> = next_try_select!(&mut inp, {
    SelKind::Int => (span, SelTok::Int(_)) => span.start()
  });
  assert_eq!(out, Ok(ParseAttempt::Decline));
}

#[test]
fn select_macro_surface_single_arm_no_trailing_comma() {
  let out: Out<'_, i64> = next_select!(&mut input("7"), {
    SelKind::Int => (_span, SelTok::Int(v)) => v
  });
  assert_eq!(out, Ok(7));
}

#[test]
fn select_macro_surface_or_pattern_arm() {
  for (src, want) in [("7", 1i64), ("7.5", 2i64)] {
    let out: Out<'_, i64> = next_select!(&mut input(src), {
      SelKind::Int => (_span, SelTok::Int(_)) => 1i64,
      SelKind::Float => (_span, SelTok::Float(_) | SelTok::Word) => 2i64
    });
    assert_eq!(out, Ok(want), "source {src:?}");
  }
}

/// The arm has the token's own span.
#[test]
fn select_macro_surface_binds_the_span_into_the_user_arm() {
  let out: Out<'_, (usize, usize, i64)> = next_select!(&mut input("  42"), {
    SelKind::Int => (span, SelTok::Int(v)) => (span.start(), span.end(), v)
  });
  assert_eq!(out, Ok((2, 4, 42)));
}

#[test]
fn try_select_macro_surface_trailing_comma_and_decline() {
  let out: Out<'_, ParseAttempt<i64>> = next_try_select!(&mut input("word"), {
    SelKind::Int => (_span, SelTok::Int(v)) => v,
    SelKind::Float => (_span, SelTok::Float(_)) => 0i64,
  });
  assert_eq!(out, Ok(ParseAttempt::Decline));
}
