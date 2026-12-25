//! One token.
//!
//! What is wanted by its kind, as a mark, as a name or as a word stays where it stands when it is
//! something else: whoever recovers finds it there. [`expect`] takes what it does not want, and [`any`]
//! takes everything.

use core::marker::PhantomData;

use super::*;
use crate::{
  error::{TokenHint, UnexpectedEot, UnexpectedToken},
  next::{
    input::{Kind, Sp, Text, Tok},
    keyword::Reserved,
    problem::{UnexpectedEndOf, UnexpectedTokenOf},
    punct::Punct,
  },
  parse::Check,
  span::Spanned,
  token::{IdentifierToken, KeywordToken},
  types::{Ident, Keyword},
  utils::{Equivalent, Expected},
};

type Spelled<'inp, C> = Spanned<Tok<'inp, C>, Sp<'inp, C>>;

/// The next token, whatever it is, or the error for the end of the text.
#[inline(always)]
fn next<'inp, C>(inp: &mut Input<'inp, C>) -> PResult<'inp, Spelled<'inp, C>, C>
where
  C: Context<'inp>,
  C::Error: From<UnexpectedEndOf<'inp, C>>,
{
  match inp.next()? {
    Some(token) => Ok(token),
    None => Err(ended(inp)),
  }
}

/// The error for the end of the text.
#[cold]
fn ended<'inp, C>(inp: &Input<'inp, C>) -> FailureOf<'inp, C>
where
  C: Context<'inp>,
  C::Error: From<UnexpectedEndOf<'inp, C>>,
{
  let end = UnexpectedEot::maybe_expected_of(inp.end_of_source(), None, TokenHint, None);
  Failure::new::<UnexpectedEndOf<'inp, C>>(end)
}

/// The error for a token that the grammar does not want here.
#[cold]
#[inline(never)]
fn unexpected<'inp, C>(
  token: Spelled<'inp, C>,
  expected: Option<Expected<'inp, Kind<'inp, C>>>,
) -> FailureOf<'inp, C>
where
  C: Context<'inp>,
  C::Error: From<UnexpectedTokenOf<'inp, C>>,
{
  let unexpected = UnexpectedToken::maybe_expected_of(token.span, expected);
  Failure::new::<UnexpectedTokenOf<'inp, C>>(unexpected.with_found(token.data))
}

/// The error for a next token that is no name, or not the word: it stays. No kind is named, since a
/// token says that it is a name, and not of which kind names are.
#[cold]
#[inline(never)]
fn no_name<'inp, C>(inp: &mut Input<'inp, C>) -> FailureOf<'inp, C>
where
  C: Context<'inp>,
  C::Error: From<UnexpectedTokenOf<'inp, C>> + From<UnexpectedEndOf<'inp, C>>,
{
  let found = inp.peek_head_map(|token| Spanned::new(token.span.clone(), token.data.clone()));
  match found {
    Ok(Some(found)) => unexpected::<C>(found, None),
    Ok(None) => ended(inp),
    Err(failure) => failure,
  }
}

// ── what a classifier says ─────────────────────────────────────────────────────────────────────

/// See [`expect`] and [`try_expect`].
#[derive(Debug)]
pub struct Expect<Is, C> {
  is: Is,
  _context: PhantomData<fn(C)>,
}

/// The next token, if `is` accepts it, or an error that says what was expected. **The token is taken
/// either way**: where it has to stay for a recovery, [`just`] and [`try_expect`] leave it.
///
/// `is` is a [`Check`]: a function over the token, or a punctuation mark such as `Comma`.
#[inline]
pub const fn expect<Is, C>(is: Is) -> Expect<Is, C> {
  Expect {
    is,
    _context: PhantomData,
  }
}

/// The next token if `is` accepts it, or [`Decline`](ParseAttempt::Decline).
#[inline]
pub const fn try_expect<Is, C>(is: Is) -> Expect<Is, C> {
  expect(is)
}

