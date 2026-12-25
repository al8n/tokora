//! Punctuation marks and pairs of them, as types.

use crate::{
  Token, delimiter::DelimiterKind, error::UnexpectedToken, punct::*, span::Spanned, utils::CowStr,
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

/// What the ready-made marks are called: their types in capitals, but for some.
macro_rules! called {
  ($name:ident) => {
    paste::paste! { stringify!([<$name:snake:upper>]) }
  };
  ($name:ident $word:literal) => {
    $word
  };
}

macro_rules! marks {
  ($($name:ident $written:literal $(= $word:literal)?)+) => {$(
    impl<'inp, T, S, C, Lang> Punct<'inp, T> for $name<S, C, Lang>
    where
      T: Token<'inp>,
      T::Kind: From<$name>,
      Lang: ?Sized,
    {
      type At<Where, Of: ?Sized> = $name<Where, (), Of>;

      #[inline]
      fn name() -> CowStr {
        CowStr::from_static(called!($name $($word)?))
      }

      #[inline]
      fn description() -> Option<CowStr> {
        Some(CowStr::from_static(concat!("The `", $written, "` punctuator.")))
      }

      #[inline(always)]
      fn kind() -> T::Kind {
        T::Kind::from($name::UNIT)
      }

      #[inline(always)]
      fn at<Where, Of: ?Sized>(span: Where) -> $name<Where, (), Of> {
        $name::new(span).change_language()
      }
    }
  )+

    #[cfg(test)]
    mod tests {
      use super::*;
      use crate::lexer::{DummyLexer, DummyToken};

      $(impl From<$name> for DummyToken {
        fn from(_: $name) -> Self {
          Self
        }
      })+

      #[test]
      fn each_mark_is_called_and_described_as_before() {
        $(
          let before = <$name as Punctuator<'_, DummyLexer>>::name();
          assert_eq!(<$name as Punct<'_, DummyToken>>::name().as_str(), before.as_str());
          let before = <$name as Punctuator<'_, DummyLexer>>::description();
          assert_eq!(
            <$name as Punct<'_, DummyToken>>::description().as_deref(),
            before.as_deref(),
          );
        )+
      }
    }
  };
}

marks! {
  OpenAngle "<" CloseAngle ">" OpenBrace "{" CloseBrace "}" OpenParen "(" CloseParen ")"
  OpenBracket "[" CloseBracket "]" Comma "," Semicolon ";" Colon ":" Dot "." Tilde "~"
  Underscore "_" Equal "=" Hyphen "-" Arrow "->" FatArrow "=>" PipeArrow "|>" DoubleColon "::"
  Spread "..." Space " " Tab "\t" Newline "\n" CarriageReturn "\r"
  CarriageReturnNewline "\r\n" = "CRLF" Pipe "|" Ampersand "&" Percent "%" Slash "/"
  Backslash "\\" Dollar "$" Hash "#" At "@" Asterisk "*" Apostrophe "'" DoubleQuote "\"" Plus "+"
  Exclamation "!" Question "?" Backtick "`" Caret "^" ColonEqual ":=" LogicalEqual "=="
  LogicalNotEqual "!=" StrictEqual "===" StrictNotEqual "!==" LessThanOrEqual "<="
  GreaterThanOrEqual ">=" StrictLessThanOrEqual "<==" StrictGreaterThanOrEqual ">=="
  PlusEqual "+=" HyphenEqual "-=" AsteriskEqual "*=" ExponentiationEqual "**=" SlashEqual "/="
  BackslashEqual "\\=" PercentEqual "%=" AmpersandEqual "&=" PipeEqual "|=" CaretEqual "^="
  ShlEqual "<<=" ShrEqual ">>=" SarEqual ">>>=" ShiftLeft "<<" = "SHL" ShiftRight ">>" = "SHR"
  ShiftArithmeticRight ">>>" = "SAR" Increment "++" Decrement "--" Exponentiation "**"
  LogicalAnd "&&" LogicalOr "||" NullCoalesce "??" OptionalChain "?."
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
