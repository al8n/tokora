//! Forms of today that the new input lacked, and forms of it that no test used.

use tokora::next::{
  Tokens,
  combinator::{
    repetition::{SeparatorHandler, try_ident_list},
    until_head,
  },
};

use crate::{
  support::*,
  surface_words::{Cx, K, Word, Words},
};

fn input(src: &str) -> Input<'_, Cx<'_>> {
  Input::new(src, Fatal)
}

fn name<'inp>(inp: &mut Input<'inp, Cx<'inp>>) -> PResult<'inp, ParseAttempt<&'inp str>, Cx<'inp>> {
  Ok(ident().try_parse_input(inp)?.map(|name| *name.source_ref()))
}

// ── a checkpoint's place and state ──────────────────────────────────────────

/// Counts the tokens that it has lexed, in its state.
struct Counted;

impl<'inp> tokora::next::Lexer<'inp> for Counted {
  type Offset = usize;
  type Source = str;
  type Token = Word;
  type State = usize;
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    src: &'inp str,
    at: usize,
    count: &mut usize,
    out: &mut tokora::next::Aside<Word, ()>,
    (): &mut (),
  ) -> tokora::next::Scan<K> {
    let scan = crate::surface_words::scan(src.as_bytes(), at, out);
    if matches!(scan, tokora::next::Scan::Token { .. }) {
      *count += 1;
    }
    scan
  }

  fn token(kind: K, _: &'inp str) -> Word {
    Word(kind)
  }
}

#[cfg(feature = "unstable-raw")]
#[test]
fn a_checkpoint_says_where_it_is_and_in_which_state() {
  let mut inp = Input::<FatalContext<'_, Counted, ()>>::new("a b c d", Fatal);
  inp.next().unwrap();
  inp.next().unwrap();
  // A token is looked at: the lexer has gone past what the parse has taken.
  assert_eq!(inp.peek(), Ok(Some(K::Name)));
  assert_eq!((inp.offset(), *inp.state()), (3, 2));

  let point = inp.save();
  assert_eq!((*point.offset(), *point.state()), (3, 2));
  inp.next().unwrap();
  inp.next().unwrap();
  assert_eq!((*point.offset(), *point.state()), (3, 2));
  inp.restore(point);
  assert_eq!((inp.offset(), *inp.state()), (3, 2));
}

// ── the text of what was only lexed ─────────────────────────────────────────

#[test]
fn an_item_of_tokens_has_its_text() {
  let mut tokens = Tokens::<Words>::new("ab, (cd)");
  let mut texts = Vec::new();
  while let Some(item) = tokens.next() {
    texts.push(tokens.text(&item.span));
  }
  assert_eq!(texts, ["ab", ",", "(", "cd", ")"]);
}

// ── a parser that can only try, used and kept ───────────────────────────────

/// Takes a comma if there is one, and counts them.
struct Commas(usize);

impl<'inp> TryParseInput<'inp, Cx<'inp>> for Commas {
  type Output = ();

  fn try_parse_input(
    &mut self,
    inp: &mut Input<'inp, Cx<'inp>>,
  ) -> PResult<'inp, ParseAttempt<()>, Cx<'inp>> {
    Ok(match inp.eat(K::Comma)? {
      Some(_) => {
        self.0 += 1;
        ParseAttempt::Accept(())
      }
      None => ParseAttempt::Decline,
    })
  }
}

#[test]
fn a_parser_that_can_only_try_is_used_and_kept() {
  let mut inp = input(",,,a,,");
  let mut commas = Commas(0);
  let some = commas
    .try_by_ref()
    .repeated()
    .collect::<Vec<_>>()
    .parse_input(&mut inp)
    .unwrap();
  assert_eq!(some.len(), 3);
  assert_eq!(name(&mut inp), Ok(ParseAttempt::Accept("a")));
  commas
    .try_by_ref()
    .repeated()
    .collect::<Vec<_>>()
    .parse_input(&mut inp)
    .unwrap();
  assert_eq!(commas.0, 5);
}

// ── a separator that is only read ───────────────────────────────────────────

