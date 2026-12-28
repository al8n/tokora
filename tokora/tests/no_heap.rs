#![cfg(all(feature = "std", feature = "pratt"))]

//! A parse takes its memory where its context says, and nothing from the heap of the program.
//!
//! Every call to the heap on this thread is counted. The grammar below goes back, looks ahead,
//! collects lists, folds from the right, keeps many operators pending, recovers, and tells errors in
//! named parts, over an arena. It runs with every size of the arena: either there is the whole answer,
//! or the parse stops with `Halt::Memory`. Nothing else happens, and the heap is never asked.
//!
//! It counts through a global allocator, so it is a test binary of its own. Without `trace` the
//! existing tests run as written; with `trace` a dedicated test attaches a stack-buffered `Tracer`
//! and proves tracing itself asks nothing of the heap either.

use core::{
  alloc::{AllocError, Allocator, Layout},
  cell::{Cell, UnsafeCell},
  fmt,
  mem::MaybeUninit,
  ptr::NonNull,
};
use std::alloc::{GlobalAlloc, System};

use tokora::{
  Aside, Context, Failure, Fatal, Halt, Input, Lexer, PResult, ParseAttempt, ParseInput,
  ParserContext, Parts, Scan, ScanLookahead, SimpleSpan, Token, TryParseInput, Verbose,
  alloc::NewIn,
  combinator::{braces, just, labelled, parens, until},
  error::{MissingSyntax, NonAssociativeChain, Unclosed, UnexpectedEnd, UnexpectedToken},
  pratt::{PrattInfix, PrattLHS, PrattRHS, PrattTable, Precedenced, Spelled, flat},
  problem::{MissingSeparator, UnexpectedSeparator},
  punct::{CloseBrace, CloseParen, Comma, OpenBrace, OpenParen},
  token::PrattToken,
};
#[cfg(not(feature = "trace"))]
use tokora::{
  alloc::{DefaultAlloc, NoHeap},
  parse::parse_in,
};

// ── the heap of the program, counted ──

thread_local! {
  static CALLS: Cell<u64> = const { Cell::new(0) };
}

struct Counting;

fn count() {
  // While the thread's locals are made or dropped there is nothing to count with.
  let _ = CALLS.try_with(|calls| calls.set(calls.get() + 1));
}

// SAFETY: everything is the system's.
unsafe impl GlobalAlloc for Counting {
  unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
    count();
    // SAFETY: the caller's promise.
    unsafe { System.alloc(layout) }
  }

  unsafe fn realloc(&self, piece: *mut u8, layout: Layout, size: usize) -> *mut u8 {
    count();
    // SAFETY: the caller's promise.
    unsafe { System.realloc(piece, layout, size) }
  }

  unsafe fn dealloc(&self, piece: *mut u8, layout: Layout) {
    // SAFETY: the caller's promise.
    unsafe { System.dealloc(piece, layout) }
  }
}

#[global_allocator]
static HEAP: Counting = Counting;

/// What `f` gives, and how often it asked the heap.
fn asks<T>(f: impl FnOnce() -> T) -> (T, u64) {
  let before = CALLS.with(Cell::get);
  let out = f();
  (out, CALLS.with(Cell::get) - before)
}

// ── an arena ──

const ARENA: usize = 1 << 16;

/// A block that is given out piece by piece, and is whole again when it is reset.
struct Arena {
  block: UnsafeCell<MaybeUninit<[u128; ARENA / 16]>>,
  used: Cell<usize>,
  size: Cell<usize>,
}

impl Arena {
  fn new() -> Box<Self> {
    Box::new(Self {
      block: UnsafeCell::new(MaybeUninit::uninit()),
      used: Cell::new(0),
      size: Cell::new(ARENA),
    })
  }

  /// All of it is free again, and `size` bytes may be used.
  fn reset(&mut self, size: usize) {
    self.used.set(0);
    self.size.set(size.min(ARENA));
  }
}

