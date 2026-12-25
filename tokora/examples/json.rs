//! JSON parser example demonstrating advanced tokora features.
//!
//! This example parses JSON (objects, arrays, strings, numbers, booleans, null)
//! using `dispatch_on_kind` for deterministic choice, `separated_by` for
//! comma-separated lists, and `delimited` for bracket/brace-delimited containers.
//!
//! Run: `cargo run --example json --features logos`

use tokora::{
  Token as TokenT,
  delimiter::DelimiterKind,
  error::{MissingSyntax, Unclosed, UnexpectedEot, UnexpectedToken},
  logos::{self, Logos},
  next::{
    Ahead, Context, FatalContext, Input, PResult, ParseAttempt, ParseInput, TryParseInput,
    alloc::DefaultAlloc,
    combinator::{Action, expect, punct},
    lexer::logos::LogosLexer,
    parse::{Branch, ParseChoice, parse},
    problem::{Leading, MissingSeparator, Trailing, UnexpectedSeparator},
  },
  punct::{Brace, Bracket, CloseBrace, CloseBracket, Colon, Comma, OpenBrace, OpenBracket},
  span::{SimpleSpan, Spanned},
  token::PunctuatorToken,
  utils::Expected,
};

use std::num::ParseFloatError;

use derive_more::{Display, From, Unwrap};

#[derive(Clone, Debug, From, PartialEq, Eq)]
enum JsonLexerError {
  ParseFloat(Spanned<ParseFloatError>),
  Other(&'static str),
}

impl Default for JsonLexerError {
  fn default() -> Self {
    JsonLexerError::Other("unknown lexer error")
  }
}

impl From<JsonLexerError> for JsonError<'_> {
  fn from(err: JsonLexerError) -> Self {
    match err {
      JsonLexerError::ParseFloat(e) => JsonError::Parse(e),
      JsonLexerError::Other(msg) => JsonError::Other(msg),
    }
  }
}

impl From<()> for JsonLexerError {
  fn from(_: ()) -> Self {
    JsonLexerError::Other("unknown lexer error")
  }
}

#[derive(Clone, From, Unwrap)]
enum JsonError<'a> {
  Parse(Spanned<ParseFloatError>),
  // The separator problems are no `Clone`, so what the example shows of them is kept.
  #[from(skip)]
  MissingSeparator(usize),
  MissingElement(MissingSyntax<usize>),
  #[from(skip)]
  LeadingSeparator(SimpleSpan),
  #[from(skip)]
  TrailingSeparator(SimpleSpan),
  UnexpectedToken(UnexpectedToken<'a, Token<'a>, TokenKind, SimpleSpan>),
  // Typed arms keep the pair that the parser raised: arrays and objects are told apart by type.
  #[from(skip)]
  UnclosedBracket(Unclosed<Bracket>),
  #[from(skip)]
  UnclosedBrace(Unclosed<Brace>),
  Eot(UnexpectedEot),
  Other(&'a str),
}

impl<'a> From<MissingSeparator<'a, TokenKind>> for JsonError<'_> {
  fn from(err: MissingSeparator<'a, TokenKind>) -> Self {
    JsonError::MissingSeparator(*err.offset())
  }
}

impl<'a> From<UnexpectedSeparator<'a, Token<'a>, TokenKind, SimpleSpan, Leading>>
  for JsonError<'_>
{
  fn from(err: UnexpectedSeparator<'a, Token<'a>, TokenKind, SimpleSpan, Leading>) -> Self {
    JsonError::LeadingSeparator(err.token().span())
  }
}

impl<'a> From<UnexpectedSeparator<'a, Token<'a>, TokenKind, SimpleSpan, Trailing>>
  for JsonError<'_>
{
  fn from(err: UnexpectedSeparator<'a, Token<'a>, TokenKind, SimpleSpan, Trailing>) -> Self {
    JsonError::TrailingSeparator(err.token().span())
  }
}

impl Default for JsonError<'_> {
  fn default() -> Self {
    JsonError::Other("unknown error")
  }
}

impl From<Option<Spanned<ParseFloatError>>> for JsonError<'_> {
  fn from(opt: Option<Spanned<ParseFloatError>>) -> Self {
    match opt {
      Some(err) => JsonError::Parse(err),
      None => JsonError::Other("unknown parse float error"),
    }
  }
}