/// Counts the separators, and wants no copy of one.
#[derive(Default)]
struct Places {
  names: usize,
  commas: Vec<usize>,
}

impl<'inp> Container<Ident<&'inp str>> for Places {
  fn push(&mut self, item: Ident<&'inp str>) -> Result<(), Ident<&'inp str>> {
    let _ = item;
    self.names += 1;
    Ok(())
  }

  fn first(&self) -> Option<&Ident<&'inp str>> {
    None
  }

  fn last(&self) -> Option<&Ident<&'inp str>> {
    None
  }

  fn len(&self) -> usize {
    self.names
  }

  fn max_capacity(&self) -> usize {
    usize::MAX
  }
}

impl Capacity for Places {
  type Room = Endless;
}

impl<'inp> SeparatorHandler<'inp, Cx<'inp>> for Places {
  const OBSERVES_SEPARATORS: bool = true;

  fn on_separator(&mut self, _: Spanned<Word, SimpleSpan>) {
    panic!("a copy was made");
  }

  fn observe_separator(&mut self, separator: Spanned<&Word, &SimpleSpan>) {
    assert_eq!(separator.data, &Word(K::Comma));
    self.commas.push(separator.span.start());
  }
}

impl<'inp> tokora::next::combinator::repetition::DelimiterHandler<'inp, Cx<'inp>> for Places {
  const OBSERVES_DELIMITERS: bool = false;

  fn on_open_delimiter(&mut self, _: Spanned<Word, SimpleSpan>) {}

  fn on_close_delimiter(&mut self, _: Spanned<Word, SimpleSpan>) {}
}

#[test]
fn a_handler_may_read_a_separator_without_a_copy() {
  let mut inp = input("a, b, c");
  let places = ident()
    .separated_by_comma()
    .collect_with(|_| Ok(Places::default()))
    .parse_input(&mut inp)
    .unwrap();
  assert_eq!((places.names, places.commas), (3, vec![1, 4]));

  // The same into one that stays the caller's.
  let mut inp = input("a, b");
  let (mut list, mut places) = (ident().separated_by_comma(), Places::default());
  let _ = list
    .collect_into(&mut places)
    .parse_input(&mut inp)
    .unwrap();
  assert_eq!((places.names, places.commas), (2, vec![1]));
}

// ── what a built repetition was built from ──────────────────────────────────

#[test]
fn a_built_repetition_says_its_bounds_and_gives_its_parser() {
  let unbounded = Commas(7).repeated();
  assert_eq!((unbounded.minimum(), unbounded.maximum()), (0, None));
  assert_eq!(unbounded.parser().0, 7);

  let least = Commas(0).repeated().at_least(2);
  assert_eq!((least.minimum(), least.maximum()), (2, None));
  let most = Commas(0).repeated().at_most(3);
  assert_eq!((most.minimum(), most.maximum()), (0, Some(3)));
  let both = Commas(0).repeated().at_least(1).at_most(4);
  assert_eq!((both.minimum(), both.maximum()), (1, Some(4)));

  let mut collected = Commas(1).repeated().bounded(2, 5).collect::<Vec<()>>();
  assert_eq!(collected.repetition().minimum(), 2);
  assert_eq!(collected.repetition().maximum(), Some(5));
  collected.repetition_mut().parser_mut().0 = 9;
  assert_eq!(collected.repetition().parser().0, 9);
  assert_eq!(unbounded.into_parser().0, 7);
}

// ── what a look-ahead spent ─────────────────────────────────────────────────

fn take_names<'inp, C>(inp: &mut Input<'inp, C>, n: usize) -> usize
where
  C: Context<'inp, Lexer = Words, Error = ()>,
{
  (0..n).filter(|_| matches!(inp.next(), Ok(Some(_)))).count()
}

