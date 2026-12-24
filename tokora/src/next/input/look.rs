use super::*;
use crate::{Span, parse::Check};

/// The next token as it lies in the input.
pub struct HeadRef<'a, 'inp, C: Context<'inp>> {
  input: &'a Input<'inp, C>,
  kind: Kind<'inp, C>,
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
    self.input.head_span()
  }
  /// Its text.
  #[inline(always)]
  pub fn text(&self) -> Text<'inp, C> {
    text(self.input.src, self.input.start, self.input.end)
  }
}

impl<'inp, C: Context<'inp>> Input<'inp, C> {
  // ── looks: a compare, once the head is read ─────────────────────────────────────────────────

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

  /// The next token as it lies there.
  #[inline]
  pub fn head(&mut self) -> PResult<'inp, Option<HeadRef<'_, 'inp, C>>, C> {
    Ok(match self.peek()? {
      Some(kind) => Some(HeadRef { input: self, kind }),
      None => None,
    })
  }

  /// Shows the next token to `f`. It is made from its kind and its text, or is the one that the
  /// lexer left aside.
  #[inline]
  pub fn peek_head_map<O>(
    &mut self,
    f: impl FnOnce(Spanned<&Tok<'inp, C>, &Sp<'inp, C>>) -> O,
  ) -> PResult<'inp, Option<O>, C> {
    Ok(match self.peek()? {
      Some(kind) => Some(self.show(kind, f)?),
      None => None,
    })
  }

  /// Does the next token satisfy `pred`?
  #[inline]
  pub fn head_satisfies(&mut self, pred: impl FnOnce(&Tok<'inp, C>) -> bool) -> PResult<'inp, bool, C> {
    Ok(self.peek_head_map(|token| pred(token.data))?.unwrap_or(false))
  }

  /// Is this the end of the source?
  #[inline(always)]
  pub fn is_end(&mut self) -> PResult<'inp, bool, C> {
    Ok(self.peek()?.is_none())
  }

  #[inline(always)]
  fn show<O>(
    &mut self,
    kind: Kind<'inp, C>,
    f: impl FnOnce(Spanned<&Tok<'inp, C>, &Sp<'inp, C>>) -> O,
  ) -> PResult<'inp, O, C> {
    if self.cold.lost {
      self.recall().map_err(Fail::Halt)?;
    }
    let span = self.head_span();
    Ok(match &self.aside {
      Aside::Token(token) => f(Spanned::new(&span, token)),
      _ => f(Spanned::new(&span, &<C::Lexer as Lexer<'inp>>::token(kind, text(self.src, self.start, self.end)))),
    })
  }

  /// Hands out the failure that waits at the head. An error is told once, and the stream goes on
  /// behind it. A stop stays.
  #[cold]
  #[inline(never)]
  fn fail(&mut self) -> Fail<C::Error> {
    match self.cold.failure.take() {
      Some(Fail::Error(error)) => {
        match self.cold.stop.take() {
          Some(halt) => self.cold.failure = Some(Fail::Halt(halt)),
          None => self.head = Head::Unread,
        }
        Fail::Error(error)
      }
      Some(Fail::Halt(halt)) => {
        self.cold.failure = Some(Fail::Halt(halt));
        Fail::Halt(halt)
      }
      None => Fail::Halt(Halt::Stopped { at: self.taken }),
    }
  }

  // ── takes ───────────────────────────────────────────────────────────────────────────────────

  /// Takes the head and gives its span. To be called after a look that found a token; where none
  /// is there, nothing moves.
  #[inline(always)]
  pub fn take(&mut self) -> Sp<'inp, C> {
    if let Head::Token(kind) = self.head {
      self.emitter.token(kind, self.start..self.end);
      self.taken = self.end;
      self.head = Head::Unread;
    }
    self.head_span()
  }

  /// Takes the next token if it is of this kind.
  #[inline(always)]
  pub fn eat(&mut self, kind: Kind<'inp, C>) -> PResult<'inp, Option<Sp<'inp, C>>, C> {
    if self.at(kind)? {
      self.emitter.token(kind, self.start..self.end);
      self.taken = self.end;
      self.head = Head::Unread;
      Ok(Some(self.head_span()))
    } else {
      Ok(None)
    }
  }

  /// Takes the next token.
  #[inline(always)]
  #[allow(clippy::should_implement_trait)]
  pub fn next(&mut self) -> PResult<'inp, Option<Spanned<Tok<'inp, C>, Sp<'inp, C>>>, C> {
    match self.peek()? {
      None => Ok(None),
      Some(kind) => self.take_token(kind).map(Some),
    }
  }

  #[inline(always)]
  fn take_token(&mut self, kind: Kind<'inp, C>) -> PResult<'inp, Spanned<Tok<'inp, C>, Sp<'inp, C>>, C> {
    if self.cold.lost {
      self.recall().map_err(Fail::Halt)?;
    }
    let token = match self.aside.take() {
      Aside::Token(token) => token,
      _ => <C::Lexer as Lexer<'inp>>::token(kind, text(self.src, self.start, self.end)),
    };
    Ok(Spanned::new(self.take(), token))
  }

  /// Takes the next token if `pred` accepts it.
  #[inline]
  pub fn try_expect<P>(&mut self, pred: P) -> PResult<'inp, Option<Spanned<Tok<'inp, C>, Sp<'inp, C>>>, C>
  where
    P: FnOnce(Spanned<&Tok<'inp, C>, &Sp<'inp, C>>) -> bool,
  {
    let Some(kind) = self.peek()? else {
      return Ok(None);
    };
    Ok(if self.show(kind, pred)? { Some(self.take_token(kind)?) } else { None })
  }

  /// Takes the next token if it is the one that `what` stands for: `try_expect_is(Comma)`.
  #[inline]
  pub fn try_expect_is<P>(&mut self, what: P) -> PResult<'inp, Option<Spanned<Tok<'inp, C>, Sp<'inp, C>>>, C>
  where
    P: Check<Tok<'inp, C>, bool>,
  {
    self.try_expect(|token| what.check(token.data))
  }

  /// Takes the next token if `f` makes something of it.
  #[inline]
  #[allow(clippy::type_complexity)]
  pub fn try_expect_map<O, F>(&mut self, f: F) -> PResult<'inp, Option<(O, Spanned<Tok<'inp, C>, Sp<'inp, C>>)>, C>
  where
    F: FnOnce(Spanned<&Tok<'inp, C>, &Sp<'inp, C>>) -> Option<O>,
  {
    let Some(kind) = self.peek()? else {
      return Ok(None);
    };
    Ok(match self.show(kind, f)? {
      Some(out) => Some((out, self.take_token(kind)?)),
      None => None,
    })
  }

  /// Takes the next token if `f` answers. Its error ends the look, and the token stays.
  #[inline]
  #[allow(clippy::type_complexity)]
  pub fn try_expect_and_then<O, F>(&mut self, f: F) -> PResult<'inp, Option<(O, Spanned<Tok<'inp, C>, Sp<'inp, C>>)>, C>
  where
    F: FnOnce(Spanned<&Tok<'inp, C>, &Sp<'inp, C>>) -> Option<Result<O, C::Error>>,
  {
    let Some(kind) = self.peek()? else {
      return Ok(None);
    };
    match self.show(kind, f)? {
      Some(Ok(out)) => Ok(Some((out, self.take_token(kind)?))),
      Some(Err(error)) => Err(Fail::Error(error)),
      None => Ok(None),
    }
  }

  /// Takes tokens while `pred` accepts them.
  #[inline]
  pub fn skip_while<P>(&mut self, mut pred: P) -> PResult<'inp, usize, C>
  where
    P: FnMut(Spanned<&Tok<'inp, C>, &Sp<'inp, C>>) -> bool,
  {
    let mut n = 0;
    while let Some(kind) = self.peek()? {
      if !self.show(kind, &mut pred)? {
        break;
      }
      self.take();
      n += 1;
    }
    Ok(n)
  }

  // ── places ──────────────────────────────────────────────────────────────────────────────────

  /// The source.
  #[inline(always)]
  pub const fn source(&self) -> &'inp Src<'inp, C> {
    self.src
  }
  /// The end of the last token taken.
  #[inline(always)]
  pub const fn offset(&self) -> usize {
    self.taken
  }
  /// The start of the next token, or the end of the source.
  #[inline(always)]
  pub fn here(&mut self) -> PResult<'inp, usize, C> {
    self.peek()?;
    Ok(self.start)
  }
  /// The span of the head, or of what was last read.
  #[inline(always)]
  pub(super) fn head_span(&self) -> Sp<'inp, C> {
    <C::Lexer as Lexer<'inp>>::span(self.src, self.start, self.end)
  }
  /// From `start` to the end of the last token taken.
  #[inline(always)]
  pub fn since(&self, start: usize) -> Sp<'inp, C> {
    <C::Lexer as Lexer<'inp>>::span(self.src, start, self.taken.max(start))
  }
  /// The text of a span.
  #[inline(always)]
  pub fn text(&self, span: &Sp<'inp, C>) -> Text<'inp, C> {
    text(self.src, span.start(), span.end())
  }
  /// The text from `start` to the end of the last token taken.
  #[inline(always)]
  pub fn text_since(&self, start: usize) -> Text<'inp, C> {
    text(self.src, start, self.taken.max(start))
  }

  // ── errors ──────────────────────────────────────────────────────────────────────────────────

  /// Tells an error that the parse can go on after, unless the emitter ends it.
  #[inline]
  pub fn emit(&mut self, span: Sp<'inp, C>, error: C::Error) -> PResult<'inp, (), C> {
    self.emitter.error(span, error).map_err(Fail::Error)
  }
  /// Tells what tokora itself has to say, unless the emitter ends the parse with it.
  #[inline]
  pub fn problem(&mut self, span: Sp<'inp, C>, problem: Problem<'inp, C::Lexer, C::Lang>) -> PResult<'inp, (), C> {
    self.emitter.problem(span, problem).map_err(Fail::Error)
  }
  /// What the emitter holds.
  #[inline]
  pub const fn emitter(&self) -> &C::Emitter {
    &self.emitter
  }
  /// The emitter, at the end of the parse.
  #[inline]
  pub fn into_emitter(self) -> C::Emitter {
    self.emitter
  }

  // ── the state ───────────────────────────────────────────────────────────────────────────────

  /// The lexer's state after the last token taken.
  #[inline]
  pub fn state(&self) -> &State<'inp, C> {
    match self.head {
      Head::Token(_) | Head::End => &self.before.1,
      Head::Unread | Head::Broken => &self.state,
    }
  }

  /// Changes how the source is lexed from here on. What was looked at is read again.
  pub fn set_state(&mut self, state: State<'inp, C>) {
    self.unread();
    let c = &mut self.cold;
    c.branches += 1;
    c.branch = c.branches;
    // What was read further was read under the old state.
    let keep = c.next.saturating_sub(c.first) as usize;
    if keep == 0 {
      c.first = c.next;
    }
    let old = mem::replace(&mut self.state, state);
    self.aside.clear();
    self.cold.window.truncate(keep);
    drop(old);
  }

  // ── levels ──────────────────────────────────────────────────────────────────────────────────

  /// Runs `f` one level deeper. The level is given back on every way out.
  #[inline(always)]
  pub fn descend<T>(&mut self, f: impl FnOnce(&mut Self) -> PResult<'inp, T, C>) -> PResult<'inp, T, C> {
    struct Level<'a, 'inp, C: Context<'inp>>(&'a mut Input<'inp, C>);
    impl<'inp, C: Context<'inp>> Drop for Level<'_, 'inp, C> {
      #[inline(always)]
      fn drop(&mut self) {
        self.0.levels += 1;
      }
    }
    if self.levels == 0 {
      return Err(Fail::Halt(Halt::Depth { at: self.taken }));
    }
    self.levels -= 1;
    f(Level(self).0)
  }

  /// Stops the parse here, for a reason of the caller's.
  #[cold]
  pub fn stop(&mut self) -> Fail<C::Error> {
    Fail::Halt(Halt::Stopped { at: self.taken })
  }
}
