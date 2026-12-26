use core::cell::Cell;
use std::{
  format,
  panic::{AssertUnwindSafe, catch_unwind},
  string::{String, ToString},
  vec,
};

use super::*;
use crate::{
  ScanLookahead, Token,
  alloc::few::Few,
  input::oracle::lexers::Rng,
  lexer::{Aside, Scan},
};

#[derive(Debug, Clone, PartialEq, Eq)]
struct Tok;

impl Token<'_> for Tok {
  type Kind = u8;
  type Error = &'static str;

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

  fn kind(&self) -> u8 {
    0
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

struct Lex;

impl<'inp> Lexer<'inp> for Lex {
  type Offset = usize;
  type Source = str;
  type Token = Tok;
  type State = ();
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    _: &'inp str,
    at: usize,
    (): &mut (),
    _: &mut Aside<Tok, &'static str>,
    (): &mut (),
  ) -> Scan<u8> {
    Scan::End { at }
  }

  fn token(_: u8, _: &'inp str) -> Tok {
    Tok
  }
}

/// The emitter's methods, for this lexer and texts as errors.
trait Told {
  fn moment(&mut self) -> VerboseMark;
  fn back_to(&mut self, mark: VerboseMark);
  fn tell(&mut self, what: Kind, at: usize, text: &str) -> Answer<String>;
  fn enter(&mut self, label: &'static str);
  fn exit(&mut self);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
  Error,
  Refused,
  Warning,
  Skipped,
}

const KINDS: [Kind; 4] = [Kind::Error, Kind::Refused, Kind::Warning, Kind::Skipped];

fn at(start: usize) -> SimpleSpan {
  SimpleSpan::new(start, start + 1)
}

impl<A: Alloc> Told for Verbose<String, SimpleSpan, A> {
  fn moment(&mut self) -> VerboseMark {
    Emitter::<Lex, String>::mark(self)
  }

  fn back_to(&mut self, mark: VerboseMark) {
    Emitter::<Lex, String>::rewind(self, &0, mark);
  }

  fn tell(&mut self, what: Kind, start: usize, text: &str) -> Answer<String> {
    type E = String;
    match what {
      Kind::Error => Emitter::<Lex, E>::error(self, at(start), text.to_string()),
      Kind::Refused => Emitter::<Lex, E>::lexer_error(self, at(start), "refused"),
      Kind::Warning => Emitter::<Lex, E>::warning(self, at(start), text.to_string()),
      Kind::Skipped => Emitter::<Lex, E>::skipped(self, at(start), text.len()),
    }
  }

  fn enter(&mut self, label: &'static str) {
    Emitter::<Lex, String>::enter_label(self, label);
  }

