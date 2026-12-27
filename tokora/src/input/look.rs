//! Looks and takes, places, errors, the state, and levels.

use super::*;
#[cfg(any(feature = "std", feature = "alloc"))]
use crate::utils::CowSlice;
use crate::{
  Span,
  emitter::Answer,
  error::{TokenHint, UnexpectedEot, UnexpectedToken},
  parse::Check,
  parse::ParseState,
  problem::{Problem, UnexpectedEndOf, UnexpectedTokenOf},
  utils::Expected,
};

/// What has to stand at a place, as [`Input::unexpected`] is told: a kind, or any one of
/// `&[Kind::Comma, Kind::Close]`. A set that is worked out there is a `Vec`.
pub trait Wanted<K: Copy + 'static> {
  /// The same as an error holds it.
  fn expected<'a>(self) -> Expected<'a, K>;
}

impl<K: Copy + 'static> Wanted<K> for K {
  #[inline]
  fn expected<'a>(self) -> Expected<'a, K> {
    Expected::one(self)
  }
}

impl<K: Copy + 'static> Wanted<K> for &'static [K] {
  #[inline]
  fn expected<'a>(self) -> Expected<'a, K> {
    Expected::one_of(self)
  }
}

impl<K: Copy + 'static, const N: usize> Wanted<K> for &'static [K; N] {
  #[inline]
  fn expected<'a>(self) -> Expected<'a, K> {
    Expected::one_of(self)
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<K: Copy + 'static> Wanted<K> for std::vec::Vec<K> {
  fn expected<'a>(self) -> Expected<'a, K> {
    Expected::OneOf(CowSlice::from_std(std::borrow::Cow::Owned(self)))
  }
}

/// A token as it lies in the input: the next one, or one further on.
pub struct HeadRef<'a, 'inp, C: Context<'inp>> {
  pub(super) src: &'inp Src<'inp, C>,
  pub(super) kind: Kind<'inp, C>,
  pub(super) start: &'a Offset<'inp, C>,
  pub(super) end: &'a Offset<'inp, C>,
  pub(super) aside: &'a AsideOf<'inp, C>,
}

impl<'inp, C: Context<'inp>> HeadRef<'_, 'inp, C> {
  /// Its kind.
  #[inline(always)]
  pub const fn kind(&self) -> Kind<'inp, C> {
    self.kind
  }

  /// Its span.
  #[inline(always)]
  pub fn span(&self) -> Sp<'inp, C> {
    LexerOf::<'inp, C>::span(self.src, self.start.clone(), self.end.clone())
  }

  /// Its text.
  #[inline(always)]
  pub fn text(&self) -> Text<'inp, C> {
    text(self.src, self.start, self.end)
  }

  /// The token itself: made of its kind and text, or a copy of the one that the lexer left aside.
  #[inline]
  pub fn token(&self) -> Tok<'inp, C> {
    match self.aside {
      Aside::Token(token) => token.clone(),
      _ => LexerOf::<'inp, C>::token(self.kind, self.text()),
    }
  }
}

impl<'inp, C: Context<'inp>> fmt::Debug for HeadRef<'_, 'inp, C> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("HeadRef")
      .field("kind", &self.kind)
      .field("span", &self.span())
      .finish()
  }
}

/// A token with its span.
type Spelled<'inp, C> = Spanned<Tok<'inp, C>, Sp<'inp, C>>;

/// A token that is shown, with its span.
type Shown<'a, 'inp, C> = Spanned<&'a Tok<'inp, C>, &'a Sp<'inp, C>>;

