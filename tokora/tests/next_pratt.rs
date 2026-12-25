#![cfg(all(feature = "std", feature = "combinators", feature = "pratt"))]

//! The engines for expressions, over the new input, against a model of the rules: every short text
//! over the table of today's tests, and long ones by chance. Today's engines are read by the same
//! model.

mod flat_fixture;

use std::{cell::RefCell, collections::HashMap};

use flat_fixture::{Expr, Fail, Fold, LexErr, Tok, take_folds};
use tokora::{
  SimpleSpan,
  next::{
    self, Context, Failure, FatalContext, Input, PResult, ParseAttempt, ParseInput, TryParseInput,
    emitter::Fatal,
    lexer::{Aside, Scan},
    pratt::{PrattHandler, PrattTable, Spelled, SpelledInfix, flat, pratt},
  },
  pratt::{PrattInfix, PrattLHS, PrattRHS, Precedenced},
  span::Spanned,
  token::PrattToken as _,
};

// ── The model ─────────────────────────────────────────────────────────────────────────────────

/// Which operators an operand's place lets in.
#[derive(Clone, Copy)]
struct Floor {
  power: u8,
  strict: bool,
}

impl Floor {
  fn admits(self, power: u8) -> bool {
    power > self.power || !self.strict && power == self.power
  }
}

/// The rules of precedence, worked out on the text itself.
struct Model<'s> {
  text: &'s [u8],
  /// Behind the last byte that belongs to the expression.
  at: usize,
  /// Blanks are tokens.
  blanks: bool,
}

/// What came of an expression, and where it ended.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Came {
  tree: Result<String, Fail>,
  at: usize,
}

impl Model<'_> {
  /// The expression at the start of `text`.
  fn of(text: &str, floor: u8, blanks: bool) -> Came {
    let mut model = Model {
      text: text.as_bytes(),
      at: 0,
      blanks,
    };
    let floor = Floor {
      power: floor,
      strict: false,
    };
    let tree = model.expression(floor, false);
    Came { tree, at: model.at }
  }

  /// The place behind the blanks at `at`.
  fn past(&self, at: usize) -> usize {
    let rest = &self.text[at..];
    at + rest.iter().take_while(|byte| **byte == b' ').count()
  }

  fn next(&self) -> Option<(usize, Tok)> {
    let at = self.past(self.at);
    self.text.get(at).map(|&byte| (at + 1, Tok(byte)))
  }

  fn expression(&mut self, floor: Floor, right: bool) -> Result<String, Fail> {
    let first = self
      .next()
      .map(|(end, token)| (end, token, token.try_pratt_lhs()));
    let mut left = match first {
      Some((end, token, Some(PrattLHS::Operand(())))) => {
        self.at = end;
        char::from(token.0).to_string()
      }
      Some((end, token, Some(PrattLHS::Prefix(prefix)))) => {
        self.at = end;
        let floor = Floor {
          power: prefix.into_precedence(),
          strict: false,
        };
        let operand = self.expression(floor, false)?;
        format!("({}{operand})", char::from(token.0))
      }
      _ => {
        // The blanks in front of an operand are taken before it is missed.
        if self.blanks {
          self.at = self.past(self.at);
        }
        let (at, terminal) = (self.at, false);
        return Err(match right {
          true => Fail::EoRhs { at, terminal },
          false => Fail::EoLhs { at, terminal },
        });
      }
    };
    let mut neither = None;
    while let Some((end, token)) = self.next() {
      let sign = char::from(token.0);
      match token.try_pratt_rhs() {
        Some(PrattRHS::Postfix(postfix)) if floor.admits(*postfix.precedence()) => {
          self.at = end;
          left = format!("({left}{sign})");
        }
        Some(PrattRHS::Adjacent(adjacent)) if floor.admits(*adjacent.precedence()) => {
          let at = self.at;
          return Err(if neither == Some(adjacent.into_precedence()) {
            Fail::Chain { at }
          } else {
            Fail::EoRhs {
              at,
              terminal: false,
            }
          });
        }
        Some(PrattRHS::Infix(infix)) if floor.admits(*infix.precedence()) => {
          let (how, power) = infix.into_components();
          if neither == Some(power) {
            return Err(Fail::Chain { at: self.at });
          }
          self.at = end;
          let strict = !matches!(how, PrattInfix::Right(()));
          let right = self.expression(Floor { power, strict }, true)?;
          left = format!("({left}{sign}{right})");
          neither = matches!(how, PrattInfix::Neither(())).then_some(power);
        }
        _ => break,
      }
    }
    Ok(left)
  }
}