// SAFETY: no two pieces overlap, and all are there for as long as the arena is lent. It is reset only
// when it is not.
unsafe impl Allocator for &Arena {
  fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
    let start = self.used.get().next_multiple_of(layout.align());
    let end = start + layout.size();
    if end > self.size.get() || layout.align() > 16 {
      return Err(AllocError);
    }
    self.used.set(end);
    let block = NonNull::new(self.block.get().cast::<u8>()).ok_or(AllocError)?;
    // SAFETY: `start` lies in the block.
    let piece = unsafe { block.add(start) };
    Ok(NonNull::slice_from_raw_parts(piece, layout.size()))
  }

  unsafe fn deallocate(&self, _: NonNull<u8>, _: Layout) {}
}

// ── a lexer ──

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
  Name,
  Number,
  OpenBrace,
  CloseBrace,
  OpenParen,
  CloseParen,
  Comma,
  Equal,
  Plus,
  Power,
  Minus,
}

impl fmt::Display for Kind {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::Debug::fmt(self, f)
  }
}

macro_rules! marks {
  ($($mark:ident)+) => {$(
    impl From<$mark> for Kind {
      fn from(_: $mark) -> Self {
        Self::$mark
      }
    }
  )+};
}

marks!(OpenBrace CloseBrace OpenParen CloseParen Comma);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Tok(Kind);

/// A byte that no token begins with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Refused;

impl Token<'_> for Tok {
  type Kind = Kind;
  type Error = Refused;

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::Unbounded;
  // No token is a blank: where one stands, the lexer refuses it.
  const SURFACES_TRIVIA: bool = true;

  fn kind(&self) -> Kind {
    self.0
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

struct Lex;

impl<'inp> Lexer<'inp> for Lex {
  type Offset = usize;
  type Source = str;
  type Token = Tok;
  type State = ();
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    src: &'inp str,
    at: usize,
    (): &mut (),
    aside: &mut Aside<Tok, Refused>,
    (): &mut (),
  ) -> Scan<Kind> {
    let rest = &src.as_bytes()[at..];
    let run = |of: fn(&u8) -> bool| rest.iter().take_while(|byte| of(byte)).count();
    let Some(byte) = rest.first() else {
      return Scan::End { at };
    };
    let (kind, len) = match byte {
      b'a'..=b'z' => (Kind::Name, run(u8::is_ascii_lowercase)),
      b'0'..=b'9' => (Kind::Number, run(u8::is_ascii_digit)),
      b'{' => (Kind::OpenBrace, 1),
      b'}' => (Kind::CloseBrace, 1),
      b'(' => (Kind::OpenParen, 1),
      b')' => (Kind::CloseParen, 1),
      b',' => (Kind::Comma, 1),
      b'=' => (Kind::Equal, 1),
      b'+' => (Kind::Plus, 1),
      b'^' => (Kind::Power, 1),
      b'-' => (Kind::Minus, 1),
      _ => return aside.error(Refused, at, at + 1),
    };
    Scan::Token {
      kind,
      start: at,
      end: at + len,
    }
  }

  fn token(kind: Kind, _: &'inp str) -> Tok {
    Tok(kind)
  }
}

struct Sums;

impl PrattToken<'_, Sums, u8> for Tok {
  fn try_pratt_lhs(&self) -> Option<PrattLHS<(), (), u8>> {
    match self.0 {
      Kind::Number | Kind::OpenParen => Some(PrattLHS::Operand(())),
      Kind::Minus => Some(PrattLHS::Prefix(Precedenced::new((), 9))),
      _ => None,
    }
  }

  fn try_pratt_rhs(&self) -> Option<PrattRHS<(), (), (), (), u8>> {
    match self.0 {
      Kind::Plus => Some(PrattRHS::Infix(Precedenced::new(PrattInfix::Left(()), 1))),
      Kind::Power => Some(PrattRHS::Infix(Precedenced::new(PrattInfix::Right(()), 2))),
      _ => None,
    }
  }
}

// ── the grammar ──

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wrong {
  Byte,
  Token(Option<Kind>),
  End,
  Unclosed,
  Element,
  Separator,
  Chain,
}

impl From<Refused> for Wrong {
  fn from(_: Refused) -> Self {
    Self::Byte
  }
}