impl<'inp, C, Is> ParseInput<'inp, C> for Expect<Is, C>
where
  C: Context<'inp>,
  C::Error: From<UnexpectedTokenOf<'inp, C>> + From<UnexpectedEndOf<'inp, C>>,
  Is: Check<Tok<'inp, C>, Result<(), Expected<'inp, Kind<'inp, C>>>>,
{
  type Output = Tok<'inp, C>;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Self::Output, C> {
    let token = next(inp)?;
    match self.is.check(&token.data) {
      Ok(()) => Ok(token.data),
      Err(expected) => Err(unexpected::<C>(token, Some(expected))),
    }
  }
}

impl<'inp, C, Is> TryParseInput<'inp, C> for Expect<Is, C>
where
  C: Context<'inp>,
  Is: Check<Tok<'inp, C>, bool>,
{
  type Output = Tok<'inp, C>;

  #[inline]
  fn try_parse_input(
    &mut self,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, ParseAttempt<Self::Output>, C> {
    let token = inp.try_expect(|token| self.is.check(token.data))?;
    Ok(token.map(|token| token.data).into())
  }
}

/// See [`any`].
#[derive(Debug)]
pub struct Any<C>(PhantomData<fn(C)>);

/// The next token, whatever it is.
#[inline]
pub const fn any<C>() -> Any<C> {
  Any(PhantomData)
}

impl<'inp, C> ParseInput<'inp, C> for Any<C>
where
  C: Context<'inp>,
  C::Error: From<UnexpectedEndOf<'inp, C>>,
{
  type Output = Tok<'inp, C>;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Self::Output, C> {
    next(inp).map(|token| token.data)
  }
}

/// The kind of the next token, which stays. `None` is the end of the text.
#[inline]
pub fn peek_kind<'inp, C: Context<'inp>>(
  inp: &mut Input<'inp, C>,
) -> PResult<'inp, Option<Kind<'inp, C>>, C> {
  inp.peek()
}

// ── a kind, and a mark as a type ───────────────────────────────────────────────────────────────

/// See [`just`].
#[derive(Debug)]
pub struct Just<K, C> {
  kind: K,
  _context: PhantomData<fn(C)>,
}

/// The next token, which has to be of this kind. Gives its span. Any other is the error, and stays.
#[inline]
pub const fn just<K, C>(kind: K) -> Just<K, C> {
  Just {
    kind,
    _context: PhantomData,
  }
}

impl<'inp, C> ParseInput<'inp, C> for Just<Kind<'inp, C>, C>
where
  C: Context<'inp>,
  C::Error: From<UnexpectedTokenOf<'inp, C>> + From<UnexpectedEndOf<'inp, C>>,
{
  type Output = Sp<'inp, C>;

  #[inline(always)]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Self::Output, C> {
    inp.expect(self.kind)
  }
}

impl<'inp, C: Context<'inp>> TryParseInput<'inp, C> for Just<Kind<'inp, C>, C> {
  type Output = Sp<'inp, C>;

  #[inline(always)]
  fn try_parse_input(
    &mut self,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, ParseAttempt<Self::Output>, C> {
    inp.eat(self.kind).map(Into::into)
  }
}

/// See [`punct`].
#[derive(Debug)]
pub struct Mark<P, C>(PhantomData<fn(P, C)>);

/// A punctuation mark: `punct::<Comma, _>()`. Gives the mark with its span. Any other token is the
/// error, and stays.
///
/// As a parser that may decline, `punct::<Comma, _>().opt()`, it takes the mark if it is there.
#[inline]
pub const fn punct<P, C>() -> Mark<P, C> {
  Mark(PhantomData)
}

impl<'inp, C, P> ParseInput<'inp, C> for Mark<P, C>
where
  C: Context<'inp>,
  C::Error: From<UnexpectedTokenOf<'inp, C>> + From<UnexpectedEndOf<'inp, C>>,
  P: Punct<'inp, Tok<'inp, C>>,
{
  type Output = P::At<Sp<'inp, C>, C::Lang>;

  #[inline(always)]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Self::Output, C> {
    match inp.eat_if(P::eval)? {
      Some(span) => Ok(P::at(span)),
      None => Err(inp.unexpected_by(P::kind(), P::unexpected_token)),
    }
  }
}

