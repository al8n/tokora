//! Today's `lexer_error_paths` tests over the next layer: what the input's reads do with a refused
//! text, under an emitter that ends the parse with it and one that goes on. `expect_asterisk` and its
//! like are `expect` of the kind; `sync_through_then_peek` is `sync_through`, then `peek`.

use tokora::next::Answer;

use crate::support::*;

// ── Fatal emitter: errors on lexer errors ───────────────────────────────────

struct FatalEm;

impl<'inp> Emitter<'inp, TestLexer<'inp>, E> for FatalEm {
  type Mark = ();

  fn mark(&mut self) {}

  fn rewind(&mut self, _: &usize, (): ()) {}

  fn error(&mut self, _: SimpleSpan, error: E) -> Answer<'inp, TestLexer<'inp>, E> {
    Err(Failure::Error(error))
  }

  fn lexer_error(&mut self, _: SimpleSpan, (): ()) -> Answer<'inp, TestLexer<'inp>, E> {
    Err(Failure::Error(E))
  }
}

// ── Recovering emitter: skips over lexer errors ─────────────────────────────

struct RecoveringEm;

impl<'inp> Emitter<'inp, TestLexer<'inp>, E> for RecoveringEm {
  type Mark = ();

  fn mark(&mut self) {}

  fn rewind(&mut self, _: &usize, (): ()) {}

  fn error(&mut self, _: SimpleSpan, _: E) -> Answer<'inp, TestLexer<'inp>, E> {
    Ok(())
  }

  fn lexer_error(&mut self, _: SimpleSpan, (): ()) -> Answer<'inp, TestLexer<'inp>, E> {
    Ok(())
  }
}

type FatalCx<'inp> = ParserContext<'inp, TestLexer<'inp>, E, FatalEm>;
type RecoveringCx<'inp> = ParserContext<'inp, TestLexer<'inp>, E, RecoveringEm>;

