//! Looking further than the next token.

use super::*;
use crate::next::problem::Problem;

/// A look at the tokens that come, as far as one likes. It moves nothing, and passes over what the
/// lexer refuses without a word.
///
/// It goes on with the words of the input itself: [`peek`](Self::peek) and [`head`](Self::head) show
/// the next token, and [`next`](Self::next) passes it.
///
/// ```ignore
/// // `is not distinct from`, where all four are plain words
/// let mut ahead = inp.ahead();
/// for word in ["is", "not", "distinct", "from"] {
///   if ahead.head()?.is_none_or(|token| token.text() != word) {
///     return Ok(None);
///   }
///   ahead.next()?;
/// }
/// ahead.accept(4)?;
/// ```
///
/// What it lexes stays in the window, so the parser gets it from there. Behind the end of a small
/// memory it goes on without keeping, and those items are lexed again when the parser comes there.
///
/// # Stops
///
/// A [stop](Halt) that the look meets stops the parse: every read from then on gives it, whatever
/// the one who looked made of it. So where a source may go on, "the third token is not there yet" is
/// never taken for "it is not there".
///
/// A look tells nothing, with this one exception: if the lexer meets a limit of its own, the parse is
/// stopped there, and the emitter is told which limit it is. What the look passed over on the way, and
/// the lexer had refused, stays untold.
pub struct Ahead<'a, 'inp, C: Context<'inp>> {
  input: &'a mut Input<'inp, C>,
  /// How many tokens were given.
  given: usize,
  /// The next one, if it was looked at and not given yet.
  next: Option<Kind<'inp, C>>,
  /// Where the walk stands, once something behind the head was asked for.
  walk: Option<Walk<'inp, C>>,
  end: bool,
}

struct Walk<'inp, C: Context<'inp>> {
  /// The number of the next item, and where its scan starts.
  number: u64,
  at: Offset<'inp, C>,
  /// Where the last item begins.
  start: Offset<'inp, C>,
  empties: Empties,
  /// Once the walk is behind what the memory holds: the state behind the last item, and what that
  /// left aside.
  beyond: Option<Beyond<'inp, C>>,
}

type Beyond<'inp, C> = (State<'inp, C>, AsideOf<'inp, C>);

/// # Looking further
impl<'inp, C: Context<'inp>> Input<'inp, C> {
  /// Looks further than the next token.
  #[inline]
  pub fn ahead(&mut self) -> Ahead<'_, 'inp, C> {
    Ahead {
      input: self,
      given: 0,
      next: None,
      walk: None,
      end: false,
    }
  }

  /// The kinds of the next `N` tokens. `None` stands for each one that the source does not have.
  pub fn kinds<const N: usize>(&mut self) -> PResult<'inp, [Option<Kind<'inp, C>>; N], C> {
    let mut out = [None; N];
    let mut ahead = self.ahead();
    for slot in &mut out {
      *slot = ahead.next()?;
      if slot.is_none() {
        break;
      }
    }
    Ok(out)
  }
}

impl<'inp, C: Context<'inp>> Ahead<'_, 'inp, C> {
  /// The kind of the next token, which the look passes. A text that the lexer refuses is passed over.
  #[inline]
  #[allow(clippy::should_implement_trait)]
  pub fn next(&mut self) -> PResult<'inp, Option<Kind<'inp, C>>, C> {
    let next = self.peek()?;
    self.next = None;
    self.given += usize::from(next.is_some());
    Ok(next)
  }

  /// The kind of the next token. The look stays in front of it.
  #[inline]
  pub fn peek(&mut self) -> PResult<'inp, Option<Kind<'inp, C>>, C> {
    if self.next.is_none() || self.input.head == Head::Broken {
      self.next = self.find()?;
    }
    Ok(self.next)
  }

