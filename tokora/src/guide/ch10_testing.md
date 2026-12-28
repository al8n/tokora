# 10. Testing

Calc works. But *how do you know*, and — the harder question — how would you find out if it
stopped?

Testing a grammar is ordinary work: feed it strings, check the trees. What is *not* ordinary is the
layer underneath. The input goes back over tokens and may lex them again; it lexes from a place in the
middle of the text, in a [state](crate::Lexer) that it has saved; it looks at tokens that a parser never
takes. Each of these is right **only because the [`Lexer`](crate::Lexer) keeps its contract**. If yours
quietly breaks it, with a token that depends on what stands far behind it, or with a mode that is not in
its state, nothing fails loudly. Your parser is wrong *only after it went back*, and that is the hardest
mistake of all to find by hand.

So do not find it by hand.

## The conformance kit

The [`conformance`](crate::conformance) module (feature `conformance`) has a
[`Harness`](crate::conformance::Harness) for your lexer. It lexes your texts in every way that an input
may, and panics where two of them differ, with the clause that is broken and the place:

- [`run`](crate::conformance::Harness::run) asks a whole text. It is lexed twice, and once more from
  behind each item, in the state that was there; the items, their borders and their errors have to be the
  same. Borders have to be borders of the source, a scan does not go back, and there is an end.
- [`run_cut`](crate::conformance::Harness::run_cut) cuts the text at every place, as a stream does. What
  is given before the cut has to stay what it is when more comes. The
  [`Cuts`](crate::conformance::Cuts) that it gives count how often an item was held back that need not
  have been: that is no mistake, but a stream waits for it.
- [`run_moved`](crate::conformance::Harness::run_moved) lexes the same text at another address: a source
  that is a handle may move.

There are kits for the other parts that you may write, too: an emitter
([`emitter_forgets`](crate::conformance::emitter_forgets)), an emitter around another one
([`wrapper_forwards`](crate::conformance::wrapper_forwards)), and a memory
([`memory_keeps_order`](crate::conformance::memory_keeps_order)).

## Watching a parse

When a parse surprises you, name its parsers with [`traced`](crate::combinator::traced). With the feature
`trace` each run of one reports where it begins, what the input did meanwhile, what was taken
back, and how it ended — to stderr by default (with `std`), or to a caller-supplied
`Tracer` attached via `Input::with_tracer` (including without `std`). Without the feature
`traced(name, parser)` is `parser`, so the name may stay.