// ── The new engines ───────────────────────────────────────────────────────────────────────────

/// One token for each byte. Blanks are skipped, or tokens too.
struct Bytes<const SKIP: bool>;

impl<'inp, const SKIP: bool> next::Lexer<'inp> for Bytes<SKIP> {
  type Offset = usize;
  type Source = str;
  type Token = Tok;
  type State = ();
  type Scratch = ();
  type Span = SimpleSpan;

  const SURFACES_TRIVIA: bool = !SKIP;

  fn scan(
    src: &'inp str,
    mut at: usize,
    _: &mut (),
    out: &mut Aside<Tok, LexErr>,
    _: &mut (),
  ) -> Scan<u8> {
    let text = src.as_bytes();
    while SKIP && text.get(at) == Some(&b' ') {
      at += 1;
    }
    match text.get(at) {
      None => Scan::End { at },
      Some(b'$') => out.error(LexErr, at, at + 1),
      Some(&kind) => Scan::Token {
        kind,
        start: at,
        end: at + 1,
      },
    }
  }

  fn token(kind: u8, _: &'inp str) -> Tok {
    Tok(kind)
  }
}

type Cx<'inp, const SKIP: bool> = FatalContext<'inp, Bytes<SKIP>, Fail>;

const TABLE: PrattTable<Expr, u8> = PrattTable::new();

/// A digit, as its own text.
struct Digit;

impl<'inp, C: Context<'inp, Lexer: next::Lexer<'inp, Token = Tok>>> TryParseInput<'inp, C>
  for Digit
{
  type Output = String;

  fn try_parse_input(
    &mut self,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, ParseAttempt<String>, C> {
    let digit =
      inp.try_expect_map(|token| token.data.0.is_ascii_digit().then_some(token.data.0))?;
    Ok(match digit {
      Some((digit, _)) => ParseAttempt::Accept(char::from(digit).to_string()),
      None => ParseAttempt::Decline,
    })
  }
}

type Sign = Spanned<Tok, SimpleSpan>;

fn sign(token: &Sign) -> char {
  char::from(token.data.0)
}

fn written<T>(operator: &PrattInfix<T, T, T>) -> &T {
  match operator {
    PrattInfix::Left(token) | PrattInfix::Right(token) | PrattInfix::Neither(token) => token,
  }
}

fn on_prefix<'inp, const SKIP: bool>(
  _: &mut Input<'inp, Cx<'inp, SKIP>>,
  operand: String,
  operator: Precedenced<Sign, u8>,
) -> PResult<'inp, String, Cx<'inp, SKIP>> {
  Ok(format!("({}{operand})", sign(operator.token_ref())))
}

fn on_infix<'inp, const SKIP: bool>(
  _: &mut Input<'inp, Cx<'inp, SKIP>>,
  left: String,
  right: String,
  operator: Precedenced<PrattInfix<Sign, Sign, Sign>, u8>,
) -> PResult<'inp, String, Cx<'inp, SKIP>> {
  Ok(format!(
    "({left}{}{right})",
    sign(written(operator.token_ref()))
  ))
}

fn on_postfix<'inp, const SKIP: bool>(
  _: &mut Input<'inp, Cx<'inp, SKIP>>,
  operand: String,
  operator: Precedenced<Sign, u8>,
) -> PResult<'inp, String, Cx<'inp, SKIP>> {
  Ok(format!("({operand}{})", sign(operator.token_ref())))
}

fn error<T>(out: Result<T, Failure<Fail>>) -> Result<T, Fail> {
  out.map_err(|failure| match failure {
    Failure::Error(error) => error,
    Failure::Halt(halt) => panic!("{halt}"),
  })
}

/// On the call stack.
fn on_calls<const SKIP: bool>(text: &str, floor: u8) -> Came {
  let mut inp = Input::<Cx<'_, SKIP>>::new(text, Fatal);
  let mut parser = pratt(
    TABLE.lhs(Digit),
    TABLE.rhs(),
    on_prefix,
    on_infix,
    on_postfix,
  )
  .min_precedence(floor);
  let tree = error(parser.parse_input(&mut inp));
  let at = inp.offset();
  Came { tree, at }
}

