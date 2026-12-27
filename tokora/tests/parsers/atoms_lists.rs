//! The two ready-made lists: `separated1` and `list`. See `atoms.rs`.

use crate::{atoms::drive, support::*};

/// Continue-predicate for `separated1`: the next token is an identifier, so it starts
/// another item in a `,`-separated list of names.
fn starts_ident(tok: &Token) -> bool {
  matches!(tok, Token::Ident)
}

/// Stop-predicate for `list`: the next token is the closing brace that ends the
/// list, so the loop stops and leaves the `}` in place.
fn is_close_brace(tok: &Token) -> bool {
  matches!(tok, Token::RBrace)
}

// ── `separated1` (downstream: shape/tests.rs) ─────────────────────────────────────
//
// One-or-more `,`-separated idents (downstream drove `|`; the fixture's separator is the
// comma), leading separator allowed, trailing rejected, at least one required. The
// sources are spaced exactly like downstream's, so every span assertion carries over
// unchanged.

#[test]
fn separated1_three_idents() {
  let out = drive(
    Fatal,
    |inp| {
      let items = separated1::<Comma, _, _, _>(ident(), starts_ident).parse_input(inp)?;
      assert_eq!(items.len(), 3);
      assert_eq!(*items[0].source_ref(), "A");
      assert_eq!(items[0].span(), SimpleSpan::new(0, 1));
      assert_eq!(*items[1].source_ref(), "B");
      assert_eq!(items[1].span(), SimpleSpan::new(4, 5));
      assert_eq!(*items[2].source_ref(), "C");
      assert_eq!(items[2].span(), SimpleSpan::new(8, 9));
      Ok(())
    },
    "A , B , C",
  );
  assert!(out.is_ok());
}

#[test]
fn separated1_allows_leading_separator() {
  let out = drive(
    Fatal,
    |inp| {
      // The leading `,` is consumed and does not count as an item, so the two
      // names remain and their spans skip the leading separator.
      let items = separated1::<Comma, _, _, _>(ident(), starts_ident).parse_input(inp)?;
      assert_eq!(items.len(), 2);
      assert_eq!(*items[0].source_ref(), "A");
      assert_eq!(items[0].span(), SimpleSpan::new(2, 3));
      assert_eq!(*items[1].source_ref(), "B");
      assert_eq!(items[1].span(), SimpleSpan::new(6, 7));
      Ok(())
    },
    ", A , B",
  );
  assert!(out.is_ok());
}

// A trailing separator is unexpected (no `allow_trailing`): the closing `,` with no
// item after it is an unexpected-trailing-separator emit. Under a fail-fast emitter it
// aborts to `Err`; under a collecting emitter it is recorded and the parse threads on
// to return the one item gathered before the trailing separator.
#[test]
fn separated1_trailing_separator_errors() {
  let out = drive(
    Fatal,
    |inp| {
      separated1::<Comma, _, _, _>(ident(), starts_ident)
        .parse_input(inp)
        .map(|_| ())
    },
    "A ,",
  );
  assert!(out.is_err());

  let out = drive(
    Verbose::<E>::new(),
    |inp| {
      let items = separated1::<Comma, _, _, _>(ident(), starts_ident).parse_input(inp)?;
      assert_eq!(items.len(), 1);
      assert_eq!(*items[0].source_ref(), "A");
      assert_eq!(items[0].span(), SimpleSpan::new(0, 1));
      Ok(())
    },
    "A ,",
  );
  assert!(out.is_ok());
}

// At least one item is required: empty input is a too-few emit. Under a fail-fast
// emitter it aborts to `Err`; under a collecting emitter it is recorded and the parse
// returns the empty collection.
#[test]
fn separated1_empty_errors() {
  let out = drive(
    Fatal,
    |inp| {
      separated1::<Comma, _, _, _>(ident(), starts_ident)
        .parse_input(inp)
        .map(|_| ())
    },
    "",
  );
  assert!(out.is_err());

  let out = drive(
    Verbose::<E>::new(),
    |inp| {
      let items = separated1::<Comma, _, _, _>(ident(), starts_ident).parse_input(inp)?;
      assert!(items.is_empty());
      Ok(())
    },
    "",
  );
  assert!(out.is_ok());
}

// ── `list` (downstream: shape/tests.rs) ────────────────────────────────────────
//
// Zero-or-more idents, no separator, stopping at the `}` the stop predicate accepts.
// The accept path asserts each item's slice and span, then commits `CloseBrace` to
// prove `list` stopped before the `}` and left it in place.