fn fatal<'inp, O>(
  src: &'inp str,
  f: impl FnOnce(&mut Input<'inp, FatalCx<'inp>>) -> PResult<'inp, O, FatalCx<'inp>>,
) -> Result<O, Failure<E>> {
  f(&mut Input::<FatalCx<'inp>>::new(src, FatalEm))
}

fn recovering<'inp, O>(
  src: &'inp str,
  f: impl FnOnce(&mut Input<'inp, RecoveringCx<'inp>>) -> PResult<'inp, O, RecoveringCx<'inp>>,
) -> Result<O, Failure<E>> {
  f(&mut Input::<RecoveringCx<'inp>>::new(src, RecoveringEm))
}

// ── try_expect with lexer error (fatal) ─────────────────────────────────────

#[test]
fn try_expect_lexer_error_fatal() {
  // "@" is refused by the lexer, and the emitter ends the parse with that.
  let r = fatal("@ 42", |inp| {
    Ok(
      inp
        .try_expect(|t| matches!(t.data(), Token::Num(_)))?
        .is_some(),
    )
  });
  assert!(r.is_err());
}

#[test]
fn try_expect_lexer_error_recovering() {
  // "@" is refused; the emitter goes on, and "42" is found.
  let r = recovering("@ 42", |inp| {
    Ok(
      inp
        .try_expect(|t| matches!(t.data(), Token::Num(_)))?
        .is_some(),
    )
  });
  assert!(r.unwrap());
}

// ── try_expect_map with lexer error ─────────────────────────────────────────

#[test]
fn try_expect_map_lexer_error_fatal() {
  let r = fatal("@ 42", |inp| {
    let r = inp.try_expect_map(|t| match t.data() {
      Token::Num(n) => Some(*n),
      _ => None,
    })?;
    Ok(r.map(|(n, _)| n))
  });
  assert!(r.is_err());
}

#[test]
fn try_expect_map_lexer_error_recovering() {
  let r = recovering("@ 42", |inp| {
    let r = inp.try_expect_map(|t| match t.data() {
      Token::Num(n) => Some(*n),
      _ => None,
    })?;
    Ok(r.map(|(n, _)| n))
  });
  assert_eq!(r.unwrap(), Some(42));
}

// ── try_expect_and_then with lexer error ────────────────────────────────────

#[test]
fn try_expect_and_then_lexer_error_fatal() {
  let r = fatal("@ 42", |inp| {
    let r = inp.try_expect_and_then(|t| match t.data() {
      Token::Num(n) => Some(Ok(*n)),
      _ => None,
    })?;
    Ok(r.map(|(n, _)| n))
  });
  assert!(r.is_err());
}

#[test]
fn try_expect_and_then_lexer_error_recovering() {
  let r = recovering("@ 42", |inp| {
    let r = inp.try_expect_and_then(|t| match t.data() {
      Token::Num(n) => Some(Ok(*n)),
      _ => None,
    })?;
    Ok(r.map(|(n, _)| n))
  });
  assert_eq!(r.unwrap(), Some(42));
}

// ── sync_through with lexer errors ──────────────────────────────────────────

#[test]
fn sync_through_lexer_error_fatal() {
  let r = fatal("@ 42", |inp| {
    let r = inp
      .sync_through(|t| matches!(t.data(), Token::Num(_)), || None)?
      .ok();
    Ok(r.is_some())
  });
  assert!(r.is_err());
}

#[test]
fn sync_through_lexer_error_recovering() {
  let r = recovering("@ 42", |inp| {
    let r = inp
      .sync_through(|t| matches!(t.data(), Token::Num(_)), || None)?
      .ok();
    Ok(r.is_some())
  });
  assert!(r.unwrap());
}

#[test]
fn sync_through_skip_wrong_tokens() {
  // sync_through should skip non-matching tokens and emit unexpected_token for each
  let r = recovering(", ; 42", |inp| {
    let r = inp
      .sync_through(|t| matches!(t.data(), Token::Num(_)), || None)?
      .ok();
    Ok(r.is_some())
  });
  assert!(r.unwrap());
}

#[test]
fn sync_through_no_match() {
  let r = recovering(", ;", |inp| {
    let r = inp
      .sync_through(|t| matches!(t.data(), Token::Num(_)), || None)?
      .ok();
    Ok(r.is_none())
  });
  assert!(r.unwrap());
}

// ── sync_through with cached tokens ─────────────────────────────────────────

// ── sync_through with cached tokens ─────────────────────────────────────────

#[test]
fn sync_through_cached_first_token_matches() {
  // A token that was looked at already, and that matches, is found.
  let r = recovering("42", |inp| {
    // Look first.
    let _ = inp.peek()?;
    let r = inp
      .sync_through(|t| matches!(t.data(), Token::Num(_)), || None)?
      .ok();
    Ok(r.is_some())
  });
  let found = r.expect("should not error with recovering emitter");
  assert!(
    found,
    "sync_through should find matching token even when it's the first cached token"
  );
}

#[test]
fn sync_through_cached_skip_non_matching_then_match() {
  // What was looked at does not match; what follows does.
  let r = recovering(", 42", |inp| {
    // Look first.
    let _ = inp.peek()?;
    let r = inp
      .sync_through(|t| matches!(t.data(), Token::Num(_)), || None)?
      .ok();
    Ok(r.is_some())
  });
  assert!(r.unwrap());
}

// ── sync_through_then_peek ──────────────────────────────────────────────────

#[test]
fn sync_through_then_peek_match() {
  let r = recovering("42 ,", |inp| {
    let tok = inp
      .sync_through(|t| matches!(t.data(), Token::Num(_)), || None)?
      .ok();
    inp.peek()?;
    Ok(tok.is_some())
  });
  assert!(r.unwrap());
}

#[test]
fn sync_through_then_peek_no_match() {
  let r = recovering(",", |inp| {
    let tok = inp
      .sync_through(|t| matches!(t.data(), Token::Num(_)), || None)?
      .ok();
    inp.peek()?;
    Ok(tok.is_none())
  });
  assert!(r.unwrap());
}

// sync_through_then_peek with cached non-matching then matching from input

#[test]
fn sync_through_then_peek_cached_non_matching() {
  let r = recovering(", 42", |inp| {
    // Look first.
    let _ = inp.peek()?;
    let tok = inp
      .sync_through(|t| matches!(t.data(), Token::Num(_)), || None)?
      .ok();
    inp.peek()?;
    Ok(tok.is_some())
  });
  assert!(r.unwrap());
}

#[test]
fn sync_through_then_peek_skip_and_find() {
  let r = recovering(", ; 42", |inp| {
    let tok = inp
      .sync_through(|t| matches!(t.data(), Token::Num(_)), || None)?
      .ok();
    inp.peek()?;
    Ok(tok.is_some())
  });
  assert!(r.unwrap());
}

#[test]
fn sync_through_then_peek_lexer_error() {
  let r = recovering("@ 42", |inp| {
    let tok = inp
      .sync_through(|t| matches!(t.data(), Token::Num(_)), || None)?
      .ok();
    inp.peek()?;
    Ok(tok.is_some())
  });
  assert!(r.unwrap());
}

#[test]
fn sync_through_then_peek_lexer_error_fatal() {
  let r = fatal("@ 42", |inp| {
    let tok = inp
      .sync_through(|t| matches!(t.data(), Token::Num(_)), || None)?
      .ok();
    inp.peek()?;
    Ok(tok.is_some())
  });
  assert!(r.is_err());
}

// ── expect_<punct> EOT errors ───────────────────────────────────────────────

#[test]
fn expect_asterisk_eot() {
  let r = fatal("", |inp| {
    inp.expect(TokenKind::Star)?;
    Ok(true)
  });
  assert!(r.is_err());
}

#[test]
fn expect_plus_wrong_token() {
  let r = fatal(",", |inp| {
    inp.expect(TokenKind::Plus)?;
    Ok(true)
  });
  assert!(r.is_err());
}