/// On a stack of its own.
fn on_a_stack<const SKIP: bool>(text: &str, floor: u8) -> Came {
  let mut inp = Input::<Cx<'_, SKIP>>::new(text, Fatal);
  let mut parser = flat(TABLE, Digit)
    .min_precedence(floor)
    .folding(on_prefix, on_infix, on_postfix);
  let tree = error(parser.parse_input(&mut inp));
  let at = inp.offset();
  Came { tree, at }
}

/// Writes down the items in the order of the text.
#[derive(Default)]
struct Items(String);

impl<'inp, C: Context<'inp>> PrattHandler<'inp, u8, String, C> for Items
where
  C::Lexer: next::Lexer<'inp, Token = Tok>,
{
  fn on_prefix(
    &mut self,
    _: &mut Input<'inp, C>,
    operator: Precedenced<Spelled<'inp, C>, u8>,
  ) -> PResult<'inp, (), C> {
    self.0.push(char::from(operator.token_ref().data.0));
    Ok(())
  }

  fn on_operand(&mut self, _: &mut Input<'inp, C>, operand: String) -> PResult<'inp, (), C> {
    self.0.push_str(&operand);
    Ok(())
  }

  fn on_infix(
    &mut self,
    _: &mut Input<'inp, C>,
    operator: Precedenced<SpelledInfix<'inp, C>, u8>,
  ) -> PResult<'inp, (), C> {
    self
      .0
      .push(char::from(written(operator.token_ref()).data.0));
    Ok(())
  }

  fn on_postfix(
    &mut self,
    _: &mut Input<'inp, C>,
    operator: Precedenced<Spelled<'inp, C>, u8>,
  ) -> PResult<'inp, (), C> {
    self.0.push(char::from(operator.token_ref().data.0));
    Ok(())
  }
}

/// The items one by one.
fn as_items<const SKIP: bool>(text: &str, floor: u8) -> Came {
  let mut inp = Input::<Cx<'_, SKIP>>::new(text, Fatal);
  let mut items = Items::default();
  let mut parser = flat(TABLE, Digit).min_precedence(floor);
  let tree = error(parser.parse_into(&mut inp, &mut items)).map(|()| items.0);
  let at = inp.offset();
  Came { tree, at }
}

/// Folded into one token, by the tokens' own table. `None`: there is no expression.
fn as_one_token(text: &str, floor: u8) -> Option<Came> {
  let mut inp = Input::<Cx<'_, true>>::new(text, Fatal);
  let trees = RefCell::new(HashMap::<(usize, usize), String>::new());
  let tree = |token: &Sign| {
    let span = (token.span.start(), token.span.end());
    match trees.borrow().get(&span) {
      Some(tree) => tree.clone(),
      None => sign(token).to_string(),
    }
  };
  let one = |start: usize, end: usize, text: String| {
    trees.borrow_mut().insert((start, end), text);
    Ok(Spanned::new(SimpleSpan::new(start, end), Tok(b'0')))
  };
  let came = inp.pratt_with_min_precedence(
    PrattTable::<Expr, _>::new(),
    |operator: Sign, operand: Sign, _: &mut _| {
      let text = format!("({}{})", sign(&operator), tree(&operand));
      one(operator.span.start(), operand.span.end(), text)
    },
    |left: Sign,
     right: Sign,
     operator: Spanned<PrattInfix<Tok, Tok, Tok>, SimpleSpan>,
     _: &mut _| {
      let sign = char::from(written(&operator.data).0);
      let text = format!("({}{sign}{})", tree(&left), tree(&right));
      one(left.span.start(), right.span.end(), text)
    },
    |operand: Sign, operator: Sign, _: &mut _| {
      let text = format!("({}{})", tree(&operand), sign(&operator));
      one(operand.span.start(), operator.span.end(), text)
    },
    floor,
  );
  let tree = match error(came) {
    Ok(None) => return None,
    Ok(Some(token)) => Ok(tree(&token)),
    Err(fail) => Err(fail),
  };
  let at = inp.offset();
  Some(Came { tree, at })
}

// ── Folds that read on ────────────────────────────────────────────────────────────────────────

thread_local! {
  static READ: RefCell<Vec<Fold>> = const { RefCell::new(Vec::new()) };
}

