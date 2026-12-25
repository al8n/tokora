//! Today's `wapi_b` tests over the next layer: the parser forms as a caller writes them.
//!
//! `pinned` has nothing to fix here: the container is a type argument of `collect`. A place begins at
//! the first token that is taken, not where the last one ended. `traced` is the function alone.

use tokora::next::combinator::traced;

use crate::support::*;

type Ctx<'a> = ParserContext<'a, TestLexer<'a>, E, Silent>;

fn parse_num<'inp>(inp: &mut Input<'inp, Ctx<'inp>>) -> PResult<'inp, i64, Ctx<'inp>> {
  expect(|t: &Token| {
    if matches!(t, Token::Num(_)) {
      Ok(())
    } else {
      Err(Expected::one(TokenKind::Num))
    }
  })
  .parse_input(inp)
  .map(|t| match t {
    Token::Num(n) => n,
    _ => unreachable!(),
  })
}

// ── Decisions over the next token ───────────────────────────────────────────

#[test]
fn while_head_drives_a_repetition_with_no_turbofish() {
  fn parse<'inp>(inp: &mut Input<'inp, Ctx<'inp>>) -> PResult<'inp, Vec<i64>, Ctx<'inp>> {
    parse_num
      .repeated_while(while_head(|t: &Token| matches!(t, Token::Num(_))))
      .collect()
      .parse_input(inp)
  }

  // Stops at a head that fails the predicate...
  let got: Vec<i64> = run_silent(parse, "1 2 3 ;").unwrap();
  assert_eq!(got, vec![1, 2, 3]);

  // ...and at end of input, which is the arm a `_ => Continue` body would get wrong.
  let got: Vec<i64> = run_silent(parse, "1 2").unwrap();
  assert_eq!(got, vec![1, 2]);

  // An immediately-failing head yields nothing and consumes nothing.
  let got: Vec<i64> = run_silent(parse, ";").unwrap();
  assert_eq!(got, Vec::<i64>::new());
}

#[test]
fn while_kind_drives_a_repetition_with_zero_annotation() {
  // No `|t: &Token|` ascription and no turbofish: `while_kind` takes the kind by value,
  // so nothing has to be inferred through an impl-side `Fn` bound.
  fn parse<'inp>(inp: &mut Input<'inp, Ctx<'inp>>) -> PResult<'inp, Vec<i64>, Ctx<'inp>> {
    parse_num
      .repeated_while(while_kind(TokenKind::Num))
      .collect()
      .parse_input(inp)
  }

  let got: Vec<i64> = run_silent(parse, "4 5 +").unwrap();
  assert_eq!(got, vec![4, 5]);

  let got: Vec<i64> = run_silent(parse, "").unwrap();
  assert_eq!(got, Vec::<i64>::new());
}

#[test]
fn while_head_reads_until_with_one_bang() {
  // The cut `until_head` adapter, written as the control that replaces it: the "until"
  // reading survives as a negated predicate, which is why no second adapter ships.
  fn parse<'inp>(inp: &mut Input<'inp, Ctx<'inp>>) -> PResult<'inp, Vec<i64>, Ctx<'inp>> {
    parse_num
      .repeated_while(while_head(|t: &Token| !matches!(t, Token::Semi)))
      .collect()
      .parse_input(inp)
  }

  let got: Vec<i64> = run_silent(parse, "7 8 ;").unwrap();
  assert_eq!(got, vec![7, 8]);
}

#[test]
fn peek_then_head_sees_the_head_by_reference_or_none_at_end_of_input() {
  use std::cell::Cell;

  thread_local! {
    static SEEN: Cell<Option<Option<TokenKind>>> = const { Cell::new(None) };
  }

  fn parse<'inp>(inp: &mut Input<'inp, Ctx<'inp>>) -> PResult<'inp, i64, Ctx<'inp>> {
    // The look gives the head itself.
    parse_num
      .peek_then(|ahead: &mut Ahead<'_, 'inp, Ctx<'inp>>| {
        let head = ahead.head()?;
        SEEN.with(|c| c.set(Some(head.as_ref().map(|head| head.token().kind()))));
        match head {
          Some(head) if matches!(head.token(), Token::Num(_)) => Ok(()),
          _ => Err(Failure::Error(E)),
        }
      })
      .parse_input(inp)
  }

  SEEN.with(|c| c.set(None));
  let got = run_silent(parse, "9").unwrap();
  assert_eq!(got, 9);
  assert_eq!(
    SEEN.with(Cell::take),
    Some(Some(TokenKind::Num)),
    "the hook saw the head itself, not a window"
  );

  SEEN.with(|c| c.set(None));
  assert!(
    run_silent(parse, "").is_err(),
    "an empty input reaches the hook's `None` arm"
  );
  assert_eq!(
    SEEN.with(Cell::take),
    Some(None),
    "end of input is `None`, not an empty window the hook has to interrogate"
  );
}

