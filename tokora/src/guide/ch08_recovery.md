# 8. Recovery

Chapter 7's parser collects many errors, but it resynchronises by scanning to the next `;` and
that is not good enough. Consider a broken `let` whose garbage *contains* a semicolon:

```text
let = ( 2 ; 3 ) ;
```

A bracket-blind skip stops at the `;` inside the parentheses, resumes at `3 ) ;` — which is
not a statement either — and reports a *second* error that exists only because the first
recovery landed badly. That is a cascade, and it is why a compiler that reports twenty errors
for one typo is worse than useless.

## `sync_balanced`: the skip that can count

[`sync_balanced`](crate::next::Input::sync_balanced) passes over tokens up to a sync point **at
nesting depth zero**. You give it two things:

- a **classifier** — which token kinds open and close a pair. Any
  `FnMut(&Kind) -> Balance<P>` is one, through the blanket
  [`DelimClass`](crate::input::DelimClass) impl;
  [`Balance`](crate::input::Balance) is `Open(pair)`, `Close(pair)`, or `Neutral`.
- a **sync predicate** — what you want to land on. It is asked **only at depth zero**, so
  garbage that contains balanced pairs passes straight over any sync tokens buried inside them.

It answers `Ok(hole)` with the region it passed over — a [`Hole`](crate::input::Hole):
[`span()`](crate::input::Hole::span) and [`skipped()`](crate::input::Hole::skipped), the token
count — and stops *before* the sync token, leaving it for the parse that goes on. If the source
ends first, it answers `Err` with a [`Missed`](crate::next::input::Missed), which says how far it
searched, and it takes nothing.

Two properties are worth naming because they are what make it safe. Depth counting is
**token-level**: a composite token (a block string, a raw literal) is one token whose lexer
already swallowed any brackets inside it, so nothing *within* a token can move the depth. And
it is **pair-blind**: a closer closes the innermost open pair whatever its identity, because
inside garbage the mismatched pairs are part of what is being thrown away.

## One hole, one diagnostic

A skip does not report the tokens it dropped one by one — that would be the cascade again, in a
different costume. A sync that passed over at least one token tells the emitter about the whole
region **once**, through [`skipped`](crate::next::Emitter::skipped) (which does nothing unless an
emitter says otherwise; [`Verbose`](crate::next::Verbose) records it, and you read it back with
[`skipped()`](crate::next::Verbose::skipped) or among
[`diagnostics()`](crate::next::Verbose::diagnostics)). A sync that finds nothing tells nothing and
leaves no trace: **no diagnostic for a failed hole**.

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
# #[derive(Debug, Clone, PartialEq)]
# enum CalcError { Lex, Unexpected, UnexpectedEnd }
# use tokora::{
#   error::{Unclosed, UnexpectedEot, UnexpectedToken},
#   next::{Context, Fatal, FatalContext, Input, PResult},
# };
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
# trait Calc<'inp>: Context<'inp, Lexer = CalcLexer<'inp>, Error = CalcError> {}
# impl<'inp, C> Calc<'inp> for C where C: Context<'inp, Lexer = CalcLexer<'inp>, Error = CalcError> {}
# type Cx<'inp> = FatalContext<'inp, CalcLexer<'inp>, CalcError>;
use tokora::next::Failure;
use tokora::{
  input::{Balance, DelimClass},
  next::{Limits, ParserContext, Verbose, parse::parse_with},
};

#[derive(Debug, Clone, PartialEq)]
enum Stmt<'a> {
  Let(&'a str, i64),
  Print(i64),
}

