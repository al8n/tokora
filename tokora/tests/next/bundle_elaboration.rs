//! Today's `bundle_elaboration` tests over the next layer. Today's bundles are a dialect's own trait
//! over [`Context`], with the conversions that its parsers ask as bounds of the trait, once: each
//! production then asks for that trait and nothing about the error type.

use tokora::{
  next::problem::{
    Leading, MissingElementOf, MissingSeparatorOf, TooManyOf, Trailing, UnclosedOf,
    UnexpectedEndOf, UnexpectedSeparatorOf, UnexpectedTokenOf,
  },
  punct::Brace,
};

use crate::support::*;

/// What the leaf parsers of a grammar ask: a text's end, a wrong token and an unclosed pair.
trait Leaves<'inp>:
  Context<
    'inp,
    Lexer = TestLexer<'inp>,
    Error: From<UnexpectedTokenOf<'inp, Self>>
             + From<UnexpectedEndOf<'inp, Self>>
             + From<UnclosedOf<'inp, Self>>,
  >
{
}

impl<'inp, C> Leaves<'inp> for C where
  C: Context<
      'inp,
      Lexer = TestLexer<'inp>,
      Error: From<UnexpectedTokenOf<'inp, C>>
               + From<UnexpectedEndOf<'inp, C>>
               + From<UnclosedOf<'inp, C>>,
    >
{
}

fn bundled_peek_kind<'inp, C: Leaves<'inp>>(
  inp: &mut Input<'inp, C>,
) -> PResult<'inp, Option<TokenKind>, C> {
  peek_kind(inp)
}

fn bundled_ident<'inp, C: Leaves<'inp>>(
  inp: &mut Input<'inp, C>,
) -> PResult<'inp, Ident<&'inp str, SimpleSpan, C::Lang>, C> {
  ident().parse_input(inp)
}

fn bundled_try_ident<'inp, C: Leaves<'inp>>(
  inp: &mut Input<'inp, C>,
) -> PResult<'inp, ParseAttempt<Ident<&'inp str, SimpleSpan, C::Lang>>, C> {
  ident().try_parse_input(inp)
}

fn bundled_braced_ident<'inp, C: Leaves<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, (), C> {
  ident().delimited::<Brace>().parse_input(inp).map(|_| ())
}

fn bundled_production<'inp, C: Leaves<'inp>>(inp: &mut Input<'inp, C>) -> PResult<'inp, usize, C> {
  let mut seen = 0usize;
  if bundled_peek_kind(inp)?.is_some() {
    seen += 1;
  }
  if let ParseAttempt::Accept(_) = bundled_try_ident(inp)? {
    seen += 1;
  }
  bundled_braced_ident(inp)?;
  seen += 1;
  Ok(seen)
}

#[test]
fn bundle_drives_the_leaf_atoms_unbranded() {
  assert_eq!(run(bundled_production::<Cx<'_, E>>, "a {b}").ok(), Some(3));
  // The braced group is missing.
  assert!(run(bundled_production::<Cx<'_, E>>, "a").is_err());
}

#[test]
fn bundle_reaches_ident_parse_unbranded() {
  assert!(run(bundled_ident::<Cx<'_, E>>, "name").is_ok());
  assert!(run(bundled_ident::<Cx<'_, E>>, "").is_err());
}

/// A language of its own, with its own error.
struct TestLang;

#[derive(Debug)]
struct BrandedErr;

impl From<()> for BrandedErr {
  fn from(_: ()) -> Self {
    BrandedErr
  }
}

impl<'a, T, Kind: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, Kind, S, Lang>>
  for BrandedErr
{
  fn from(_: UnexpectedToken<'a, T, Kind, S, Lang>) -> Self {
    BrandedErr
  }
}

impl<O, Lang: ?Sized, Set: Clone + 'static> From<UnexpectedEot<O, Lang, Set>> for BrandedErr {
  fn from(_: UnexpectedEot<O, Lang, Set>) -> Self {
    BrandedErr
  }
}

impl<D, S, Lang: ?Sized> From<tokora::error::Unclosed<D, S, Lang>> for BrandedErr {
  fn from(_: tokora::error::Unclosed<D, S, Lang>) -> Self {
    BrandedErr
  }
}

type BrandedCtx<'inp> = FatalContext<'inp, TestLexer<'inp>, BrandedErr, TestLang>;

#[test]
fn bundle_drives_the_leaf_atoms_at_a_branded_lang() {
  let parse = |src| bundled_production(&mut Input::<BrandedCtx<'_>>::new(src, Fatal));
  assert_eq!(parse("a {b}").ok(), Some(3));
  // The opening mark is taken and the closing one never comes.
  assert!(parse("a {b").is_err());
}

fn assert_bundle<'inp, C: Leaves<'inp>>() {}

#[test]
fn bundle_holds_for_the_builtin_contexts() {
  assert_bundle::<Cx<'_, E>>();
  assert_bundle::<BrandedCtx<'_>>();
}

// ── a second tier: the problems of counted lists with separators ──────────────

/// What a list with a count and separators asks, with what [`Leaves`] does: a second dialect.
trait Counted<'inp>:
  Context<
    'inp,
    Lexer = TestLexer<'inp>,
    Error: From<UnexpectedTokenOf<'inp, Self>>
             + From<UnexpectedEndOf<'inp, Self>>
             + From<UnclosedOf<'inp, Self>>
             + From<TooManyOf<'inp, Self>>
             + From<MissingSeparatorOf<'inp, Self>>
             + From<MissingElementOf<'inp, Self>>
             + From<UnexpectedSeparatorOf<'inp, Self, Leading>>
             + From<UnexpectedSeparatorOf<'inp, Self, Trailing>>,
  >
{
}

impl<'inp, C> Counted<'inp> for C where
  C: Context<
      'inp,
      Lexer = TestLexer<'inp>,
      Error: From<UnexpectedTokenOf<'inp, C>>
               + From<UnexpectedEndOf<'inp, C>>
               + From<UnclosedOf<'inp, C>>
               + From<TooManyOf<'inp, C>>
               + From<MissingSeparatorOf<'inp, C>>
               + From<MissingElementOf<'inp, C>>
               + From<UnexpectedSeparatorOf<'inp, C, Leading>>
               + From<UnexpectedSeparatorOf<'inp, C, Trailing>>,
    >
{
}

fn policy_bundled_production<'inp, C>(inp: &mut Input<'inp, C>) -> PResult<'inp, usize, C>
where
  C: Counted<'inp, Lang = (), Alloc = DefaultAlloc>,
{
  let items: std::vec::Vec<_> = ident()
    .separated_by_comma()
    .at_most(2)
    .collect()
    .parse_input(inp)?;
  Ok(items.len())
}

#[test]
fn policy_bundle_drives_at_most() {
  let ok = run(policy_bundled_production::<Cx<'_, E>>, "a, b");
  assert_eq!(ok.ok(), Some(2), "two are within at_most(2)");
  let refused = run(policy_bundled_production::<Cx<'_, E>>, "a, b, c");
  assert!(refused.is_err(), "three are more than at_most(2)");
}

/// The second tier asks all that the first does.
fn assert_policy_bundle<'inp, C: Counted<'inp>>() {
  assert_bundle::<C>();
}

#[test]
fn policy_bundle_holds_for_the_builtin_contexts() {
  assert_policy_bundle::<Cx<'_, E>>();
}