impl<'a, T: Token<'a, Kind = Kind>, Set: Clone, S, Lang: ?Sized>
  From<UnexpectedToken<'a, T, Set, S, Lang>> for Wrong
{
  fn from(error: UnexpectedToken<'a, T, Set, S, Lang>) -> Self {
    Self::Token(error.found().map(T::kind))
  }
}

impl<Hint, Set: Clone + 'static, Lang: ?Sized> From<UnexpectedEnd<Hint, usize, Lang, Set>>
  for Wrong
{
  fn from(_: UnexpectedEnd<Hint, usize, Lang, Set>) -> Self {
    Self::End
  }
}

impl<D, S> From<Unclosed<D, S>> for Wrong {
  fn from(_: Unclosed<D, S>) -> Self {
    Self::Unclosed
  }
}

impl<'a, K: Clone, O, At, Lang: ?Sized> From<MissingSeparator<'a, K, O, At, Lang>> for Wrong {
  fn from(_: MissingSeparator<'a, K, O, At, Lang>) -> Self {
    Self::Separator
  }
}

impl<'a, T, K: Clone, S, At, Lang: ?Sized> From<UnexpectedSeparator<'a, T, K, S, At, Lang>>
  for Wrong
{
  fn from(_: UnexpectedSeparator<'a, T, K, S, At, Lang>) -> Self {
    Self::Separator
  }
}

impl<O, Lang: ?Sized> From<MissingSyntax<O, Lang>> for Wrong {
  fn from(_: MissingSyntax<O, Lang>) -> Self {
    Self::Element
  }
}

impl From<NonAssociativeChain> for Wrong {
  fn from(_: NonAssociativeChain) -> Self {
    Self::Chain
  }
}

/// The context of the grammar, with any allocator and any emitter.
trait Lang<'inp>: Context<'inp, Lexer = Lex, Error = Wrong, Lang = ()> {}

impl<'inp, C: Context<'inp, Lexer = Lex, Error = Wrong, Lang = ()>> Lang<'inp> for C {}

/// `name{ item, item }`, `name(1,2,3)` or `name = 1 ^ -2 + 3`. All that it holds lies in the parse's
/// memory.
struct Item<'inp, A: Allocator> {
  name: &'inp str,
  value: i64,
  inner: Vec<Item<'inp, A>, A>,
  negated: Option<Box<Item<'inp, A>, A>>,
}

impl<A: Allocator> fmt::Debug for Item<'_, A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "{}={}{:?}", self.name, self.value, &self.inner[..])?;
    match &self.negated {
      Some(item) => write!(f, "-{item:?}"),
      None => Ok(()),
    }
  }
}

type Items<'inp, C> = Vec<Item<'inp, <C as Context<'inp>>::Alloc>, <C as Context<'inp>>::Alloc>;

fn items<'inp, C: Lang<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, Items<'inp, C>, C> {
  item
    .inplace_recover(broken)
    .separated_by_comma_while(until(Kind::CloseBrace))
    .collect_with(|inp| inp.list_with_capacity(2))
    .parse_input(inp)
}

/// What stands for an item that is broken: the error is told, and the rest of the item is passed over.
/// A stop does not come here.
fn broken<'inp, C: Lang<'inp>>(
  inp: &mut Input<'inp, C>,
  start: usize,
  error: Wrong,
) -> PResult<'inp, Item<'inp, C::Alloc>, C> {
  inp.emit(inp.since(start), error)?;
  let rest = inp.here()?;
  let tokens =
    inp.skip_while(|token| !matches!(token.data().kind(), Kind::Comma | Kind::CloseBrace))?;
  inp.skipped(inp.since(rest), tokens)?;
  let inner = NewIn::new_in(inp.alloc());
  Ok(Item {
    name: "?",
    value: 0,
    inner,
    negated: None,
  })
}

