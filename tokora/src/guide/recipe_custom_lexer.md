# Recipe: writing a custom lexer

Every parser in this guide runs over a **token stream**, and that stream comes from a
[`Lexer`](crate::next::Lexer). [Chapter 1](super::ch01_tokens) took Calc's lexer as given; this recipe
turns the seam around and builds one from scratch for a small language — a mini **config** dialect
of `key = value` entries with `#` comments:

```text
# ports
http  = 8080
debug = true
```

By the end you will have: a token vocabulary, a working lexer over it, a parser driven by that
lexer, the token *capabilities* that unlock the vocabulary layer, and a clear rule for the one
lexer decision that a lossless CST depends on. The primary path is **logos-backed** — the
[`LogosLexer`](crate::next::lexer::logos::LogosLexer) adapter turns a `#[derive(Logos)]` enum into
a lexer, so you write scanning *rules*, not a scanner. A brief detour covers writing the
[`Lexer`](crate::next::Lexer) trait by hand, for the cases logos cannot express.

We build it in two passes. Steps 1–4 grow a **syntactic** lexer that *skips* trivia — the right
choice for an AST or evaluator — starting with whitespace. Step 5 then makes it **lossless** by
surfacing whitespace *and* comments as tokens, which is the shape a lossless CST needs.

## Step 1 — the token vocabulary

A tokora token is two types linked by the [`Token`](crate::Token) trait (the split is
[chapter 1](super::ch01_tokens)'s subject): the **token** carries payloads (`Int(i64)` holds its
value), and its [`Kind`](crate::Token::Kind) is a payload-free `Copy` discriminant that dispatch
tables and "expected one of …" diagnostics name. With logos, the token enum *is* the lexer: each
`#[token]`/`#[regex]` is a scanning rule, and a top-level `skip` drops trivia at the lexer level —
here, whitespace (Step 5 adds comments).

```rust
use tokora::{
  Token,
  lexer::Lexed,
  logos::{self, Logos},
  next::{Tokens, lexer::logos::LogosLexer},
};

// The lexer-level error: what lexing yields for bytes that are no token at all.
#[derive(Clone, Debug, Default, PartialEq)]
struct LexError;

impl From<()> for LexError {
  fn from(_: ()) -> Self {
    LexError
  }
}

// The raw scanner. Each attribute is a rule; `skip` discards whitespace *at the lexer level*,
// so it never reaches the parser (Step 5 revisits that decision).
#[derive(Debug, Clone, PartialEq, Logos)]
#[logos(crate = logos, skip r"[ \t\r\n]+", error = LexError)]
enum Tok {
  #[regex(r"[0-9]+", |lex| lex.slice().parse::<i64>().map_err(|_| LexError))]
  Int(i64),
  // Two spellings, one variant: logos gives explicit tokens priority over the identifier
  // regex, so `true`/`false` win the overlap.
  #[token("true", |_| true)]
  #[token("false", |_| false)]
  Bool(bool),
  #[regex(r"[A-Za-z_][A-Za-z0-9_]*")]
  Ident,
  #[token("=")]
  Eq,
}

// The payload-free discriminant. Its `Display` is what diagnostics print.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum TokKind {
  Int,
  Bool,
  Ident,
  Eq,
}

impl core::fmt::Display for TokKind {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    f.write_str(match self {
      Self::Int => "integer",
      Self::Bool => "boolean",
      Self::Ident => "identifier",
      Self::Eq => "`=`",
    })
  }
}

// The bridge. `Token` names the kind and the lexer error, and classifies trivia.
impl Token<'_> for Tok {
  type Kind = TokKind;
  type Error = LexError;
  const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;

  // This lexer *skips* whitespace and comments, so no surviving token is ever trivia and
  // `SURFACES_TRIVIA` keeps its default `false`. Step 5 covers when to flip both.
  fn kind(&self) -> TokKind {
    match self {
      Tok::Int(_) => TokKind::Int,
      Tok::Bool(_) => TokKind::Bool,
      Tok::Ident => TokKind::Ident,
      Tok::Eq => TokKind::Eq,
    }
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

// The whole lexer: one type alias over the logos adapter.
type ConfigLexer<'a> = LogosLexer<'a, Tok>;

// Drive it once by hand. A token's text is borrowed from the source — no copy — and skipped
// whitespace never appears.
let source = "http = 8080\n";
let mut items = Vec::new();
for item in Tokens::<ConfigLexer<'_>>::new(source) {
  let Lexed::Token(tok) = item.data else {
    panic!("every byte that is no trivia belongs to a token");
  };
  items.push((tok.kind(), &source[item.span.start()..item.span.end()]));
}
assert_eq!(
  items,
  [
    (TokKind::Ident, "http"),
    (TokKind::Eq, "="),
    (TokKind::Int, "8080"),
  ],
);
```

