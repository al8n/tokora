//! The rows of today's `tryshape_terminal_stop` that are about a decline, not about a stop: a wrong
//! next token and the end of the text are a plain "not here", and nothing is told. That a stop is
//! never one is `next_stops.rs`.

use crate::support::*;

type Heard<'inp> = ParserContext<'inp, TestLexer<'inp>, E, Verbose<E>>;

fn heard(src: &str) -> Input<'_, Heard<'_>> {
  Input::new(src, Verbose::new())
}

#[test]
fn try_parens_still_declines_on_wrong_opener_under_recovering_emitter() {
  let mut inp = heard("{x}");
  let out = try_parens(ident()).parse_input(&mut inp).expect("no error");
  assert!(out.is_none(), "a wrong next token: the attempt declines");
  let next = inp.next().expect("a token").expect("still there");
  assert_eq!(next.data, Token::LBrace);
  assert_eq!(inp.emitter().errors().count(), 0, "a decline tells nothing");
}

#[test]
fn try_parens_still_declines_on_genuine_eoi_under_recovering_emitter() {
  let mut inp = heard("");
  let out = try_parens(ident()).parse_input(&mut inp).expect("no error");
  assert!(out.is_none());

  let mut inp = heard("a");
  assert!(inp.next().expect("a token").is_some());
  let out = try_parens(ident()).parse_input(&mut inp).expect("no error");
  assert!(out.is_none(), "the end of a text that was read declines");
  assert_eq!(inp.emitter().errors().count(), 0);
}

#[test]
fn expect_try_leaf_still_declines_on_wrong_token_and_eoi() {
  for src in ["a", ""] {
    let mut inp = heard(src);
    let out = inp.try_expect(|t| matches!(t.data, Token::LParen));
    assert!(out.expect("no error").is_none(), "{src:?}");
    assert_eq!(inp.emitter().errors().count(), 0, "{src:?}");
  }
}

#[test]
fn peek_kind_still_reports_none_on_genuine_eoi() {
  let mut inp = heard("");
  assert_eq!(peek_kind(&mut inp).expect("no error"), None);
}

#[test]
fn ident_try_leaf_still_declines_on_genuine_eoi() {
  let mut inp = heard("");
  let out = ident().try_parse_input(&mut inp).expect("no error");
  assert!(matches!(out, ParseAttempt::Decline));
}