/// Whether it is a call is known only behind the closing mark, so a branch is tried and given up.
fn item<'inp, C: Lang<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, Item<'inp, C::Alloc>, C> {
  if inp.eat(Kind::Minus)?.is_some() {
    let negated = Some(item.boxed().parse_input(inp)?);
    let inner = NewIn::new_in(inp.alloc());
    return Ok(Item {
      name: "-",
      value: 0,
      inner,
      negated,
    });
  }
  let name = just(Kind::Name)
    .map_with(|_, state| state.text())
    .parse_input(inp)?;
  let (value, inner) = if inp.at(Kind::OpenBrace)? {
    let inner = labelled("a block", braces(items)).parse_input(inp)?;
    (0, inner.into_data())
  } else {
    let value = match inp.attempt_parse(call)? {
      ParseAttempt::Accept(value) => value,
      ParseAttempt::Decline => {
        inp.eat(Kind::Equal)?;
        labelled("a sum", sum).parse_input(inp)?
      }
    };
    (value, NewIn::new_in(inp.alloc()))
  };
  Ok(Item {
    name,
    value,
    inner,
    negated: None,
  })
}

/// `(1,2,3)`, and no operator behind it. The last one counts most: a fold from the right.
fn call<'inp, C: Lang<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, ParseAttempt<i64>, C> {
  let Some(_) = inp.eat(Kind::OpenParen)? else {
    return Ok(ParseAttempt::Decline);
  };
  let value = argument
    .rfold(|| 0, |all: i64, n| all.wrapping_mul(10).wrapping_add(n))
    .parse_input(inp)?;
  if inp.eat(Kind::CloseParen)?.is_none() || inp.at(Kind::Power)? {
    return Ok(ParseAttempt::Decline);
  }
  Ok(ParseAttempt::Accept(value))
}

fn argument<'inp, C: Lang<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, ParseAttempt<i64>, C> {
  let out = number.try_parse_input(inp)?;
  if out.is_accept() {
    inp.eat(Kind::Comma)?;
  }
  Ok(out)
}

fn number<'inp, C: Lang<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, ParseAttempt<i64>, C> {
  Ok(match inp.eat(Kind::Number)? {
    Some(span) => ParseAttempt::Accept(inp.text(&span).parse().unwrap_or(i64::MAX)),
    None => ParseAttempt::Decline,
  })
}

fn operand<'inp, C: Lang<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, ParseAttempt<i64>, C> {
  if inp.at(Kind::OpenParen)? {
    let inner = parens(sum).parse_input(inp)?;
    return Ok(ParseAttempt::Accept(inner.into_data()));
  }
  number(inp)
}

type Binary<'inp, C> =
  Precedenced<PrattInfix<Spelled<'inp, C>, Spelled<'inp, C>, Spelled<'inp, C>>, u8>;

/// Every `^` and every `-` waits for what stands behind it.
fn sum<'inp, C: Lang<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, i64, C> {
  fn negate<'inp, C: Lang<'inp>>(
    _: &mut Input<'inp, C>,
    value: i64,
    _: Precedenced<Spelled<'inp, C>, u8>,
  ) -> PResult<'inp, i64, C> {
    Ok(value.wrapping_neg())
  }
  fn both<'inp, C: Lang<'inp>>(
    _: &mut Input<'inp, C>,
    left: i64,
    right: i64,
    operator: Binary<'inp, C>,
  ) -> PResult<'inp, i64, C> {
    Ok(match operator.into_components().0 {
      PrattInfix::Left(_) => left.wrapping_add(right),
      _ => left.wrapping_mul(3).wrapping_sub(right),
    })
  }
  flat(PrattTable::<Sums, u8>::new(), operand)
    .folding(negate, both, negate)
    .parse_input(inp)
}

/// Reads the whole text, twice: the first time to know how long it is, as a tool does that looks
/// ahead.
fn document<'inp, C: Lang<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, Items<'inp, C>, C> {
  inp.look_ahead(|inp| -> PResult<'inp, (), C> {
    while inp.next()?.is_some() {}
    Ok(())
  })?;
  let point = inp.begin_point();
  let items = items(inp)?;
  inp.commit_point(point);
  Ok(items)
}

const TEXT: &str =
  "a=1,b{c(1,2,3,4,5),d(1)^2^3^4^5^6^7+1,e{f=------2,---g{}},h?=1},i=1+,1 2 3,j=(1+(2^(3))),-k{l=1";

type InArena<'inp, 'a> =
  ParserContext<'inp, Lex, Wrong, Verbose<Wrong, SimpleSpan, &'a Arena>, (), &'a Arena>;