// ── Three-way speculation and the span bracket ───────────────────────────────

#[test]
fn attempt_parse_rolls_a_decline_back_so_the_token_is_seen_again() {
  fn parse<'inp>(
    inp: &mut Input<'inp, Ctx<'inp>>,
  ) -> PResult<'inp, (ParseAttempt<i64>, i64), Ctx<'inp>> {
    // The speculation consumes a token and THEN declines. If the decline committed
    // instead of rolling back, the follow-up parse would see the second number.
    let attempt = inp.attempt_parse(|inp| {
      let _eaten = parse_num(inp)?;
      Ok(ParseAttempt::<i64>::Decline)
    })?;
    let after = parse_num(inp)?;
    Ok((attempt, after))
  }

  let (attempt, after) = run_silent(parse, "1 2").unwrap();
  assert_eq!(attempt, ParseAttempt::Decline);
  assert_eq!(
    after, 1,
    "a declined attempt rolled back, so the follow-up parse re-reads the FIRST number"
  );
}

#[test]
fn attempt_parse_keeps_an_accept_and_propagates_an_error_after_rolling_back() {
  // Accept commits: the follow-up parse reads the second number.
  fn accept<'inp>(inp: &mut Input<'inp, Ctx<'inp>>) -> PResult<'inp, (i64, i64), Ctx<'inp>> {
    let taken = inp.attempt_parse(|inp| parse_num(inp).map(ParseAttempt::Accept))?;
    let after = parse_num(inp)?;
    Ok((taken.unwrap_accept(), after))
  }
  let (taken, after) = run_silent(accept, "1 2").unwrap();
  assert_eq!((taken, after), (1, 2));

  // `Err` rolls back too, and the error arrives untouched.
  fn err<'inp>(inp: &mut Input<'inp, Ctx<'inp>>) -> PResult<'inp, i64, Ctx<'inp>> {
    let outcome = inp.attempt_parse(|inp| {
      let _eaten = parse_num(inp)?;
      Err::<ParseAttempt<i64>, _>(Failure::Error(E))
    });
    assert!(outcome.is_err(), "the closure's error propagates");
    parse_num(inp)
  }
  let after = run_silent(err, "1 2").unwrap();
  assert_eq!(
    after, 1,
    "an errored attempt rolled back, so the follow-up parse re-reads the FIRST number"
  );
}

#[test]
fn spanning_reports_exactly_what_the_closure_consumed() {
  fn parse<'inp>(
    inp: &mut Input<'inp, Ctx<'inp>>,
  ) -> PResult<'inp, (usize, usize, i64), Ctx<'inp>> {
    // One leading token is consumed OUTSIDE the bracket, so a body that spanned from the
    // input's start instead of from the cursor would report 0 rather than 1. The start is
    // the previous token's committed END (leading trivia included) — `spanned`'s own
    // bracket, which the next cell pins by comparison rather than by restating.
    let _first = parse_num(inp)?;
    let spanned = inp.spanning(|inp| {
      let a = parse_num(inp)?;
      let b = parse_num(inp)?;
      Ok(a + b)
    })?;
    let (span, sum) = (spanned.span, spanned.data);
    Ok((span.start(), span.end(), sum))
  }

  let (start, end, sum) = run_silent(parse, "1 22 333").unwrap();
  assert_eq!(
    (start, end, sum),
    (2, 8, 355),
    "the span brackets exactly what the closure consumed, from the cursor it started at"
  );
}

