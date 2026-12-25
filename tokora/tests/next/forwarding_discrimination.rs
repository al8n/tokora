//! Today's `forwarding_discrimination` tests over the next layer: what each method of a parser's
//! handle, and of a callback's [`ParseState`], tells its emitter is that method's own, with its
//! arguments unchanged. An emitter that writes down each call says so.
//!
//! Today's `EmitterView` is gone: the views that may tell are [`ParseState`] and [`Ahead`].

use tokora::{
  cst::EventMark,
  delimiter::DelimiterKind,
  error::{MissingToken, Unclosed},
  next::{
    Answer, CstEmitter, ParseState,
    problem::{Leading, Problem, ProblemKind, Trailing, UnexpectedSeparator},
  },
};

use crate::support::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Note {
  Alpha,
  Beta,
  Other,
}

impl From<()> for Note {
  fn from(_: ()) -> Self {
    Note::Other
  }
}

macro_rules! other {
  ($([$($generics:tt)*] $ty:ty;)+) => {$(
    impl<$($generics)*> From<$ty> for Note {
      fn from(_: $ty) -> Self {
        Note::Other
      }
    }
  )+};
}

other! {
  [S, Lang: ?Sized] TooFew<S, Lang>;
  [S, Lang: ?Sized] TooMany<S, Lang>;
  [S, Lang: ?Sized] FullContainer<S, Lang>;
  [O, Lang: ?Sized] MissingSyntax<O, Lang>;
  ['a, T, K: Clone, S, Lang: ?Sized] UnexpectedToken<'a, T, K, S, Lang>;
  [D, S, Lang: ?Sized] Unclosed<D, S, Lang>;
  ['a, K: Clone, O, At: Position, Lang: ?Sized] MissingSeparator<'a, K, O, At, Lang>;
  ['a, T, K: Clone, S, At: Edge, Lang: ?Sized] UnexpectedSeparator<'a, T, K, S, At, Lang>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Call {
  Error(SimpleSpan, Note),
  Warning(SimpleSpan, Note),
  Problem(Option<ProblemKind>, SimpleSpan),
  Skipped(SimpleSpan, usize),
  Enter(&'static str),
  Exit,
  CstStart(u16),
  CstFinish(u16),
  CstDemote(EventMark, u16),
  CstMark,
  CstStartAt(EventMark, u16),
}

#[derive(Default)]
struct Ledger(Vec<Call>);

impl<'inp> Emitter<'inp, TestLexer<'inp>, Note> for Ledger {
  type Mark = ();

  fn mark(&mut self) {}

  fn rewind(&mut self, _: &usize, (): ()) {}

  fn error(&mut self, span: SimpleSpan, error: Note) -> Answer<'inp, TestLexer<'inp>, Note> {
    self.0.push(Call::Error(span, error));
    Ok(())
  }

  fn lexer_error(&mut self, _: SimpleSpan, (): ()) -> Answer<'inp, TestLexer<'inp>, Note> {
    panic!("the text has no refused byte")
  }

  fn problem<P: Problem<'inp, TestLexer<'inp>>>(
    &mut self,
    span: SimpleSpan,
    _: P,
  ) -> Answer<'inp, TestLexer<'inp>, Note>
  where
    Note: From<P>,
  {
    self.0.push(Call::Problem(P::KIND, span));
    Ok(())
  }

  fn warning(&mut self, span: SimpleSpan, warning: Note) -> Answer<'inp, TestLexer<'inp>, Note> {
    self.0.push(Call::Warning(span, warning));
    Ok(())
  }

  fn skipped(&mut self, span: SimpleSpan, tokens: usize) -> Answer<'inp, TestLexer<'inp>, Note> {
    self.0.push(Call::Skipped(span, tokens));
    Ok(())
  }

  fn enter_label(&mut self, label: &'static str) {
    self.0.push(Call::Enter(label));
  }

  fn exit_label(&mut self) {
    self.0.push(Call::Exit);
  }
}

impl<'inp> CstEmitter<'inp, TestLexer<'inp>, Note> for Ledger {
  fn cst_start(&mut self, kind: u16) -> EventMark {
    self.0.push(Call::CstStart(kind));
    inert_mark()
  }

  fn cst_finish(&mut self, kind: u16) {
    self.0.push(Call::CstFinish(kind));
  }

  fn cst_demote(&mut self, mark: EventMark, kind: u16) {
    self.0.push(Call::CstDemote(mark, kind));
  }

  fn cst_mark(&mut self) -> EventMark {
    self.0.push(Call::CstMark);
    inert_mark()
  }

  fn cst_start_at(&mut self, mark: EventMark, kind: u16) {
    self.0.push(Call::CstStartAt(mark, kind));
  }
}

/// The mark of an emitter that builds no tree.
fn inert_mark() -> EventMark {
  <Silent as CstEmitter<'static, TestLexer<'static>, E>>::cst_mark(&mut Silent)
}

type Cx<'inp> = ParserContext<'inp, TestLexer<'inp>, Note, Ledger>;

const SOURCE: &str = "12 34";
const LABEL: &str = "a named part";

fn sp(start: usize, end: usize) -> SimpleSpan {
  SimpleSpan::new(start, end)
}

/// What one method of the parse's handle tells.
fn told_by_handle<'inp>(
  call: impl FnOnce(&mut Input<'inp, Cx<'inp>>) -> PResult<'inp, (), Cx<'inp>>,
) -> Vec<Call> {
  let mut inp = Input::<Cx<'inp>>::new(SOURCE, Ledger::default());
  call(&mut inp).expect("the ledger records rather than ends");
  inp.into_emitter().0
}

/// What one method of a callback's view tells.
fn told_by_state<'inp>(
  call: impl FnOnce(&mut ParseState<'_, 'inp, Cx<'inp>>) -> PResult<'inp, (), Cx<'inp>>,
) -> Vec<Call> {
  told_by_handle(|inp| {
    let start = inp.offset();
    call(&mut inp.parse_state(start))
  })
}

/// What one method of a look tells.
fn told_by_look<'inp>(
  call: impl FnOnce(&mut Ahead<'_, 'inp, Cx<'inp>>) -> PResult<'inp, (), Cx<'inp>>,
) -> Vec<Call> {
  told_by_handle(|inp| call(&mut inp.ahead()))
}

fn too_few() -> TooFew<SimpleSpan> {
  TooFew::new(sp(20, 21), 1, 3)
}

fn leading_separator() -> MissingSeparator<'static, TokenKind, usize, tokora::next::problem::Leading>
{
  MissingSeparator::new(CowStr::from_static("lead"), MissingToken::new(32usize))
}

fn trailing_separator()
-> MissingSeparator<'static, TokenKind, usize, tokora::next::problem::Trailing> {
  MissingSeparator::new(CowStr::from_static("trail"), MissingToken::new(33usize))
}

fn unexpected_leading() -> UnexpectedSeparator<'static, Token, TokenKind, SimpleSpan, Leading> {
  UnexpectedSeparator::new(
    CowStr::from_static("ulead"),
    UnexpectedToken::new(sp(34, 35)),
  )
}