/// The document and what was told, as texts.
#[cfg(not(feature = "trace"))]
type Answer = Result<(String, Vec<String>), Halt>;

#[cfg(not(feature = "trace"))]
fn answer<A: Allocator, B: tokora::alloc::Alloc>(
  out: Result<Vec<Item<'_, A>, A>, Failure<Wrong>>,
  told: &Verbose<Wrong, SimpleSpan, B>,
) -> Answer {
  let told = told
    .diagnostics()
    .map(|told| format!("{} {:?} {:?}", told.span(), told.labels(), told.kind()));
  match out {
    Ok(items) => Ok((format!("{items:?}"), told.collect())),
    Err(Failure::Halt(halt)) => Err(halt),
    Err(Failure::Error(error)) => panic!("an emitter that goes on, and {error:?}"),
  }
}

/// The same over the heap of the program.
#[cfg(not(feature = "trace"))]
fn over_the_heap(text: &str) -> Answer {
  type Cx<'inp> = ParserContext<'inp, Lex, Wrong, Verbose<Wrong>, (), DefaultAlloc>;
  let (out, parts) = parse_in::<Cx<'_>, _>(document, text, Parts::new(Verbose::new()));
  answer(out, &parts.emitter)
}

#[cfg(not(feature = "trace"))]
#[test]
fn every_size_of_the_memory_gives_the_answer_or_a_stop() {
  let whole = over_the_heap(TEXT).expect("the heap has enough");
  assert!(whole.1.len() > 2, "something is told: {whole:?}");
  let mut arena = Arena::new();
  let mut run = |size: usize| {
    arena.reset(size);
    let lent = &*arena;
    let ((out, parts), asked) = asks(|| {
      let parts = Parts::new_in(Verbose::new_in(lent), lent);
      parse_in::<InArena<'_, '_>, _>(document, TEXT, parts)
    });
    assert_eq!(asked, 0, "the heap was asked, over {size} bytes");
    (answer(out, &parts.emitter), arena.used.get())
  };
  let (out, needed) = run(ARENA);
  assert_eq!(out, Ok(whole.clone()));
  assert!(needed > 1_000, "{needed}");

  let mut places = Vec::new();
  // Miri takes seconds for each size. A step that is odd keeps each alignment.
  for size in (0..needed).step_by(if cfg!(miri) { 131 } else { 1 }) {
    match run(size).0 {
      Ok(some) => assert_eq!(some, whole, "over {size} bytes"),
      Err(Halt::Memory { at, .. }) => places.push(at),
      Err(other) => panic!("over {size} bytes: {other:?}"),
    }
  }
  assert_eq!(run(needed).0, Ok(whole));
  // It ends at the beginning, at the end, and at many places between.
  places.dedup();
  assert!(places.len() > 8, "{places:?}");
}

/// What a server does: one block for every text, and nothing from the heap.
#[cfg(not(feature = "trace"))]
#[test]
fn a_block_serves_one_text_after_the_other() {
  let mut arena = Arena::new();
  let texts = ["a=1", TEXT, "", "a{b{c{d=1^2^3^4^5^6}}}", "a(1", TEXT];
  let mut used = Vec::new();
  for text in texts {
    arena.reset(ARENA);
    let lent = &*arena;
    let ((out, parts), asked) = asks(|| {
      let parts = Parts::new_in(Verbose::new_in(lent), lent);
      parse_in::<InArena<'_, '_>, _>(document, text, parts)
    });
    assert_eq!(asked, 0, "{text:?}");
    assert_eq!(answer(out, &parts.emitter), over_the_heap(text));
    used.push(arena.used.get());
  }
  assert_eq!(used[1], used[5], "the same text takes the same memory");
}