#[test]
fn spanning_agrees_with_the_spanned_combinator() {
  // The two spellings must not be able to disagree — `spanning` is `spanned`'s bracket,
  // written imperatively.
  fn imperative<'inp>(
    inp: &mut Input<'inp, Ctx<'inp>>,
  ) -> PResult<'inp, (usize, usize), Ctx<'inp>> {
    let span = inp.spanning(parse_num)?.span;
    Ok((span.start(), span.end()))
  }
  fn combinator<'inp>(
    inp: &mut Input<'inp, Ctx<'inp>>,
  ) -> PResult<'inp, (usize, usize), Ctx<'inp>> {
    let out: Spanned<i64, _> = parse_num.spanned().parse_input(inp)?;
    Ok((out.span_ref().start(), out.span_ref().end()))
  }

  let a = run_silent(imperative, "  42").unwrap();
  let b = run_silent(combinator, "  42").unwrap();
  assert_eq!(
    a, b,
    "the imperative and combinator spellings cannot disagree — same bracket"
  );
  assert_eq!(a, (2, 4), "and both begin at the first token taken");
}

// ── `into_option` and `attempt!` ─────────────────────────────────────────────

#[test]
fn into_option_projects_both_arms() {
  assert_eq!(ParseAttempt::Accept(7i64).into_option(), Some(7));
  assert_eq!(ParseAttempt::<i64>::Decline.into_option(), None);
  // The composition it exists for: the whole of `Option`'s vocabulary, without an
  // alias per method on `ParseAttempt`.
  assert_eq!(
    ParseAttempt::<i64>::Decline.into_option().ok_or("declined"),
    Err("declined")
  );
}

#[test]
fn attempt_macro_propagates_a_decline_and_carries_an_accept() {
  fn try_num<'inp>(
    inp: &mut Input<'inp, Ctx<'inp>>,
  ) -> PResult<'inp, ParseAttempt<i64>, Ctx<'inp>> {
    inp
      .try_expect(|t| matches!(t.data(), Token::Num(_)))
      .map(|o| {
        o.map(|tok| match tok.into_data() {
          Token::Num(n) => ParseAttempt::Accept(n),
          _ => unreachable!(),
        })
        .unwrap_or(ParseAttempt::Decline)
      })
  }

  // Two tentative steps in sequence: the second's decline must exit the production as
  // a decline, not as an error and not as a half-built value.
  fn try_pair<'inp>(
    inp: &mut Input<'inp, Ctx<'inp>>,
  ) -> PResult<'inp, ParseAttempt<(i64, i64)>, Ctx<'inp>> {
    let a = tokora::attempt!(try_num(inp));
    let b = tokora::attempt!(try_num(inp));
    Ok(ParseAttempt::Accept((a, b)))
  }

  let got = run_silent(try_pair, "1 2").unwrap();
  assert_eq!(got, ParseAttempt::Accept((1, 2)));

  let got = run_silent(try_pair, "1 ;").unwrap();
  assert_eq!(
    got,
    ParseAttempt::Decline,
    "the second step's decline propagates out of the production"
  );

  let got = run_silent(try_pair, ";").unwrap();
  assert_eq!(got, ParseAttempt::Decline, "so does the first step's");
}

// ── Output pinning and the fluent parity set ─────────────────────────────────

