//! Lex first, parse afterwards.
//!
//! Some programs have all tokens before they parse: a highlighter made them, or a pass between the
//! lexer and the parser drops, joins or adds some. Then the parser's source is the list of tokens,
//! and an offset is a place in that list. Here it is the number of a token together with its place in
//! the text, so that each span, and with it each error, points into the text that a person wrote.
//!
//! The grammar is a row of statements: `name = sum ;`, or a `sum ;` alone.
//!
//! ```text
//! cargo run --example tokens_first
//! ```

use core::{fmt, ops::RangeBounds};

use tokora::{
  ReadFrontier, ScanLookahead, SimpleSpan, Source,
  next::{
    Aside, Failure, Fatal, FatalContext, Input, Lexer, PResult, Scan,
    problem::{UnexpectedEndOf, UnexpectedTokenOf},
  },
  parse::ParseAttempt,
  utils::Expected,
};

// ── the first pass: all tokens of a text ──

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
  Name,
  Number,
  Equal,
  Plus,
  Semi,
}

impl fmt::Display for Kind {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match self {
      Self::Name => "a name",
      Self::Number => "a number",
      Self::Equal => "`=`",
      Self::Plus => "`+`",
      Self::Semi => "`;`",
    })
  }
}

/// A token of the first pass: its kind and where it lies in the text.
#[derive(Debug, Clone, Copy)]
struct Lexed {
  kind: Kind,
  start: usize,
  end: usize,
}

/// Lexes a text whole. How that is done is of no interest to the parser.
fn lex(text: &str) -> Vec<Lexed> {
  let bytes = text.as_bytes();
  let run = |from: usize, of: fn(&u8) -> bool| {
    from + bytes[from..].iter().take_while(|byte| of(byte)).count()
  };
  let mut tokens = Vec::new();
  let mut start = 0;
  while let Some(&byte) = bytes.get(start) {
    let (kind, end) = match byte {
      b'a'..=b'z' => (Kind::Name, run(start, u8::is_ascii_lowercase)),
      b'0'..=b'9' => (Kind::Number, run(start, u8::is_ascii_digit)),
      b'=' => (Kind::Equal, start + 1),
      b'+' => (Kind::Plus, start + 1),
      b';' => (Kind::Semi, start + 1),
      _ => {
        start += 1;
        continue;
      }
    };
    tokens.push(Lexed { kind, start, end });
    start = end;
  }
  tokens
}

// ── the source of the second pass ──

/// A text and its tokens.
#[derive(Debug)]
struct Tokens<'t> {
  text: &'t str,
  tokens: &'t [Lexed],
}

/// The number of a token, and a place in the text.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Place {
  token: usize,
  byte: usize,
}

/// A piece of this source is a piece of the text.
impl<'t> Source<Place> for Tokens<'t> {
  type Slice<'s>
    = &'t str
  where
    Self: 's;

  fn is_empty(&self) -> bool {
    self.tokens.is_empty()
  }

  fn len(&self) -> Place {
    Place {
      token: self.tokens.len(),
      byte: self.tokens.last().map_or(0, |last| last.end),
    }
  }

  fn as_slice(&self) -> &'t str {
    self.text
  }

  fn slice<R: RangeBounds<Place>>(&self, range: R) -> Option<&'t str> {
    let start = range.start_bound().map(|place| place.byte);
    let end = range.end_bound().map(|place| place.byte);
    self.text.get((start, end))
  }

  fn is_boundary(&self, at: Place) -> bool {
    self.text.is_char_boundary(at.byte)
  }
}

/// What the parser is handed: the kind, and the text.
#[derive(Debug, Clone, PartialEq)]
struct Token<'t>(Kind, &'t str);

