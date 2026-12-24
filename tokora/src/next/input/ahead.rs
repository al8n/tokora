//! Looking further than the next token.

use super::*;

/// A look at the items behind the head, as far as one likes. It tells nothing and moves nothing.
///
/// What it lexes stays in the window, so the parser gets it from there. Behind the end of a small
/// memory it goes on without keeping, and those items are lexed again when the parser comes there.
pub struct Ahead<'a, 'inp, C: Context<'inp>> {
  input: &'a mut Input<'inp, C>,
  /// How many tokens were given.
  given: usize,
  /// Where the walk stands, once something behind the head was asked for.
  walk: Option<Walk<'inp, C>>,
  end: bool,
}

struct Walk<'inp, C: Context<'inp>> {
  /// The number of the next item, and where its scan starts.
  number: u64,
  at: Offset<'inp, C>,
  empties: Empties,
  /// The state there, once the walk is behind what the memory holds.
  beyond: Option<State<'inp, C>>,
}

/// # Looking further
impl<'inp, C: Context<'inp>> Input<'inp, C> {
  /// Looks further than the next token.
  #[inline]
  pub fn ahead(&mut self) -> Ahead<'_, 'inp, C> {
    Ahead {
      input: self,
      given: 0,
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
  /// The kind of the next token. A text that the lexer refuses is passed over.
  #[allow(clippy::should_implement_trait)]
  pub fn next(&mut self) -> PResult<'inp, Option<Kind<'inp, C>>, C> {
    if self.end {
      return Ok(None);
    }
    if self.given == 0 {
      let head = self.input.peek()?;
      self.end = head.is_none();
      self.given = usize::from(!self.end);
      return Ok(head);
    }
    loop {
      match self.step()? {
        What::Token(kind) => {
          self.given += 1;
          return Ok(Some(kind));
        }
        What::End => {
          self.end = true;
          return Ok(None);
        }
        What::Error => {}
      }
    }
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
          empties: inp.cold.empties,
          beyond: None,
        })
      }
    };
    if walk.empties.too_many() {
      return Err(Failure::Halt(Halt::Stuck {
        at: walk.at.clone(),
      }));
    }
    let c = &mut inp.cold;
    let len = c.window.len();
    if len == 0 && walk.beyond.is_none() {
      c.first = walk.number;
    }
    let i = (walk.number - c.first) as usize;
    let (what, end) = match c.window.get_mut(i) {
      Some(slot) if walk.beyond.is_none() => (slot.what, slot.end.clone()),
      _ => {
        // The state behind the item before: of the last scan, of the last slot, or of the head.
        let state = match walk.beyond.take() {
          Some(state) => state,
          None => match i.checked_sub(1).and_then(|i| c.window.get_mut(i)) {
            Some(last) => last.state.clone(),
            None => inp.state.clone(),
          },
        };
        let (what, end, beyond) = inp.look_at(walk.at.clone(), state, i == len)?;
        walk.beyond = beyond;
        (what, end)
      }
    };
    if what != What::End {
      walk.empties = walk.empties.then(&walk.at, &end);
    }
    walk.at = end;
    walk.number += 1;
    Ok(what)
  }
}

/// What a scan ahead found, where that ends, and the state behind it if the window did not keep it.
type Seen<'inp, C> = (What<Kind<'inp, C>>, Offset<'inp, C>, Option<State<'inp, C>>);

impl<'inp, C: Context<'inp>> Input<'inp, C> {
  /// Scans from `at` on, and keeps the item if it is the window's next. The head stays.
  fn look_at(
    &mut self,
    at: Offset<'inp, C>,
    mut state: State<'inp, C>,
    is_next: bool,
  ) -> PResult<'inp, Seen<'inp, C>, C> {
    let beyond_budget = match self.charge() {
      Ok(()) => None,
      Err(halt) if self.may_probe(&halt) => Some(halt),
      Err(halt) => return Err(Failure::Halt(halt)),
    };
    let mut aside = Aside::Empty;
    let scan = LexerOf::<'inp, C>::scan(
      self.src,
      at.clone(),
      &mut state,
      &mut aside,
      &mut self.scratch,
    );
    if let Some(halt) = beyond_budget {
      // There only the end is no stop.
      if !matches!(scan, Scan::End { .. }) {
        return Err(Failure::Halt(halt));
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
      Scan::Halt { at } => return Err(Failure::Halt(Halt::Lexer { at })),
    };
    if !self.cold.is_final && self.may_change(&end, &read) {
      return Err(Failure::Halt(Halt::Incomplete { at }));
    }
    let had_aside = !aside.is_empty();
    let kept = is_next
      && self.cold.window.push(|| Slot {
        what,
        start,
        end: end.clone(),
        state: state.clone(),
        had_aside,
        aside,
      });
    Ok((what, end, if kept { None } else { Some(state) }))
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