impl<'inp, C, P> TryParseInput<'inp, C> for Mark<P, C>
where
  C: Context<'inp>,
  P: Punct<'inp, Tok<'inp, C>>,
{
  type Output = P::At<Sp<'inp, C>, C::Lang>;

  #[inline(always)]
  fn try_parse_input(
    &mut self,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, ParseAttempt<Self::Output>, C> {
    Ok(inp.eat_if(P::eval)?.map(P::at).into())
  }
}

// ── names and words ────────────────────────────────────────────────────────────────────────────

/// See [`ident`].
#[derive(Debug)]
pub struct AnyName<C> {
  _context: PhantomData<fn(C)>,
}

/// See [`ident_except`].
#[derive(Debug)]
pub struct Name<'x, X, C> {
  except: &'x [X],
  _context: PhantomData<fn(C)>,
}

/// An identifier: a token that [says it is one](IdentifierToken::is_identifier), with its text. Any
/// other token is the error, and stays.
#[inline]
pub const fn ident<C>() -> AnyName<C> {
  AnyName {
    _context: PhantomData,
  }
}

/// An identifier whose text is none of `except`: GraphQL's enum values are all names but `true`,
/// `false` and `null`. Any other token is the error, and stays, as those names do.
#[inline]
pub const fn ident_except<X, C>(except: &[X]) -> Name<'_, X, C> {
  Name {
    except,
    _context: PhantomData,
  }
}

type IdentOf<'inp, C> = Ident<Text<'inp, C>, Sp<'inp, C>, <C as Context<'inp>>::Lang>;

impl<C> AnyName<C> {
  /// Every name is one: nothing is asked of its text.
  fn try_name<'inp>(&self, inp: &mut Input<'inp, C>) -> PResult<'inp, Option<IdentOf<'inp, C>>, C>
  where
    C: Context<'inp>,
    Tok<'inp, C>: IdentifierToken<'inp>,
  {
    let Some(head) = inp.head()? else {
      return Ok(None);
    };
    let text = head.text();
    let is_name = inp.head_satisfies(IdentifierToken::is_identifier)?;
    Ok(is_name.then(|| Ident::new(inp.take(), text)))
  }
}

impl<'inp, C> ParseInput<'inp, C> for AnyName<C>
where
  C: Context<'inp>,
  C::Error: From<UnexpectedTokenOf<'inp, C>> + From<UnexpectedEndOf<'inp, C>>,
  Tok<'inp, C>: IdentifierToken<'inp>,
{
  type Output = IdentOf<'inp, C>;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Self::Output, C> {
    match self.try_name(inp)? {
      Some(name) => Ok(name),
      None => Err(no_name(inp)),
    }
  }
}

impl<'inp, C> TryParseInput<'inp, C> for AnyName<C>
where
  C: Context<'inp>,
  Tok<'inp, C>: IdentifierToken<'inp>,
{
  type Output = IdentOf<'inp, C>;

  #[inline]
  fn try_parse_input(
    &mut self,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, ParseAttempt<Self::Output>, C> {
    self.try_name(inp).map(Into::into)
  }
}

impl<X, C> Name<'_, X, C> {
  fn try_name<'inp>(&self, inp: &mut Input<'inp, C>) -> PResult<'inp, Option<IdentOf<'inp, C>>, C>
  where
    C: Context<'inp>,
    Tok<'inp, C>: IdentifierToken<'inp>,
    Text<'inp, C>: Equivalent<X>,
  {
    let Some(head) = inp.head()? else {
      return Ok(None);
    };
    let text = head.text();
    let is_name = !self.except.iter().any(|word| text.equivalent(word))
      && inp.head_satisfies(IdentifierToken::is_identifier)?;
    Ok(is_name.then(|| Ident::new(inp.take(), text)))
  }
}

impl<'inp, C, X> ParseInput<'inp, C> for Name<'_, X, C>
where
  C: Context<'inp>,
  C::Error: From<UnexpectedTokenOf<'inp, C>> + From<UnexpectedEndOf<'inp, C>>,
  Tok<'inp, C>: IdentifierToken<'inp>,
  Text<'inp, C>: Equivalent<X>,
{
  type Output = IdentOf<'inp, C>;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Self::Output, C> {
    match self.try_name(inp)? {
      Some(name) => Ok(name),
      None => Err(no_name(inp)),
    }
  }
}

