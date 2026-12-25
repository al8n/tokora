//! All that a parse is made of, under one name.

use core::{fmt, marker::PhantomData};

use super::{
  alloc::{Alloc, DefaultAlloc, NewIn},
  emitter::{Emitter, Fatal},
  lexer::Lexer,
  memory::{DefaultMemory, Memory, Slot},
};

/// All that a parse is made of, under one name: a grammar is written over one parameter,
/// `C: Context<'inp>`.
///
/// Most need no context of their own: [`FatalContext`] and [`ParserContext`] name theirs.
///
/// # The grammar's error
///
/// [`Error`](Self::Error) has no bound here. What it has to cover is what the grammar uses: each
/// combinator asks for a [`From`] impl of each problem that it can meet (see
/// [`problem`](super::problem)), and the emitter for one of the lexer's error.
///
/// # A dialect
///
/// A grammar that is generic, say in the text that it reads, needs to know more of its context than
/// that it is one. A trait over this one says it once, with the problems that the grammar can meet,
/// and each production has a single bound:
///
/// ```ignore
/// pub trait Sql<'inp>:
///   Context<
///     'inp,
///     Lexer: Lexer<'inp, Token = SqlToken<Self::Text>, Source: Source<usize, Slice<'inp> = Self::Text>, Offset = usize>,
///     Error: From<UnexpectedTokenOf<'inp, Self>> + From<UnclosedOf<'inp, Self>>,
///   >
/// {
///   type Text: Slice<'inp> + Clone;
/// }
///
/// fn column<'inp, C: Sql<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, Column<C::Text>, C> { .. }
/// ```
///
/// Two dialects that share a grammar are two contexts with one such trait: what differs, such as the
/// kinds of their tokens, is an associated constant or type of it.
#[diagnostic::on_unimplemented(
  message = "`{Self}` is no context of a parse",
  label = "one of its parts does not fit the others",
  note = "a context needs a lexer, an emitter of its error for that lexer, and a memory for that lexer's items"
)]
pub trait Context<'inp>: Sized + 'inp {
  /// What reads the source.
  type Lexer: Lexer<'inp>;
  /// Which language this is. It keeps apart two languages that share an error type, since each
  /// [problem](super::problem) carries it. `()` for most.
  type Lang: ?Sized;
  /// The grammar's error.
  type Error;
  /// Where errors go.
  type Emitter: Emitter<'inp, Self::Lexer, Self::Error>;
  /// Where lexed items stay while something may ask for them again.
  type Memory: Memory<Slot<'inp, Self::Lexer>> + NewIn<Self::Alloc>;
  /// Where all memory comes from: see [`alloc`](super::alloc). [`DefaultAlloc`] is the heap of the
  /// program.
  type Alloc: Alloc;
}

type Parts<'inp, L, E, M, W, A, Lang> = (fn(&'inp ()) -> (L, E, M, W, A), fn(&Lang));

/// A context that names its parts: lexer `L`, error `E`, emitter `M`, language `Lang`, the window's
/// memory `W` and the allocator `A`.
///
/// It is a name and has no value. An emitter and an allocator are handed to the input.
pub struct ParserContext<
  'inp,
  L,
  E,
  M = Fatal,
  Lang: ?Sized = (),
  A = DefaultAlloc,
  W = DefaultMemory<'inp, L, A>,
>(PhantomData<Parts<'inp, L, E, M, W, A, Lang>>);

/// The context of a parse that ends at the first error.
pub type FatalContext<'inp, L, E, Lang = (), A = DefaultAlloc> =
  ParserContext<'inp, L, E, Fatal, Lang, A>;

impl<L, E, M, Lang: ?Sized, A, W> fmt::Debug for ParserContext<'_, L, E, M, Lang, A, W> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("ParserContext")
  }
}

impl<'inp, L, E, M, Lang, A, W> Context<'inp> for ParserContext<'inp, L, E, M, Lang, A, W>
where
  L: Lexer<'inp>,
  E: 'inp,
  M: Emitter<'inp, L, E> + 'inp,
  Lang: ?Sized + 'inp,
  A: Alloc + 'inp,
  W: Memory<Slot<'inp, L>> + NewIn<A> + 'inp,
{
  type Lexer = L;
  type Lang = Lang;
  type Error = E;
  type Emitter = M;
  type Memory = W;
  type Alloc = A;
}