// The name of a label shows where it goes: under `Verbose`, with what is told inside.
#[test]
fn fluent_labelled_matches_the_free_function() {
  type VCtx<'a> = ParserContext<'a, TestLexer<'a>, E, Verbose<E>>;

  fn num_v<'inp>(inp: &mut Input<'inp, VCtx<'inp>>) -> PResult<'inp, i64, VCtx<'inp>> {
    expect(|t: &Token| {
      if matches!(t, Token::Num(_)) {
        Ok(())
      } else {
        Err(Expected::one(TokenKind::Num))
      }
    })
    .parse_input(inp)
    .map(|t| match t {
      Token::Num(n) => n,
      _ => unreachable!(),
    })
  }

  fn method<'inp>(inp: &mut Input<'inp, VCtx<'inp>>) -> PResult<'inp, i64, VCtx<'inp>> {
    num_v.labelled("number").parse_input(inp)
  }
  fn free<'inp>(inp: &mut Input<'inp, VCtx<'inp>>) -> PResult<'inp, i64, VCtx<'inp>> {
    labelled("number", num_v).parse_input(inp)
  }

  // The success path first: the wrapper must not disturb the parse it wraps.
  let a = run_verbose(method, "5").unwrap();
  let b = run_verbose(free, "5").unwrap();
  assert_eq!((a, b), (5, 5));

  // Then the path that carries the name. A label is stamped onto diagnostics *emitted*
  // inside the scope — a returned `Err` is not one — so the wrapped sub-parser emits one
  // explicitly, which is what the emitter suite's own label cell does. The recording is
  // read through `inp.emitter()` during the parse, the only point it is reachable.
  fn marker<'inp>(inp: &mut Input<'inp, VCtx<'inp>>) -> PResult<'inp, (), VCtx<'inp>> {
    inp.emit(SimpleSpan::new(0usize, 1usize), E)
  }
  fn recorded<'inp>(
    inp: &mut Input<'inp, VCtx<'inp>>,
  ) -> PResult<'inp, Vec<&'static str>, VCtx<'inp>> {
    Ok(
      inp
        .emitter()
        .diagnostics()
        .flat_map(|told| told.labels().iter().copied())
        .collect(),
    )
  }
  // Two names, so that a constant cannot pass, with blanks at both ends, so that a trimmed one cannot.
  const ALPHA: &str = " alpha 1 ";
  const BETA: &str = " beta 2 ";

  fn probe_method_alpha<'inp>(
    inp: &mut Input<'inp, VCtx<'inp>>,
  ) -> PResult<'inp, Vec<&'static str>, VCtx<'inp>> {
    let _ = marker.labelled(ALPHA).parse_input(inp);
    recorded(inp)
  }
  fn probe_method_beta<'inp>(
    inp: &mut Input<'inp, VCtx<'inp>>,
  ) -> PResult<'inp, Vec<&'static str>, VCtx<'inp>> {
    let _ = marker.labelled(BETA).parse_input(inp);
    recorded(inp)
  }
  fn probe_free_alpha<'inp>(
    inp: &mut Input<'inp, VCtx<'inp>>,
  ) -> PResult<'inp, Vec<&'static str>, VCtx<'inp>> {
    let _ = labelled(ALPHA, marker).parse_input(inp);
    recorded(inp)
  }

  let method_alpha = run_verbose(probe_method_alpha, ";").unwrap();
  let method_beta = run_verbose(probe_method_beta, ";").unwrap();
  let free_alpha = run_verbose(probe_free_alpha, ";").unwrap();

  assert_eq!(
    method_alpha,
    vec![ALPHA],
    "the fluent form must record the caller's name exactly, not a re-slice of it"
  );
  assert_eq!(
    method_beta,
    vec![BETA],
    "a second, different name must be recorded too — one row cannot tell routing from a constant"
  );
  assert_eq!(
    method_alpha, free_alpha,
    "the fluent form must record exactly what the free function records"
  );
}

#[test]
fn fluent_traced_is_the_identity_on_the_parse_it_wraps() {
  // With `trace` off this is literally the identity function; with it on it wraps.
  // Either way the parse it wraps must be unchanged, which is the only claim that
  // holds at both feature points.
  fn parse<'inp>(inp: &mut Input<'inp, Ctx<'inp>>) -> PResult<'inp, i64, Ctx<'inp>> {
    traced("number", parse_num).parse_input(inp)
  }
  let got = run_silent(parse, "6").unwrap();
  assert_eq!(got, 6);

  // With `trace` on the name is kept, and `Debug` shows it: the exact string, so that a name that
  // was cut or trimmed would differ. A function pointer stands for the parser, since a function
  // item has no `Debug`.
  #[cfg(feature = "trace")]
  {
    type NumFn = for<'inp> fn(&mut Input<'inp, Ctx<'inp>>) -> PResult<'inp, i64, Ctx<'inp>>;
    let f: NumFn = parse_num;

    const ALPHA: &str = " alpha 1 ";
    const BETA: &str = " beta 2 ";
    let alpha = format!("{:?}", traced(ALPHA, f));
    let beta = format!("{:?}", traced(BETA, f));
    assert!(alpha.contains(&format!("{ALPHA:?}")), "got {alpha}");
    assert!(beta.contains(&format!("{BETA:?}")), "got {beta}");
    assert_ne!(alpha, beta);
  }
}

