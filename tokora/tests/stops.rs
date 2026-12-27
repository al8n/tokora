#![cfg(all(feature = "std", feature = "pratt"))]

//! A stop is no answer. Whatever a parser of the user's makes of one, the parse of a text that is
//! right comes to what it comes to without a limit, or it stops: it never ends with an error of the
//! grammar, and never with another value.
//!
//! Each grammar here is run over a text that it accepts, once without a limit, and then with each
//! kind of limit at each place where it can be met. Its operands are parsers that swallow the stop,
//! in each way that there is but one: a parser that goes back by hand knows what it does.

use std::cell::Cell;

use tokora::{
  Context, Failure, Halt, Input, Lexer, Limits, PResult, ParseAttempt, ParseInput, ParserContext,
  ScanLookahead, SimpleSpan, Token, TryParseInput,
  alloc::DefaultAlloc,
  combinator::opt,
  emitter::{Emitter, Fatal, Silent},
  lexer::{Aside, Scan},
  pratt::{PrattHandler, PrattTable, Spelled, SpelledInfix, flat, pratt},
  pratt::{PrattInfix, PrattLHS, PrattRHS, Precedenced},
  problem::BuiltIn,
  punct::{CloseParen, Comma, OpenParen},
  token::PrattToken,
};

// ── the text ──

/// One byte. Blanks are skipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Tok(u8);

/// Its kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Kind(u8);

impl std::fmt::Display for Kind {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    write!(f, "{}", char::from(self.0))
  }
}