#[test]
fn list_three_idents_until_brace() {
  let out = drive(
    Fatal,
    |inp| {
      let items = list(ident(), is_close_brace).parse_input(inp)?;
      assert_eq!(items.len(), 3);
      assert_eq!(*items[0].source_ref(), "a");
      assert_eq!(items[0].span(), SimpleSpan::new(0, 1));
      assert_eq!(*items[1].source_ref(), "b");
      assert_eq!(items[1].span(), SimpleSpan::new(2, 3));
      assert_eq!(*items[2].source_ref(), "c");
      assert_eq!(items[2].span(), SimpleSpan::new(4, 5));
      // The `}` was the stop token, left in place, so the committed closer parses it.
      let close = punct::<CloseBrace, _>().parse_input(inp)?;
      assert_eq!(close.span(), &SimpleSpan::new(6, 7));
      Ok(())
    },
    "a b c }",
  );
  assert!(out.is_ok());
}

// An immediate stop yields an empty list with the stop token left in place — the
// zero-or-more lower bound, with no diagnostic.
#[test]
fn list_empty_leaves_stop_token() {
  let out = drive(
    Fatal,
    |inp| {
      let items = list(ident(), is_close_brace).parse_input(inp)?;
      assert!(items.is_empty());
      let close = punct::<CloseBrace, _>().parse_input(inp)?;
      assert_eq!(close.span(), &SimpleSpan::new(0, 1));
      Ok(())
    },
    "}",
  );
  assert!(out.is_ok());
}

// The observation each differential row compares is `(drove, item count, diagnostic spans,
// tokens left unconsumed)`. That last part is the one a count and a diagnostic list cannot
// express: a delegate returning the right items while swallowing the stop token the free
// function leaves in place produced an identical tuple and passed.
//
fn remaining<'inp>(
  inp: &mut Input<'inp, ParserContext<'inp, TestLexer<'inp>, E, Verbose<E>>>,
) -> Vec<(SimpleSpan, String)> {
  let mut out = Vec::new();
  while let Ok(Some(tok)) = inp.next() {
    out.push((*tok.span_ref(), format!("{:?}", tok.data())));
  }
  out
}

// Every diagnostic span the collecting emitter recorded, in span order — `errors` is a
// `BTreeMap`, so the keys come out sorted and the comparison is stable. Used to compare a
// fluent form against the free function it delegates to on inputs where the two could
// diverge in *which* diagnostic they raise rather than in how many items they return.
fn error_spans<'inp>(
  inp: &mut Input<'inp, ParserContext<'inp, TestLexer<'inp>, E, Verbose<E>>>,
) -> Vec<SimpleSpan> {
  inp.emitter().errors().map(|(span, _)| *span).collect()
}

// ── The fluent forms of the two list atoms ────────────────────────────────
//
// `list_until` and `separated1_by` are method forms delegating to `list` and
// `separated1`. They shipped with no cell of their own: nothing in the suite called
// either, so delegating to the wrong free function, or routing an argument wrongly,
// would not have shown up anywhere. Each cell asserts the method form produces what
// the free function it is named after produces, including where it stops.

#[test]
fn list_until_is_the_method_form_of_list() {
  let out = drive(
    Fatal,
    |inp| {
      let items = ident().list_until(is_close_brace).parse_input(inp)?;
      assert_eq!(items.len(), 3);
      assert_eq!(*items[0].source_ref(), "a");
      assert_eq!(items[0].span(), SimpleSpan::new(0, 1));
      assert_eq!(*items[2].source_ref(), "c");
      assert_eq!(items[2].span(), SimpleSpan::new(4, 5));
      // The stop token is left in place, exactly as the free function leaves it.
      let close = punct::<CloseBrace, _>().parse_input(inp)?;
      assert_eq!(close.span(), &SimpleSpan::new(6, 7));
      Ok(())
    },
    "a b c }",
  );
  assert!(out.is_ok());

  // The same matrix the `separated1_by` cell carries, and for the same reason. This one's
  // single row does discriminate in both directions — a stop-predicate forced to `true`
  // yields no items and one forced to `false` never stops, and each fails the row above —
  // but that is a property of the two mutations that happened to be tried, not of the cell.
  // Comparing against the free function across inputs where stopping is and is not
  // reachable does not depend on guessing the mutation.
  for src in ["a b c }", "}", "a }", "a b", "", "a", "} a", "a } b"] {
    let by_method = drive(
      Verbose::<E>::new(),
      |inp| {
        let got = ident().list_until(is_close_brace).parse_input(inp);
        let ok = got.is_ok();
        let n = got.map(|v| v.len()).unwrap_or(0);
        Ok((ok, n, error_spans(inp), remaining(inp)))
      },
      src,
    );
    let by_free = drive(
      Verbose::<E>::new(),
      |inp| {
        let got = list(ident(), is_close_brace).parse_input(inp);
        let ok = got.is_ok();
        let n = got.map(|v| v.len()).unwrap_or(0);
        Ok((ok, n, error_spans(inp), remaining(inp)))
      },
      src,
    );
    assert_eq!(
      by_method.is_ok(),
      by_free.is_ok(),
      "method and free must agree on whether {src:?} drives at all"
    );
    if let (Ok(m), Ok(f)) = (by_method, by_free) {
      assert_eq!(m, f, "method and free must agree on {src:?}");
    }
  }
}

