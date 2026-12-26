use super::*;
use crate::{
  Token, delimiter::DelimiterKind, error::UnexpectedToken, span::Spanned, utils::CowStr,
};

/// A punctuation mark of a language whose tokens are `T`, as a type: `Comma`, `OpenParen`.
///
/// The marks of [`tokora::punct`](crate::punct) are ones for each language whose kinds can be made
/// of them, by `impl From<Comma> for Kind`. A mark of one's own implements this.
pub trait Punct<'inp, T: Token<'inp>> {
  /// The mark with its span: `Comma<Span, (), Lang>`.
  type At<S, Lang: ?Sized>;

  /// What it is called in an error: `COMMA`.
  fn name() -> CowStr;

  /// What it is, in a sentence: `` The `,` punctuator. `` for the ready ones.
  #[inline]
  fn description() -> Option<CowStr> {
    None
  }

  /// The kind of its token.
  fn kind() -> T::Kind;

  /// Whether a token of this kind is the mark. A mark that more than one kind stands for, as a
  /// line's end or a `;`, says so here, and every parser of the mark asks here;
  /// [`kind`](Self::kind) is then the one that an error names.
  #[inline(always)]
  fn eval(kind: &T::Kind) -> bool {
    Self::kind() == *kind
  }

  /// The error for a token that stands where the mark has to.
  #[inline]
  fn unexpected_token<S, Lang: ?Sized>(
    token: Spanned<T, S>,
  ) -> UnexpectedToken<'inp, T, T::Kind, S, Lang> {
    let (span, token) = token.into_components();
    UnexpectedToken::expected_one(span, Self::kind()).with_found(token)
  }

  /// The mark at a place.
  fn at<S, Lang: ?Sized>(span: S) -> Self::At<S, Lang>;
}

/// A pair of marks that encloses something, as a type: `Paren`, `Brace`.
///
/// The ready ones are pairs in each language whose kinds can be made of their marks. A pair of one's own
/// is one for the tokens that it is implemented for: a grammar over other tokens does not compile with
/// it. So a token type of its own keeps the marks of a language apart from those of another, and two
/// languages over one type of token share them. The mark that comes out of a parse has the language of
/// that parse.
pub trait Pair<'inp, T: Token<'inp>> {
  /// The one that opens.
  type Open: Punct<'inp, T>;
  /// The one that closes.
  type Close: Punct<'inp, T>;

  /// Which pair it is, for an error that tells pairs apart.
  const KIND: DelimiterKind;

  /// How it is written, or called, in an error.
  fn name() -> CowStr;

  /// Whether a token of this kind opens the pair: [`Open`](Self::Open)'s [`eval`](Punct::eval),
  /// if the pair says nothing else. Every parser of the pair asks here.
  #[inline(always)]
  fn is_open(kind: &T::Kind) -> bool {
    <Self::Open as Punct<'inp, T>>::eval(kind)
  }

  /// Whether a token of this kind closes the pair.
  #[inline(always)]
  fn is_close(kind: &T::Kind) -> bool {
    <Self::Close as Punct<'inp, T>>::eval(kind)
  }

  /// The error for a token that stands where the pair has to open.
  #[inline]
  fn unexpected_open_token<S, Lang: ?Sized>(
    token: Spanned<T, S>,
  ) -> UnexpectedToken<'inp, T, T::Kind, S, Lang> {
    <Self::Open as Punct<'inp, T>>::unexpected_token(token)
  }

  /// The error for a token that stands where the pair has to close.
  #[inline]
  fn unexpected_close_token<S, Lang: ?Sized>(
    token: Spanned<T, S>,
  ) -> UnexpectedToken<'inp, T, T::Kind, S, Lang> {
    <Self::Close as Punct<'inp, T>>::unexpected_token(token)
  }
}

/// A token with its span that has to be a certain mark: what a grammar asks of a token that it has
/// taken already.
///
/// ```ignore
/// let colon = token.expect_punct::<Colon>().map_err(Failure::new::<UnexpectedTokenOf<'_, C>>)?;
/// ```
pub trait ExpectPunct<'inp, T: Token<'inp>, S>: Sized {
  /// The token, if it is a `P`; [`P`'s error](Punct::unexpected_token) otherwise.
  #[inline]
  fn expect_punct<P>(self) -> Result<Self, UnexpectedToken<'inp, T, T::Kind, S>>
  where
    P: Punct<'inp, T>,
  {
    self.expect_punct_of::<P, ()>()
  }

  /// [`expect_punct`](Self::expect_punct) with the error of the language `Lang`.
  fn expect_punct_of<P, Lang: ?Sized>(
    self,
  ) -> Result<Self, UnexpectedToken<'inp, T, T::Kind, S, Lang>>
  where
    P: Punct<'inp, T>;
}

impl<'inp, T: Token<'inp>, S> ExpectPunct<'inp, T, S> for Spanned<T, S> {
  #[inline]
  fn expect_punct_of<P, Lang: ?Sized>(
    self,
  ) -> Result<Self, UnexpectedToken<'inp, T, T::Kind, S, Lang>>
  where
    P: Punct<'inp, T>,
  {
    if P::eval(&self.data().kind()) {
      Ok(self)
    } else {
      Err(P::unexpected_token(self))
    }
  }
}

macro_rules! pairs {
  ($($name:ident: $open:ident $close:ident;)+) => {$(
    impl<'inp, T, S, C, Lang> Pair<'inp, T> for $name<S, C, Lang>
    where
      T: Token<'inp>,
      $open: Punct<'inp, T>,
      $close: Punct<'inp, T>,
      Lang: ?Sized,
    {
      type Open = $open;
      type Close = $close;

      const KIND: DelimiterKind = DelimiterKind::$name;

      #[inline]
      fn name() -> CowStr {
        CowStr::from_static($name::raw())
      }
    }
  )+};
}

pairs! {
  Paren: OpenParen CloseParen;
  Bracket: OpenBracket CloseBracket;
  Brace: OpenBrace CloseBrace;
  Angle: OpenAngle CloseAngle;
}
