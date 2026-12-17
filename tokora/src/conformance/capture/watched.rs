//! The lexer under test, as every path in the kit — raw checks, refill legs, and [`Budgeted`]
//! `Input` sessions alike — drives it.
//!
//! A private module, so that the lexer inside a [`Watched`] is out of reach of every path that
//! drives one: a path can only ask the wrapper, and the wrapper answers with what it has checked.
//! Every item `lex` produces is held to checks 3, 5 and 8 before anything reads it — the refill
//! holdback, an input session, a comparison, a bump — and after a lexer error `lex` reads
//! `check()` where the input layer reads it, once, and keeps the verdict for every terminal probe
//! to ask. The span the first `None` leaves is held to check 4, then compared with every later
//! read and every later `None`'s through [`compare_span`]. The read frontier is read only through
//! [`Watched::frontier`], which holds it to check 7 at the read.
//!
//! [`Subject`] is the only way to build one, and [`Budgeted`] wraps [`Watched`] directly, so no
//! path outside this module can hold or call an unwatched lexer.

use super::*;

/// The lexer under test over one source, and the only constructor of a [`Watched`].
pub(in crate::conformance) struct Subject<'inp, L>
where
  L: Lexer<'inp>,
{
  /// The source every lexer it builds lexes.
  buf: &'inp L::Source,
  /// Whether those lexers are held to the position clause.
  positions: Positions,
}

impl<'inp, L> Subject<'inp, L>
where
  L: Lexer<'inp>,
{
  /// The lexer under test over `buf`.
  pub(in crate::conformance) fn new(buf: &'inp L::Source, positions: Positions) -> Self {
    Self { buf, positions }
  }

  /// Whether lexers built from this subject enforce the position clause.
  pub(in crate::conformance) fn positions(&self) -> Positions {
    self.positions
  }

  /// A lexer built with `L::new`, at the start of the source.
  pub(in crate::conformance) fn fresh(&self) -> Watched<'inp, L> {
    Watched::wrap(
      L::new(self.buf),
      self.buf,
      self.positions,
      L::Offset::default(),
    )
  }

  /// A lexer built with `L::with_state`, ready for its pre-lex [`Watched::bump`].
  pub(in crate::conformance) fn with_state(&self, state: L::State) -> Watched<'inp, L> {
    Watched::wrap(
      L::with_state(self.buf, state),
      self.buf,
      self.positions,
      L::Offset::default(),
    )
  }

  /// A lexer built with `L::with_state` and bumped to `at`: the resume every input-layer read
  /// performs.
  pub(in crate::conformance) fn resume(&self, state: L::State, at: L::Offset) -> Watched<'inp, L> {
    let mut watched = self.with_state(state);
    watched.bump(&at);
    watched
  }

  /// The state a lexer over the source starts in.
  pub(in crate::conformance) fn initial_state(&self) -> L::State {
    L::new(self.buf).into_state()
  }
}

/// One lexer under test, which checks every item and every end of input it reports before
/// anything else can read them.
pub(in crate::conformance) struct Watched<'inp, L>
where
  L: Lexer<'inp>,
{
  /// The lexer. Nothing outside this module reaches it.
  inner: L,
  /// The source it lexes.
  buf: &'inp L::Source,
  /// Whether it is held to the position clause.
  positions: Positions,
  /// `c` of the contract's *No two items stand at one position*: the position the lexer started
  /// from, `0` after `new` and the offset it was bumped to after `with_state`, and then the end
  /// of the item it produced last.
  c: L::Offset,
  /// The start of the item it produced last.
  previous: Option<L::Offset>,
  /// The span of the item it produced last, checked.
  last_span: Option<L::Span>,
  /// How many items it has produced.
  produced: usize,
  /// The span it reported at its first `None`, checked, once there was one.
  eof: Option<L::Span>,
  /// What `check()` answered when `lex` read it after the last lexer error, once there was one.
  verdict: Option<Result<(), <L::Token as Token<'inp>>::Error>>,
  /// Whether the pre-lex resume `bump` has already run on this instance.
  bumped: bool,
}

