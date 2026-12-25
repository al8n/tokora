//! Today's `dialect_anchor` tests over the next layer: a dialect states its lexer's equalities once,
//! as bounds of its own trait over [`Context`], and each production asks for that trait alone.
//! Today's `Dialect` anchor is that trait: the context names the language and the lexer.

use tokora::{next::Lexer, punct::Brace};

use crate::support::*;

struct TestLang;

#[derive(Debug)]
struct DialectErr;

impl From<()> for DialectErr {
  fn from(_: ()) -> Self {
    DialectErr
  }
}

impl<'a, T, Kind: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, Kind, S, Lang>>
  for DialectErr
{
  fn from(_: UnexpectedToken<'a, T, Kind, S, Lang>) -> Self {
    DialectErr
  }
}

impl<O, Lang: ?Sized, Set: Clone + 'static> From<UnexpectedEot<O, Lang, Set>> for DialectErr {
  fn from(_: UnexpectedEot<O, Lang, Set>) -> Self {
    DialectErr
  }
}

impl<D, S, Lang: ?Sized> From<tokora::error::Unclosed<D, S, Lang>> for DialectErr {
  fn from(_: tokora::error::Unclosed<D, S, Lang>) -> Self {
    DialectErr
  }
}

/// All that a production of the dialect asks, in one place.
trait PinnedDialect<'inp>:
  Context<
    'inp,
    Lang = TestLang,
    Error = DialectErr,
    Lexer: Lexer<'inp, Span = SimpleSpan, Offset = usize, Token: IdentifierToken<'inp>>,
  >
{
}

impl<'inp, C> PinnedDialect<'inp> for C where
  C: Context<
      'inp,
      Lang = TestLang,
      Error = DialectErr,
      Lexer: Lexer<'inp, Span = SimpleSpan, Offset = usize, Token: IdentifierToken<'inp>>,
    >
{
}

type DialectIdent<'inp, C> =
  Ident<tokora::next::SliceOf<'inp, <C as Context<'inp>>::Lexer>, SimpleSpan, TestLang>;

/// Two lines: an offset is a `usize`, and a span is a [`SimpleSpan`].
fn spanned_ident<'inp, C: PinnedDialect<'inp>>(
  inp: &mut Input<'inp, C>,
) -> PResult<'inp, (DialectIdent<'inp, C>, SimpleSpan), C>
where
  tokora::next::SliceOf<'inp, C::Lexer>: Clone,
{
  let start: usize = inp.offset();
  let ident = ident().parse_input(inp)?;
  let end: usize = inp.offset();
  Ok((ident, SimpleSpan::new(start, end)))
}

fn braced_ident<'inp, C: PinnedDialect<'inp>>(
  inp: &mut Input<'inp, C>,
) -> PResult<'inp, DialectIdent<'inp, C>, C>
where
  Brace: Pair<'inp, <C::Lexer as Lexer<'inp>>::Token>,
{
  ident()
    .delimited::<Brace>()
    .parse_input(inp)
    .map(|delimited| delimited.into_data())
}

type Ctx<'inp> = FatalContext<'inp, TestLexer<'inp>, DialectErr, TestLang>;

#[test]
fn the_anchor_drives_a_two_line_production() {
  let drive = |src| {
    let mut inp = Input::<Ctx<'_>>::new(src, Fatal);
    spanned_ident(&mut inp).map(|(_, span)| span)
  };

  let span = drive("name").expect("a name");
  assert_eq!((span.start(), span.end()), (0, 4));
  assert!(drive("").is_err());
}

#[test]
fn the_anchor_drives_the_delimited_production() {
  let drive = |src| {
    let mut inp = Input::<Ctx<'_>>::new(src, Fatal);
    braced_ident(&mut inp).map(|_| TokenKind::Ident)
  };

  assert_eq!(drive("{name}").expect("a braced name"), TokenKind::Ident);
  // The closing mark never arrives.
  assert!(drive("{name").is_err());
}

/// A second context over the same lexer and language is a dialect, too: the trait asks nothing
/// that a second one would have to say again.
type AliasCtx<'inp> =
  ParserContext<'inp, TestLexer<'inp>, DialectErr, Verbose<DialectErr>, TestLang>;

fn assert_pinned<'inp, C: PinnedDialect<'inp>>() {}

#[test]
fn both_dialects_satisfy_the_pinned_subtrait() {
  assert_pinned::<Ctx<'_>>();
  assert_pinned::<AliasCtx<'_>>();
}
