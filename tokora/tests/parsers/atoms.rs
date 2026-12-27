//! The dialect-free atom surface: the `ComposableEmitter`/`ComposableParseContext` bundles and the
//! policy atoms promoted from downstream-parser (W-MOVE).
//!
//! The cases are ported one-for-one from the downstream-side suites (`combinator/tests.rs`
//! for the bundle gate, `combinator/shape/tests.rs` for the atoms), with the fixtures
//! adapted from downstream's GraphQL lexers to the shared `common` logos fixture: downstream's
//! three-source matrix (`str`/`[u8]`/`Bytes`) collapses to the fixture's `str`, its two
//! dialects collapse to `TestLexer` driven under two context shapes, and its `@`/`|`
//! tokens map to the fixture's `,`/`;` punctuators. Every assertion is otherwise the
//! same as the downstream original it pins.

use crate::support::*;

// The atoms' item parser is `ident()`, which classifies through
// `IdentifierToken`; the shared fixture token only wires `PunctuatorToken`, so the
// identifier facet lives here with the one suite that needs it.
impl IdentifierToken<'_> for Token {
  fn is_identifier(&self) -> bool {
    matches!(self, Token::Ident)
  }
}

// ── The atom harness (downstream: shape/tests.rs) ─────────────────────────────────
//
// The port of downstream's `drive_str`, the surviving arm of its `drive_all!` source
// matrix: one concrete lexer, still generic over the emitter, so the same closure
// runs under a fail-fast `Fatal` and a collecting `Verbose` context.

pub(crate) fn drive<'inp, O, Em>(
  emitter: Em,
  f: impl FnOnce(&mut In<'inp, E, Em>) -> Result<O, Failure<E>>,
  input: &'inp str,
) -> Result<O, E>
where
  Em: Emitter<'inp, TestLexer<'inp>, E> + 'inp,
{
  f(&mut In::new(input, emitter)).map_err(|failure| failure.error().expect("no stop"))
}

pub(crate) type In<'inp, E, Em> = Input<'inp, ParserContext<'inp, TestLexer<'inp>, E, Em>>;

// ── `peek_kind` (downstream: shape/tests.rs) ──────────────────────────────────────
//
// Reports the next kind without consuming, so the same peek repeats and a committed
// atom still parses the leftover; end of input peeks as `None`. Downstream peeked an `@`;
// the fixture's stand-in punctuator is the comma.

#[test]
fn peek_kind_reports_comma_twice_then_comma_parses() {
  let out = drive(
    Fatal,
    |inp| {
      let first = peek_kind(inp)?;
      let second = peek_kind(inp)?;
      assert_eq!(first, Some(TokenKind::Comma));
      assert_eq!(first, second);
      // Peeking consumed nothing, so the committed `Comma` atom pulls the `,` straight
      // off the input; its span proves the leftover and that peeking left it in place.
      let comma = punct::<Comma, _>().parse_input(inp)?;
      assert_eq!(comma.span(), &SimpleSpan::new(0, 1));
      Ok(())
    },
    ",x",
  );
  assert!(out.is_ok());
}

#[test]
fn peek_kind_none_on_empty_input() {
  let out = drive(Fatal, peek_kind, "");
  assert!(matches!(out, Ok(None)));
}

// ── `opt` (downstream: shape/tests.rs) ────────────────────────────────────────────
//
// An accepted `try_`-attempt becomes `Some`, a decline becomes `None` with the
// leftover left in place for the next atom. Downstream lifted `try_at` over `@`/`:`; the
// fixture's stand-ins are the comma and the semicolon.

#[test]
fn opt_try_comma_accepts_comma() {
  let out = drive(
    Fatal,
    |inp| {
      let opt_comma = opt(punct::<Comma, _>()).parse_input(inp)?;
      assert!(opt_comma.is_some());
      let comma = opt_comma.unwrap();
      assert_eq!(comma.span(), &SimpleSpan::new(0, 1));
      Ok(())
    },
    ",",
  );
  assert!(out.is_ok());
}

#[test]
fn opt_try_comma_declines_on_semicolon_and_leaves_it() {
  let out = drive(
    Fatal,
    |inp| {
      let declined = opt(punct::<Comma, _>()).parse_input(inp)?.is_none();
      // The `;` is untouched, so the committed `Semicolon` atom parses it; its span
      // proves the leftover's type and that the decline consumed nothing.
      let semi = punct::<Semicolon, _>().parse_input(inp)?;
      assert_eq!(semi.span(), &SimpleSpan::new(0, 1));
      Ok(declined)
    },
    ";",
  );
  assert!(matches!(out, Ok(true)));
}