impl Token<'_> for Tok {
  type Kind = Kind;
  type Error = Full;

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::Unbounded;

  fn kind(&self) -> Kind {
    Kind(self.0)
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

/// The lexer has given as many tokens as its state allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Full;

/// How many tokens the lexer may still give.
#[derive(Debug, Clone, Copy)]
struct Left(usize);

struct Lex;

impl<'a> Lexer<'a> for Lex {
  type Offset = usize;
  type Source = str;
  type Token = Tok;
  type State = Left;
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    src: &'a str,
    mut at: usize,
    left: &mut Left,
    out: &mut Aside<Tok, Full>,
    _: &mut (),
  ) -> Scan<Kind> {
    let text = src.as_bytes();
    while text.get(at) == Some(&b' ') {
      at += 1;
    }
    let Some(&byte) = text.get(at) else {
      return Scan::End { at };
    };
    if left.0 == 0 {
      return out.halt(Full, at, at + 1);
    }
    left.0 -= 1;
    Scan::Token {
      kind: Kind(byte),
      start: at,
      end: at + 1,
    }
  }

  fn token(kind: Kind, _: &'a str) -> Tok {
    Tok(kind.0)
  }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Oops {
  Lexer,
  /// A problem that a combinator tells.
  Problem,
  Own,
}

impl From<Full> for Oops {
  fn from(_: Full) -> Self {
    Self::Lexer
  }
}

impl<P: BuiltIn> From<P> for Oops {
  fn from(_: P) -> Self {
    Self::Problem
  }
}

trait Cx<'a>: Context<'a, Lexer = Lex, Error = Oops, Lang = (), Alloc = DefaultAlloc> {}
impl<'a, C> Cx<'a> for C where
  C: Context<'a, Lexer = Lex, Error = Oops, Lang = (), Alloc = DefaultAlloc>
{
}

// ── the ways to swallow a stop ──

thread_local! {
  /// After so many calls the grammar stops the parse itself.
  static CALLS: Cell<usize> = const { Cell::new(usize::MAX) };
}

fn call<'a, C: Cx<'a>>(inp: &mut Input<'a, C>) -> PResult<'a, (), C> {
  match CALLS.get() {
    0 => Err(inp.stop(1)),
    usize::MAX => Ok(()),
    left => {
      CALLS.set(left - 1);
      Ok(())
    }
  }
}

fn sign<'a, C: Cx<'a>>(inp: &mut Input<'a, C>, sign: u8) -> PResult<'a, (), C> {
  match inp.try_expect(|token| token.data.0 == sign)? {
    Some(_) => Ok(()),
    None => Err(Oops::Own.into()),
  }
}

/// `a b`: two reads, a level and a call, each of which can be stopped.
fn pair<'a, C: Cx<'a>>(inp: &mut Input<'a, C>) -> PResult<'a, String, C> {
  sign(inp, b'a')?;
  call(inp)?;
  inp.descend(|inp| sign(inp, b'b'))?;
  Ok(String::from("ab"))
}

/// What a parser makes of a failure that it takes for "not this one".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
  /// It tells the two apart.
  Right,
  Attempt,
  TryAttempt,
  Inner,
  LookAhead,
  Guard,
  Stacked,
}

const WAYS: [Way; 7] = [
  Way::Right,
  Way::Attempt,
  Way::TryAttempt,
  Way::Inner,
  Way::LookAhead,
  Way::Guard,
  Way::Stacked,
];

impl Way {
  /// What `parser` gives, or `None`.
  fn of<'a, C: Cx<'a>, T>(
    self,
    inp: &mut Input<'a, C>,
    mut parser: impl FnMut(&mut Input<'a, C>) -> PResult<'a, T, C>,
  ) -> PResult<'a, Option<T>, C> {
    Ok(match self {
      Self::Right => {
        let out = inp.attempt_parse(|inp| match parser(inp) {
          Ok(out) => Ok(ParseAttempt::Accept(out)),
          Err(Failure::Error(_)) => Ok(ParseAttempt::Decline),
          Err(halt) => Err(halt),
        })?;
        match out {
          ParseAttempt::Accept(out) => Some(out),
          ParseAttempt::Decline => None,
        }
      }
      Self::Attempt => inp.attempt(|inp| parser(inp).ok()),
      Self::TryAttempt => inp.try_attempt(|inp| parser(inp).map_err(drop)).ok(),
      Self::Inner => inp.attempt(|inp| inp.attempt(|inp| parser(inp).ok())),
      Self::LookAhead => {
        if inp.look_ahead(|inp| parser(inp).is_ok()) {
          parser(inp).ok()
        } else {
          None
        }
      }
      Self::Guard => {
        let mut branch = inp.begin();
        match parser(&mut branch) {
          Ok(out) => {
            branch.commit();
            Some(out)
          }
          Err(_) => None,
        }
      }
      Self::Stacked => {
        let mut branch = inp.begin_stacked();
        match parser(&mut branch) {
          Ok(out) => {
            branch.commit();
            Some(out)
          }
          Err(_) => None,
        }
      }
    })
  }
}

/// A pair, or a declining that may hide a stop.
#[derive(Clone, Copy)]
struct Pair(Way);

impl<'a, C: Cx<'a>> TryParseInput<'a, C> for Pair {
  type Output = String;

  fn try_parse_input(&mut self, inp: &mut Input<'a, C>) -> PResult<'a, ParseAttempt<String>, C> {
    Ok(match self.0.of(inp, pair)? {
      Some(pair) => ParseAttempt::Accept(pair),
      None => ParseAttempt::Decline,
    })
  }
}

// ── the grammars ──

struct Expr;

const TABLE: PrattTable<Expr> = PrattTable::new();

impl PrattToken<'_, Expr> for Tok {
  fn try_pratt_lhs(&self) -> Option<PrattLHS<(), (), i64>> {
    match self.0 {
      b'a' => Some(PrattLHS::Operand(())),
      b'-' => Some(PrattLHS::Prefix(Precedenced::new((), 3))),
      _ => None,
    }
  }

  fn try_pratt_rhs(&self) -> Option<PrattRHS<(), (), (), (), i64>> {
    match self.0 {
      b'+' => Some(PrattRHS::Infix(Precedenced::new(PrattInfix::Left(()), 1))),
      b'^' => Some(PrattRHS::Infix(Precedenced::new(PrattInfix::Right(()), 2))),
      b'!' => Some(PrattRHS::Postfix(Precedenced::new((), 4))),
      _ => None,
    }
  }
}

type Sign<'a, C> = Spelled<'a, C>;

/// The folds read on: behind each of them may stand `: a b`.
struct Folds(Way);

impl Folds {
  fn suffix<'a, C: Cx<'a>>(&self, inp: &mut Input<'a, C>) -> PResult<'a, String, C> {
    let suffix = self.0.of(inp, |inp| {
      sign(inp, b':')?;
      pair(inp)
    })?;
    Ok(suffix.map_or_else(String::new, |pair| format!(":{pair}")))
  }
}

fn expression<'a, C: Cx<'a>>(inp: &mut Input<'a, C>, way: Way) -> PResult<'a, String, C> {
  pratt(
    TABLE.lhs(Pair(way)),
    TABLE.rhs(),
    |inp: &mut Input<'a, C>, operand: String, _: Precedenced<Sign<'a, C>, i64>| {
      Ok(format!("(-{operand}{})", Folds(way).suffix(inp)?))
    },
    |inp: &mut Input<'a, C>,
     left: String,
     right: String,
     _: Precedenced<SpelledInfix<'a, C>, i64>| {
      Ok(format!("({left}.{right}{})", Folds(way).suffix(inp)?))
    },
    |inp: &mut Input<'a, C>, operand: String, _: Precedenced<Sign<'a, C>, i64>| {
      Ok(format!("({operand}!{})", Folds(way).suffix(inp)?))
    },
  )
  .parse_input(inp)
}

/// Over parsers of the user's own, of which the second one swallows.
fn own_operators<'a, C: Cx<'a>>(inp: &mut Input<'a, C>, way: Way) -> PResult<'a, String, C> {
  let lhs = |inp: &mut Input<'a, C>| -> PResult<'a, PrattLHS<String, (), i64>, C> {
    match way.of(inp, |inp| sign(inp, b'-'))? {
      Some(()) => Ok(PrattLHS::Prefix(Precedenced::new((), 3))),
      None => pair(inp).map(PrattLHS::Operand),
    }
  };
  let rhs = |inp: &mut Input<'a, C>| -> PResult<'a, PrattRHS<u8, u8, u8, (), i64>, C> {
    for (byte, how, power) in [
      (b'+', PrattInfix::Left(b'+'), 1),
      (b'^', PrattInfix::Right(b'^'), 2),
    ] {
      if way.of(inp, |inp| sign(inp, byte))?.is_some() {
        return Ok(PrattRHS::Infix(Precedenced::new(how, power)));
      }
    }
    Ok(match way.of(inp, |inp| sign(inp, b'!'))? {
      Some(()) => PrattRHS::Postfix(Precedenced::new((), 4)),
      None => PrattRHS::End,
    })
  };
  pratt(
    lhs,
    rhs,
    |_: &mut Input<'a, C>, operand: String, _: Precedenced<(), i64>| Ok(format!("(-{operand})")),
    |_: &mut Input<'a, C>,
     left: String,
     right: String,
     _: Precedenced<PrattInfix<u8, u8, u8>, i64>| { Ok(format!("({left}.{right})")) },
    |_: &mut Input<'a, C>, operand: String, _: Precedenced<(), i64>| Ok(format!("({operand}!)")),
  )
  .parse_input(inp)
}

fn without_calls<'a, C: Cx<'a>>(inp: &mut Input<'a, C>, way: Way) -> PResult<'a, String, C> {
  flat(TABLE, Pair(way))
    .folding(
      |inp: &mut Input<'a, C>, operand: String, _: Precedenced<Sign<'a, C>, i64>| {
        Ok(format!("(-{operand}{})", Folds(way).suffix(inp)?))
      },
      |inp: &mut Input<'a, C>,
       left: String,
       right: String,
       _: Precedenced<SpelledInfix<'a, C>, i64>| {
        Ok(format!("({left}.{right}{})", Folds(way).suffix(inp)?))
      },
      |inp: &mut Input<'a, C>, operand: String, _: Precedenced<Sign<'a, C>, i64>| {
        Ok(format!("({operand}!{})", Folds(way).suffix(inp)?))
      },
    )
    .parse_input(inp)
}

/// A handler that reads on behind each operand.
struct Items(Way, String);

impl<'a, C: Cx<'a>> PrattHandler<'a, i64, String, C> for Items {
  fn on_prefix(
    &mut self,
    _: &mut Input<'a, C>,
    _: Precedenced<Sign<'a, C>, i64>,
  ) -> PResult<'a, (), C> {
    self.1.push('-');
    Ok(())
  }

  fn on_operand(&mut self, inp: &mut Input<'a, C>, operand: String) -> PResult<'a, (), C> {
    self.1.push_str(&operand);
    let suffix = Folds(self.0).suffix(inp)?;
    self.1.push_str(&suffix);
    Ok(())
  }

  fn on_infix(
    &mut self,
    _: &mut Input<'a, C>,
    _: Precedenced<SpelledInfix<'a, C>, i64>,
  ) -> PResult<'a, (), C> {
    self.1.push('.');
    Ok(())
  }

  fn on_postfix(
    &mut self,
    _: &mut Input<'a, C>,
    _: Precedenced<Sign<'a, C>, i64>,
  ) -> PResult<'a, (), C> {
    self.1.push('!');
    Ok(())
  }
}

fn items<'a, C: Cx<'a>>(inp: &mut Input<'a, C>, way: Way) -> PResult<'a, String, C> {
  let mut items = Items(way, String::new());
  flat(TABLE, Pair(way)).parse_into(inp, &mut items)?;
  Ok(items.1)
}

fn bare_items<'a, C: Cx<'a>>(inp: &mut Input<'a, C>, way: Way) -> PResult<'a, String, C> {
  let mut items = Items(way, String::new());
  flat(TABLE, Pair(way)).bare().parse_into(inp, &mut items)?;
  Ok(items.1)
}

/// Over the tokens' own table: an operand is an `a` alone, and the folds read on.
fn one_token<'a, C: Cx<'a>>(inp: &mut Input<'a, C>, way: Way) -> PResult<'a, String, C> {
  let mut folds = String::new();
  let suffixes = std::cell::RefCell::new(&mut folds);
  let read_on = |inp: &mut Input<'a, C>| -> PResult<'a, (), C> {
    let suffix = Folds(way).suffix(inp)?;
    suffixes.borrow_mut().push_str(&suffix);
    suffixes.borrow_mut().push(',');
    Ok(())
  };
  let out = inp.pratt(
    TABLE,
    |operator, _, inp| read_on(inp).map(|()| operator),
    |left, _, _, inp| read_on(inp).map(|()| left),
    |operand, _, inp| read_on(inp).map(|()| operand),
  )?;
  let Some(_) = out else {
    return Err(Oops::Own.into());
  };
  Ok(folds)
}

fn repeated<'a, C: Cx<'a>>(inp: &mut Input<'a, C>, way: Way) -> PResult<'a, String, C> {
  let one = |inp: &mut Input<'a, C>| Pair(way).try_parse_input(inp);
  let pairs: Vec<String> = one.repeated().collect().parse_input(inp)?;
  Ok(pairs.join(" "))
}

fn at_least_two<'a, C: Cx<'a>>(inp: &mut Input<'a, C>, way: Way) -> PResult<'a, String, C> {
  let one = |inp: &mut Input<'a, C>| Pair(way).try_parse_input(inp);
  let pairs: Vec<String> = one.repeated().at_least(2).collect().parse_input(inp)?;
  Ok(pairs.join(" "))
}

impl From<Comma> for Kind {
  fn from(_: Comma) -> Self {
    Self(b',')
  }
}

impl From<OpenParen> for Kind {
  fn from(_: OpenParen) -> Self {
    Self(b'(')
  }
}

impl From<CloseParen> for Kind {
  fn from(_: CloseParen) -> Self {
    Self(b')')
  }
}

fn separated<'a, C: Cx<'a>>(inp: &mut Input<'a, C>, way: Way) -> PResult<'a, String, C> {
  let one = |inp: &mut Input<'a, C>| Pair(way).try_parse_input(inp);
  let list = one.separated_by_comma();
  let pairs: Vec<String> = list.collect().parse_input(inp)?;
  Ok(pairs.join(" "))
}

fn with_a_trailing_comma<'a, C: Cx<'a>>(
  inp: &mut Input<'a, C>,
  way: Way,
) -> PResult<'a, String, C> {
  let one = |inp: &mut Input<'a, C>| Pair(way).try_parse_input(inp);
  let list = one.separated_by_comma().allow_trailing();
  let pairs: Vec<String> = list.collect().parse_input(inp)?;
  Ok(pairs.join(" "))
}

fn in_parens<'a, C: Cx<'a>>(inp: &mut Input<'a, C>, way: Way) -> PResult<'a, String, C> {
  let one = |inp: &mut Input<'a, C>| Pair(way).try_parse_input(inp);
  let list = one.separated_by_comma().at_least(1).delimited_by_parens();
  let pairs: Vec<String> = list.collect().parse_input(inp)?;
  Ok(pairs.join(" "))
}

/// A pair, or an `a` alone: with the stop swallowed the second one fits where it must not.
fn choice<'a, C: Cx<'a>>(inp: &mut Input<'a, C>, way: Way) -> PResult<'a, String, C> {
  let mut out = String::new();
  loop {
    if let ParseAttempt::Accept(pair) = Pair(way).try_parse_input(inp)? {
      out.push_str(&pair);
    } else if inp.try_expect(|token| token.data.0 == b'a')?.is_some() {
      out.push('a');
    } else {
      return Ok(out);
    }
    out.push(' ');
  }
}

/// A pair that may be missing, and what is behind it.
fn optional<'a, C: Cx<'a>>(inp: &mut Input<'a, C>, way: Way) -> PResult<'a, String, C> {
  let mut out = String::new();
  for _ in 0..4 {
    out.push_str(
      &opt(Pair(way))
        .parse_input(inp)?
        .unwrap_or_else(|| String::from("-")),
    );
  }
  Ok(out)
}

/// A pair that has to be there, with a recovery that makes one up.
fn recovered<'a, C: Cx<'a>>(inp: &mut Input<'a, C>, way: Way) -> PResult<'a, String, C> {
  let one = move |inp: &mut Input<'a, C>| -> PResult<'a, String, C> {
    match Pair(way).try_parse_input(inp)? {
      ParseAttempt::Accept(pair) => Ok(pair),
      ParseAttempt::Decline => Err(Oops::Own.into()),
    }
  };
  let mut out = String::new();
  for _ in 0..3 {
    let mut backwards = one.recover(|_: &mut Input<'a, C>, _| Ok(String::from("made up")));
    out.push_str(&backwards.parse_input(inp)?);
    let mut in_place =
      one.inplace_recover(|_: &mut Input<'a, C>, _, _| Ok(String::from("made up")));
    out.push_str(&in_place.parse_input(inp)?);
  }
  Ok(out)
}

// ── the limits ──

/// What came of a parse, with the `;` behind it.
type Came = Result<String, Failure<Oops>>;

/// Runs `grammar`, and then takes the `;` that every text ends with.
macro_rules! came {
  ($emitter:expr, $grammar:ident, $way:expr, $text:expr, $left:expr, $limits:expr) => {{
    let mut inp = Input::<ParserContext<'_, Lex, Oops, _>>::with($text, $left, $emitter, $limits);
    let out = $grammar(&mut inp, $way);
    out.and_then(|out| {
      sign(&mut inp, b';')?;
      Ok(out)
    })
  }};
}

fn stopped(came: &Came, wanted: fn(&Halt) -> bool) -> bool {
  matches!(came, Err(Failure::Halt(halt)) if wanted(halt))
}

macro_rules! holds {
  ($name:ident: $grammar:ident over $text:literal) => {
    #[test]
    fn $name() {
      fn all<M>(make: fn() -> M, heard: bool)
      where
        M: Emitter<'static, Lex, Oops> + 'static,
      {
        const TEXT: &str = $text;
        let most = 2 * TEXT.len() + 2;
        for way in WAYS {
          let (free, any) = (Limits::DEFAULT, Left(usize::MAX));
          CALLS.set(usize::MAX);
          let whole: Came = came!(make(), $grammar, way, TEXT, any, free);
          assert!(whole.is_ok(), "{way:?}: {whole:?}");
          let mut stops = [0; 5];
          let mut check =
            |what: &str, came: Came, n: usize, wanted: fn(&Halt) -> bool, kind: usize| {
              if came == whole {
                return;
              }
              // The lexer's error for its own limit goes to the emitter, which may end the parse.
              let lexer = heard && came == Err(Failure::Error(Oops::Lexer));
              assert!(
                lexer || stopped(&came, wanted),
                "{way:?}, {what} {n}: {came:?} where {whole:?} is meant"
              );
              stops[kind] += 1;
            };
          // Miri takes long for each, so it stops at the beginning and at two places more.
          for n in (0..most).step_by(if cfg!(miri) { most.div_ceil(3) } else { 1 }) {
            let limits = free.with_items(n);
            let out = came!(make(), $grammar, way, TEXT, any, limits);
            check(
              "items",
              out,
              n,
              |halt| matches!(halt, Halt::Budget { .. }),
              0,
            );
            let limits = free.with_levels(n);
            let out = came!(make(), $grammar, way, TEXT, any, limits);
            check(
              "levels",
              out,
              n,
              |halt| matches!(halt, Halt::Depth { .. }),
              1,
            );
            let out = came!(make(), $grammar, way, TEXT, Left(n), free);
            check(
              "tokens",
              out,
              n,
              |halt| matches!(halt, Halt::Lexer { .. }),
              2,
            );
            CALLS.set(n);
            let out = came!(make(), $grammar, way, TEXT, any, free);
            CALLS.set(usize::MAX);
            check(
              "calls",
              out,
              n,
              |halt| matches!(halt, Halt::Stopped { .. }),
              3,
            );
            let limits = free.with_is_final(false);
            let text = &TEXT[..n.min(TEXT.len())];
            let out = came!(make(), $grammar, way, text, any, limits);
            check(
              "bytes",
              out,
              n,
              |halt| matches!(halt, Halt::Incomplete { .. }),
              4,
            );
          }
          assert!(
            stops.iter().all(|met| *met > 0),
            "{way:?}: each kind of stop was met: {stops:?}"
          );
        }
      }
      // The parse goes on after more, so Miri does that one alone.
      all(|| Silent, false);
      if !cfg!(miri) {
        all(|| Fatal, true);
      }
    }
  };
}

holds!(an_expression_on_the_call_stack: expression over "- a b + a b ^ a b ^ a b ! : a b + a b ;");
holds!(an_expression_with_operators_of_its_own: own_operators over "- a b + a b ^ a b ^ a b ! + a b ;");
holds!(an_expression_without_the_call_stack: without_calls over "- a b + a b ^ a b ^ a b ! : a b + a b ;");
holds!(the_items_of_an_expression: items over "- a b : a b + a b ^ a b ^ a b ! + a b ;");
holds!(the_items_of_a_bare_expression: bare_items over "- a b : a b + a b ^ a b ^ a b ! + a b ;");
holds!(an_expression_in_one_token: one_token over "- a + a : a b ^ a ^ a ! + a ;");
holds!(a_repetition: repeated over "a b a b a b ;");
holds!(a_repetition_with_a_minimum: at_least_two over "a b a b a b ;");
holds!(a_list: separated over "a b , a b , a b ;");
holds!(a_list_with_a_trailing_comma: with_a_trailing_comma over "a b , a b , a b , ;");
holds!(a_list_in_parens: in_parens over "( a b , a b , a b ) ;");
holds!(a_choice: choice over "a b a b a a b ;");
holds!(what_may_be_missing: optional over "a b a b a b ;");
holds!(what_is_made_up: recovered over "a b a b a b a b a b a b ;");