impl From<()> for JsonError<'_> {
  fn from(_: ()) -> Self {
    JsonError::Other("unknown error")
  }
}

// One conversion covers every delimiter pair. It is generic over the pair's type, so the arm is
// chosen by the `DelimiterKind` that the `Unclosed` carries: a machine identity, not the display
// name. The catch-all is mandatory, since `DelimiterKind` is `#[non_exhaustive]`.
impl<D> From<Unclosed<D, SimpleSpan>> for JsonError<'_> {
  fn from(err: Unclosed<D, SimpleSpan>) -> Self {
    let kind = err.kind();
    let (span, name) = err.into_components();
    match kind {
      DelimiterKind::Bracket { .. } => JsonError::UnclosedBracket(Unclosed::of(span, kind, name)),
      DelimiterKind::Brace { .. } => JsonError::UnclosedBrace(Unclosed::of(span, kind, name)),
      _ => JsonError::Other("unclosed delimiter"),
    }
  }
}

// The committed dispatch drivers raise the same end-of-input carrying their `TokenKind`
// classification table. `JsonError::Eot` holds the default expected-set spelling — a
// `Set`-generic impl would overlap the derived `From<UnexpectedEot>` above — so this arm
// re-spells the diagnostic at the default set. The position survives the crossing because
// `offset`/`name`/`hint` are readable at every `Set`; only the table is dropped.
impl From<UnexpectedEot<usize, (), TokenKind>> for JsonError<'_> {
  fn from(err: UnexpectedEot<usize, (), TokenKind>) -> Self {
    JsonError::Eot(UnexpectedEot::eot(err.offset()))
  }
}

impl core::fmt::Debug for JsonError<'_> {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    match self {
      Self::Parse(err) => write!(f, "{err:?}"),
      Self::UnexpectedToken(err) => err.debug_fmt(f),
      Self::Eot(err) => write!(f, "{err:?}"),
      Self::LeadingSeparator(span) => write!(f, "leading separator at {span}"),
      Self::TrailingSeparator(span) => write!(f, "trailing separator at {span}"),
      Self::MissingSeparator(at) => write!(f, "missing separator at {at}"),
      Self::MissingElement(err) => write!(f, "{err:?}"),
      Self::UnclosedBracket(err) => write!(f, "{err:?}"),
      Self::UnclosedBrace(err) => write!(f, "{err:?}"),
      Self::Other(msg) => write!(f, "{}", msg),
    }
  }
}

impl core::fmt::Display for JsonError<'_> {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    match self {
      Self::Parse(err) => write!(f, "parse float error: {}", err),
      Self::UnexpectedToken(err) => err.display_fmt(f),
      Self::Eot(err) => write!(f, "{}", err),
      Self::LeadingSeparator(span) => write!(f, "leading separator at {span}"),
      Self::TrailingSeparator(span) => write!(f, "trailing separator at {span}"),
      Self::MissingSeparator(at) => write!(f, "missing separator at {at}"),
      Self::MissingElement(err) => write!(f, "{err}"),
      // Both typed variants are formatted from their carried delimiter name.
      Self::UnclosedBracket(err) => write!(f, "unclosed delimiter {}", err.name_ref()),
      Self::UnclosedBrace(err) => write!(f, "unclosed delimiter {}", err.name_ref()),
      Self::Other(msg) => write!(f, "{}", msg),
    }
  }
}

impl core::error::Error for JsonError<'_> {}