// ── Delimited shapes (downstream: shape/tests.rs) ─────────────────────────────────
//
// `parens`/`braces`/`brackets`/`angles` commit the opener, run the inner sub-parser,
// commit the closer, and wrap the three in a `Delimited` spanning the whole construct;
// the generic `delimited::<D>` does the same through the `Delimiter` pair type. The
// accept paths assert the wrapped data (slice and span), each delimiter's span, and the
// construct span; the unterminated paths run under both emitter modes. Downstream's `ident`
// inner becomes the fixture's `ident()`.

/// An inner sub-parser that records one non-fatal diagnostic and then yields `()`. Under
/// a fail-fast emitter the emit is fatal and this errors; under a collecting emitter the
/// diagnostic is recorded, the emit recovers, and this returns `Ok` — so an enclosing
/// delimited atom threads on to commit its closer. It is a bare `fn` so the atom's
/// higher-order bound pins the lexer for the emitter call, the way the atom fns compose.
fn emit_then_recover<'inp, Em>(inp: &mut In<'inp, E, Em>) -> Result<(), Failure<E>>
where
  Em: Emitter<'inp, TestLexer<'inp>, E>,
{
  inp.emit(SimpleSpan::new(0, 0), E)?;
  Ok(())
}

#[test]
fn braces_wrap_ident() {
  let out = drive(
    Fatal,
    |inp| {
      let delimited = braces(ident()).parse_input(inp)?;
      assert_eq!(*delimited.data().source_ref(), "x");
      assert_eq!(delimited.data().span(), SimpleSpan::new(1, 2));
      assert_eq!(delimited.span(), SimpleSpan::new(0, 3));
      assert_eq!(delimited.open_ref().span(), &SimpleSpan::new(0, 1));
      assert_eq!(delimited.close_ref().span(), &SimpleSpan::new(2, 3));
      Ok(())
    },
    "{x}",
  );
  assert!(out.is_ok());
}

#[test]
fn parens_wrap_ident() {
  let out = drive(
    Fatal,
    |inp| {
      let delimited = parens(ident()).parse_input(inp)?;
      assert_eq!(*delimited.data().source_ref(), "x");
      assert_eq!(delimited.data().span(), SimpleSpan::new(1, 2));
      assert_eq!(delimited.span(), SimpleSpan::new(0, 3));
      assert_eq!(delimited.open_ref().span(), &SimpleSpan::new(0, 1));
      assert_eq!(delimited.close_ref().span(), &SimpleSpan::new(2, 3));
      Ok(())
    },
    "(x)",
  );
  assert!(out.is_ok());
}

#[test]
fn brackets_wrap_ident() {
  let out = drive(
    Fatal,
    |inp| {
      let delimited = brackets(ident()).parse_input(inp)?;
      assert_eq!(*delimited.data().source_ref(), "x");
      assert_eq!(delimited.data().span(), SimpleSpan::new(1, 2));
      assert_eq!(delimited.span(), SimpleSpan::new(0, 3));
      assert_eq!(delimited.open_ref().span(), &SimpleSpan::new(0, 1));
      assert_eq!(delimited.close_ref().span(), &SimpleSpan::new(2, 3));
      Ok(())
    },
    "[x]",
  );
  assert!(out.is_ok());
}

// An empty group with an `opt(ident())` inner yields `None` inside, proving the
// inner runs between the delimiters and that a declining inner leaves the closer for the
// atom to commit.
#[test]
fn braces_empty_with_opt_inner_yields_none() {
  let out = drive(
    Fatal,
    |inp| {
      let delimited = braces(opt(ident())).parse_input(inp)?;
      assert!(delimited.data().is_none());
      assert_eq!(delimited.span(), SimpleSpan::new(0, 2));
      assert_eq!(delimited.open_ref().span(), &SimpleSpan::new(0, 1));
      assert_eq!(delimited.close_ref().span(), &SimpleSpan::new(1, 2));
      Ok(())
    },
    "{}",
  );
  assert!(out.is_ok());
}

// Unterminated groups: the inner consumes the `a` ident, then the missing closer reports the
// opener as `Unclosed` through the emitter. A fail-fast emitter turns it into `Err`; a
// collecting emitter records it and recovers, yielding the group with a synthesized closer —
// so Fatal returns `Err` and Verbose returns `Ok`. (Before the shape-Unclosed fix both modes
// returned `Err`.)

