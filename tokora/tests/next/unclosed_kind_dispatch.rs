//! Today's `unclosed_kind_dispatch` tests over the next layer: the conversion from `Unclosed` chooses
//! by [`DelimiterKind`], never by the pair's name. A pair of one's own is a [`Pair`], and has no
//! values to build: its marks are those of its `Open` and `Close`.

use tokora::{
  delimiter::DelimiterKind,
  error::Unclosed,
  punct::{Angle, Brace, Bracket, CloseAngle, CloseBrace, OpenAngle, OpenBrace, Paren},
};

use crate::support::*;

#[derive(Debug)]
enum PLang {}

/// A legal custom pair over `<` `>` whose *display name* is the one `Bracket` also uses.
///
/// Nothing about this is a mistake: `"[]"` is what a bracket-shaped pair should print. Before
/// the kind existed, this alone routed it into the consumer's built-in `Bracket` arm.
#[derive(Debug)]
struct CollidingMarker;

impl<'inp> Pair<'inp, Token> for CollidingMarker {
  type Open = OpenAngle<(), (), PLang>;
  type Close = CloseAngle<(), (), PLang>;

  const KIND: DelimiterKind = DelimiterKind::Custom("colliding");

  fn name() -> CowStr {
    CowStr::from_static("[]")
  }
}

/// The bracket kind as tokora's own pair has it.
const PROJECTED_BRACKET: DelimiterKind = <Bracket<(), (), PLang> as Pair<'static, Token>>::KIND;

/// A pair over `<` `>` that claims tokora's bracket identity by projection.
///
/// Its `name()` is honest — `"<>"` — so nothing but the kind can route it.
#[derive(Debug)]
struct ProjectingMarker;

impl<'inp> Pair<'inp, Token> for ProjectingMarker {
  type Open = OpenAngle<(), (), PLang>;
  type Close = CloseAngle<(), (), PLang>;

  const KIND: DelimiterKind = PROJECTED_BRACKET;

  fn name() -> CowStr {
    CowStr::from_static("<>")
  }
}

/// A legal custom pair with a unique name that the consumer's arm set simply forgot.
#[derive(Debug)]
struct ForgottenMarker;

impl<'inp> Pair<'inp, Token> for ForgottenMarker {
  type Open = OpenBrace<(), (), PLang>;
  type Close = CloseBrace<(), (), PLang>;

  const KIND: DelimiterKind = DelimiterKind::Custom("forgotten");

  fn name() -> CowStr {
    CowStr::from_static("<<>>")
  }
}

#[derive(Debug, PartialEq)]
enum PErr {
  UnclosedParen(SimpleSpan),
  UnclosedAngle(SimpleSpan),
  UnclosedBracket(SimpleSpan),
  UnclosedBrace(SimpleSpan),
  UnclosedColliding(SimpleSpan),
  /// Deliberately unreachable: no arm produces it. It exists so the forgotten-pair test can
  /// assert what the pair did *not* become.
  UnclosedForgotten(SimpleSpan),
  Other,
}

impl<D> From<Unclosed<D, SimpleSpan, PLang>> for PErr {
  fn from(err: Unclosed<D, SimpleSpan, PLang>) -> Self {
    let kind = err.kind();
    let (span, _name) = err.into_components();
    match kind {
      DelimiterKind::Paren { .. } => Self::UnclosedParen(span),
      DelimiterKind::Angle { .. } => Self::UnclosedAngle(span),
      DelimiterKind::Bracket { .. } => Self::UnclosedBracket(span),
      DelimiterKind::Brace { .. } => Self::UnclosedBrace(span),
      DelimiterKind::Custom("colliding") => Self::UnclosedColliding(span),
      // Deliberately absent: no arm for `Custom("forgotten")`.
      _ => Self::Other,
    }
  }
}

impl From<()> for PErr {
  fn from(_: ()) -> Self {
    Self::Other
  }
}
impl<'inp, T, K: Clone, S> From<UnexpectedToken<'inp, T, K, S, PLang>> for PErr {
  fn from(_: UnexpectedToken<'inp, T, K, S, PLang>) -> Self {
    Self::Other
  }
}
impl<O, Set: Clone + 'static> From<UnexpectedEot<O, PLang, Set>> for PErr {
  fn from(_: UnexpectedEot<O, PLang, Set>) -> Self {
    Self::Other
  }
}
type Ctx<'inp> = FatalContext<'inp, TestLexer<'inp>, PErr, PLang>;

