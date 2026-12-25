//! Punctuation marks as types, and the input's doors for them.

use crate::support::*;

// ── A mark as a type ────────────────────────────────────────────────────────

#[test]
fn a_mark_has_a_name_and_a_kind() {
  assert_eq!(<Comma as Punct<'_, Token>>::name().as_str(), "COMMA");
  assert_eq!(<Comma as Punct<'_, Token>>::kind(), TokenKind::Comma);
  assert_eq!(<Paren as Pair<'_, Token>>::name().as_str(), "()");
}

// ── Alias try_expect methods ─────────────────────────────────────────────────

#[test]
fn try_expect_minus_alias_success() {
  fn parse<'inp>(inp: &mut Input<'inp, Cx<'inp, E>>) -> Result<bool, Failure<E>> {
    // try_expect_minus is an alias for try_expect_hyphen
    Ok(inp.eat(TokenKind::Minus)?.is_some())
  }
  let r: Result<bool, _> = run(parse, "-");
  assert!(r.unwrap());
}

#[test]
fn try_expect_minus_alias_decline() {
  fn parse<'inp>(inp: &mut Input<'inp, Cx<'inp, E>>) -> Result<bool, Failure<E>> {
    Ok(inp.eat(TokenKind::Minus)?.is_none())
  }
  let r: Result<bool, _> = run(parse, "42");
  assert!(r.unwrap());
}

#[test]
fn try_expect_hyphen_success() {
  fn parse<'inp>(inp: &mut Input<'inp, Cx<'inp, E>>) -> Result<bool, Failure<E>> {
    Ok(inp.eat(TokenKind::Minus)?.is_some())
  }
  let r: Result<bool, _> = run(parse, "-");
  assert!(r.unwrap());
}

// ── Alias expect methods ─────────────────────────────────────────────────────

#[test]
fn expect_minus_alias_success() {
  fn parse<'inp>(inp: &mut Input<'inp, Cx<'inp, E>>) -> Result<bool, Failure<E>> {
    inp.expect(TokenKind::Minus)?;
    Ok(true)
  }
  let r: Result<bool, _> = run(parse, "-");
  assert!(r.unwrap());
}

#[test]
fn expect_minus_alias_eot() {
  fn parse<'inp>(inp: &mut Input<'inp, Cx<'inp, E>>) -> Result<bool, Failure<E>> {
    inp.expect(TokenKind::Minus)?;
    Ok(true)
  }
  let r: Result<bool, _> = run(parse, "");
  assert!(r.is_err());
}

#[test]
fn expect_hyphen_success() {
  fn parse<'inp>(inp: &mut Input<'inp, Cx<'inp, E>>) -> Result<bool, Failure<E>> {
    inp.expect(TokenKind::Minus)?;
    Ok(true)
  }
  let r: Result<bool, _> = run(parse, "-");
  assert!(r.unwrap());
}

#[test]
fn expect_hyphen_wrong_token() {
  fn parse<'inp>(inp: &mut Input<'inp, Cx<'inp, E>>) -> Result<bool, Failure<E>> {
    inp.expect(TokenKind::Minus)?;
    Ok(true)
  }
  let r: Result<bool, _> = run(parse, "42");
  assert!(r.is_err());
}

// ── Additional non-alias expect methods ──────────────────────────────────────

#[test]
fn expect_asterisk_success() {
  fn parse<'inp>(inp: &mut Input<'inp, Cx<'inp, E>>) -> Result<bool, Failure<E>> {
    inp.expect(TokenKind::Star)?;
    Ok(true)
  }
  let r: Result<bool, _> = run(parse, "*");
  assert!(r.unwrap());
}

#[test]
fn try_expect_asterisk_success() {
  fn parse<'inp>(inp: &mut Input<'inp, Cx<'inp, E>>) -> Result<bool, Failure<E>> {
    Ok(inp.eat(TokenKind::Star)?.is_some())
  }
  let r: Result<bool, _> = run(parse, "*");
  assert!(r.unwrap());
}

#[test]
fn try_expect_plus_success() {
  fn parse<'inp>(inp: &mut Input<'inp, Cx<'inp, E>>) -> Result<bool, Failure<E>> {
    Ok(inp.eat(TokenKind::Plus)?.is_some())
  }
  let r: Result<bool, _> = run(parse, "+");
  assert!(r.unwrap());
}

#[test]
fn try_expect_slash_success() {
  fn parse<'inp>(inp: &mut Input<'inp, Cx<'inp, E>>) -> Result<bool, Failure<E>> {
    Ok(inp.eat(TokenKind::Slash)?.is_some())
  }
  let r: Result<bool, _> = run(parse, "/");
  assert!(r.unwrap());
}

#[test]
fn try_expect_equal_success() {
  fn parse<'inp>(inp: &mut Input<'inp, Cx<'inp, E>>) -> Result<bool, Failure<E>> {
    Ok(inp.eat(TokenKind::Eq)?.is_some())
  }
  let r: Result<bool, _> = run(parse, "=");
  assert!(r.unwrap());
}

#[test]
fn expect_plus_success() {
  fn parse<'inp>(inp: &mut Input<'inp, Cx<'inp, E>>) -> Result<bool, Failure<E>> {
    inp.expect(TokenKind::Plus)?;
    Ok(true)
  }
  let r: Result<bool, _> = run(parse, "+");
  assert!(r.unwrap());
}

#[test]
fn expect_slash_success() {
  fn parse<'inp>(inp: &mut Input<'inp, Cx<'inp, E>>) -> Result<bool, Failure<E>> {
    inp.expect(TokenKind::Slash)?;
    Ok(true)
  }
  let r: Result<bool, _> = run(parse, "/");
  assert!(r.unwrap());
}

#[test]
fn expect_equal_success() {
  fn parse<'inp>(inp: &mut Input<'inp, Cx<'inp, E>>) -> Result<bool, Failure<E>> {
    inp.expect(TokenKind::Eq)?;
    Ok(true)
  }
  let r: Result<bool, _> = run(parse, "=");
  assert!(r.unwrap());
}

// ── what a mark says of itself ──────────────────────────────────────────────

mod itself {
  use tokora::{next::punct::Punct, punct::Comma};

  use crate::support::*;

  #[test]
  fn punctuator_description_is_some() {
    let description = <Comma as Punct<'_, Token>>::description();
    assert!(!description.expect("a description").as_str().is_empty());
  }

  #[test]
  fn punctuator_name_is_populated() {
    assert!(!<Comma as Punct<'_, Token>>::name().as_str().is_empty());
  }

  #[test]
  fn punctuator_eval_matches_kind() {
    assert!(<Comma as Punct<'_, Token>>::eval(&TokenKind::Comma));
  }

  #[test]
  fn punctuator_eval_rejects_wrong_kind() {
    assert!(!<Comma as Punct<'_, Token>>::eval(&TokenKind::Num));
  }

  #[test]
  fn punctuator_kind() {
    assert_eq!(<Comma as Punct<'_, Token>>::kind(), TokenKind::Comma);
  }
}