#[test]
fn braces_unterminated_reports_unclosed() {
  let out = drive(
    Fatal,
    |inp| braces(ident()).parse_input(inp).map(|_| ()),
    "{a",
  );
  assert!(out.is_err(), "fatal: Unclosed becomes Err");
  let out = drive(
    Verbose::<E>::new(),
    |inp| braces(ident()).parse_input(inp).map(|_| ()),
    "{a",
  );
  assert!(out.is_ok(), "verbose: records Unclosed and recovers");
}

#[test]
fn parens_unterminated_reports_unclosed() {
  let out = drive(
    Fatal,
    |inp| parens(ident()).parse_input(inp).map(|_| ()),
    "(a",
  );
  assert!(out.is_err(), "fatal: Unclosed becomes Err");
  let out = drive(
    Verbose::<E>::new(),
    |inp| parens(ident()).parse_input(inp).map(|_| ()),
    "(a",
  );
  assert!(out.is_ok(), "verbose: records Unclosed and recovers");
}

#[test]
fn brackets_unterminated_reports_unclosed() {
  let out = drive(
    Fatal,
    |inp| brackets(ident()).parse_input(inp).map(|_| ()),
    "[a",
  );
  assert!(out.is_err(), "fatal: Unclosed becomes Err");
  let out = drive(
    Verbose::<E>::new(),
    |inp| brackets(ident()).parse_input(inp).map(|_| ()),
    "[a",
  );
  assert!(out.is_ok(), "verbose: records Unclosed and recovers");
}

// The collecting-mode recovery continuation: an inner sub-parser that records a non-fatal
// diagnostic and then yields. Under a fail-fast emitter the emit is fatal, so `braces`
// aborts before the closer and returns `Err`. Under a collecting emitter the emit is
// recorded and recovers, so the inner returns `Ok`, `braces` threads on to commit the `}`
// closer, and it returns the delimited construct spanning `{}`.
#[test]
fn braces_thread_collecting_mode_inner_emit() {
  let out = drive(
    Fatal,
    |inp| braces(emit_then_recover).parse_input(inp).map(|_| ()),
    "{}",
  );
  assert!(out.is_err());
  let out = drive(
    Verbose::<E>::new(),
    |inp| {
      let delimited = braces(emit_then_recover).parse_input(inp)?;
      assert_eq!(delimited.span(), SimpleSpan::new(0, 2));
      assert_eq!(delimited.open_ref().span(), &SimpleSpan::new(0, 1));
      assert_eq!(delimited.close_ref().span(), &SimpleSpan::new(1, 2));
      Ok(())
    },
    "{}",
  );
  assert!(out.is_ok());
}

// New coverage: `angles` (the pair with no downstream-side dialect vehicle) over the fixture,
// which wires both capability routes for `<`/`>`.
#[test]
fn angles_wrap_ident() {
  let out = drive(
    Fatal,
    |inp| {
      let delimited = angles(ident()).parse_input(inp)?;
      assert_eq!(*delimited.data().source_ref(), "x");
      assert_eq!(delimited.data().span(), SimpleSpan::new(1, 2));
      assert_eq!(delimited.span(), SimpleSpan::new(0, 3));
      assert_eq!(delimited.open_ref().span(), &SimpleSpan::new(0, 1));
      assert_eq!(delimited.close_ref().span(), &SimpleSpan::new(2, 3));
      Ok(())
    },
    "<x>",
  );
  assert!(out.is_ok());
}

#[test]
fn angles_unterminated_reports_unclosed() {
  let out = drive(
    Fatal,
    |inp| angles(ident()).parse_input(inp).map(|_| ()),
    "<a",
  );
  assert!(out.is_err(), "fatal: Unclosed becomes Err");
  let out = drive(
    Verbose::<E>::new(),
    |inp| angles(ident()).parse_input(inp).map(|_| ()),
    "<a",
  );
  assert!(out.is_ok(), "verbose: records Unclosed and recovers");
}

