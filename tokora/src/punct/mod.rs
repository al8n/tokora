mod traits;

pub use traits::{ExpectPunct, Pair, Punct};

/// The carriage return newline (`\r\n`) punctuator.
pub type Crnl<S, C = (), Lang = ()> = CarriageReturnNewline<S, C, Lang>;

/// Defines punctuation marks: a type for each, with its name in errors and how it is written.
///
/// Such a mark is a [`Punct`](crate::punct::Punct) of every language whose kinds can be made of
/// it, by `impl From<LAngle> for Kind`. A mark that several kinds stand for is a type of one's own
/// that implements the trait.
///
/// # Examples
/// ```rust
/// use tokora::punctuator;
///
/// punctuator! {
///   (LAngle, "L_ANGLE", "<"),
///   (RAngle, "R_ANGLE", ">"),
/// }
/// ```
#[macro_export]
macro_rules! punctuator {
  ($(
    $(#[$attr:meta])*
    ($name:ident, $syntax_tree_display: literal, $punct:literal)),+$(,)?
  ) => {
    $crate::__private::paste::paste! {
      $(
        $(#[$attr])*
        #[doc = "The `" $punct "` punctuator"]
        #[derive(::core::fmt::Debug, ::core::clone::Clone, ::core::marker::Copy, ::core::cmp::PartialEq, ::core::cmp::Eq, ::core::hash::Hash)]
        pub struct $name<S = (), C = (), Lang: ?::core::marker::Sized = ()> {
          span: S,
          source: C,
          _lang: ::core::marker::PhantomData<Lang>,
        }

        impl $name<()> {
          #[doc = "A unit instance of the `" $punct "` punctuator."]
          pub const UNIT: Self = {
            ::core::assert!(::core::mem::size_of::<Self>() == 0);
            ::core::assert!(::core::mem::align_of::<Self>() == 1);

            Self::new(())
          };

          #[doc = "Returns a unit instance of the `" $punct "` punctuator."]
          #[inline(always)]
          pub const fn unit() -> Self {
            Self::UNIT
          }
        }

        impl $name {
          #[doc = "Returns the raw string literal of the `" $punct "` punctuator."]
          #[inline]
          pub const fn raw() -> &'static ::core::primitive::str {
            $punct
          }
        }

        impl<S> $name<S> {
          /// Creates a new punctuator with the given span.
          #[inline(always)]
          pub const fn new(span: S) -> Self {
            Self { span, source: (), _lang: ::core::marker::PhantomData }
          }
        }

        impl<S, C> $name<S, C> {
          #[doc = "Creates a new `" $punct "` punctuator with the given span and content."]
          #[inline(always)]
          pub const fn with_content(span: S, content: C) -> Self {
            Self { span, source: content, _lang: ::core::marker::PhantomData }
          }
        }

        impl<S, C, Lang: ?::core::marker::Sized> $name<S, C, Lang> {
          #[doc = "Changes the language type of the `" $punct "` punctuator."]
          #[inline]
          pub fn change_language<N: ?::core::marker::Sized>(self) -> $name<S, C, N> {
            $name { span: self.span, source: self.source, _lang: ::core::marker::PhantomData }
          }

          #[doc = "Changes the language type of the `" $punct "` punctuator."]
          #[inline]
          pub const fn change_language_const<N: ?::core::marker::Sized>(self) -> $name<S, C, N>
          where
            S: ::core::marker::Copy,
            C: ::core::marker::Copy,
          {
            $name { span: self.span, source: self.source, _lang: ::core::marker::PhantomData }
          }

          #[doc = "Returns the raw string literal of the `" $punct "` punctuator."]
          #[inline]
          pub const fn as_str(&self) -> &'static ::core::primitive::str {
            <$name>::raw()
          }

          #[doc = "Returns the span of the `" $punct "` punctuator."]
          #[inline]
          pub const fn span(&self) -> &S {
            &self.span
          }

          #[doc = "Returns a reference to the content of the `" $punct "` punctuator."]
          #[inline]
          pub const fn content(&self) -> &C {
            &self.source
          }
        }

        impl<'inp, T, S, C, Lang> $crate::punct::Punct<'inp, T> for $name<S, C, Lang>
        where
          T: $crate::Token<'inp>,
          T::Kind: ::core::convert::From<$name>,
          Lang: ?::core::marker::Sized,
        {
          type At<Where, Of: ?::core::marker::Sized> = $name<Where, (), Of>;

          #[inline]
          fn name() -> $crate::__private::utils::CowStr {
            $crate::__private::utils::CowStr::from_static($syntax_tree_display)
          }

          #[inline]
          fn description() -> ::core::option::Option<$crate::__private::utils::CowStr> {
            ::core::option::Option::Some($crate::__private::utils::CowStr::from_static(
              ::core::concat!("The `", $punct, "` punctuator."),
            ))
          }

          #[inline(always)]
          fn kind() -> T::Kind {
            <T::Kind as ::core::convert::From<$name>>::from($name::UNIT)
          }

          #[inline(always)]
          fn at<Where, Of: ?::core::marker::Sized>(span: Where) -> $name<Where, (), Of> {
            $name::new(span).change_language()
          }
        }

        impl<S, C, Lang: ?::core::marker::Sized> ::core::cmp::PartialEq<::core::primitive::str> for $name<S, C, Lang> {
          #[inline]
          fn eq(&self, other: &::core::primitive::str) -> bool {
            self.as_str().eq(other)
          }
        }

        impl<S, C, Lang: ?::core::marker::Sized> ::core::cmp::PartialOrd<::core::primitive::str> for $name<S, C, Lang> {
          #[inline]
          fn partial_cmp(&self, other: &::core::primitive::str) -> ::core::option::Option<::core::cmp::Ordering> {
            self.as_str().partial_cmp(other)
          }
        }

        impl<S, C, Lang: ?::core::marker::Sized> ::core::cmp::PartialEq<$name<S, C, Lang>> for ::core::primitive::str {
          #[inline]
          fn eq(&self, other: &$name<S, C, Lang>) -> bool {
            self.eq(other.as_str())
          }
        }

        impl<S, C, Lang: ?::core::marker::Sized> ::core::cmp::PartialOrd<$name<S, C, Lang>> for ::core::primitive::str {
          #[inline]
          fn partial_cmp(&self, other: &$name<S, C, Lang>) -> ::core::option::Option<::core::cmp::Ordering> {
            self.partial_cmp(other.as_str())
          }
        }

        impl<S, C, Lang: ?::core::marker::Sized> ::core::borrow::Borrow<::core::primitive::str> for $name<S, C, Lang> {
          #[inline]
          fn borrow(&self) -> &::core::primitive::str {
            self.as_str()
          }
        }

        impl<S, C, Lang: ?::core::marker::Sized> ::core::convert::AsRef<::core::primitive::str> for $name<S, C, Lang> {
          #[inline]
          fn as_ref(&self) -> &::core::primitive::str {
            self.as_str()
          }
        }

        impl<S, C, Lang: ?::core::marker::Sized> $crate::__private::span::AsSpan<S> for $name<S, C, Lang> {
          #[inline]
          fn as_span(&self) -> &S {
            self.span()
          }
        }

        impl<S, C, Lang: ?::core::marker::Sized> $crate::__private::span::IntoSpan<S> for $name<S, C, Lang> {
          #[inline]
          fn into_span(self) -> S {
            self.span
          }
        }

        impl<S, C, Lang: ?::core::marker::Sized> $crate::__private::utils::IntoComponents for $name<S, C, Lang> {
          type Components = (S, C);

          #[inline]
          fn into_components(self) -> Self::Components {
            (self.span, self.source)
          }
        }

        impl<S, C, Lang: ?::core::marker::Sized> ::core::fmt::Display for $name<S, C, Lang> {
          #[inline(always)]
          fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
            ::core::fmt::Display::fmt($punct, f)
          }
        }

        impl<S, C, Lang: ?::core::marker::Sized> $crate::__private::utils::DisplayHuman for $name<S, C, Lang> {
          #[inline]
          fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
            ::core::fmt::Display::fmt(self, f)
          }
        }

        impl<S, C, Lang: ?::core::marker::Sized> $crate::__private::utils::DisplayCompact for $name<S, C, Lang> {
          type Options = ();

          #[inline]
          fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>, _: &Self::Options) -> ::core::fmt::Result {
            ::core::fmt::Display::fmt(self, f)
          }
        }

        impl<S, C, Lang: ?::core::marker::Sized> $crate::__private::utils::DisplayPretty for $name<S, C, Lang> {
          type Options = ();

          #[inline]
          fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>, _: &Self::Options) -> ::core::fmt::Result {
            ::core::fmt::Display::fmt(self, f)
          }
        }
      )*
    }
  };
}