# fn expect_int<'inp, C: Calc<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, i64, C> {
#   match inp.next()? {
#     Some(tok) => match tok.data {
#       Tok::Int(n) => Ok(n),
#       _ => Err(CalcError::Unexpected.into()),
#     },
#     None => Err(CalcError::UnexpectedEnd.into()),
#   }
# }
# fn parse_let<'inp, C: Calc<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, Stmt<'inp>, C> {
#   let Some(name) = inp.try_expect(|t| matches!(t.data, Tok::Ident))? else {
#     return Err(CalcError::Unexpected.into());
#   };
#   let name = inp.text(&name.span);
#   if inp.try_expect(|t| matches!(t.data, Tok::Assign))?.is_none() {
#     return Err(CalcError::Unexpected.into());
#   }
#   let value = expect_int(inp)?;
#   if inp.try_expect(|t| matches!(t.data, Tok::Semi))?.is_none() {
#     return Err(CalcError::Unexpected.into());
#   }
#   Ok(Stmt::Let(name, value))
# }
# fn parse_print<'inp, C: Calc<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, Stmt<'inp>, C> {
#   let value = expect_int(inp)?;
#   if inp.try_expect(|t| matches!(t.data, Tok::Semi))?.is_none() {
#     return Err(CalcError::Unexpected.into());
#   }
#   Ok(Stmt::Print(value))
# }
// (Hidden: `parse_let` and `parse_print` — chapter 4's branch parsers, with the head
//  keyword already consumed. Both simply return `Err` when they do not fit.)

/// The classifier: Calc's only pair is the parenthesis. A named `fn` (not a closure), so the
/// higher-ranked `FnMut(&Kind)` bound the blanket `DelimClass` impl wants is satisfied for
/// free.
fn parens(kind: &TokKind) -> Balance<()> {
  match kind {
    TokKind::LParen => Balance::Open(()),
    TokKind::RParen => Balance::Close(()),
    _ => Balance::Neutral,
  }
}

/// A deliberately bracket-blind classifier, so the two can be compared side by side.
fn flat(_kind: &TokKind) -> Balance<()> {
  Balance::Neutral
}

/// Parse statements; on a bad one, report it and skip to the next depth-0 `;`. Returns the
/// statements it salvaged and the size of each hole it punched.
fn recover_program<'inp, C: Calc<'inp>, D>(
  inp: &mut Input<'inp, C>,
  classifier: D,
) -> PResult<'inp, (Vec<Stmt<'inp>>, Vec<usize>), C>
where
  D: DelimClass<TokKind> + Copy,
{
  let mut stmts = Vec::new();
  let mut holes = Vec::new();
  while let Some(head) = inp.next()? {
    let at = head.span;
    let parsed = match head.data {
      Tok::Let => parse_let(inp),
      Tok::Print => parse_print(inp),
      _ => Err(CalcError::Unexpected.into()),
    };
    match parsed {
      Ok(stmt) => stmts.push(stmt),
      // A stop is no mistake in the text: it is handed on.
      Err(stop @ Failure::Halt(_)) => return Err(stop),
      Err(Failure::Error(_)) => {
        inp.emit(at, CalcError::Unexpected)?;
        // The skip. `pred` is only consulted at depth zero, so a `;` inside `( … )` is
        // skipped over rather than mistaken for the end of the statement.
        if let Ok(hole) = inp.sync_balanced(classifier, |t| matches!(t.data, Tok::Semi))? {
          holes.push(hole.skipped());
        }
        // The sync stops *before* the `;`. Eat it, so the next statement starts clean.
        let _ = inp.try_expect(|t| matches!(t.data, Tok::Semi))?;
      }
    }
  }
  Ok((stmts, holes))
}

# type Salvage<'inp> = (Vec<Stmt<'inp>>, Vec<usize>);
# fn program_nested<'inp, C: Calc<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, Salvage<'inp>, C> {
#   recover_program(inp, parens)
# }
# fn program_flat<'inp, C: Calc<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, Salvage<'inp>, C> {
#   recover_program(inp, flat)
# }
// (Hidden: `program_nested` and `program_flat`, one-line wrappers that pin the classifier.)

// The middle statement is broken, and its garbage contains a semicolon.
const SRC: &str = "print 1 ; let = ( 2 ; 3 ) ; print 4 ;";

// ── Nesting-aware: one mistake, one hole, one error. ──
type Collecting<'inp> = ParserContext<'inp, CalcLexer<'inp>, CalcError, Verbose<CalcError>>;
let (out, emitter) =
  parse_with::<Collecting<'_>, _>(program_nested, SRC, (), Verbose::new(), Limits::DEFAULT);
