//! Today's `probe_close_no_rescan` tests over the next layer: a delimited list lexes its closing mark
//! once, whatever the memory, copies no token that it looked at and passed, and pays for no item
//! twice where the closing mark is missing.

use std::{cell::Cell, rc::Rc};

use tokora::{
  punct::{CloseParen, Comma, OpenParen},
  state::State,
};

use crate::support::*;

/// Counts how often `)` is lexed. The count is shared with every copy of the state.
#[derive(Debug, Clone, Default)]
struct CloserScans(Rc<Cell<usize>>);

impl State for CloserScans {
  type Error = ();

  fn check(&self) -> Result<(), ()> {
    Ok(())
  }
}

#[derive(Debug, PartialEq, Logos)]
#[logos(crate = logos, extras = CloserScans, skip r"[ \t\r\n]+")]
enum PcTok {
  #[token("(")]
  Open,
  #[token(")", |lex| lex.extras.0.set(lex.extras.0.get() + 1))]
  Close,
  #[token(",")]
  Comma,
  #[regex(r"[a-z]+")]
  Word,
}

thread_local! {
  /// One for each copy of a token on this thread.
  static TOKEN_CLONES: Cell<usize> = const { Cell::new(0) };
}

impl Clone for PcTok {
  fn clone(&self) -> Self {
    TOKEN_CLONES.with(|c| c.set(c.get() + 1));
    match self {
      PcTok::Open => PcTok::Open,
      PcTok::Close => PcTok::Close,
      PcTok::Comma => PcTok::Comma,
      PcTok::Word => PcTok::Word,
    }
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum PcKind {
  Open,
  Close,
  Comma,
  Word,
}

impl core::fmt::Display for PcKind {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    write!(f, "{self:?}")
  }
}

impl TokenT<'_> for PcTok {
  type Kind = PcKind;
  type Error = ();

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::Unbounded;

  fn kind(&self) -> PcKind {
    match self {
      PcTok::Open => PcKind::Open,
      PcTok::Close => PcKind::Close,
      PcTok::Comma => PcKind::Comma,
      PcTok::Word => PcKind::Word,
    }
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

impl From<OpenParen> for PcKind {
  fn from(_: OpenParen) -> Self {
    PcKind::Open
  }
}

impl From<CloseParen> for PcKind {
  fn from(_: CloseParen) -> Self {
    PcKind::Close
  }
}

impl From<Comma> for PcKind {
  fn from(_: Comma) -> Self {
    PcKind::Comma
  }
}

type Lex<'a> = LogosLexer<'a, PcTok>;

type NoMemory<'a> = ParserContext<'a, Lex<'a>, (), Fatal, (), DefaultAlloc, ()>;
type OneSlot<'a> =
  ParserContext<'a, Lex<'a>, (), Fatal, (), DefaultAlloc, Ring<Slot<'a, Lex<'a>>, 1>>;
type Wide<'a> = ParserContext<'a, Lex<'a>, (), Fatal, (), DefaultAlloc, Ring<Slot<'a, Lex<'a>>, 8>>;
type Default_<'a> = FatalContext<'a, Lex<'a>, ()>;

trait Words<'inp>:
  Context<'inp, Lexer = Lex<'inp>, Error = (), Lang = (), Alloc = DefaultAlloc>
{
}

impl<'inp, C> Words<'inp> for C where
  C: Context<'inp, Lexer = Lex<'inp>, Error = (), Lang = (), Alloc = DefaultAlloc>
{
}

fn try_word<'inp, C: Words<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, ParseAttempt<()>, C> {
  inp
    .try_expect(|t| matches!(t.data(), PcTok::Word))
    .map(|opt| match opt {
      None => ParseAttempt::Decline,
      Some(_) => ParseAttempt::Accept(()),
    })
}

fn parse_word<'inp, C: Words<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, (), C> {
  match inp.next()? {
    Some(t) if matches!(t.data(), PcTok::Word) => Ok(()),
    _ => Err(Failure::Error(())),
  }
}

fn decide_word<'inp, C: Words<'inp>>(ahead: &mut Ahead<'_, 'inp, C>) -> PResult<'inp, Action, C> {
  Ok(if ahead.next()? == Some(PcKind::Word) {
    Action::Continue
  } else {
    Action::Stop
  })
}

fn repeated<'inp, C: Words<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, usize, C> {
  let mut list = try_word
    .repeated()
    .delimited_by_parens()
    .collect::<Vec<_>>();
  Ok(list.parse_input(inp)?.len())
}