  fn exit(&mut self) {
    Emitter::<Lex, String>::exit_label(self);
  }
}

/// What is read from a [`Verbose`], for a comparison.
type Line = (usize, Vec<&'static str>, String);

fn line<S: Clone + Into<SimpleSpan>>(told: Diagnostic<'_, S, String>) -> Line {
  let what = match told.kind() {
    DiagnosticKind::Error(error) => format!("error {error}"),
    DiagnosticKind::Warning(warning) => format!("warning {warning}"),
    DiagnosticKind::SkippedRegion(tokens) => format!("skipped {tokens}"),
  };
  (
    told.span().clone().into().start(),
    told.labels().to_vec(),
    what,
  )
}

fn read<A: Alloc>(told: &Verbose<String, SimpleSpan, A>) -> (Vec<Line>, Vec<Line>, u64) {
  (
    told.diagnostics().map(line).collect(),
    told.by_place().map(line).collect(),
    told.refused_errors(),
  )
}

#[test]
fn it_gives_what_was_told_in_both_orders() {
  let mut told = Verbose::<String>::new();
  assert!(told.is_empty() && !told.has_errors());
  told.enter("list");
  assert_eq!(told.tell(Kind::Warning, 7, "far"), Ok(()));
  assert!(!told.has_errors(), "a warning is none");
  assert_eq!(told.tell(Kind::Error, 3, "near"), Ok(()));
  told.enter("item");
  assert_eq!(told.tell(Kind::Skipped, 3, "four"), Ok(()));
  told.exit();
  assert_eq!(told.tell(Kind::Refused, 5, ""), Ok(()));
  told.exit();
  assert_eq!(told.tell(Kind::Error, 3, "last"), Ok(()));

  let line = |at, labels: &[&'static str], what: &str| (at, labels.to_vec(), what.to_string());
  let far = line(7, &["list"], "warning far");
  let near = line(3, &["list"], "error near");
  let hole = line(3, &["list", "item"], "skipped 4");
  let lexer = line(5, &["list"], "error refused");
  let last = line(3, &[], "error last");
  let (as_told, by_place, refused) = read(&told);
  assert_eq!(
    as_told,
    [&far, &near, &hole, &lexer, &last].map(Clone::clone)
  );
  assert_eq!(by_place, [near, hole, last, lexer, far]);
  assert_eq!((told.len(), refused, told.has_errors()), (5, 0, true));

  let errors: Vec<_> = told
    .errors()
    .map(|(span, error)| (span.start(), &**error))
    .collect();
  assert_eq!(errors, [(3, "near"), (3, "last"), (5, "refused")]);
  assert_eq!(told.warnings().count(), 1);
  assert_eq!(told.skipped().collect::<Vec<_>>(), [(&at(3), 4)]);
  let owned: Vec<_> = told
    .into_errors()
    .map(|(span, error)| (span.start(), error))
    .collect();
  assert_eq!(
    owned,
    [
      (3, "near".into()),
      (3, "last".into()),
      (5, "refused".into())
    ]
  );
}

#[test]
fn an_iterator_knows_its_length_from_both_ends() {
  let mut told = Verbose::<String>::new();
  for n in 0..5 {
    assert_eq!(told.tell(KINDS[n % 4], 9 - n, "x"), Ok(()));
  }
  for by_place in [false, true] {
    let all = || match by_place {
      true => told.by_place(),
      false => told.diagnostics(),
    };
    let mut some = all();
    let first = some.next().map(line);
    let last = some.next_back().map(line);
    assert_eq!((some.len(), some.size_hint()), (3, (3, Some(3))));
    let forth: Vec<_> = all().map(line).collect();
    let mut back: Vec<_> = all().rev().map(line).collect();
    back.reverse();
    assert_eq!(forth, back);
    assert_eq!(
      (first.as_ref(), last.as_ref()),
      (forth.first(), forth.last())
    );
    assert_eq!((some.by_ref().count(), some.next().is_none()), (3, true));
  }
}

/// Beside the ceiling a parse goes on. What came after a mark is forgotten, and an error that was
/// refused is not counted twice when its branch is parsed once more.
#[test]
fn a_ceiling_refuses_what_comes_later() {
  for ceiling in 0..4 {
    let mut told = Verbose::<String>::with_max_diagnostics(ceiling);
    assert_eq!(told.max_diagnostics(), ceiling);
    assert_eq!(told.tell(Kind::Error, 1, "first"), Ok(()));
    let mark = told.moment();
    let before = read(&told);
    for _ in 0..2 {
      for (n, kind) in KINDS.into_iter().enumerate() {
        assert_eq!(told.tell(kind, n, "later"), Ok(()));
      }
      assert_eq!(told.len(), ceiling.min(5));
      let kept_errors = told.errors().count() as u64;
      let lost = [Kind::Warning, Kind::Skipped].len() as u64;
      assert!(
        told.refused_errors() + kept_errors == 3,
        "{lost} are no errors"
      );
      told.back_to(mark);
      assert_eq!(read(&told), before);
    }
  }
  assert_eq!(Verbose::<String>::new().max_diagnostics(), usize::MAX);
  let mut few = Verbose::<String>::new_in(std::alloc::Global).at_most(1);
  assert_eq!(few.tell(Kind::Error, 0, "kept"), Ok(()));
  assert_eq!(few.tell(Kind::Error, 0, "not kept"), Ok(()));
  let mut other = few.clone();
  assert_eq!(other.tell(Kind::Error, 0, "not kept"), Ok(()));
  assert_eq!((few.refused_errors(), other.refused_errors()), (1, 2));
}

/// The same in the simplest way: a list that is cut, filtered and sorted.
#[derive(Default)]
struct Model {
  /// Is it an error, is it kept, and its line.
  all: Vec<(bool, bool, Line)>,
  open: Vec<&'static str>,
}

impl Model {
  fn read(&self) -> (Vec<Line>, Vec<Line>, u64) {
    let kept: Vec<_> = self
      .all
      .iter()
      .filter(|told| told.1)
      .map(|told| told.2.clone())
      .collect();
    let mut by_place = kept.clone();
    by_place.sort_by_key(|line| line.0);
    let refused = self.all.iter().filter(|told| told.0 && !told.1).count();
    (kept, by_place, refused as u64)
  }
}

/// Miri takes seconds for each.
const ROUNDS: usize = if cfg!(miri) { 8 } else { 4_000 };

/// Memory runs out at some moment, or never. Then the answer is a stop, and nothing else has changed.
#[test]
fn it_is_a_list_that_is_cut_and_sorted() {
  let mut rng = Rng::new(0x7E11);
  let mut refusals = 0;
  for round in 0..ROUNDS {
    let pieces = Cell::new(match round % 2 {
      0 => usize::MAX,
      _ => rng.below(12) as usize,
    });
    let ceiling = rng.pick(&[usize::MAX, usize::MAX, usize::MAX, 0, 1, 2, 5]);
    let mut told = Verbose::<String, _, _>::new_in(Few(&pieces)).at_most(ceiling);
    let mut model = Model::default();
    let mut marks = Vec::new();
    let mut unnamed = 0;
    for step in 0..rng.below(60) {
      match rng.below(10) {
        0 => marks.push((told.moment(), model.all.len())),
        1 if !marks.is_empty() => {
          let (mark, len) = marks.swap_remove(marks.len() - 1);
          told.back_to(mark);
          model.all.truncate(len);
        }
        2 => {
          let label = rng.pick(&["a", "b", "c"]);
          let had = pieces.get();
          told.enter(label);
          let lost = had == 0 && told.unnamed != unnamed;
          unnamed = told.unnamed;
          if !lost {
            model.open.push(label);
          }
        }
        3 if unnamed != 0 => {
          told.exit();
          unnamed -= 1;
        }
        3 if !model.open.is_empty() => {
          told.exit();
          model.open.pop();
        }
        _ => {
          let kind = rng.pick(&KINDS);
          let (place, text) = (rng.below(9) as usize, format!("{step}"));
          let is_kept = told.len() < ceiling;
          let before = read(&told);
          match told.tell(kind, place, &text) {
            Err(ending) => {
              assert_eq!(ending, Ending::Memory);
              assert_eq!(read(&told), before, "as if it had not been told");
              assert!(pieces.get() == 0 || unnamed != 0);
              refusals += 1;
            }
            Ok(()) => {
              let what = match kind {
                Kind::Error => format!("error {text}"),
                Kind::Refused => "error refused".into(),
                Kind::Warning => format!("warning {text}"),
                Kind::Skipped => format!("skipped {}", text.len()),
              };
              let is_error = matches!(kind, Kind::Error | Kind::Refused);
              let line = (place, model.open.clone(), what);
              model.all.push((is_error, is_kept, line));
            }
          }
        }
      }
      assert_eq!(read(&told), model.read());
    }
  }
  assert!(refusals > ROUNDS / 4, "{refusals}");
}

/// A span or an error whose own code panics leaves all that was told before as it was.
#[test]
fn a_panic_of_the_callers_code_leaves_it_whole() {
  #[derive(Debug, Clone)]
  struct Bomb<'a> {
    fuse: &'a Cell<usize>,
    at: usize,
  }

  impl Bomb<'_> {
    fn tick(&self) {
      match self.fuse.get() {
        0 => {}
        1 => {
          self.fuse.set(0);
          panic!("the fuse is out");
        }
        more => self.fuse.set(more - 1),
      }
    }
  }

  impl PartialEq for Bomb<'_> {
    fn eq(&self, other: &Self) -> bool {
      self.cmp(other).is_eq()
    }
  }

