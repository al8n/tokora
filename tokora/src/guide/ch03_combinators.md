# 3. Composition

Chapter 2 composed parsers with ordinary function calls. That scales surprisingly far, but
three shapes recur in every grammar — *A then B*, *zero or more A*, *A separated by commas*
— and the combinator layer says them in one line. tokora has two kinds of parser:

- [`ParseInput`](crate::next::ParseInput) — a parser that must give a value or fail. Every
  `fn(&mut Input<'inp, C>) -> PResult<'inp, O, C>` is one.
- [`TryParseInput`](crate::next::TryParseInput) — a parser that may also **decline**: its
  [`ParseAttempt`](crate::next::ParseAttempt) is either `Accept(value)` or `Decline`, and a
  parser that declines has taken nothing. Declining elements are what let a repetition stop
  without looking far ahead.

A decline is an answer, and `Ok` carries it. An `Err` is a failure, and no combinator takes it for
a decline.

## Sequencing

[`then`](crate::next::ParseInput::then) keeps both outputs as a tuple;
[`ignore_then`](crate::next::ParseInput::ignore_then) and
[`then_ignore`](crate::next::ParseInput::then_ignore) keep one side;
[`map`](crate::next::ParseInput::map) transforms the output, and
[`spanned`](crate::next::ParseInput::spanned) / [`sliced`](crate::next::ParseInput::sliced) /
[`located`](crate::next::ParseInput::located) say where it came from: from the first token taken
to the last. A **delimited** shape is just sequencing with the brackets ignored —
`open.ignore_then(body).then_ignore(close)` — which is how the argument-list example below wraps
its comma list in parentheses. That is the lesson here; the combinator reference has it ready-made
as [`parens`](crate::next::combinator::parens) (with
[`braces`](crate::next::combinator::braces), [`brackets`](crate::next::combinator::brackets),
[`angles`](crate::next::combinator::angles) and the generic
[`delimited`](crate::next::combinator::delimited)).

## Repetition

[`repeated`](crate::next::TryParseInput::repeated) runs a `TryParseInput` element until it
declines, and `collect` gathers the values into any
[`Container`](crate::container::Container) (a `Vec` here; arrays and bounded containers
work too). If your element is a plain `ParseInput` and you would rather say when to stop,
[`repeated_while`](crate::next::ParseInput::repeated_while) takes a look ahead as its condition —
[`while_head`](crate::next::combinator::while_head) and
[`while_kind`](crate::next::combinator::while_kind) say the common ones ("go on while the next
token is like this", "… while its kind is that"). For "repeat until a closing token, and leave it
in place" there is [`list_until(until)`](crate::next::ParseInput::list_until): it collects into a
`Vec` and stops before the token that `until` says yes to, so the caller's next step still sees it.

A list takes its memory from where the [context](crate::next::Context) says: the heap of the program,
unless somebody names another [allocator](crate::next::alloc). A production over *any* context does not
know which, and the compiler refuses a plain `Vec` there. Calc wants the heap and nothing else, and says
so once, in its dialect:

```rust,ignore
trait Calc<'inp>:
  Context<'inp, Lexer = CalcLexer<'inp>, Error = CalcError, Alloc = DefaultAlloc> {}
```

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
# type CalcLexer<'a> = tokora::next::lexer::logos::LogosLexer<'a, Tok>;
# use tokora::{
#   error::{Unclosed, UnexpectedEot, UnexpectedToken},
#   next::{Context, Fatal, FatalContext, Input, PResult, alloc::DefaultAlloc},
# };
# #[derive(Debug, Clone, PartialEq)]
# enum CalcError { Lex, Unexpected, UnexpectedEnd }
# impl From<LexError> for CalcError { fn from(_: LexError) -> Self { CalcError::Lex } }
# impl<'a, T, K: Clone, S, G: ?Sized> From<UnexpectedToken<'a, T, K, S, G>> for CalcError {
#   fn from(_: UnexpectedToken<'a, T, K, S, G>) -> Self { CalcError::Unexpected }
# }
# impl<O, G: ?Sized, K: Clone + 'static> From<UnexpectedEot<O, G, K>> for CalcError {
#   fn from(_: UnexpectedEot<O, G, K>) -> Self { CalcError::UnexpectedEnd }
# }
# impl<D, S, G: ?Sized> From<Unclosed<D, S, G>> for CalcError {
#   fn from(_: Unclosed<D, S, G>) -> Self { CalcError::UnexpectedEnd }
# }
# trait Calc<'inp>: Context<'inp, Lexer = CalcLexer<'inp>, Error = CalcError, Alloc = DefaultAlloc> {}
# impl<'inp, C> Calc<'inp> for C where C: Context<'inp, Lexer = CalcLexer<'inp>, Error = CalcError, Alloc = DefaultAlloc> {}
# type Cx<'inp> = FatalContext<'inp, CalcLexer<'inp>, CalcError>;
use tokora::next::{ParseAttempt, ParseInput, TryParseInput, parse::parse};

/// A `let` binding as a *try*-shaped element: decline unless the next token is
/// `let`, and only then commit to the rest of the statement.
fn try_let<'inp, C: Calc<'inp>>(
  inp: &mut Input<'inp, C>,
) -> PResult<'inp, ParseAttempt<(&'inp str, i64)>, C> {
  // The decision: any other token stays where it is and we decline.
  if inp.try_expect(|t| matches!(t.data, Tok::Let))?.is_none() {
    return Ok(ParseAttempt::Decline);
  }
  // Committed from here on: a mistake is an error, not a decline.
  let Some(name) = inp.try_expect(|t| matches!(t.data, Tok::Ident))? else {
    return Err(CalcError::Unexpected.into());
  };
  let name = inp.text(&name.span);
  if inp.try_expect(|t| matches!(t.data, Tok::Assign))?.is_none() {
    return Err(CalcError::Unexpected.into());
  }
  let value = match inp.next()? {
    Some(tok) => match tok.data {
      Tok::Int(n) => n,
      _ => return Err(CalcError::Unexpected.into()),
    },
    None => return Err(CalcError::UnexpectedEnd.into()),
  };
  if inp.try_expect(|t| matches!(t.data, Tok::Semi))?.is_none() {
    return Err(CalcError::Unexpected.into());
  }
  Ok(ParseAttempt::Accept((name, value)))
}