// The `≡` proof: the generic `delimited::<Paren, …>` over `(x)` yields the same data and
// spans as `parens` (test `parens_wrap_ident`) — and, because the built-in pair's
// `OpenValue`/`CloseValue` normalize to the named alias inner types, the same result type.
#[test]
fn delimited_generic_paren_equals_parens() {
  let out = drive(
    Fatal,
    |inp| {
      let d = delimited::<Paren, _>(ident()).parse_input(inp)?;
      assert_eq!(*d.data().source_ref(), "x");
      assert_eq!(d.data().span(), SimpleSpan::new(1, 2));
      assert_eq!(d.span(), SimpleSpan::new(0, 3));
      assert_eq!(d.open_ref().span(), &SimpleSpan::new(0, 1));
      assert_eq!(d.close_ref().span(), &SimpleSpan::new(2, 3));
      Ok(())
    },
    "(x)",
  );
  assert!(out.is_ok());
}

#[test]
fn delimited_method_wraps_ident() {
  let out = drive(
    Fatal,
    |inp| {
      let d = ident().delimited::<Paren>().parse_input(inp)?;
      assert_eq!(*d.data().source_ref(), "x");
      assert_eq!(d.data().span(), SimpleSpan::new(1, 2));
      assert_eq!(d.span(), SimpleSpan::new(0, 3));
      Ok(())
    },
    "(x)",
  );
  assert!(out.is_ok());
}

#[test]
fn delimited_convenience_methods_wrap_idents() {
  let out = drive(
    Fatal,
    |inp| {
      let parens = ident().delimited_by_parens().parse_input(inp)?;
      let braces = ident().delimited_by_braces().parse_input(inp)?;
      let brackets = ident().delimited_by_brackets().parse_input(inp)?;
      let angles = ident().delimited_by_angles().parse_input(inp)?;

      assert_eq!(parens.data().source_ref(), &"a");
      assert_eq!(braces.data().source_ref(), &"b");
      assert_eq!(brackets.data().source_ref(), &"c");
      assert_eq!(angles.data().source_ref(), &"d");
      Ok(())
    },
    "(a){b}[c]<d>",
  );
  assert!(out.is_ok());
}

#[derive(Debug, PartialEq)]
enum Nested<'inp> {
  Name(&'inp str),
  List(Box<Nested<'inp>>),
}

fn nested<'inp, Ctx: TestCx<'inp, E>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Nested<'inp>, Ctx> {
  match peek_kind(inp)? {
    Some(TokenKind::LBracket) => nested
      .delimited::<Bracket>()
      .parse_input(inp)
      .map(|d| Nested::List(Box::new(d.into_data()))),
    _ => ident()
      .parse_input(inp)
      .map(|ident| Nested::Name(ident.source_ref())),
  }
}

#[test]
fn delimited_by_brackets_supports_recursive_generic_parsers() {
  let out = drive(
    Fatal,
    |inp| {
      nested
        .delimited_by_brackets()
        .parse_input(inp)
        .map(|d| Nested::List(Box::new(d.into_data())))
    },
    "[[x]]",
  )
  .unwrap();
  assert_eq!(
    out,
    Nested::List(Box::new(Nested::List(Box::new(Nested::Name("x")))))
  );
}

#[test]
fn delimited_method_eof_reports_typed_unclosed() {
  fn unterminated<'a>(inp: &mut In<'a, ShapeError, Fatal>) -> Result<(), Failure<ShapeError>> {
    ident().delimited::<Paren>().parse_input(inp).map(|_| ())
  }

  let err = run(unterminated, "(a").unwrap_err();
  assert!(matches!(
    err,
    ShapeError::Unclosed { ref name, start: 0 } if name == "()"
  ));
}

// A wrong closer is a hard error carrying the expected close kind. `ShapeError` (local,
// discriminating — the shared `E` is unit) pins that the error IS an `UnexpectedToken`
// naming the close-brace kind, not a fabricated delimiter.
#[test]
fn delimited_wrong_close_reports_unexpected_token() {
  fn wrong_close<'a>(inp: &mut In<'a, ShapeError, Fatal>) -> Result<(), Failure<ShapeError>> {
    delimited::<Brace, _>(ident()).parse_input(inp).map(|_| ())
  }
  let err = run(wrong_close, "{x)").unwrap_err();
  assert!(matches!(
    err,
    ShapeError::Unexpected(Some(TokenKind::RBrace))
  ));
}

