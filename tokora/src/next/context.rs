use core::marker::PhantomData;

use super::{
  emitter::{Emitter, Problem},
  lexer::{KindOf, LexErrorOf, Lexer, SliceOf},
  memory::{DefaultMemory, Memory, Slot},
};
use crate::emitter::Fatal;

/// All that a parse is made of, under one name.
///
/// A grammar is written over one parameter, `C: Context<'inp>`. A dialect says its equalities
/// once, in a trait of its own over this one, and stays generic in its slices:
///
/// ```ignore
/// pub trait Gql<'inp>: Context<'inp, Lang = GraphQL,
///     Lexer: Lexer<'inp, Token = GqlToken<Self::Slice>, Source: Source<usize, Slice<'inp> = Self::Slice>>,
///     Error: From<GqlError<Self::Slice>>> { type Slice: Slice<'inp> + Clone; }
///
/// fn field<'inp, C: Gql<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, Field<C::Slice>, C> { .. }
/// ```
pub trait Context<'inp>: Sized + 'inp {
  /// What reads the source.
  type Lexer: Lexer<'inp>;
  /// Which language this is: it keeps two languages in one crate apart.
  type Lang: ?Sized;
  /// The grammar's error.
  type Error: From<Problem<'inp, Self::Lexer, Self::Lang>>;
  /// Where errors go.
  type Emitter: Emitter<'inp, Self::Lexer, Self::Error, Self::Lang>;
  /// Where lexed items are kept while something may ask for them again.
  type Memory: Memory<Slot<'inp, Self::Lexer>>;
}

pub(super) type Src<'inp, C> = <<C as Context<'inp>>::Lexer as Lexer<'inp>>::Source;
pub(super) type Kind<'inp, C> = KindOf<'inp, <C as Context<'inp>>::Lexer>;
pub(super) type Tok<'inp, C> = <<C as Context<'inp>>::Lexer as Lexer<'inp>>::Token;
pub(super) type Sp<'inp, C> = <<C as Context<'inp>>::Lexer as Lexer<'inp>>::Span;
pub(super) type State<'inp, C> = <<C as Context<'inp>>::Lexer as Lexer<'inp>>::State;
pub(super) type Scratch<'inp, C> = <<C as Context<'inp>>::Lexer as Lexer<'inp>>::Scratch;
pub(super) type LexError<'inp, C> = LexErrorOf<'inp, <C as Context<'inp>>::Lexer>;
pub(super) type Text<'inp, C> = SliceOf<'inp, <C as Context<'inp>>::Lexer>;
pub(super) type Mark<'inp, C> = <<C as Context<'inp>>::Emitter as Emitter<
  'inp,
  <C as Context<'inp>>::Lexer,
  <C as Context<'inp>>::Error,
  <C as Context<'inp>>::Lang,
>>::Mark;

type Parts<'inp, L, E, M, Lang, W> = (&'inp (), fn() -> (L, E, M, W), fn(&Lang));

/// A context that names its parts, for a grammar that needs none of its own.
pub struct ParserContext<'inp, L, E, M = Fatal<E>, Lang: ?Sized = (), W = DefaultMemory<'inp, L>>(
  PhantomData<Parts<'inp, L, E, M, Lang, W>>,
);

/// The context that ends at the first error.
pub type FatalContext<'inp, L, E, Lang = ()> = ParserContext<'inp, L, E, Fatal<E, Lang>, Lang>;

impl<'inp, L, E, M, Lang, W> Context<'inp> for ParserContext<'inp, L, E, M, Lang, W>
where
  L: Lexer<'inp>,
  Lang: ?Sized + 'inp,
  E: From<Problem<'inp, L, Lang>> + 'inp,
  M: Emitter<'inp, L, E, Lang> + 'inp,
  W: Memory<Slot<'inp, L>> + 'inp,
{
  type Lexer = L;
  type Lang = Lang;
  type Error = E;
  type Emitter = M;
  type Memory = W;
}