```rust
# use tokora::{Token as TokenT, logos::{self, Logos}};
# #[derive(Clone, Debug, Default, PartialEq)]
# struct LexError;
# impl From<()> for LexError { fn from(_: ()) -> Self { LexError } }
# #[derive(Debug, Clone, PartialEq, Logos)]
# #[logos(crate = logos, skip r"[ \t\r\n]+", error = LexError)]
# enum Tok {
#   #[regex(r"[0-9]+", |lex| lex.slice().parse::<i64>().map_err(|_| LexError))]
#   Int(i64),
#   #[token("let")] Let,
#   #[token("print")] Print,
#   #[regex(r"[A-Za-z_][A-Za-z0-9_]*")] Ident,
#   #[token("+")] Plus,
#   #[token("-")] Minus,
#   #[token("*")] Star,
#   #[token("/")] Slash,
#   #[token("^")] Caret,
#   #[token("=")] Assign,
#   #[token(";")] Semi,
#   #[token(",")] Comma,
#   #[token("(")] LParen,
#   #[token(")")] RParen,
# }
# #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
# enum TokKind { Int, Let, Print, Ident, Plus, Minus, Star, Slash, Caret, Assign, Semi, Comma, LParen, RParen }
# impl core::fmt::Display for TokKind {
#   fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
#     f.write_str(match self {
#       Self::Int => "integer", Self::Let => "`let`", Self::Print => "`print`",
#       Self::Ident => "identifier", Self::Plus => "`+`", Self::Minus => "`-`",
#       Self::Star => "`*`", Self::Slash => "`/`", Self::Caret => "`^`",
#       Self::Assign => "`=`", Self::Semi => "`;`", Self::Comma => "`,`",
#       Self::LParen => "`(`", Self::RParen => "`)`",
#     })
#   }
# }
# impl core::fmt::Display for Tok {
#   fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
#     match self {
#       Tok::Int(n) => write!(f, "{n}"),
#       other => core::fmt::Display::fmt(&other.kind(), f),
#     }
#   }
# }
# impl TokenT<'_> for Tok {
#   type Kind = TokKind;
#   type Error = LexError;
#   const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;
#   fn kind(&self) -> TokKind {
#     match self {
#       Tok::Int(_) => TokKind::Int, Tok::Let => TokKind::Let, Tok::Print => TokKind::Print,
#       Tok::Ident => TokKind::Ident, Tok::Plus => TokKind::Plus, Tok::Minus => TokKind::Minus,
#       Tok::Star => TokKind::Star, Tok::Slash => TokKind::Slash, Tok::Caret => TokKind::Caret,
#       Tok::Assign => TokKind::Assign, Tok::Semi => TokKind::Semi, Tok::Comma => TokKind::Comma,
#       Tok::LParen => TokKind::LParen, Tok::RParen => TokKind::RParen,
#     }
#   }
#   fn is_trivia(&self) -> bool { false }
# }
# type CalcLexer<'a> = tokora::lexer::LogosLexer<'a, Tok>;
# use tokora::error::{UnexpectedEot, UnexpectedToken};
# #[derive(Debug, Clone, PartialEq)]
# enum CalcError { Lex, Unexpected, UnexpectedEnd }
# impl From<LexError> for CalcError { fn from(_: LexError) -> Self { CalcError::Lex } }
# impl<'a, T, K: Clone, S, G: ?Sized> From<UnexpectedToken<'a, T, K, S, G>> for CalcError {
#   fn from(_: UnexpectedToken<'a, T, K, S, G>) -> Self { CalcError::Unexpected }
# }
# impl<O, G: ?Sized, K: Clone + 'static> From<UnexpectedEot<O, G, K>> for CalcError {
#   fn from(_: UnexpectedEot<O, G, K>) -> Self { CalcError::UnexpectedEnd }
# }
use tokora::{
  FatalContext, Input, PResult, ParseInput, combinator::{just, traced}, conformance::Harness, parse,
};

// The texts that Calc really sees, and the empty one, where a count is wrong by one if it ever is.
const TEXTS: [&str; 5] = [
  "",
  "let x = 1 ;",
  "print 1 , 2 ;",
  "( 1 + 2 ) * 3 ^ 4 ;",
  "let ab = 12 ; print ab ;",
];

for text in TEXTS {
  let kit = Harness::<CalcLexer<'_>>::new();
  kit.run(text);
  kit.run_cut(text);
}

type Cx<'inp> = FatalContext<'inp, CalcLexer<'inp>, CalcError>;

/// `print <int> ;`
fn statement<'inp>(inp: &mut Input<'inp, Cx<'inp>>) -> PResult<'inp, i64, Cx<'inp>> {
  just(TokKind::Print).parse_input(inp)?;
  let number = just(TokKind::Int).parse_input(inp)?;
  just(TokKind::Semi).parse_input(inp)?;
  Ok(inp.text(&number).parse().unwrap_or(i64::MAX))
}

assert_eq!(parse::<Cx<'_>, _>(traced("statement", statement), "print 7 ;"), Ok(7));
```

## The machinery itself

The kit checks your *lexer*. The [`fuzz`](crate::fuzz) module (feature `fuzz`) checks the layer above it:
random programs of takes, looks, branches, points, lists and stops over a lexer of its own, each step
against a model that is too simple to be wrong. [`run_case`](crate::fuzz::run_case) runs one program, and
[`run_seeds`](crate::fuzz::run_seeds) many. They are ordinary functions on stable Rust, and no fuzzer is
needed. A change of tokora that you carry yourself is what they are for.

## A testing ladder for your language

1. **Run the kit** over real texts: the empty one, one token, and one that ends within a token among
   them. With a [`LogosLexer`](crate::lexer::LogosLexer) most of the contract is kept for you; what a
   callback of yours does is not.
2. **Golden-test the grammar**: source in, AST out. Ordinary table tests.
3. **Golden-test the *diagnostics*** under [`Verbose`](crate::Verbose) — chapter 7's
   [`diagnostics()`](crate::Verbose::diagnostics) view is a stable, orderable thing to
   snapshot. A recovery regression shows up here as a changed hole, and nowhere else.
4. **Reach for [`traced`](crate::combinator::traced)** the moment a parse surprises you, and delete
   nothing afterwards — it costs nothing with the feature off.

## Where to go next

Calc is finished: it lexes, parses, dispatches, folds expressions by precedence, speculates and
rolls back, reports many diagnostics at once, recovers without cascading, and streams. The Calc
fundamentals are complete.

The four programs in `examples/` — `json`, `calculator`, `s_expression`, and `c_expression` —
are canonical complete programs in the same style, each leaning on a different corner of the
crate. Next: [chapter 11](super::ch11_real_parser) uses them to show how a real parser comes
together. Read [`Input`](crate::Input) for the primitives, the [`combinator`](crate::combinator)
module for the combinator catalogue, and the [`emitter`](crate::emitter) module when you decide
what your diagnostics should *do*. When something behaves in a way the documentation did not
predict, that is a bug in one of them — the guide's doctests exist so that it is never quietly
the guide.
