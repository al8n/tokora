use core::hash::Hash;
use std::{
  format,
  string::{String, ToString},
  vec,
  vec::Vec,
};

use super::*;
use crate::{
  ScanLookahead, SimpleSpan, Slice, Source, Token,
  next::{
    context::ParserContext,
    emitter::{Answer, Emitter, Fatal},
    failure::PResult,
    lexer::{Aside, LexErrorOf, Scan},
  },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
  Word,
}

impl fmt::Display for Kind {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("word")
  }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Word<S>(S);

impl<S: fmt::Display> fmt::Display for Word<S> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    self.0.fmt(f)
  }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Refused;

impl<'a, S: Slice<'a> + Clone> Token<'a> for Word<S> {
  type Kind = Kind;
  type Error = Refused;

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

  fn kind(&self) -> Kind {
    Kind::Word
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

/// A lexer that is generic in its text.
struct Words<Text: ?Sized>(PhantomData<Text>);

impl<'inp, Text> Lexer<'inp> for Words<Text>
where
  Text: Source<usize> + ?Sized + 'inp,
  Text::Slice<'inp>: Clone,
{
  type Offset = usize;
  type Source = Text;
  type Token = Word<Text::Slice<'inp>>;
  type State = ();
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    _: &'inp Text,
    at: usize,
    (): &mut (),
    _: &mut Aside<Self::Token, Refused>,
    (): &mut (),
  ) -> Scan<Kind> {
    Scan::End { at }
  }

  fn token(_: Kind, text: Text::Slice<'inp>) -> Self::Token {
    Word(text)
  }
}

struct Latin;

/// A dialect: what its grammar can meet is said once, and it stays generic in its text.
trait Dialect<'inp>:
  Context<
    'inp,
    Lang = Latin,
    Lexer: Lexer<'inp, Token = Word<Self::Text>, Offset = usize, Span = SimpleSpan>,
    Error: From<UnexpectedTokenOf<'inp, Self>>
             + From<UnclosedOf<'inp, Self>>
             + From<MissingSeparatorOf<'inp, Self>>
             + From<Reserved<Self::Text>>,
  >
{
  type Text: Slice<'inp> + Clone;
}

/// The dialect's own problem.
struct Reserved<S>(S);

impl<'inp, L: Lexer<'inp>, S> Problem<'inp, L> for Reserved<S> {}

// ── what stands for the combinators: each asks for what it can meet ──

type Told<'inp, C> = PResult<'inp, (), C>;

const AT: SimpleSpan = SimpleSpan::const_new(1, 2);

fn expects<'inp, C>(emitter: &mut C::Emitter) -> Told<'inp, C>
where
  C: Context<'inp, Lexer: Lexer<'inp, Offset = usize, Span = SimpleSpan>>,
  C::Error: From<UnexpectedTokenOf<'inp, C>>,
{
  emitter.problem(AT, UnexpectedToken::of(AT))
}

fn separates<'inp, C, At: Position>(emitter: &mut C::Emitter) -> Told<'inp, C>
where
  C: Context<'inp, Lexer: Lexer<'inp, Offset = usize, Span = SimpleSpan>>,
  C::Error: From<MissingSeparatorOf<'inp, C, At>>,
{
  let missing = MissingSeparator::new(CowStr::from_static(","), MissingToken::of(1));
  emitter.problem(AT, missing)
}

fn closes<'inp, C>(emitter: &mut C::Emitter) -> Told<'inp, C>
where
  C: Context<'inp, Lexer: Lexer<'inp, Offset = usize, Span = SimpleSpan>>,
  C::Error: From<UnclosedOf<'inp, C>>,
{
  let name = CowStr::from_static("()");
  emitter.problem(
    AT,
    Unclosed::of(AT, crate::delimiter::DelimiterKind::Paren, name),
  )
}

/// A production has one bound, and uses all that its dialect lists.
fn production<'inp, C: Dialect<'inp>>(emitter: &mut C::Emitter, text: C::Text) -> Told<'inp, C> {
  expects::<C>(emitter)?;
  separates::<C, Between>(emitter)?;
  closes::<C>(emitter)?;
  emitter.problem(AT, Reserved(text))
}

// ── a user ──

#[derive(Debug, Clone, PartialEq, Eq)]
enum Wrong<'a> {
  Lexer,
  Token,
  Unclosed,
  Separator(SeparatorPosition),
  Reserved(&'a str),
}

type Cx<'a, M> = ParserContext<'a, Words<str>, Wrong<'a>, M, Latin>;

impl From<Refused> for Wrong<'_> {
  fn from(_: Refused) -> Self {
    Self::Lexer
  }
}

impl<'a> From<UnexpectedTokenOf<'a, Cx<'a, Fatal>>> for Wrong<'a> {
  fn from(_: UnexpectedTokenOf<'a, Cx<'a, Fatal>>) -> Self {
    Self::Token
  }
}