/// With no memory at all, what needs none has its answer, and the first thing that needs some stops the
/// parse.
#[cfg(not(feature = "trace"))]
#[test]
fn a_parse_may_have_no_memory() {
  type Cx<'inp> = ParserContext<'inp, Lex, Wrong, Fatal, (), NoHeap>;
  fn arguments<'inp, C: Lang<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, i64, C> {
    let mut sum = 0;
    while let ParseAttempt::Accept(value) = argument(inp)? {
      sum += value;
    }
    Ok(sum)
  }
  let ((twice, list), asked) = asks(|| {
    // A branch that goes back, and the same once more: what the window did not keep is lexed again.
    let mut inp = Input::<Cx<'_>>::new_in("1,2,3", Fatal, NoHeap);
    let twice = (inp.look_ahead(arguments), arguments(&mut inp));
    let mut inp = Input::<Cx<'_>>::new_in("1,2,3", Fatal, NoHeap);
    let list = argument.repeated().collect::<Vec<_, _>>();
    (twice, list.map(|list| list.len()).parse_input(&mut inp))
  });
  assert_eq!((twice, asked), ((Ok(6), Ok(6)), 0));
  assert_eq!(list, Err(Failure::Halt(Halt::memory(2))));
}

/// One list in another memory than the others: what lives longer than the parse, or shorter.
#[cfg(not(feature = "trace"))]
#[test]
fn a_list_may_lie_elsewhere() {
  let (context, other) = (Arena::new(), Arena::new());
  let (context, other) = (&*context, &*other);
  type Cx<'inp, 'a> = InArena<'inp, 'a>;
  fn numbers<'inp, C: Lang<'inp>, K, M>(
    inp: &mut Input<'inp, C>,
    make: impl FnOnce() -> M,
  ) -> PResult<'inp, K, C>
  where
    M: ParseInput<'inp, C, Output = K>,
  {
    make().parse_input(inp)
  }
  let ((sum, asked), used) = {
    let run = asks(|| {
      let mut inp = Input::<Cx<'_, '_>>::new_in("1,2,3,4,5,", Verbose::new_in(context), context);
      let list = numbers(&mut inp, || {
        argument.repeated().collect_in::<Vec<i64, _>, _>(other)
      });
      list.map(|list| list.iter().sum::<i64>())
    });
    (run, (context.used.get(), other.used.get()))
  };
  assert_eq!((sum, asked), (Ok(15), 0));
  assert_eq!(
    used.0, 0,
    "nothing of the list lies in the context's memory"
  );
  assert!(used.1 >= 5 * size_of::<i64>());

  let (out, asked) = asks(|| {
    let mut inp = Input::<Cx<'_, '_>>::new_in("1,2,3,4,5,", Verbose::new_in(context), context);
    let list = argument
      .repeated()
      .collect_with(|inp| {
        let mut list = Vec::new_in(other);
        let room = list.try_reserve_exact(5);
        room.map_err(|_| inp.out_of_memory()).map(|()| list)
      })
      .parse_input(&mut inp);
    list.map(|list| (list.capacity(), list.len()))
  });
  assert_eq!((out, asked), (Ok((5, 5)), 0));
}

#[cfg(all(feature = "rowan_0_17", not(feature = "trace")))]
mod tree {
  use super::*;
  use tokora::{
    Limits,
    combinator::node,
    cst::{CstProfile, FinishError, KindValidator, LosslessContext, parse_lossless_in},
  };

  type InArena<'inp, 'a> =
    LosslessContext<'inp, Lex, Wrong, Verbose<Wrong, SimpleSpan, &'a Arena>, (), &'a Arena>;

  const ROOT: u16 = 40;