fn repeated_while<'inp, C: Words<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, usize, C> {
  let mut list = parse_word
    .repeated_while(decide_word)
    .delimited_by_parens()
    .collect::<Vec<_>>();
  Ok(list.parse_input(inp)?.len())
}

fn separated<'inp, C: Words<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, usize, C> {
  let mut list = try_word
    .separated_by_comma()
    .allow_trailing()
    .delimited_by_parens()
    .collect::<Vec<_>>();
  Ok(list.parse_input(inp)?.len())
}

/// Parses `src` in `C`, and says how often the closing mark was lexed.
macro_rules! closer_lexes {
  ($context:ty, $parser:ident, $src:expr) => {{
    let state = CloserScans::default();
    let count = state.0.clone();
    let mut inp = Input::<$context>::with($src, state, Fatal, Limits::DEFAULT);
    assert!($parser(&mut inp).is_ok(), "{} parses", $src);
    count.get()
  }};
}

#[test]
fn repeated_no_cache_lexes_the_closer_once() {
  assert_eq!(closer_lexes!(NoMemory<'_>, repeated, "(a)"), 1);
}

#[test]
fn repeated_default_cache_lexes_the_closer_once() {
  assert_eq!(closer_lexes!(Default_<'_>, repeated, "(a)"), 1);
}

#[test]
fn repeated_while_no_cache_lexes_the_closer_once() {
  assert_eq!(closer_lexes!(NoMemory<'_>, repeated_while, "(a)"), 1);
}

#[test]
fn repeated_while_default_cache_lexes_the_closer_once() {
  assert_eq!(closer_lexes!(Default_<'_>, repeated_while, "(a)"), 1);
}

/// Today's reached the closing mark behind an element that took a word and declined, which a parser
/// that may decline must not do. A trailing separator reaches it the same way.
#[test]
fn separated_no_cache_lexes_the_closer_once_via_the_epilogue() {
  assert_eq!(closer_lexes!(NoMemory<'_>, separated, "(a)"), 1);
  assert_eq!(closer_lexes!(NoMemory<'_>, separated, "(a,)"), 1);
}

#[test]
fn separated_one_slot_cache_lexes_the_closer_once_via_the_epilogue() {
  assert_eq!(closer_lexes!(OneSlot<'_>, separated, "(a)"), 1);
  assert_eq!(closer_lexes!(OneSlot<'_>, separated, "(a,)"), 1);
}

#[test]
fn separated_wide_cache_lexes_the_closer_once_via_the_epilogue() {
  assert_eq!(closer_lexes!(Wide<'_>, separated, "(a)"), 1);
  assert_eq!(closer_lexes!(Wide<'_>, separated, "(a,)"), 1);
}

#[test]
fn separated_default_cache_lexes_the_closer_once_via_the_epilogue() {
  assert_eq!(closer_lexes!(Default_<'_>, separated, "(a)"), 1);
  assert_eq!(closer_lexes!(Default_<'_>, separated, "(a,)"), 1);
}

#[test]
fn a_delimited_while_list_clones_no_token_for_an_element() {
  fn clones_over(src: &str, elements: usize) -> usize {
    let mut inp = Input::<Default_<'_>>::new(src, Fatal);
    TOKEN_CLONES.with(|c| c.set(0));
    assert_eq!(repeated_while(&mut inp), Ok(elements), "{src:?} parses");
    TOKEN_CLONES.with(Cell::get)
  }
  assert_eq!(
    clones_over("(a a a a a a a a)", 8),
    clones_over("(a a a a)", 4),
    "four more elements copied more tokens"
  );
}

/// `(a a ,` is four items, and four are allowed. With no memory the `,` that stands where the
/// closing mark is wanted is read once, and told once.
#[test]
fn a_close_miss_under_no_cache_spends_no_item_twice() {
  type Kept<'a> = ParserContext<'a, Lex<'a>, (), Verbose<()>, (), DefaultAlloc, ()>;
  let limits = Limits {
    items: 4,
    ..Limits::DEFAULT
  };
  let mut inp = Input::<Kept<'_>>::with("(a a ,", CloserScans::default(), Verbose::new(), limits);
  assert_eq!(
    repeated_while(&mut inp),
    Ok(2),
    "the two words are collected"
  );
  assert_eq!(inp.spent(), 4);
  assert_eq!(inp.refused_items(), 0);
  assert_eq!(inp.emitter().errors().count(), 1, "the miss is told once");
}