impl<'a> From<UnclosedOf<'a, Cx<'a, Fatal>>> for Wrong<'a> {
  fn from(_: UnclosedOf<'a, Cx<'a, Fatal>>) -> Self {
    Self::Unclosed
  }
}

/// One impl for each position of a separator.
impl<'a, At: Position> From<MissingSeparatorOf<'a, Cx<'a, Fatal>, At>> for Wrong<'a> {
  fn from(missing: MissingSeparatorOf<'a, Cx<'a, Fatal>, At>) -> Self {
    Self::Separator(missing.position())
  }
}

impl<'a> From<Reserved<&'a str>> for Wrong<'a> {
  fn from(reserved: Reserved<&'a str>) -> Self {
    Self::Reserved(reserved.0)
  }
}

impl<'a, M> Dialect<'a> for Cx<'a, M>
where
  M: Emitter<'a, Words<str>, Wrong<'a>> + 'a,
{
  type Text = &'a str;
}

/// Tolerates a separator that is missing between two items, and keeps all others.
#[derive(Default)]
struct Lenient {
  tolerated: usize,
  kinds: Vec<Option<ProblemKind>>,
}

impl<'inp, L, E> Emitter<'inp, L, E> for Lenient
where
  L: Lexer<'inp>,
  E: From<LexErrorOf<'inp, L>>,
{
  type Mark = ();

  fn mark(&mut self) {}

  fn rewind(&mut self, _: &L::Offset, (): ()) {}

  fn error(&mut self, _: L::Span, _: E) -> Answer<'inp, L, E> {
    Ok(())
  }

  fn lexer_error(&mut self, _: L::Span, _: LexErrorOf<'inp, L>) -> Answer<'inp, L, E> {
    Ok(())
  }

  fn problem<P: Problem<'inp, L>>(&mut self, span: L::Span, problem: P) -> Answer<'inp, L, E>
  where
    E: From<P>,
  {
    if let Some(ProblemKind::MissingSeparator) = P::KIND {
      self.tolerated += 1;
      return Ok(());
    }
    self.kinds.push(P::KIND);
    Emitter::<'inp, L, E>::error(self, span, E::from(problem))
  }
}

#[test]
fn a_dialect_says_once_what_its_grammar_can_meet() {
  assert_eq!(
    production::<Cx<'_, Fatal>>(&mut Fatal, "select"),
    Err(Wrong::Token.into())
  );
}

#[test]
fn an_emitter_treats_one_kind_in_its_own_way() {
  let mut lenient = Lenient::default();
  assert_eq!(
    production::<Cx<'_, Lenient>>(&mut lenient, "select"),
    Ok(())
  );
  assert_eq!(lenient.tolerated, 1);
  let told = [
    Some(ProblemKind::UnexpectedToken),
    Some(ProblemKind::Unclosed),
    None,
  ];
  assert_eq!(lenient.kinds, told, "the dialect's own has no kind");
}

const fn of<P: BuiltIn>() -> ProblemKind {
  P::KIND
}

#[test]
fn a_position_is_a_type_and_a_value() {
  let told = [
    separates::<Cx<'_, Fatal>, Leading>(&mut Fatal),
    separates::<Cx<'_, Fatal>, Between>(&mut Fatal),
    separates::<Cx<'_, Fatal>, Trailing>(&mut Fatal),
  ];
  let positions = [
    SeparatorPosition::Leading,
    SeparatorPosition::Element,
    SeparatorPosition::Trailing,
  ];
  assert_eq!(
    told,
    positions.map(|position| Err(Wrong::Separator(position).into()))
  );
  type Missing<At> = MissingSeparator<'static, Kind, usize, At>;
  type Unexpected<At> = UnexpectedSeparator<'static, (), Kind, SimpleSpan, At>;
  let kinds = [
    of::<Missing<Between>>(),
    of::<Missing<Leading>>(),
    of::<Missing<Trailing>>(),
    of::<Unexpected<Leading>>(),
    of::<Unexpected<Trailing>>(),
  ];
  let expected = [
    ProblemKind::MissingSeparator,
    ProblemKind::MissingLeadingSeparator,
    ProblemKind::MissingTrailingSeparator,
    ProblemKind::UnexpectedLeadingSeparator,
    ProblemKind::UnexpectedTrailingSeparator,
  ];
  assert_eq!(kinds, expected);
}

#[test]
fn a_separator_s_problem_keeps_its_parts() {
  let missing = MissingSeparator::<'_, _, _, Trailing>::new(
    CowStr::from_static("comma"),
    MissingToken::expected_one(7, Kind::Word),
  );
  assert_eq!((missing.offset(), missing.name().as_ref()), (&7, "comma"));
  assert_eq!(missing.position(), SeparatorPosition::Trailing);
  assert_eq!(missing.token().offset(), 7);
  assert!(format!("{missing:?}").contains("Trailing"));
  assert_eq!(missing.into_components().1.offset(), 7);

  let token = UnexpectedToken::<'_, Word<&str>, Kind>::of(AT).with_found(Word("x"));
  let unexpected =
    UnexpectedSeparator::<'_, _, _, _, Leading>::new(CowStr::from_static("comma"), token);
  assert_eq!(unexpected.token().found(), Some(&Word("x")));
  assert_eq!(unexpected.position(), SeparatorPosition::Leading);
  assert!(format!("{unexpected:?}").contains("Leading"));
  let value: SeparatedError<'_, _, _, _> = unexpected.into();
  assert_eq!(value.position(), SeparatorPosition::Leading);
  assert_eq!(value.name().map(|name| name.as_ref()), Some("comma"));
}