That is the whole lexer. [`Tokens`](crate::next::Tokens) is the iterator for code that only lexes:
each item has its span, and is a token or the lexer's error.

## Step 2 — drive a parse

A tokora parser is a plain function over an [`Input`](crate::next::Input): it takes tokens with
[`next`](crate::next::Input::next) and looks-or-takes with
[`try_expect`](crate::next::Input::try_expect), as [chapter 2](super::ch02_parsers) shows. It is
generic over its context `C` (lexer, error, emitter and the rest — see
[chapter 2](super::ch02_parsers) and the
[errors & context reference](super::ref_errors_emitters_context)), asking only for the lexer and
the error. [`parse`](crate::next::parse::parse) runs it over a source.

[`parse`](crate::next::parse::parse) does **not** ask for the end of the source, so a parser of a
whole document loops until the tokens run out itself:

```rust
# use tokora::{Token, logos::{self, Logos}};
#
# // The lexer-level error: what lexing yields for bytes that are no token at all.
# #[derive(Clone, Debug, Default, PartialEq)]
# struct LexError;
#
# impl From<()> for LexError {
#   fn from(_: ()) -> Self {
#     LexError
#   }
# }
#
# // The raw scanner. Each attribute is a rule; `skip` discards whitespace *at the lexer level*,
# // so it never reaches the parser (Step 5 revisits that decision).
# #[derive(Debug, Clone, PartialEq, Logos)]
# #[logos(crate = logos, skip r"[ \t\r\n]+", error = LexError)]
# enum Tok {
#   #[regex(r"[0-9]+", |lex| lex.slice().parse::<i64>().map_err(|_| LexError))]
#   Int(i64),
#   // Two spellings, one variant: logos gives explicit tokens priority over the identifier
#   // regex, so `true`/`false` win the overlap.
#   #[token("true", |_| true)]
#   #[token("false", |_| false)]
#   Bool(bool),
#   #[regex(r"[A-Za-z_][A-Za-z0-9_]*")]
#   Ident,
#   #[token("=")]
#   Eq,
# }
#
# // The payload-free discriminant. Its `Display` is what diagnostics print.
# #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
# enum TokKind {
#   Int,
#   Bool,
#   Ident,
#   Eq,
# }
#
# impl core::fmt::Display for TokKind {
#   fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
#     f.write_str(match self {
#       Self::Int => "integer",
#       Self::Bool => "boolean",
#       Self::Ident => "identifier",
#       Self::Eq => "`=`",
#     })
#   }
# }
#
# // The bridge. `Token` names the kind and the lexer error, and classifies trivia.
# impl Token<'_> for Tok {
#   type Kind = TokKind;
#   type Error = LexError;
#   const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;
#
#   // This lexer *skips* whitespace and comments, so no surviving token is ever trivia and
#   // `SURFACES_TRIVIA` keeps its default `false`. Step 5 covers when to flip both.
#   fn kind(&self) -> TokKind {
#     match self {
#       Tok::Int(_) => TokKind::Int,
#       Tok::Bool(_) => TokKind::Bool,
#       Tok::Ident => TokKind::Ident,
#       Tok::Eq => TokKind::Eq,
#     }
#   }
#
#   fn is_trivia(&self) -> bool {
#     false
#   }
# }
#
# // The whole lexer: one type alias over the logos adapter.
# type ConfigLexer<'a> = tokora::next::lexer::logos::LogosLexer<'a, Tok>;
use tokora::{
  error::{UnexpectedEot, UnexpectedToken},
  next::{Context, Failure, FatalContext, Input, PResult, parse::parse},
};

// A parsed value, and the parser's error. The `From` impls are what let tokora's own errors
// become it.
#[derive(Debug, PartialEq)]
enum Value {
  Int(i64),
  Bool(bool),
}

#[derive(Debug, Clone, PartialEq)]
enum ConfigError {
  Lex,           // bytes that are no token at all
  Unexpected,    // a wrong token in a right place
  UnexpectedEnd, // input ended mid-entry
}

impl From<LexError> for ConfigError {
  fn from(_: LexError) -> Self {
    ConfigError::Lex
  }
}
impl<'a, T, K: Clone, S, G: ?Sized> From<UnexpectedToken<'a, T, K, S, G>> for ConfigError {
  fn from(_: UnexpectedToken<'a, T, K, S, G>) -> Self {
    ConfigError::Unexpected
  }
}
impl<O, G: ?Sized, K: Clone + 'static> From<UnexpectedEot<O, G, K>> for ConfigError {
  fn from(_: UnexpectedEot<O, G, K>) -> Self {
    ConfigError::UnexpectedEnd
  }
}

/// What every production of the config language asks of its context.
trait Config<'inp>: Context<'inp, Lexer = ConfigLexer<'inp>, Error = ConfigError> {}
impl<'inp, C> Config<'inp> for C where
  C: Context<'inp, Lexer = ConfigLexer<'inp>, Error = ConfigError>
{
}

type Cx<'inp> = FatalContext<'inp, ConfigLexer<'inp>, ConfigError>;

/// Parses a run of `<ident> = <int|bool>` entries to the end of the source.
fn config<'inp, C: Config<'inp>>(
  inp: &mut Input<'inp, C>,
) -> PResult<'inp, Vec<(&'inp str, Value)>, C> {
  let mut entries = Vec::new();
  // Look for a key; the end of the source (or anything that is no name) ends the loop.
  while let Some(key) = inp.try_expect(|t| matches!(t.data, Tok::Ident))? {
    let key = inp.text(&key.span); // no copy: the text of the name in the source
    if inp.try_expect(|t| matches!(t.data, Tok::Eq))?.is_none() {
      return Err(ConfigError::Unexpected.into());
    }
    let value = match inp.next()? {
      Some(tok) => match tok.data {
        Tok::Int(n) => Value::Int(n),
        Tok::Bool(b) => Value::Bool(b),
        _ => return Err(ConfigError::Unexpected.into()),
      },
      None => return Err(ConfigError::UnexpectedEnd.into()),
    };
    entries.push((key, value));
  }
  Ok(entries)
}

let parsed = parse::<Cx<'_>, _>(config, "http = 8080\ndebug = true\n");
assert_eq!(
  parsed,
  Ok(vec![("http", Value::Int(8080)), ("debug", Value::Bool(true))]),
);

// A wrong token comes back as the grammar's error.
let bad = parse::<Cx<'_>, _>(config, "http 8080");
assert_eq!(bad, Err(Failure::Error(ConfigError::Unexpected)));
```