  impl Eq for Bomb<'_> {}

  impl PartialOrd for Bomb<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
      Some(self.cmp(other))
    }
  }

  impl Ord for Bomb<'_> {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
      self.tick();
      self.at.cmp(&other.at)
    }
  }

  impl Drop for Bomb<'_> {
    fn drop(&mut self) {
      self.tick();
    }
  }

  let places = |told: &Verbose<Bomb<'_>, Bomb<'_>>| -> (Vec<usize>, Vec<usize>, u64) {
    let place = |told: Diagnostic<'_, Bomb<'_>, Bomb<'_>>| told.span().at;
    let told = (told.diagnostics(), told.by_place(), told.refused_errors());
    (
      told.0.map(place).collect(),
      told.1.map(place).collect(),
      told.2,
    )
  };
  let mut panics = [0; 2];
  for most in [3, usize::MAX] {
    for armed in 1..40 {
      for goes_back in [false, true] {
        let fuse = Cell::new(0);
        let bomb = |at| Bomb { fuse: &fuse, at };
        let mut told = Verbose::with_max_diagnostics(most);
        assert!(told.keep(bomb(4), What::Error(bomb(4))));
        let first = told.now();
        for at in [8, 2, 6] {
          assert!(told.keep(bomb(at), What::Error(bomb(at))));
        }
        // A part of the text begins, whose name the next one has with it.
        (told.is_written, told.open) = (false, vec!["here"]);
        let (before, now, labels) = (places(&told), told.now(), told.labels.len());
        fuse.set(armed);
        let out = catch_unwind(AssertUnwindSafe(|| match goes_back {
          true => told.forget(first),
          false => assert!(told.keep(bomb(5), What::Error(bomb(5)))),
        }));
        let is_unarmed = fuse.replace(0) != 0;
        assert_eq!(out.is_ok(), is_unarmed);
        panics[usize::from(goes_back)] += u32::from(!is_unarmed);
        let after = places(&told);
        let mut sorted = after.0.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, after.1, "the two orders are of the same records");
        let read = (after.0.len(), after.2);
        assert_eq!((told.now().records as usize, told.now().refused), read);
        if goes_back {
          assert!(before.0.starts_with(&after.0));
          told.forget(first);
          assert_eq!(
            places(&told).0,
            [4],
            "and the rest of the way is gone later"
          );
        } else if out.is_err() {
          assert_eq!((after, told.now()), (before, now), "nothing was told");
          assert_eq!(told.labels.len(), labels, "nor where");
        }
      }
    }
  }
  assert!(panics.iter().all(|panics| *panics > 4), "{panics:?}");
}