fn unexpected_trailing() -> UnexpectedSeparator<'static, Token, TokenKind, SimpleSpan, Trailing> {
  UnexpectedSeparator::new(
    CowStr::from_static("utrail"),
    UnexpectedToken::new(sp(36, 37)),
  )
}

fn unclosed() -> Unclosed<(), SimpleSpan> {
  Unclosed::of(
    sp(38, 39),
    DelimiterKind::Custom("ledger-pair"),
    CowStr::from_static("ledger"),
  )
}

/// One test for each method of the three receivers. `$rows` names the receiver's driver.
macro_rules! rows {
  ($told:ident: $($name:ident |$v:ident| $body:block => [$($want:expr),*];)+) => {$(
    #[test]
    fn $name() {
      let told = $told(|$v| {
        $body
        Ok(())
      });
      assert_eq!(told, [$($want),*]);
    }
  )+};
}

/// The methods that the three receivers share.
macro_rules! shared {
  (
    $told:ident: $error:ident $warning:ident $too_few:ident $too_many:ident $full:ident
    $missing_separator:ident $missing_element:ident $missing_leading:ident $missing_trailing:ident
    $unexpected_token:ident $unexpected_leading:ident $unexpected_trailing:ident $unclosed:ident
  ) => {
    rows! { $told:
      $error |h| { h.emit(sp(11, 12), Note::Alpha)?; } => [Call::Error(sp(11, 12), Note::Alpha)];
      $warning |h| { h.warn(sp(13, 14), Note::Beta)?; } => [Call::Warning(sp(13, 14), Note::Beta)];
      $too_few |h| { h.problem(sp(20, 21), too_few())?; }
        => [Call::Problem(Some(ProblemKind::TooFew), sp(20, 21))];
      $too_many |h| { h.problem(sp(22, 23), TooMany::new(sp(22, 23), 9, 4))?; }
        => [Call::Problem(Some(ProblemKind::TooMany), sp(22, 23))];
      $full |h| { h.problem(sp(24, 25), FullContainer::new(sp(24, 25), 10, 5))?; }
        => [Call::Problem(Some(ProblemKind::FullContainer), sp(24, 25))];
      $missing_separator |h| {
        let problem: MissingSeparator<'_, TokenKind> =
          MissingSeparator::new(CowStr::from_static("sep"), MissingToken::new(30usize));
        h.problem(sp(30, 30), problem)?;
      } => [Call::Problem(Some(ProblemKind::MissingSeparator), sp(30, 30))];
      $missing_element |h| { h.problem(sp(31, 31), MissingSyntax::new(31usize))?; }
        => [Call::Problem(Some(ProblemKind::MissingElement), sp(31, 31))];
      $missing_leading |h| { h.problem(sp(32, 32), leading_separator())?; }
        => [Call::Problem(Some(ProblemKind::MissingLeadingSeparator), sp(32, 32))];
      $missing_trailing |h| { h.problem(sp(33, 33), trailing_separator())?; }
        => [Call::Problem(Some(ProblemKind::MissingTrailingSeparator), sp(33, 33))];
      $unexpected_token |h| { h.problem(sp(44, 45), UnexpectedToken::<Token, TokenKind, SimpleSpan>::new(sp(44, 45)))?; }
        => [Call::Problem(Some(ProblemKind::UnexpectedToken), sp(44, 45))];
      $unexpected_leading |h| { h.problem(sp(34, 35), unexpected_leading())?; }
        => [Call::Problem(Some(ProblemKind::UnexpectedLeadingSeparator), sp(34, 35))];
      $unexpected_trailing |h| { h.problem(sp(36, 37), unexpected_trailing())?; }
        => [Call::Problem(Some(ProblemKind::UnexpectedTrailingSeparator), sp(36, 37))];
      $unclosed |h| { h.problem(sp(38, 39), unclosed())?; }
        => [Call::Problem(Some(ProblemKind::Unclosed), sp(38, 39))];
    }
  };
}