impl<'inp, C, X> TryParseInput<'inp, C> for Name<'_, X, C>
where
  C: Context<'inp>,
  Tok<'inp, C>: IdentifierToken<'inp>,
  Text<'inp, C>: Equivalent<X>,
{
  type Output = IdentOf<'inp, C>;

  #[inline]
  fn try_parse_input(
    &mut self,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, ParseAttempt<Self::Output>, C> {
    self.try_name(inp).map(Into::into)
  }
}

/// See [`keyword`].
#[derive(Debug)]
pub struct Word<'x, X: ?Sized, C> {
  exact: Option<&'x X>,
  _context: PhantomData<fn(C)>,
}

/// A keyword: a token that [says it is one](KeywordToken::is_keyword). Gives the token. Any other is
/// the error, and stays.
#[inline]
pub const fn keyword<C>() -> Word<'static, str, C> {
  Word {
    exact: None,
    _context: PhantomData,
  }
}

/// The keyword that is `word`: `keyword_exact("fragment")`. Any other token is the error, and stays.
/// Where the word has a type of its own, [`reserved`] gives that.
#[inline]
pub const fn keyword_exact<X: ?Sized, C>(word: &X) -> Word<'_, X, C> {
  Word {
    exact: Some(word),
    _context: PhantomData,
  }
}

type KeywordOf<'inp, C> = Keyword<Tok<'inp, C>, Sp<'inp, C>, <C as Context<'inp>>::Lang>;

/// The next token, if it is a keyword, and the one that is spelled so if there is an `exact`.
#[inline]
fn word<'inp, C, X>(
  inp: &mut Input<'inp, C>,
  exact: Option<&X>,
) -> PResult<'inp, Option<Spelled<'inp, C>>, C>
where
  C: Context<'inp>,
  Tok<'inp, C>: KeywordToken<'inp>,
  X: ?Sized,
  str: Equivalent<X>,
{
  inp.try_expect(|token| {
    let word = token.data.keyword();
    word.is_some_and(|word| exact.is_none_or(|exact| word.equivalent(exact)))
  })
}

impl<'inp, C, X> ParseInput<'inp, C> for Word<'_, X, C>
where
  C: Context<'inp>,
  C::Error: From<UnexpectedTokenOf<'inp, C>> + From<UnexpectedEndOf<'inp, C>>,
  Tok<'inp, C>: KeywordToken<'inp>,
  X: ?Sized,
  str: Equivalent<X>,
{
  type Output = KeywordOf<'inp, C>;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Self::Output, C> {
    match word(inp, self.exact)? {
      Some(word) => Ok(Keyword::new(word.span, word.data)),
      None => Err(no_name(inp)),
    }
  }
}

impl<'inp, C, X> TryParseInput<'inp, C> for Word<'_, X, C>
where
  C: Context<'inp>,
  Tok<'inp, C>: KeywordToken<'inp>,
  X: ?Sized,
  str: Equivalent<X>,
{
  type Output = KeywordOf<'inp, C>;

  #[inline]
  fn try_parse_input(
    &mut self,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, ParseAttempt<Self::Output>, C> {
    let word = word(inp, self.exact)?;
    Ok(word.map(|word| Keyword::new(word.span, word.data)).into())
  }
}

/// See [`reserved`].
#[derive(Debug)]
pub struct ReservedWord<W, C>(PhantomData<fn(W, C)>);

/// The keyword that has the type `W`, made by [`keyword!`](crate::keyword): `reserved::<True, _>()`.
/// Gives the word with its span. Any other token is the error, and stays.
#[inline]
pub const fn reserved<W, C>() -> ReservedWord<W, C> {
  ReservedWord(PhantomData)
}

impl<'inp, C, W> ParseInput<'inp, C> for ReservedWord<W, C>
where
  C: Context<'inp>,
  C::Error: From<UnexpectedTokenOf<'inp, C>> + From<UnexpectedEndOf<'inp, C>>,
  Tok<'inp, C>: KeywordToken<'inp>,
  W: Reserved,
{
  type Output = W::At<Sp<'inp, C>, C::Lang>;

  #[inline]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Self::Output, C> {
    match word(inp, Some(W::WORD))? {
      Some(word) => Ok(W::at(word.span)),
      None => Err(no_name(inp)),
    }
  }
}