impl<'inp, L> Watched<'inp, L>
where
  L: Lexer<'inp>,
{
  fn wrap(inner: L, buf: &'inp L::Source, positions: Positions, c: L::Offset) -> Self {
    Self {
      inner,
      buf,
      positions,
      c,
      previous: None,
      last_span: None,
      produced: 0,
      eof: None,
      verdict: None,
      bumped: false,
    }
  }

  /// Bumps a freshly rebuilt lexer to its resume offset `n` before any `lex` call.
  pub(in crate::conformance) fn bump(&mut self, n: &L::Offset) {
    assert!(
      self.produced == 0 && self.eof.is_none() && !self.bumped,
      "tokora conformance: Watched::bump is the single pre-lex resume step after with_state"
    );
    self.inner.bump(n);
    self.c = n.clone();
    self.bumped = true;
  }

  /// The next item, checked, or `None` once the lexer is exhausted, its span checked.
  pub(in crate::conformance) fn lex(
    &mut self,
  ) -> Result<Option<Item<'inp, L>>, Violation<'inp, L>> {
    let index = self.produced;
    let checked = match self.inner.lex() {
      Some(item) => self.check_item(item).map(Some),
      None => self.check_end().map(|()| None),
    };
    checked.map_err(|breach| Violation { breach, index })
  }

  /// Checks 3, 5 and 8 on the item `lex` just produced, in this order: nothing after the end,
  /// nothing at the end of the source, a nonempty span, a start not behind the item before, a
  /// span past `c`, inside the source, and one the source slices to what `slice()` returns. Then
  /// the reads the input layer makes after an item: `check()` after a lexer error, kept as the
  /// verdict, and the state.
  fn check_item(
    &mut self,
    item: Result<L::Token, <L::Token as Token<'inp>>::Error>,
  ) -> Result<Item<'inp, L>, Breach<'inp, L>> {
    if self.eof.is_some() {
      return Err(Breach::AfterEnd);
    }
    let token = item.is_ok();
    let buf: &'inp L::Source = self.buf;
    let len = buf.len();
    // Asked before the span is read: an item here cannot lie inside the source.
    if self.positions == Positions::Checked && self.c >= len {
      return Err(Breach::PastSource {
        token,
        c: self.c.clone(),
      });
    }
    let span = self.inner.span();
    let start = span.start_ref().clone();
    let end = span.end_ref().clone();
    if end <= start {
      return Err(Breach::Empty { span });
    }
    if let Some(previous) = &self.previous
      && start < *previous
    {
      return Err(Breach::Backward {
        previous: previous.clone(),
        span,
      });
    }
    // After the two above, so a zero-width or backward span is reported as what it is. Token
    // starts then strictly increase with nothing further to ask.
    if self.positions == Positions::Checked && (start < self.c || end <= self.c) {
      return Err(Breach::Behind {
        token,
        c: self.c.clone(),
        span,
      });
    }
    if end > len {
      return Err(Breach::OutOfBounds { span, len });
    }
    // The source is asked before the lexer's own `slice` is, so a lexer is never asked for a
    // range the source refuses.
    let Some(source) = buf.slice(start.clone()..end.clone()) else {
      return Err(Breach::Unsliceable { span });
    };
    if !buf.is_boundary(start.clone()) || !buf.is_boundary(end.clone()) {
      return Err(Breach::Unsliceable { span });
    }
    let slice = self.inner.slice();
    if let Comparison::Differs(decided) = compare_by(Decided::SLICE, &source, &slice) {
      return Err(Breach::SliceDiffers {
        span,
        decided,
        source,
        slice,
      });
    }
    // `InputRef::classify` asks `check()` on the error arm and never after a token. Asked here,
    // once, so every path's terminal probe answers from the read the layer makes, in its order.
    if !token {
      self.verdict = Some(self.inner.check());
    }
    let state = self.inner.state().clone();
    self.produced += 1;
    self.previous = Some(start);
    self.last_span = Some(span.clone());
    self.c = end.clone();
    Ok(Item {
      item,
      span,
      slice,
      end,
      state,
    })
  }

  /// Check 4 on the span `lex` left by returning `None`. At the first `None` it is well-formed,
  /// ends at or past `c` and inside the source, slices, and reads the same three more times;
  /// at every later one it reads the same as the first.
  fn check_end(&mut self) -> Result<(), Breach<'inp, L>> {
    let span = self.inner.span();
    if let Some(first) = &self.eof {
      return match Self::moved(first, &span) {
        Some(decided) => Err(Breach::EndChanged {
          decided,
          first: first.clone(),
          again: span,
        }),
        None => Ok(()),
      };
    }
    let start = span.start_ref().clone();
    let end = span.end_ref().clone();
    if end < start {
      return Err(Breach::EndMalformed { span });
    }
    if end < self.c {
      return Err(Breach::EndBehind {
        span,
        c: self.c.clone(),
      });
    }
    let buf: &'inp L::Source = self.buf;
    let len = buf.len();
    if end > len {
      return Err(Breach::EndOutOfBounds { span, len });
    }
    if buf.slice(start.clone()..end.clone()).is_none()
      || !buf.is_boundary(start)
      || !buf.is_boundary(end)
    {
      return Err(Breach::EndUnsliceable { span });
    }
    // The input layer reads this span more than once.
    for _ in 0..3 {
      let again = self.inner.span();
      if let Some(decided) = Self::moved(&span, &again) {
        return Err(Breach::EndChanged {
          decided,
          first: span,
          again,
        });
      }
    }
    self.eof = Some(span);
    Ok(())
  }

  /// The read frontier after the item `lex` produced last, held to check 7 as it is read: four
  /// reads of `read_frontier()` that agree, and then `span()` read again, which must answer what
  /// `lex` checked (offsets and whole-span value), so asking did not move the lexer.
  ///
  /// Every read of the frontier in the kit is this one — the trait tier's, the refill holdback's
  /// and, through [`Budgeted`], the input layer's own — so no path acts on a value that was not
  /// checked when it was asked for.
  ///
  /// # Panics
  ///
  /// Outside the window after an item: before the first one, or once the lexer has returned
  /// `None`. The contract leaves the value unspecified there and the input layer never reads it,
  /// so a read there is the kit's defect, not the lexer's.
  pub(in crate::conformance) fn frontier(
    &self,
  ) -> Result<ReadFrontier<L::Offset>, Violation<'inp, L>> {
    let (Some(before), None) = (&self.last_span, &self.eof) else {
      panic!(
        "tokora conformance: the kit asked for a read frontier outside the window after an item, where the contract leaves it unspecified and the input layer never reads it; this is a defect in the kit, not in the lexer"
      );
    };
    let index = self.produced.saturating_sub(1);
    let frontier = self.inner.read_frontier();
    for probe in 0..3 {
      let again = self.inner.read_frontier();
      if let Comparison::Differs(decided) = compare_by(Decided::FRONTIER, &frontier, &again) {
        return Err(Violation {
          breach: Breach::FrontierChanged {
            decided,
            first: frontier,
            again,
            probe,
          },
          index,
        });
      }
    }
    let after = self.inner.span();
    match Self::moved(before, &after) {
      Some(decided) => Err(Violation {
        breach: Breach::FrontierMoved {
          decided,
          before: before.clone(),
          after,
        },
        index,
      }),
      None => Ok(frontier),
    }
  }

  /// Which component of two spans differs, as [`compare_span`] decides it, or `None` when their
  /// start offsets, end offsets, and whole-span values all agree.
  fn moved(first: &L::Span, again: &L::Span) -> Option<Decided> {
    compare_span(first, again).differs()
  }

  /// The source the kit built this lexer over: the kit's own value, not the lexer's `source()`,
  /// which the input layer never reads either.
  pub(in crate::conformance) fn buffer(&self) -> &'inp L::Source {
    self.buf
  }

  /// The span `lex` checked: the one the first `None` left, once there is one, and otherwise the
  /// span of the item it produced last. Every caller, `InputRef` through [`Budgeted`] included,
  /// reads only a span this wrapper already checked.
  ///
  /// # Panics
  ///
  /// Before the lexer has produced an item or returned `None`. There is no checked span to
  /// answer with, and no kit path reads there: the one input-layer path that does is a met
  /// token budget (#396), which no kit session sets.
  pub(in crate::conformance) fn span(&self) -> L::Span {
    if let Some(eof) = &self.eof {
      eof.clone()
    } else if let Some(last) = &self.last_span {
      last.clone()
    } else {
      panic!(
        "tokora conformance: the kit read a span before the lexer produced an item or returned None, where there is no checked span to answer with; this is a defect in the kit, not in the lexer"
      )
    }
  }

  /// `Lexer::slice`, read from the lexer again. `lex` has already held the item's slice to the
  /// source, and only [`Budgeted::slice`] asks here, which the input layer never calls.
  pub(in crate::conformance) fn slice(&self) -> <L::Source as Source<L::Offset>>::Slice<'inp> {
    self.inner.slice()
  }

  /// What `check()` answered when `lex` read it, after the last lexer error this lexer produced:
  /// the terminal probe, read once and where the input layer reads it, for every path to ask.
  ///
  /// # Panics
  ///
  /// Before the lexer has produced a lexer error. The input layer asks only on the error arm,
  /// and so does every path in the kit, so a question before one is the kit's defect.
  pub(in crate::conformance) fn verdict(&self) -> Result<(), &<L::Token as Token<'inp>>::Error> {
    match &self.verdict {
      Some(Ok(())) => Ok(()),
      Some(Err(error)) => Err(error),
      None => panic!(
        "tokora conformance: the kit asked for the check() verdict before the lexer produced a lexer error; the input layer asks only after one, so this is a defect in the kit, not in the lexer"
      ),
    }
  }

  /// The span the first `None` left, checked, once `lex` has returned one.
  pub(in crate::conformance) fn end_of_input(&self) -> Option<&L::Span> {
    self.eof.as_ref()
  }

  /// The lexer's state, by the accessor a consumed token's commit and an end-of-input commit
  /// take.
  pub(in crate::conformance) fn into_state(self) -> L::State {
    self.inner.into_state()
  }
}
