//! Today's `separator_delivery` tests: each separator that a repetition takes is shown to the
//! container once, in the order of the text, and none to one that does not look.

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
    .collect_with(|_| Ok(Deaf::default()))
    .parse_input(&mut inp)
    .expect("a verbose emitter goes on");
  assert_eq!(rec.elems, vec![1, 2], "the elements are still collected");
  assert!(
    rec.seps.is_empty(),
    "`OBSERVES_SEPARATORS = false` must suppress every delivery; got {:?}",
    rec.seps
  );
}

/// A container that keeps the start of each separator.
#[derive(Debug, Default)]
struct Recording {
  elems: Vec<i64>,
  seps: Vec<usize>,
}

impl Container<i64> for Recording {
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

impl Capacity for Recording {
  type Room = Endless;
}

impl<'inp, C: Context<'inp, Lexer = TestLexer<'inp>>> SeparatorHandler<'inp, C> for Recording {
  const OBSERVES_SEPARATORS: bool = true;

  fn on_separator(&mut self, separator: Spanned<Token, SimpleSpan>) {
    self.seps.push(separator.span.start());
  }
}

impl<'inp, C: Context<'inp, Lexer = TestLexer<'inp>>> DelimiterHandler<'inp, C> for Recording {
  const OBSERVES_DELIMITERS: bool = true;

  fn on_open_delimiter(&mut self, _: Spanned<Token, SimpleSpan>) {}

  fn on_close_delimiter(&mut self, _: Spanned<Token, SimpleSpan>) {}
}

fn parse_num<'inp>(inp: &mut Input<'inp, VerboseCx<'inp>>) -> PResult<'inp, i64, VerboseCx<'inp>> {
  match inp.next()? {
    None => Err(Failure::Error(E)),
    Some(tok) => match tok.into_data() {
      Token::Num(n) => Ok(n),
      _ => Err(Failure::Error(E)),
    },
  }
}

fn decide_num<'inp>(
  ahead: &mut Ahead<'_, 'inp, VerboseCx<'inp>>,
) -> PResult<'inp, Action, VerboseCx<'inp>> {
  Ok(if ahead.next()? == Some(TokenKind::Num) {
    Action::Continue
  } else {
    Action::Stop
  })
}

macro_rules! delivery {
  ($name:ident, $src:literal, $expected:expr, $inp:ident => $build:expr) => {
    #[test]
    fn $name() {
      let mut inp = Input::<VerboseCx<'_>>::new($src, Verbose::new());
      let $inp = &mut inp;
      let rec: Recording = $build.expect("a verbose emitter goes on");
      let expected: Vec<usize> = $expected;
      assert_eq!(
        rec.seps, expected,
        "{}: every separator that is taken is shown once, in the order of the text",
        $src
      );
    }
  };
}

delivery!(happy_sep, "1,2,3", vec![1, 3], inp =>
  try_num.separated_by_comma().collect_with(|_| Ok(Recording::default())).parse_input(inp));

delivery!(happy_sep_delim, "[1,2,3]", vec![2, 4], inp =>
  try_num.separated_by_comma().delimited::<tokora::punct::Bracket>()
    .collect_with(|_| Ok(Recording::default())).parse_input(inp));

delivery!(happy_sep_while, "1,2,3+", vec![1, 3], inp =>
  parse_num.separated_by_comma_while(decide_num)
    .collect_with(|_| Ok(Recording::default())).parse_input(inp));

delivery!(happy_sep_while_delim, "[1,2,3]", vec![2, 4], inp =>
  parse_num.separated_by_comma_while(decide_num).delimited::<tokora::punct::Bracket>()
    .collect_with(|_| Ok(Recording::default())).parse_input(inp));

delivery!(every_position_sep, ",1,,2,", vec![0, 2, 3, 5], inp =>
  try_num.separated_by_comma().collect_with(|_| Ok(Recording::default())).parse_input(inp));

delivery!(every_position_sep_delim, "[,1,,2,]", vec![1, 3, 4, 6], inp =>
  try_num.separated_by_comma().delimited::<tokora::punct::Bracket>()
    .collect_with(|_| Ok(Recording::default())).parse_input(inp));

delivery!(every_position_sep_while, ",1,,2,+", vec![0, 2, 3, 5], inp =>
  parse_num.separated_by_comma_while(decide_num)
    .collect_with(|_| Ok(Recording::default())).parse_input(inp));

delivery!(every_position_sep_while_delim, "[,1,,2,]", vec![1, 3, 4, 6], inp =>
  parse_num.separated_by_comma_while(decide_num).delimited::<tokora::punct::Bracket>()
    .collect_with(|_| Ok(Recording::default())).parse_input(inp));