#[test]
fn fluent_opt_matches_the_free_function() {
  fn try_num<'inp>(
    inp: &mut Input<'inp, Ctx<'inp>>,
  ) -> PResult<'inp, ParseAttempt<i64>, Ctx<'inp>> {
    inp
      .try_expect(|t| matches!(t.data(), Token::Num(_)))
      .map(|o| {
        o.map(|tok| match tok.into_data() {
          Token::Num(n) => ParseAttempt::Accept(n),
          _ => unreachable!(),
        })
        .unwrap_or(ParseAttempt::Decline)
      })
  }

  fn method<'inp>(inp: &mut Input<'inp, Ctx<'inp>>) -> PResult<'inp, Option<i64>, Ctx<'inp>> {
    try_num.opt().parse_input(inp)
  }
  fn free<'inp>(inp: &mut Input<'inp, Ctx<'inp>>) -> PResult<'inp, Option<i64>, Ctx<'inp>> {
    opt(try_num).parse_input(inp)
  }

  for src in ["7", ";"] {
    let a = run_silent(method, src);
    let b = run_silent(free, src);
    assert_eq!(a.unwrap(), b.unwrap(), "source {src:?}");
  }
  assert_eq!(run_silent(method, "7").unwrap(), Some(7));
  assert_eq!(run_silent(method, ";").unwrap(), None);
}

// ── `syntax_kinds!`, exercised from OUTSIDE the crate ────────────────────────
//
// The macro's failure mode is a consumer-side one: a `macro_rules!` body does not
// name `KindValidator` until it is expanded, so tokora's own `cargo check` is
// green even when the expansion cannot compile. These cells expand it in an
// integration target, which is the position a real consumer occupies.

#[cfg(feature = "rowan_0_17")]
tokora::syntax_kinds! {
  /// A three-kind dialect, declared the way a consumer declares one.
  pub enum ProbeKinds {
    /// The first kind — raw 0.
    Name,
    Int,
    Document,
  }
}

#[cfg(feature = "rowan_0_17")]
#[test]
fn syntax_kinds_numbers_by_declaration_order_and_inverts_checked() {
  assert_eq!(ProbeKinds::COUNT, 3);
  assert_eq!(
    (
      ProbeKinds::Name.raw(),
      ProbeKinds::Int.raw(),
      ProbeKinds::Document.raw()
    ),
    (0, 1, 2)
  );
  assert_eq!(
    ProbeKinds::ALL,
    [ProbeKinds::Name, ProbeKinds::Int, ProbeKinds::Document],
    "ALL is declaration order — the property consumers index into"
  );

  // Round-trips inside the space...
  for k in ProbeKinds::ALL {
    assert_eq!(ProbeKinds::from_raw(k.raw()), Some(k));
  }
  // ...and refuses everything outside it, including the reserved band.
  assert_eq!(
    ProbeKinds::from_raw(3),
    None,
    "the boundary, one past the last"
  );
  assert_eq!(
    ProbeKinds::from_raw(u16::MAX),
    None,
    "the reserved tombstone"
  );
}

#[cfg(feature = "rowan_0_17")]
#[test]
fn syntax_kinds_validator_and_the_sink_profile_cannot_disagree() {
  use tokora::next::cst::CstProfile;

  fn map(k: &ProbeKinds, _: &str) -> u16 {
    k.raw()
  }

  // Every declared kind is admitted by the generated validator, as read by the
  // profile's own construction-time enforcement.
  for k in ProbeKinds::ALL {
    let profile = CstProfile::new(
      map as fn(&ProbeKinds, &str) -> u16,
      ProbeKinds::validator(),
      k.raw(),
      k.raw(),
    );
    let _ = profile;
  }

  // A kind one past the declaration is refused where the mistake is, not one
  // materialization later. This is the cell that fails if `validator()` is
  // generated from anything other than `COUNT` — `accept_all()` passes it green.
  let refused = std::panic::catch_unwind(|| {
    CstProfile::new(
      map as fn(&ProbeKinds, &str) -> u16,
      ProbeKinds::validator(),
      ProbeKinds::COUNT,
      0,
    )
  });
  assert!(
    refused.is_err(),
    "an undeclared kind must not reach a sink through a profile built from this \
     declaration's own validator"
  );
}