/// # Looks
///
/// Once the next token is read, a look is a compare. `None` and `false` are answers: the token is
/// not there. A stop, and an error of the lexer's that the emitter did not take, is an `Err`.
impl<'inp, C: Context<'inp>> Input<'inp, C> {
  /// The kind of the next token. `None` is the end of the source and nothing else.
  #[inline(always)]
  pub fn peek(&mut self) -> PResult<'inp, Option<Kind<'inp, C>>, C> {
    if self.head == Head::Unread {
      self.read();
    }
    match self.head {
      Head::Token(kind) => Ok(Some(kind)),
      Head::End => Ok(None),
      Head::Unread | Head::Broken => Err(self.fail()),
    }
  }

  /// Is the next token of this kind?
  #[inline(always)]
  pub fn at(&mut self, kind: Kind<'inp, C>) -> PResult<'inp, bool, C> {
    if self.head == Head::Unread {
      self.read();
    }
    if self.head == Head::Token(kind) {
      return Ok(true);
    }
    if self.head == Head::Broken {
      return Err(self.fail());
    }
    Ok(false)
  }

  /// The next token as it lies there: its kind, its span, its text, and the token itself.
  #[inline]
  pub fn head(&mut self) -> PResult<'inp, Option<HeadRef<'_, 'inp, C>>, C> {
    let Some(kind) = self.peek()? else {
      return Ok(None);
    };
    if self.cold.lost {
      self.recall();
    }
    Ok(Some(HeadRef {
      src: self.src,
      kind,
      start: &self.start,
      end: &self.end,
      aside: &self.aside,
    }))
  }

  /// Shows the next token to `f`. It is made from its kind and its text, or is the one that the
  /// lexer left aside.
  #[inline]
  pub fn peek_head_map<O>(
    &mut self,
    f: impl FnOnce(Shown<'_, 'inp, C>) -> O,
  ) -> PResult<'inp, Option<O>, C> {
    Ok(self.peek()?.map(|kind| self.show(kind, f)))
  }

  /// Does the next token satisfy `pred`?
  #[inline]
  pub fn head_satisfies(
    &mut self,
    pred: impl FnOnce(&Tok<'inp, C>) -> bool,
  ) -> PResult<'inp, bool, C> {
    Ok(
      self
        .peek_head_map(|token| pred(token.data))?
        .unwrap_or(false),
    )
  }

  /// Is this the end of the source?
  #[inline(always)]
  pub fn is_end(&mut self) -> PResult<'inp, bool, C> {
    Ok(self.peek()?.is_none())
  }

  #[inline(always)]
  pub(crate) fn show<O>(
    &mut self,
    kind: Kind<'inp, C>,
    f: impl FnOnce(Shown<'_, 'inp, C>) -> O,
  ) -> O {
    if self.cold.lost {
      self.recall();
    }
    let span = self.head_span();
    match &self.aside {
      Aside::Token(token) => f(Spanned::new(&span, token)),
      _ => f(Spanned::new(&span, &self.token_of(kind))),
    }
  }

  /// The token that is made of the head's kind and text.
  #[inline(always)]
  fn token_of(&self, kind: Kind<'inp, C>) -> Tok<'inp, C> {
    LexerOf::<'inp, C>::token(kind, text(self.src, &self.start, &self.end))
  }

  /// Hands out the failure that waits at the head. An error is told once, and the stream goes on
  /// behind it. A stop stays.
  #[cold]
  #[inline(never)]
  pub(crate) fn fail(&mut self) -> FailureOf<'inp, C> {
    self.ask_about_the_limit();
    match self.cold.failure.take() {
      Some(Failure::Error(error)) => {
        match self.cold.stop.take() {
          Some(halt) => self.cold.failure = Some(Failure::Halt(halt)),
          None => self.head = Head::Unread,
        }
        Failure::Error(error)
      }
      Some(Failure::Halt(halt)) => {
        self.cold.failure = Some(Failure::Halt(halt.clone()));
        Failure::Halt(halt)
      }
      // A head is broken by a failure, and none is taken away but here.
      None => Failure::Halt(Halt::stopped(self.taken.clone(), 0)),
    }
  }
}