/// Takes the signs that a fold wants behind its operator, if all of them come next: `0` stands for
/// any digit. Writes the fold down.
fn read_on<'inp>(inp: &mut Input<'inp, Cx<'inp, true>>, operator: &Sign, place: char) -> String {
  let wanted = match (place, operator.data.0) {
    ('<', b'p') | ('|', b't') => "+",
    ('|', b'i') => "e0",
    ('>', b'[') => "0]",
    _ => "",
  };
  let read = inp.attempt(|inp| {
    let mut read = String::new();
    for wanted in wanted.bytes() {
      let next = inp.try_expect(|token| {
        let sign = token.data.0;
        sign == wanted || wanted == b'0' && sign.is_ascii_digit()
      });
      read.push(sign(&next.ok().flatten()?));
    }
    Some(read)
  });
  let read = read.unwrap_or_default();
  let fold = Fold {
    byte: operator.data.0,
    at: operator.span.start(),
    end: inp.offset(),
    read: !read.is_empty(),
  };
  READ.with_borrow_mut(|folds| folds.push(fold));
  read
}

fn read_prefix<'inp>(
  inp: &mut Input<'inp, Cx<'inp, true>>,
  operand: String,
  operator: Precedenced<Sign, u8>,
) -> PResult<'inp, String, Cx<'inp, true>> {
  let operator = operator.into_data();
  let read = read_on(inp, &operator, '<');
  Ok(format!("({}{operand}{read})", sign(&operator)))
}

fn read_infix<'inp>(
  inp: &mut Input<'inp, Cx<'inp, true>>,
  left: String,
  right: String,
  operator: Precedenced<PrattInfix<Sign, Sign, Sign>, u8>,
) -> PResult<'inp, String, Cx<'inp, true>> {
  let operator = operator.into_data();
  let operator = written(&operator);
  let read = read_on(inp, operator, '|');
  Ok(format!("({left}{}{right}{read})", sign(operator)))
}

fn read_postfix<'inp>(
  inp: &mut Input<'inp, Cx<'inp, true>>,
  operand: String,
  operator: Precedenced<Sign, u8>,
) -> PResult<'inp, String, Cx<'inp, true>> {
  let operator = operator.into_data();
  let read = read_on(inp, &operator, '>');
  Ok(format!("({operand}{}{read})", sign(&operator)))
}

/// Folds that read on, over both engines and today's: the same trees, the same folds in the same
/// order, each at the same place.
fn check_reading_on(text: &str, floor: u8) {
  let case = format!("{text:?} at {floor}");
  let mut inp = Input::<Cx<'_, true>>::new(text, Fatal);
  let mut parser = pratt(
    TABLE.lhs(Digit),
    TABLE.rhs(),
    read_prefix,
    read_infix,
    read_postfix,
  )
  .min_precedence(floor);
  let tree = error(parser.parse_input(&mut inp));
  let at = inp.offset();
  let calls = (Came { tree, at }, READ.take());

  let mut inp = Input::<Cx<'_, true>>::new(text, Fatal);
  let mut parser =
    flat(TABLE, Digit)
      .min_precedence(floor)
      .folding(read_prefix, read_infix, read_postfix);
  let tree = error(parser.parse_input(&mut inp));
  let at = inp.offset();
  let stack = (Came { tree, at }, READ.take());
  assert_eq!(calls, stack, "{case}");

  drop(take_folds());
  let today = (today::reading_on(text, floor), take_folds());
  assert_eq!(stack, today, "today's folding, {case}");
}

// ── Today's engines ───────────────────────────────────────────────────────────────────────────

mod today {
  use tokora::{
    Parse as _, ParseInput as _, Parser, ParserContext,
    emitter::Fatal,
    pratt::{flat, pratt},
  };

  use super::{
    Came,
    flat_fixture::{
      FatalIr, Operand, TABLE, fold_infix, fold_postfix, fold_prefix, read_infix, read_postfix,
      read_prefix,
    },
  };

  fn run<const SKIP: bool>(
    text: &str,
    go: impl FnOnce(&mut FatalIr<'_, '_, SKIP>) -> Came,
  ) -> Came {
    let mut go = Some(go);
    Parser::with_context(ParserContext::new(Fatal::new()))
      .apply(|inp: &mut FatalIr<'_, '_, SKIP>| Ok(go.take().expect("one run")(inp)))
      .parse_str(text)
      .expect("the parse's own error is caught")
  }

