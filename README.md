<div align="center">
<h1>Tokora</h1>
</div>
<div align="center">

Deterministic parser combinators, with on-demand lexing, LALR-style dispatch, explicit backtracking, and configurable diagnostics.

<!-- <img alt="LoC" src="https://img.shields.io/endpoint?url=https%3A%2F%2Fgist.githubusercontent.com%2Fal8n%2F327b2a8aef9003246e45c6e47fe63937%2Fraw%2Ftokora" height="22"> -->

[<img alt="github" src="https://img.shields.io/badge/github-al8n/tokora-8da0cb?style=for-the-badge&logo=Github" height="22">][Github-url]
[<img alt="Build" src="https://img.shields.io/github/actions/workflow/status/al8n/tokora/ci.yml?logo=Github-Actions&style=for-the-badge" height="22">][CI-url]
[<img alt="codecov" src="https://img.shields.io/codecov/c/gh/al8n/tokora?style=for-the-badge&token=6R3QFWRWHL&logo=codecov" height="22">][codecov-url]

[<img alt="docs.rs" src="https://img.shields.io/badge/docs.rs-tokora-66c2a5?style=for-the-badge&labelColor=555555&logo=data:image/svg+xml;base64,PHN2ZyByb2xlPSJpbWciIHhtbG5zPSJodHRwOi8vd3d3LnczLm9yZy8yMDAwL3N2ZyIgdmlld0JveD0iMCAwIDUxMiA1MTIiPjxwYXRoIGZpbGw9IiNmNWY1ZjUiIGQ9Ik00ODguNiAyNTAuMkwzOTIgMjE0VjEwNS41YzAtMTUtOS4zLTI4LjQtMjMuNC0zMy43bC0xMDAtMzcuNWMtOC4xLTMuMS0xNy4xLTMuMS0yNS4zIDBsLTEwMCAzNy41Yy0xNC4xIDUuMy0yMy40IDE4LjctMjMuNCAzMy43VjIxNGwtOTYuNiAzNi4yQzkuMyAyNTUuNSAwIDI2OC45IDAgMjgzLjlWMzk0YzAgMTMuNiA3LjcgMjYuMSAxOS45IDMyLjJsMTAwIDUwYzEwLjEgNS4xIDIyLjEgNS4xIDMyLjIgMGwxMDMuOS01MiAxMDMuOSA1MmMxMC4xIDUuMSAyMi4xIDUuMSAzMi4yIDBsMTAwLTUwYzEyLjItNi4xIDE5LjktMTguNiAxOS45LTMyLjJWMjgzLjljMC0xNS05LjMtMjguNC0yMy40LTMzLjd6TTM1OCAyMTQuOGwtODUgMzEuOXYtNjguMmw4NS0zN3Y3My4zek0xNTQgMTA0LjFsMTAyLTM4LjIgMTAyIDM4LjJ2LjZsLTEwMiA0MS40LTEwMi00MS40di0uNnptODQgMjkxLjFsLTg1IDQyLjV2LTc5LjFsODUtMzguOHY3NS40em0wLTExMmwtMTAyIDQxLjQtMTAyLTQxLjR2LS42bDEwMi0zOC4yIDEwMiAzOC4ydi42em0yNDAgMTEybC04NSA0Mi41di03OS4xbDg1LTM4Ljh2NzUuNHptMC0xMTJsLTEwMiA0MS40LTEwMi00MS40di0uNmwxMDItMzguMiAxMDIgMzguMnYuNnoiPjwvcGF0aD48L3N2Zz4K" height="20">][doc-url]
[<img alt="crates.io" src="https://img.shields.io/crates/v/tokora?style=for-the-badge&logo=data:image/svg+xml;base64,PD94bWwgdmVyc2lvbj0iMS4wIiBlbmNvZGluZz0iaXNvLTg4NTktMSI/Pg0KPCEtLSBHZW5lcmF0b3I6IEFkb2JlIElsbHVzdHJhdG9yIDE5LjAuMCwgU1ZHIEV4cG9ydCBQbHVnLUluIC4gU1ZHIFZlcnNpb246IDYuMDAgQnVpbGQgMCkgIC0tPg0KPHN2ZyB2ZXJzaW9uPSIxLjEiIGlkPSJMYXllcl8xIiB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHhtbG5zOnhsaW5rPSJodHRwOi8vd3d3LnczLm9yZy8xOTk5L3hsaW5rIiB4PSIwcHgiIHk9IjBweCINCgkgdmlld0JveD0iMCAwIDUxMiA1MTIiIHhtbDpzcGFjZT0icHJlc2VydmUiPg0KPGc+DQoJPGc+DQoJCTxwYXRoIGQ9Ik0yNTYsMEwzMS41MjgsMTEyLjIzNnYyODcuNTI4TDI1Niw1MTJsMjI0LjQ3Mi0xMTIuMjM2VjExMi4yMzZMMjU2LDB6IE0yMzQuMjc3LDQ1Mi41NjRMNzQuOTc0LDM3Mi45MTNWMTYwLjgxDQoJCQlsMTU5LjMwMyw3OS42NTFWNDUyLjU2NHogTTEwMS44MjYsMTI1LjY2MkwyNTYsNDguNTc2bDE1NC4xNzQsNzcuMDg3TDI1NiwyMDIuNzQ5TDEwMS44MjYsMTI1LjY2MnogTTQzNy4wMjYsMzcyLjkxMw0KCQkJbC0xNTkuMzAzLDc5LjY1MVYyNDAuNDYxbDE1OS4zMDMtNzkuNjUxVjM3Mi45MTN6IiBmaWxsPSIjRkZGIi8+DQoJPC9nPg0KPC9nPg0KPGc+DQo8L2c+DQo8Zz4NCjwvZz4NCjxnPg0KPC9nPg0KPGc+DQo8L2c+DQo8Zz4NCjwvZz4NCjxnPg0KPC9nPg0KPGc+DQo8L2c+DQo8Zz4NCjwvZz4NCjxnPg0KPC9nPg0KPGc+DQo8L2c+DQo8Zz4NCjwvZz4NCjxnPg0KPC9nPg0KPGc+DQo8L2c+DQo8Zz4NCjwvZz4NCjxnPg0KPC9nPg0KPC9zdmc+DQo=" height="22">][crates-url]
[<img alt="crates.io" src="https://img.shields.io/crates/d/tokora?color=critical&logo=data:image/svg+xml;base64,PD94bWwgdmVyc2lvbj0iMS4wIiBzdGFuZGFsb25lPSJubyI/PjwhRE9DVFlQRSBzdmcgUFVCTElDICItLy9XM0MvL0RURCBTVkcgMS4xLy9FTiIgImh0dHA6Ly93d3cudzMub3JnL0dyYXBoaWNzL1NWRy8xLjEvRFREL3N2ZzExLmR0ZCI+PHN2ZyB0PSIxNjQ1MTE3MzMyOTU5IiBjbGFzcz0iaWNvbiIgdmlld0JveD0iMCAwIDEwMjQgMTAyNCIgdmVyc2lvbj0iMS4xIiB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHAtaWQ9IjM0MjEiIGRhdGEtc3BtLWFuY2hvci1pZD0iYTMxM3guNzc4MTA2OS4wLmkzIiB3aWR0aD0iNDgiIGhlaWdodD0iNDgiIHhtbG5zOnhsaW5rPSJodHRwOi8vd3d3LnczLm9yZy8xOTk5L3hsaW5rIj48ZGVmcz48c3R5bGUgdHlwZT0idGV4dC9jc3MiPjwvc3R5bGU+PC9kZWZzPjxwYXRoIGQ9Ik00NjkuMzEyIDU3MC4yNHYtMjU2aDg1LjM3NnYyNTZoMTI4TDUxMiA3NTYuMjg4IDM0MS4zMTIgNTcwLjI0aDEyOHpNMTAyNCA2NDAuMTI4QzEwMjQgNzgyLjkxMiA5MTkuODcyIDg5NiA3ODcuNjQ4IDg5NmgtNTEyQzEyMy45MDQgODk2IDAgNzYxLjYgMCA1OTcuNTA0IDAgNDUxLjk2OCA5NC42NTYgMzMxLjUyIDIyNi40MzIgMzAyLjk3NiAyODQuMTYgMTk1LjQ1NiAzOTEuODA4IDEyOCA1MTIgMTI4YzE1Mi4zMiAwIDI4Mi4xMTIgMTA4LjQxNiAzMjMuMzkyIDI2MS4xMkM5NDEuODg4IDQxMy40NCAxMDI0IDUxOS4wNCAxMDI0IDY0MC4xOTJ6IG0tMjU5LjItMjA1LjMxMmMtMjQuNDQ4LTEyOS4wMjQtMTI4Ljg5Ni0yMjIuNzItMjUyLjgtMjIyLjcyLTk3LjI4IDAtMTgzLjA0IDU3LjM0NC0yMjQuNjQgMTQ3LjQ1NmwtOS4yOCAyMC4yMjQtMjAuOTI4IDIuOTQ0Yy0xMDMuMzYgMTQuNC0xNzguMzY4IDEwNC4zMi0xNzguMzY4IDIxNC43MiAwIDExNy45NTIgODguODMyIDIxNC40IDE5Ni45MjggMjE0LjRoNTEyYzg4LjMyIDAgMTU3LjUwNC03NS4xMzYgMTU3LjUwNC0xNzEuNzEyIDAtODguMDY0LTY1LjkyLTE2NC45MjgtMTQ0Ljk2LTE3MS43NzZsLTI5LjUwNC0yLjU2LTUuODg4LTMwLjk3NnoiIGZpbGw9IiNmZmZmZmYiIHAtaWQ9IjM0MjIiIGRhdGEtc3BtLWFuY2hvci1pZD0iYTMxM3guNzc4MTA2OS4wLmkwIiBjbGFzcz0iIj48L3BhdGg+PC9zdmc+&style=for-the-badge" height="22">][crates-url]