/// What a look-ahead scanned stays in the memory. It is the parse's as soon as the parse comes to it,
/// so without the looks the parse has always spent what it would have spent without looking.
#[test]
fn what_a_look_ahead_scanned_is_counted_apart() {
  let mut inp = input("a b c d e f");
  assert_eq!(take_names(&mut inp, 1), 1);
  inp.look_ahead(|inp| {
    assert_eq!(take_names(inp, 3), 3);
    // It is counted when the look-ahead ends.
    assert_eq!(inp.look_ahead_spent(), 0);
  });
  assert_eq!((inp.spent(), inp.look_ahead_spent()), (4, 3));

  assert_eq!(take_names(&mut inp, 2), 2);
  assert_eq!((inp.spent(), inp.look_ahead_spent()), (4, 1));
  assert_eq!(take_names(&mut inp, 1), 1);
  assert_eq!((inp.spent(), inp.look_ahead_spent()), (4, 0));
  assert_eq!(take_names(&mut inp, 1), 1);
  assert_eq!((inp.spent(), inp.look_ahead_spent()), (5, 0));
}

/// With no memory the parse scans again what was looked at, and pays for it itself: the difference
/// is what the same reads spend with no look-ahead.
#[test]
fn with_no_memory_the_difference_is_what_the_reads_spend_alone() {
  type Forgetful<'a> = ParserContext<'a, Words, (), Fatal, (), DefaultAlloc, ()>;
  let mut alone = Input::<Forgetful<'_>>::new("a b c d", Fatal);
  take_names(&mut alone, 4);

  let mut inp = Input::<Forgetful<'_>>::new("a b c d", Fatal);
  inp.look_ahead(|inp| take_names(inp, 3));
  take_names(&mut inp, 4);
  assert_eq!(inp.look_ahead_spent(), 3);
  assert_eq!(inp.spent() - inp.look_ahead_spent(), alone.spent());
}

#[test]
fn a_look_ahead_is_counted_once_and_no_rollback_takes_it_back() {
  let mut inp = input("a b c d e f g h");
  inp.look_ahead(|inp| {
    take_names(inp, 2);
    inp.look_ahead(|inp| take_names(inp, 3));
    // The outer one goes on, and counts for the inner one, too.
    assert_eq!(inp.look_ahead_spent(), 0);
    take_names(inp, 1);
  });
  // Five items were scanned, each once.
  assert_eq!((inp.spent(), inp.look_ahead_spent()), (5, 5));

  let declined = inp.attempt(|inp| {
    inp.look_ahead(|inp| take_names(inp, 7));
    None::<()>
  });
  assert_eq!(declined, None);
  // The second look finds five of its seven in the memory.
  assert_eq!((inp.spent(), inp.look_ahead_spent()), (7, 7));
}

// ── a span with the blanks around it ────────────────────────────────────────

#[test]
fn a_span_takes_in_the_blanks_around_a_construct() {
  fn word<'inp>(inp: &mut Input<'inp, Cx<'inp>>) -> PResult<'inp, &'inp str, Cx<'inp>> {
    Ok(*ident().parse_input(inp)?.source_ref())
  }
  let src = "a   bb   c  ";
  let mut inp = input(src);
  word(&mut inp).unwrap();
  let padded = word.spanned_padded().parse_input(&mut inp).unwrap();
  assert_eq!((padded.data, inp.text(&padded.span)), ("bb", "   bb   "));
  // The blanks in front are what the last one left, and those behind run to the end of the
  // source.
  let last = word.spanned_padded().parse_input(&mut inp).unwrap();
  assert_eq!((last.data, inp.text(&last.span)), ("c", "   c  "));

  // Beside the span of the construct alone.
  let mut inp = input(src);
  word(&mut inp).unwrap();
  let own = word.spanned().parse_input(&mut inp).unwrap();
  assert_eq!(inp.text(&own.span), "bb");

  // A parser that declines has no span, and nothing is looked at for one.
  let mut inp = input("a ,");
  word(&mut inp).unwrap();
  let comma = name.spanned_padded().try_parse_input(&mut inp).unwrap();
  assert_eq!(comma, ParseAttempt::Decline);
}

// ── forms that nothing used ─────────────────────────────────────────────────