  fn nodes<'inp, C>(inp: &mut Input<'inp, C>) -> PResult<'inp, i64, C>
  where
    C: Lang<'inp>,
    C::Emitter: tokora::CstEmitter<'inp, Lex, Wrong>,
  {
    let mut all = 0;
    while !inp.is_end()? {
      // A node around a whole expression is tried, and what has to come behind it never does: going
      // back takes it out of the log, wherever in it the memory ran out.
      let tried = inp.attempt(|inp| {
        node(32, some_sum)
          .try_parse_input(inp)
          .ok()?
          .into_option()?;
        inp.eat(Kind::CloseBrace).ok()?
      });
      assert_eq!(tried, None);
      let mark = inp.cst_mark();
      let node = inp.cst_start(30);
      let item = inp.attempt_parse(call)?;
      let Some(value) = item.into_option() else {
        inp.cst_demote(node, 30);
        inp.take();
        continue;
      };
      inp.cst_finish(30);
      if inp.at(Kind::Comma)? {
        inp.cst_start_at(mark, 31);
        inp.take();
        inp.cst_finish(31);
      }
      all += value;
    }
    Ok(all)
  }

  fn some_sum<'inp, C>(inp: &mut Input<'inp, C>) -> PResult<'inp, ParseAttempt<i64>, C>
  where
    C: Lang<'inp>,
  {
    if inp.at(Kind::Number)? {
      return sum(inp).map(ParseAttempt::Accept);
    }
    Ok(ParseAttempt::Decline)
  }

  /// The tree itself is rowan's, and lies on the heap. What the parse writes down does not.
  #[test]
  fn the_log_of_a_tree_lies_in_the_arena() {
    let profile = CstProfile::new(
      |kind: Kind, _: &str| kind as u16,
      KindValidator::new(|kind| kind <= ROOT),
      ROOT - 1,
      ROOT - 2,
    );
    let text = "(1,2),(3)(4,5,6)?,(7,8),,(9) 1+2+3+4+5+6+7+8+9+10+11+12+13+14+15+16";
    let mut arena = Arena::new();
    let mut run = |size| {
      arena.reset(size);
      let lent = &*arena;
      let ((cst, out), asked) = asks(|| {
        let told = Verbose::new_in(lent);
        let limits = Limits::DEFAULT;
        parse_lossless_in::<InArena<'_, '_>, _, _>(text, (), told, profile, limits, nodes, lent)
      });
      assert_eq!(asked, 0, "the heap was asked, over {size} bytes");
      let tree = cst.finish(ROOT).0;
      (out, tree.map(|tree| format!("{tree:?}")), arena.used.get())
    };
    let (whole, tree, needed) = run(ARENA);
    assert_eq!(whole, Ok(21 + 3 + 654 + 87 + 9));
    let tree = tree.expect("the arena has enough");
    let (mut stops, mut without) = (0, 0);
    for size in 0..needed {
      match run(size) {
        (Ok(value), Ok(some), _) => {
          assert_eq!(
            (Ok(value), some),
            (whole.clone(), tree.clone()),
            "over {size} bytes"
          );
        }
        // The value is there, and there was no memory for the tree.
        (Ok(value), Err(FinishError::OutOfMemory), _) => {
          assert_eq!(Ok(value), whole);
          without += 1;
        }
        // It ends anywhere: a node may be open, and text left.
        (
          Err(Failure::Halt(Halt::Memory { .. })),
          Ok(_)
          | Err(
            FinishError::OutOfMemory
            | FinishError::UncoveredGap { .. }
            | FinishError::UnclosedNodes { .. },
          ),
          _,
        ) => stops += 1,
        other => panic!("over {size} bytes: {other:?}"),
      }
    }
    assert!(stops > 0 && without > 0, "{stops} {without}");
    assert_eq!(run(needed).0, whole);
  }
}

#[cfg(feature = "trace")]
mod traced_no_heap {
  use core::{
    fmt::{self, Write as _},
    sync::atomic::{AtomicUsize, Ordering},
  };

  use super::*;
  use tokora::{
    Limits,
    combinator::traced,
    trace::{TraceEvent, TraceKind, Tracer},
  };

  struct StackBuf {
    buf: [u8; 256],
    len: usize,
  }

  impl StackBuf {
    const fn new() -> Self {
      Self {
        buf: [0; 256],
        len: 0,
      }
    }
  }

  impl fmt::Write for StackBuf {
    fn write_str(&mut self, s: &str) -> fmt::Result {
      let avail = self.buf.len() - self.len;
      let take = s.len().min(avail);
      self.buf[self.len..self.len + take].copy_from_slice(&s.as_bytes()[..take]);
      self.len += take;
      Ok(())
    }
  }

  #[derive(Default)]
  struct StackTracer {
    enter: AtomicUsize,
    ok: AtomicUsize,
    decline: AtomicUsize,
    error: AtomicUsize,
    stop: AtomicUsize,
    step: AtomicUsize,
    back_to: AtomicUsize,
  }