impl<'t> tokora::Token<'t> for Token<'t> {
  type Kind = Kind;
  type Error = core::convert::Infallible;

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

  fn kind(&self) -> Kind {
    self.0
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

/// The lexer of the second pass: it finds the next token in the list.
struct Listed;

impl<'inp> Lexer<'inp> for Listed {
  type Offset = Place;
  type Source = Tokens<'inp>;
  type Token = Token<'inp>;
  type State = ();
  type Scratch = ();
  type Span = SimpleSpan<Place>;

  fn scan(
    src: &'inp Tokens<'inp>,
    at: Place,
    (): &mut (),
    _: &mut Aside<Token<'inp>, core::convert::Infallible>,
    (): &mut (),
  ) -> Scan<Kind, Place> {
    let Some(&Lexed { kind, start, end }) = src.tokens.get(at.token) else {
      return Scan::End { at };
    };
    let start = Place { byte: start, ..at };
    let end = Place {
      token: at.token + 1,
      byte: end,
    };
    // It was decided by the first pass, so the last token is given at once, even if more come.
    Scan::Token { kind, start, end }.looked(ReadFrontier::ReadTo(start))
  }

  fn token(kind: Kind, text: &'inp str) -> Token<'inp> {
    Token(kind, text)
  }
}

// ── the grammar ──

/// An error, and the place in the text that it is about.
#[derive(Debug, PartialEq)]
struct Wrong {
  byte: usize,
  what: String,
}

type Cx<'inp> = FatalContext<'inp, Listed, Wrong>;
type In<'inp> = Input<'inp, Cx<'inp>>;

impl From<core::convert::Infallible> for Wrong {
  fn from(never: core::convert::Infallible) -> Self {
    match never {}
  }
}

impl<'inp> From<UnexpectedTokenOf<'inp, Cx<'inp>>> for Wrong {
  fn from(token: UnexpectedTokenOf<'inp, Cx<'inp>>) -> Self {
    let found = token.found().map_or("nothing", |token| token.1);
    Self {
      byte: token.span_ref().start().byte,
      what: format!("{}, found `{found}`", expected(token.expected())),
    }
  }
}

impl<'inp> From<UnexpectedEndOf<'inp, Cx<'inp>>> for Wrong {
  fn from(end: UnexpectedEndOf<'inp, Cx<'inp>>) -> Self {
    Self {
      byte: end.offset_ref().byte,
      what: format!("{}, found the end", expected(end.expected())),
    }
  }
}

fn expected(kinds: Option<&Expected<'_, Kind>>) -> String {
  kinds.map_or_else(|| "something is wrong".into(), Expected::to_string)
}

/// `Some` name for an assignment, and the sum.
type Statement<'inp> = (Option<&'inp str>, u64);

fn statement<'inp>(inp: &mut In<'inp>) -> PResult<'inp, Statement<'inp>, Cx<'inp>> {
  // An attempt: a name is the start of an assignment only if a `=` follows. A stop, such as the end of
  // the tokens that are there so far, is no refusal: `?` lets it through.
  let target = inp.attempt_parse(|inp| {
    let Some(name) = inp.eat(Kind::Name)? else {
      return Ok(ParseAttempt::Decline);
    };
    Ok(match inp.eat(Kind::Equal)? {
      Some(_) => ParseAttempt::Accept(inp.text(&name)),
      None => ParseAttempt::Decline,
    })
  })?;
  let mut sum = number(inp)?;
  while inp.eat(Kind::Plus)?.is_some() {
    sum += number(inp)?;
  }
  inp.expect(Kind::Semi)?;
  Ok((target.into_option(), sum))
}

fn number<'inp>(inp: &mut In<'inp>) -> PResult<'inp, u64, Cx<'inp>> {
  let span = inp.expect(Kind::Number)?;
  let digits = inp.text(&span);
  digits.parse().map_err(|_| {
    Failure::Error(Wrong {
      byte: span.start().byte,
      what: format!("{digits} is too large"),
    })
  })
}

/// Goes on behind the next `;`.
fn next_statement<'inp>(inp: &mut In<'inp>) -> PResult<'inp, (), Cx<'inp>> {
  inp.skip_while(|token| token.data.0 != Kind::Semi)?;
  inp.eat(Kind::Semi).map(drop)
}