#[derive(Debug, Logos, Clone, Unwrap)]
#[logos(
  crate = logos,
  skip r"[ \t\r\n\f]+", error = JsonLexerError
)]
enum Token<'a> {
  #[token("false", |_| false)]
  #[token("true", |_| true)]
  Bool(bool),

  #[token("{")]
  BraceOpen,

  #[token("}")]
  BraceClose,

  #[token("[")]
  BracketOpen,

  #[token("]")]
  BracketClose,

  #[token(":")]
  Colon,

  #[token(",")]
  Comma,

  #[token("null")]
  Null,

  #[regex(r"-?(?:0|[1-9]\d*)(?:\.\d+)?(?:[eE][+-]?\d+)?", |lex| lex.slice().parse::<f64>().map_err(|e| JsonLexerError::ParseFloat(Spanned::new(lex.span().into(), e))))]
  Number(f64),

  // ── Strings, with surrogate pairing folded into the DFA ─────────────────────────────────
  //
  // RFC 8259 §7 admits a `\uXXXX` escape only when `XXXX` is *not* a surrogate, or when a high
  // surrogate (`D800`–`DBFF`) is immediately followed by a `\u` low surrogate (`DC00`–`DFFF`).
  // `u[a-fA-F0-9]{4}` admits every code unit including the halves, so it accepts `"\uD800"`,
  // `"\uDC00"` and `"\uD800A"` — none of which are JSON.
  //
  // Validating the escape in a callback is the obvious repair and the wrong one: it re-reads
  // the slice the DFA has already walked. Spelling the pairing rule as a regex costs nothing at
  // run time, because the automaton is deciding those bytes anyway.
  //
  //   char = [^"\\\x00-\x1F]
  //   esc  = \\ ( ["\\bnfrt/] | u nonsurrogate | u high \\ u low )
  //     nonsurrogate = a first nibble that is not D, or D followed by 0–7
  //     high         = D followed by 8–B          low = D followed by C–F
  //
  // TWO RULES, ONE KIND. `String` is `" char* "` and `EscapedString` is
  // `" char* esc (char|esc)* "`: disjoint by construction (one forbids a backslash, the other
  // requires one), so the DFA needs no priority tie-break and the split is free. What it buys is
  // the fact a consumer actually wants — whether the slice needs unescaping before use, which is
  // the difference between borrowing from the source and allocating. Both report
  // `TokenKind::String`, so the grammar below and every diagnostic it raises are unchanged.
  #[regex(r#""[^"\\\x00-\x1F]*""#, |lex| lex.slice())]
  String(&'a str),

  #[regex(
    r#""[^"\\\x00-\x1F]*\\(?:["\\bnfrt/]|u(?:[0-9a-cA-Ce-fE-F][0-9a-fA-F]{3}|[Dd][0-7][0-9a-fA-F]{2}|[Dd][89abAB][0-9a-fA-F]{2}\\u[Dd][c-fC-F][0-9a-fA-F]{2}))(?:[^"\\\x00-\x1F]|\\(?:["\\bnfrt/]|u(?:[0-9a-cA-Ce-fE-F][0-9a-fA-F]{3}|[Dd][0-7][0-9a-fA-F]{2}|[Dd][89abAB][0-9a-fA-F]{2}\\u[Dd][c-fC-F][0-9a-fA-F]{2})))*""#,
    |lex| lex.slice()
  )]
  EscapedString(&'a str),
}

impl core::fmt::Display for Token<'_> {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    match self {
      Token::Bool(b) => write!(f, "{}", b),
      Token::BraceOpen => write!(f, "{{"),
      Token::BraceClose => write!(f, "}}"),
      Token::BracketOpen => write!(f, "["),
      Token::BracketClose => write!(f, "]"),
      Token::Colon => write!(f, ":"),
      Token::Comma => write!(f, ","),
      Token::Null => write!(f, "null"),
      Token::Number(n) => write!(f, "{}", n),
      Token::String(s) | Token::EscapedString(s) => write!(f, "\"{}\"", s),
    }
  }
}

impl<'a> Token<'a> {
  /// The raw source slice of either string variant, quotes included.
  ///
  /// A consumer that needs the *decoded* value branches on the variant instead: `String` can be
  /// used as it stands, and only `EscapedString` has to allocate. That is the whole payoff of
  /// splitting the rule, and it is why this accessor is the only place the split is flattened.
  #[inline]
  fn as_json_string(&self) -> Option<&'a str> {
    match self {
      Token::String(s) | Token::EscapedString(s) => Some(s),
      _ => None,
    }
  }
}

impl<'inp> PunctuatorToken<'inp> for Token<'inp> {
  #[inline]
  fn comma() -> Option<Self::Kind> {
    Some(TokenKind::Comma)
  }

  #[inline]
  fn colon() -> Option<Self::Kind> {
    Some(TokenKind::Colon)
  }

  #[inline]
  fn open_brace() -> Option<Self::Kind> {
    Some(TokenKind::BraceOpen)
  }

  #[inline]
  fn close_brace() -> Option<Self::Kind> {
    Some(TokenKind::BraceClose)
  }

  #[inline]
  fn open_bracket() -> Option<Self::Kind> {
    Some(TokenKind::BracketOpen)
  }

  #[inline]
  fn close_bracket() -> Option<Self::Kind> {
    Some(TokenKind::BracketClose)
  }
}

