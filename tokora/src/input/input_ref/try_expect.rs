use super::*;

use crate::{
  error::UnexpectedEot,
  token::{PunctuatorToken, PunctuatorTokenExt, SpannedPunctuatorToken},
};

/// The four-way outcome of probing the close position of a delimited list — the
/// structural fix for the fold where a close classifier built on
/// [`try_expect`](InputRef::try_expect) reads `Ok(None)` as "no closer here" and the
/// driver then emits `Unclosed`.
///
/// `try_expect`'s `Ok(None)` also covers a `Scan::Tripped` (a resource-limit trip)
/// and a latched poison boundary — terminal stops whose own diagnostic already
/// explains the halt, so an added `Unclosed` is spurious. [`probe_close`] keeps the
/// four cases apart and the driver maps each to its own action (commit /
/// unexpected-token / `Unclosed` / propagate).
///
/// [`probe_close`]: InputRef::probe_close
pub(crate) enum CloseStatus<'inp, L>
where
  L: Lexer<'inp>,
{
  /// The closer is at hand, ready to commit by value with
  /// [`commit_probed`](InputRef::commit_probed) — see [`ClosePayload`] for the origin
  /// split. Either way the **committed cursor has not advanced**: the probe never
  /// consumes, so the caller commits at its own program point (immediately for the
  /// immediate-commit drivers, or deferred past an end-of-list pass for
  /// `separated`/`separated_while`), and the commit re-lexes nothing in any cache
  /// capacity — including the blackhole `()`.
  Close(ClosePayload<'inp, L>),
  /// A non-closer token sits where the closer belongs. It is left **unconsumed** at the front of
  /// the stream in every cache capacity, the parked slot included (the downstream parse still sees
  /// it). The [`CloseMiss`] carries no copy of it: a driver that reports the miss reads it there.
  WrongToken(CloseMiss<'inp, L>),
  /// Genuine end of input with the opener still open — the one and only `Unclosed`
  /// path.
  Eof,
  /// A terminal scanner stop: a resource-limit trip on this scan, or an
  /// already-latched poison boundary. The halt is already diagnosed, so the caller
  /// propagates it and adds no `Unclosed` on top.
  Tripped,
}

/// How the probed closer is held between classification and commit, split by origin so the
/// probe stays **cursor-neutral** until the caller's real commit point — critical for the
/// deferred (`separated`/`separated_while`) drivers, whose `handle_end` runs *between* the
/// probe and the commit and spans the elements off [`cursor`](InputRef::cursor) (which reads
/// the cache front). Popping at probe time would advance `cursor` over the closer early —
/// over-including it in the elements span, and, if `handle_end` errors, dropping the popped
/// closer while later cached tokens survive (recovery would then skip the closer).
pub(crate) enum ClosePayload<'inp, L>
where
  L: Lexer<'inp>,
{
  /// Carried out of the **scan** path by value (its post-token lexer state included). The scan
  /// never advanced the committed cursor, so the token is already out of the input and neutral;
  /// [`commit_probed`](InputRef::commit_probed) settles it by value with no re-lex, in every
  /// cache capacity. A pushed-back closer would not be lost either: under the blackhole `()` it
  /// goes to the parked slot, and the next read takes it without lexing. Carrying it saves the
  /// push-back and the re-take, not a re-scan.
  Scanned {
    /// The probed closer, carried out of the scan by value.
    carried: CachedTokenOf<'inp, L>,
    /// Whether the lexer that scanned the closer reported `latched() == true`.
    latched: bool,
    /// The committed offset at probe time.
    ///
    /// The payload's contract is **temporal**: it is valid only while the committed cursor
    /// sits where `probe_close` left it. That lived in prose, and prose cannot fail. This
    /// stamp lets [`commit_probed`](InputRef::commit_probed) check it.
    ///
    /// Debug-only: the enum is `pub(crate)` so this moves no public surface, and the
    /// contract is an in-crate wiring obligation rather than an input condition — the
    /// same posture as the sink's emission-time asserts.
    #[cfg(debug_assertions)]
    probed_at: L::Offset,
  },
  /// Left at the **front of the stream** — the cache front, or the parked slot when the cache
  /// refuses to hold it — classified by peek, *not* popped, so `cursor` stays put and the closer
  /// survives an intervening error for recovery. [`commit_probed`](InputRef::commit_probed) takes
  /// it and settles it at the commit point — the same front-take-commit `try_expect` uses, which
  /// never re-lexes.
  AtFront {
    /// The committed offset at probe time; see [`Scanned`](Self::Scanned).
    #[cfg(debug_assertions)]
    probed_at: L::Offset,
  },
}

/// What [`probe_close`](InputRef::probe_close) hands back with
/// [`WrongToken`](CloseStatus::WrongToken): that a token which is not the closer stands at the
/// front of the stream, and nothing else.
///
/// The token is not in here. It stays where the probe left it, and a driver whose list goes on
/// never asks for it, so a probe that misses clones nothing. A driver that reports the miss spends
/// this on [`close_miss_token`](InputRef::close_miss_token), or on `report_close_miss`, which
/// reads the front then. It is the [`ClosePayload`] of a miss, and its contract is the same one:
/// it is good while the committed cursor stands where the probe left it.
pub(crate) struct CloseMiss<'inp, L>
where
  L: Lexer<'inp>,
{
  /// The committed offset at probe time; see [`Scanned`](ClosePayload::Scanned).
  #[cfg(debug_assertions)]
  probed_at: L::Offset,
  _lexer: PhantomData<fn() -> (&'inp (), L)>,
}

/// The debug panic of a [`ClosePayload`] committed after the committed cursor moved.
#[cfg(debug_assertions)]
const COMMIT_PROBED_MOVED: &str = "commit_probed: the committed cursor moved between \
  `probe_close` and the commit. A `ClosePayload` is only valid while the cursor sits where the \
  probe left it, so the token about to be settled is not the one that was probed. Something in \
  the gap consumed or rewound — the end-state pass must be cursor-neutral.";

/// The debug panic of a [`CloseMiss`] read after the committed cursor moved.
#[cfg(debug_assertions)]
const CLOSE_MISS_MOVED: &str = "close_miss_token: the committed cursor moved between \
  `probe_close` and the read of the token it missed. A `CloseMiss` is only valid while the \
  cursor sits where the probe left it, so the token at the front is not the one that was \
  probed. Something in the gap consumed or rewound.";

macro_rules! try_expect_punct {
  ($($punct:ident $(:$alias:ident)? :$punct_char:literal),+$(,)?) => {
    paste::paste! {
      $(
        #[doc = "Tries to advance to the next valid token if it is " $punct " (" $punct_char "). Otherwise leaves the input unchanged."]
        ///
        /// `Ok(None)` also covers a terminal stop (limit trip / latched poison
        /// boundary); when a decline commits the caller to a different parse, use
        /// [`try_expect_or_stop`](Self::try_expect_or_stop).
        #[inline(always)]
        pub fn [< try_expect_ $punct >](
          &mut self,
        ) -> Result<Option<Spanned<L::Token, L::Span>>, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>
        where
          L::Token: crate::token::PunctuatorToken<'inp>,
        {
          self.try_expect(|t| t.data.[<is_ $punct>]())
        }

        #[doc = "Advances to the next valid token and expects it to be " $punct " (" $punct_char ")."]
        #[inline(always)]
        pub fn [< expect_ $punct >](
          &mut self,
        ) -> Result<Spanned<L::Token, L::Span>, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>
        where
          L::Token: PunctuatorToken<'inp>,
          <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error: From<UnexpectedEot<L::Offset, Lang>>
            + From<UnexpectedToken<'inp, L::Token, <L::Token as Token<'inp>>::Kind, L::Span, Lang>>,
        {
          match self.next_or_stop()? {
            Some(spanned) => {
              <Spanned<L::Token, L::Span> as SpannedPunctuatorToken<'inp, L, Lang>>::[< expect_ $punct >](spanned).map_err(Into::into)
            },
            None => Err(UnexpectedEot::eot_of(self.span().end()).into()),
          }
        }

        $(
          #[doc = "Tries to advance to the next valid token if it is " $alias " (" $punct_char "). Otherwise leaves the input unchanged."]
          ///
          /// `Ok(None)` also covers a terminal stop (limit trip / latched poison
          /// boundary); when a decline commits the caller to a different parse, use
          /// [`try_expect_or_stop`](Self::try_expect_or_stop).
          #[inline(always)]
          pub fn [< try_expect_ $alias >](
            &mut self,
          ) -> Result<Option<Spanned<L::Token, L::Span>>, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>
          where
            L::Token: PunctuatorToken<'inp>,
          {
            self.[< try_expect_ $punct >]()
          }

          #[doc = "Advances to the next valid token and expects it to be " $alias " (" $punct_char ")."]
          #[inline(always)]
          pub fn [< expect_ $alias >](
            &mut self,
          ) -> Result<Spanned<L::Token, L::Span>, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>
          where
            L::Token: PunctuatorToken<'inp>,
            <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error: From<UnexpectedEot<L::Offset, Lang>>
              + From<UnexpectedToken<'inp, L::Token, <L::Token as Token<'inp>>::Kind, L::Span, Lang>>,
          {
            self.[< expect_ $punct >]()
          }
        )?
      )*
    }
  };
}

impl<'inp, L, Ctx, Lang: ?Sized, Cmpl> InputRef<'inp, '_, L, Ctx, Lang, Cmpl>
where
  L: Lexer<'inp>,
  L::State: Clone,
  Ctx: ParseContext<'inp, L, Lang>,
  Cmpl: SurfaceIncomplete<'inp, L, Ctx, Lang>,
{
  try_expect_punct!(
    // Delimiters
    open_angle:less_than:"<",
    close_angle:greater_than:">",
    open_brace:"{",
    close_brace:"}",
    open_paren:"(",
    close_paren:")",
    open_bracket:"[",
    close_bracket:"]",

    // ASCII Punctuation
    at:"@",
    asterisk:"*",
    ampersand: "&",
    apostrophe:"'",
    backtick:"`",
    backslash:"\\",
    caret:"^",
    comma:",",
    colon:":",
    dot:".",
    dollar:"$",
    double_quote:"\"",
    equal:"=",
    exclamation:bang:"!",
    hash:"#",
    hyphen:minus:"-",
    pipe:"|",
    plus:"+",
    percent:"%",
    question:"?",
    slash:"/",
    semicolon:";",
    tilde:"~",
    underscore:"_",

    // Multi-character Punctuators
    arrow:thin_arrow:"->",
    fat_arrow:"=>",
    pipe_arrow:pipe_forward:"|>",

    // Equal related
    colon_equal:colon_assign:":=",
    logical_equal: "==",
    logical_not_equal: "!=",
    strict_equal: "===",
    strict_not_equal: "!==",
    less_than_or_equal: "<=",
    greater_than_or_equal: ">=",
    strict_less_than_or_equal: "<==",
    strict_greater_than_or_equal: ">==",

    plus_equal:add_assign: "+=",
    hyphen_equal:sub_assign: "-=",
    asterisk_equal:mul_assign: "*=",
    exponentiation_equal:exponentiation_assign: "**=",
    slash_equal:div_assign: "/=",
    backslash_equal: "\\=",

    percent_equal:rem_assign: "%=",

    ampersand_equal:bitand_assign: "&=",
    pipe_equal:bitor_assign: "|=",
    caret_equal:xor_assign: "^=",

    shl_equal:shl_assign: "<<=",
    shr_equal:shr_assign: ">>=",
    sar_equal:sar_assign: ">>>=",

    shl: "<<",
    shr: ">>",
    sar: ">>>",

    increment: "++",
    decrement: "--",
    exponentiation: "**",

    logical_and: "&&",
    logical_or: "||",

    double_colon:"::",
    spread: "...",
    null_coalesce: "??",
    optional_chain: "?.",

    // Trivia
    tab:"\t",
    newline:"\n",
    carriage_return:"\r",
    crlf:"\r\n",
    space:" ",
  );

  /// Advances to the next valid token and expects it to satisfy the predicate.
  ///
  /// Emits any lexer errors encountered. If a valid token is found, calls `pred`.
  /// If `pred` returns `true`, the token is consumed and returned.
  /// Otherwise, the token remains in the cache and `Ok(None)` is returned.
  ///
  /// `Ok(None)` also covers a terminal stop (limit trip / latched poison
  /// boundary); when a decline commits the caller to a different parse, use
  /// [`try_expect_or_stop`](Self::try_expect_or_stop).
  #[inline]
  pub fn try_expect<F>(
    &mut self,
    mut pred: F,
  ) -> Result<Option<Spanned<L::Token, L::Span>>, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>
  where
    F: FnMut(Spanned<&L::Token, &L::Span>) -> bool,
  {
    trace_event!(self, "try_expect");
    if !self.has_front() {
      return self.try_expect_on_input(pred);
    }

    // pop from cache if matching
    Ok(self.take_front_if(|t| pred(t.token().copied())).map(|tok| {
      let latch = self.take_front_latch();
      let (lexed, state) = tok.into_components();
      let (span, tok) = lexed.into_components();
      self.commit_token(&tok, &span, state, CommitLatch::FromRetained(latch));

      Spanned::new(span, tok)
    }))
  }

  /// Tries to advance to the next valid token if it satisfies `pred` — like
  /// [`try_expect`](Self::try_expect), except that a **terminal stop is an error,
  /// never a decline**.
  ///
  /// `Ok(None)` here means the thing attempted is **definitely absent**: the next
  /// valid token failed `pred` (it stays unconsumed, at the cache front), or the
  /// input has genuinely ended. A terminal stop — a resource-limit trip on this
  /// scan, or an already-latched poison boundary — is *not* evidence of absence,
  /// so it surfaces as the same end-of-input error the committed `expect_*` forms
  /// raise there, after the trip's own diagnostic has gone to the emitter
  /// (deduplicated; a fatal emitter's rejection still propagates from the scan
  /// itself). This is the primitive an attempt/decline caller should build on
  /// when a decline commits it to a different parse — see the `try_*` delimited
  /// shapes.
  ///
  /// # The one exit this cannot mark, and what reads it
  ///
  /// The parenthesis above is a gap, not a footnote. A **rejecting** (fail-fast)
  /// [`Emitter`](crate::Emitter) reports the trip by *returning* the value its
  /// `From<<L::Token as Token>::Error>` builds — that `Err` **is** the report — and the scan
  /// propagates it before this body can reach the arm that raises the terminal end-of-input.
  /// The caller then holds an ordinary-looking grammar error over an exhausted scanner, and no
  /// delegation in its [`MaybeTerminal`](crate::error::MaybeTerminal) recovers the fact, because
  /// nothing on that path is terminal-marked.
  ///
  /// The stop is on record anyway — the boundary is latched inside the crate's terminal predicate,
  /// ahead of the diagnostic ever being offered to the emitter — so
  /// [`at_scanner_stop`](Self::at_scanner_stop) answers there. A root loop deciding *"does this
  /// failure end the document"* reads it beside
  /// [`is_terminal`](crate::error::MaybeTerminal::is_terminal); every other caller of this method
  /// can keep reading the error value alone.
  #[inline]
  pub fn try_expect_or_stop<F>(
    &mut self,
    mut pred: F,
  ) -> Result<Option<Spanned<L::Token, L::Span>>, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>
  where
    F: FnMut(Spanned<&L::Token, &L::Span>) -> bool,
    <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error: From<UnexpectedEot<L::Offset, Lang>>,
  {
    trace_event!(self, "try_expect_or_stop");
    if self.has_front() {
      // A cached token is a REAL token (the cache never holds errors): a decline
      // against it is definite absence — identical to `try_expect`'s cache arm.
      return Ok(self.take_front_if(|t| pred(t.token().copied())).map(|tok| {
        let latch = self.take_front_latch();
        let (lexed, state) = tok.into_components();
        let (span, tok) = lexed.into_components();
        self.commit_token(&tok, &span, state, CommitLatch::FromRetained(latch));
        Spanned::new(span, tok)
      }));
    }
    // E4: a terminal stop is not proof of absence — surface the committed form's end-of-input
    // error, marked terminal so recovery re-raises it. Two of them: a budget refusal already on
    // record, asked first because it costs no consumer code and publishes in front of the prologue
    // (`InputRef::refusal_already_on_record`), then the folded stop gate.
    if self.refusal_already_on_record(&AtCursor) {
      return Err(
        UnexpectedEot::eot_of(self.span().end())
          .into_terminal()
          .into(),
      );
    }
    let mut resume = if !L::CAN_LATCH {
      if self.reached_boundary(self.offset()) {
        return Err(
          UnexpectedEot::eot_of(self.span().end())
            .into_terminal()
            .into(),
        );
      }
      self.resume()
    } else if self.poison_boundary.is_clear() {
      self.resume()
    } else {
      if self.reached_boundary(self.offset()) {
        return Err(
          UnexpectedEot::eot_of(self.span().end())
            .into_terminal()
            .into(),
        );
      }
      match self.resume_cold() {
        Some(resume) => resume,
        None => {
          return Err(
            UnexpectedEot::eot_of(self.span().end())
              .into_terminal()
              .into(),
          );
        }
      }
    };
    match self.scan_with(resume.parts_mut(), &AtCursor)? {
      Scan::Token(tok) => {
        if pred(tok.as_ref()) {
          let lexer = resume.into_lexer();
          let latched = L::CAN_LATCH && lexer.latched();
          self.commit_token(
            tok.data(),
            tok.span_ref(),
            lexer.into_state(),
            CommitLatch::FromScan(latched),
          );
          Ok(Some(tok))
        } else {
          let latched = L::CAN_LATCH && resume.lexer().latched();
          let (span, tok) = tok.into_components();
          let ct = CachedToken::new(Spanned::new(span, tok), resume.lexer().state().clone());
          self.hold_front(ct, Origin::Lexer);
          if latched {
            self.set_tail_latch_cold(StateLatch::Latched);
          }
          Ok(None) // E1: definite absence — the token stays at the cache front.
        }
      }
      // E3: a fresh trip whose diagnostic a recovering emitter accepted. (A fatal
      // emitter never reaches this arm — its rejection propagated out of
      // `scan_with` above.) Marked terminal so recovery re-raises it.
      Scan::Tripped => Err(
        UnexpectedEot::eot_of(self.span().end())
          .into_terminal()
          .into(),
      ),
      Scan::Eof => {
        // E5 belt-and-braces: an exhaustion produced by refusing to cross a
        // pre-latched boundary is terminal, not genuine end of input. (Under
        // Partial non-final, `scan_with` already surfaced Incomplete for every
        // non-boundary exhaustion, so Eof implies boundary there — this check
        // makes that explicit in Complete mode too.) One cold compare.
        if self.reached_boundary(resume.at()) {
          Err(
            UnexpectedEot::eot_of(self.span().end())
              .into_terminal()
              .into(),
          )
        } else {
          Ok(None) // E2: genuine end of input — the documented decline.
        }
      }
    }
  }

  /// Classifies the close position of a delimited list, distinguishing all four
  /// outcomes a delim driver must tell apart — see [`CloseStatus`].
  ///
  /// `pred` decides whether the token at the cursor is the closer. The probe is
  /// **cursor-neutral** — it never advances the committed cursor, for any outcome. On
  /// [`Close`](CloseStatus::Close) it hands back a [`ClosePayload`] recording where the
  /// closer lives: carried out by value from the scan path, or left at the cache front
  /// (peeked, not popped) on the cache path. The caller settles it later with
  /// [`commit_probed`](Self::commit_probed) at its own program point — immediately, or
  /// deferred past an end-of-list pass — and that commit re-lexes nothing, in any cache
  /// capacity, the blackhole `()` included. A scanned closer pushed back under `()` would go to
  /// the parked slot, where the next read takes it without lexing, so carrying it out saves the
  /// push-back and the re-take, not a re-scan. On [`WrongToken`](CloseStatus::WrongToken) the
  /// token is left at the front for the downstream parse, and the [`CloseMiss`] carries no copy
  /// of it.
  ///
  /// This is the structural counterpart to a close classifier built on `try_expect`,
  /// whose `Ok(None)` folds a genuine end of input together with a terminal stop:
  /// here a resource-limit trip or a latched poison boundary surfaces as
  /// [`Tripped`](CloseStatus::Tripped) — the same Tripped/Eof split
  /// [`try_expect_or_stop`](Self::try_expect_or_stop) draws — so it is never misread
  /// as EOF and never grows a spurious `Unclosed`. A fatal emitter's rejection of the
  /// trip diagnostic still propagates from the scan itself as `Err`.
  #[inline]
  pub(crate) fn probe_close<F>(
    &mut self,
    mut pred: F,
  ) -> Result<CloseStatus<'inp, L>, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>
  where
    F: FnMut(Spanned<&L::Token, &L::Span>) -> bool,
  {
    trace_event!(self, "probe_close");
    if self.has_front() {
      // A cached token is a REAL token (the cache never holds errors). Classify the front by
      // PEEK — do NOT pop it here: the probe stays cursor-neutral so a deferred commit
      // (`separated`/`separated_while`, which run `handle_end` before committing) spans the
      // elements correctly and keeps the closer in the cache if that pass errors. It is popped
      // and settled later by `commit_probed`. A miss copies nothing out: the token stays at the
      // front, where a driver that reports it reads it.
      let peeked = self
        .front()
        .expect("a front token is present")
        .token()
        .copied();
      return Ok(if pred(peeked) {
        CloseStatus::Close(ClosePayload::AtFront {
          #[cfg(debug_assertions)]
          probed_at: self.span.end_ref().clone(),
        })
      } else {
        CloseStatus::WrongToken(self.close_miss())
      });
    }
    // A budget refusal already on record, or a latched poison boundary at the cursor: either is a
    // terminal stop, not proof of absence — mirrors `try_expect_or_stop`'s E4.
    if self.refusal_already_on_record(&AtCursor) {
      return Ok(CloseStatus::Tripped);
    }
    let mut resume = if !L::CAN_LATCH {
      if self.reached_boundary(self.offset()) {
        return Ok(CloseStatus::Tripped);
      }
      self.resume()
    } else if self.poison_boundary.is_clear() {
      self.resume()
    } else {
      if self.reached_boundary(self.offset()) {
        return Ok(CloseStatus::Tripped);
      }
      match self.resume_cold() {
        Some(resume) => resume,
        None => return Ok(CloseStatus::Tripped),
      }
    };
    match self.scan_with(resume.parts_mut(), &AtCursor)? {
      Scan::Token(tok) => {
        if pred(tok.as_ref()) {
          // Close (scan origin): carry the scanned closer OUT by value (token + post-token
          // state) rather than push it back. Pushed back, it would go to the cache front, or to
          // the parked slot under the blackhole `()`, and the commit would take it from there
          // without lexing; carrying it saves that push-back and re-take. The scan never
          // advanced the committed cursor, so this is already neutral; `commit_probed` settles
          // it by value with no second scan, in every cache capacity.
          let (span, token) = tok.into_components();
          // Stamped BEFORE the resume is consumed: the scan never advanced the committed
          // cursor, so this reads the same offset the caller must still be at when it commits.
          #[cfg(debug_assertions)]
          let probed_at = self.span.end_ref().clone();
          let lexer = resume.into_lexer();
          let latched = L::CAN_LATCH && lexer.latched();
          Ok(CloseStatus::Close(ClosePayload::Scanned {
            carried: CachedToken::new(Spanned::new(span, token), lexer.into_state()),
            latched,
            #[cfg(debug_assertions)]
            probed_at,
          }))
        } else {
          // Not the closer. It goes back to the front of the stream, where the next read finds
          // it: the cache front, or the parked slot under a cache that holds nothing. The answer
          // carries no copy of it.
          let latched = L::CAN_LATCH && resume.lexer().latched();
          let (span, token) = tok.into_components();
          let ct = CachedToken::new(Spanned::new(span, token), resume.lexer().state().clone());
          self.hold_front(ct, Origin::Lexer);
          if latched {
            self.set_tail_latch_cold(StateLatch::Latched);
          }
          Ok(CloseStatus::WrongToken(self.close_miss()))
        }
      }
      // A fresh trip whose diagnostic a recovering emitter accepted. (A fatal emitter
      // never reaches this arm — its rejection propagated out of `scan_with` above.)
      Scan::Tripped => Ok(CloseStatus::Tripped),
      Scan::Eof => {
        // An exhaustion produced by refusing to cross a pre-latched boundary is
        // terminal, not genuine end of input — mirrors `try_expect_or_stop`'s E5.
        if self.reached_boundary(resume.at()) {
          Ok(CloseStatus::Tripped)
        } else {
          Ok(CloseStatus::Eof)
        }
      }
    }
  }

  /// The answer of a probe that missed: empty in release, and stamped in a debug build with the
  /// committed offset its contract keys on. The probe is cursor-neutral, so the stamp reads the
  /// same offset on either arm.
  #[inline(always)]
  fn close_miss(&self) -> CloseMiss<'inp, L> {
    CloseMiss {
      #[cfg(debug_assertions)]
      probed_at: self.span.end_ref().clone(),
      _lexer: PhantomData,
    }
  }

  /// The temporal half of the contract a probe's answer carries, [`ClosePayload`]'s and
  /// [`CloseMiss`]'s alike, made checkable.
  ///
  /// An answer is valid only while the committed cursor sits where `probe_close` left it.
  /// Everything between the probe and the answer's use — the end-state pass the deferred drivers
  /// run before a commit, the absence gates a close-miss arm runs before its report — must be
  /// cursor-neutral. Nothing enforced that; the contract was prose, and a future edit that
  /// consumed or rewound in the gap would commit, or report, the wrong token silently.
  ///
  /// It keys on the **committed** position — `span().end()` — and on nothing else, deliberately.
  /// `offset()` is the newest lexed token's end and `cursor()` is the cache-front position;
  /// both move under ordinary lookahead, which is legal in the gap. Asserting on either would
  /// fire on legal histories, which is the defect class this check exists to avoid becoming.
  /// Measured, not assumed: keyed on `offset()`, the misuse cell does not fire, because a peek
  /// has already moved it before the probe runs.
  ///
  /// `misuse` is the panic message, which names the caller and the answer it was spending.
  #[cfg(debug_assertions)]
  #[inline]
  fn assert_probe_still_current(&self, probed_at: &L::Offset, misuse: &str) {
    debug_assert!(self.span.end_ref() == probed_at, "{misuse}");
  }

  /// Commits a closer classified by [`probe_close`](Self::probe_close), advancing the cursor
  /// over it **without re-lexing** — dispatching on the [`ClosePayload`] origin. Both origins
  /// converge on the one [`commit_token`](Self::commit_token) settle + the per-site state
  /// write, so the closer is committed **exactly once**, cache-independently:
  ///
  /// - [`Scanned`](ClosePayload::Scanned): the token carried out of the scan is settled by
  ///   value. A pushed-back closer would not be re-lexed either: under the blackhole `()` it
  ///   goes to the parked slot, where the next read takes it without lexing. Carrying it saves
  ///   the push-back and the re-take.
  /// - [`AtFront`](ClosePayload::AtFront): the closer was left at the front of the stream by the
  ///   probe; take it now (`try_expect`'s front arm, which never re-lexes) and settle it. Taking
  ///   it here — not at probe time — keeps `cursor` neutral until this commit point, so the
  ///   deferred (`separated`) drivers span `handle_end` correctly and an error before this call
  ///   leaves the closer at the front for recovery.
  ///
  /// The caller runs this immediately (immediate-commit drivers) or deferred past the
  /// end-of-list pass (`separated`/`separated_while`).
  #[inline]
  pub(crate) fn commit_probed(
    &mut self,
    payload: ClosePayload<'inp, L>,
  ) -> Spanned<L::Token, L::Span> {
    let (carried, latch) = match payload {
      ClosePayload::Scanned {
        carried,
        latched,
        #[cfg(debug_assertions)]
        probed_at,
      } => {
        #[cfg(debug_assertions)]
        self.assert_probe_still_current(&probed_at, COMMIT_PROBED_MOVED);
        (
          carried,
          if L::CAN_LATCH {
            StateLatch::from_bool(latched)
          } else {
            StateLatch::Unlatched
          },
        )
      }
      // The probe left the closer at the front of the stream; take it at the commit point (never
      // a re-lex — a retained token is a fully lexed token).
      ClosePayload::AtFront {
        #[cfg(debug_assertions)]
        probed_at,
      } => {
        #[cfg(debug_assertions)]
        self.assert_probe_still_current(&probed_at, COMMIT_PROBED_MOVED);
        let tok = self
          .take_front()
          .expect("commit_probed(AtFront): the probed closer is still at the front");
        let latch = self.take_front_latch();
        (tok, latch)
      }
    };
    let (lexed, state) = carried.into_components();
    let (span, tok) = lexed.into_components();
    self.commit_token(&tok, &span, state, CommitLatch::FromRetained(latch));
    Spanned::new(span, tok)
  }

  /// The token a close probe found where the closer belongs, cloned from the front of the stream,
  /// where the probe left it in every cache capacity. It is the miss's twin of
  /// [`commit_probed`](Self::commit_probed): it spends the answer, and it lexes nothing.
  ///
  /// # Panics
  ///
  /// If the front of the stream is empty. The read needs the front to still hold the probed
  /// token, and nothing in a miss arm's gap re-keys, restores or clears the stream; the debug
  /// stamp checks only that the committed cursor has not moved since the probe.
  #[cold]
  #[inline(never)]
  pub(crate) fn close_miss_token(&self, miss: CloseMiss<'inp, L>) -> Spanned<L::Token, L::Span> {
    let CloseMiss {
      #[cfg(debug_assertions)]
      probed_at,
      ..
    } = miss;
    #[cfg(debug_assertions)]
    self.assert_probe_still_current(&probed_at, CLOSE_MISS_MOVED);
    self
      .front()
      .expect("close_miss_token: the probed token is still at the front of the stream")
      .token()
      .copied()
      .cloned()
  }

  /// Reports a close miss as `make` words it, unless the emitter already holds a live report
  /// naming that very token: *one junk token, one report*. The token is read from the front by
  /// [`close_miss_token`](Self::close_miss_token), and the suppression is keyed on the end of its
  /// span.
  // `many`'s delimited/separated drivers are the only callers of the one-junk-token-one-report
  // pair, and so of this.
  #[cfg(feature = "many")]
  #[cold]
  #[inline(never)]
  pub(crate) fn report_close_miss<F>(
    &mut self,
    miss: CloseMiss<'inp, L>,
    make: F,
  ) -> Result<(), <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>
  where
    F: FnOnce(Spanned<L::Token, L::Span>) -> crate::error::UnexpectedTokenOf<'inp, L, Lang>,
  {
    let wrong = self.close_miss_token(miss);
    if self.front_report_live(wrong.span_ref().end_ref()) {
      return Ok(());
    }
    self.emitter().emit_unexpected_token(make(wrong))
  }

  /// Advances to the next valid token and expects it to satisfy the predicate.
  ///
  /// Emits any lexer errors encountered. If a valid token is found, calls `pred`.
  /// If `pred` returns `Some(output)`, the token is consumed and `(output, token)` is returned.
  /// If `pred` returns `None`, the token remains in the cache and `Ok(None)` is returned.
  ///
  /// `Ok(None)` also covers a terminal stop (limit trip / latched poison
  /// boundary); when a decline commits the caller to a different parse, use
  /// [`try_expect_or_stop`](Self::try_expect_or_stop).
  #[inline]
  pub fn try_expect_map<O, F>(
    &mut self,
    mut pred: F,
  ) -> Result<
    Option<(O, Spanned<L::Token, L::Span>)>,
    <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error,
  >
  where
    F: FnMut(Spanned<&L::Token, &L::Span>) -> Option<O>,
  {
    trace_event!(self, "try_expect_map");
    if !self.has_front() {
      return self.try_expect_map_on_input(pred);
    }

    let mut output = None;
    Ok(
      self
        .take_front_if(|t| match pred(t.token().copied()) {
          Some(out) => {
            output = Some(out);
            true
          }
          None => false,
        })
        .map(|tok| {
          let latch = self.take_front_latch();
          let (lexed, state) = tok.into_components();
          let (span, tok) = lexed.into_components();
          self.commit_token(&tok, &span, state, CommitLatch::FromRetained(latch));
          (output.unwrap(), Spanned::new(span, tok))
        }),
    )
  }

  /// Tries to advance to the next valid token, mapping it through `pred` — like
  /// [`try_expect_map`](Self::try_expect_map), except that a **terminal stop is an error,
  /// never a decline**.
  ///
  /// This is the map-shaped twin of [`try_expect_or_stop`](Self::try_expect_or_stop): `Ok(None)`
  /// means the thing attempted is **definitely absent** (the next valid token mapped to `None` and
  /// stays at the cache front, or the input has genuinely ended), while a terminal stop — a
  /// resource-limit trip on this scan, or an already-latched poison boundary — surfaces as the same
  /// terminal-marked end-of-input error the committed forms raise, after the trip's own diagnostic
  /// has gone to the emitter (deduplicated). A fatal emitter's rejection of that diagnostic still
  /// propagates from the scan itself — but as *that emitter's* value, converted from the lexer
  /// error, so it carries **no** terminal mark: no `UnexpectedEnd` is built on that path for
  /// [`into_terminal`](crate::error::UnexpectedEnd::into_terminal) to raise a flag on. The arm of
  /// your error type holding a lexer error is what answers for it; see
  /// [`MaybeTerminal`](crate::error::MaybeTerminal#where-the-set-stops-being-closed). It is the
  /// primitive a map-shaped attempt (the token-pratt LHS/RHS classifier) should build on when a
  /// decline commits it to a different parse.
  // Every Pratt driver's loop reads its heads through here, so it is forced inline where the
  // build optimises. At opt-level 0, where no two slots share storage, a forced inline would add
  // every slot of this read's inline tree to the loop's frame; see `tokora_unoptimized` in
  // `build.rs`.
  #[cfg_attr(not(tokora_unoptimized), inline(always))]
  #[cfg_attr(tokora_unoptimized, inline)]
  pub fn try_expect_map_or_stop<O, F>(
    &mut self,
    mut pred: F,
  ) -> Result<
    Option<(O, Spanned<L::Token, L::Span>)>,
    <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error,
  >
  where
    F: FnMut(Spanned<&L::Token, &L::Span>) -> Option<O>,
    <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error: From<UnexpectedEot<L::Offset, Lang>>,
  {
    trace_event!(self, "try_expect_map_or_stop");
    if !self.has_front() {
      return self.try_expect_map_or_stop_on_input(pred);
    }

    // A cached token is a REAL token: a decline against it is definite absence —
    // identical to `try_expect_map`'s cache arm.
    let mut output = None;
    Ok(
      self
        .take_front_if(|t| match pred(t.token().copied()) {
          Some(out) => {
            output = Some(out);
            true
          }
          None => false,
        })
        .map(|tok| {
          let latch = self.take_front_latch();
          let (lexed, state) = tok.into_components();
          let (span, tok) = lexed.into_components();
          self.commit_token(&tok, &span, state, CommitLatch::FromRetained(latch));
          (output.unwrap(), Spanned::new(span, tok))
        }),
    )
  }

  /// Advances to the next valid token and expects it to satisfy the predicate.
  ///
  /// Emits any lexer errors encountered. If a valid token is found, calls `pred`.
  /// If `pred` returns `Some(Ok(output))`, the token is consumed and `(output, token)` is returned.
  /// If `pred` returns `Some(Err(error))`, the token is consumed and `Err(error)` is returned.
  /// If `pred` returns `None`, the token remains in the cache and `Ok(None)` is returned.
  ///
  /// `Ok(None)` also covers a terminal stop (limit trip / latched poison
  /// boundary); when a decline commits the caller to a different parse, use
  /// [`try_expect_or_stop`](Self::try_expect_or_stop).
  pub fn try_expect_and_then<O, F>(
    &mut self,
    mut pred: F,
  ) -> Result<
    Option<(O, Spanned<L::Token, L::Span>)>,
    <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error,
  >
  where
    F: FnMut(
      Spanned<&L::Token, &L::Span>,
    ) -> Option<Result<O, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>>,
  {
    trace_event!(self, "try_expect_and_then");
    if !self.has_front() {
      return self.try_expect_and_then_on_input(pred);
    }

    let mut output = None;
    if let Some(tok) = self.take_front_if(|t| match pred(t.token().copied()) {
      Some(res) => {
        output = Some(res);
        true
      }
      None => false,
    }) {
      let latch = self.take_front_latch();
      let (lexed, state) = tok.into_components();
      let (span, tok) = lexed.into_components();
      self.commit_token(&tok, &span, state, CommitLatch::FromRetained(latch));

      return match output {
        Some(res) => res.map(|o| Some((o, Spanned::new(span, tok)))),
        None => Ok(None),
      };
    }

    Ok(None)
  }

  #[inline]
  fn try_expect_and_then_on_input<O, F>(
    &mut self,
    mut pred: F,
  ) -> Result<
    Option<(O, Spanned<L::Token, L::Span>)>,
    <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error,
  >
  where
    F: FnMut(
      Spanned<&L::Token, &L::Span>,
    ) -> Option<Result<O, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>>,
  {
    // A budget refusal already on record owes this entry a stop, and
    // `InputRef::refusal_already_on_record` publishes it in front of the prologue below rather
    // than behind it. A sticky limit trip latches a poison boundary: at or past the durable
    // frontier, stop without rebuilding a lexer, mirroring the short-circuit in
    // `next()`; strictly before it, lexing proceeds (replaying a drained prefix). A
    // scan that finds no matching token yields `Ok(None)`, the poisoned outcome too.
    if self.refusal_already_on_record(&AtCursor) {
      return Ok(None);
    }

    let mut resume = if !L::CAN_LATCH {
      if self.reached_boundary(self.offset()) {
        return Ok(None);
      }
      self.resume()
    } else if self.poison_boundary.is_clear() {
      self.resume()
    } else {
      if self.reached_boundary(self.offset()) {
        return Ok(None);
      }
      match self.resume_cold() {
        Some(resume) => resume,
        None => return Ok(None),
      }
    };

    match self.scan_with(resume.parts_mut(), &AtCursor)? {
      Scan::Token(tok) => match pred(tok.as_ref()) {
        Some(output) => {
          let lexer = resume.into_lexer();
          let latched = L::CAN_LATCH && lexer.latched();
          self.commit_token(
            tok.data(),
            tok.span_ref(),
            lexer.into_state(),
            CommitLatch::FromScan(latched),
          );
          output.map(|o| Some((o, tok)))
        }
        None => {
          let latched = L::CAN_LATCH && resume.lexer().latched();
          let (span, tok) = tok.into_components();
          // put back the token into cache as it was peeked
          let ct = CachedToken::new(Spanned::new(span, tok), resume.lexer().state().clone());
          self.hold_front(ct, Origin::Lexer);
          if latched {
            self.set_tail_latch_cold(StateLatch::Latched);
          }
          Ok(None)
        }
      },
      Scan::Tripped | Scan::Eof => Ok(None),
    }
  }

  #[inline]
  fn try_expect_on_input<F>(
    &mut self,
    mut pred: F,
  ) -> Result<Option<Spanned<L::Token, L::Span>>, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>
  where
    F: FnMut(Spanned<&L::Token, &L::Span>) -> bool,
  {
    // A budget refusal already on record owes this entry a stop, and
    // `InputRef::refusal_already_on_record` publishes it in front of the prologue below rather
    // than behind it. A sticky limit trip latches a poison boundary: at or past the durable
    // frontier, stop without rebuilding a lexer, mirroring the short-circuit in
    // `next()`; strictly before it, lexing proceeds (replaying a drained prefix). A
    // scan that finds no matching token yields `Ok(None)`, the poisoned outcome too.
    if self.refusal_already_on_record(&AtCursor) {
      return Ok(None);
    }

    let mut resume = if !L::CAN_LATCH {
      if self.reached_boundary(self.offset()) {
        return Ok(None);
      }
      self.resume()
    } else if self.poison_boundary.is_clear() {
      self.resume()
    } else {
      if self.reached_boundary(self.offset()) {
        return Ok(None);
      }
      match self.resume_cold() {
        Some(resume) => resume,
        None => return Ok(None),
      }
    };

    match self.scan_with(resume.parts_mut(), &AtCursor)? {
      Scan::Token(tok) => {
        if pred(tok.as_ref()) {
          let lexer = resume.into_lexer();
          let latched = L::CAN_LATCH && lexer.latched();
          self.commit_token(
            tok.data(),
            tok.span_ref(),
            lexer.into_state(),
            CommitLatch::FromScan(latched),
          );
          Ok(Some(tok))
        } else {
          let latched = L::CAN_LATCH && resume.lexer().latched();
          let (span, tok) = tok.into_components();
          // put back the token into cache as it was peeked
          let ct = CachedToken::new(Spanned::new(span, tok), resume.lexer().state().clone());
          self.hold_front(ct, Origin::Lexer);
          if latched {
            self.set_tail_latch_cold(StateLatch::Latched);
          }
          Ok(None)
        }
      }
      Scan::Tripped | Scan::Eof => Ok(None),
    }
  }

  #[inline]
  fn try_expect_map_on_input<O, F>(
    &mut self,
    mut pred: F,
  ) -> Result<
    Option<(O, Spanned<L::Token, L::Span>)>,
    <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error,
  >
  where
    F: FnMut(Spanned<&L::Token, &L::Span>) -> Option<O>,
  {
    // A budget refusal already on record owes this entry a stop, and
    // `InputRef::refusal_already_on_record` publishes it in front of the prologue below rather
    // than behind it. A sticky limit trip latches a poison boundary: at or past the durable
    // frontier, stop without rebuilding a lexer, mirroring the short-circuit in
    // `next()`; strictly before it, lexing proceeds (replaying a drained prefix). A
    // scan that finds no matching token yields `Ok(None)`, the poisoned outcome too.
    if self.refusal_already_on_record(&AtCursor) {
      return Ok(None);
    }

    let mut resume = if !L::CAN_LATCH {
      if self.reached_boundary(self.offset()) {
        return Ok(None);
      }
      self.resume()
    } else if self.poison_boundary.is_clear() {
      self.resume()
    } else {
      if self.reached_boundary(self.offset()) {
        return Ok(None);
      }
      match self.resume_cold() {
        Some(resume) => resume,
        None => return Ok(None),
      }
    };

    match self.scan_with(resume.parts_mut(), &AtCursor)? {
      Scan::Token(tok) => {
        if let Some(out) = pred(tok.as_ref()) {
          let lexer = resume.into_lexer();
          let latched = L::CAN_LATCH && lexer.latched();
          self.commit_token(
            tok.data(),
            tok.span_ref(),
            lexer.into_state(),
            CommitLatch::FromScan(latched),
          );
          Ok(Some((out, tok)))
        } else {
          let latched = L::CAN_LATCH && resume.lexer().latched();
          let (span, tok) = tok.into_components();
          // put back the token into cache as it was peeked
          let ct = CachedToken::new(Spanned::new(span, tok), resume.lexer().state().clone());
          self.hold_front(ct, Origin::Lexer);
          if latched {
            self.set_tail_latch_cold(StateLatch::Latched);
          }
          Ok(None)
        }
      }
      Scan::Tripped | Scan::Eof => Ok(None),
    }
  }

  /// The cache-empty scan path of [`try_expect_map_or_stop`](Self::try_expect_map_or_stop), split
  /// out to mirror `try_expect_map`'s shape and forced inline into it, so it goes wherever that
  /// read goes: into the token-pratt hot loop where the build optimises.
  #[inline(always)]
  fn try_expect_map_or_stop_on_input<O, F>(
    &mut self,
    mut pred: F,
  ) -> Result<
    Option<(O, Spanned<L::Token, L::Span>)>,
    <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error,
  >
  where
    F: FnMut(Spanned<&L::Token, &L::Span>) -> Option<O>,
    <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error: From<UnexpectedEot<L::Offset, Lang>>,
  {
    // A budget refusal already on record, or the folded stop gate: either is a terminal stop,
    // not proof of absence — mirrors `try_expect_or_stop`'s E4.
    if self.refusal_already_on_record(&AtCursor) {
      return Err(
        UnexpectedEot::eot_of(self.span().end())
          .into_terminal()
          .into(),
      );
    }
    let mut resume = if !L::CAN_LATCH {
      if self.reached_boundary(self.offset()) {
        return Err(
          UnexpectedEot::eot_of(self.span().end())
            .into_terminal()
            .into(),
        );
      }
      self.resume()
    } else if self.poison_boundary.is_clear() {
      self.resume()
    } else {
      if self.reached_boundary(self.offset()) {
        return Err(
          UnexpectedEot::eot_of(self.span().end())
            .into_terminal()
            .into(),
        );
      }
      match self.resume_cold() {
        Some(resume) => resume,
        None => {
          return Err(
            UnexpectedEot::eot_of(self.span().end())
              .into_terminal()
              .into(),
          );
        }
      }
    };
    match self.scan_with(resume.parts_mut(), &AtCursor)? {
      Scan::Token(tok) => match pred(tok.as_ref()) {
        Some(output) => {
          let lexer = resume.into_lexer();
          let latched = L::CAN_LATCH && lexer.latched();
          self.commit_token(
            tok.data(),
            tok.span_ref(),
            lexer.into_state(),
            CommitLatch::FromScan(latched),
          );
          Ok(Some((output, tok)))
        }
        None => {
          let latched = L::CAN_LATCH && resume.lexer().latched();
          let (span, t) = tok.into_components();
          let ct = CachedToken::new(Spanned::new(span, t), resume.lexer().state().clone());
          self.hold_front(ct, Origin::Lexer);
          if latched {
            self.set_tail_latch_cold(StateLatch::Latched);
          }
          Ok(None) // definite absence — the token stays at the cache front.
        }
      },
      // A fresh trip whose diagnostic a recovering emitter accepted. (A fatal emitter never
      // reaches this arm — its rejection propagated out of `scan_with` above.) Marked terminal
      // so recovery re-raises it — mirrors `try_expect_or_stop`'s E3.
      Scan::Tripped => Err(
        UnexpectedEot::eot_of(self.span().end())
          .into_terminal()
          .into(),
      ),
      Scan::Eof => {
        // An exhaustion produced by refusing to cross a pre-latched boundary is terminal,
        // not genuine end of input — mirrors `try_expect_or_stop`'s E5.
        if self.reached_boundary(resume.at()) {
          Err(
            UnexpectedEot::eot_of(self.span().end())
              .into_terminal()
              .into(),
          )
        } else {
          Ok(None)
        }
      }
    }
  }

  /// Classify the head, then project it by value — one named operation.
  ///
  /// `classify` sees the head by reference, so the classification runs **once**; on
  /// accept the token is committed — the emitter's committed-token hook runs — and
  /// the token then moves **by value** into `project`, which extracts the payload
  /// without a clone. `project`'s error is a real error, never a decline: by the time
  /// it runs, `classify` has already accepted and the token is committed.
  ///
  /// `Ok(None)` follows [`try_expect`](Self::try_expect): definite absence (the head
  /// stays at the cache front, unconsumed) *or* a terminal stop. When a decline
  /// commits the caller to a different parse, use
  /// [`try_expect_take_or_stop`](Self::try_expect_take_or_stop), which raises on a
  /// terminal stop instead of folding it into absence.
  ///
  /// # Panics
  ///
  /// Nothing here catches a panic out of `project`. If it panics, the token is gone
  /// with the closure frame — but the commit has already happened and no transaction
  /// is open, so the input's structural state is settled exactly as it is for a
  /// caller of [`try_expect`](Self::try_expect) that panics after taking the returned
  /// token.
  #[inline]
  pub fn try_expect_take<O, C, P>(
    &mut self,
    classify: C,
    project: P,
  ) -> Result<Option<O>, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>
  where
    C: FnMut(Spanned<&L::Token, &L::Span>) -> bool,
    P: FnOnce(
      Spanned<L::Token, L::Span>,
    ) -> Result<O, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>,
  {
    trace_event!(self, "try_expect_take");
    match self.try_expect(classify)? {
      Some(sp) => project(sp).map(Some),
      None => Ok(None),
    }
  }

  /// The or_stop twin of [`try_expect_take`](Self::try_expect_take) — a terminal stop
  /// is an error, never a decline.
  ///
  /// `Ok(None)` means the head is definitely absent (it stays at the cache front,
  /// unconsumed) or the input genuinely ended. A resource-limit trip or a latched
  /// poison boundary raises the terminal end-of-input error instead, so a caller that
  /// commits to a different parse on a decline never mistakes a halt for a grammar
  /// choice.
  ///
  /// The classification is [`try_expect_or_stop`](Self::try_expect_or_stop)'s, so the mark
  /// is too: it is what an **accepting** emitter earns, after the trip's own diagnostic has
  /// gone to it. A fatal emitter's rejection of that diagnostic still propagates from the
  /// scan itself — but as *that emitter's* value, converted from the lexer error, so it
  /// carries **no** terminal mark, and the arm of your error type holding a lexer error is
  /// what answers for it; see
  /// [`MaybeTerminal`](crate::error::MaybeTerminal#where-the-set-stops-being-closed).
  ///
  /// # Panics
  ///
  /// Same posture as [`try_expect_take`](Self::try_expect_take).
  #[inline]
  pub fn try_expect_take_or_stop<O, C, P>(
    &mut self,
    classify: C,
    project: P,
  ) -> Result<Option<O>, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>
  where
    C: FnMut(Spanned<&L::Token, &L::Span>) -> bool,
    P: FnOnce(
      Spanned<L::Token, L::Span>,
    ) -> Result<O, <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error>,
    <Ctx::Emitter as Emitter<'inp, L, Lang>>::Error: From<UnexpectedEot<L::Offset, Lang>>,
  {
    trace_event!(self, "try_expect_take_or_stop");
    match self.try_expect_or_stop(classify)? {
      Some(sp) => project(sp).map(Some),
      None => Ok(None),
    }
  }
}