  pub fn on_calls<const SKIP: bool>(text: &str, floor: u8) -> Came {
    run::<SKIP>(text, |inp| {
      let tree = pratt(
        TABLE.lhs(Operand::STRICT),
        TABLE.rhs(),
        fold_prefix,
        fold_infix,
        fold_postfix,
      )
      .min_precedence(floor)
      .parse_input(inp);
      let at = inp.span().end();
      Came { tree, at }
    })
  }

  pub fn reading_on(text: &str, floor: u8) -> Came {
    run::<true>(text, |inp| {
      let tree = flat(TABLE, Operand::STRICT)
        .min_precedence(floor)
        .folding(read_prefix, read_infix, read_postfix)
        .parse_input(inp);
      let at = inp.span().end();
      Came { tree, at }
    })
  }

  pub fn on_a_stack<const SKIP: bool>(text: &str, floor: u8) -> Came {
    run::<SKIP>(text, |inp| {
      let tree = flat(TABLE, Operand::STRICT)
        .min_precedence(floor)
        .folding(fold_prefix, fold_infix, fold_postfix)
        .parse_input(inp);
      let at = inp.span().end();
      Came { tree, at }
    })
  }
}

/// Today's engines come to the same, but for one report: on the call stack every missing operand is
/// told as one on the left.
fn check_today(text: &str, floor: u8, calls: &Came, stack: &Came) {
  let case = format!("{text:?} at {floor}");
  let mut today = today::on_calls::<true>(text, floor);
  if let (Err(Fail::EoLhs { at, terminal }), Err(Fail::EoRhs { .. })) = (&today.tree, &calls.tree) {
    let (at, terminal) = (*at, *terminal);
    today.tree = Err(Fail::EoRhs { at, terminal });
  }
  assert_eq!(&today, calls, "today's pratt, {case}");
  let today = today::on_a_stack::<true>(text, floor);
  assert_eq!(&today, stack, "today's folding, {case}");
}

// ── The texts ─────────────────────────────────────────────────────────────────────────────────

/// Every sign of the table that a fold does not read on from, and one that is in no table.
const SIGNS: &[u8] = b"1-~+&*^=<>!?%@;";

/// Every text of at most `longest` signs out of `signs`.
fn each_text(signs: &[u8], longest: usize, mut f: impl FnMut(&str)) {
  let mut text = String::new();
  let mut at = vec![0];
  while let Some(last) = at.last_mut() {
    if *last == signs.len() {
      at.pop();
      text.pop();
      continue;
    }
    text.push(char::from(signs[*last]));
    *last += 1;
    f(&text);
    if at.len() < longest {
      at.push(0);
    } else {
      text.pop();
    }
  }
}

struct Rng(u64);

impl Rng {
  fn below(&mut self, n: usize) -> usize {
    self.0 ^= self.0 << 13;
    self.0 ^= self.0 >> 7;
    self.0 ^= self.0 << 17;
    (self.0 % n as u64) as usize
  }

  fn pick(&mut self, signs: &[u8]) -> char {
    char::from(signs[self.below(signs.len())])
  }

  /// A text that is an expression for the most part, with blanks between its signs.
  fn text(&mut self) -> String {
    let mut text = String::new();
    let blank = |rng: &mut Self, text: &mut String| {
      for _ in 0..rng.below(5).saturating_sub(2) {
        text.push(' ');
      }
    };
    for operand in 0..1 + self.below(7) {
      if operand > 0 {
        blank(self, &mut text);
        text.push(self.pick(b"+-&*^=<<>>"));
      }
      for _ in 0..self.below(5).saturating_sub(2) {
        blank(self, &mut text);
        text.push(self.pick(b"-~"));
      }
      blank(self, &mut text);
      text.push(if self.below(12) == 0 {
        self.pick(SIGNS)
      } else {
        self.pick(b"123")
      });
      for _ in 0..self.below(5).saturating_sub(2) {
        blank(self, &mut text);
        text.push(self.pick(b"!?%"));
      }
    }
    blank(self, &mut text);
    text
  }
}

/// Floors below, between, at and above the powers of the table.
const FLOORS: [u8; 6] = [0, 11, 12, 15, 25, 51];

// ── The checks ────────────────────────────────────────────────────────────────────────────────

/// What `pratt()` does over a table: the table's second parser refuses an operand behind an operand
/// before the engine can ask whether it belongs to the expression, or makes a chain.
fn table_refuses_first(text: &str, model: &Came) -> bool {
  let rest = text[model.at..].trim_start_matches(' ');
  rest.starts_with('@') && matches!(model.tree, Ok(_) | Err(Fail::Chain { .. }))
}