#[derive(Debug, Display, PartialEq, Eq, Clone, Copy, Hash)]
enum TokenKind {
  #[display("bool")]
  Bool,

  #[display("{{")]
  BraceOpen,
  #[display("}}")]
  BraceClose,
  #[display("[")]
  BracketOpen,
  #[display("]")]
  BracketClose,
  #[display(":")]
  Colon,
  #[display(",")]
  Comma,
  #[display("null")]
  Null,
  #[display("number")]
  Number,
  #[display("string")]
  String,
}

impl From<&Token<'_>> for TokenKind {
  fn from(token: &Token<'_>) -> Self {
    match token {
      Token::Bool(_) => TokenKind::Bool,
      Token::BraceOpen => TokenKind::BraceOpen,
      Token::BraceClose => TokenKind::BraceClose,
      Token::BracketOpen => TokenKind::BracketOpen,
      Token::BracketClose => TokenKind::BracketClose,
      Token::Colon => TokenKind::Colon,
      Token::Comma => TokenKind::Comma,
      Token::Null => TokenKind::Null,
      Token::Number(_) => TokenKind::Number,
      // Both string variants answer the same kind: the escape split is a lexer fact, and the
      // grammar's expected-sets should go on saying "string".
      Token::String(_) | Token::EscapedString(_) => TokenKind::String,
    }
  }
}

impl<'inp> TokenT<'inp> for Token<'inp> {
  type Kind = TokenKind;

  type Error = JsonLexerError;

  const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;

  #[inline]
  fn kind(&self) -> Self::Kind {
    TokenKind::from(self)
  }

  #[inline]
  fn is_trivia(&self) -> bool {
    false
  }
}

impl From<Comma> for TokenKind {
  #[inline]
  fn from(_: Comma) -> Self {
    TokenKind::Comma
  }
}

impl From<Colon> for TokenKind {
  #[inline]
  fn from(_: Colon) -> Self {
    TokenKind::Colon
  }
}

impl From<OpenBrace> for TokenKind {
  #[inline]
  fn from(_: OpenBrace) -> Self {
    TokenKind::BraceOpen
  }
}

impl From<CloseBrace> for TokenKind {
  #[inline]
  fn from(_: CloseBrace) -> Self {
    TokenKind::BraceClose
  }
}

impl From<OpenBracket> for TokenKind {
  #[inline]
  fn from(_: OpenBracket) -> Self {
    TokenKind::BracketOpen
  }
}

impl From<CloseBracket> for TokenKind {
  #[inline]
  fn from(_: CloseBracket) -> Self {
    TokenKind::BracketClose
  }
}

type JsonLexer<'a> = LogosLexer<'a, Token<'a>>;

/// What the productions ask of their context: its lexer, its error, and that lists lie on the heap.
trait JsonCx<'inp>:
  Context<'inp, Lexer = JsonLexer<'inp>, Error = JsonError<'inp>, Lang = (), Alloc = DefaultAlloc>
{
}
impl<'inp, C> JsonCx<'inp> for C where
  C: Context<'inp, Lexer = JsonLexer<'inp>, Error = JsonError<'inp>, Lang = (), Alloc = DefaultAlloc>
{
}

type Cx<'inp> = FatalContext<'inp, JsonLexer<'inp>, JsonError<'inp>>;

// Example of using map combinator to extract token values
#[derive(Debug, Clone)]
pub enum JsonValue<'a> {
  Null,
  Bool(bool),
  Number(f64),
  String(&'a str),
  List(Vec<JsonValue<'a>>),
  Object(Vec<(&'a str, JsonValue<'a>)>),
}

impl<'inp> JsonValue<'inp> {
  /// Is there another field? As long as the next token begins a value.
  fn decide<Ctx: JsonCx<'inp>>(ahead: &mut Ahead<'_, 'inp, Ctx>) -> PResult<'inp, Action, Ctx> {
    Ok(match ahead.next()? {
      Some(
        TokenKind::Bool
        | TokenKind::Null
        | TokenKind::Number
        | TokenKind::String
        | TokenKind::BracketOpen
        | TokenKind::BraceOpen,
      ) => Action::Continue,
      _ => Action::Stop,
    })
  }
}

fn boolean<'inp, Ctx: JsonCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, bool, Ctx> {
  expect(|t: &Token<'inp>| {
    if matches!(t, Token::Bool(_)) {
      Ok(())
    } else {
      Err(Expected::one(TokenKind::Bool))
    }
  })
  .map(Token::unwrap_bool)
  .parse_input(inp)
}