/// Each kind has its type, and no two types share one. A grammar's error can keep any of them, compare
/// it and show it.
#[test]
fn each_problem_can_be_kept_compared_and_shown() {
  type C = ParserContext<'static, Words<str>, Wrong<'static>>;

  /// The same whether the lexer is known or not.
  fn kind<P>() -> ProblemKind
  where
    P: BuiltIn + Problem<'static, Words<str>>,
    P: Clone + fmt::Debug + fmt::Display + Eq + Hash,
  {
    let kind = <P as BuiltIn>::KIND;
    assert_eq!(<P as Problem<'static, Words<str>>>::KIND, Some(kind));
    kind
  }

  /// A new kind goes into this test too.
  fn is_in_here(kind: ProblemKind) {
    match kind {
      ProblemKind::UnexpectedToken
      | ProblemKind::UnexpectedEnd
      | ProblemKind::Unclosed
      | ProblemKind::TooFew
      | ProblemKind::TooMany
      | ProblemKind::FullContainer
      | ProblemKind::MissingElement
      | ProblemKind::MissingSeparator
      | ProblemKind::MissingLeadingSeparator
      | ProblemKind::MissingTrailingSeparator
      | ProblemKind::UnexpectedLeadingSeparator
      | ProblemKind::UnexpectedTrailingSeparator
      | ProblemKind::UnexpectedEndOfLhs
      | ProblemKind::UnexpectedEndOfRhs
      | ProblemKind::NonAssociativeChain => {}
    }
  }

  #[allow(unused_mut)]
  let mut kinds = vec![
    kind::<UnexpectedTokenOf<'_, C>>(),
    kind::<UnexpectedEndOf<'_, C>>(),
    kind::<UnclosedOf<'_, C>>(),
    kind::<TooFewOf<'_, C>>(),
    kind::<TooManyOf<'_, C>>(),
    kind::<FullContainerOf<'_, C>>(),
    kind::<MissingElementOf<'_, C>>(),
    kind::<MissingSeparatorOf<'_, C>>(),
    kind::<MissingSeparatorOf<'_, C, Leading>>(),
    kind::<MissingSeparatorOf<'_, C, Trailing>>(),
    kind::<UnexpectedSeparatorOf<'_, C, Leading>>(),
    kind::<UnexpectedSeparatorOf<'_, C, Trailing>>(),
  ];
  #[cfg(feature = "pratt")]
  kinds.extend([
    kind::<UnexpectedEndOfLhsOf<'_, C>>(),
    kind::<UnexpectedEndOfRhsOf<'_, C>>(),
    kind::<NonAssociativeChainOf<'_, C>>(),
  ]);
  for (i, kind) in kinds.iter().enumerate() {
    is_in_here(*kind);
    assert!(!kinds[..i].contains(kind), "{kind:?}");
  }
}

/// What a separator's problem says, and what the end of a text says if a set is expected there.
#[test]
fn a_problem_says_what_is_wrong() {
  fn missing<At: Position>() -> String {
    let token = MissingToken::<'_, Kind>::expected_one(7, Kind::Word);
    MissingSeparator::<'_, _, _, At>::new(CowStr::from_static("COMMA"), token).to_string()
  }
  fn unexpected<At: Edge>() -> String {
    let token = UnexpectedToken::<'_, Word<&str>, Kind>::of(AT).with_found(Word("x"));
    UnexpectedSeparator::<'_, _, _, _, At>::new(CowStr::from_static("COMMA"), token).to_string()
  }
  assert_eq!(missing::<Between>(), "missing separator 'COMMA' at 7");
  assert_eq!(
    missing::<Leading>(),
    "missing leading separator 'COMMA' at 7"
  );
  assert_eq!(
    missing::<Trailing>(),
    "missing trailing separator 'COMMA' at 7"
  );
  assert_eq!(
    unexpected::<Leading>(),
    "unexpected leading separator 'COMMA'"
  );
  assert_eq!(
    unexpected::<Trailing>(),
    "unexpected trailing separator 'COMMA'"
  );

  let end = UnexpectedEnd::<TokenHint, usize, (), Kind>::eot_expected_one_of(7, &[Kind::Word]);
  assert_eq!(
    end.to_string(),
    "unexpected end of token stream, expected one of: 'word'"
  );
  let end = UnexpectedEnd::<_, _, (), Kind>::maybe_expected_of(7, None, TokenHint, None);
  assert_eq!(end.to_string(), "unexpected end, expected token");
}
