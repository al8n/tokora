//! The test of today's `separator_delivery` whose name the next layer did not have yet.

use tokora::next::combinator::repetition::{DelimiterHandler, SeparatorHandler};

use crate::support::*;

/// A container that says it does not look at separators.
#[derive(Debug, Default)]
struct Deaf {
  elems: Vec<i64>,
  seps: Vec<usize>,
}

impl Container<i64> for Deaf {
  fn push(&mut self, item: i64) -> Result<(), i64> {
    self.elems.push(item);
    Ok(())
  }

  fn first(&self) -> Option<&i64> {
    self.elems.first()
  }

  fn last(&self) -> Option<&i64> {
    self.elems.last()
  }

  fn len(&self) -> usize {
    self.elems.len()
  }

  fn max_capacity(&self) -> usize {
    usize::MAX
  }
}

impl Capacity for Deaf {
  type Room = Endless;
}

impl<'inp, C: Context<'inp, Lexer = TestLexer<'inp>>> SeparatorHandler<'inp, C> for Deaf {
  const OBSERVES_SEPARATORS: bool = false;

  fn on_separator(&mut self, separator: Spanned<Token, SimpleSpan>) {
    self.seps.push(separator.span.start());
  }
}

impl<'inp, C: Context<'inp, Lexer = TestLexer<'inp>>> DelimiterHandler<'inp, C> for Deaf {
  const OBSERVES_DELIMITERS: bool = false;

  fn on_open_delimiter(&mut self, _: Spanned<Token, SimpleSpan>) {}

  fn on_close_delimiter(&mut self, _: Spanned<Token, SimpleSpan>) {}
}

type VerboseCx<'inp> = ParserContext<'inp, TestLexer<'inp>, E, Verbose<E>>;

fn try_num<'inp>(
  inp: &mut Input<'inp, VerboseCx<'inp>>,
) -> PResult<'inp, ParseAttempt<i64>, VerboseCx<'inp>> {
  inp
    .try_expect(|t| matches!(t.data(), Token::Num(_)))
    .map(|opt| match opt {
      None => ParseAttempt::Decline,
      Some(tok) => ParseAttempt::Accept(match tok.into_data() {
        Token::Num(n) => n,
        _ => unreachable!(),
      }),
    })
}

#[test]
fn opting_out_suppresses_delivery() {
  let mut inp = Input::<VerboseCx<'_>>::new(",1,,2,", Verbose::new());
  let rec = try_num
    .separated_by_comma()
    .collect_with(|_| Deaf::default())
    .parse_input(&mut inp)
    .expect("a verbose emitter goes on");
  assert_eq!(rec.elems, vec![1, 2], "the elements are still collected");
  assert!(
    rec.seps.is_empty(),
    "`OBSERVES_SEPARATORS = false` must suppress every delivery; got {:?}",
    rec.seps
  );
}