shared!(
  told_by_handle: handle_emit_error handle_emit_warning handle_emit_too_few handle_emit_too_many
  handle_emit_full_container handle_emit_missing_separator handle_emit_missing_element
  handle_emit_missing_leading_separator handle_emit_missing_trailing_separator
  handle_emit_unexpected_token handle_emit_unexpected_leading_separator
  handle_emit_unexpected_trailing_separator handle_emit_unclosed
);
shared!(
  told_by_state: state_emit_error state_emit_warning state_emit_too_few state_emit_too_many
  state_emit_full_container state_emit_missing_separator state_emit_missing_element
  state_emit_missing_leading_separator state_emit_missing_trailing_separator
  state_emit_unexpected_token state_emit_unexpected_leading_separator
  state_emit_unexpected_trailing_separator state_emit_unclosed
);
shared!(
  told_by_look: view_emit_error view_emit_warning view_emit_too_few view_emit_too_many
  view_emit_full_container view_emit_missing_separator view_emit_missing_element
  view_emit_missing_leading_separator view_emit_missing_trailing_separator
  view_emit_unexpected_token view_emit_unexpected_leading_separator
  view_emit_unexpected_trailing_separator view_emit_unclosed
);

rows! { told_by_handle:
  handle_emit_skipped_region |h| { h.skipped(sp(46, 47), 8)?; } => [Call::Skipped(sp(46, 47), 8)];
  handle_enter_label |h| { h.enter_label(LABEL); } => [Call::Enter(LABEL)];
  handle_exit_label |h| { h.exit_label(); } => [Call::Exit];
  handle_cst_start |h| { assert_eq!(h.cst_start(7), inert_mark()); } => [Call::CstStart(7)];
  handle_cst_finish |h| { h.cst_finish(8); } => [Call::CstFinish(8)];
  handle_cst_demote |h| { h.cst_demote(inert_mark(), 9); } => [Call::CstDemote(inert_mark(), 9)];
  handle_cst_mark |h| { assert_eq!(h.cst_mark(), inert_mark()); } => [Call::CstMark];
  handle_cst_start_at |h| { h.cst_start_at(inert_mark(), 10); }
    => [Call::CstStartAt(inert_mark(), 10)];
  handle_emitter_ref |h| { assert!(h.emitter().0.is_empty()); } => [];
}