/// # Takes
impl<'inp, C: Context<'inp>> Input<'inp, C> {
  /// Takes the head and gives its span. To be called after a look that found a token.
  ///
  /// Where no token was found, nothing is taken, and nothing says so: the span is that of whatever was
  /// read last. A parser that does not know writes [`next`](Self::next) or [`eat`](Self::eat).
  #[inline(always)]
  pub fn take(&mut self) -> Sp<'inp, C> {
    if let Head::Token(kind) = self.head {
      self.taking(kind);
    }
    self.head_span()
  }

  // The one place that moves a parse forward: every way to take a token ends here. It writes the two
  // borders together, and behind the emitter, which may panic. Going back writes them in `install` alone.
  // A body of its own that wrote one of them, or both in front of something that panics, would be found by
  // no test.
  #[inline(always)]
  fn taking(&mut self, kind: Kind<'inp, C>) {
    trace!(self, "take {kind:?} {:?}..{:?}", self.start, self.end);
    self.emitter.token(kind, &self.start, &self.end);
    (self.last, self.taken) = (self.start.clone(), self.end.clone());
    self.head = Head::Unread;
  }

  /// [`at`](Self::at) for more than one kind: the head's kind, if `is` accepts it.
  #[inline(always)]
  pub(crate) fn at_if(
    &mut self,
    is: impl FnOnce(&Kind<'inp, C>) -> bool,
  ) -> PResult<'inp, Option<Kind<'inp, C>>, C> {
    if self.head == Head::Unread {
      self.read();
    }
    if let Head::Token(kind) = self.head
      && is(&kind)
    {
      return Ok(Some(kind));
    }
    if self.head == Head::Broken {
      return Err(self.fail());
    }
    Ok(None)
  }

  /// [`eat`](Self::eat) for more than one kind: takes the next token if `is` accepts its kind.
  #[inline(always)]
  pub(crate) fn eat_if(
    &mut self,
    is: impl FnOnce(&Kind<'inp, C>) -> bool,
  ) -> PResult<'inp, Option<Sp<'inp, C>>, C> {
    match self.at_if(is)? {
      Some(kind) => {
        self.taking(kind);
        Ok(Some(self.head_span()))
      }
      None => Ok(None),
    }
  }

  /// Takes the next token if it is of this kind.
  #[inline(always)]
  pub fn eat(&mut self, kind: Kind<'inp, C>) -> PResult<'inp, Option<Sp<'inp, C>>, C> {
    if self.at(kind)? {
      self.taking(kind);
      Ok(Some(self.head_span()))
    } else {
      Ok(None)
    }
  }

  /// Takes the next token, which has to be of this kind.
  #[inline(always)]
  pub fn expect(&mut self, kind: Kind<'inp, C>) -> PResult<'inp, Sp<'inp, C>, C>
  where
    C::Error: From<UnexpectedTokenOf<'inp, C>> + From<UnexpectedEndOf<'inp, C>>,
  {
    match self.eat(kind)? {
      Some(span) => Ok(span),
      None => Err(self.unexpected(kind)),
    }
  }

  /// The error for a next token that is not `wanted`, or for the end of the source there. `wanted` is a
  /// kind, or any one of `&[Kind::Comma, Kind::Close]`. The token stays.
  #[cold]
  #[inline(never)]
  pub fn unexpected(&mut self, wanted: impl Wanted<Kind<'inp, C>>) -> FailureOf<'inp, C>
  where
    C::Error: From<UnexpectedTokenOf<'inp, C>> + From<UnexpectedEndOf<'inp, C>>,
  {
    match self.peek() {
      Ok(Some(kind)) => {
        Failure::new::<UnexpectedTokenOf<'inp, C>>(self.unexpected_token(kind, wanted))
      }
      Ok(None) => Failure::new::<UnexpectedEndOf<'inp, C>>(self.unexpected_end(wanted)),
      Err(failure) => failure,
    }
  }

  /// What is wrong with the next token, which is not [`wanted`](Self::unexpected): for a parser that
  /// [tells](Self::problem) it and goes on. `None` is the end of the source. The token stays.
  pub fn unexpected_head(
    &mut self,
    wanted: impl Wanted<Kind<'inp, C>>,
  ) -> PResult<'inp, Option<UnexpectedTokenOf<'inp, C>>, C> {
    let head = self.peek()?;
    Ok(head.map(|kind| self.unexpected_token(kind, wanted)))
  }

  fn unexpected_token(
    &mut self,
    kind: Kind<'inp, C>,
    wanted: impl Wanted<Kind<'inp, C>>,
  ) -> UnexpectedTokenOf<'inp, C> {
    let found = self.show(kind, |token| token.data.clone());
    let span = self.head_span();
    UnexpectedToken::with_expected_of(span, wanted.expected()).with_found(found)
  }

  /// What is wrong with a source that ends where [`wanted`](Self::unexpected) has to stand.
  pub fn unexpected_end(&self, wanted: impl Wanted<Kind<'inp, C>>) -> UnexpectedEndOf<'inp, C> {
    let at = match self.head {
      Head::End => self.end_of_source(),
      _ => self.offset(),
    };
    UnexpectedEot::maybe_expected_of(at, None, TokenHint, Some(wanted.expected()))
  }

  /// [`unexpected`](Self::unexpected) with the error for the token that stands there made by
  /// `error`. Where the source has ended, `wanted` is named.
  #[cold]
  #[inline(never)]
  pub(crate) fn unexpected_by(
    &mut self,
    wanted: Kind<'inp, C>,
    error: impl FnOnce(Spelled<'inp, C>) -> UnexpectedTokenOf<'inp, C>,
  ) -> FailureOf<'inp, C>
  where
    C::Error: From<UnexpectedTokenOf<'inp, C>> + From<UnexpectedEndOf<'inp, C>>,
  {
    let kind = match self.peek() {
      Ok(Some(kind)) => kind,
      Ok(None) => return Failure::new::<UnexpectedEndOf<'inp, C>>(self.unexpected_end(wanted)),
      Err(failure) => return failure,
    };
    let found = self.show(kind, |token| token.data.clone());
    let found = Spanned::new(self.head_span(), found);
    Failure::new::<UnexpectedTokenOf<'inp, C>>(error(found))
  }

  /// Takes the next token.
  #[inline(always)]
  #[allow(clippy::should_implement_trait)]
  pub fn next(&mut self) -> PResult<'inp, Option<Spelled<'inp, C>>, C> {
    Ok(self.peek()?.map(|kind| self.take_token(kind)))
  }

  #[inline(always)]
  pub(crate) fn take_token(&mut self, kind: Kind<'inp, C>) -> Spelled<'inp, C> {
    if self.cold.lost {
      self.recall();
    }
    // The emitter hears of it first: if that panics, the head has all that it had.
    self.taking(kind);
    let token = match self.aside.take() {
      Aside::Token(token) => token,
      _ => self.token_of(kind),
    };
    Spanned::new(self.head_span(), token)
  }

  /// Takes the next token, which is of this kind, if `project` makes something of it. One that it gives
  /// back stays, with all that it had.
  #[inline]
  pub(crate) fn take_token_if<O>(
    &mut self,
    kind: Kind<'inp, C>,
    project: impl FnOnce(Spelled<'inp, C>) -> Result<O, Spelled<'inp, C>>,
  ) -> Option<O> {
    /// The token is out of the head. If a panic passes, whoever wants it next gets it once more.
    struct Out<'a, 'inp, C: Context<'inp>> {
      inp: &'a mut Input<'inp, C>,
      was_aside: bool,
    }
    impl<'inp, C: Context<'inp>> Drop for Out<'_, 'inp, C> {
      fn drop(&mut self) {
        if self.was_aside {
          self.inp.cool();
          self.inp.cold.lost = true;
        }
      }
    }
    if self.cold.lost {
      self.recall();
    }
    let (token, was_aside) = match self.aside.take() {
      Aside::Token(token) => (token, true),
      _ => (self.token_of(kind), false),
    };
    let token = Spanned::new(self.head_span(), token);
    let out = Out {
      inp: self,
      was_aside,
    };
    let made = project(token);
    if made.is_ok() {
      out.inp.taking(kind);
    }
    core::mem::forget(out);
    match made {
      Ok(made) => Some(made),
      Err(token) => {
        if was_aside {
          self.aside = Aside::Token(token.data);
        }
        None
      }
    }
  }

  /// Takes the next token if `pred` accepts it.
  #[inline]
  pub fn try_expect<P>(&mut self, pred: P) -> PResult<'inp, Option<Spelled<'inp, C>>, C>
  where
    P: FnOnce(Shown<'_, 'inp, C>) -> bool,
  {
    let Some(kind) = self.peek()? else {
      return Ok(None);
    };
    Ok(if self.show(kind, pred) {
      Some(self.take_token(kind))
    } else {
      None
    })
  }

  /// Takes the next token if it is the one that `what` stands for: `try_expect_is(Comma)`.
  #[inline]
  pub fn try_expect_is<P>(&mut self, what: P) -> PResult<'inp, Option<Spelled<'inp, C>>, C>
  where
    P: Check<Tok<'inp, C>, bool>,
  {
    self.try_expect(|token| what.check(token.data))
  }

  /// Takes the next token if `f` makes something of it.
  #[inline]
  pub fn try_expect_map<O, F>(&mut self, f: F) -> PResult<'inp, Option<(O, Spelled<'inp, C>)>, C>
  where
    F: FnOnce(Shown<'_, 'inp, C>) -> Option<O>,
  {
    let Some(kind) = self.peek()? else {
      return Ok(None);
    };
    Ok(self.show(kind, f).map(|out| (out, self.take_token(kind))))
  }

  /// Takes the next token if `f` answers. Its error ends the look, and the token stays.
  #[inline]
  pub fn try_expect_and_then<O, F>(
    &mut self,
    f: F,
  ) -> PResult<'inp, Option<(O, Spelled<'inp, C>)>, C>
  where
    F: FnOnce(Shown<'_, 'inp, C>) -> Option<Result<O, C::Error>>,
  {
    let Some(kind) = self.peek()? else {
      return Ok(None);
    };
    match self.show(kind, f) {
      Some(Ok(out)) => Ok(Some((out, self.take_token(kind)))),
      Some(Err(error)) => Err(Failure::Error(error)),
      None => Ok(None),
    }
  }

  /// Takes the next token if `classify` accepts it, and hands it to `project` by value. An error of
  /// `project` is an error and no refusal: the token is taken.
  #[inline]
  pub fn try_expect_take<O, F, P>(&mut self, classify: F, project: P) -> PResult<'inp, Option<O>, C>
  where
    F: FnOnce(Shown<'_, 'inp, C>) -> bool,
    P: FnOnce(Spelled<'inp, C>) -> PResult<'inp, O, C>,
  {
    match self.try_expect(classify)? {
      Some(token) => project(token).map(Some),
      None => Ok(None),
    }
  }
}

/// # Places
impl<'inp, C: Context<'inp>> Input<'inp, C> {
  /// The source.
  #[inline(always)]
  pub const fn source(&self) -> &'inp Src<'inp, C> {
    self.src
  }

  /// The span of the last token taken. Before the first one it is empty, where the parse began.
  #[inline]
  pub fn span(&self) -> Sp<'inp, C> {
    LexerOf::<'inp, C>::span(self.src, self.last.clone(), self.taken.clone())
  }

  /// The end of the last token taken.
  #[inline(always)]
  pub fn offset(&self) -> Offset<'inp, C> {
    self.taken.clone()
  }

  /// The start of the next token. At the end of the source it is the end of the last one taken, so
  /// that no blank text behind it belongs to a place.
  #[inline(always)]
  pub fn here(&mut self) -> PResult<'inp, Offset<'inp, C>, C> {
    Ok(match self.peek()? {
      Some(_) => self.start.clone(),
      None => self.taken.clone(),
    })
  }

  /// [`here`](Self::here), for the sake of a span alone. Where the parse is stopped, as at the end of a
  /// source that may go on, it is the end of the last token taken: a parser that takes nothing has not
  /// asked for the next token, and whoever does hears of the stop.
  ///
  /// An error is given, as by every look. It must not wait at the head: a stop is there again after a
  /// way back, and an error that nobody was handed is not.
  #[inline(always)]
  pub(crate) fn begins_at(&mut self) -> PResult<'inp, Offset<'inp, C>, C> {
    if self.head == Head::Unread {
      self.read();
    }
    match self.head {
      Head::Token(_) => Ok(self.start.clone()),
      Head::End => Ok(self.taken.clone()),
      Head::Unread | Head::Broken => self.begins_at_a_stop(),
    }
  }

  #[cold]
  fn begins_at_a_stop(&mut self) -> PResult<'inp, Offset<'inp, C>, C> {
    if let Some(Failure::Error(_)) = self.cold.failure {
      return Err(self.fail());
    }
    Ok(self.taken.clone())
  }

  /// Where the source ends, if [`peek`](Self::peek) has just said that it does.
  #[inline(always)]
  pub(crate) fn end_of_source(&self) -> Offset<'inp, C> {
    self.start.clone()
  }

  /// The span of the head, or of what was last read.
  #[inline(always)]
  pub(super) fn head_span(&self) -> Sp<'inp, C> {
    LexerOf::<'inp, C>::span(self.src, self.start.clone(), self.end.clone())
  }

  /// From `start` to the end of the last token taken. Nothing taken since `start` is an empty span
  /// there.
  #[inline(always)]
  pub fn since(&self, start: Offset<'inp, C>) -> Sp<'inp, C> {
    let end = self.end_since(&start);
    LexerOf::<'inp, C>::span(self.src, start, end)
  }

  #[inline(always)]
  fn end_since(&self, start: &Offset<'inp, C>) -> Offset<'inp, C> {
    if self.taken > *start {
      self.taken.clone()
    } else {
      start.clone()
    }
  }

  /// The text of a span.
  #[inline(always)]
  pub fn text(&self, span: &Sp<'inp, C>) -> Text<'inp, C> {
    text(self.src, span.start_ref(), span.end_ref())
  }

  /// The text from `start` to the end of the last token taken.
  #[inline(always)]
  pub fn text_since(&self, start: &Offset<'inp, C>) -> Text<'inp, C> {
    text(self.src, start, &self.end_since(start))
  }

  /// The view that a callback has, of what was taken since `start`: it reads and tells, and takes
  /// nothing.
  ///
  /// ```ignore
  /// let start = inp.here()?;
  /// let name = name(inp)?;
  /// check_name(&name, &mut inp.parse_state(start))?;
  /// ```
  #[inline(always)]
  pub const fn parse_state(&mut self, start: Offset<'inp, C>) -> ParseState<'_, 'inp, C> {
    ParseState::new(self, start)
  }

  /// What `f` gives, with the span from the first token that it takes to the last. If it takes none,
  /// the span is empty, and the next token need not be readable for that.
  #[inline]
  pub fn spanning<T>(
    &mut self,
    f: impl FnOnce(&mut Self) -> PResult<'inp, T, C>,
  ) -> PResult<'inp, Spanned<T, Sp<'inp, C>>, C> {
    let start = self.begins_at()?;
    let out = f(self)?;
    Ok(Spanned::new(self.since(start), out))
  }
}

/// # What is told
impl<'inp, C: Context<'inp>> Input<'inp, C> {
  /// Tells an error that the parse can go on after, unless the emitter ends it.
  #[inline]
  pub fn emit(&mut self, span: Sp<'inp, C>, error: C::Error) -> PResult<'inp, (), C> {
    trace!(self, "error {:?}..{:?}", span.start_ref(), span.end_ref());
    let answer = self.emitter.error(span, error);
    self.heed(answer)
  }

  /// Tells what a combinator found wrong with `span`, unless the emitter ends the parse with it.
  ///
  /// Once the parse was stopped nothing is known to be wrong, and the [stop](Halt) is given instead.
  #[inline]
  pub fn problem<P>(&mut self, span: Sp<'inp, C>, problem: P) -> PResult<'inp, (), C>
  where
    P: Problem<'inp, C::Lexer>,
    C::Error: From<P>,
  {
    if self.head == Head::Broken
      && let Some(halt) = self.stopped()
    {
      return Err(Failure::Halt(halt));
    }
    trace!(
      self,
      "problem {:?}..{:?}: {:?}",
      span.start_ref(),
      span.end_ref(),
      P::KIND
    );
    let answer = self.emitter.problem(span, problem);
    self.heed(answer)
  }

  /// Tells an error of the lexer's type about `span`: for a parser that looks into a token itself, as for
  /// the escapes in a string, and finds there what a lexer would have refused.
  ///
  /// The emitter hears it as it hears the lexer. Once the parse was stopped, the [stop](Halt) is given
  /// instead.
  #[inline]
  pub fn lexer_error(
    &mut self,
    span: Sp<'inp, C>,
    error: LexError<'inp, C>,
  ) -> PResult<'inp, (), C> {
    if self.head == Head::Broken
      && let Some(halt) = self.stopped()
    {
      return Err(Failure::Halt(halt));
    }
    trace!(
      self,
      "error {:?}..{:?}, of the lexer's type: {error:?}",
      span.start_ref(),
      span.end_ref()
    );
    let answer = self.emitter.lexer_error(span, error);
    self.heed(answer)
  }

  /// Tells something that is no error.
  #[inline]
  pub fn warn(&mut self, span: Sp<'inp, C>, warning: C::Error) -> PResult<'inp, (), C> {
    trace!(self, "warning {:?}..{:?}", span.start_ref(), span.end_ref());
    let answer = self.emitter.warning(span, warning);
    self.heed(answer)
  }

  /// Tells that `tokens` tokens in `span` were passed over: for a recovery of the parser's own. The
  /// [`sync_*`](Self::sync_balanced) doors tell it themselves.
  ///
  /// In a tree the last `tokens` tokens get a node around them, which holds exactly so many. Each token of
  /// the lexer counts, a blank too; a text that it has refused does not, though it lies in the node. There
  /// is no such node where another one began, ended or was taken back among them, or where they do not all
  /// lie in `span`. The emitter hears of them all the same.
  #[inline]
  pub fn skipped(&mut self, span: Sp<'inp, C>, tokens: usize) -> PResult<'inp, (), C> {
    trace!(
      self,
      "skipped {tokens} tokens {:?}..{:?}",
      span.start_ref(),
      span.end_ref()
    );
    let answer = self.emitter.skipped(span, tokens);
    self.heed(answer)
  }

  /// If the emitter stops the parse, every read from here on gives that stop.
  #[inline(always)]
  fn heed(&mut self, answer: Answer<C::Error>) -> PResult<'inp, (), C> {
    let Err(ending) = answer else {
      return Ok(());
    };
    match ending.into_failure(self.taken.clone()) {
      Failure::Halt(halt) => Err(self.raise(halt)),
      error => Err(error),
    }
  }

  /// What is told from here on is told inside of a named part of the text, until
  /// [`exit_label`](Self::exit_label).
  #[inline(always)]
  pub fn enter_label(&mut self, label: &'static str) {
    trace!(self, "label {label}");
    self.emitter.enter_label(label);
  }

  /// The innermost named part ends.
  #[inline(always)]
  pub fn exit_label(&mut self) {
    self.emitter.exit_label();
  }

  /// What the emitter holds.
  #[inline]
  pub const fn emitter(&self) -> &C::Emitter {
    &self.emitter
  }

  #[inline(always)]
  pub(crate) const fn emitter_mut(&mut self) -> &mut C::Emitter {
    &mut self.emitter
  }

  /// The emitter, at the end of the parse.
  #[inline]
  pub fn into_emitter(self) -> C::Emitter {
    self.emitter
  }
}

/// # The state and the end
impl<'inp, C: Context<'inp>> Input<'inp, C> {
  /// The lexer's state behind the last token taken.
  #[inline]
  pub const fn state(&self) -> &State<'inp, C> {
    match self.head {
      Head::Token(_) | Head::End => &self.before.1,
      Head::Unread | Head::Broken => &self.state,
    }
  }

  /// Changes how the source is lexed from here on. What was looked at is read again.
  ///
  /// A span that began before, as of a parser that is [`spanned`](crate::ParseInput::spanned) around this
  /// one, still begins where the next token was in the old state, also if the new one has another there.
  /// Change it before that parser, or behind its first token.
  pub fn set_state(&mut self, state: State<'inp, C>) {
    let old = mem::replace(self.state_mut(), state);
    drop(old);
  }

  /// The state behind the last token taken, to be changed: see [`set_state`](Self::set_state).
  pub fn state_mut(&mut self) -> &mut State<'inp, C> {
    // Another state can mend a stop of the lexer's, and one that comes again by itself needs no
    // keeping.
    let stays = matches!(
      self.cold.failure,
      Some(Failure::Halt(
        Halt::Depth { .. } | Halt::Operators { .. } | Halt::Memory { .. } | Halt::Stopped { .. }
      ))
    );
    let is_stopped = self.head == Head::Broken;
    if !is_stopped {
      self.unread();
    }
    // What was read further was read under the old state. Its drops may panic: then nothing was changed,
    // and a stop is still one.
    self.forget_ahead();
    if is_stopped && !stays {
      self.unread();
    }
    let c = &mut self.cold;
    c.changes += 1;
    c.branches += 1;
    c.branch = c.branches;
    c.course = c.branch;
    &mut self.state
  }

  /// Is the source whole? If not, a parse that comes to its end stops with [`Halt::Incomplete`].
  #[inline(always)]
  pub const fn is_final(&self) -> bool {
    self.cold.is_final
  }

  /// Nothing more comes behind the source. A parse that stopped at its end can go on.
  ///
  /// It takes the input itself, so only the one who owns it can say so. A parser has it borrowed, and
  /// a source does not end because a parser wants it to:
  ///
  /// ```compile_fail,E0507
  /// use tokora::{Context, Input};
  ///
  /// fn parser<'inp, C: Context<'inp>>(inp: &mut Input<'inp, C>) {
  ///   *inp = inp.seal();
  /// }
  /// ```
  #[must_use = "the input is given back"]
  pub fn seal(mut self) -> Self {
    self.cold.is_final = true;
    if let Some(Failure::Halt(Halt::Incomplete { .. })) = self.cold.failure {
      self.unread();
    }
    self.heat();
    self
  }
}

/// # Levels
impl<'inp, C: Context<'inp>> Input<'inp, C> {
  /// Runs `f` one level deeper. The level is given back on every way out.
  #[inline(always)]
  pub fn descend<T>(
    &mut self,
    f: impl FnOnce(&mut Self) -> PResult<'inp, T, C>,
  ) -> PResult<'inp, T, C> {
    struct Level<'a, 'inp, C: Context<'inp>>(&'a mut Input<'inp, C>);
    impl<'inp, C: Context<'inp>> Drop for Level<'_, 'inp, C> {
      #[inline(always)]
      fn drop(&mut self) {
        self.0.levels += 1;
      }
    }
    if self.levels == 0 {
      return Err(self.too_deep());
    }
    self.levels -= 1;
    f(Level(self).0)
  }

  /// What the parse may use, and whether its source is whole: what it was given. A [stop](Halt) that a
  /// limit made has the number, too, if that is no larger than a `u32`.
  #[inline]
  pub const fn limits(&self) -> Limits {
    Limits {
      items: self.cold.items,
      levels: self.cold.levels,
      is_final: self.cold.is_final,
    }
  }

  /// How many levels [`descend`](Self::descend) can still open.
  #[inline(always)]
  pub const fn levels_left(&self) -> usize {
    self.levels
  }

  /// Stops the parse: what is nested here is nested too deeply.
  #[cold]
  #[inline(never)]
  pub(crate) fn too_deep(&mut self) -> FailureOf<'inp, C> {
    let (at, limit) = (self.taken.clone(), shown(self.cold.levels as u64));
    self.stop_with(Halt::Depth { at, limit })
  }

  /// Takes back the stop that the parse has met, and gives it: the parse goes on here.
  ///
  /// For a parser that knows why it was stopped, and what it does instead: one that writes down that
  /// a text is nested too deeply, and passes over the rest of it. A stop whose cause is still there,
  /// such as a spent budget, comes again at the next read.
  pub fn lift_stop(&mut self) -> Option<Halt<Offset<'inp, C>>> {
    let stop = self.stopped();
    if stop.is_some() {
      self.unread();
    }
    stop
  }

  /// Stops the parse here, for a reason of the caller's. Every read from then on gives the
  /// [stop](Halt::Stopped), with that number in it.
  ///
  /// ```ignore
  /// const TOO_LATE: u32 = 1;
  ///
  /// if deadline.has_passed() {
  ///   return Err(inp.stop(TOO_LATE));
  /// }
  /// ```
  #[cold]
  pub fn stop(&mut self, reason: u32) -> FailureOf<'inp, C> {
    let at = self.taken.clone();
    self.stop_with(Halt::Stopped { at, reason })
  }
}