/// Zero or more bindings: repeat the element until it declines, collect into a `Vec`.
fn parse_bindings<'inp, C: Calc<'inp>>(
  inp: &mut Input<'inp, C>,
) -> PResult<'inp, Vec<(&'inp str, i64)>, C> {
  try_let.repeated().collect().parse_input(inp)
}

let parse_all = |src| parse::<Cx<'_>, _>(parse_bindings::<Cx<'_>>, src);
let bindings = parse_all("let a = 1 ; let b = 2 ; let c = 3 ;").unwrap();
assert_eq!(bindings, [("a", 1), ("b", 2), ("c", 3)]);

// The element declines at the first token that is no `let`, so the repetition
// stops there — an empty source is zero bindings, not an error.
assert!(parse_all("").unwrap().is_empty());
```

## Separation — separators are typed punctuators

Comma-separated lists could be written by hand with `try_expect`, but separators are where edge
cases breed: a leading one, a trailing one, two in a row, a minimum and a maximum number of
elements. [`separated`](crate::next::TryParseInput::separated) — and its ready-made spellings like
`separated_by_comma` — puts the rules in one place. Two small impls tell tokora which of your
tokens is a separator, from the vocabulary in [`punct`](crate::punct):

- [`PunctuatorToken`](crate::token::PunctuatorToken) says which of your kinds *is* a comma
  (a semicolon, a parenthesis, …);
- `From<Comma<(), (), ()>>` for your kind type lets the zero-sized
  [`Comma`](crate::punct::Comma) name itself in diagnostics.

A list can be wrong in ways of its own, each a type, and your error has a `From` for each:
[`MissingSeparator`](crate::next::problem::MissingSeparator),
[`UnexpectedSeparator`](crate::next::problem::UnexpectedSeparator) and
[`MissingSyntax`](crate::error::MissingSyntax) (an element is missing). The builder's
rules (bounds on the number, leading and trailing separators) are methods on
[`Repetition`](crate::next::combinator::repetition::Repetition), and a rule asks for its `From`
only when you use it. There are also
[`separated_while`](crate::next::ParseInput::separated_while) for elements that cannot decline,
where you give the look that decides, and
[`separated1_by`](crate::next::ParseInput::separated1_by): one element or more, an optional
leading separator, no trailing one, collected into a `Vec`.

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
# type CalcLexer<'a> = tokora::next::lexer::logos::LogosLexer<'a, Tok>;
# use tokora::{
#   error::{Unclosed, UnexpectedEot, UnexpectedToken},
#   next::{Context, Fatal, FatalContext, Input, PResult, alloc::DefaultAlloc},
# };
# #[derive(Debug, Clone, PartialEq)]
# enum CalcError { Lex, Unexpected, UnexpectedEnd }
# impl From<LexError> for CalcError { fn from(_: LexError) -> Self { CalcError::Lex } }
# impl<'a, T, K: Clone, S, G: ?Sized> From<UnexpectedToken<'a, T, K, S, G>> for CalcError {
#   fn from(_: UnexpectedToken<'a, T, K, S, G>) -> Self { CalcError::Unexpected }
# }
# impl<O, G: ?Sized, K: Clone + 'static> From<UnexpectedEot<O, G, K>> for CalcError {
#   fn from(_: UnexpectedEot<O, G, K>) -> Self { CalcError::UnexpectedEnd }
# }
# impl<D, S, G: ?Sized> From<Unclosed<D, S, G>> for CalcError {
#   fn from(_: Unclosed<D, S, G>) -> Self { CalcError::UnexpectedEnd }
# }
# trait Calc<'inp>: Context<'inp, Lexer = CalcLexer<'inp>, Error = CalcError, Alloc = DefaultAlloc> {}
# impl<'inp, C> Calc<'inp> for C where C: Context<'inp, Lexer = CalcLexer<'inp>, Error = CalcError, Alloc = DefaultAlloc> {}
# type Cx<'inp> = FatalContext<'inp, CalcLexer<'inp>, CalcError>;
use tokora::{
  error::MissingSyntax,
  next::{
    ParseAttempt, ParseInput, TryParseInput,
    combinator::expect,
    parse::parse,
    problem::{MissingSeparator, UnexpectedSeparator},
  },
  punct::Comma,
  token::PunctuatorToken,
  utils::Expected,
};

// Which of `Tok`'s kinds is the comma.
impl PunctuatorToken<'_> for Tok {
  fn comma() -> Option<TokKind> {
    Some(TokKind::Comma)
  }
}
// And let the zero-sized `Comma` name itself as a kind.
impl From<Comma<(), (), ()>> for TokKind {
  fn from(_: Comma<(), (), ()>) -> Self {
    TokKind::Comma
  }
}

// What a list can find wrong.
impl<'a, K: Clone, O, At, G: ?Sized> From<MissingSeparator<'a, K, O, At, G>> for CalcError {
  fn from(_: MissingSeparator<'a, K, O, At, G>) -> Self {
    CalcError::Unexpected
  }
}
impl<'a, T, K: Clone, S, At, G: ?Sized> From<UnexpectedSeparator<'a, T, K, S, At, G>> for CalcError {
  fn from(_: UnexpectedSeparator<'a, T, K, S, At, G>) -> Self {
    CalcError::Unexpected
  }
}
impl<O, G: ?Sized> From<MissingSyntax<O, G>> for CalcError {
  fn from(_: MissingSyntax<O, G>) -> Self {
    CalcError::Unexpected
  }
}

/// A *try*-shaped integer element for the list.
fn try_int<'inp, C: Calc<'inp>>(
  inp: &mut Input<'inp, C>,
) -> PResult<'inp, ParseAttempt<i64>, C> {
  Ok(match inp.try_expect(|t| matches!(t.data, Tok::Int(_)))? {
    Some(tok) => match tok.data {
      Tok::Int(n) => ParseAttempt::Accept(n),
      _ => unreachable!("the test admits only integers"),
    },
    None => ParseAttempt::Decline,
  })
}

/// `( int , int , … )` — a delimited, comma-separated list: sequencing for the
/// parentheses, `separated_by_comma` for the elements.
fn parse_args<'inp, C: Calc<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, Vec<i64>, C> {
  expect(|t: &Tok| {
    if matches!(t, Tok::LParen) {
      Ok(())
    } else {
      Err(Expected::one(TokKind::LParen))
    }
  })
  .ignore_then(try_int.separated_by_comma().collect())
  .then_ignore(expect(|t: &Tok| {
    if matches!(t, Tok::RParen) {
      Ok(())
    } else {
      Err(Expected::one(TokKind::RParen))
    }
  }))
  .parse_input(inp)
}

let args = |src| parse::<Cx<'_>, _>(parse_args::<Cx<'_>>, src);
assert_eq!(args("( 1 , 2 , 3 )").unwrap(), [1, 2, 3]);

// No element: the element declines at `)`, the list is empty, the `)` matches.
assert!(args("( )").unwrap().is_empty());

// Two separators in a row are an error, not a wrong list.
assert!(args("( 1 , , 2 )").is_err());
```

Calc now has its `print 1 , 2 ;` argument shape and statement lists. What it does *not*
have yet is a way to choose **which** statement parser to run based on the next token —
that is dispatch. Next: [chapter 4](super::ch04_dispatch).
