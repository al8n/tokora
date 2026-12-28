//! Parsers: a function over the input, or a value made of others.
//!
//! ```ignore
//! fn pair<'inp, C: MyLang<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, (Name, Value), C> {
//!   name.then_ignore(expect(Colon)).then(value).parse_input(inp)
//! }
//! ```

mod attempt;
mod branch;
mod choice;
mod parser;
mod run;
mod state;

pub use branch::Branch;
pub use choice::{ArrayBranch, ParseChoice, ParseTokenChoice};
pub use parser::{Begins, FirstState, Given, Parser};
pub use run::{parse, parse_in, parse_with};
pub use state::ParseState;

pub use crate::{
  check::Check,
  combinator::{
    peek::{Action, Decide},
    recover::{InplaceRecoverInput, RecoverInput},
  },
  require::Require,
};
pub use attempt::ParseAttempt;

#[cfg(any(feature = "std", feature = "alloc"))]
use super::combinator::{Boxed, BoxedIn, RFold};
#[cfg(any(feature = "std", feature = "alloc"))]
use super::repetition::{List, Separated1};
use super::{
  combinator::{
    Accepted, AndThen, AndThenWith, AsLong, ByRef, Fold, IgnoreThen, Ignored, InPadding, InPlace,
    InSpan, InText, InplaceRecover, Labelled, Map, MapWith, Opt, Padded, PaddedLeft, PaddedRight,
    PeekThen, Recover, SkipThenRetry, Then, ThenIgnore, ThenValue, TryFold, TryFoldWith, Unwrapped,
    Validate, ValidateWith,
  },
  context::Context,
  failure::PResult,
  input::{Ahead, Input, Kind, Offset, Sp, Tok},
  repetition::{Adjacent, By, Declines, Refuse, Repetition, Unbounded, While},
};
use crate::{
  combinator::{self, Between},
  input::DelimClass,
  punct::{
    Ampersand, Angle, Arrow, At, Backslash, Brace, Bracket, Colon, Comma, Dollar, Dot, DoubleColon,
    FatArrow, Hash, Hyphen, Paren, Percent, Pipe, Semicolon, Slash, Tilde, Underscore,
  },
  span::Spanned,
};

macro_rules! pairs {
  ($($open:literal $close:literal: $name:ident $try_name:ident $pair:ident;)+) => {$(
    #[doc = concat!("The parser between `", $open, "` and `", $close, "`: see [`delimited`](Self::delimited).")]
    #[inline(always)]
    fn $name(self) -> Between<$pair, Self>
    where
      Self: Sized,
    {
      combinator::delimited(self)
    }

    #[doc = concat!("The parser between `", $open, "` and `", $close, "`, if the first is there: see [`try_delimited`](Self::try_delimited).")]
    #[inline(always)]
    fn $try_name(self) -> Opt<Between<$pair, Self>>
    where
      Self: Sized,
    {
      combinator::try_delimited(self)
    }
  )+};
}

macro_rules! separated_by {
  (@while $($mark:literal $name:ident $sep:ident;)+) => {$(
    #[doc = concat!("[`separated_while`](Self::separated_while) with a `", $mark, "` between two outputs.")]
    #[inline(always)]
    fn $name<D>(
      self,
      decide: D,
    ) -> Repetition<Self, By<$sep>, Unbounded, Refuse, Refuse, While<D>>
    where
      Self: Sized,
      D: Decide<'inp, C>,
    {
      Repetition::new(self, While(decide))
    }
  )+};
  ($($mark:literal $name:ident $sep:ident;)+) => {$(
    #[doc = concat!("[`separated`](Self::separated) with a `", $mark, "` between two outputs.")]
    #[inline(always)]
    fn $name(self) -> Repetition<Self, By<$sep>>
    where
      Self: Sized,
    {
      Repetition::new(self, Declines)
    }
  )+};
}

/// A parser over context `C`.
///
/// A function or a closure from `&mut Input<'inp, C>` to [`PResult`] is one, and so is each value
/// that the methods here make. The output is a type of the parser's, so nothing has to say it.
///
/// # A failure
///
/// An error and a stop leave the input where the parser stood then. Who wants to try something else
/// from the beginning puts the parser into [`Input::attempt_parse`].
pub trait ParseInput<'inp, C: Context<'inp>> {
  /// What it gives.
  type Output;

  /// Parses at the input's place.
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, Self::Output, C>;

