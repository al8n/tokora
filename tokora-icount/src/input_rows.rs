//! The input alone, with no combinator: what a look, a take, an attempt and a wide look cost a
//! token.
//!
//! tokora has a new input in `tokora::next`, beside the one that it replaces. Each row is written
//! once for either, and the build script picks the new one if the sibling `tokora/` has it. So in
//! the pull request that brings the new input, a row compares it with today's: the base side is
//! today's. In every later one both sides are the new input.
//!
//! The two spell the same loop, over the same tokens, and answer the same number.

use std::hint::black_box;

pub(crate) const NAMES: &[&str] = &[
  "input_next",
  "input_look_take",
  "input_attempt_kept",
  "input_attempt_declined_at_head",
  "input_attempt_declined",
  "input_look_two",
  "input_tokens",
];

pub(crate) fn run(name: &str, iters: u64) -> Option<usize> {
  let row: fn(&str) -> usize = match name {
    "input_next" => loops::next,
    "input_look_take" => loops::look_take,
    "input_attempt_kept" => loops::attempt_kept,
    "input_attempt_declined_at_head" => loops::attempt_declined_at_head,
    "input_attempt_declined" => loops::attempt_declined,
    "input_look_two" => loops::look_two,
    "input_tokens" => loops::tokens,
    _ => return None,
  };
  let source = "(12, 345, 6); 78, (9); ".repeat(64);
  let mut acc = 0;
  for _ in 0..iters {
    acc += row(black_box(&source));
  }
  Some(acc)
}

#[cfg(next_input)]
mod loops {
  use tokora::next::{
    Fatal, FatalContext, Input, PResult,
    lexer::{Lexed, Tokens, logos::LogosLexer},
  };

  use crate::fixture::{Err0, Kind, Tok};

  type Cx<'a> = FatalContext<'a, LogosLexer<'a, Tok>, Err0>;
  type In<'a> = Input<'a, Cx<'a>>;
  type Out<'a> = PResult<'a, usize, Cx<'a>>;

  fn over<'a>(source: &'a str, row: impl FnOnce(&mut In<'a>) -> Out<'a>) -> usize {
    row(&mut Input::new(source, Fatal)).expect("the source has no error")
  }

  pub(super) fn next(source: &str) -> usize {
    over(source, |inp| {
      let mut n = 0;
      while inp.next()?.is_some() {
        n += 1;
      }
      Ok(n)
    })
  }

  pub(super) fn look_take(source: &str) -> usize {
    over(source, |inp| {
      let mut n = 0;
      while let Some(kind) = inp.peek()? {
        if kind == Kind::Int {
          n += 1;
        }
        inp.take();
      }
      Ok(n)
    })
  }

  pub(super) fn attempt_kept(source: &str) -> usize {
    over(source, |inp| {
      let mut n = 0;
      while inp.attempt(|inp| inp.next().ok().flatten()).is_some() {
        n += 1;
      }
      Ok(n)
    })
  }

  pub(super) fn attempt_declined_at_head(source: &str) -> usize {
    over(source, |inp| {
      let mut n = 0;
      loop {
        if inp
          .attempt(|inp| inp.eat(Kind::Semi).ok().flatten())
          .is_some()
        {
          n += 1;
        } else if inp.next()?.is_none() {
          return Ok(n);
        }
      }
    })
  }

  pub(super) fn attempt_declined(source: &str) -> usize {
    over(source, |inp| {
      let mut n = 0;
      loop {
        inp.attempt(|inp| {
          n += usize::from(inp.next().is_ok());
          None::<()>
        });
        if inp.next()?.is_none() {
          return Ok(n);
        }
      }
    })
  }

  pub(super) fn look_two(source: &str) -> usize {
    over(source, |inp| {
      let mut n = 0;
      loop {
        if inp.kinds()? == [Some(Kind::Int), Some(Kind::Comma)] {
          n += 1;
        }
        if inp.next()?.is_none() {
          return Ok(n);
        }
      }
    })
  }

  /// No parse: the lexer alone.
  pub(super) fn tokens(source: &str) -> usize {
    Tokens::<LogosLexer<'_, Tok>>::new(source)
      .filter(|item| matches!(item.data, Lexed::Token(Tok::Int(_))))
      .count()
  }
}

#[cfg(not(next_input))]
mod loops {
  use tokora::{
    InputRef, Lexer, Parse, ParseContext, Parser, Token, cache::PeekedTokenExt, emitter::Emitter,
    utils::typenum::U2,
  };

  use crate::fixture::{Err0, Kind, Lex, Tok};

  /// The six loops, each over any context whose error is the fixture's.
  macro_rules! rows {
    ($($name:ident: |$inp:ident| $body:block)+) => {$(
      pub(super) fn $name(source: &str) -> usize {
        fn row<'inp, Ctx>($inp: &mut InputRef<'inp, '_, Lex<'inp>, Ctx>) -> Result<usize, Err0>
        where
          Ctx: ParseContext<'inp, Lex<'inp>>,
          Ctx::Emitter: Emitter<'inp, Lex<'inp>, Error = Err0>,
        $body
        Parser::new().apply(row).parse_str(source).expect("the source has no error")
      }
    )+};
  }

  rows! {
    next: |inp| {
      let mut n = 0;
      while inp.next()?.is_some() {
        n += 1;
      }
      Ok(n)
    }
    look_take: |inp| {
      let mut n = 0;
      while let Some(kind) = inp.peek_kind()? {
        if kind == Kind::Int {
          n += 1;
        }
        inp.next()?;
      }
      Ok(n)
    }
    attempt_kept: |inp| {
      let mut n = 0;
      while inp.attempt(|inp| inp.next().ok().flatten()).is_some() {
        n += 1;
      }
      Ok(n)
    }
    attempt_declined_at_head: |inp| {
      let mut n = 0;
      loop {
        let semi = |inp: &mut InputRef<'inp, '_, Lex<'inp>, Ctx>| {
          inp.try_expect(|token| matches!(token.data, Tok::Semi)).ok().flatten()
        };
        if inp.attempt(semi).is_some() {
          n += 1;
        } else if inp.next()?.is_none() {
          return Ok(n);
        }
      }
    }
    attempt_declined: |inp| {
      let mut n = 0;
      loop {
        inp.attempt(|inp| {
          n += usize::from(inp.next().is_ok());
          None::<()>
        });
        if inp.next()?.is_none() {
          return Ok(n);
        }
      }
    }
    look_two: |inp| {
      let mut n = 0;
      loop {
        let pair = inp.peek_map::<U2, _, _>(|tokens| {
          let mut kinds = tokens.iter().map(|token| token.token().kind());
          (kinds.next(), kinds.next()) == (Some(Kind::Int), Some(Kind::Comma))
        })?;
        if pair {
          n += 1;
        }
        if inp.next()?.is_none() {
          return Ok(n);
        }
      }
    }
  }

  /// No parse: the lexer alone.
  pub(super) fn tokens(source: &str) -> usize {
    let mut lexer = Lex::new(source);
    let mut n = 0;
    while let Some(token) = lexer.lex() {
      n += usize::from(matches!(token, Ok(Tok::Int(_))));
    }
    n
  }
}