rows! { told_by_state:
  state_emit_skipped_region |h| { h.skipped(sp(46, 47), 8)?; } => [Call::Skipped(sp(46, 47), 8)];
  state_enter_label |h| { h.enter_label(LABEL); } => [Call::Enter(LABEL)];
  state_exit_label |h| { h.exit_label(); } => [Call::Exit];
  state_cst_start |h| { assert_eq!(h.cst_start(7), inert_mark()); } => [Call::CstStart(7)];
  state_cst_finish |h| { h.cst_finish(8); } => [Call::CstFinish(8)];
  state_cst_demote |h| { h.cst_demote(inert_mark(), 9); } => [Call::CstDemote(inert_mark(), 9)];
  state_cst_mark |h| { assert_eq!(h.cst_mark(), inert_mark()); } => [Call::CstMark];
  state_cst_start_at |h| { h.cst_start_at(inert_mark(), 10); }
    => [Call::CstStartAt(inert_mark(), 10)];
  state_emitter_ref |h| { assert!(h.emitter().0.is_empty()); } => [];
}

/// Consumes both tokens of [`SOURCE`].
fn two_tokens<'inp>(inp: &mut Input<'inp, Cx<'inp>>) -> PResult<'inp, (), Cx<'inp>> {
  inp.try_expect(|_| true)?;
  inp.try_expect(|_| true)?;
  Ok(())
}

/// The span of a callback's view is what its parser took, not the last token.
#[test]
fn state_span() {
  let mut inp = Input::<Cx<'_>>::new(SOURCE, Ledger::default());
  let start = inp.offset();
  two_tokens(&mut inp).unwrap();
  assert_eq!(inp.parse_state(start).span(), sp(0, 5));
}

#[test]
fn state_slice() {
  let mut inp = Input::<Cx<'_>>::new(SOURCE, Ledger::default());
  let start = inp.offset();
  two_tokens(&mut inp).unwrap();
  assert_eq!(inp.parse_state(start).text(), "12 34");
}

/// `state` and `state_mut` reach the same lexer state.
#[test]
fn state_state_and_state_mut() {
  let mut inp = Input::<Cx<'_>>::new(SOURCE, Ledger::default());
  let start = inp.offset();
  let mut state = inp.parse_state(start);
  let entry = *state.state();
  *state.state_mut() = entry;
  assert_eq!(*state.state(), entry);
}