## Step 3 — token capabilities

The hand-written `matches!` and `try_expect` above work, but tokora ships a **vocabulary layer** —
ready-made punctuators, keyword parsers, delimiters — that parses against your token *if*
the token opts into the matching capability trait. Each capability is a subtrait of
[`Token`](crate::Token) you implement by pointing a few methods at your `Kind`s:

- [`PunctuatorToken`](crate::token::PunctuatorToken) — map ASCII punctuation to kinds
  (`equal() -> Some(TokKind::Eq)`); gives the token-level predicates like `is_equal()`. The ~80
  marks of [`punct`](crate::punct) are parsers, [`punct::<Comma, _>()`](crate::next::combinator::punct),
  for a kind type that can be made of them (`From<Comma> for Kind`).
- [`KeywordToken`](crate::token::KeywordToken) — report a token's canonical spelling; unlocks
  [`keyword()`](crate::next::combinator::keyword) and
  [`keyword_exact(word)`](crate::next::combinator::keyword_exact).
- [`IdentifierToken`](crate::token::IdentifierToken) — flag identifier tokens.
- [`LitToken`](crate::token::LitToken) and [`PrattToken`](crate::token::PrattToken) round out the
  set for literals and Pratt expressions.

You implement only what your language uses; every method defaults to "not me". The
[vocabulary reference](super::ref_vocabulary_macros_features) is the full catalog — here is the
opt-in and one parse of each kind:

```rust
# use tokora::{Token, logos::{self, Logos}};
#
# // The lexer-level error: what lexing yields for bytes that are no token at all.
# #[derive(Clone, Debug, Default, PartialEq)]
# struct LexError;
#
# impl From<()> for LexError {
#   fn from(_: ()) -> Self {
#     LexError
#   }
# }
#
# // The raw scanner. Each attribute is a rule; `skip` discards whitespace *at the lexer level*,
# // so it never reaches the parser (Step 5 revisits that decision).
# #[derive(Debug, Clone, PartialEq, Logos)]
# #[logos(crate = logos, skip r"[ \t\r\n]+", error = LexError)]
# enum Tok {
#   #[regex(r"[0-9]+", |lex| lex.slice().parse::<i64>().map_err(|_| LexError))]
#   Int(i64),
#   // Two spellings, one variant: logos gives explicit tokens priority over the identifier
#   // regex, so `true`/`false` win the overlap.
#   #[token("true", |_| true)]
#   #[token("false", |_| false)]
#   Bool(bool),
#   #[regex(r"[A-Za-z_][A-Za-z0-9_]*")]
#   Ident,
#   #[token("=")]
#   Eq,
# }
#
# // The payload-free discriminant. Its `Display` is what diagnostics print.
# #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
# enum TokKind {
#   Int,
#   Bool,
#   Ident,
#   Eq,
# }
#
# impl core::fmt::Display for TokKind {
#   fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
#     f.write_str(match self {
#       Self::Int => "integer",
#       Self::Bool => "boolean",
#       Self::Ident => "identifier",
#       Self::Eq => "`=`",
#     })
#   }
# }
#
# // The bridge. `Token` names the kind and the lexer error, and classifies trivia.
# impl Token<'_> for Tok {
#   type Kind = TokKind;
#   type Error = LexError;
#   const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;
#
#   // This lexer *skips* whitespace and comments, so no surviving token is ever trivia and
#   // `SURFACES_TRIVIA` keeps its default `false`. Step 5 covers when to flip both.
#   fn kind(&self) -> TokKind {
#     match self {
#       Tok::Int(_) => TokKind::Int,
#       Tok::Bool(_) => TokKind::Bool,
#       Tok::Ident => TokKind::Ident,
#       Tok::Eq => TokKind::Eq,
#     }
#   }
#
#   fn is_trivia(&self) -> bool {
#     false
#   }
# }
#
# // The whole lexer: one type alias over the logos adapter.
# type ConfigLexer<'a> = tokora::next::lexer::logos::LogosLexer<'a, Tok>;
# use tokora::{
#   error::{UnexpectedEot, UnexpectedToken},
#   next::{Context, Failure, FatalContext, Input, PResult, parse::parse},
# };
# #[derive(Debug)]
# enum ConfigError {
#   Lex,           // bytes that are no token at all
#   Unexpected,    // a wrong token in a right place
#   UnexpectedEnd, // input ended mid-entry
# }
#
# impl From<LexError> for ConfigError {
#   fn from(_: LexError) -> Self {
#     ConfigError::Lex
#   }
# }
# impl<'a, T, K: Clone, S, G: ?Sized> From<UnexpectedToken<'a, T, K, S, G>> for ConfigError {
#   fn from(_: UnexpectedToken<'a, T, K, S, G>) -> Self {
#     ConfigError::Unexpected
#   }
# }
# impl<O, G: ?Sized, K: Clone + 'static> From<UnexpectedEot<O, G, K>> for ConfigError {
#   fn from(_: UnexpectedEot<O, G, K>) -> Self {
#     ConfigError::UnexpectedEnd
#   }
# }
#
# /// What every production of the config language asks of its context.
# trait Config<'inp>: Context<'inp, Lexer = ConfigLexer<'inp>, Error = ConfigError> {}
# impl<'inp, C> Config<'inp> for C where
#   C: Context<'inp, Lexer = ConfigLexer<'inp>, Error = ConfigError>
# {
# }
#
# type Cx<'inp> = FatalContext<'inp, ConfigLexer<'inp>, ConfigError>;
use tokora::{
  keyword,
  next::{ParseInput, combinator::{keyword_exact, punct}},
  punct::Equal,
  token::{IdentifierToken, KeywordToken, PunctuatorToken, PunctuatorTokenExt},
};

// Opt in: say which kinds are which punctuator / keyword / identifier.
impl PunctuatorToken<'_> for Tok {
  fn equal() -> Option<TokKind> {
    Some(TokKind::Eq)
  }
}
impl KeywordToken<'_> for Tok {
  fn keyword(&self) -> Option<&'static str> {
    match self {
      Tok::Bool(true) => Some("true"),
      Tok::Bool(false) => Some("false"),
      _ => None,
    }
  }
}
impl IdentifierToken<'_> for Tok {
  fn is_identifier(&self) -> bool {
    matches!(self, Tok::Ident)
  }
}
// And let the ready-made `Equal` mark name itself as a kind.
impl From<Equal<(), (), ()>> for TokKind {
  fn from(_: Equal<(), (), ()>) -> Self {
    TokKind::Eq
  }
}

// Token-level predicates read the classification without matching on `Kind`.
assert_eq!(<Tok as PunctuatorToken>::equal(), Some(TokKind::Eq));
assert!(Tok::Eq.is_equal());
assert_eq!(Tok::Bool(true).keyword(), Some("true"));
assert!(Tok::Ident.is_identifier());

// The ready-made `Equal` mark stands for the hand-written `=` check.
fn eq_sign<'inp, C: Config<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, (), C> {
  punct::<Equal, _>().parse_input(inp)?;
  Ok(())
}
// A keyword parser matches when the token's spelling agrees.
fn a_true<'inp, C: Config<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, (), C> {
  keyword_exact("true").parse_input(inp)?;
  Ok(())
}

assert!(parse::<Cx<'_>, _>(eq_sign, "=").is_ok());
assert!(parse::<Cx<'_>, _>(eq_sign, "x").is_err());
assert!(parse::<Cx<'_>, _>(a_true, "true").is_ok());
assert!(parse::<Cx<'_>, _>(a_true, "false").is_err());
```