#[test]
fn separated1_by_is_the_method_form_of_separated1() {
  let out = drive(
    Fatal,
    |inp| {
      let items = ident()
        .separated1_by::<Comma, _>(starts_ident)
        .parse_input(inp)?;
      assert_eq!(items.len(), 3);
      assert_eq!(*items[0].source_ref(), "A");
      assert_eq!(items[0].span(), SimpleSpan::new(0, 1));
      assert_eq!(*items[1].source_ref(), "B");
      assert_eq!(items[1].span(), SimpleSpan::new(4, 5));
      assert_eq!(*items[2].source_ref(), "C");
      assert_eq!(items[2].span(), SimpleSpan::new(8, 9));
      Ok(())
    },
    "A , B , C",
  );
  assert!(out.is_ok());

  // The row above cannot fail when `peek` is dropped, and that was measured, not supposed:
  // every separator in `A , B , C` is followed by an item, so a predicate that always
  // answers "another item follows" agrees with the real one everywhere on this input. The
  // continue-predicate is only load-bearing where it must DECLINE, and no row exercised
  // that. The matrix below adds the inputs where declining changes the outcome and compares
  // the method against the free function it delegates to, which is the claim the cell's name
  // makes.
  //
  // Its limit, stated as narrowly as it is actually true: a defect present in *both* the
  // method and the free function agrees on every row here and passes. What covers that is
  // only the absolute-assertion cells — the ones that name an expected value instead of
  // comparing two implementations — and they cover it *only for the inputs they name*.
  //
  // The free function's own rows above do not cover it, in a way worth recording: mutating `list`
  // itself to drop the last item whenever input ends at EOF after items passes every cell in this
  // file and every other test in the crate. The differential rows agree because both sides are
  // wrong together, and no absolute cell names that input.
  // `list_stops_at_end_of_input_keeping_every_item` below names it; the limit above is what remains
  // after that.
  for src in [
    "A , B , C",
    "A ,",
    "A , ;",
    "A , , B",
    ", A , B",
    "A",
    "",
    ";",
    "A B",
  ] {
    let by_method = drive(
      Verbose::<E>::new(),
      |inp| {
        let got = ident()
          .separated1_by::<Comma, _>(starts_ident)
          .parse_input(inp);
        let ok = got.is_ok();
        let n = got.map(|v| v.len()).unwrap_or(0);
        Ok((ok, n, error_spans(inp), remaining(inp)))
      },
      src,
    );
    let by_free = drive(
      Verbose::<E>::new(),
      |inp| {
        let got = separated1::<Comma, _, _, _>(ident(), starts_ident).parse_input(inp);
        let ok = got.is_ok();
        let n = got.map(|v| v.len()).unwrap_or(0);
        Ok((ok, n, error_spans(inp), remaining(inp)))
      },
      src,
    );
    assert_eq!(
      by_method.is_ok(),
      by_free.is_ok(),
      "method and free must agree on whether {src:?} drives at all"
    );
    if let (Ok(m), Ok(f)) = (by_method, by_free) {
      assert_eq!(m, f, "method and free must agree on {src:?}");
    }
  }
}

// `list` stopping at the end of input rather than at its stop token, asserted absolutely
// against named values for BOTH the free function and its method form.
//
// This is the cell whose absence made the both-forms limitation worse than documented. The
// differential matrices compare the two implementations against each other, so a defect in
// the shared free function agrees and passes; the pre-existing `list` cells drive `a b c }`
// and `}`, both of which stop at the token, so items-then-EOF was named by no absolute
// assertion anywhere. A `list` that dropped its last item at EOF passed all 6318 tests.
#[test]
fn list_stops_at_end_of_input_keeping_every_item() {
  // The free function.
  let out = drive(
    Fatal,
    |inp| {
      let items = list(ident(), is_close_brace).parse_input(inp)?;
      assert_eq!(items.len(), 2, "both items must survive a stop at EOF");
      assert_eq!(*items[0].source_ref(), "a");
      assert_eq!(items[0].span(), SimpleSpan::new(0, 1));
      assert_eq!(*items[1].source_ref(), "b");
      assert_eq!(items[1].span(), SimpleSpan::new(2, 3));
      Ok(())
    },
    "a b",
  );
  assert!(out.is_ok());

  // The method form, asserted against the same named values rather than against the free
  // function, so a defect shared by both is still caught.
  let out = drive(
    Fatal,
    |inp| {
      let items = ident().list_until(is_close_brace).parse_input(inp)?;
      assert_eq!(items.len(), 2, "both items must survive a stop at EOF");
      assert_eq!(*items[0].source_ref(), "a");
      assert_eq!(items[0].span(), SimpleSpan::new(0, 1));
      assert_eq!(*items[1].source_ref(), "b");
      assert_eq!(items[1].span(), SimpleSpan::new(2, 3));
      Ok(())
    },
    "a b",
  );
  assert!(out.is_ok());
}