// A missing closer at end of input reports the opener as `Unclosed` through the emitter (a
// fail-fast context turns it into `Err`), pinned distinct from the wrong-closer
// unexpected-token path by the same local discriminating error. (Before the shape-Unclosed
// fix this was an `UnexpectedEot`.)
#[test]
fn delimited_eof_reports_unclosed() {
  fn unterminated<'a>(inp: &mut In<'a, ShapeError, Fatal>) -> Result<(), Failure<ShapeError>> {
    delimited::<Paren, _>(ident()).parse_input(inp).map(|_| ())
  }
  let err = run(unterminated, "(a").unwrap_err();
  match err {
    ShapeError::Unclosed { name, start } => {
      assert_eq!(name, "()", "the opener's delimiter-pair name");
      assert_eq!(start, 0, "anchored at the opener");
    }
    other => panic!("missing closer at EOF must be Unclosed, got {other:?}"),
  }
}

// Nesting composes: `braces(brackets(ident))` over `{[x]}` wraps the bracket construct as
// the brace construct's data, each carrying its own delimiter and construct spans.
#[test]
fn nested_delimiters_compose() {
  let out = drive(
    Fatal,
    |inp| {
      let delimited = braces(brackets(ident())).parse_input(inp)?;
      assert_eq!(delimited.span(), SimpleSpan::new(0, 5));
      assert_eq!(delimited.open_ref().span(), &SimpleSpan::new(0, 1));
      assert_eq!(delimited.close_ref().span(), &SimpleSpan::new(4, 5));
      let inner = delimited.data();
      assert_eq!(inner.span(), SimpleSpan::new(1, 4));
      assert_eq!(inner.open_ref().span(), &SimpleSpan::new(1, 2));
      assert_eq!(inner.close_ref().span(), &SimpleSpan::new(3, 4));
      assert_eq!(*inner.data().source_ref(), "x");
      Ok(())
    },
    "{[x]}",
  );
  assert!(out.is_ok());
}

// ── The try_* attempt twins ──────────────────────────────────────────────────
//
// The law: the attempt form declines — `Ok(None)`, zero consumption — iff the opener is
// absent (wrong token or end of input at entry). The moment the opener is consumed the
// parse is committed: inner and closer errors propagate exactly as the committed form's,
// so an unterminated group is an `Err`, never a silent decline. Each shape pins (a) the
// decline-and-leave path — the next committed parse still sees the token — plus the
// EOT-at-entry decline, and (b) the law path: opener present + unterminated → `Err`,
// NOT `None`.

#[test]
fn try_parens_declines_on_wrong_opener_and_leaves_it() {
  let out = drive(
    Fatal,
    |inp| {
      let declined = try_parens(ident()).parse_input(inp)?.is_none();
      // The `{` group is untouched: the committed brace shape parses it whole.
      let d = braces(ident()).parse_input(inp)?;
      assert_eq!(d.span(), SimpleSpan::new(0, 3));
      Ok(declined)
    },
    "{x}",
  );
  assert!(matches!(out, Ok(true)));
  // End of input at entry declines too (the `try_` atoms' EOT convention).
  let out = drive(Fatal, |inp| try_parens(ident()).parse_input(inp), "");
  assert!(matches!(out, Ok(None)));
}

#[test]
fn try_parens_after_opener_is_committed_unterminated_never_declines() {
  // Fatal: committed-then-unterminated reports Unclosed as an `Err`.
  let out = drive(Fatal, |inp| try_parens(ident()).parse_input(inp), "(a");
  assert!(out.is_err());
  // Verbose: it records the Unclosed and recovers with the construct — NOT a silent decline.
  let out = drive(
    Verbose::<E>::new(),
    |inp| try_parens(ident()).parse_input(inp),
    "(a",
  );
  assert!(
    matches!(out, Ok(Some(_))),
    "committed shape recovers under a recovering emitter, never Ok(None)"
  );
}

#[test]
fn try_braces_declines_on_wrong_opener_and_leaves_it() {
  let out = drive(
    Fatal,
    |inp| {
      let declined = try_braces(ident()).parse_input(inp)?.is_none();
      // The `(` group is untouched: the committed paren shape parses it whole.
      let d = parens(ident()).parse_input(inp)?;
      assert_eq!(d.span(), SimpleSpan::new(0, 3));
      Ok(declined)
    },
    "(x)",
  );
  assert!(matches!(out, Ok(true)));
  let out = drive(Fatal, |inp| try_braces(ident()).parse_input(inp), "");
  assert!(matches!(out, Ok(None)));
}

#[test]
fn try_braces_after_opener_is_committed_unterminated_never_declines() {
  let out = drive(Fatal, |inp| try_braces(ident()).parse_input(inp), "{a");
  assert!(out.is_err());
  let out = drive(
    Verbose::<E>::new(),
    |inp| try_braces(ident()).parse_input(inp),
    "{a",
  );
  assert!(
    matches!(out, Ok(Some(_))),
    "committed shape recovers under a recovering emitter, never Ok(None)"
  );
}