fn null<'inp, Ctx: JsonCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, (), Ctx> {
  expect(|t: &Token<'inp>| {
    if matches!(t, Token::Null) {
      Ok(())
    } else {
      Err(Expected::one(TokenKind::Null))
    }
  })
  .ignored()
  .parse_input(inp)
}

fn number<'inp, Ctx: JsonCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, f64, Ctx> {
  expect(|t: &Token<'inp>| {
    if matches!(t, Token::Number(_)) {
      Ok(())
    } else {
      Err(Expected::one(TokenKind::Number))
    }
  })
  .map(Token::unwrap_number)
  .parse_input(inp)
}

fn string<'inp, Ctx: JsonCx<'inp>>(inp: &mut Input<'inp, Ctx>) -> PResult<'inp, &'inp str, Ctx> {
  expect(|t: &Token<'inp>| {
    if matches!(t, Token::String(_) | Token::EscapedString(_)) {
      Ok(())
    } else {
      Err(Expected::one(TokenKind::String))
    }
  })
  .map(|t: Token<'inp>| {
    t.as_json_string()
      .expect("`expect` accepted only a string token")
  })
  .parse_input(inp)
}

fn list<'inp, Ctx: JsonCx<'inp>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<JsonValue<'inp>>, Ctx> {
  // A value may be a list again, and so on: the level is counted.
  inp.descend(|inp| {
    try_json_value
      .separated_by_comma()
      .delimited::<Bracket>()
      .collect()
      .parse_input(inp)
  })
}

fn field<'inp, Ctx: JsonCx<'inp>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, (&'inp str, JsonValue<'inp>), Ctx> {
  string
    .then_ignore(punct::<Colon, _>())
    .then(json_value::<Ctx>)
    .parse_input(inp)
}

fn object<'inp, Ctx: JsonCx<'inp>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, Vec<(&'inp str, JsonValue<'inp>)>, Ctx> {
  inp.descend(|inp| {
    field
      .separated_by_comma_while(JsonValue::decide::<Ctx>)
      .delimited::<Brace>()
      .collect()
      .parse_input(inp)
  })
}

fn try_json_value<'inp, Ctx: JsonCx<'inp>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, ParseAttempt<JsonValue<'inp>>, Ctx> {
  let ahead_end = inp.source().len();
  (
    boolean.map(JsonValue::Bool),
    null.map(|_| JsonValue::Null),
    number.map(JsonValue::Number),
    string.map(JsonValue::String),
    list.map(JsonValue::List),
    object.map(JsonValue::Object),
  )
    // `peek_then_try_choice`: a token that begins no value is an answer, `None`.
    .peek_then_try_choice(|ahead: &mut Ahead<'_, 'inp, Ctx>| {
      Ok(match ahead.next()? {
        None => return Err(JsonError::Eot(UnexpectedEot::eot(ahead_end)).into()),
        Some(TokenKind::Bool) => Some(Branch::B0),
        Some(TokenKind::Null) => Some(Branch::B1),
        Some(TokenKind::Number) => Some(Branch::B2),
        Some(TokenKind::String) => Some(Branch::B3),
        Some(TokenKind::BracketOpen) => Some(Branch::B4),
        Some(TokenKind::BraceOpen) => Some(Branch::B5),
        Some(_) => None,
      })
    })
    .try_parse_input(inp)
}

fn json_value<'inp, Ctx: JsonCx<'inp>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, JsonValue<'inp>, Ctx> {
  /// The first token of each branch, in the order of the branches.
  static STARTS: [TokenKind; 6] = [
    TokenKind::Bool,
    TokenKind::Null,
    TokenKind::Number,
    TokenKind::String,
    TokenKind::BracketOpen,
    TokenKind::BraceOpen,
  ];
  (
    boolean.map(JsonValue::Bool),
    null.map(|_| JsonValue::Null),
    number.map(JsonValue::Number),
    string.map(JsonValue::String),
    list.map(JsonValue::List),
    object.map(JsonValue::Object),
  )
    // `dispatch_on_kind`: any other token is an error that names the six.
    .dispatch_on_kind(&STARTS)
    .parse_input(inp)
}

