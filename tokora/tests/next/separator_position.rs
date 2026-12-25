//! Today's `separator_position` tests over the next layer: a separator problem says where it stands
//! as a type and as a value, and keeps the separator's name. Today's conversions of each emitter's
//! call are the grammar's `From` of the problem.

use tokora::{
  error::{MissingToken, SeparatedError, SeparatorPosition},
  next::problem::{Between, Leading, Trailing, UnexpectedSeparator},
};

use tokora::next::emitter::Ending;

use crate::support::*;

#[derive(Debug, Clone, PartialEq, Eq)]
enum SepErr {
  Sep(SeparatorPosition),
  Other,
}

impl From<()> for SepErr {
  fn from(_: ()) -> Self {
    SepErr::Other
  }
}

impl<'a, T, Kind: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, Kind, S, Lang>> for SepErr {
  fn from(_: UnexpectedToken<'a, T, Kind, S, Lang>) -> Self {
    SepErr::Other
  }
}

impl<'a, T, Kind: Clone, S, At: Edge, Lang: ?Sized>
  From<UnexpectedSeparator<'a, T, Kind, S, At, Lang>> for SepErr
{
  fn from(err: UnexpectedSeparator<'a, T, Kind, S, At, Lang>) -> Self {
    SepErr::Sep(err.position())
  }
}

impl<O, Lang: ?Sized> From<MissingSyntax<O, Lang>> for SepErr {
  fn from(_: MissingSyntax<O, Lang>) -> Self {
    SepErr::Sep(SeparatorPosition::Element)
  }
}

impl<O, Lang: ?Sized, Set: Clone + 'static> From<UnexpectedEot<O, Lang, Set>> for SepErr {
  fn from(_: UnexpectedEot<O, Lang, Set>) -> Self {
    SepErr::Other
  }
}

impl<'a, Kind: Clone, O, At: Position, Lang: ?Sized> From<MissingSeparator<'a, Kind, O, At, Lang>>
  for SepErr
{
  fn from(_: MissingSeparator<'a, Kind, O, At, Lang>) -> Self {
    SepErr::Other
  }
}

fn decide_num<'inp, C: AnyCx<'inp>>(ahead: &mut Ahead<'_, 'inp, C>) -> PResult<'inp, Action, C> {
  Ok(if ahead.next()? == Some(TokenKind::Num) {
    Action::Continue
  } else {
    Action::Stop
  })
}

fn parse_num<'inp, C: TestCx<'inp, SepErr>>(inp: &mut Input<'inp, C>) -> PResult<'inp, i64, C> {
  match inp.next()? {
    None => Err(Failure::Error(SepErr::Other)),
    Some(tok) => match tok.into_data() {
      Token::Num(n) => Ok(n),
      _ => Err(Failure::Error(SepErr::Other)),
    },
  }
}

#[test]
fn downstream_distinguishes_by_position() {
  // A leading separator where only a trailing one may stand.
  let leading = run(
    parse_num
      .separated_by_comma_while(decide_num)
      .allow_trailing()
      .collect::<Vec<_>>(),
    ",1+",
  );
  assert_eq!(leading, Err(SepErr::Sep(SeparatorPosition::Leading)));

  // A trailing separator where only a leading one may stand.
  let trailing = run(
    parse_num
      .separated_by_comma_while(decide_num)
      .allow_leading()
      .collect::<Vec<_>>(),
    "1,+",
  );
  assert_eq!(trailing, Err(SepErr::Sep(SeparatorPosition::Trailing)));

  // Two separators beside each other: an element is missing.
  let element = run(
    parse_num
      .separated_by_comma_while(decide_num)
      .collect::<Vec<_>>(),
    "1,,2+",
  );
  assert_eq!(element, Err(SepErr::Sep(SeparatorPosition::Element)));
}

#[test]
fn separator_position_as_str_and_predicates() {
  assert_eq!(SeparatorPosition::Element.as_str(), "element");
  assert_eq!(SeparatorPosition::Leading.as_str(), "leading");
  assert_eq!(SeparatorPosition::Trailing.as_str(), "trailing");

  assert!(SeparatorPosition::Element.is_element());
  assert!(SeparatorPosition::Leading.is_leading());
  assert!(SeparatorPosition::Trailing.is_trailing());
  assert!(!SeparatorPosition::Element.is_leading());

  assert_eq!(SeparatorPosition::Trailing.to_string(), "trailing");
}

#[test]
fn separated_error_constructors_and_accessors() {
  let ut: UnexpectedToken<'_, &str, &str, SimpleSpan> =
    UnexpectedToken::expected_one_with_found(SimpleSpan::new(1, 2), ",", ";");

  let leading = SeparatedError::leading(ut.clone());
  assert_eq!(leading.position(), SeparatorPosition::Leading);
  assert_eq!(leading.inner_ref().found(), Some(&","));

  let trailing = SeparatedError::trailing(ut.clone());
  assert_eq!(trailing.position(), SeparatorPosition::Trailing);

  let element = SeparatedError::element(ut.clone());
  assert_eq!(element.position(), SeparatorPosition::Element);

  let explicit = SeparatedError::new(SeparatorPosition::Leading, ut.clone());
  let (pos, name, inner) = explicit.into_components();
  assert_eq!(pos, SeparatorPosition::Leading);
  assert_eq!(name, None);
  assert_eq!(inner.found(), Some(&","));
}

#[test]
fn separated_error_into_inner_is_the_lossy_sibling() {
  let ut: UnexpectedToken<'_, &str, &str, SimpleSpan> =
    UnexpectedToken::expected_one_with_found(SimpleSpan::new(1, 2), ",", ";");

  let stamped = SeparatedError::leading(ut).with_name(sep_name());
  assert_eq!(stamped.name().map(|n| n.as_str()), Some("comma"));
  assert_eq!(stamped.position(), SeparatorPosition::Leading);

  let inner = stamped.into_inner();
  assert_eq!(inner.found(), Some(&","));
}

/// What a grammar's error can keep of a missing separator.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Keep {
  name: String,
  message: Option<String>,
  has_expected: bool,
}

