//! What a lexer made of one place: a token or its error.

use derive_more::{IsVariant, TryUnwrap, Unwrap};

use crate::Token;

/// The result of lexing a single token: either a successful token or an error.
///
/// `Lexed` represents the output of the lexing process for a single position in the input.
/// It can either be a successfully recognized [`Token`] with its span information, or a
/// lexing error that occurred at that position.
///
/// # Error Handling Strategy
///
/// `Lexed` enables **error recovery** during lexing by keeping errors in the token stream
/// rather than immediately aborting. This allows you to:
///
/// - Continue lexing after an error to find multiple issues in one pass
/// - Collect all lexing errors before reporting them to the user
/// - Implement "best-effort" parsing that tolerates some malformed input
/// - Provide better diagnostics by showing multiple errors at once
///
/// # Convenience Methods
///
/// Thanks to the `derive_more` macros, `Lexed` provides several utility methods:
///
/// - `is_token()` / `is_error()`: Check which variant this is
/// - `unwrap_token()` / `unwrap_error()`: Unwrap to get the inner value (panics if wrong variant)
/// - `try_unwrap_token()` / `try_unwrap_error()`: Safe unwrapping that returns `Option`
/// - `unwrap_token_ref()` / `unwrap_error_ref()`: Get a reference to the inner value
///
/// ## Examples
///
/// ## Basic Usage
///
/// ```rust,ignore
/// use tokora::{TokenExt, lexer::Lexed};
///
/// let mut lexer = logos::Lexer::<MyTokens>::new(input);
///
/// while let Some(lexed) = MyToken::lex(&mut lexer) {
///     match lexed {
///         Lexed::Token(spanned_token) => {
///             println!("Token: {:?} at {:?}", spanned_token.data(), spanned_token.span());
///         }
///         Lexed::Error(err) => {
///             eprintln!("Lexing error: {:?}", err);
///         }
///     }
/// }
/// ```
///
/// ## Error Collection
///
/// ```rust,ignore
/// let mut tokens = Vec::new();
/// let mut errors = Vec::new();
///
/// let mut lexer = logos::Lexer::<MyTokens>::new(input);
/// while let Some(lexed) = MyToken::lex(&mut lexer) {
///     match lexed {
///         Lexed::Token(tok) => tokens.push(tok),
///         Lexed::Error(err) => errors.push(err),
///     }
/// }
///
/// if !errors.is_empty() {
///     report_lexing_errors(&errors);
/// }
/// ```
///
/// ## Using Convenience Methods
///
/// ```rust,ignore
/// if lexed.is_token() {
///     let token = lexed.unwrap_token_ref();
///     process_token(token);
/// }
///
/// // Safe unwrapping
/// if let Some(token) = lexed.try_unwrap_token() {
///     use_token(token);
/// }
/// ```
#[derive(Debug, PartialEq, IsVariant, Unwrap, TryUnwrap)]
#[unwrap(ref, ref_mut)]
#[try_unwrap(ref, ref_mut)]
pub enum Lexed<'a, T: Token<'a>> {
  /// A successfully recognized token with its span information.
  Token(T),

  /// A lexing error that occurred during tokenization.
  ///
  /// The error type is determined by the Logos lexer's error type. It typically
  /// contains information about what went wrong and where in the input it occurred.
  Error(T::Error),
}

impl<'a, T> Clone for Lexed<'a, T>
where
  T: Token<'a>,
{
  #[inline(always)]
  fn clone(&self) -> Self {
    match self {
      Self::Token(tok) => Self::Token(tok.clone()),
      Self::Error(err) => Self::Error(err.clone()),
    }
  }
}

impl<'a, T> Copy for Lexed<'a, T>
where
  T: Token<'a> + Copy,
  T::Error: Copy,
{
}

impl<'a, T: Token<'a>> Lexed<'a, T> {
  /// Returns the contained [`Lexed::Token`] value, consuming the `self` value.
  ///
  /// # Panics
  ///
  /// Panics if the value is a [`Lexed::Error`] with a custom panic message provided by
  /// `msg`.
  #[inline(always)]
  #[track_caller]
  pub fn expect_token(self, msg: &str) -> T {
    match self {
      Self::Token(tok) => tok,
      Self::Error(_) => panic!("{msg}"),
    }
  }

  /// Returns the contained [`Lexed::Error`] value, consuming the `self` value.
  ///
  /// # Panics
  ///
  /// Panics if the value is a [`Lexed::Token`] with a custom panic message provided by
  /// `msg`.
  #[inline(always)]
  #[track_caller]
  pub fn expect_error(self, msg: &str) -> T::Error {
    match self {
      Self::Token(_) => panic!("{msg}"),
      Self::Error(err) => err,
    }
  }

  /// Returns the reference of the contained [`Lexed::Token`] value.
  ///
  /// # Panics
  ///
  /// Panics if the value is a [`Lexed::Error`] with a custom panic message provided by
  /// `msg`.
  #[inline(always)]
  #[track_caller]
  pub fn expect_token_ref(&self, msg: &str) -> &T {
    match self {
      Self::Token(tok) => tok,
      Self::Error(_) => panic!("{msg}"),
    }
  }

  /// Returns the reference of the contained [`Lexed::Error`] value.
  ///
  /// # Panics
  ///
  /// Panics if the value is a [`Lexed::Token`] with a custom panic message provided by
  /// `msg`.
  #[inline(always)]
  #[track_caller]
  pub fn expect_error_ref(&self, msg: &str) -> &T::Error {
    match self {
      Self::Token(_) => panic!("{msg}"),
      Self::Error(err) => err,
    }
  }

  /// Returns the mutable reference of the contained [`Lexed::Token`] value.
  ///
  /// # Panics
  ///
  /// Panics if the value is a [`Lexed::Error`] with a custom panic message provided by
  /// `msg`.
  #[inline(always)]
  #[track_caller]
  pub fn expect_token_mut(&mut self, msg: &str) -> &mut T {
    match self {
      Self::Token(tok) => tok,
      Self::Error(_) => panic!("{msg}"),
    }
  }

  /// Returns the mutable reference of the contained [`Lexed::Error`] value.
  ///
  /// # Panics
  ///
  /// Panics if the value is a [`Lexed::Token`] with a custom panic message provided by
  /// `msg`.
  #[inline(always)]
  #[track_caller]
  pub fn expect_error_mut(&mut self, msg: &str) -> &mut T::Error {
    match self {
      Self::Token(_) => panic!("{msg}"),
      Self::Error(err) => err,
    }
  }
}

impl<'a, T: 'a> core::fmt::Display for Lexed<'a, T>
where
  T: Token<'a> + core::fmt::Display,
  T::Error: core::fmt::Display,
{
  #[inline(always)]
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    match self {
      Self::Token(tok) => ::core::fmt::Display::fmt(tok, f),
      Self::Error(err) => err.fmt(f),
    }
  }
}

impl<'a, T: Token<'a>> From<Result<T, T::Error>> for Lexed<'a, T> {
  #[inline(always)]
  fn from(value: Result<T, T::Error>) -> Self {
    match value {
      Ok(tok) => Self::Token(tok),
      Err(err) => Self::Error(err),
    }
  }
}

impl<'a, T: Token<'a>> From<Lexed<'a, T>> for Result<T, T::Error> {
  #[inline(always)]
  fn from(value: Lexed<'a, T>) -> Self {
    match value {
      Lexed::Token(tok) => Ok(tok),
      Lexed::Error(err) => Err(err),
    }
  }
}

#[cfg(test)]
#[allow(warnings)]
mod tests;