The two parsers needed no new `From` impls beyond
[`UnexpectedToken`](crate::error::UnexpectedToken) and
[`UnexpectedEot`](crate::error::UnexpectedEot) — the same two the hand-written parser already
had. A mark of your own implements [`Punct`](crate::next::punct::Punct). See the
[vocabulary reference](super::ref_vocabulary_macros_features) for the
[`punctuator!`](crate::punctuator)/[`keyword!`](crate::keyword) macros and the delimiter types.

## Step 4 — the hand-written path

[`Lexer`](crate::next::Lexer) is a plain trait with one function to speak of. When logos does not
fit — a layout by indentation, a mode that follows the nesting, a source of your own — implement it
directly. A lexer is a type without a value: where a parse is, and in which mode, is handed to each
scan.

<!-- api-digest: Lexer @ next/lexer/mod.rs; complete -->
```text
trait Lexer<'inp> {
    type Offset: …;                               // usize for str / [u8]; Default is the beginning
    type Source: Source<Self::Offset> + ?Sized + 'inp;   // str, [u8], a list of tokens lexed before
    type Token:  Token<'inp>;
    type State:  Clone;                           // everything that decides a later answer
    type Scratch: Default;                        // what may be lost without changing an answer
    type Span:   Span<Offset = Self::Offset> + …;
    const SURFACES_TRIVIA: bool = <Self::Token>::SURFACES_TRIVIA;   // defaults to the vocabulary's

    // The next item at or behind `at`.
    fn scan(
        src: &'inp Self::Source,
        at: Self::Offset,
        state: &mut Self::State,
        out: &mut Aside<Self::Token, LexErrorOf<'inp, Self>>,
        scratch: &mut Self::Scratch,
    ) -> Scan<KindOf<'inp, Self>, Self::Offset>;
    // The token of a scan that left none aside.
    fn token(kind: KindOf<'inp, Self>, text: SliceOf<'inp, Self>) -> Self::Token;
    // The user's span.
    fn span(src: &'inp Self::Source, start: Self::Offset, end: Self::Offset) -> Self::Span { … }
}
```