fn check(text: &str, floor: u8) {
  let case = format!("{text:?} at {floor}");
  let model = Model::of(text, floor, false);
  let calls = on_calls::<true>(text, floor);
  let mut on_calls = model.clone();
  if table_refuses_first(text, &model) {
    on_calls.tree = Err(Fail::EoRhs {
      at: model.at,
      terminal: false,
    });
  }
  assert_eq!(calls, on_calls, "pratt, {case}");
  let stack = on_a_stack::<true>(text, floor);
  assert_eq!(stack, model, "folding, {case}");
  check_today(text, floor, &calls, &stack);
  let items = Came {
    tree: model.tree.clone().map(|tree| tree.replace(['(', ')'], "")),
    at: model.at,
  };
  assert_eq!(as_items::<true>(text, floor), items, "items, {case}");
  match as_one_token(text, floor) {
    Some(came) => assert_eq!(came, model, "tokens, {case}"),
    None => assert!(
      matches!(model.tree, Err(Fail::EoLhs { .. })) && model.at == 0,
      "tokens found no expression, {case}: {model:?}"
    ),
  }
}

/// Over a lexer that gives blanks as tokens. [`flat()`] takes the blanks behind the expression, or
/// in front of the operator that ends it; `pratt()` leaves them.
fn check_blanks(text: &str, floor: u8) {
  let case = format!("{text:?} at {floor}, with blanks");
  let model = Model::of(text, floor, true);
  if !table_refuses_first(text, &model) {
    assert_eq!(on_calls::<false>(text, floor), model, "pratt, {case}");
  }
  let past = |at: usize| at + text[at..].len() - text[at..].trim_start_matches(' ').len();
  let model = Came {
    tree: model.tree.map_err(|fail| match fail {
      Fail::Chain { at } => Fail::Chain { at: past(at) },
      Fail::EoRhs { at, terminal } => Fail::EoRhs {
        at: past(at),
        terminal,
      },
      other => other,
    }),
    at: past(model.at),
  };
  assert_eq!(on_a_stack::<false>(text, floor), model, "folding, {case}");
}

#[test]
fn every_short_text_comes_to_what_the_rules_say() {
  let mut n = 0;
  each_text(SIGNS, 4, |text| {
    check(text, 0);
    check(text, FLOORS[n % FLOORS.len()]);
    n += 1;
  });
  assert!(n > 50_000);
}

#[test]
fn long_texts_come_to_what_the_rules_say() {
  let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
  let mut right = 0;
  for n in 0..20_000 {
    let text = rng.text();
    let floor = FLOORS[n % FLOORS.len()];
    check(&text, floor);
    check_blanks(&text, floor);
    right += usize::from(Model::of(&text, 0, false).tree.is_ok());
  }
  assert!(right > 5_000, "{right} of them are expressions");
}

#[test]
fn folds_that_read_on_are_told_what_today_s_are() {
  let mut n = 0;
  each_text(b"1+pit[]e", 6, |text| {
    // Behind these a fold has nothing to read.
    if text.contains(['p', 'i', 't', '[']) && text.starts_with(['1', 'p']) {
      check_reading_on(text, FLOORS[n % 3]);
      n += 1;
    }
  });
  assert!(n > 50_000, "{n}");
}

// ── Folds that meddle with the input ──────────────────────────────────────────────────────────

/// One token for each byte. In the second mode an `x` is lexed as a `+`.
struct Modal;

impl<'inp> next::Lexer<'inp> for Modal {
  type Offset = usize;
  type Source = str;
  type Token = Tok;
  type State = bool;
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    src: &'inp str,
    at: usize,
    second: &mut bool,
    _: &mut Aside<Tok, LexErr>,
    _: &mut (),
  ) -> Scan<u8> {
    match src.as_bytes().get(at) {
      None => Scan::End { at },
      Some(&byte) => Scan::Token {
        kind: if *second && byte == b'x' { b'+' } else { byte },
        start: at,
        end: at + 1,
      },
    }
  }

  fn token(kind: u8, _: &'inp str) -> Tok {
    Tok(kind)
  }
}

type Modes<'inp> = FatalContext<'inp, Modal, Fail>;

