//! Lists of integers through the repetition combinators: the drivers before 0.14 against its one
//! loop.
//!
//! As in `input_rows.rs`, each row is written for either side, and the build script picks the new
//! one if the sibling `tokora/` has it. The chains are the ones that grammars write most.

use std::hint::black_box;

pub(crate) const NAMES: &[&str] = &[
  "list_repeated",
  "list_repeated_while",
  #[cfg(since_0_14)]
  "list_repeated_while_loop",
  "list_separated",
  "list_separated_while",
  "list_delimited",
  "list_all_rules",
];

pub(crate) fn run(name: &str, iters: u64) -> Option<usize> {
  let run = "1 23 456 7890 ".repeat(128);
  let commas = "1,23,456,7890,".repeat(128);
  let commas = commas.trim_end_matches(',').to_owned();
  let short = "(1, 23, 456) ".repeat(171);
  let (row, source): (fn(&str) -> usize, String) = match name {
    "list_repeated" => (lists::repeated, run),
    "list_repeated_while" => (lists::repeated_while, run),
    #[cfg(since_0_14)]
    "list_repeated_while_loop" => (lists::repeated_while_loop, run),
    "list_separated" => (lists::separated, commas),
    "list_separated_while" => (lists::separated_while, commas),
    "list_delimited" => (lists::delimited, short),
    "list_all_rules" => (lists::all_rules, short),
    _ => return None,
  };
  let mut acc = 0;
  for _ in 0..iters {
    acc += row(black_box(&source));
  }
  Some(acc)
}

#[cfg(since_0_14)]
mod lists {
  use std::hint::black_box;

  use tokora::{
    Fatal, FatalContext, Input, PResult, ParseAttempt, ParseInput, TryParseInput,
    alloc::NewIn,
    combinator::while_kind,
    container::Container,
    lexer::LogosLexer,
    problem::{Edge, MissingSeparator, Position, UnexpectedSeparator},
  };

  use crate::fixture::{Err0, Kind, Tok};

  type Cx<'a> = FatalContext<'a, LogosLexer<'a, Tok>, Err0>;
  type In<'a> = Input<'a, Cx<'a>>;
  type Out<'a, T> = PResult<'a, T, Cx<'a>>;

  impl<K: Clone, O, At: Position> From<MissingSeparator<'_, K, O, At>> for Err0 {
    fn from(_: MissingSeparator<'_, K, O, At>) -> Self {
      Self
    }
  }

  impl<T, K: Clone, S, At: Edge> From<UnexpectedSeparator<'_, T, K, S, At>> for Err0 {
    fn from(_: UnexpectedSeparator<'_, T, K, S, At>) -> Self {
      Self
    }
  }

  impl<D, S> From<tokora::error::Unclosed<D, S>> for Err0 {
    fn from(_: tokora::error::Unclosed<D, S>) -> Self {
      Self
    }
  }

  fn try_int<'a>(inp: &mut In<'a>) -> Out<'a, ParseAttempt<i64>> {
    Ok(
      match inp.try_expect(|token| matches!(token.data, Tok::Int(_)))? {
        Some(token) => match token.data {
          Tok::Int(n) => ParseAttempt::Accept(n),
          _ => unreachable!("the predicate admits only integers"),
        },
        None => ParseAttempt::Decline,
      },
    )
  }

  fn int<'a>(inp: &mut In<'a>) -> Out<'a, i64> {
    match try_int(inp)? {
      ParseAttempt::Accept(n) => Ok(n),
      ParseAttempt::Decline => Err(Err0.into()),
    }
  }

  fn over<'a>(source: &'a str, row: impl FnOnce(&mut In<'a>) -> Out<'a, usize>) -> usize {
    row(&mut Input::new(source, Fatal)).expect("the source has no error")
  }

  /// One list after the other, up to the end of the source.
  macro_rules! lists {
    ($inp:ident, $list:expr) => {{
      let mut n = 0;
      while !$inp.is_end()? {
        let items: Vec<i64> = $list.collect().parse_input($inp)?;
        n += black_box(items).len();
      }
      Ok(n)
    }};
  }

  pub(super) fn repeated(source: &str) -> usize {
    over(source, |inp| lists!(inp, try_int.repeated()))
  }

  pub(super) fn repeated_while(source: &str) -> usize {
    over(source, |inp| {
      lists!(inp, int.repeated_while(while_kind(Kind::Int)))
    })
  }

  pub(super) fn repeated_while_loop(source: &str) -> usize {
    over(source, |inp| {
      let mut n = 0;
      while !inp.is_end()? {
        let mut items: Vec<i64> = NewIn::new_in(inp.alloc());
        while inp.peek()? == Some(Kind::Int) {
          if Container::push(&mut items, int(inp)?).is_err() {
            return Err(inp.out_of_memory());
          }
        }
        n += black_box(items).len();
      }
      Ok(n)
    })
  }

  pub(super) fn separated(source: &str) -> usize {
    over(source, |inp| lists!(inp, try_int.separated_by_comma()))
  }

  pub(super) fn separated_while(source: &str) -> usize {
    over(source, |inp| {
      lists!(inp, int.separated_by_comma_while(while_kind(Kind::Int)))
    })
  }

  pub(super) fn delimited(source: &str) -> usize {
    over(source, |inp| {
      lists!(inp, try_int.separated_by_comma().delimited_by_parens())
    })
  }

  pub(super) fn all_rules(source: &str) -> usize {
    over(source, |inp| {
      let list = try_int.separated_by_comma().allow_trailing();
      lists!(inp, list.bounded(1, 8).delimited_by_parens())
    })
  }
}

