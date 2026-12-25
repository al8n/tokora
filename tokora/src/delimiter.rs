use crate::{Lexer, Token, error::UnexpectedToken, punct::*, span::Spanned, utils::CowStr};

/// Which pair of delimiters it is, for an error that tells pairs apart.
///
/// It is not the pair's name. A name is shown to a person, and two pairs may have the same one. This is
/// what a program asks:
///
/// ```
/// use tokora::{SimpleSpan, delimiter::DelimiterKind, error::Unclosed};
///
/// fn message<D>(error: &Unclosed<D>) -> &'static str {
///   match error.kind() {
///     DelimiterKind::Bracket => "this list is never closed",
///     DelimiterKind::Custom("my_crate::DocComment") => "this comment is never closed",
///     _ => "something is never closed",
///   }
/// }
///
/// let open = SimpleSpan::new(3, 4);
/// assert_eq!(message(&Unclosed::bracket(open)), "this list is never closed");
/// let mine = Unclosed::<()>::new(open, DelimiterKind::Custom("my_crate::DocComment"), "/**".into());
/// assert_eq!(message(&mine), "this comment is never closed");
/// ```
///
/// # A pair of one's own
///
/// One that is written with the marks of a pair below, such as `{` and `}` made by the
/// [`punctuator!`](crate::punctuator) of a grammar, is that pair, and says so. Any other one is
/// [`Custom`](Self::Custom), with a key that nobody else has: the path of its type is a safe one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DelimiterKind {
  /// `(` and `)`.
  Paren,
  /// `<` and `>`.
  Angle,
  /// `[` and `]`.
  Bracket,
  /// `{` and `}`.
  Brace,
  /// Any other pair, by a key of its own.
  Custom(&'static str),
}

