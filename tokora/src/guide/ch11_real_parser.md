# 11. Anatomy of a real Tokora parser

Prerequisites: chapters 1–10.

The Calc chapters isolate one idea at a time. A maintained parser program has to make those
ideas cooperate: it owns a result model, a token model, a lexer, an error conversion boundary,
an entry point, and assertions that exercise the program as users run it. This chapter gives
that assembly order, then points to the complete programs that remain the canonical sources.

## Start with the output

Decide what a successful parse returns before choosing combinators. A calculator can fold to an
`f64`; an S-expression parser needs an AST that an evaluator consumes later; JSON borrows scalar
text while allocating collection nodes; a C expression parser builds an AST. That decision
determines whether a parser is manual recursive descent, token-level Pratt, AST-level Pratt, or
a combinator composition.

Keep parser functions generic over the context. The grammar asks only for what it uses, while the
caller chooses a fail-fast or a collecting emitter and the memory for lexed tokens. The small
binding parser below shows the complete plumbing without becoming a second full example.

```rust
# use tokora::{Token as TokenT, logos::{self, Logos}};
# #[derive(Clone, Debug, Default, PartialEq)]
# struct LexError;
# impl From<()> for LexError { fn from(_: ()) -> Self { Self } }
# #[derive(Debug, Clone, Logos)]
# #[logos(crate = logos, skip r"[ \t\r\n]+", error = LexError)]
# enum Tok {
#   #[token("let")] Let,
#   #[regex(r"[A-Za-z_][A-Za-z0-9_]*")] Ident,
#   #[token("=")] Assign,
#   #[regex(r"[0-9]+", |lex| lex.slice().parse::<i64>().map_err(|_| LexError))] Int(i64),
#   #[token(";")] Semi,
# }
# #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
# enum Kind { Let, Ident, Assign, Int, Semi }
# impl core::fmt::Display for Kind {
#   fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
#     f.write_str(match self { Self::Let => "let", Self::Ident => "identifier", Self::Assign => "=", Self::Int => "integer", Self::Semi => ";" })
#   }
# }
# impl core::fmt::Display for Tok {
#   fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
#     core::fmt::Display::fmt(&self.kind(), f)
#   }
# }
# impl TokenT<'_> for Tok {
#   type Kind = Kind;
#   type Error = LexError;
#   const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;
#   fn kind(&self) -> Kind {
#     match self { Self::Let => Kind::Let, Self::Ident => Kind::Ident, Self::Assign => Kind::Assign, Self::Int(_) => Kind::Int, Self::Semi => Kind::Semi }
#   }
#   fn is_trivia(&self) -> bool { false }
# }
# type BindingLexer<'a> = tokora::next::lexer::logos::LogosLexer<'a, Tok>;
# #[derive(Debug, PartialEq)]
# enum ParseError { Lex, Unexpected, End }
# impl From<LexError> for ParseError { fn from(_: LexError) -> Self { Self::Lex } }
# impl<O, G: ?Sized, K: Clone + 'static> From<tokora::error::UnexpectedEot<O, G, K>> for ParseError {
#   fn from(_: tokora::error::UnexpectedEot<O, G, K>) -> Self { Self::End }
# }
# impl<'a, T, K: Clone, S, G: ?Sized> From<tokora::error::UnexpectedToken<'a, T, K, S, G>> for ParseError {
#   fn from(_: tokora::error::UnexpectedToken<'a, T, K, S, G>) -> Self { Self::Unexpected }
# }
use tokora::next::{Context, FatalContext, Input, PResult, parse::parse};

/// What the grammar asks of its context: its lexer and its error, said once.
trait Binding<'inp>: Context<'inp, Lexer = BindingLexer<'inp>, Error = ParseError> {}
impl<'inp, C> Binding<'inp> for C where
  C: Context<'inp, Lexer = BindingLexer<'inp>, Error = ParseError>
{
}

fn parse_binding<'inp, C: Binding<'inp>>(
  input: &mut Input<'inp, C>,
) -> PResult<'inp, (&'inp str, i64), C> {
  if input.try_expect(|token| matches!(token.data, Tok::Let))?.is_none() {
    return Err(ParseError::Unexpected.into());
  }
  let Some(name) = input.try_expect(|token| matches!(token.data, Tok::Ident))? else {
    return Err(ParseError::Unexpected.into());
  };
  let name = input.text(&name.span);
  if input.try_expect(|token| matches!(token.data, Tok::Assign))?.is_none() {
    return Err(ParseError::Unexpected.into());
  }
  let value = match input.next()? {
    Some(token) => match token.data {
      Tok::Int(value) => value,
      _ => return Err(ParseError::Unexpected.into()),
    },
    None => return Err(ParseError::End.into()),
  };
  if input.try_expect(|token| matches!(token.data, Tok::Semi))?.is_none() {
    return Err(ParseError::Unexpected.into());
  }
  Ok((name, value))
}

type Cx<'inp> = FatalContext<'inp, BindingLexer<'inp>, ParseError>;

assert_eq!(
  parse::<Cx<'_>, _>(parse_binding, "let answer = 42;"),
  Ok(("answer", 42)),
);
```