  impl Tracer for StackTracer {
    fn trace(&self, event: &TraceEvent<'_>) {
      let mut out = StackBuf::new();
      let _ = write!(out, "{event}");
      let written = &out.buf[..out.len];
      if written.windows(b"back to".len()).any(|w| w == b"back to") {
        self.back_to.fetch_add(1, Ordering::Relaxed);
      }
      let _ = (event.depth(), event.name());
      let slot = match event.kind() {
        TraceKind::Enter => &self.enter,
        TraceKind::Ok => &self.ok,
        TraceKind::Decline => &self.decline,
        TraceKind::Error => &self.error,
        TraceKind::Stop => &self.stop,
        TraceKind::Step => &self.step,
        _ => unreachable!(),
      };
      slot.fetch_add(1, Ordering::Relaxed);
    }
  }

  /// Tracing over an arena asks nothing of the heap, formats every event by `Display` into a
  /// stack buffer, and exercises all six `TraceKind` variants plus a look-ahead that is given back.
  #[test]
  fn tracing_asks_nothing_of_the_heap() {
    let mut arena = Arena::new();
    let tracer = StackTracer::default();

    // 1. Full document parse over the arena: exercises Enter, Ok, Decline, Step, and look-ahead
    //    that is given back (`document` runs `look_ahead` over the whole text before committing).
    arena.reset(ARENA);
    let lent = &*arena;
    let (doc_out, asked) = asks(|| {
      let parts = Parts::new_in(Verbose::new_in(lent), lent);
      let mut inp = Input::<InArena<'_, '_>>::from_parts(TEXT, parts).with_tracer(&tracer);
      let probe = inp.look_ahead(|inp| {
        traced("probe_call", call).try_parse_input(inp)?;
        traced("probe_item", item).parse_input(inp).map(drop)
      });
      assert!(probe.is_ok());
      traced("document", document)
        .parse_input(&mut inp)
        .map(|v| v.len())
    });
    assert_eq!(asked, 0, "document trace asked the heap");
    assert!(doc_out.is_ok());

    // 2. A parse error under `Fatal` (exercises `TraceKind::Error`).
    type FatalArena<'inp, 'a> = ParserContext<'inp, Lex, Wrong, Fatal, (), &'a Arena>;
    arena.reset(ARENA);
    let lent = &*arena;
    let (err_out, asked) = asks(|| {
      let parts = Parts::new_in(Fatal, lent);
      let mut inp = Input::<FatalArena<'_, '_>>::from_parts("?", parts).with_tracer(&tracer);
      traced("bad_item", item).parse_input(&mut inp).map(drop)
    });
    assert_eq!(asked, 0, "error trace asked the heap");
    assert!(matches!(err_out, Err(Failure::Error(_))));

    // 3. A stop via tight item budget (exercises `TraceKind::Stop`).
    arena.reset(ARENA);
    let lent = &*arena;
    let (stop_out, asked) = asks(|| {
      let mut parts = Parts::new_in(Verbose::new_in(lent), lent);
      parts.limits = Limits::DEFAULT.with_items(2);
      let mut inp = Input::<InArena<'_, '_>>::from_parts(TEXT, parts).with_tracer(&tracer);
      traced("short_doc", document)
        .parse_input(&mut inp)
        .map(drop)
    });
    assert_eq!(asked, 0, "stop trace asked the heap");
    assert!(matches!(stop_out, Err(Failure::Halt(Halt::Budget { .. }))));

    assert!(tracer.enter.load(Ordering::Relaxed) > 0, "no Enter event");
    assert!(tracer.ok.load(Ordering::Relaxed) > 0, "no Ok event");
    assert!(
      tracer.decline.load(Ordering::Relaxed) > 0,
      "no Decline event"
    );
    assert!(tracer.error.load(Ordering::Relaxed) > 0, "no Error event");
    assert!(tracer.stop.load(Ordering::Relaxed) > 0, "no Stop event");
    assert!(tracer.step.load(Ordering::Relaxed) > 0, "no Step event");
    assert!(
      tracer.back_to.load(Ordering::Relaxed) > 0,
      "no look-ahead rollback event"
    );
  }
}
