//! Which emitters may hear the start of a source more than once.

#[cfg(doc)]
#[cfg(any(feature = "std", feature = "alloc"))]
use super::Verbose;
#[cfg(doc)]
use super::{Fatal, Silent};
#[cfg(doc)]
#[cfg(feature = "rowan_0_17")]
use crate::input::PartialSession;

/// Marks an [`Emitter`](crate::Emitter) that may be told the start of one source more than once.
///
/// [`PartialSession`](crate::input::PartialSession) drives every attempt from the base again, so an
/// emitter that outlives an attempt (a `&mut` to a collector) hears the replayed prefix once for
/// each attempt. This marker states that such a repeat is harmless: at worst the same diagnostic
/// is there twice.
///
/// It is **not** harmless for an emitter that builds something out of what it is told. The
/// recording CST `Sink` would hold the prefix's tokens and nodes twice, and a tree of them can
/// look like the tree of one legal parse. So `Sink` is deliberately **not** an implementor, and a
/// session refuses it at compile time.
#[cfg_attr(
  feature = "rowan_0_17",
  doc = " [`PartialSession::parse_lossless`] and [`PartialSession::parse_lossless_in`] take a fresh [`Sink`](crate::cst::Sink) for each attempt instead."
)]
#[cfg_attr(
  not(feature = "rowan_0_17"),
  doc = " `PartialSession::parse_lossless` and `PartialSession::parse_lossless_in` take a fresh `Sink` for each attempt instead."
)]
///
#[cfg_attr(
  feature = "rowan_0_17",
  doc = "```rust,compile_fail,E0277\n\
use tokora::{\n\
  Aside, Fatal, Input, Lexer, PResult, Scan, ScanLookahead, SimpleSpan, Token,\n\
  cst::{CstProfile, KindValidator, LosslessContext, Sink},\n\
  input::{Budget, PartialSession},\n\
};\n\
\n\
#[derive(Debug, Clone, Copy, PartialEq, Eq)]\n\
struct Tok;\n\
impl Token<'_> for Tok {\n\
  type Kind = u8;\n\
  type Error = ();\n\
  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;\n\
  const SURFACES_TRIVIA: bool = true;\n\
  fn kind(&self) -> u8 { 0 }\n\
  fn is_trivia(&self) -> bool { false }\n\
}\n\
struct Lex;\n\
impl<'inp> Lexer<'inp> for Lex {\n\
  type Offset = usize;\n\
  type Source = str;\n\
  type Token = Tok;\n\
  type State = ();\n\
  type Scratch = ();\n\
  type Span = SimpleSpan;\n\
  fn scan(src: &'inp str, at: usize, (): &mut (), _: &mut Aside<Tok, ()>, (): &mut ()) -> Scan<u8> {\n\
    if at < src.len() { Scan::Token { kind: 0, start: at, end: at + 1 } } else { Scan::End { at } }\n\
  }\n\
  fn token(_: u8, _: &'inp str) -> Tok { Tok }\n\
}\n\
\n\
type Cx<'inp> = LosslessContext<'inp, Lex, (), Fatal>;\n\
let profile = CstProfile::new(|_: u8, _| 0, KindValidator::new(|k| k <= 2), 1, 2);\n\
let sink = Sink::new(Fatal, profile);\n\
let mut session = PartialSession::new((), Budget::Unbounded);\n\
let _ = session.parse::<Cx<'_>, _>(\"a\", true, sink, |_: &mut Input<'_, Cx<'_>>| -> PResult<'_, (), Cx<'_>> { Ok(()) });\n\
```"
)]
///
/// The type system cannot check the promise. Implement it for your own emitter if a repeated
/// prefix does no harm to what it holds.
///
/// # Implementors
///
#[cfg_attr(
  any(feature = "std", feature = "alloc"),
  doc = " [`Verbose`], [`Fatal`], [`Silent`],"
)]
#[cfg_attr(
  not(any(feature = "std", feature = "alloc")),
  doc = " `Verbose`, [`Fatal`], [`Silent`],"
)]
/// [`Ignored`](crate::utils::Ignored), and `&mut U` where `U` is one.
pub trait ReplaySafeEmitter {}