/// A fold that has the source lexed in another way changes the token that waits behind it: that is
/// asked anew what it is, over each engine. `-1x2` is `(-1)+2` once the fold of `-` has said so.
#[test]
fn a_fold_that_changes_the_lexer_s_state_changes_the_next_operator() {
  type In<'inp> = Input<'inp, Modes<'inp>>;
  type Out<'inp, T> = PResult<'inp, T, Modes<'inp>>;
  fn minus<'inp>(inp: &mut In<'inp>, x: String, _: Precedenced<Sign, u8>) -> Out<'inp, String> {
    inp.set_state(true);
    Ok(format!("(-{x})"))
  }
  fn plus<'inp>(
    _: &mut In<'inp>,
    left: String,
    right: String,
    _: Precedenced<PrattInfix<Sign, Sign, Sign>, u8>,
  ) -> Out<'inp, String> {
    Ok(format!("({left}+{right})"))
  }
  fn never<'inp>(_: &mut In<'inp>, _: String, _: Precedenced<Sign, u8>) -> Out<'inp, String> {
    unreachable!("the text has no postfix operator")
  }

  let mut inp = In::new("-1x2;", Fatal);
  let mut parser = pratt(TABLE.lhs(Digit), TABLE.rhs(), minus, plus, never);
  assert_eq!(parser.parse_input(&mut inp), Ok(String::from("((-1)+2)")));
  let mut inp = In::new("-1x2;", Fatal);
  let mut parser = flat(TABLE, Digit).folding(minus, plus, never);
  assert_eq!(parser.parse_input(&mut inp), Ok(String::from("((-1)+2)")));
  // Without the change `x` is no operator.
  let mut inp = In::new("1x2;", Fatal);
  let mut parser = flat(TABLE, Digit).folding(minus, plus, never);
  assert_eq!(parser.parse_input(&mut inp), Ok(String::from("1")));

  let mut inp = In::new("-1x2;", Fatal);
  let mut folds = vec![];
  let log = RefCell::new(&mut folds);
  let token = inp.pratt(
    TABLE,
    |operator, _, inp| {
      inp.set_state(true);
      log.borrow_mut().push('-');
      Ok(operator)
    },
    |left, _, _, _| {
      log.borrow_mut().push('+');
      Ok(left)
    },
    |operand, _, _| Ok(operand),
  );
  assert!(matches!(token, Ok(Some(_))));
  assert_eq!(folds, ['-', '+']);
}

/// A fold that goes back behind its operator would be handed that operator for ever. The parse
/// stops; a debug build says so. It takes a point that was begun in the expression itself.
#[test]
#[cfg_attr(
  debug_assertions,
  should_panic(expected = "a fold went back behind the operator that it was handed")
)]
fn a_fold_cannot_go_back_behind_its_operator() {
  let mut inp = Input::<Cx<'_, true>>::new("1+2;", Fatal);
  let began = core::cell::Cell::new(None);
  let operand = |inp: &mut Input<'static, Cx<'static, true>>| {
    if began.get().is_none() {
      began.set(Some(inp.begin_point()));
    }
    Digit.try_parse_input(inp)
  };
  let out = pratt(
    TABLE.lhs(operand),
    TABLE.rhs(),
    on_prefix,
    |inp: &mut Input<'static, Cx<'static, true>>,
     left,
     _,
     _: Precedenced<PrattInfix<Sign, Sign, Sign>, u8>| {
      if let Some(point) = began.take() {
        inp.rollback_point(point);
      }
      Ok(left)
    },
    on_postfix,
  )
  .parse_input(&mut inp);
  assert_eq!(out, Err(Failure::Halt(next::Halt::stuck(0))));
}

/// A point that is older than the expression is not settled in it.
#[test]
#[should_panic(expected = "an expression or a node that was begun after it is not over")]
fn a_point_that_is_older_than_the_expression_is_not_settled_in_it() {
  let mut inp = Input::<Cx<'_, true>>::new("1+2;", Fatal);
  let point = inp.begin_point();
  let _ = pratt(
    TABLE.lhs(Digit),
    TABLE.rhs(),
    on_prefix,
    |inp: &mut Input<'static, Cx<'static, true>>,
     left,
     _,
     _: Precedenced<PrattInfix<Sign, Sign, Sign>, u8>| {
      inp.rollback_point(point);
      Ok(left)
    },
    on_postfix,
  )
  .parse_input(&mut inp);
}