A scan answers [`Scan`](crate::next::Scan): a kind and two borders, the end of the source, or what
[`Aside::error`](crate::next::Aside::error) (a text that is no token) and
[`Aside::halt`](crate::next::Aside::halt) (a limit of the lexer's own) give. A token that a kind
and a text do not make, such as a parsed number, is left with
[`Aside::token`](crate::next::Aside::token).

The [combinator reference](super::ref_combinators) carries a compiling lexer written by hand, and
[`examples/tokens_first.rs`](https://github.com/al8n/tokora/blob/main/tokora/examples/tokens_first.rs)
one over tokens that were lexed before.

What makes it *correct* is [the contract](crate::next::Lexer#contract), because the input may scan a
place again. In brief: what a scan answers follows from the source, the place and the
[`State`](crate::next::Lexer::State) alone; a scan does not go back; an item may take nothing, but
not for ever; a token is decided within its own end, or the scan says how far it looked
([`Scan::looked`](crate::next::Scan::looked), which partial input needs,
[chapter 9](super::ch09_streaming)); and a **composite token owns its contents** — a string literal
or a block comment is one token whose span holds every bracket inside it, so a `{` in a string never
disturbs balanced recovery. `LogosLexer` keeps all of it for you.

## Step 5 — trivia and losslessness

The one lexer decision with a downstream consequence: does the lexer **skip** trivia (whitespace,
comments) at the lexer level, or **surface** it as real tokens?

- **Skip it** (the config lexer above, and Calc). Trivia never reaches the parser,
  [`is_trivia`](crate::Token::is_trivia) is always `false`, and
  [`SURFACES_TRIVIA`](crate::Token::SURFACES_TRIVIA) keeps its default `false`. This is the right
  choice for a purely *syntactic* parse — an AST, an evaluator, a REPL.
- **Surface it** — drop the `skip` rules, add trivia variants whose `is_trivia` returns `true`, and
  declare [`SURFACES_TRIVIA`](crate::Token::SURFACES_TRIVIA)` = true`. That constant is a **totality
  promise**: every source byte is covered by an emitted token (trivia included) or a reported lexer
  error, none silently discarded.

A **lossless CST** (see [`crate::next::cst`] and the lossless-CST chapter) needs the surfacing lexer: its
gap-filling [`Sink`](crate::next::cst::Sink) tiles the whole source, and a skipped-trivia gap is
indistinguishable at the event level from a *dropped token*. So the lossless
(`gap_kind`) sink **refuses at compile time** to be built over a lexer
that does not declare `SURFACES_TRIVIA` — the guarantee is enforced, not hoped for. (Declaring
`true` while still skipping is a contract violation surfaced as
`cst::FinishError::UncoveredGap`, never UB.)

Here is the config vocabulary rebuilt to surface trivia — the shape a lossless parse requires:

```rust
use tokora::{
  Token,
  lexer::Lexed,
  logos::{self, Logos},
  next::{Tokens, lexer::logos::LogosLexer},
};

#[derive(Clone, Debug, Default, PartialEq)]
struct LexError;
impl From<()> for LexError {
  fn from(_: ()) -> Self {
    LexError
  }
}

// A *lossless* vocabulary: whitespace and comments are real tokens — note the absence of `skip`.
#[derive(Debug, Clone, PartialEq, Logos)]
#[logos(crate = logos, error = LexError)]
enum Lossless {
  #[regex(r"[ \t\r\n]+")]
  Whitespace,
  #[regex(r"#[^\r\n]*", allow_greedy = true)]
  Comment,
  #[regex(r"[0-9]+", |lex| lex.slice().parse::<i64>().map_err(|_| LexError))]
  Int(i64),
  #[regex(r"[A-Za-z_][A-Za-z0-9_]*")]
  Ident,
  #[token("=")]
  Eq,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum LosslessKind {
  Whitespace,
  Comment,
  Int,
  Ident,
  Eq,
}

impl core::fmt::Display for LosslessKind {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    f.write_str(match self {
      Self::Whitespace => "whitespace",
      Self::Comment => "comment",
      Self::Int => "integer",
      Self::Ident => "identifier",
      Self::Eq => "`=`",
    })
  }
}

impl Token<'_> for Lossless {
  type Kind = LosslessKind;
  type Error = LexError;
  const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;

  // The totality promise the lossless CST sink checks at compile time.
  const SURFACES_TRIVIA: bool = true;

  fn kind(&self) -> LosslessKind {
    match self {
      Lossless::Whitespace => LosslessKind::Whitespace,
      Lossless::Comment => LosslessKind::Comment,
      Lossless::Int(_) => LosslessKind::Int,
      Lossless::Ident => LosslessKind::Ident,
      Lossless::Eq => LosslessKind::Eq,
    }
  }

  // The per-token identity half: which surfaced tokens are trivia.
  fn is_trivia(&self) -> bool {
    matches!(self, Lossless::Whitespace | Lossless::Comment)
  }
}

// The `LogosLexer` adapter is one blanket impl for every token type, so a logos-backed dialect
// declares `SURFACES_TRIVIA` on its `Token` impl (above); `Lexer::SURFACES_TRIVIA` inherits it.
// A hand-written lexer whose skipping differs from its vocabulary overrides the `Lexer` const.
type LosslessLexer<'a> = LogosLexer<'a, Lossless>;

// Every byte is now a token — trivia included — so the spans tile the source with no gaps.
let mut spans = Vec::new();
for item in Tokens::<LosslessLexer<'_>>::new("x = 1 # note") {
  assert!(matches!(item.data, Lexed::Token(_)), "every byte belongs to a token");
  spans.push((item.span.start(), item.span.end()));
}
assert_eq!(spans.len(), 7); // ident, ws, `=`, ws, int, ws, comment
assert_eq!(spans.first().map(|s| s.0), Some(0)); // cover starts at the first byte …
assert_eq!(spans.last().map(|s| s.1), Some(12)); // … and reaches the last, contiguously
```

That is the entire difference between a syntactic lexer and a lossless one: no `skip`, trivia
variants that answer `is_trivia`, and the `SURFACES_TRIVIA` promise. Pick the first for an AST or
evaluator; pick the second when you need to reconstruct the source exactly — the lossless-CST
chapter builds a full typed tree on top of it.

Next: the walkthroughs ([calculator](super::ch12_calculator_example),
[JSON](super::ch14_json_example)) each define a lexer with these steps, then build a real grammar
over it.