fn number<'inp>(inp: &mut Input<'inp, Ctx<'inp>>) -> PResult<'inp, i64, Ctx<'inp>> {
  match inp.next()? {
    Some(token) => match token.into_data() {
      Token::Num(number) => Ok(number),
      _ => Err(Failure::Error(PErr::Other)),
    },
    None => Err(Failure::Error(PErr::Other)),
  }
}

/// What a parser makes of `src`, which is one number between two marks.
fn value<'inp, O, C>(
  mut parser: impl ParseInput<'inp, Ctx<'inp>, Output = O>,
  src: &'inp str,
  data: impl FnOnce(O) -> C,
) -> Result<C, PErr> {
  parser
    .parse_input(&mut Input::<Ctx<'inp>>::new(src, Fatal))
    .map(data)
    .map_err(|failure| failure.error().expect("no stop"))
}

macro_rules! pair_parser {
  ($name:ident, $marker:ty) => {
    fn $name(src: &str) -> Result<i64, PErr> {
      value(delimited::<$marker, _>(number), src, |group| *group.data())
    }
  };
}

pair_parser!(paren_pair, Paren<(), (), PLang>);
pair_parser!(angle_pair, Angle<(), (), PLang>);
pair_parser!(bracket_pair, Bracket<(), (), PLang>);
pair_parser!(brace_pair, Brace<(), (), PLang>);
pair_parser!(colliding_pair, CollidingMarker);
pair_parser!(forgotten_pair, ForgottenMarker);
pair_parser!(projecting_pair, ProjectingMarker);

/// The named shapes.
macro_rules! shape_parser {
  ($name:ident, $shape:ident) => {
    fn $name(src: &str) -> Result<i64, PErr> {
      value($shape(number), src, |group| *group.data())
    }
  };
}

shape_parser!(paren_shape, parens);
shape_parser!(angle_shape, angles);
shape_parser!(bracket_shape, brackets);
shape_parser!(brace_shape, braces);

/// **Keep-green.** The four built-in pairs each report their own kind, end to end through a
/// real parse. This held before the change too — it is here so a regression in the kind
/// plumbing (a builder passing the wrong `Delim::KIND`) cannot pass unnoticed, since every
/// `Delim::KIND` site is exercised exactly once.
#[test]
fn each_builtin_pair_reports_its_own_kind() {
  let at0 = SimpleSpan::new(0, 1);
  assert_eq!(paren_pair("(1"), Err(PErr::UnclosedParen(at0)));
  assert_eq!(angle_pair("<1"), Err(PErr::UnclosedAngle(at0)));
  assert_eq!(bracket_pair("[1"), Err(PErr::UnclosedBracket(at0)));
  assert_eq!(brace_pair("{1"), Err(PErr::UnclosedBrace(at0)));
}

/// **Keep-green, the other four production sites.** `parens`/`braces`/`brackets`/`angles`
/// never read `Delimiter::KIND`; each names one of the four in-crate constants that pair a
/// built-in kind with that pair's display name. The test above therefore does not reach them,
/// and `shape_unclosed` reads only the name — so a kind edited inside one of those constants
/// would move nothing any assertion looks at. This is the assertion that looks at it.
#[test]
fn each_builtin_shape_parser_reports_its_own_kind() {
  let at0 = SimpleSpan::new(0, 1);
  assert_eq!(paren_shape("(1"), Err(PErr::UnclosedParen(at0)));
  assert_eq!(angle_shape("<1"), Err(PErr::UnclosedAngle(at0)));
  assert_eq!(bracket_shape("[1"), Err(PErr::UnclosedBracket(at0)));
  assert_eq!(brace_shape("{1"), Err(PErr::UnclosedBrace(at0)));
}

/// **The flip.** A custom pair whose `name()` is `"[]"` — the correct display name for it —
/// reports as itself and cannot reach the built-in `Bracket` arm.
///
/// The source here contains no bracket at all; it is `<1`. Before the kind existed this
/// returned `UnclosedBracket`, naming a character the input never held.
#[test]
fn a_custom_pair_named_like_a_builtin_reports_itself() {
  let at0 = SimpleSpan::new(0, 1);
  let got = colliding_pair("<1");
  assert_eq!(got, Err(PErr::UnclosedColliding(at0)));
  assert_ne!(
    got,
    Err(PErr::UnclosedBracket(at0)),
    "a custom pair reached the built-in Bracket arm — dispatch is reading the display name"
  );
}

/// **Additive pin, and the honest edge.** A custom pair the arm set forgot still lands in the
/// catch-all. That is *not* fixed by the kind and cannot be: `from_unclosed` is generic over
/// `D`, so the compile-time obligation that used to catch a missing arm is gone for good.
///
/// What the kind buys here is that the landing is now *unambiguous*. The pair arrives labelled
/// `Custom("forgotten")` — a value the consumer can see, log and add an arm for — instead of
/// being aliased onto whichever built-in its name happened to match. This test held before the
/// change and holds after; it is here to keep the limit stated rather than to demonstrate a
/// fix.
#[test]
fn a_forgotten_custom_pair_lands_in_the_catch_all_unambiguously() {
  let at0 = SimpleSpan::new(0, 1);
  let got = forgotten_pair("{1");
  assert_eq!(got, Err(PErr::Other));
  assert_ne!(got, Err(PErr::UnclosedForgotten(at0)));
  // And specifically: it did not silently become the built-in pair over the same tokens.
  assert_ne!(
    got,
    Err(PErr::UnclosedBrace(at0)),
    "a forgotten custom pair was absorbed by the built-in arm for its opening token"
  );
}

/// **The flip, at the conversion boundary.** The kind decides even when the display name
/// contradicts it, in both directions.
#[test]
fn the_kind_decides_and_the_display_name_does_not() {
  let span = SimpleSpan::new(3, 4);

  // A real `Bracket` carrying a name that says otherwise still routes to the bracket arm.
  let from_tokoras_own_pair = Unclosed::<Bracket<(), (), PLang>, _, PLang>::bracket_of(span).kind();
  let via = PErr::from(Unclosed::<Bracket<(), (), PLang>, _, PLang>::of(
    span,
    from_tokoras_own_pair,
    "renamed".into(),
  ));
  assert_eq!(
    via,
    PErr::UnclosedBracket(span),
    "a misleading display name overrode a correct kind"
  );

  // A custom pair carrying the built-in's name does not reach the built-in arm.
  let via = PErr::from(Unclosed::<CollidingMarker, _, PLang>::of(
    span,
    DelimiterKind::Custom("colliding"),
    "[]".into(),
  ));
  assert_eq!(
    via,
    PErr::UnclosedColliding(span),
    "a display name matching a built-in reached the built-in arm"
  );
}

/// A pair of one's own over `<` `>`, with the name `"<>"`, whose `KIND` is the bracket's, is a bracket
/// for whoever asks the kind.
#[test]
fn a_projected_builtin_kind_reaches_the_builtin_arm() {
  let at0 = SimpleSpan::new(0, 1);
  assert_eq!(
    projecting_pair("<1"),
    Err(PErr::UnclosedBracket(at0)),
    "the projected built-in kind stopped routing to the built-in arm"
  );
}

/// **Accepted residue, pinned green: the typed constructors.**
///
/// Shorter than the projection above and needing no `Delimiter` impl at all —
/// [`Unclosed::bracket_of`] is a public constructor that mints a fully-formed built-in-kinded
/// error, with tokora's own name, from any crate, over any span. Closing the projection route
/// alone would leave this one open, which is the reason the projection route is not closed.
///
/// **What this establishes:** two independent public doors hand out the identical built-in
/// value to a crate that is not tokora. **What it does not establish:** anything about
/// *accidental* misuse — reaching either door requires naming tokora's own bracket.
#[test]
fn a_builtin_kind_is_mintable_outside_tokora_in_one_call() {
  let span = SimpleSpan::new(7, 8);

  let minted = Unclosed::<Bracket<(), (), PLang>, _, PLang>::bracket_of(span);
  assert_eq!(
    minted.kind(),
    PROJECTED_BRACKET,
    "the constructor and the projection stopped agreeing on the built-in bracket value"
  );

  let via = PErr::from(minted);
  assert_eq!(
    via,
    PErr::UnclosedBracket(span),
    "an externally minted built-in kind stopped routing to the built-in arm"
  );
}