let (stmts, holes) = out.unwrap();

assert_eq!(stmts, [Stmt::Print(1), Stmt::Print(4)]);
// `= ( 2 ; 3 )` — seven tokens minus the `;` we stop before: the inner `;` was *inside*
// the parentheses, at depth 1, so the predicate never even saw it.
assert_eq!(holes, [6]);
assert_eq!(emitter.errors().count(), 1);
// The skip reported itself, once, without being asked.
assert_eq!(emitter.skipped().count(), 1);

// ── Bracket-blind: the same code with a classifier that counts nothing. ──
let (out, emitter) =
  parse_with::<Collecting<'_>, _>(program_flat, SRC, (), Verbose::new(), Limits::DEFAULT);
let (stmts, holes) = out.unwrap();

assert_eq!(stmts, [Stmt::Print(1), Stmt::Print(4)]);
// The cascade, measured: the first skip stopped at the `;` *inside* the parentheses and
// resumed at `3 ) ;`, which is not a statement either — so a second error and a second
// hole were invented by the recovery itself.
assert_eq!(holes, [3, 1]);
assert_eq!(emitter.errors().count(), 2);
assert_eq!(emitter.skipped().count(), 2);
```

## `skip_then_retry`: recovery as a combinator

Writing the loop by hand is fine, but the common shape — *try the parser; if it fails, pass on to
a sync point and try again* — is [`skip_then_retry`](crate::next::ParseInput::skip_then_retry). It
takes the same classifier and predicate, and it carries two things that a loop written by hand
usually forgets. **It goes forward**: when the parser fails at the sync token, that token is passed
too, so the loop ends, with a statement or with the last error. **It stays linear**: a parser that
fails far behind its beginning would read the rest of the text once from each place in it, so all
tries together may read
[so many items](crate::next::combinator::RETRY_READS_PER_TOKEN) for each token that was passed over,
and [so many](crate::next::combinator::RETRY_READS_AT_FIRST) besides. Where they have, a place is
passed over untried.

Note that the sync predicate here is *where a statement may begin*, not `;`. Sync to what you are
about to try again.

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
# #[derive(Debug, Clone, PartialEq)]
# enum CalcError { Lex, Unexpected, UnexpectedEnd }
# use tokora::{
#   error::{Unclosed, UnexpectedEot, UnexpectedToken},
#   next::{Context, Fatal, FatalContext, Input, PResult},
# };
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
# trait Calc<'inp>: Context<'inp, Lexer = CalcLexer<'inp>, Error = CalcError> {}
# impl<'inp, C> Calc<'inp> for C where C: Context<'inp, Lexer = CalcLexer<'inp>, Error = CalcError> {}
# type Cx<'inp> = FatalContext<'inp, CalcLexer<'inp>, CalcError>;
use tokora::{
  input::Balance,
  next::{Limits, ParseInput, ParserContext, Verbose, parse::parse_with},
};

# #[derive(Debug, Clone, PartialEq)]
# enum Stmt<'a> {
#   Let(&'a str, i64),
#   Print(i64),
# }
# fn expect_int<'inp, C: Calc<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, i64, C> {
#   match inp.next()? {
#     Some(tok) => match tok.data {
#       Tok::Int(n) => Ok(n),
#       _ => Err(CalcError::Unexpected.into()),
#     },
#     None => Err(CalcError::UnexpectedEnd.into()),
#   }
# }
# fn parse_let<'inp, C: Calc<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, Stmt<'inp>, C> {
#   let Some(name) = inp.try_expect(|t| matches!(t.data, Tok::Ident))? else {
#     return Err(CalcError::Unexpected.into());
#   };
#   let name = inp.text(&name.span);
#   if inp.try_expect(|t| matches!(t.data, Tok::Assign))?.is_none() {
#     return Err(CalcError::Unexpected.into());
#   }
#   let value = expect_int(inp)?;
#   if inp.try_expect(|t| matches!(t.data, Tok::Semi))?.is_none() {
#     return Err(CalcError::Unexpected.into());
#   }
#   Ok(Stmt::Let(name, value))
# }
# fn parse_print<'inp, C: Calc<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, Stmt<'inp>, C> {
#   let value = expect_int(inp)?;
#   if inp.try_expect(|t| matches!(t.data, Tok::Semi))?.is_none() {
#     return Err(CalcError::Unexpected.into());
#   }
#   Ok(Stmt::Print(value))
# }
# fn parens(kind: &TokKind) -> Balance<()> {
#   match kind {
#     TokKind::LParen => Balance::Open(()),
#     TokKind::RParen => Balance::Close(()),
#     _ => Balance::Neutral,
#   }
# }
# fn parse_stmt<'inp, C: Calc<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, Stmt<'inp>, C> {
#   match inp.next()?.map(|t| t.data) {
#     Some(Tok::Let) => parse_let(inp),
#     Some(Tok::Print) => parse_print(inp),
#     _ => Err(CalcError::Unexpected.into()),
#   }
# }
// (Hidden: `Stmt`, `parse_stmt` — a statement or an error — and the `parens` classifier from
//  above.)

/// The whole recovery policy, as one wrapper.
fn recovered_stmt<'inp, C: Calc<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, Stmt<'inp>, C> {
  parse_stmt
    .skip_then_retry(parens, |t| matches!(t.data, Tok::Let | Tok::Print))
    .parse_input(inp)
}

// A parenthesised lump of garbage — containing a `let` and a `;` that a blind skip would
// have fallen for — followed by the real statement.
type Collecting<'inp> = ParserContext<'inp, CalcLexer<'inp>, CalcError, Verbose<CalcError>>;
let (stmt, emitter) = parse_with::<Collecting<'_>, _>(
  recovered_stmt,
  "( let y = 9 ; ) let x = 1 ;",
  (),
  Verbose::new(),
  Limits::DEFAULT,
);
let stmt = stmt.unwrap();

assert_eq!(stmt, Stmt::Let("x", 1));
// One hole, seven tokens: the entire `( … )` lump. The `let` *inside* it sat at depth 1,
// so it was never a candidate sync point.
let holes: Vec<usize> = emitter.skipped().map(|(_, tokens)| tokens).collect();
assert_eq!(holes, [7]);
```