[<img alt="book" src="https://img.shields.io/badge/book-tokora-e5928d?style=for-the-badge&logo=mdbook" height="22">][tutorial-url]
[<img alt="Discord" src="https://img.shields.io/discord/835936528140206122?style=for-the-badge&logo=discord&logoColor=white&label=Discord&color=7289da" height="22">][discord]
<img alt="license" src="https://img.shields.io/badge/License-Apache%202.0/MIT-blue.svg?style=for-the-badge&fontColor=white&logoColor=f5c076&logo=data:image/svg+xml;base64,PCFET0NUWVBFIHN2ZyBQVUJMSUMgIi0vL1czQy8vRFREIFNWRyAxLjEvL0VOIiAiaHR0cDovL3d3dy53My5vcmcvR3JhcGhpY3MvU1ZHLzEuMS9EVEQvc3ZnMTEuZHRkIj4KDTwhLS0gVXBsb2FkZWQgdG86IFNWRyBSZXBvLCB3d3cuc3ZncmVwby5jb20sIFRyYW5zZm9ybWVkIGJ5OiBTVkcgUmVwbyBNaXhlciBUb29scyAtLT4KPHN2ZyBmaWxsPSIjZmZmZmZmIiBoZWlnaHQ9IjgwMHB4IiB3aWR0aD0iODAwcHgiIHZlcnNpb249IjEuMSIgaWQ9IkNhcGFfMSIgeG1sbnM9Imh0dHA6Ly93d3cudzMub3JnLzIwMDAvc3ZnIiB4bWxuczp4bGluaz0iaHR0cDovL3d3dy53My5vcmcvMTk5OS94bGluayIgdmlld0JveD0iMCAwIDI3Ni43MTUgMjc2LjcxNSIgeG1sOnNwYWNlPSJwcmVzZXJ2ZSIgc3Ryb2tlPSIjZmZmZmZmIj4KDTxnIGlkPSJTVkdSZXBvX2JnQ2FycmllciIgc3Ryb2tlLXdpZHRoPSIwIi8+Cg08ZyBpZD0iU1ZHUmVwb190cmFjZXJDYXJyaWVyIiBzdHJva2UtbGluZWNhcD0icm91bmQiIHN0cm9rZS1saW5lam9pbj0icm91bmQiLz4KDTxnIGlkPSJTVkdSZXBvX2ljb25DYXJyaWVyIj4gPGc+IDxwYXRoIGQ9Ik0xMzguMzU3LDBDNjIuMDY2LDAsMCw2Mi4wNjYsMCwxMzguMzU3czYyLjA2NiwxMzguMzU3LDEzOC4zNTcsMTM4LjM1N3MxMzguMzU3LTYyLjA2NiwxMzguMzU3LTEzOC4zNTcgUzIxNC42NDgsMCwxMzguMzU3LDB6IE0xMzguMzU3LDI1OC43MTVDNzEuOTkyLDI1OC43MTUsMTgsMjA0LjcyMywxOCwxMzguMzU3UzcxLjk5MiwxOCwxMzguMzU3LDE4IHMxMjAuMzU3LDUzLjk5MiwxMjAuMzU3LDEyMC4zNTdTMjA0LjcyMywyNTguNzE1LDEzOC4zNTcsMjU4LjcxNXoiLz4gPHBhdGggZD0iTTE5NC43OTgsMTYwLjkwM2MtNC4xODgtMi42NzctOS43NTMtMS40NTQtMTIuNDMyLDIuNzMyYy04LjY5NCwxMy41OTMtMjMuNTAzLDIxLjcwOC0zOS42MTQsMjEuNzA4IGMtMjUuOTA4LDAtNDYuOTg1LTIxLjA3OC00Ni45ODUtNDYuOTg2czIxLjA3Ny00Ni45ODYsNDYuOTg1LTQ2Ljk4NmMxNS42MzMsMCwzMC4yLDcuNzQ3LDM4Ljk2OCwyMC43MjMgYzIuNzgyLDQuMTE3LDguMzc1LDUuMjAxLDEyLjQ5NiwyLjQxOGM0LjExOC0yLjc4Miw1LjIwMS04LjM3NywyLjQxOC0xMi40OTZjLTEyLjExOC0xNy45MzctMzIuMjYyLTI4LjY0NS01My44ODItMjguNjQ1IGMtMzUuODMzLDAtNjQuOTg1LDI5LjE1Mi02NC45ODUsNjQuOTg2czI5LjE1Miw2NC45ODYsNjQuOTg1LDY0Ljk4NmMyMi4yODEsMCw0Mi43NTktMTEuMjE4LDU0Ljc3OC0zMC4wMDkgQzIwMC4yMDgsMTY5LjE0NywxOTguOTg1LDE2My41ODIsMTk0Ljc5OCwxNjAuOTAzeiIvPiA8L2c+IDwvZz4KDTwvc3ZnPg==" height="22">