  /// Uses the parser and keeps it: `parser.by_ref().map(..)`.
  #[inline(always)]
  fn by_ref(&mut self) -> ByRef<'_, Self> {
    ByRef(self)
  }

  /// [`traced(name, parser)`](crate::combinator::traced): each run reports what it does to the
  /// input's [`Tracer`](crate::trace::Tracer) (or stderr with `std`).
  #[cfg(feature = "trace")]
  #[cfg_attr(docsrs, doc(cfg(feature = "trace")))]
  #[inline(always)]
  fn traced(self, name: &'static str) -> crate::combinator::Traced<Self>
  where
    Self: Sized,
  {
    crate::combinator::traced(name, self)
  }

  /// [`traced(name, parser)`](crate::combinator::traced): without the feature `trace` the parser itself.
  #[cfg(not(feature = "trace"))]
  #[cfg_attr(docsrs, doc(cfg(not(feature = "trace"))))]
  #[inline(always)]
  fn traced(self, name: &'static str) -> Self
  where
    Self: Sized,
  {
    crate::combinator::traced(name, self)
  }

  // ── the output ────────────────────────────────────────────────────────────────────────────────

  /// Changes the output.
  #[inline(always)]
  fn map<U, F>(self, f: F) -> Map<Self, F>
  where
    Self: Sized,
    F: FnMut(Self::Output) -> U,
  {
    Map { parser: self, f }
  }

  /// Changes the output, with a view of the place where the parser began: its span, its text, the
  /// emitter and the lexer's state.
  #[inline(always)]
  fn map_with<U, F>(self, f: F) -> MapWith<Self, F>
  where
    Self: Sized,
    F: FnMut(Self::Output, ParseState<'_, 'inp, C>) -> U,
  {
    MapWith { parser: self, f }
  }

  /// Changes the output, or fails with an error of the grammar.
  #[inline(always)]
  fn and_then<U, F>(self, f: F) -> AndThen<Self, F>
  where
    Self: Sized,
    F: FnMut(Self::Output) -> Result<U, C::Error>,
  {
    AndThen { parser: self, f }
  }

  /// [`and_then`](Self::and_then) with the view of [`map_with`](Self::map_with).
  ///
  /// The callback may tell an error and go on, so it answers as a parser does: an error of the grammar
  /// is `Err(error.into())`.
  #[inline(always)]
  fn and_then_with<U, F>(self, f: F) -> AndThenWith<Self, F>
  where
    Self: Sized,
    F: FnMut(Self::Output, ParseState<'_, 'inp, C>) -> PResult<'inp, U, C>,
  {
    AndThenWith { parser: self, f }
  }

  /// Changes the output, or fails: [`and_then`](Self::and_then) under the name that says why.
  #[inline(always)]
  fn filter_map<U, F>(self, f: F) -> AndThen<Self, F>
  where
    Self: Sized,
    F: FnMut(Self::Output) -> Result<U, C::Error>,
  {
    AndThen { parser: self, f }
  }

  /// [`filter_map`](Self::filter_map) with the view of [`map_with`](Self::map_with).
  #[inline(always)]
  fn filter_map_with<U, F>(self, f: F) -> AndThenWith<Self, F>
  where
    Self: Sized,
    F: FnMut(Self::Output, ParseState<'_, 'inp, C>) -> PResult<'inp, U, C>,
  {
    AndThenWith { parser: self, f }
  }

  /// Looks at the output, and fails if it is not right.
  #[inline(always)]
  fn validate<F>(self, f: F) -> Validate<Self, F>
  where
    Self: Sized,
    F: FnMut(&Self::Output) -> Result<(), C::Error>,
  {
    Validate { parser: self, f }
  }

  /// [`validate`](Self::validate) with the view of [`map_with`](Self::map_with).
  #[inline(always)]
  fn validate_with<F>(self, f: F) -> ValidateWith<Self, F>
  where
    Self: Sized,
    F: FnMut(&Self::Output, ParseState<'_, 'inp, C>) -> PResult<'inp, (), C>,
  {
    ValidateWith { parser: self, f }
  }

  /// [`validate`](Self::validate) under the name that says what for.
  #[inline(always)]
  fn filter<F>(self, f: F) -> Validate<Self, F>
  where
    Self: Sized,
    F: FnMut(&Self::Output) -> Result<(), C::Error>,
  {
    Validate { parser: self, f }
  }

  /// [`filter`](Self::filter) with the view of [`map_with`](Self::map_with).
  #[inline(always)]
  fn filter_with<F>(self, f: F) -> ValidateWith<Self, F>
  where
    Self: Sized,
    F: FnMut(&Self::Output, ParseState<'_, 'inp, C>) -> PResult<'inp, (), C>,
  {
    ValidateWith { parser: self, f }
  }

  /// Drops the output.
  #[inline(always)]
  fn ignored(self) -> Ignored<Self>
  where
    Self: Sized,
  {
    Ignored(self)
  }

  /// The output in a box that lies in the parse's memory: see [`Input::boxed`].
  ///
  /// It is what a rule needs whose tree holds itself: `minus.ignore_then(expr.boxed())`. Such a rule
  /// calls itself, too, and nothing here counts how deep it is: that is
  /// [`inp.descend(expr)`](Input::descend).
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  #[inline(always)]
  fn boxed(self) -> Boxed<Self>
  where
    Self: Sized,
  {
    Boxed(self)
  }

  /// [`boxed`](Self::boxed) in another memory than the parse's.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  #[inline(always)]
  fn boxed_in<A>(self, alloc: A) -> BoxedIn<Self, A>
  where
    Self: Sized,
    A: core::alloc::Allocator + Clone,
  {
    BoxedIn {
      parser: self,
      alloc,
    }
  }

  /// Unwraps an output that is always `Some`.
  ///
  /// # Panics
  ///
  /// The parser that this makes panics when the output is `None`.
  #[inline(always)]
  fn unwrap<T>(self) -> Unwrapped<Self>
  where
    Self: Sized + ParseInput<'inp, C, Output = Option<T>>,
  {
    Unwrapped(self)
  }

  // ── one after the other ───────────────────────────────────────────────────────────────────────

  /// Both, one after the other.
  #[inline(always)]
  fn then<P>(self, then: P) -> Then<Self, P>
  where
    Self: Sized,
    P: ParseInput<'inp, C>,
  {
    Then { first: self, then }
  }

  /// Both; keeps the first.
  #[inline(always)]
  fn then_ignore<P>(self, then: P) -> ThenIgnore<Self, P>
  where
    Self: Sized,
    P: ParseInput<'inp, C>,
  {
    ThenIgnore { first: self, then }
  }

  /// Both; keeps the second.
  #[inline(always)]
  fn ignore_then<P>(self, then: P) -> IgnoreThen<Self, P>
  where
    Self: Sized,
    P: ParseInput<'inp, C>,
  {
    IgnoreThen { first: self, then }
  }

  /// Gives what `value` gives in place of the output.
  #[inline(always)]
  fn then_value<U, F>(self, value: F) -> ThenValue<Self, F>
  where
    Self: Sized,
    F: FnMut() -> U,
  {
    ThenValue {
      parser: self,
      value,
    }
  }

  // ── a look before it, and what comes behind an error ──────────────────────────────────────────

  /// Lets `look` see what comes, as far as it likes, before the parser runs. Its failure is the
  /// parser's.
  #[inline(always)]
  fn peek_then<F>(self, look: F) -> PeekThen<Self, F>
  where
    Self: Sized,
    F: FnMut(&mut Ahead<'_, 'inp, C>) -> PResult<'inp, (), C>,
  {
    PeekThen { parser: self, look }
  }

  /// Runs the parser only if `look` says [`Continue`](Action::Continue): a parser
  /// that may decline. At the end of the text it does.
  #[inline(always)]
  fn peek_then_try<D>(self, look: D) -> PeekThen<Self, D>
  where
    Self: Sized,
    D: Decide<'inp, C>,
  {
    PeekThen { parser: self, look }
  }

  /// Goes back to where the parser began when it fails with an error, and lets `recovery` go on from
  /// there. A stop passes: behind one that the emitter raised the input stays where it was met, so that the
  /// emitter keeps what it was told, and behind any other it goes back, too.
  ///
  /// At a limit of the lexer's `recovery` is not asked, and the limit's own answer comes out: the emitter is
  /// asked for it again, outside of whatever is labelled in the parser. If it is an error it comes once,
  /// and from then on the stop.
  #[inline(always)]
  fn recover<R>(self, recovery: R) -> Recover<Self, R>
  where
    Self: Sized,
    R: FnMut(&mut Input<'inp, C>, C::Error) -> PResult<'inp, Self::Output, C>,
  {
    Recover {
      parser: self,
      recovery,
    }
  }

  /// [`recover`](Self::recover) by a strategy that is a type: a [`RecoverInput`].
  #[inline(always)]
  fn recover_with<R>(self, recovery: R) -> Recover<Self, R>
  where
    Self: Sized,
    R: RecoverInput<'inp, C, Self::Output>,
  {
    Recover {
      parser: self,
      recovery,
    }
  }

  /// [`inplace_recover`](Self::inplace_recover) by a strategy that is a type: an
  /// [`InplaceRecoverInput`].
  #[inline(always)]
  fn inplace_recover_with<R>(self, recovery: R) -> InplaceRecover<Self, R>
  where
    Self: Sized,
    R: InplaceRecoverInput<'inp, C, Self::Output>,
  {
    InplaceRecover {
      parser: self,
      recovery,
    }
  }

  /// Lets `recovery` go on where the parser failed with an error. It is handed the place where the
  /// parser began, too. A stop passes. At a limit of the lexer's `recovery` is not asked, and the limit's
  /// own answer comes out: the emitter is asked for it again, outside of whatever is labelled in the
  /// parser. If it is an error it comes once, and from then on the stop.
  #[inline(always)]
  fn inplace_recover<R>(self, recovery: R) -> InplaceRecover<Self, R>
  where
    Self: Sized,
    R: FnMut(&mut Input<'inp, C>, Offset<'inp, C>, C::Error) -> PResult<'inp, Self::Output, C>,
  {
    InplaceRecover {
      parser: self,
      recovery,
    }
  }

  /// When the parser fails with an error, passes over tokens until `stop` accepts one outside of all
  /// pairs, and tries again there, until it succeeds or the text ends. The error is that of the last
  /// try. So `stop` has to accept what the parser begins with; see [`Input::sync_balanced`].
  ///
  /// The token at a place where a try has failed is passed over as any other, and so is the one where the
  /// parser began: what it opens is open, and it is part of the region that the emitter hears of. If `stop`
  /// accepts none behind it, nothing more is passed over: the input stays in front of the last place that
  /// was tried, and nobody hears of what comes there. A stop that a try meets passes, as in
  /// [`recover`](Self::recover).
  ///
  /// At a limit of the lexer's there is no other try, and the limit's own answer comes out: the emitter is
  /// asked for it again, outside of whatever is labelled in the parser. If it is an error it comes once,
  /// and from then on the stop.
  ///
  /// A parser that gets far before it fails would read the same text again from each place in it. So all
  /// tries together may read no more than [`RETRY_READS_PER_TOKEN`] items for each token that was passed
  /// over, and [`RETRY_READS_AT_FIRST`] besides. If they have, the next places are passed over untried,
  /// until enough was passed over for the next try.
  ///
  /// That holds for one call. In a loop that passes one token after each failure and tries again, each
  /// search may read to the end of the text. Let `stop` accept what comes again and again, such as the `;`
  /// between two statements, or limit how often the loop may fail.
  ///
  /// [`RETRY_READS_PER_TOKEN`]: crate::combinator::RETRY_READS_PER_TOKEN
  /// [`RETRY_READS_AT_FIRST`]: crate::combinator::RETRY_READS_AT_FIRST
  #[inline(always)]
  fn skip_then_retry<D, F>(self, classifier: D, stop: F) -> SkipThenRetry<Self, D, F>
  where
    Self: Sized,
    D: DelimClass<Kind<'inp, C>>,
    F: FnMut(Spanned<&Tok<'inp, C>, &Sp<'inp, C>>) -> bool,
  {
    SkipThenRetry {
      parser: self,
      classifier,
      stop,
    }
  }

  // ── several outputs made one ──────────────────────────────────────────────────────────────────

  /// Runs the parser as long as `decide` says so, and folds the outputs from the left.
  #[inline(always)]
  fn fold_while<D, A, I, F>(self, decide: D, init: I, f: F) -> Fold<AsLong<Self, D>, I, F>
  where
    Self: Sized,
    D: Decide<'inp, C>,
    I: FnMut() -> A,
    F: FnMut(A, Self::Output) -> A,
  {
    let parser = AsLong {
      parser: self,
      decide,
    };
    Fold { parser, init, f }
  }

  /// [`fold_while`](Self::fold_while) that may fail.
  #[inline(always)]
  fn try_fold_while<D, A, I, F>(self, decide: D, init: I, f: F) -> TryFold<AsLong<Self, D>, I, F>
  where
    Self: Sized,
    D: Decide<'inp, C>,
    I: FnMut() -> A,
    F: FnMut(A, Self::Output) -> Result<A, C::Error>,
  {
    let parser = AsLong {
      parser: self,
      decide,
    };
    TryFold { parser, init, f }
  }

  /// [`try_fold_while`](Self::try_fold_while) with a view of the place of each output.
  #[inline(always)]
  fn try_fold_while_with<D, A, I, F>(
    self,
    decide: D,
    init: I,
    f: F,
  ) -> TryFoldWith<AsLong<Self, D>, I, F>
  where
    Self: Sized,
    D: Decide<'inp, C>,
    I: FnMut() -> A,
    F: FnMut(A, Self::Output, ParseState<'_, 'inp, C>) -> PResult<'inp, A, C>,
  {
    let parser = AsLong {
      parser: self,
      decide,
    };
    TryFoldWith { parser, init, f }
  }

  /// Runs the parser as long as `decide` says so, and folds the outputs from the right.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  #[inline(always)]
  fn rfold_while<D, A, I, F>(self, decide: D, init: I, f: F) -> RFold<AsLong<Self, D>, I, F>
  where
    Self: Sized,
    D: Decide<'inp, C>,
    I: FnMut() -> A,
    F: FnMut(A, Self::Output) -> A,
  {
    let parser = AsLong {
      parser: self,
      decide,
    };
    RFold { parser, init, f }
  }

  // ── several of them ───────────────────────────────────────────────────────────────────────────

  /// The parser again and again, as long as `decide` says so.
  ///
  /// The look decides, so the parser need not be one that declines: what it finds wrong ends the
  /// whole. See [`Repetition`].
  #[inline(always)]
  fn repeated_while<D>(
    self,
    decide: D,
  ) -> Repetition<Self, Adjacent, Unbounded, Refuse, Refuse, While<D>>
  where
    Self: Sized,
    D: Decide<'inp, C>,
  {
    Repetition::new(self, While(decide))
  }

  /// The parser again and again with a `Sep` between two of its outputs, as long as `decide` says
  /// so: `.separated_while::<Comma, _>(until(Kind::Close))`.
  ///
  /// `decide` is asked in front of an element, never in front of a separator, nor at the end of the
  /// source. See [`Repetition`].
  #[inline(always)]
  fn separated_while<Sep, D>(
    self,
    decide: D,
  ) -> Repetition<Self, By<Sep>, Unbounded, Refuse, Refuse, While<D>>
  where
    Self: Sized,
    D: Decide<'inp, C>,
  {
    Repetition::new(self, While(decide))
  }

  separated_by! {
    @while
    "," separated_by_comma_while Comma;
    ";" separated_by_semicolon_while Semicolon;
    "." separated_by_dot_while Dot;
    ":" separated_by_colon_while Colon;
    "|" separated_by_pipe_while Pipe;
    "&" separated_by_ampersand_while Ampersand;
    "-" separated_by_hyphen_while Hyphen;
    "_" separated_by_underscore_while Underscore;
    "::" separated_by_double_colon_while DoubleColon;
    "->" separated_by_arrow_while Arrow;
    "=>" separated_by_fat_arrow_while FatArrow;
    "~" separated_by_tilde_while Tilde;
    "/" separated_by_slash_while Slash;
    "\\" separated_by_backslash_while Backslash;
    "%" separated_by_percent_while Percent;
    "$" separated_by_dollar_while Dollar;
    "#" separated_by_hash_while Hash;
    "@" separated_by_at_while At;
  }

  /// [`list`](combinator::list()) of this parser: until `until` accepts the next token.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  #[inline(always)]
  fn list_until<F>(self, until: F) -> List<Self, F, Self::Output, C::Alloc>
  where
    Self: Sized,
    F: FnMut(&Tok<'inp, C>) -> bool,
  {
    combinator::list(self, until)
  }

  /// [`separated1`](combinator::separated1()) of this parser: `.separated1_by::<Comma, _>(peek)`.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  #[inline(always)]
  fn separated1_by<Sep, F>(self, peek: F) -> Separated1<Self, Sep, F, Self::Output, C::Alloc>
  where
    Self: Sized,
    F: FnMut(&Tok<'inp, C>) -> bool,
  {
    combinator::separated1(self, peek)
  }

  // ── the place ─────────────────────────────────────────────────────────────────────────────────

  /// The output with its span, from the first token that was taken to the last.
  ///
  /// Where it begins is looked up before the parser runs. So a parser that
  /// [changes the state](crate::Input::set_state) of the lexer before it takes a token has a span that
  /// begins where the next token was in the old state.
  #[inline(always)]
  fn spanned(self) -> InSpan<Self>
  where
    Self: Sized,
  {
    InSpan(self)
  }

  /// The output with its span and the blanks around it: from where the last token before the
  /// parser ended to where the next token behind it starts, or the source ends. For an edit that
  /// replaces a construct with the space it stands in.
  ///
  /// [`spanned`](Self::spanned) is the span of the construct itself. This one looks at the token
  /// behind the construct, so that token is lexed here, and what is wrong with it is told here.
  #[inline(always)]
  fn spanned_padded(self) -> InPadding<Self>
  where
    Self: Sized,
  {
    InPadding(self)
  }

  /// The output with its text, from the first token that was taken to the last.
  #[inline(always)]
  fn sliced(self) -> InText<Self>
  where
    Self: Sized,
  {
    InText(self)
  }

  /// The output with both.
  #[inline(always)]
  fn located(self) -> InPlace<Self>
  where
    Self: Sized,
  {
    InPlace(self)
  }

  /// The parser between the marks of pair `D`: `value.delimited::<Paren>()`. See
  /// [`delimited`](super::combinator::delimited()).
  #[inline(always)]
  fn delimited<D>(self) -> Between<D, Self>
  where
    Self: Sized,
  {
    combinator::delimited(self)
  }

  /// [`delimited`](Self::delimited) if the opening mark is there: `Some` of it, or `None`.
  #[inline(always)]
  fn try_delimited<D>(self) -> Opt<Between<D, Self>>
  where
    Self: Sized,
  {
    combinator::try_delimited(self)
  }

  pairs! {
    "(" ")": delimited_by_parens try_delimited_by_parens Paren;
    "[" "]": delimited_by_brackets try_delimited_by_brackets Bracket;
    "{" "}": delimited_by_braces try_delimited_by_braces Brace;
    "<" ">": delimited_by_angles try_delimited_by_angles Angle;
  }

  /// Passes over trivia before and behind.
  #[inline(always)]
  fn padded(self) -> Padded<Self>
  where
    Self: Sized,
  {
    Padded(self)
  }

  /// Passes over trivia before.
  #[inline(always)]
  fn padded_left(self) -> PaddedLeft<Self>
  where
    Self: Sized,
  {
    PaddedLeft(self)
  }

  /// Passes over trivia behind.
  #[inline(always)]
  fn padded_right(self) -> PaddedRight<Self>
  where
    Self: Sized,
  {
    PaddedRight(self)
  }

  /// What is told while the parser runs is told inside of a part named `name`.
  #[inline(always)]
  fn labelled(self, name: &'static str) -> Labelled<Self>
  where
    Self: Sized,
  {
    Labelled { name, parser: self }
  }
}

impl<'inp, C, O, F> ParseInput<'inp, C> for F
where
  C: Context<'inp>,
  F: FnMut(&mut Input<'inp, C>) -> PResult<'inp, O, C>,
{
  type Output = O;

  #[inline(always)]
  fn parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, O, C> {
    self(inp)
  }
}

/// A parser that may decline: then it took nothing, and something else may be tried.
///
/// A function or a closure that gives a [`ParseAttempt`] is one.
///
/// # What it means to decline
///
/// [`ParseAttempt::Decline`] says that what the parser is for is not here, and that the input stands
/// where it stood. It is no failure: an error says that it is here and is broken, and a stop says
/// that nobody can tell.
///
/// So a parser that has taken a token does not decline any more. If it does, the token is lost and
/// nothing says so; in a list or a fold a debug build panics. One that knows only later whether this is
/// its place tries it with [`Input::attempt_parse`], which puts back what was taken.
pub trait TryParseInput<'inp, C: Context<'inp>> {
  /// What it gives.
  type Output;

  /// Parses at the input's place, or declines and leaves it there.
  fn try_parse_input(
    &mut self,
    inp: &mut Input<'inp, C>,
  ) -> PResult<'inp, ParseAttempt<Self::Output>, C>;

  /// Uses the parser and keeps it: `parser.try_by_ref().repeated()`.
  ///
  /// It is named apart from [`ParseInput::by_ref`], so that a parser which is both can be asked
  /// for either without a path.
  #[inline(always)]
  fn try_by_ref(&mut self) -> ByRef<'_, Self> {
    ByRef(self)
  }

  /// A parser that always gives something: `Some` output, or `None` where this one declines.
  #[inline(always)]
  fn opt(self) -> Opt<Self>
  where
    Self: Sized,
  {
    Opt(self)
  }

  /// The parser again and again, until it declines. See [`Repetition`].
  ///
  /// The error of an output that is broken goes to the emitter: if that goes on, so does the
  /// repetition, behind what the parser has taken.
  #[inline(always)]
  fn repeated(self) -> Repetition<Self>
  where
    Self: Sized,
  {
    Repetition::new(self, Declines)
  }

  /// [`repeated`](Self::repeated) with a `Sep` between two outputs: `.separated::<Comma>()`.
  #[inline(always)]
  fn separated<Sep>(self) -> Repetition<Self, By<Sep>>
  where
    Self: Sized,
  {
    Repetition::new(self, Declines)
  }

  separated_by! {
    "," separated_by_comma Comma;
    ";" separated_by_semicolon Semicolon;
    "." separated_by_dot Dot;
    ":" separated_by_colon Colon;
    "|" separated_by_pipe Pipe;
    "&" separated_by_ampersand Ampersand;
    "-" separated_by_hyphen Hyphen;
    "_" separated_by_underscore Underscore;
    "::" separated_by_double_colon DoubleColon;
    "->" separated_by_arrow Arrow;
    "=>" separated_by_fat_arrow FatArrow;
    "~" separated_by_tilde Tilde;
    "/" separated_by_slash Slash;
    "\\" separated_by_backslash Backslash;
    "%" separated_by_percent Percent;
    "$" separated_by_dollar Dollar;
    "#" separated_by_hash Hash;
    "@" separated_by_at At;
  }

  /// Runs the parser until it declines, and folds the outputs from the left.
  #[inline(always)]
  fn fold<A, I, F>(self, init: I, f: F) -> Fold<Self, I, F>
  where
    Self: Sized,
    I: FnMut() -> A,
    F: FnMut(A, Self::Output) -> A,
  {
    Fold {
      parser: self,
      init,
      f,
    }
  }

  /// [`fold`](Self::fold) that may fail.
  #[inline(always)]
  fn try_fold<A, I, F>(self, init: I, f: F) -> TryFold<Self, I, F>
  where
    Self: Sized,
    I: FnMut() -> A,
    F: FnMut(A, Self::Output) -> Result<A, C::Error>,
  {
    TryFold {
      parser: self,
      init,
      f,
    }
  }

  /// [`try_fold`](Self::try_fold) with a view of the place of each output.
  #[inline(always)]
  fn try_fold_with<A, I, F>(self, init: I, f: F) -> TryFoldWith<Self, I, F>
  where
    Self: Sized,
    I: FnMut() -> A,
    F: FnMut(A, Self::Output, ParseState<'_, 'inp, C>) -> PResult<'inp, A, C>,
  {
    TryFoldWith {
      parser: self,
      init,
      f,
    }
  }

  /// Runs the parser until it declines, and folds the outputs from the right.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  #[inline(always)]
  fn rfold<A, I, F>(self, init: I, f: F) -> RFold<Self, I, F>
  where
    Self: Sized,
    I: FnMut() -> A,
    F: FnMut(A, Self::Output) -> A,
  {
    RFold {
      parser: self,
      init,
      f,
    }
  }

  /// A parser that always gives something: the [`ParseAttempt`] itself.
  #[inline(always)]
  fn accepted(self) -> Accepted<Self>
  where
    Self: Sized,
  {
    Accepted(self)
  }
}

impl<'inp, C, O, F> TryParseInput<'inp, C> for F
where
  C: Context<'inp>,
  F: FnMut(&mut Input<'inp, C>) -> PResult<'inp, ParseAttempt<O>, C>,
{
  type Output = O;

  #[inline(always)]
  fn try_parse_input(&mut self, inp: &mut Input<'inp, C>) -> PResult<'inp, ParseAttempt<O>, C> {
    self(inp)
  }
}