/// Going back does not ask the spans for their order: it may run while a panic of theirs is on its way.
#[test]
fn going_back_compares_no_spans() {
  #[derive(Debug, Clone)]
  struct Stern<'a>(usize, &'a Cell<bool>);
  impl PartialEq for Stern<'_> {
    fn eq(&self, other: &Self) -> bool {
      self.cmp(other).is_eq()
    }
  }
  impl Eq for Stern<'_> {}
  impl PartialOrd for Stern<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
      Some(self.cmp(other))
    }
  }
  impl Ord for Stern<'_> {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
      assert!(!self.1.get(), "nobody may ask now");
      self.0.cmp(&other.0)
    }
  }
  let is_over = Cell::new(false);
  let mut told = Verbose::new();
  fn keep<'a>(told: &mut Verbose<usize, Stern<'a>>, is_over: &'a Cell<bool>, at: usize) {
    assert!(told.keep(Stern(at, is_over), What::Warning(at)));
  }
  for at in [4, 8, 2] {
    keep(&mut told, &is_over, at);
  }
  let now = told.now();
  for at in [6, 4, 1, 9, 2] {
    keep(&mut told, &is_over, at);
  }
  is_over.set(true);
  told.forget(now);
  let by_place: Vec<_> = told.by_place().map(|told| told.span().0).collect();
  assert_eq!(by_place, [2, 4, 8]);
}

/// No ceiling is higher than what a mark can count. So many are never told in a test: they would be a
/// hundred gigabytes.
#[test]
fn a_mark_can_count_what_is_kept() {
  let counts = |kept: usize| u32::try_from(kept).is_ok();
  let border = u32::MAX as usize;
  for most in [3, border - 1, border, border.saturating_add(1), usize::MAX] {
    for kept in [0, 2, 3, border - 2, border - 1, border] {
      let is_one = is_kept(kept, most);
      assert!(!is_one || counts(kept + 1), "{kept} of {most}");
      assert_eq!(is_one, kept < most && kept < border, "{kept} of {most}");
    }
  }
}

/// Two numbers are taken back, each by itself: what is kept, and how many errors were refused.
#[test]
fn a_ceiling_may_change_between_two_moments() {
  let error = |at: usize| (at..at + 1, What::Error(at));
  let warning = |at: usize| (at..at + 1, What::Warning(at));
  let mut told = Verbose::<usize, _>::with_max_diagnostics(0);
  let keep = |told: &mut Verbose<usize, SimpleSpan>, (span, what): (core::ops::Range<usize>, _)| {
    assert!(told.keep(SimpleSpan::new(span.start, span.end), what));
  };
  keep(&mut told, error(1));
  let mut told = told.at_most(1);
  let now = told.now();
  keep(&mut told, warning(2));
  assert_eq!((told.len(), told.refused_errors()), (1, 1));
  told.forget(now);
  assert_eq!((told.len(), told.refused_errors()), (0, 1));
  assert!(told.has_errors());

  // One that is lowered below what is kept refuses what comes, and what is kept stays.
  let mut told = told.at_most(3);
  for at in 0..3 {
    keep(&mut told, error(at));
  }
  let mut told = told.at_most(1);
  let now = told.now();
  keep(&mut told, error(7));
  assert_eq!((told.len(), told.refused_errors()), (3, 2));
  told.forget(now);
  assert_eq!((told.len(), told.refused_errors()), (3, 1));
}

#[test]
fn it_shows_what_it_holds() {
  let mut told = Verbose::<String>::with_max_diagnostics(1);
  assert_eq!(told.tell(Kind::Error, 1, "one"), Ok(()));
  assert_eq!(told.tell(Kind::Error, 2, "two"), Ok(()));
  let shown = format!("{told:?}");
  assert!(shown.contains("one") && !shown.contains("two"), "{shown}");
  assert!(shown.contains("refused_errors: 1"), "{shown}");
  let none: Vec<Line> = vec![];
  assert_eq!(read(&Verbose::<String>::default()), (none.clone(), none, 0));
}