#[test]
fn try_brackets_declines_on_wrong_opener_and_leaves_it() {
  let out = drive(
    Fatal,
    |inp| {
      let declined = try_brackets(ident()).parse_input(inp)?.is_none();
      // The `{` group is untouched: the committed brace shape parses it whole.
      let d = braces(ident()).parse_input(inp)?;
      assert_eq!(d.span(), SimpleSpan::new(0, 3));
      Ok(declined)
    },
    "{x}",
  );
  assert!(matches!(out, Ok(true)));
  let out = drive(Fatal, |inp| try_brackets(ident()).parse_input(inp), "");
  assert!(matches!(out, Ok(None)));
}

#[test]
fn try_brackets_after_opener_is_committed_unterminated_never_declines() {
  let out = drive(Fatal, |inp| try_brackets(ident()).parse_input(inp), "[a");
  assert!(out.is_err());
  let out = drive(
    Verbose::<E>::new(),
    |inp| try_brackets(ident()).parse_input(inp),
    "[a",
  );
  assert!(
    matches!(out, Ok(Some(_))),
    "committed shape recovers under a recovering emitter, never Ok(None)"
  );
}

#[test]
fn try_angles_declines_on_wrong_opener_and_leaves_it() {
  let out = drive(
    Fatal,
    |inp| {
      let declined = try_angles(ident()).parse_input(inp)?.is_none();
      // The `(` group is untouched: the committed paren shape parses it whole.
      let d = parens(ident()).parse_input(inp)?;
      assert_eq!(d.span(), SimpleSpan::new(0, 3));
      Ok(declined)
    },
    "(x)",
  );
  assert!(matches!(out, Ok(true)));
  let out = drive(Fatal, |inp| try_angles(ident()).parse_input(inp), "");
  assert!(matches!(out, Ok(None)));
}

#[test]
fn try_angles_after_opener_is_committed_unterminated_never_declines() {
  let out = drive(Fatal, |inp| try_angles(ident()).parse_input(inp), "<a");
  assert!(out.is_err());
  let out = drive(
    Verbose::<E>::new(),
    |inp| try_angles(ident()).parse_input(inp),
    "<a",
  );
  assert!(
    matches!(out, Ok(Some(_))),
    "committed shape recovers under a recovering emitter, never Ok(None)"
  );
}

#[test]
fn try_delimited_generic_declines_on_wrong_opener_and_leaves_it() {
  let out = drive(
    Fatal,
    |inp| {
      let declined = try_delimited::<Brace, _>(ident())
        .parse_input(inp)?
        .is_none();
      // The `(` group is untouched: the committed paren shape parses it whole.
      let d = parens(ident()).parse_input(inp)?;
      assert_eq!(d.span(), SimpleSpan::new(0, 3));
      Ok(declined)
    },
    "(x)",
  );
  assert!(matches!(out, Ok(true)));
  let out = drive(
    Fatal,
    |inp| try_delimited::<Brace, _>(ident()).parse_input(inp),
    "",
  );
  assert!(matches!(out, Ok(None)));
}

#[test]
fn try_delimited_generic_after_opener_is_committed_unterminated_never_declines() {
  let out = drive(
    Fatal,
    |inp| try_delimited::<Paren, _>(ident()).parse_input(inp),
    "(a",
  );
  assert!(out.is_err());
  let out = drive(
    Verbose::<E>::new(),
    |inp| try_delimited::<Paren, _>(ident()).parse_input(inp),
    "(a",
  );
  assert!(
    matches!(out, Ok(Some(_))),
    "committed shape recovers under a recovering emitter, never Ok(None)"
  );
}

// ── #115: the fluent attempt twins on `ParseInput` ───────────────────────────
//
// `try_delimited::<D>()` plus the four named methods. Each is a delegation and holds no
// state machine of its own, so these re-drive the free-function cases above through a
// receiver: the decline-and-leave path, the EOT-at-entry decline, and the law that an
// opener commits. The last case runs both surfaces over the same four inputs and asserts
// they agree, which is what makes "it delegates" observable rather than merely documented.