## Recovery *inside* an expression

Everything above recovers **between** constructs: a statement fails, the driver passes on to the
next sync point, and the statement loop goes on. An expression cannot be recovered that way. There
is no sync point inside `1 + `, and passing on to one would throw away the operand the user is
about to type.

The Pratt driver's answer is the rust-analyzer one: report the missing operand, hand the driver an
*error node* as the operand, and let the fold and the loop go on over it. It works because an
[`Operand`](crate::next::pratt::PrattLHS::Operand) — unlike a
[`Prefix`](crate::next::pratt::PrattLHS::Prefix) — does not have to take what it names, so an
operand of **zero width** is legal. The full argument, the recovery-set rule that keeps such a
parse ending, and how the two kinds of recovery meet at an
[`inplace_recover`](crate::next::ParseInput::inplace_recover) are in
[chapter 5](super::ch05_pratt); the worked grammar is
[`examples/expr_recovery.rs`](https://github.com/al8n/tokora/blob/main/tokora/examples/expr_recovery.rs).

## The law, once more

Recovery takes errors. A stop — [`Failure::Halt`](crate::next::Failure) — is not an error: a
budget, a refused level, a lexer's limit, and above all a source that may still go on. Passing over
input to get beyond the end of what has arrived would throw away bytes that are still to come.
[`recover`](crate::next::ParseInput::recover),
[`inplace_recover`](crate::next::ParseInput::inplace_recover) and
[`skip_then_retry`](crate::next::ParseInput::skip_then_retry) hand a stop on untouched, and so
does a loop of your own that matches on the two, as `recover_program` above does. Recovery is for
the malformed, never for the unfinished.

That guarantee is what makes the next chapter safe to build.
Next: [chapter 9](super::ch09_streaming).
