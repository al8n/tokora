//! Today's `typed_unclosed` tests over the next layer: under a language of its own, an unclosed pair
//! reaches the arm of the grammar's error that is its pair's. There is one conversion, from
//! `Unclosed`, and it chooses by [`DelimiterKind`]; a pair of one's own is a [`Pair`].

use tokora::{
  delimiter::DelimiterKind,
  error::Unclosed,
  next::problem::UnclosedOf,
  punct::{Brace, Bracket, CloseBracket, OpenBracket},
};

use crate::support::*;

#[derive(Debug)]
enum CustomLang {}

/// A pair of one's own, neither `Clone` nor `Default`.
#[derive(Debug)]
struct CustomMarker;

impl<'inp> Pair<'inp, Token> for CustomMarker {
  type Open = OpenBracket<(), (), CustomLang>;
  type Close = CloseBracket<(), (), CustomLang>;

  const KIND: DelimiterKind = DelimiterKind::Custom("custom brackets");

  fn name() -> CowStr {
    CowStr::from_static("custom brackets")
  }
}

#[derive(Debug)]
enum TypedError {
  Bracket(Unclosed<Bracket<(), (), CustomLang>, SimpleSpan, CustomLang>),
  Brace(Unclosed<Brace<(), (), CustomLang>, SimpleSpan, CustomLang>),
  CustomMarker(Unclosed<CustomMarker, SimpleSpan, CustomLang>),
  Other,
}

impl From<()> for TypedError {
  fn from(_: ()) -> Self {
    Self::Other
  }
}

impl From<Unclosed<Bracket<(), (), CustomLang>, SimpleSpan, CustomLang>> for TypedError {
  fn from(err: Unclosed<Bracket<(), (), CustomLang>, SimpleSpan, CustomLang>) -> Self {
    Self::Bracket(err)
  }
}

impl From<Unclosed<Brace<(), (), CustomLang>, SimpleSpan, CustomLang>> for TypedError {
  fn from(err: Unclosed<Brace<(), (), CustomLang>, SimpleSpan, CustomLang>) -> Self {
    Self::Brace(err)
  }
}

impl From<Unclosed<CustomMarker, SimpleSpan, CustomLang>> for TypedError {
  fn from(err: Unclosed<CustomMarker, SimpleSpan, CustomLang>) -> Self {
    Self::CustomMarker(err)
  }
}

/// What the parsers ask for: the arm is chosen by the kind that the `Unclosed` carries.
impl From<Unclosed<(), SimpleSpan, CustomLang>> for TypedError {
  fn from(err: Unclosed<(), SimpleSpan, CustomLang>) -> Self {
    let kind = err.kind();
    let (span, name) = err.into_components();
    match kind {
      DelimiterKind::Bracket { .. } => Self::Bracket(Unclosed::of(span, kind, name)),
      DelimiterKind::Brace { .. } => Self::Brace(Unclosed::of(span, kind, name)),
      DelimiterKind::Custom("custom brackets") => {
        Self::CustomMarker(Unclosed::of(span, kind, name))
      }
      _ => Self::Other,
    }
  }
}

impl<'inp, T, K: Clone, S> From<UnexpectedToken<'inp, T, K, S, CustomLang>> for TypedError {
  fn from(_: UnexpectedToken<'inp, T, K, S, CustomLang>) -> Self {
    Self::Other
  }
}

impl<O, Set: Clone + 'static> From<UnexpectedEot<O, CustomLang, Set>> for TypedError {
  fn from(_: UnexpectedEot<O, CustomLang, Set>) -> Self {
    Self::Other
  }
}

type Ctx<'inp> = FatalContext<'inp, TestLexer<'inp>, TypedError, CustomLang>;

fn number<'inp>(inp: &mut Input<'inp, Ctx<'inp>>) -> PResult<'inp, i64, Ctx<'inp>> {
  match inp.next()? {
    Some(token) => match token.into_data() {
      Token::Num(number) => Ok(number),
      _ => Err(Failure::Error(TypedError::Other)),
    },
    None => Err(Failure::Error(TypedError::Other)),
  }
}