/// How many tokens the next statement has: a look as wide as it takes.
fn width<'inp>(inp: &mut In<'inp>) -> PResult<'inp, usize, Cx<'inp>> {
  let mut ahead = inp.ahead();
  while let Some(kind) = ahead.next()? {
    if kind == Kind::Semi {
      break;
    }
  }
  Ok(ahead.given())
}

fn main() {
  let text = "one = 1;\ntwo = one + 1;\n40 + 2;";
  let tokens = lex(text);
  let source = Tokens {
    text,
    tokens: &tokens,
  };
  let mut inp = In::new(&source, Fatal);
  while inp.is_end() == Ok(false) {
    let tokens = width(&mut inp).unwrap_or(0);
    match statement(&mut inp) {
      Ok((name, sum)) => println!("{} = {sum} ({tokens} tokens)", name.unwrap_or("_")),
      Err(Failure::Error(Wrong { byte, what })) => {
        let line = text[..byte].matches('\n').count() + 1;
        let column = byte - text[..byte].rfind('\n').map_or(0, |at| at + 1) + 1;
        println!("{line}:{column}: {what}");
        let _ = next_statement(&mut inp);
      }
      Err(Failure::Halt(halt)) => return println!("{halt}"),
    }
  }
}

#[cfg(test)]
mod tests {
  use tokora::next::{Halt, Limits};

  use super::*;

  fn all(text: &str) -> Vec<Result<Statement<'_>, Wrong>> {
    let tokens = lex(text).leak();
    let source = Box::leak(Box::new(Tokens { text, tokens }));
    let mut inp = In::new(source, Fatal);
    let mut all = Vec::new();
    while inp.is_end() == Ok(false) {
      match statement(&mut inp) {
        Ok(statement) => all.push(Ok(statement)),
        Err(failure) => {
          all.push(Err(failure.error().expect("no stop")));
          let _ = next_statement(&mut inp);
        }
      }
    }
    all
  }

  #[test]
  fn an_error_points_into_the_text() {
    let text = "a = 1;  1 + ; 2 + 3;\n b = 4";
    let wrong = |byte, what: &str| {
      Err(Wrong {
        byte,
        what: what.into(),
      })
    };
    assert_eq!(
      all(text),
      [
        Ok((Some("a"), 1)),
        wrong(12, "expected 'a number', found `;`"),
        Ok((None, 5)),
        wrong(27, "expected '`;`', found the end"),
      ]
    );
  }

  #[test]
  fn a_look_is_as_wide_as_it_takes() {
    let text = format!("{}1; 2;", "1 + ".repeat(500));
    let tokens = lex(&text);
    let source = Tokens {
      text: &text,
      tokens: &tokens,
    };
    let mut inp = In::new(&source, Fatal);
    assert_eq!(width(&mut inp), Ok(1002));
    assert_eq!(statement(&mut inp), Ok((None, 501)));
    assert_eq!(width(&mut inp), Ok(2));
  }

  /// The first pass runs ahead of the second: more tokens come, and the parse goes on behind the
  /// last statement.
  #[test]
  fn tokens_may_come_in_pieces() {
    let text = "a = 1; b = 2 + 3; 4;";
    let tokens = lex(text);
    for step in 1..tokens.len() {
      let mut from = In::new(&Tokens { text, tokens: &[] }, Fatal).resume();
      let mut sums = Vec::new();
      for len in (step..tokens.len() + step).step_by(step) {
        let tokens = &tokens[..len.min(tokens.len())];
        let source = Tokens { text, tokens };
        let limits = Limits {
          is_final: len >= tokens.len() && tokens.len() == 12,
          ..Limits::DEFAULT
        };
        let mut inp = In::resume_at(&source, from, Fatal, limits);
        loop {
          match statement(&mut inp) {
            Ok((_, sum)) => {
              sums.push(sum);
              from = inp.resume();
            }
            Err(Failure::Halt(Halt::Incomplete { .. })) => break,
            Err(failure) => {
              assert!(matches!(inp.is_end(), Ok(true)), "{failure:?}");
              break;
            }
          }
        }
      }
      assert_eq!(sums, [1, 5, 4], "in steps of {step}");
    }
  }
}