</div>

## Introduction

Tokora is a parser-combinator library for Rust that lexes while it parses. A grammar is plain Rust:
functions and combinators over an input that asks your lexer for a token only when the parser needs
it. Choices are deterministic. Going back is explicit, and takes the diagnostics with it. One grammar
can fail at the first error, or keep every error for a compiler or an editor.

## Install

```toml
[dependencies]
tokora = { version = "0.14", features = ["logos"] }
```

The default features are `std` and `pratt`, the expressions with operators. `logos` adds `LogosLexer`, the lexer made of a
[Logos](https://github.com/maciejhirsz/logos) enum, and re-exports Logos as `tokora::logos`.

## Quick start

A whole program: the tokens, the error, and a parser that is a function.

```rust,ignore
use core::fmt;

use tokora::{
  FatalContext, Input, PResult, Parser, ScanLookahead, Token,
  lexer::LogosLexer,
  logos::{self, Logos},
  problem::{UnexpectedEndOf, UnexpectedTokenOf},
};

// The tokens. They carry no payload, so each one is its own kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Logos)]
#[logos(crate = logos, skip r"[ \t\r\n]+")]
enum Tok {
  #[regex(r"[0-9]+")]
  Int,
  #[token("+")]
  Plus,
}

impl fmt::Display for Tok {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match self {
      Self::Int => "a number",
      Self::Plus => "`+`",
    })
  }
}

impl Token<'_> for Tok {
  type Kind = Self;
  type Error = ();
  // Does the lexer read past a token? Only a source that may still grow asks.
  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::Unbounded;

  fn kind(&self) -> Self {
    *self
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

// The grammar's error, and what may become one.
#[derive(Debug, PartialEq)]
struct Wrong;

impl From<()> for Wrong {
  fn from(_: ()) -> Self {
    Wrong
  }
}

impl<'a> From<UnexpectedTokenOf<'a, Cx<'a>>> for Wrong {
  fn from(_: UnexpectedTokenOf<'a, Cx<'a>>) -> Self {
    Wrong
  }
}

impl<'a> From<UnexpectedEndOf<'a, Cx<'a>>> for Wrong {
  fn from(_: UnexpectedEndOf<'a, Cx<'a>>) -> Self {
    Wrong
  }
}

/// The lexer, the error, and an emitter that ends at the first one.
type Cx<'a> = FatalContext<'a, LogosLexer<'a, Tok>, Wrong>;

// A parser is a function over the input.
fn sum<'a>(inp: &mut Input<'a, Cx<'a>>) -> PResult<'a, u64, Cx<'a>> {
  let mut total = 0;
  loop {
    let number = inp.expect(Tok::Int)?;
    total += inp.text(&number).parse::<u64>().map_err(|_| Wrong)?;
    if inp.eat(Tok::Plus)?.is_none() {
      break;
    }
  }
  if !inp.is_end()? {
    return Err(Wrong.into());
  }
  Ok(total)
}

let total = Parser::new(sum).parse_str("1 + 2 + 39");
assert!(matches!(total, Ok(42)));

let unfinished = Parser::new(sum).parse_str("1 +");
assert!(unfinished.is_err());
```

`Parser` holds what a parse needs: the parser, the emitter, the limits and the allocator.
`parse` runs a parser with all of them at their defaults.

## What you get

- **No token vector.** The input lexes as the parser asks. What a look or a way back may ask for
  again stays in a `Memory` that you choose: none, a ring in place, or a window on the heap.
- **Deterministic choice.** A table of token kinds picks one parser. A table that does not fit its
  parsers does not compile. A miss names every kind that was wanted.
- **Explicit backtracking.** `attempt`, `try_attempt`, guards and savepoints. A way that is given up
  leaves no token taken and no diagnostic behind.
- **One grammar, any error policy.** The emitter is part of the context. `Fatal` ends at the first
  error. `Verbose` keeps each one with its labels. `Silent` drops them. Or write your own.
- **One report for each problem.** Each thing tokora can find wrong is its own type, and reaches your
  emitter through one method.
- **Stops are not errors.** A limit, a spent budget, a source that has to go on: the parse stops, and
  says why. Recovery does not recover from a stop.
- **Limits you set.** How many items a parse may read, how deep it may go, and whether the source is
  whole.
- **Your allocator.** The parse allocates from it, but for a lossless tree, which is `rowan`'s. A
  parse that gets no memory stops and says so.
- **Partial input.** A parse over a buffer that still grows waits instead of failing. A session
  parses it again as it grows.
- **Expressions.** Three drivers: over tokens, over your own channels, and a flat one that needs no
  recursion.
- **Lossless trees** (feature `rowan`) that hold the source byte for byte. A way that is given up
  takes its nodes with it.
- **`no_std`**, with or without an allocator.
- **Kits** that check a lexer, an emitter or a memory of your own.

## How a parse goes

A parser takes `&mut Input` and gives a `PResult`. It gives its value, an error of the grammar, or a
stop. `Input` has the calls a hand-written parser needs: `peek`, `eat`, `expect`, `next`,
`try_expect`, `skip_while`, `sync_to`, `look_ahead`. The combinators are made of the same calls.

A lexer is a function of the source, an offset and a state. It gives the next item from there. It
keeps nothing else, so a parse can go back to any place and read on. Implement `Lexer`, or give a
Logos enum to `LogosLexer`.

## Errors and recovery

A grammar says what its error type is, and which of tokora's problems it can be made of, by `From`.
The compiler asks for the ones the grammar can meet.

`recover` goes back to where a parser began and runs another one. `inplace_recover` goes on from
where it failed. `sync_to`, `sync_through`, `sync_balanced` and `skip_then_retry` pass over text up
to a place to go on from, without crossing an open bracket. `Verbose` notes each passed region once.

## Limits

```rust,ignore
let limits = Limits::DEFAULT.with_items(100_000).with_levels(64);
let out = Parser::new(document).with_limits(limits).parse_str(text);
```

The default has no budget of items. It allows 32 levels of nesting, in every build profile, since
the frames that recurse are yours. A parse that meets a limit stops with a `Halt` that names it.

## Modules

| Module | Holds |
| --- | --- |
| `input` | `Input`, guards and savepoints, limits, sessions over a source that grows. |
| `parse` | `ParseInput`, `TryParseInput`, `Parser` and the ways to run one. |
| `combinator` | Parsers made of others: sequence, choice, delimiters, recovery. |
| `repetition` | Lists: with separators, bounds and marks around them. |
| `lexer` | The `Lexer` contract, and `LogosLexer`. |
| `context` | A lexer, an error, an emitter, a memory and an allocator under one name. |
| `emitter` | `Emitter`, and `Fatal`, `Verbose`, `Silent`. |
| `problem` | What tokora can find wrong, one type for each. |
| `failure` | Errors and stops. |
| `memory` | Where lexed items stay. |
| `alloc` | Where a parse takes its memory from. |
| `pratt` | Expressions. Feature `pratt`. |
| `punct`, `keyword` | Punctuation marks, pairs and reserved words as types. |
| `cst` | Lossless trees. |
| `trace` | What a parse does, line by line. Feature `trace`. |
| `conformance` | Kits for your own lexer, emitter or memory. Feature `conformance`. |
| `fuzz` | The input under random programs. Feature `fuzz`. |

## Guide and examples

The [Tokora Guide](https://al8n.github.io/tokora/) is a book. It builds a small calculator from the
tokens up, and explains why the library has its shape.

| Program | Shows | Run |
| --- | --- | --- |
| [`calculator`](https://github.com/al8n/tokora/blob/main/tokora/examples/calculator.rs) | An expression over tokens | `cargo run -p tokora --example calculator --features logos` |
| [`s_expression`](https://github.com/al8n/tokora/blob/main/tokora/examples/s_expression.rs) | Recursive descent | `cargo run -p tokora --example s_expression --features logos` |
| [`json`](https://github.com/al8n/tokora/blob/main/tokora/examples/json.rs) | Borrowed values and choice | `cargo run -p tokora --example json --features logos` |
| [`c_expression`](https://github.com/al8n/tokora/blob/main/tokora/examples/c_expression.rs) | Expressions with postfix forms | `cargo run -p tokora --example c_expression --features logos` |

`calculator_cst`, `s_expression_cst`, `json_cst` and `c_expression_cst` build lossless trees of the
same languages. `expr_recovery` parses a broken text to its end. `tokens_first` lexes a text whole
and parses the list of its tokens. The trees need `--features logos,rowan`.

## Features

An integration feature is the crate's name and its version. The name alone picks the supported
version.

| Feature | Effect |
| --- | --- |
| `default` | `std` and `pratt`. |
| `std` | The standard library. |
| `alloc` | What needs an allocator, without `std`: `Verbose`, repetitions that collect into a `Vec`, savepoints. |
| `pratt` | Expressions with operators, by precedence. |
| `stacker` | Expressions that recurse move to a new piece of stack when the thread's runs short. Implies `std` and `pratt`. |
| `logos`, `logos_0_16` | `LogosLexer`, and the `tokora::logos` re-export. |
| `rowan`, `rowan_0_17` | Lossless trees over `rowan`. Implies `std`. **Read [what is known of `rowan`](#rowan-and-known-upstream-undefined-behaviour) first.** |
| `bytes`, `bytes_1` | `bytes::Bytes` as a source. |
| `bstr`, `bstr_1` | `bstr::BStr` as a source. |
| `hipstr`, `hipstr_0_8` | `HipStr` and `HipByt` as sources. |
| `packvec`, `packvec_0_2`, `packvec_0_3` | The vectors of `packvec` 0.2 (`packvec` / `packvec_0_2`) and 0.3 (`packvec_0_3`) as sources, and `VecMut` as a container. |
| `smallvec`, `smallvec_1` | `SmallVec` as a container, with `alloc` or `std`. |
| `heapless`, `heapless_0_9` | `heapless::Vec` and `Deque` as containers. |
| `tinyvec`, `tinyvec_1` | `ArrayVec` and `SliceVec` as containers, and `TinyVec` with `alloc`. |
| `trace` | `traced`, `trace::Tracer` and `Input::with_tracer`. Writes to stderr with `std`, or to a caller-supplied `Tracer` in any build. |
| `unstable-raw` | Checkpoints by hand: `save`, `restore`, `commit`. |
| `conformance` | The kits. Implies `alloc`. |
| `fuzz` | The random programs over the input. Implies `std`. |

### Lossless trees

A tree needs a lexer that gives trivia as tokens (`Token::SURFACES_TRIVIA`). Tokora re-exports
`rowan` as `tokora::rowan`, so implement `tokora::rowan::Language` without a `rowan` dependency of
your own: the tree types you name are the ones that `cst` is built over.

### `rowan` and known upstream undefined behaviour

`rowan` 0.17.0 has undefined behaviour that Miri finds in ordinary use: under Stacked Borrows while a
tree is built, under Tree Borrows while a `SyntaxNode` is dropped. The code is `rowan`'s; tokora's own
`cst` has no `unsafe`. For that reason tokora's Miri runs leave this feature out. Follow [#252](https://github.com/al8n/tokora/issues/252), and leave the feature off if
you cannot accept it.

## Platform support

The minimum Rust version is 1.100, for `core::alloc::Allocator`. Tokora builds without `std`, with
or without an allocator. Without one, a parse keeps four items in place and collects into containers
of a fixed size.

```toml
[dependencies]
tokora = { version = "0.14", default-features = false }                      # no allocator
tokora = { version = "0.14", default-features = false, features = ["alloc"] } # with one
```

`rowan` and `fuzz` need `std`. `conformance` needs `alloc`. `bytes` and `hipstr` need
atomic compare-and-swap, so they do not build for `thumbv6m-none-eabi`.

## Inspirations

Tokora takes inspiration from:

- [**winnow**](https://github.com/winnow-rs/winnow), for ergonomic parser API design
- [**chumsky**](https://github.com/zesterer/chumsky), for composable parser-combinator patterns
- [**logos**](https://github.com/maciejhirsz/logos), for high-performance lexing
- [**rowan**](https://github.com/rust-analyzer/rowan), for lossless syntax tree representation

## Development

```sh
cargo fmt --all --check
cargo test -p tokora --all-features
RUSTDOCFLAGS="-D warnings" cargo test -p tokora --all-features --doc
python3 tokora/tools/validate_docs.py --source
(cd tokora && mdbook build)
python3 tokora/tools/validate_docs.py --book target/book
```

This README is also the documentation of the crate's root, so its Rust blocks are doctests.

## License

`tokora` is under the terms of both the MIT license and the
Apache License (Version 2.0).

See the [Apache License, Version 2.0](https://github.com/al8n/tokora/blob/main/LICENSE-APACHE) and
the [MIT license](https://github.com/al8n/tokora/blob/main/LICENSE-MIT) text for details.

Copyright (c) 2026 Al Liu.

[Github-url]: https://github.com/al8n/tokora/
[CI-url]: https://github.com/al8n/tokora/actions/workflows/ci.yml
[doc-url]: https://docs.rs/tokora
[crates-url]: https://crates.io/crates/tokora
[codecov-url]: https://app.codecov.io/gh/al8n/tokora/
[discord]: https://discord.gg/FTuwh4d4N7
[tutorial-url]: https://al8n.github.io/tokora