/// Where a loop stood before an element, to see whether the element took a token.
#[derive(Debug)]
pub(crate) struct Step<O> {
  taken: O,
  /// How many empty tokens were taken, modulo 2^32.
  empties: u32,
}

/// The head at some time, to see whether it is still the same one.
///
/// Where the state was changed meanwhile it counts as another one, also if that was only looked at and is
/// taken back. So the mark errs on one side: at worst something is said twice, as a missing operator by two
/// frames of a Pratt parser whose fold looks ahead in another state.
#[derive(Debug)]
pub struct HeadMark<O> {
  step: Step<O>,
  changes: u64,
}

impl<'inp, C: Context<'inp>> Input<'inp, C> {
  /// Reads the head, and names it.
  #[inline]
  pub(crate) fn mark_head(&mut self) -> PResult<'inp, HeadMark<Offset<'inp, C>>, C> {
    Ok(HeadMark {
      step: self.step()?,
      changes: self.cold.changes,
    })
  }

  /// Is the head still that one? It is, if no token was taken since, and nobody changed how the
  /// source is lexed, not even for a while.
  #[inline]
  pub(crate) fn is_same_head(&self, mark: &HeadMark<Offset<'inp, C>>) -> bool {
    self.cold.changes == mark.changes && !self.moved(&mark.step)
  }

  /// Reads the head, and remembers the place.
  #[inline]
  pub(crate) fn step(&mut self) -> PResult<'inp, Step<Offset<'inp, C>>, C> {
    self.peek()?;
    Ok(Step {
      taken: self.taken.clone(),
      // With a head that was read, the one before it is counted.
      empties: self.cold.empties_taken,
    })
  }

  /// [`here`](Self::here) and [`step`](Self::step), and the head is asked once.
  #[inline(always)]
  pub(crate) fn stand(&mut self) -> PResult<'inp, (Offset<'inp, C>, Step<Offset<'inp, C>>), C> {
    let at = self.here()?;
    let step = Step {
      taken: self.taken.clone(),
      // With a head that was read, the one before it is counted.
      empties: self.cold.empties_taken,
    };
    Ok((at, step))
  }

  /// The parser `P` has declined, which says that it took nothing since then. What it did take is lost,
  /// and nobody would ever tell: so a debug build does. Where the parse was stopped in between, the next
  /// read tells.
  #[inline(always)]
  pub(crate) fn has_declined<P>(&self, since: &Step<Offset<'inp, C>>) {
    debug_assert!(
      !self.moved(since) || self.head == Head::Broken,
      "a parser declines at {:?} and has taken tokens from {:?} on, which are lost: {}",
      self.taken,
      since.taken,
      core::any::type_name::<P>()
    );
  }

  /// Does the input stand where it stood then, or before that place?
  #[cfg(feature = "pratt")]
  #[inline(always)]
  pub(crate) fn is_behind(&self, since: &Step<Offset<'inp, C>>) -> bool {
    let more = self.empties_taken().wrapping_sub(since.empties);
    self.taken < since.taken || self.taken == since.taken && more.cast_signed() <= 0
  }

  /// Was a token taken since then?
  ///
  /// A token without a width does not move the offset, so those are counted.
  #[inline]
  pub(crate) fn moved(&self, since: &Step<Offset<'inp, C>>) -> bool {
    self.taken != since.taken || self.empties_taken() != since.empties
  }
}

