use super::*;

/// A look at the items behind the head, as far as one likes. It tells nothing and moves nothing.
///
/// What it lexes stays in the window, so the parser gets it from there. Behind the end of a small
/// memory it goes on without keeping, and those items are lexed again when the parser comes there.
pub struct Ahead<'a, 'inp, C: Context<'inp>> {
  input: &'a mut Input<'inp, C>,
  /// How many tokens were given.
  given: usize,
  /// The number of the next item, once something behind the head was asked for.
  number: Option<u64>,
  /// Behind the memory: where the walk stands.
  beyond: Option<(usize, State<'inp, C>)>,
  end: bool,
}

impl<'inp, C: Context<'inp>> Input<'inp, C> {
  /// Looks further than the next token.
  #[inline]
  pub fn ahead(&mut self) -> Ahead<'_, 'inp, C> {
    Ahead { input: self, given: 0, number: None, beyond: None, end: false }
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
    let mut number = match self.number {
      Some(number) => number,
      None => {
        let c = &mut self.input.cold;
        if c.window.len() == 0 {
          c.first = c.next;
        }
        c.next
      }
    };
    loop {
      let what = self.step(number)?;
      number += 1;
      self.number = Some(number);
      match what {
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
  pub fn accept(self, n: usize) -> PResult<'inp, usize, C> {
    for _ in 0..n.min(self.given) {
      self.input.peek()?;
      self.input.take();
    }
    Ok(self.input.taken)
  }

  fn step(&mut self, number: u64) -> PResult<'inp, What<Kind<'inp, C>>, C> {
    let inp = &mut *self.input;
    let c = &mut inp.cold;
    if c.window.len() == 0 && self.beyond.is_none() {
      c.first = number;
    }
    let i = (number - c.first) as usize;
    let len = c.window.len();
    if self.beyond.is_none()
      && let Some(slot) = c.window.get_mut(i)
    {
      return Ok(slot.what);
    }
    let (at, mut state) = match self.beyond.take() {
      Some(place) => place,
      // The last item is the one before: go on behind it.
      None => match i.checked_sub(1).and_then(|i| c.window.get_mut(i)) {
        Some(last) => (last.end, last.state.clone()),
        None => (inp.end, inp.state.clone()),
      },
    };
    inp.charge().map_err(Fail::Halt)?;
    let mut aside = Aside::Empty;
    let scan = <C::Lexer as Lexer<'inp>>::scan(inp.src, at, &mut state, &mut aside, &mut inp.scratch);
    let (what, start, end, reach) = match scan {
      Scan::Token { kind, start, end } => (What::Token(kind), start, end, end),
      Scan::Far { kind, start, end, read_to } => (What::Token(kind), start, end, read_to.max(end)),
      Scan::Error { start, end, read_to } => (What::Error, start, end, read_to.max(end)),
      Scan::End { at } => (What::End, at, at, usize::MAX),
      Scan::Halt { at } => return Err(Fail::Halt(Halt::Lexer { at })),
    };
    let c = &mut inp.cold;
    if !c.is_final && reach >= inp.src.len() {
      return Err(Fail::Halt(Halt::Incomplete { at }));
    }
    let had_aside = !aside.is_empty();
    let kept = &state;
    if i != len || !c.window.push(|| Slot { what, start, end, state: kept.clone(), had_aside, aside }) {
      self.beyond = Some((end, state));
    }
    Ok(what)
  }
}