#[test]
fn try_expect_is_takes_what_a_check_accepts() {
  struct IsName;
  impl tokora::parse::Check<Word, bool> for IsName {
    fn check(&self, word: &Word) -> bool {
      word.0 == K::Name
    }
  }
  let mut inp = input("a ,");
  assert_eq!(
    inp.try_expect_is(IsName).map(|t| t.map(|t| t.data)),
    Ok(Some(Word(K::Name)))
  );
  assert_eq!(inp.try_expect_is(IsName).map(|t| t.is_some()), Ok(false));
  assert_eq!(inp.peek(), Ok(Some(K::Comma)));
}

#[test]
fn a_list_of_identifiers_is_one_value() {
  let mut inp = input("a, b, c)");
  let list = try_ident_list::<Comma, _, Vec<_>>()
    .try_parse_input(&mut inp)
    .unwrap();
  let ParseAttempt::Accept(list) = list else {
    panic!("three names");
  };
  let names: Vec<_> = list
    .identifiers_slice()
    .iter()
    .map(|name| *name.source_ref())
    .collect();
  assert_eq!(names, ["a", "b", "c"]);
  assert_eq!(list.span(), SimpleSpan::new(0, 7));
  assert_eq!(inp.peek(), Ok(Some(K::Close)));
}

#[test]
fn a_look_at_the_next_token_says_until_where_to_go_on() {
  fn word<'inp>(inp: &mut Input<'inp, Cx<'inp>>) -> PResult<'inp, &'inp str, Cx<'inp>> {
    Ok(*ident().parse_input(inp)?.source_ref())
  }
  let mut inp = input("a b c) d");
  let names = word
    .repeated_while(until_head(|token: &Word| token.0 == K::Close))
    .collect::<Vec<_>>()
    .parse_input(&mut inp)
    .unwrap();
  assert_eq!(names, ["a", "b", "c"]);
  assert_eq!(inp.peek(), Ok(Some(K::Close)));
}

#[test]
fn the_attempt_macro_hands_a_decline_on() {
  fn pair<'inp>(
    inp: &mut Input<'inp, Cx<'inp>>,
  ) -> PResult<'inp, ParseAttempt<(&'inp str, &'inp str)>, Cx<'inp>> {
    let first = tokora::attempt!(name.try_parse_input(inp));
    let second = tokora::attempt!(name.try_parse_input(inp));
    Ok(ParseAttempt::Accept((first, second)))
  }
  assert_eq!(
    pair(&mut input("a b")),
    Ok(ParseAttempt::Accept(("a", "b")))
  );
  assert_eq!(pair(&mut input("a ,")), Ok(ParseAttempt::Decline));
  assert_eq!(pair(&mut input(",")), Ok(ParseAttempt::Decline));
}

// ── a method for each separator ─────────────────────────────────────────────

/// A lexer over tokens of one byte each, whose kind is the byte: a digit is `d`.
mod signs {
  use core::fmt;

  use tokora::{ScanLookahead, Token, next::Aside, next::Scan, punct::*};

  #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
  pub struct Sign(pub u8);

  impl fmt::Display for Sign {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
      write!(f, "{}", self.0 as char)
    }
  }

  impl Token<'_> for Sign {
    type Kind = Sign;
    type Error = ();

    const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::Unbounded;

    fn kind(&self) -> Sign {
      *self
    }

    fn is_trivia(&self) -> bool {
      false
    }
  }

  macro_rules! signs {
    ($($mark:ident $byte:literal)+) => {$(
      impl From<$mark> for Sign {
        fn from(_: $mark) -> Self {
          Sign($byte)
        }
      }
    )+};
  }

  // A mark of two bytes is told by one byte here, one of its own.
  signs! {
    Comma b',' Semicolon b';' Dot b'.' Colon b':' Pipe b'|' Ampersand b'&' Hyphen b'-'
    Underscore b'_' DoubleColon b'D' Arrow b'>' FatArrow b'F' Tilde b'~' Slash b'/'
    Backslash b'\\' Percent b'%' Dollar b'$' Hash b'#' At b'@'
  }

  pub struct Signs;

  impl<'inp> tokora::next::Lexer<'inp> for Signs {
    type Offset = usize;
    type Source = str;
    type Token = Sign;
    type State = ();
    type Scratch = ();
    type Span = tokora::SimpleSpan;

    fn scan(
      src: &'inp str,
      at: usize,
      (): &mut (),
      _: &mut Aside<Sign, ()>,
      (): &mut (),
    ) -> Scan<Sign> {
      match src.as_bytes().get(at) {
        Some(&byte) => Scan::Token {
          kind: Sign(if byte.is_ascii_digit() { b'd' } else { byte }),
          start: at,
          end: at + 1,
        },
        None => Scan::End { at },
      }
    }

    fn token(kind: Sign, _: &'inp str) -> Sign {
      kind
    }
  }
}