impl From<()> for Keep {
  fn from(_: ()) -> Self {
    Keep {
      name: String::new(),
      message: None,
      has_expected: false,
    }
  }
}

impl<'a, Kind: Clone, O, At: Position, Lang: ?Sized> From<MissingSeparator<'a, Kind, O, At, Lang>>
  for Keep
{
  fn from(problem: MissingSeparator<'a, Kind, O, At, Lang>) -> Self {
    let token = problem.token();
    Keep {
      name: problem.name().as_str().to_string(),
      message: token.message().map(|m| m.as_str().to_string()),
      has_expected: token.expected().is_some(),
    }
  }
}

/// And of a separator that may not stand: through [`SeparatedError`], which carries the name.
#[derive(Debug, Clone, PartialEq, Eq)]
struct KeepSep {
  position: SeparatorPosition,
  name: Option<String>,
  has_found: bool,
}

impl<'a, T, Kind: Clone, S, Lang: ?Sized> From<SeparatedError<'a, T, Kind, S, Lang>> for KeepSep {
  fn from(err: SeparatedError<'a, T, Kind, S, Lang>) -> Self {
    KeepSep {
      position: err.position(),
      name: err.name().map(|n| n.as_str().to_string()),
      has_found: err.inner_ref().found().is_some(),
    }
  }
}

fn sep_name() -> CowStr {
  CowStr::from_static("comma")
}

fn comma_is_missing<At: Position>() -> MissingSeparator<'static, TokenKind, usize, At> {
  MissingSeparator::new(sep_name(), MissingToken::of(7usize))
}

fn bare_comma() -> Keep {
  Keep {
    name: "comma".to_string(),
    message: None,
    has_expected: false,
  }
}

#[test]
fn e2_flipped_missing_separator_conversions_carry_the_name() {
  let converted = [
    Keep::from(comma_is_missing::<Between>()),
    Keep::from(comma_is_missing::<Leading>()),
    Keep::from(comma_is_missing::<Trailing>()),
  ];
  for (i, got) in converted.iter().enumerate() {
    assert_eq!(
      got,
      &bare_comma(),
      "conversion {i} keeps the separator's name"
    );
  }
}

#[test]
fn e2_flipped_unexpected_separator_conversions_carry_the_name() {
  let tok: UnexpectedToken<'_, Token, TokenKind, SimpleSpan> =
    UnexpectedToken::new(SimpleSpan::new(3usize, 4usize)).with_found(Token::Comma);

  let leading = UnexpectedSeparator::<_, _, _, Leading>::new(sep_name(), tok.clone());
  assert_eq!(
    KeepSep::from(SeparatedError::from(leading)),
    KeepSep {
      position: SeparatorPosition::Leading,
      name: Some("comma".to_string()),
      has_found: true,
    }
  );

  let trailing = UnexpectedSeparator::<_, _, _, Trailing>::new(sep_name(), tok);
  assert_eq!(
    KeepSep::from(SeparatedError::from(trailing)),
    KeepSep {
      position: SeparatorPosition::Trailing,
      name: Some("comma".to_string()),
      has_found: true,
    }
  );
}

#[test]
fn stamp_leaves_the_message_channel_alone() {
  let pre_set = MissingToken::of(7usize).with_message(CowStr::from_static("custom"));
  let got = Keep::from(MissingSeparator::<TokenKind>::new(sep_name(), pre_set));
  assert_eq!(
    got,
    Keep {
      name: "comma".to_string(),
      message: Some("custom".to_string()),
      has_expected: false,
    },
    "the caller's message stays, and the name is beside it"
  );
}

#[test]
fn with_expected_preserves_the_stamped_name() {
  let stamped = MissingToken::<'_, TokenKind, usize>::of(7usize)
    .with_name(sep_name())
    .with_message(CowStr::from_static("custom"))
    .with_expected(Expected::one(TokenKind::Comma));

  assert_eq!(stamped.name().map(|n| n.as_str()), Some("comma"));
  assert!(stamped.message().is_none());
}

#[test]
fn fatal_and_verbose_share_the_stamped_name() {
  let span = SimpleSpan::new(7, 7);
  let propagated = <Fatal as Emitter<'_, TestLexer<'_>, Keep>>::problem(
    &mut Fatal,
    span,
    comma_is_missing::<Between>(),
  );
  assert_eq!(propagated, Err(Ending::Error(bare_comma())));

  let mut verbose = Verbose::<Keep>::new();
  <Verbose<Keep> as Emitter<'_, TestLexer<'_>, Keep>>::problem(
    &mut verbose,
    span,
    comma_is_missing::<Between>(),
  )
  .expect("Verbose collects rather than propagates");
  let collected: Vec<&Keep> = verbose.errors().map(|(_, error)| error).collect();
  assert_eq!(collected, vec![&bare_comma()]);
}
