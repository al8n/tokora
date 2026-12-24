# 1. Tokens and the lexer

Calc's source text becomes a stream of **tokens** before any parsing happens. This chapter
defines that token type, wires it to a lexer, and states the contract the rest of the guide
(and the crate) relies on.

## The token type — data and kind

A tokora token is two types working together, connected by the [`Token`](crate::Token) trait:

- the **token** itself (`Tok` below) carries payloads — `Int(i64)` holds its value;
- its [`Kind`](crate::Token::Kind) (`TokKind` below) is a payload-free, `Copy` discriminant.

The split matters later: dispatch tables (chapter 4) and "expected one of …" diagnostics
(chapter 7) need to *name* token classes without inventing payload values, and that is
exactly what a kind is. [`Token::is_trivia`](crate::Token::is_trivia) marks tokens (like
whitespace or comments) that carry no syntax; Calc has none because the lexer skips
whitespace outright — languages that keep trivia tokens instead skip them with
[`padded`](crate::next::ParseInput::padded) at the parser level.

## The lexer

A lexer is one function. [`Lexer::scan`](crate::next::Lexer::scan) gets the source, a place in it
and the lexer's state, and answers with the next item. The lexer is a type without a value: where a
parse is, the parser's input knows.

Calc does not write that function by hand. The
[`LogosLexer`](crate::next::lexer::logos::LogosLexer) adapter turns any
[`logos`](crate::logos)-derived token enum into a lexer, so the whole lexer is the
`#[derive(Logos)]` block below. Keywords are plain `#[token]` patterns — logos resolves the
`let`-versus-identifier overlap by longest match, then pattern priority.
[`Tokens`](crate::next::Tokens) is the iterator for code that only lexes.

```rust
use tokora::{
  SimpleSpan, Token as TokenT,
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

#[derive(Debug, Clone, PartialEq, Logos)]
#[logos(crate = logos, skip r"[ \t\r\n]+", error = LexError)]
enum Tok {
  #[regex(r"[0-9]+", |lex| lex.slice().parse::<i64>().map_err(|_| LexError))]
  Int(i64),
  #[token("let")]
  Let,
  #[token("print")]
  Print,
  #[regex(r"[A-Za-z_][A-Za-z0-9_]*")]
  Ident,
  #[token("+")]
  Plus,
  #[token("-")]
  Minus,
  #[token("*")]
  Star,
  #[token("/")]
  Slash,
  #[token("^")]
  Caret,
  #[token("=")]
  Assign,
  #[token(";")]
  Semi,
  #[token(",")]
  Comma,
  #[token("(")]
  LParen,
  #[token(")")]
  RParen,
}

// The payload-free discriminant. `Display` is what diagnostics print.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum TokKind {
  Int,
  Let,
  Print,
  Ident,
  Plus,
  Minus,
  Star,
  Slash,
  Caret,
  Assign,
  Semi,
  Comma,
  LParen,
  RParen,
}

impl core::fmt::Display for TokKind {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    f.write_str(match self {
      Self::Int => "integer",
      Self::Let => "`let`",
      Self::Print => "`print`",
      Self::Ident => "identifier",
      Self::Plus => "`+`",
      Self::Minus => "`-`",
      Self::Star => "`*`",
      Self::Slash => "`/`",
      Self::Caret => "`^`",
      Self::Assign => "`=`",
      Self::Semi => "`;`",
      Self::Comma => "`,`",
      Self::LParen => "`(`",
      Self::RParen => "`)`",
    })
  }
}

impl core::fmt::Display for Tok {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    match self {
      Tok::Int(n) => write!(f, "{n}"),
      other => core::fmt::Display::fmt(&other.kind(), f),
    }
  }
}

// The bridge: tokora's `Token` trait names the kind and the lexer error type.
impl TokenT<'_> for Tok {
  type Kind = TokKind;
  type Error = LexError;
  const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;

  fn kind(&self) -> TokKind {
    match self {
      Tok::Int(_) => TokKind::Int,
      Tok::Let => TokKind::Let,
      Tok::Print => TokKind::Print,
      Tok::Ident => TokKind::Ident,
      Tok::Plus => TokKind::Plus,
      Tok::Minus => TokKind::Minus,
      Tok::Star => TokKind::Star,
      Tok::Slash => TokKind::Slash,
      Tok::Caret => TokKind::Caret,
      Tok::Assign => TokKind::Assign,
      Tok::Semi => TokKind::Semi,
      Tok::Comma => TokKind::Comma,
      Tok::LParen => TokKind::LParen,
      Tok::RParen => TokKind::RParen,
    }
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

// The whole lexer: one type alias over the logos adapter.
type CalcLexer<'a> = LogosLexer<'a, Tok>;

// Drive it once by hand — parsers will do this for us from chapter 2 on.
let source = "let answer = 6 * 7 ;";
let mut tokens = Vec::new();
for item in Tokens::<CalcLexer<'_>>::new(source) {
  let span = item.span;
  let Lexed::Token(tok) = item.data else {
    panic!("every byte of this source belongs to a token");
  };
  tokens.push((tok.kind(), &source[span.start()..span.end()], span));
}

assert_eq!(tokens[0], (TokKind::Let, "let", SimpleSpan::new(0, 3)));
assert_eq!(tokens[1], (TokKind::Ident, "answer", SimpleSpan::new(4, 10)));
assert_eq!(tokens[2], (TokKind::Assign, "=", SimpleSpan::new(11, 12)));
assert_eq!(
  tokens[3..]
    .iter()
    .map(|(k, _, _)| *k)
    .collect::<Vec<_>>(),
  [TokKind::Int, TokKind::Star, TokKind::Int, TokKind::Semi],
);
```

## The lexer contract, in brief

Parsers do more than run a lexer forward. They look ahead, keep a place, go back to it, and may
ask for a token that was lexed before. All of that is right only if the lexer keeps four rules:

- **The state is all of it.** What a scan answers follows from the source, the place and the state,
  and from nothing else. A lexer's [`Scratch`](crate::next::Lexer::Scratch) may hold what makes the
  next scan faster, and nothing that changes an answer.
- **A scan does not go back.** An item ends at or behind the place where its scan began. It may take
  nothing, so a layout can close three blocks at one place.
- **A token is decided within its own end.** One look behind the end is allowed. A scan that needs
  more says how far it looked.
- **The end is the lexer's to find**: behind the last item it answers that the source has ended.

The full statement is [the `Lexer` contract](crate::next::Lexer#contract). `LogosLexer` keeps it
for you.

Because the source does not change and a place is a value, **going back is cheap**. That is what
makes the backtracking of chapter 6 and the recovery of chapter 8 affordable.

Next: [chapter 2](super::ch02_parsers) writes the first parsers over these tokens.