#[test]
fn try_delimited_by_parens_declines_on_wrong_opener_and_leaves_it() {
  let out = drive(
    Fatal,
    |inp| {
      let declined = ident()
        .try_delimited_by_parens()
        .parse_input(inp)?
        .is_none();
      // The `{` group is untouched: the committed brace shape parses it whole.
      let d = ident().delimited_by_braces().parse_input(inp)?;
      assert_eq!(d.span(), SimpleSpan::new(0, 3));
      Ok(declined)
    },
    "{x}",
  );
  assert!(matches!(out, Ok(true)));
  // End of input at entry declines too (the `try_` atoms' EOT convention).
  let out = drive(
    Fatal,
    |inp| ident().try_delimited_by_parens().parse_input(inp),
    "",
  );
  assert!(matches!(out, Ok(None)));
}

#[test]
fn try_delimited_by_parens_accepts_and_spans_the_whole_group() {
  let out = drive(
    Fatal,
    |inp| {
      let d = ident()
        .try_delimited_by_parens()
        .parse_input(inp)?
        .expect("the opener is present, so the attempt accepts");
      assert_eq!(*d.data().source_ref(), "x");
      assert_eq!(d.data().span(), SimpleSpan::new(1, 2));
      assert_eq!(d.span(), SimpleSpan::new(0, 3));
      assert_eq!(d.open_ref().span(), &SimpleSpan::new(0, 1));
      assert_eq!(d.close_ref().span(), &SimpleSpan::new(2, 3));
      Ok(())
    },
    "(x)",
  );
  assert!(out.is_ok());
}

#[test]
fn try_delimited_by_parens_after_opener_is_committed_unterminated_never_declines() {
  // Fatal: committed-then-unterminated reports Unclosed as an `Err`.
  let out = drive(
    Fatal,
    |inp| ident().try_delimited_by_parens().parse_input(inp),
    "(a",
  );
  assert!(out.is_err());
  // Verbose: it records the Unclosed and recovers with the construct — NOT a silent decline.
  let out = drive(
    Verbose::<E>::new(),
    |inp| ident().try_delimited_by_parens().parse_input(inp),
    "(a",
  );
  assert!(
    matches!(out, Ok(Some(_))),
    "committed shape recovers under a recovering emitter, never Ok(None)"
  );
}

#[test]
fn try_delimited_by_braces_declines_and_commits_like_its_free_twin() {
  let out = drive(
    Fatal,
    |inp| {
      let declined = ident()
        .try_delimited_by_braces()
        .parse_input(inp)?
        .is_none();
      let d = ident().delimited_by_parens().parse_input(inp)?;
      assert_eq!(d.span(), SimpleSpan::new(0, 3));
      Ok(declined)
    },
    "(x)",
  );
  assert!(matches!(out, Ok(true)));
  let out = drive(
    Fatal,
    |inp| ident().try_delimited_by_braces().parse_input(inp),
    "",
  );
  assert!(matches!(out, Ok(None)));
  let out = drive(
    Fatal,
    |inp| ident().try_delimited_by_braces().parse_input(inp),
    "{a",
  );
  assert!(out.is_err());
}

#[test]
fn try_delimited_by_brackets_declines_and_commits_like_its_free_twin() {
  let out = drive(
    Fatal,
    |inp| {
      let declined = ident()
        .try_delimited_by_brackets()
        .parse_input(inp)?
        .is_none();
      let d = ident().delimited_by_braces().parse_input(inp)?;
      assert_eq!(d.span(), SimpleSpan::new(0, 3));
      Ok(declined)
    },
    "{x}",
  );
  assert!(matches!(out, Ok(true)));
  let out = drive(
    Fatal,
    |inp| ident().try_delimited_by_brackets().parse_input(inp),
    "",
  );
  assert!(matches!(out, Ok(None)));
  let out = drive(
    Fatal,
    |inp| ident().try_delimited_by_brackets().parse_input(inp),
    "[a",
  );
  assert!(out.is_err());
}

#[test]
fn try_delimited_by_angles_declines_and_commits_like_its_free_twin() {
  let out = drive(
    Fatal,
    |inp| {
      let declined = ident()
        .try_delimited_by_angles()
        .parse_input(inp)?
        .is_none();
      let d = ident().delimited_by_parens().parse_input(inp)?;
      assert_eq!(d.span(), SimpleSpan::new(0, 3));
      Ok(declined)
    },
    "(x)",
  );
  assert!(matches!(out, Ok(true)));
  let out = drive(
    Fatal,
    |inp| ident().try_delimited_by_angles().parse_input(inp),
    "",
  );
  assert!(matches!(out, Ok(None)));
  let out = drive(
    Fatal,
    |inp| ident().try_delimited_by_angles().parse_input(inp),
    "<a",
  );
  assert!(out.is_err());
}