punctuator! {
  // Delimiters
  #[doc(alias = "LessThan")]
  (OpenAngle, "OPEN_ANGLE", "<"),
  #[doc(alias = "GreaterThan")]
  (CloseAngle, "CLOSE_ANGLE", ">"),
  #[doc = "The angle-bracket (`<>`) delimiter pair. Its `Delimiter` impl is provided for symmetry with the other builtin delimiter pairs and is currently exercised only through the error-type aliases."]
  (Angle, "ANGLE", "<>"),
  (OpenBrace, "OPEN_BRACE", "{"),
  (CloseBrace, "CLOSE_BRACE", "}"),
  (OpenParen, "OPEN_PAREN", "("),
  (CloseParen, "CLOSE_PAREN", ")"),
  (Paren, "PAREN", "()"),
  (Brace, "BRACE", "{}"),
  (Bracket, "BRACKET", "[]"),
  (OpenBracket, "OPEN_BRACKET", "["),
  (CloseBracket, "CLOSE_BRACKET", "]"),

  // ASCII Punctuation
  (At, "AT", "@"),
  (Asterisk, "ASTERISK", "*"),
  #[doc(alias = "And")]
  (Ampersand, "AMPERSAND", "&"),
  (Apostrophe, "APOSTROPHE", "'"),
  (Backtick, "BACKTICK", "`"),
  (Backslash, "BACKSLASH", "\\"),
  #[doc(alias = "BitXor")]
  (Caret, "CARET", "^"),
  (Comma, "COMMA", ","),
  (Colon, "COLON", ":"),
  (Dot, "DOT", "."),
  (Dollar, "DOLLAR", "$"),
  (DoubleQuote, "DOUBLE_QUOTE", "\""),
  (Equal, "EQUAL", "="),
  #[doc(alias = "Bang")]
  (Exclamation, "EXCLAMATION", "!"),
  (Hash, "HASH", "#"),
  #[doc(alias = "Minus")]
  (Hyphen, "HYPHEN", "-"),
  (Pipe, "PIPE", "|"),
  (Plus, "PLUS", "+"),
  (Percent, "PERCENT", "%"),
  (Question, "QUESTION", "?"),
  (Slash, "SLASH", "/"),
  (Semicolon, "SEMICOLON", ";"),
  (Tilde, "TILDE", "~"),
  (Underscore, "UNDERSCORE", "_"),

  // Multi-character Punctuators
  #[doc(alias = "ThinArrow")]
  (Arrow, "ARROW", "->"),
  (FatArrow, "FAT_ARROW", "=>"),
  #[doc(alias = "PipeForward")]
  (PipeArrow, "PIPE_ARROW", "|>"),

  // Equal related
  #[doc(alias = "ColonAssign")]
  #[doc(alias = "ShortDeclaration")]
  #[doc(alias = "ColonEquals")]
  (ColonEqual, "COLON_EQUAL", ":="),
  (LogicalEqual, "LOGICAL_EQUAL", "=="),
  (LogicalNotEqual, "LOGICAL_NOT_EQUAL", "!="),
  (StrictEqual, "STRICT_EQUAL", "==="),
  (StrictNotEqual, "STRICT_NOT_EQUAL", "!=="),
  (LessThanOrEqual, "LESS_THAN_OR_EQUAL", "<="),
  (GreaterThanOrEqual, "GREATER_THAN_OR_EQUAL", ">="),
  (StrictLessThanOrEqual, "STRICT_LESS_THAN_OR_EQUAL", "<=="),
  (StrictGreaterThanOrEqual, "STRICT_GREATER_THAN_OR_EQUAL", ">=="),

  #[doc(alias = "AddAssign")]
  (PlusEqual, "PLUS_EQUAL", "+="),
  #[doc(alias = "SubAssign")]
  (HyphenEqual, "HYPHEN_EQUAL", "-="),
  #[doc(alias = "MulAssign")]
  (AsteriskEqual, "ASTERISK_EQUAL", "*="),
  #[doc(alias = "ExponentiationAssign")]
  (ExponentiationEqual, "EXPONENTIATION_EQUAL", "**="),
  #[doc(alias = "DivAssign")]
  (SlashEqual, "SLASH_EQUAL", "/="),
  (BackslashEqual, "BACKSLASH_EQUAL", "\\="),
  #[doc(alias = "RemAssign")]
  (PercentEqual, "PERCENT_EQUAL", "%="),
  #[doc(alias = "AndAssign")]
  (AmpersandEqual, "AMPERSAND_EQUAL", "&="),
  #[doc(alias = "OrAssign")]
  (PipeEqual, "PIPE_EQUAL", "|="),
  #[doc(alias = "XorAssign")]
  (CaretEqual, "CARET_EQUAL", "^="),
  #[doc(alias = "ShlAssign")]
  (ShlEqual, "SHL_EQUAL", "<<="),
  #[doc(alias = "ShrAssign")]
  (ShrEqual, "SHR_EQUAL", ">>="),
  #[doc(alias = "SarAssign")]
  (SarEqual, "SAR_EQUAL", ">>>="),


  (ShiftLeft, "SHL", "<<"),
  (ShiftRight, "SHR", ">>"),
  (ShiftArithmeticRight, "SAR", ">>>"),

  (Increment, "INCREMENT", "++"),
  (Decrement, "DECREMENT", "--"),
  (Exponentiation, "EXPONENTIATION", "**"),

  (LogicalAnd, "LOGICAL_AND", "&&"),
  (LogicalOr, "LOGICAL_OR", "||"),

  (DoubleColon, "DOUBLE_COLON", "::"),

  (Spread, "SPREAD", "..."),
  #[doc(alias = "NullishCoalescing")]
  (NullCoalesce, "NULL_COALESCE", "??"),
  (OptionalChain, "OPTIONAL_CHAIN", "?."),

  // Trivia
  (Tab, "TAB", "\t"),
  (Newline, "NEWLINE", "\n"),
  (CarriageReturn, "CARRIAGE_RETURN", "\r"),
  (CarriageReturnNewline, "CRLF", "\r\n"),
  (Space, "SPACE", " "),
  (Trivia, "TRIVIA", "any trivia characters"),
}

#[cfg(test)]
#[cfg(any(feature = "std", feature = "alloc"))]
mod tests;