impl<'inp, C, W> TryParseInput<'inp, C> for ReservedWord<W, C>
where
  C: Context<'inp>,
  Tok<'inp, C>: KeywordToken<'inp>,
  W: Reserved,
{
  type Output = W::At<Sp<'inp, C>, C::Lang>;

  #[inline]
  fn try_parse_input(
    &mut self,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, ParseAttempt<Self::Output>, C> {
    Ok(
      word(inp, Some(W::WORD))?
        .map(|word| W::at(word.span))
        .into(),
    )
  }
}

// ── one of several kinds ───────────────────────────────────────────────────────────────────────

/// Takes the next token if its kind is in `table`, and gives what `project` makes of it. The body of
/// [`select!`](crate::next_select).
///
/// `project` may give the token back, when the table names a kind that it has no arm for: that is
/// the same error as a kind that is not in the table.
pub fn dispatch_take<'inp, C, T>(
  inp: &mut Input<'inp, C>,
  table: &'static [Kind<'inp, C>],
  project: impl FnOnce(Spelled<'inp, C>) -> Result<T, Spelled<'inp, C>>,
) -> PResult<'inp, T, C>
where
  C: Context<'inp>,
  C::Error: From<UnexpectedTokenOf<'inp, C>> + From<UnexpectedEndOf<'inp, C>>,
{
  match inp.peek()? {
    Some(kind) if table.contains(&kind) => {
      let token = inp.take_token(kind);
      project(token).map_err(|token| unexpected::<C>(token, Some(Expected::one_of(table))))
    }
    Some(kind) => {
      let found = inp.show(kind, |token| {
        Spanned::new(token.span.clone(), token.data.clone())
      });
      Err(unexpected::<C>(found, Some(Expected::one_of(table))))
    }
    None => {
      let (at, expected) = (inp.end_of_source(), Expected::one_of(table));
      let end = UnexpectedEot::maybe_expected_of(at, None, TokenHint, Some(expected));
      Err(Failure::new::<UnexpectedEndOf<'inp, C>>(end))
    }
  }
}

/// [`dispatch_take`] that declines when the next token's kind is not in the table. The body of
/// [`try_select!`](crate::next_try_select).
pub fn try_dispatch_take<'inp, C, T>(
  inp: &mut Input<'inp, C>,
  table: &'static [Kind<'inp, C>],
  project: impl FnOnce(Spelled<'inp, C>) -> Result<T, Spelled<'inp, C>>,
) -> PResult<'inp, ParseAttempt<T>, C>
where
  C: Context<'inp>,
  C::Error: From<UnexpectedTokenOf<'inp, C>>,
{
  match inp.peek()? {
    Some(kind) if table.contains(&kind) => {
      let token = inp.take_token(kind);
      let out = project(token);
      out
        .map(ParseAttempt::Accept)
        .map_err(|token| unexpected::<C>(token, Some(Expected::one_of(table))))
    }
    _ => Ok(ParseAttempt::Decline),
  }
}

#[doc(hidden)]
#[macro_export]
macro_rules! __next_select {
  ($run:path, $inp:expr, { $($kind:expr => ($span:pat, $pat:pat) => $body:expr),+ $(,)? }) => {
    $run($inp, &[$($kind),+], |token| match (token.span, token.data) {
      $( ($span, $pat) => ::core::result::Result::Ok($body), )+
      #[allow(unreachable_patterns)]
      (span, found) => ::core::result::Result::Err($crate::span::Spanned::new(span, found)),
    })
  };
}

/// Takes the next token by its kind: `kind => (span, token) => value`.
///
/// ```ignore
/// next_select!(inp, {
///   Kind::Int => (span, Token::Int(n)) => Value::Int(span, n),
///   Kind::Str => (span, Token::Str(s)) => Value::Str(span, s),
/// })
/// ```
#[doc(hidden)]
#[macro_export]
macro_rules! next_select {
  ($inp:expr, $arms:tt) => {
    $crate::__next_select!($crate::next::combinator::dispatch_take, $inp, $arms)
  };
}

/// [`next_select!`] that declines when no arm is for the next token.
#[doc(hidden)]
#[macro_export]
macro_rules! next_try_select {
  ($inp:expr, $arms:tt) => {
    $crate::__next_select!($crate::next::combinator::try_dispatch_take, $inp, $arms)
  };
}