The public surface used here is `Token`, `next::Lexer`, `next::lexer::logos::LogosLexer`,
[`Input`](crate::next::Input), [`Input::next`](crate::next::Input::next),
[`Input::try_expect`](crate::next::Input::try_expect),
[`Input::text`](crate::next::Input::text), [`Context`](crate::next::Context),
[`parse`](crate::next::parse::parse), `ParseInput` and `TryParseInput`. Values that the input gives
come with their spans, so a real parser can keep places in the source as well as data.

## Build the lexical layer

Give the token enum payloads only where parsing needs values. Pair it with a payload-free kind
enum for dispatch and diagnostics, and convert lexer and structured parser errors into one
application error type. A Logos lexer is a good default; a hand-written `Lexer` is the way out
when a language needs stateful or non-Logos scanning.

## Choose a parser shape

Use manual recursive descent when the next token directly chooses a grammar case. Use
combinators for regular sequencing, repetition, separators, and delimiters. Use token-level
Pratt when folds can return a token-shaped value; use AST-level Pratt when folds construct a
separate tree. Each shape can call the others—there is no all-or-nothing parser style.

## Wire the entry point

The boundary of the program is deliberately boring: `parse::<Cx, _>(entry, source)`. Turn the
result into a report or a value there, not inside the parser functions below it. A stop
(`Failure::Halt`) and an error of the grammar (`Failure::Error`) are told apart there too. This
keeps the grammar usable in tests, a command line and a language server.

## Test the complete program

The four programs exercise public behavior from `main` and are also compiled as examples:

```sh
cargo run -p tokora --example calculator --features logos
cargo test -p tokora --no-default-features --features std,logos,rowan,combinators --examples
```

Small doctests verify local API contracts; the maintained binaries verify their complete
integration, including their entry points and assertion tables.

## Map the maintained examples

| Parser shape | Canonical program | Principal symbols |
| --- | --- | --- |
| Token-level Pratt evaluator | [`calculator.rs`](https://github.com/al8n/tokora/blob/main/tokora/examples/calculator.rs) | `PrattToken`, `calc_expr` |
| Manual recursive descent plus evaluation | [`s_expression.rs`](https://github.com/al8n/tokora/blob/main/tokora/examples/s_expression.rs) | `parse_expr`, `parse_list`, `eval` |
| Combinators, delimiters, and tentative choice | [`json.rs`](https://github.com/al8n/tokora/blob/main/tokora/examples/json.rs) | `try_json_value`, `json_value`, `list`, `object` |
| AST-level Pratt parser | [`c_expression.rs`](https://github.com/al8n/tokora/blob/main/tokora/examples/c_expression.rs) | `parse_lhs`, `parse_rhs`, `fold_postfix`, `parse_cexpr` |

With an output model, lexical layer, parser shape, entry point, and assertions chosen, you can
start a real parser and know which maintained program to follow. Next: the
[custom-lexer recipe](super::recipe_custom_lexer), then the walkthroughs, starting with
[chapter 12](super::ch12_calculator_example).