#[test]
fn try_delimited_method_generic_declines_commits_and_nests() {
  // Wrong opener: decline, leave it, and let the committed shape take the group.
  let out = drive(
    Fatal,
    |inp| {
      let declined = ident().try_delimited::<Brace>().parse_input(inp)?.is_none();
      let d = parens(ident()).parse_input(inp)?;
      assert_eq!(d.span(), SimpleSpan::new(0, 3));
      Ok(declined)
    },
    "(x)",
  );
  assert!(matches!(out, Ok(true)));
  // Committed after the opener.
  let out = drive(
    Fatal,
    |inp| ident().try_delimited::<Paren>().parse_input(inp),
    "(a",
  );
  assert!(out.is_err());
  // The receiver may itself be a recursive generic parser, as the committed twin's is.
  let out = drive(
    Fatal,
    |inp| {
      nested
        .try_delimited::<Bracket>()
        .parse_input(inp)
        .map(|d| d.map(|d| Nested::List(Box::new(d.into_data()))))
    },
    "[[x]]",
  )
  .unwrap();
  assert_eq!(
    out,
    Some(Nested::List(Box::new(Nested::List(Box::new(
      Nested::Name("x")
    )))))
  );
}

#[test]
fn try_delimited_by_parens_agrees_with_the_free_function_it_delegates_to() {
  // The delegation target is the GENERIC free `try_delimited::<Paren>`, not the named
  // `try_parens` — the named free fn carries its own opener body, so only the
  // generic one is the same code path. Four inputs cover accept, decline-on-wrong-opener,
  // decline-at-EOT, and the committed-unterminated law.
  for src in ["(x)", "{x}", "", "(a"] {
    let via_method = drive(
      Fatal,
      |inp| {
        Ok(
          ident()
            .try_delimited_by_parens()
            .parse_input(inp)?
            .map(|d| (d.span(), *d.data().source_ref())),
        )
      },
      src,
    );
    let via_free = drive(
      Fatal,
      |inp| {
        Ok(
          try_delimited::<Paren, _>(ident())
            .parse_input(inp)?
            .map(|d| (d.span(), *d.data().source_ref())),
        )
      },
      src,
    );
    match (via_method, via_free) {
      (Ok(m), Ok(f)) => assert_eq!(m, f, "method and free form disagreed on {src:?}"),
      (Err(_), Err(_)) => {}
      (m, f) => panic!("method/free disagreed on {src:?}: {m:?} vs {f:?}"),
    }
  }
}

// ── Local discriminating error for the generic error-path tests ──────────────
//
// `ShapeError` converts what a delimited parser can meet, and nothing else: the compiler asks for no
// more. It keeps them as distinct variants, so a test can pin WHICH one a missing or wrong closer
// produced. The shared `E` is unit and cannot.
#[derive(Debug)]
enum ShapeError {
  /// An unexpected token, carrying the single expected kind (the delimiter).
  Unexpected(Option<TokenKind>),
  /// End of input where a delimiter was required.
  Eot,
  /// An unclosed delimiter, carrying the opener's name and start offset.
  Unclosed { name: String, start: usize },
  /// Any other diagnostic family (unexercised by these tests).
  Other,
}

impl From<()> for ShapeError {
  fn from(_: ()) -> Self {
    ShapeError::Other
  }
}

impl<D, Lang: ?Sized> From<Unclosed<D, SimpleSpan, Lang>> for ShapeError {
  fn from(e: Unclosed<D, SimpleSpan, Lang>) -> Self {
    ShapeError::Unclosed {
      name: e.name_ref().to_string(),
      start: e.span().start(),
    }
  }
}

impl<'a, S, Lang: ?Sized> From<UnexpectedToken<'a, Token, TokenKind, S, Lang>> for ShapeError {
  fn from(e: UnexpectedToken<'a, Token, TokenKind, S, Lang>) -> Self {
    let kind = match e.expected() {
      Some(Expected::One(k)) => Some(*k),
      _ => None,
    };
    ShapeError::Unexpected(kind)
  }
}

impl<Set: Clone + 'static> From<UnexpectedEot<usize, (), Set>> for ShapeError {
  fn from(_: UnexpectedEot<usize, (), Set>) -> Self {
    ShapeError::Eot
  }
}