/// Each method, over `d`, its separator, `d`, and a mark at the end where the `_while` form stops.
macro_rules! by_each {
  ($($text:literal $mark:ident $name:ident $name_while:ident;)+) => {
    #[test]
    fn a_method_for_each_separator_separates_by_it() {
      type Cx<'a> = FatalContext<'a, signs::Signs, ()>;
      fn digit<'inp>(
        inp: &mut Input<'inp, Cx<'inp>>,
      ) -> PResult<'inp, ParseAttempt<signs::Sign>, Cx<'inp>> {
        try_expect(|t: &signs::Sign| t.0 == b'd').try_parse_input(inp)
      }
      fn element<'inp>(
        inp: &mut Input<'inp, Cx<'inp>>,
      ) -> PResult<'inp, signs::Sign, Cx<'inp>> {
        expect(|t: &signs::Sign| match t.0 {
          b'd' => Ok(()),
          _ => Err(Expected::one(signs::Sign(b'd'))),
        })
        .parse_input(inp)
      }
      $(
        let src = concat!("1", $text, "2");
        let mut inp = Input::<Cx<'_>>::new(src, Fatal);
        let both = digit
          .$name()
          .collect::<Vec<_>>()
          .parse_input(&mut inp)
          .unwrap();
        assert_eq!((both.len(), inp.offset()), (2, 3), "{}", src);

        let mut inp = Input::<Cx<'_>>::new(src, Fatal);
        let both = element
          .$name_while(while_head(|t: &signs::Sign| t.0 != b'!'))
          .collect::<Vec<_>>()
          .parse_input(&mut inp)
          .unwrap();
        assert_eq!((both.len(), inp.offset()), (2, 3), "{}", src);

        let mut inp = Input::<Cx<'_>>::new(src, Fatal);
        let both = element
          .separated_while::<tokora::punct::$mark, _>(while_head(|t: &signs::Sign| t.0 != b'!'))
          .collect::<Vec<_>>()
          .parse_input(&mut inp)
          .unwrap();
        assert_eq!((both.len(), inp.offset()), (2, 3), "{}", src);
      )+
    }
  };
}

by_each! {
  "," Comma separated_by_comma separated_by_comma_while;
  ";" Semicolon separated_by_semicolon separated_by_semicolon_while;
  "." Dot separated_by_dot separated_by_dot_while;
  ":" Colon separated_by_colon separated_by_colon_while;
  "|" Pipe separated_by_pipe separated_by_pipe_while;
  "&" Ampersand separated_by_ampersand separated_by_ampersand_while;
  "-" Hyphen separated_by_hyphen separated_by_hyphen_while;
  "_" Underscore separated_by_underscore separated_by_underscore_while;
  "D" DoubleColon separated_by_double_colon separated_by_double_colon_while;
  ">" Arrow separated_by_arrow separated_by_arrow_while;
  "F" FatArrow separated_by_fat_arrow separated_by_fat_arrow_while;
  "~" Tilde separated_by_tilde separated_by_tilde_while;
  "/" Slash separated_by_slash separated_by_slash_while;
  "\\" Backslash separated_by_backslash separated_by_backslash_while;
  "%" Percent separated_by_percent separated_by_percent_while;
  "$" Dollar separated_by_dollar separated_by_dollar_while;
  "#" Hash separated_by_hash separated_by_hash_while;
  "@" At separated_by_at separated_by_at_while;
}