fn decide_number<'inp>(ahead: &mut Ahead<'_, 'inp, Ctx<'inp>>) -> PResult<'inp, Action, Ctx<'inp>> {
  Ok(if ahead.next()? == Some(TokenKind::Num) {
    Action::Continue
  } else {
    Action::Stop
  })
}

/// The error of a parse of `src` that fails.
fn failed<'inp, O: core::fmt::Debug>(
  mut parser: impl ParseInput<'inp, Ctx<'inp>, Output = O>,
  src: &'inp str,
) -> TypedError {
  match parser.parse_input(&mut Input::<Ctx<'inp>>::new(src, Fatal)) {
    Err(Failure::Error(error)) => error,
    Err(Failure::Halt(halt)) => panic!("{halt}"),
    Ok(value) => panic!("expected an unclosed pair, parsed {value:?}"),
  }
}

#[test]
fn branded_builtin_markers_preserve_typed_unclosed_conversions_under_custom_language() {
  let bracket = failed(delimited::<Bracket<(), (), CustomLang>, _>(number), "[1");
  match bracket {
    TypedError::Bracket(err) => assert_eq!(err.name_ref(), "[]"),
    other => panic!("expected the bracket's arm, got {other:?}"),
  }

  let brace = failed(delimited::<Brace<(), (), CustomLang>, _>(number), "{1");
  match brace {
    TypedError::Brace(err) => assert_eq!(err.name_ref(), "{}"),
    other => panic!("expected the brace's arm, got {other:?}"),
  }
}

#[test]
fn branded_bracket_many_builder_preserves_typed_unclosed_under_custom_language() {
  let list = number
    .repeated_while(decide_number)
    .delimited::<Bracket<(), (), CustomLang>>()
    .collect::<Vec<_>>();
  match failed(list, "[1 2") {
    TypedError::Bracket(err) => assert_eq!(err.name_ref(), "[]"),
    other => panic!("expected the bracket's arm, got {other:?}"),
  }
}

#[test]
fn non_clone_custom_marker_preserves_typed_unclosed_in_delimited_many() {
  let list = number
    .repeated_while(decide_number)
    .delimited::<CustomMarker>()
    .collect::<Vec<_>>();
  match failed(list, "[1 2") {
    TypedError::CustomMarker(err) => assert_eq!(err.name_ref(), "custom brackets"),
    other => panic!("expected the arm of one's own pair, got {other:?}"),
  }
}

/// The impls for each pair stand beside the one that the parsers ask for, and each can be chosen.
#[test]
fn per_pair_from_impls_coexist_with_the_umbrella() {
  let span = SimpleSpan::new(3, 4);

  let typed: TypedError =
    Unclosed::<Bracket<(), (), CustomLang>, _, CustomLang>::bracket_of(span).into();
  assert!(matches!(typed, TypedError::Bracket(_)));
  let typed: TypedError =
    Unclosed::<Brace<(), (), CustomLang>, _, CustomLang>::brace_of(span).into();
  assert!(matches!(typed, TypedError::Brace(_)));
  let typed: TypedError = Unclosed::<CustomMarker, _, CustomLang>::of(
    span,
    DelimiterKind::Custom("custom brackets"),
    "custom brackets".into(),
  )
  .into();
  assert!(matches!(typed, TypedError::CustomMarker(_)));

  let by_kind = |kind, name: &'static str| {
    let unclosed: UnclosedOf<'_, Ctx<'_>> = Unclosed::of(span, kind, name.into());
    TypedError::from(unclosed)
  };
  let kind = Unclosed::<Bracket<(), (), CustomLang>, _, CustomLang>::bracket_of(span).kind();
  assert!(matches!(by_kind(kind, "[]"), TypedError::Bracket(_)));
  let via = by_kind(DelimiterKind::Custom("custom brackets"), "custom brackets");
  assert!(matches!(via, TypedError::CustomMarker(_)));
  let via = by_kind(DelimiterKind::Custom("unnamed pair"), "unnamed pair");
  assert!(matches!(via, TypedError::Other));
}