/// A trait for any delimiter consisting of an opening and a closing punctuator.
///
/// # The language brand is a fence
///
/// Every built-in pair marker carries its own brand — `Bracket<S, C, Lang>` — and the blanket
/// impls generated for the four of them name that brand and the context language as the
/// **same** parameter. A pair branded for one grammar is therefore not a delimiter of another:
/// a production copy-pasted out of a sibling dialect fails to compile instead of quietly
/// type-checking and then driving to completion on the wrong dialect's marker.
///
/// This costs the fluent families nothing. `delimited_by_brackets`,
/// `try_delimited_by_brackets` and their siblings — on [`ParseInput`](crate::ParseInput) and on
/// every many-builder — stay reachable at a branded language because the macros that generate
/// them instantiate the pair at the *caller's* `Lang`, not at a bare `Bracket<(), (), ()>` that
/// a widened impl would have to accept. What a branded grammar does spell out is a bound it
/// forwards through a **generic** lexer: `Bracket<(), (), Lang>: TypedDelimiter<'inp, L, Lang>`
/// rather than `Bracket: …`. At a concrete lexer the impl resolves and nothing is written.
///
/// The next three examples are the record. Each of the two that do not compile differs from
/// the one that does in exactly one token.
///
/// A pair branded for another language is not a `Delimiter` of this one — **does not compile**:
///
/// ```rust,compile_fail,E0277
/// use tokora::{
///   Lexer, Token,
///   delimiter::Delimiter,
///   punct::{Bracket, CloseBracket, OpenBracket},
/// };
///
/// struct LangA;
/// struct LangB;
///
/// fn assert_delim<'inp, L, D, Lang>()
/// where
///   L: Lexer<'inp>,
///   D: Delimiter<'inp, L, Lang>,
/// {
/// }
///
/// fn probe<'inp, L>()
/// where
///   L: Lexer<'inp>,
///   <L::Token as Token<'inp>>::Kind: From<OpenBracket<(), (), ()>> + From<CloseBracket<(), (), ()>>,
/// {
///   assert_delim::<L, Bracket<(), (), LangA>, LangA>();
///   assert_delim::<L, Bracket<(), (), LangA>, LangB>();
/// }
/// ```
///
/// Nor a [`TypedDelimiter`] of it — **does not compile**:
///
/// ```rust,compile_fail,E0277
/// use tokora::{
///   Lexer, Token,
///   delimiter::TypedDelimiter,
///   punct::{Bracket, CloseBracket, OpenBracket},
/// };
///
/// struct LangA;
/// struct LangB;
///
/// fn assert_typed<'inp, L, D, Lang>()
/// where
///   L: Lexer<'inp>,
///   D: TypedDelimiter<'inp, L, Lang>,
/// {
/// }
///
/// fn probe<'inp, L>()
/// where
///   L: Lexer<'inp>,
///   <L::Token as Token<'inp>>::Kind: From<OpenBracket<(), (), ()>> + From<CloseBracket<(), (), ()>>,
/// {
///   assert_typed::<L, Bracket<(), (), LangA>, LangA>();
///   assert_typed::<L, Bracket<(), (), LangA>, LangB>();
/// }
/// ```
///
/// The same two probes with each pair branded for the grammar asking for it — compiles:
///
/// ```rust
/// use tokora::{
///   Lexer, Token,
///   delimiter::{Delimiter, TypedDelimiter},
///   punct::{Bracket, CloseBracket, OpenBracket},
/// };
///
/// struct LangA;
/// struct LangB;
///
/// fn assert_delim<'inp, L, D, Lang>()
/// where
///   L: Lexer<'inp>,
///   D: Delimiter<'inp, L, Lang>,
/// {
/// }
///
/// fn assert_typed<'inp, L, D, Lang>()
/// where
///   L: Lexer<'inp>,
///   D: TypedDelimiter<'inp, L, Lang>,
/// {
/// }
///
/// fn probe<'inp, L>()
/// where
///   L: Lexer<'inp>,
///   <L::Token as Token<'inp>>::Kind: From<OpenBracket<(), (), ()>> + From<CloseBracket<(), (), ()>>,
/// {
///   assert_delim::<L, Bracket<(), (), LangA>, LangA>();
///   assert_delim::<L, Bracket<(), (), LangB>, LangB>();
///   assert_typed::<L, Bracket<(), (), LangA>, LangA>();
///   assert_typed::<L, Bracket<(), (), LangB>, LangB>();
/// }
/// ```
///
/// The trio is also the tripwire for the day the fence is reopened: widen either impl back to
/// an independent marker-language parameter and the matching example starts compiling, failing
/// its `compile_fail`. Widening `TypedDelimiter` alone cannot reopen anything — its
/// [`Delimiter`] supertrait still fences it — so the first example is the one with teeth on
/// the reachable defect and the second records that the subtrait moved with it.
pub trait Delimiter<'inp, L, Lang: ?Sized = ()> {
  /// The opening punctuator.
  type Open: Punctuator<'inp, L, Lang>;
  /// The closing punctuator.
  type Close: Punctuator<'inp, L, Lang>;

  /// This pair's machine identity — what an unclosed-delimiter conversion discriminates on.
  ///
  /// Distinct from [`name`](Delimiter::name), which is for humans and has no uniqueness
  /// contract. A pair defined outside tokora declares
  /// [`DelimiterKind::Custom`] with a key its own crate owns:
  ///
  /// ```rust,ignore
  /// const KIND: DelimiterKind = DelimiterKind::Custom("my_crate::DocComment");
  /// ```
  ///
  /// It is the only variant such a pair can *name*: the four built-ins are
  /// `#[non_exhaustive]`, so spelling one from another crate is a privacy error rather than a
  /// value. Naming is not the only way to obtain one, though — this const is public and its
  /// type is unconstrained, so a pair can also set its identity from
  /// `<tokora::punct::Bracket<…> as Delimiter<…>>::KIND` and be routed to a consumer's
  /// built-in arm. [`DelimiterKind`] carries the compiling and non-compiling record of the
  /// fence, that route and the two others like it, and why they are left open.
  ///
  /// There is deliberately no default. A defaulted `KIND` would let a pair ship with an
  /// identity its author never chose, which is the failure this constant exists to remove.
  const KIND: DelimiterKind;

  /// The name of the delimiter.
  ///
  /// This is a **display** string — it is what `unclosed delimiter '…'` renders — and it is
  /// explicitly *not* an identity. Two pairs may share a name. To discriminate between pairs,
  /// match on [`KIND`](Delimiter::KIND) or [`Unclosed::kind`](crate::error::Unclosed::kind)
  /// instead — read [`KIND`](Delimiter::KIND) for what that does and does not guarantee.
  fn name() -> CowStr;

  /// Checks if the given token kind is the opening delimiter.
  #[inline(always)]
  fn is_open(knd: &<L::Token as Token<'inp>>::Kind) -> bool
  where
    L: Lexer<'inp>,
  {
    <Self::Open as Punctuator<'inp, L, Lang>>::eval(knd)
  }

  /// Checks if the given token kind is the closing delimiter.
  #[inline(always)]
  fn is_close(knd: &<L::Token as Token<'inp>>::Kind) -> bool
  where
    L: Lexer<'inp>,
  {
    <Self::Close as Punctuator<'inp, L, Lang>>::eval(knd)
  }

  /// Creates an `UnexpectedToken` error for an unexpected opening token.
  #[inline(always)]
  fn unexpected_open_token(
    tok: Spanned<L::Token, L::Span>,
  ) -> UnexpectedToken<'inp, L::Token, <L::Token as Token<'inp>>::Kind, L::Span, Lang>
  where
    L: Lexer<'inp>,
  {
    <Self::Open as Punctuator<'inp, L, Lang>>::unexpected_token(tok)
  }

  /// Creates an `UnexpectedToken` error for an unexpected closing token.
  #[inline(always)]
  fn unexpected_close_token(
    tok: Spanned<L::Token, L::Span>,
  ) -> UnexpectedToken<'inp, L::Token, <L::Token as Token<'inp>>::Kind, L::Span, Lang>
  where
    L: Lexer<'inp>,
  {
    <Self::Close as Punctuator<'inp, L, Lang>>::unexpected_token(tok)
  }
}

/// A [`Delimiter`] whose punctuators can be materialized as typed, span-carrying values —
/// the capability the [`delimited`](crate::combinator::delimited) shape parser uses to build
/// its [`Delimited`](crate::utils::Delimited) result.
///
/// The base [`Delimiter`] trait is a classifier and error helper; this additive subtrait
/// adds the *consumption* side, turning a committed opener's or closer's span into the
/// span-carrying punctuator value the shape parsers store. It is implemented for the
/// built-in pairs [`Paren`], [`Brace`], [`Bracket`], and [`Angle`].
///
/// # Custom delimiter pairs
///
/// Any user pair works the same way: implement [`Punctuator`] for the two punctuator types
/// (or define them with [`punctuator!`](crate::punctuator)), then implement [`Delimiter`]
/// and `TypedDelimiter` for the pair. It then drops straight into
/// [`delimited::<MyPair, …>`](crate::combinator::delimited) — see that function's example.
///
/// # The language brand is a fence
///
/// The four built-in pairs' `TypedDelimiter` impls name the marker's brand and the context
/// language as the same parameter, exactly as their [`Delimiter`] impls do — a pair branded
/// for one grammar is not a typed delimiter of another. [`Delimiter`] carries the compiling
/// and non-compiling record for both.
pub trait TypedDelimiter<'inp, L, Lang: ?Sized = ()>: Delimiter<'inp, L, Lang>
where
  L: Lexer<'inp>,
{
  /// The span-carrying opening punctuator value this delimiter materializes.
  type OpenValue;
  /// The span-carrying closing punctuator value this delimiter materializes.
  type CloseValue;

  /// Materializes the opening punctuator value from its committed token's span.
  fn open_value(span: L::Span) -> Self::OpenValue;

  /// Materializes the closing punctuator value from its committed token's span.
  fn close_value(span: L::Span) -> Self::CloseValue;
}

macro_rules! impl_builtin_delimiter {
  ($($name:ident { description: $description:literal, open: $open:ident, close: $close:ident $(,)? }),+$(,)?) => {
    $(
      // The pair marker's own brand and the context language are the *same* parameter: a pair
      // branded for one grammar is not a delimiter of another. The fluent `delimited_by_*`
      // family reaches a branded grammar by instantiating the pair at the caller's `Lang`, not
      // by widening this impl. The fence is pinned by the `compile_fail` doctest on the
      // `Delimiter` trait.
      impl<'inp, S, C, L, Lang: ?Sized> Delimiter<'inp, L, Lang>
        for $name<S, C, Lang>
      where
        L: Lexer<'inp>,
        $open<S, C, Lang>: Punctuator<'inp, L, Lang>,
        $close<S, C, Lang>: Punctuator<'inp, L, Lang>,
      {
        const KIND: DelimiterKind = DelimiterKind::$name;

        type Open = $open<S, C, Lang>;

        type Close = $close<S, C, Lang>;

        #[inline(always)]
        fn name() -> CowStr {
          CowStr::from_static($description)
        }
      }

      impl<'inp, S, C, L, Lang: ?Sized> TypedDelimiter<'inp, L, Lang>
        for $name<S, C, Lang>
      where
        L: Lexer<'inp>,
        $open<S, C, Lang>: Punctuator<'inp, L, Lang>,
        $close<S, C, Lang>: Punctuator<'inp, L, Lang>,
      {
        type OpenValue = $open<L::Span, (), Lang>;

        type CloseValue = $close<L::Span, (), Lang>;

        #[inline(always)]
        fn open_value(span: L::Span) -> Self::OpenValue {
          $open::new(span).change_language()
        }

        #[inline(always)]
        fn close_value(span: L::Span) -> Self::CloseValue {
          $close::new(span).change_language()
        }
      }
    )*
  };
}

impl_builtin_delimiter! {
  Paren { description: "()", open: OpenParen, close: CloseParen },
  Angle { description: "<>", open: OpenAngle, close: CloseAngle },
  Bracket { description: "[]", open: OpenBracket, close: CloseBracket },
  Brace { description: "{}", open: OpenBrace, close: CloseBrace },
}

macro_rules! impl_deref {
  (@impl<$ty:ty>) => {
    const KIND: DelimiterKind = <$ty>::KIND;

    type Open = <$ty>::Open;
    type Close = <$ty>::Close;

    #[inline(always)]
    fn name() -> CowStr {
      <$ty>::name()
    }

    #[inline(always)]
    fn is_open(knd: &<<L>::Token as Token<'inp>>::Kind) -> bool
    where
      L: Lexer<'inp>,
    {
      <$ty>::is_open(knd)
    }

    #[inline(always)]
    fn is_close(knd: &<<L>::Token as Token<'inp>>::Kind) -> bool
    where
      L: Lexer<'inp>,
    {
      <$ty>::is_close(knd)
    }

    #[inline(always)]
    fn unexpected_open_token(
      tok: Spanned<L::Token, L::Span>,
    ) -> UnexpectedToken<'inp, L::Token, <L::Token as Token<'inp>>::Kind, L::Span, Lang>
    where
      L: Lexer<'inp>,
    {
      <$ty>::unexpected_open_token(tok)
    }

    #[inline(always)]
    fn unexpected_close_token(
      tok: Spanned<L::Token, L::Span>,
    ) -> UnexpectedToken<'inp, L::Token, <L::Token as Token<'inp>>::Kind, L::Span, Lang>
    where
      L: Lexer<'inp>,
    {
      <$ty>::unexpected_close_token(tok)
    }
  };
}

impl<'inp, L, Lang: ?Sized, D: ?Sized> Delimiter<'inp, L, Lang> for &D
where
  L: Lexer<'inp>,
  D: Delimiter<'inp, L, Lang>,
{
  impl_deref!(@impl<D>);
}

impl<'inp, L, Lang: ?Sized, D: ?Sized> Delimiter<'inp, L, Lang> for &mut D
where
  L: Lexer<'inp>,
  D: Delimiter<'inp, L, Lang>,
{
  impl_deref!(@impl<D>);
}