#[cfg(not(since_0_14))]
mod lists {
  use std::hint::black_box;

  use tokora::{
    Accumulator, EmitterView, InputRef, Parse, ParseContext, ParseInput, Parser, TryParseInput,
    cache::{Peeked, PeekedTokenExt},
    emitter::{
      Emitter, FullContainerEmitter, SeparatedEmitter, TooFewEmitter, TooManyEmitter,
      UnclosedEmitter, UnexpectedLeadingSeparatorEmitter, UnexpectedTrailingSeparatorEmitter,
    },
    utils::typenum::U1,
  };

  use crate::{
    compat::Action,
    fixture::{Err0, Lex, Tok, int_elem, try_int},
  };

  fn decide<'inp, Ctx>(
    mut toks: Peeked<'_, 'inp, Lex<'inp>, U1>,
    _: EmitterView<'_, 'inp, Lex<'inp>, Ctx::Emitter>,
  ) -> Result<Action, Err0>
  where
    Ctx: ParseContext<'inp, Lex<'inp>>,
    Ctx::Emitter: Emitter<'inp, Lex<'inp>, Error = Err0>,
  {
    Ok(match toks.pop_front() {
      Some(tok) if matches!(tok.token(), Tok::Int(_)) => Action::Continue,
      _ => Action::Stop,
    })
  }

  /// Each row over any context whose error is the fixture's: one list after the other, up to the end
  /// of the source.
  macro_rules! rows {
    ($($name:ident: $list:expr;)+) => {$(
      pub(super) fn $name(source: &str) -> usize {
        fn row<'inp, Ctx>(inp: &mut InputRef<'inp, '_, Lex<'inp>, Ctx>) -> Result<usize, Err0>
        where
          Ctx: ParseContext<'inp, Lex<'inp>>,
          Ctx::Emitter: Emitter<'inp, Lex<'inp>, Error = Err0>
            + SeparatedEmitter<'inp, Lex<'inp>>
            + FullContainerEmitter<'inp, Lex<'inp>>
            + TooFewEmitter<'inp, Lex<'inp>>
            + TooManyEmitter<'inp, Lex<'inp>>
            + UnclosedEmitter<'inp, Lex<'inp>>
            + UnexpectedLeadingSeparatorEmitter<'inp, Lex<'inp>>
            + UnexpectedTrailingSeparatorEmitter<'inp, Lex<'inp>>,
        {
          let mut n = 0;
          while inp.peek_one()?.is_some() {
            let items: Vec<i64> = $list.collect().parse_input(inp)?;
            n += black_box(items).len();
          }
          Ok(n)
        }
        Parser::new().apply(row).parse_str(source).expect("the source has no error")
      }
    )+};
  }

  rows! {
    repeated: try_int.repeated();
    repeated_while: int_elem.repeated_while::<_, U1>(decide::<Ctx>);
    separated: try_int.separated_by_comma();
    separated_while: int_elem.separated_by_comma_while::<_, U1>(decide::<Ctx>);
    delimited: try_int.separated_by_comma().delimited_by_parens();
    all_rules: try_int.separated_by_comma().allow_trailing().bounded(1, 8).delimited_by_parens();
  }
}