const SRC: &str = include_str!("sample.json");

fn main() {
  let output = parse::<Cx<'_>, _>(json_value, SRC).unwrap();
  println!("{:#?}", output);
}

#[cfg(test)]
mod tests {
  use super::{JsonError, Token, TokenKind};
  use tokora::error::UnexpectedEot;

  #[test]
  fn test_example() {
    super::main();
  }

  /// The one token `src` is, or `None` if `src` is not exactly one token.
  ///
  /// This is the question RFC 8259 asks of the grammar and the one the parser cannot ask on its
  /// own behalf: a source the string rule rejects still *parses* — as a lexer error the emitter
  /// may recover from — so "the parse failed" is a weaker claim than "the text is not a string".
  fn sole_token(src: &str) -> Option<Token<'_>> {
    use tokora::logos::Logos;

    let mut lexer = Token::lexer(src);
    let first = lexer.next()?.ok()?;
    if lexer.span() != (0..src.len()) || lexer.next().is_some() {
      return None;
    }
    Some(first)
  }

  // A lone surrogate is not JSON (RFC 8259 §7): a surrogate code unit is admissible only as the
  // matching half of a `\uD800`–`\uDBFF` / `\uDC00`–`\uDFFF` pair. The three the issue named are
  // the first three here; the rest are the mismatches that a rule checking only the *high* half
  // would still let through.
  #[test]
  fn lone_surrogate_escapes_are_rejected() {
    for src in [
      r#""\uD800""#,       // a lone high surrogate
      r#""\uDC00""#,       // a lone low surrogate
      r#""\uD800A""#,      // a high surrogate followed by something that is not a low one
      r#""\uD800\u0041""#, // ... including a perfectly valid escape that is not a low one
      r#""\uDBFF\uDBFF""#, // two highs
      r#""\uDC00\uDFFF""#, // a low leading the pair
      r#""\uD800\\""#,     // a high followed by an escape that is not a `\u` at all
    ] {
      assert!(
        sole_token(src).is_none(),
        "{src} is not JSON, but the lexer accepted it"
      );
    }
  }

  // The other side, which is what makes the rejection above a repair rather than a blanket ban:
  // every well-formed escape still lexes, and the pair range is closed at both ends.
  #[test]
  fn paired_surrogates_and_ordinary_escapes_are_accepted() {
    for src in [
      r#""\uD83D\uDE00""#, // a paired surrogate: one astral code point
      r#""\uD800\uDC00""#, // the lowest pair
      r#""\uDBFF\uDFFF""#, // the highest pair
      r#""\uD7FF""#,       // the code unit just below the surrogate range
      r#""\uE000""#,       // and the one just above it
      r#""\u0041""#,       // a plain BMP escape
      r#""a\tb\u00e9""#,   // a mix of escapes among ordinary characters
      r#""\\""#,           // a lone escaped backslash
    ] {
      assert!(
        matches!(sole_token(src), Some(Token::EscapedString(_))),
        "{src} is JSON, and it carries an escape"
      );
    }
  }

  // The split is disjoint, and it is what recovers `escaped` for free: the rule that matched says
  // whether the slice needs decoding before use.
  #[test]
  fn the_two_string_rules_partition_by_whether_an_escape_is_present() {
    assert!(matches!(sole_token(r#""abc""#), Some(Token::String(_))));
    assert!(matches!(sole_token(r#""""#), Some(Token::String(_))));
    assert!(matches!(
      sole_token(r#""ab\ncd""#),
      Some(Token::EscapedString(_))
    ));
  }

  // The `Kind`-table spelling of end-of-input reaches `JsonError` with its position intact.
  // Run with `cargo test --example json`: a bare `cargo test` builds examples but does not
  // select their unit tests.
  #[test]
  fn kind_table_end_of_input_keeps_its_offset() {
    let raised: UnexpectedEot<usize, (), TokenKind> =
      UnexpectedEot::eot_expected_one_of(42, &[TokenKind::Bool, TokenKind::Null]);
    match JsonError::from(raised) {
      JsonError::Eot(eot) => assert_eq!(eot.offset(), 42),
      other => panic!("expected the end-of-input arm, got {other:?}"),
    }
  }
}