  /// The next token as it lies there: its kind, its span, its text, and the token itself. The look
  /// stays in front of it.
  pub fn head(&mut self) -> PResult<'inp, Option<HeadRef<'_, 'inp, C>>, C> {
    let Some(kind) = self.peek()? else {
      return Ok(None);
    };
    if self.given == 0 {
      return self.input.head();
    }
    self.input.head_of(self.walk.as_ref(), kind)
  }

  fn find(&mut self) -> PResult<'inp, Option<Kind<'inp, C>>, C> {
    let next = if self.given == 0 || self.input.head == Head::Broken {
      // Behind the head only a stop breaks it, which this gives.
      self.input.peek()?
    } else if self.end {
      None
    } else {
      loop {
        match self.step()? {
          What::Token(kind) => break Some(kind),
          What::End => break None,
          What::Error => {}
        }
      }
    };
    self.end = next.is_none();
    Ok(next)
  }

  /// Tells an error about what is seen here, without taking it: see [`Input::emit`].
  #[inline]
  pub fn emit(&mut self, span: Sp<'inp, C>, error: C::Error) -> PResult<'inp, (), C> {
    self.input.emit(span, error)
  }

  /// Tells what is wrong with something that is seen here, without taking it: see
  /// [`Input::problem`].
  #[inline]
  pub fn problem<P>(&mut self, span: Sp<'inp, C>, problem: P) -> PResult<'inp, (), C>
  where
    P: Problem<'inp, C::Lexer>,
    C::Error: From<P>,
  {
    self.input.problem(span, problem)
  }

  /// Tells something about what is seen here that is no error, without taking it: see
  /// [`Input::warn`].
  #[inline]
  pub fn warn(&mut self, span: Sp<'inp, C>, warning: C::Error) -> PResult<'inp, (), C> {
    self.input.warn(span, warning)
  }

  /// How many tokens were given so far.
  #[inline]
  pub const fn given(&self) -> usize {
    self.given
  }

  /// Takes the first `n` of the tokens that were given, and gives the end of the last one.
  ///
  /// The longest match is a look that goes on and remembers `given()` at each match. Nothing is
  /// lexed again but what a small memory did not keep.
  pub fn accept(self, n: usize) -> PResult<'inp, Offset<'inp, C>, C> {
    for _ in 0..n.min(self.given) {
      self.input.peek()?;
      self.input.take();
    }
    Ok(self.input.offset())
  }

  /// The next item of the walk, from the window or from a scan.
  fn step(&mut self) -> PResult<'inp, What<Kind<'inp, C>>, C> {
    let inp = &mut *self.input;
    let walk = match &mut self.walk {
      Some(walk) => walk,
      none => {
        if inp.cold.open == back::Level::NONE {
          inp.forget_behind();
        }
        none.insert(Walk {
          number: inp.cold.next,
          at: inp.end.clone(),
          start: inp.start.clone(),
          empties: inp.cold.empties,
          beyond: None,
        })
      }
    };
    if walk.empties.too_many() {
      return Err(inp.stop_with(Halt::Stuck {
        at: walk.at.clone(),
      }));
    }
    let c = &mut inp.cold;
    let len = c.window.len();
    if len == 0 && walk.beyond.is_none() {
      c.first = walk.number;
    }
    let seen = if walk.beyond.is_none() {
      let slot = c.slot(walk.number);
      slot.map(|slot| (slot.what, slot.start.clone(), slot.end.clone()))
    } else {
      None
    };
    let (what, start, end) = match seen {
      Some(seen) => {
        if walk.number >= c.unmet && c.looking == 0 {
          c.meet(walk.number, seen.0 == What::End);
        }
        seen
      }
      None => {
        // The state behind the item before: of the last scan, of the last slot, or of the head. It
        // stays there until the scan has found something.
        let state = match &walk.beyond {
          Some((state, _)) => state.clone(),
          None => match c.slot(walk.number - 1) {
            Some(last) => last.state.clone(),
            None => inp.state.clone(),
          },
        };
        let is_next = walk.number.wrapping_sub(inp.cold.first) == len as u64;
        let seen = inp.look_at(walk.at.clone(), state, is_next)?;
        walk.beyond = seen.beyond;
        (seen.what, seen.start, seen.end)
      }
    };
    if what != What::End {
      walk.empties = walk.empties.then(&walk.at, &end);
    }
    trace!(inp, "look {what:?} {start:?}..{end:?}");
    (walk.start, walk.at) = (start, end);
    walk.number += 1;
    Ok(what)
  }
}

/// What a scan ahead found, and what the window did not keep of it.
struct Seen<'inp, C: Context<'inp>> {
  what: What<Kind<'inp, C>>,
  start: Offset<'inp, C>,
  end: Offset<'inp, C>,
  beyond: Option<Beyond<'inp, C>>,
}

impl<'inp, C: Context<'inp>> Input<'inp, C> {
  /// Scans from `at` on, and keeps the item if it is the window's next. The head stays, unless the
  /// parse is stopped here.
  fn look_at(
    &mut self,
    at: Offset<'inp, C>,
    mut state: State<'inp, C>,
    is_next: bool,
  ) -> PResult<'inp, Seen<'inp, C>, C> {
    let is_paid = self.pay();
    if !is_paid && !self.may_probe() {
      return Err(self.over_budget(at));
    }
    let mut aside = Aside::Empty;
    let scan = LexerOf::<'inp, C>::scan(
      self.src,
      at.clone(),
      &mut state,
      &mut aside,
      &mut self.scratch,
    );
    if !is_paid {
      // There only the end is no stop.
      if !matches!(scan, Scan::End { .. }) {
        return Err(self.over_budget(at));
      }
      self.cold.probed = false;
    } else if let Scan::End { .. } = scan {
      // The end is no item.
      self.cold.hold += 1;
    }
    let (what, start, end, read) = match scan {
      Scan::Token { kind, start, end } => (What::Token(kind), start, end, ReadFrontier::SpanEnd),
      Scan::Looked {
        kind,
        start,
        end,
        read,
      } => (What::Token(kind), start, end, read),
      Scan::Error { start, end, read } => (What::Error, start, end, read),
      Scan::End { at } => (What::End, at.clone(), at, ReadFrontier::Unbounded),
      Scan::Halt { start, end } => {
        self.stop_with(Halt::Lexer { at: start.clone() });
        self.meet_the_limit(aside, start, end);
        return Err(self.fail());
      }
    };
    if !self.cold.is_final && self.may_change(&end, &read) {
      return Err(self.stop_with(Halt::Incomplete { at }));
    }
    let left = if aside.is_empty() {
      Left::Nothing
    } else {
      Left::Aside
    };
    let kept = is_next
      && self.cold.window.push(|| Slot {
        what,
        start: start.clone(),
        end: end.clone(),
        state: state.clone(),
        left,
        aside: aside.take(),
      });
    if is_next && !kept {
      self.cold.refused += 1;
    }
    let beyond = if kept { None } else { Some((state, aside)) };
    Ok(Seen {
      what,
      start,
      end,
      beyond,
    })
  }

  /// The token of kind `kind` that the walk read last.
  fn head_of<'a>(
    &'a mut self,
    walk: Option<&'a Walk<'inp, C>>,
    kind: Kind<'inp, C>,
  ) -> PResult<'inp, Option<HeadRef<'a, 'inp, C>>, C> {
    let Some(walk) = walk else {
      return Ok(None);
    };
    let src = self.src;
    let aside = match &walk.beyond {
      Some((_, aside)) => aside,
      None => self.aside_at(walk.number - 1)?,
    };
    Ok(Some(HeadRef {
      src,
      kind,
      start: &walk.start,
      end: &walk.at,
      aside,
    }))
  }

  /// What the item of this number left aside, which the window holds. If it was given away, and a
  /// rollback wants it again, it is scanned again and paid for.
  fn aside_at(&mut self, number: u64) -> PResult<'inp, &AsideOf<'inp, C>, C> {
    let looks = self.cold.looking != 0;
    let slot = self.cold.slot(number);
    let (left, is_there) = slot.map_or((Left::Nothing, true), |slot| {
      (slot.left, !slot.aside.is_empty())
    });
    if left != Left::Nothing && !is_there {
      if !self.pay() {
        let at = self.end.clone();
        return Err(self.over_budget(at));
      }
      let last = self.cold.slot(number - 1);
      let before = last.map(|last| (last.end.clone(), last.state.clone()));
      let (at, mut state) = before.unwrap_or_else(|| (self.end.clone(), self.state.clone()));
      let mut aside = Aside::Empty;
      let _ = LexerOf::<'inp, C>::scan(self.src, at, &mut state, &mut aside, &mut self.scratch);
      if let Some(slot) = self.cold.slot(number) {
        slot.aside = aside;
        if looks {
          slot.left = Left::ForALook;
        }
      }
    } else if left == Left::ForALook && !looks {
      // The parse takes it over.
      self.cold.looked -= 1;
      if let Some(slot) = self.cold.slot(number) {
        slot.left = Left::Aside;
      }
    }
    Ok(match self.cold.slot(number) {
      Some(slot) => &slot.aside,
      None => &self.aside,
    })
  }
}

impl<'inp, C: Context<'inp>> fmt::Debug for Ahead<'_, 'inp, C> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Ahead")
      .field("input", &self.input)
      .field("given", &self.given)
      .finish_non_exhaustive()
  }
}
