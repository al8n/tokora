//! Punctuation marks and pairs of them, as types.

use crate::{Token, delimiter::DelimiterKind, punct::*, utils::CowStr};

/// A punctuation mark of a language whose tokens are `T`, as a type: `Comma`, `OpenParen`.
///
/// The marks of [`tokora::punct`](crate::punct) are ones for each language whose kinds can be made
/// of them, by `impl From<Comma> for Kind`. A mark of one's own implements this.
pub trait Punct<'inp, T: Token<'inp>> {
  /// The mark with its span: `Comma<Span, (), Lang>`.
  type At<S, Lang: ?Sized>;

  /// How it is written, or called, in an error.
  fn name() -> CowStr;

  /// The kind of its token.
  fn kind() -> T::Kind;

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
}

macro_rules! marks {
  ($($name:ident)+) => {$(
    impl<'inp, T, S, C, Lang> Punct<'inp, T> for $name<S, C, Lang>
    where
      T: Token<'inp>,
      T::Kind: From<$name>,
      Lang: ?Sized,
    {
      type At<Where, Of: ?Sized> = $name<Where, (), Of>;

      #[inline]
      fn name() -> CowStr {
        CowStr::from_static($name::raw())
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
  )+};
}

marks! {
  OpenAngle CloseAngle OpenBrace CloseBrace OpenParen CloseParen OpenBracket CloseBracket
  Comma Semicolon Colon Dot Tilde Underscore Equal Hyphen Arrow FatArrow PipeArrow DoubleColon
  Spread Space Tab Newline CarriageReturn CarriageReturnNewline Pipe Ampersand Percent Slash
  Backslash Dollar Hash At Asterisk Apostrophe DoubleQuote Plus Exclamation Question Backtick Caret
  ColonEqual LogicalEqual LogicalNotEqual StrictEqual StrictNotEqual LessThanOrEqual
  GreaterThanOrEqual StrictLessThanOrEqual StrictGreaterThanOrEqual
  PlusEqual HyphenEqual AsteriskEqual ExponentiationEqual SlashEqual BackslashEqual PercentEqual
  AmpersandEqual PipeEqual CaretEqual ShlEqual ShrEqual SarEqual
  ShiftLeft ShiftRight ShiftArithmeticRight Increment Decrement Exponentiation LogicalAnd LogicalOr
  NullCoalesce OptionalChain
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