#[cfg(feature = "pratt")]
impl<'inp, C: Context<'inp>> Input<'inp, C> {
  /// Stops the parse: `limit` operators wait for their operands, and there is no room for more.
  #[cold]
  #[inline(never)]
  pub(crate) fn too_many_operators(&mut self, limit: usize) -> FailureOf<'inp, C> {
    let at = self.taken.clone();
    let limit = shown(limit as u64);
    self.stop_with(Halt::Operators { at, limit })
  }

  /// Tells the parser of an operand on which side of an infix operator it stands, so that it can
  /// name a missing one.
  #[inline(always)]
  pub(crate) fn set_right(&mut self, right: bool) {
    self.cold.right = right;
  }

  /// Stops the parse: a parser of an expression named an operator and took no token for it. That is a
  /// mistake in the grammar, and it would be made again for ever.
  #[cold]
  #[inline(never)]
  pub(crate) fn stuck(&mut self, _wrong: &'static str) -> FailureOf<'inp, C> {
    #[cfg(debug_assertions)]
    {
      self.cold.wrong = Some(_wrong);
    }
    let at = self.taken.clone();
    self.stop_with(Halt::Stuck { at })
  }

  /// The end of an expression. In a debug build a mistake of its parsers is a panic here.
  #[inline(always)]
  pub(crate) fn not_stuck<T>(&mut self, out: PResult<'inp, T, C>) -> PResult<'inp, T, C> {
    #[cfg(debug_assertions)]
    if let Err(Failure::Halt(Halt::Stuck { at })) = &out
      && let Some(wrong) = self.cold.wrong.take()
    {
      panic!("pratt: {wrong}, at {at:?}");
    }
    out
  }

  /// Does the operand that is read now stand on the right of an infix operator?
  #[inline(always)]
  pub(crate) fn is_right(&self) -> bool {
    self.cold.right
  }
}
