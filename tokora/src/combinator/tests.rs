//! What no test of the old layer asks. Those that do were moved: `tests/parsers/`.

use core::cell::Cell;
use std::{alloc::Global, format, string::String, vec::Vec};

use super::*;
use crate::{
  ScanLookahead, SimpleSpan, Token,
  alloc::few::Few,
  context::{FatalContext, ParserContext},
  emitter::{Fatal, Verbose},
  failure::Halt,
  input::Balance,
  input::Limits,
  lexer::{Aside, Lexer, Scan},
  parse::{Branch, ParseChoice},
  span::Spanned,
  token::{IdentifierToken, KeywordToken},
  types::Ident,
  utils::Expected,
};

/// Words, numbers, `(` and `)`, `;`, and `~`, which stands for three tokens without a width.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum K {
  Word,
  Number,
  Open,
  Close,
  Semi,
  Dedent,
}

impl core::fmt::Display for K {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    write!(f, "{self:?}")
  }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Tok<'a>(K, &'a str);

#[derive(Debug, Clone, PartialEq, Eq)]
struct Bad;

impl<'a> Token<'a> for Tok<'a> {
  type Kind = K;
  type Error = Bad;

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

  fn kind(&self) -> K {
    self.0
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

impl<'a> IdentifierToken<'a> for Tok<'a> {
  fn is_identifier(&self) -> bool {
    self.0 == K::Word
  }
}

impl<'a> KeywordToken<'a> for Tok<'a> {
  fn keyword(&self) -> Option<&'static str> {
    ["let", "in"].into_iter().find(|word| *word == self.1)
  }
}

struct Lex;

impl<'inp> Lexer<'inp> for Lex {
  type Offset = usize;
  type Source = str;
  type Token = Tok<'inp>;
  /// Dedents that are still to come.
  type State = u8;
  type Scratch = ();
  type Span = SimpleSpan;

  fn scan(
    src: &'inp str,
    mut at: usize,
    dedents: &mut u8,
    out: &mut Aside<Tok<'inp>, Bad>,
    (): &mut (),
  ) -> Scan<K> {
    let bytes = src.as_bytes();
    while *dedents == 0 && bytes.get(at) == Some(&b' ') {
      at += 1;
    }
    let one = |kind, len| Scan::Token {
      kind,
      start: at,
      end: at + len,
    };
    if *dedents != 0 {
      *dedents -= 1;
      return one(K::Dedent, 0);
    }
    let run = |of: fn(&u8) -> bool| bytes[at..].iter().take_while(|byte| of(byte)).count();
    match bytes.get(at) {
      None => Scan::End { at },
      Some(b'a'..=b'z') => one(K::Word, run(u8::is_ascii_lowercase)),
      Some(b'0'..=b'9') => one(K::Number, run(u8::is_ascii_digit)),
      Some(b'(') => one(K::Open, 1),
      Some(b')') => one(K::Close, 1),
      Some(b';') => one(K::Semi, 1),
      Some(b'~') => {
        *dedents = 3;
        one(K::Semi, 1)
      }
      Some(_) => out.error(Bad, at, at + 1),
    }
  }

  fn token(kind: K, text: &'inp str) -> Tok<'inp> {
    Tok(kind, text)
  }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Wrong(String);

impl From<Bad> for Wrong {
  fn from(_: Bad) -> Self {
    Self("lexer".into())
  }
}

impl<'a, S> From<crate::error::UnexpectedToken<'_, Tok<'a>, K, S>> for Wrong {
  fn from(token: crate::error::UnexpectedToken<'_, Tok<'a>, K, S>) -> Self {
    let found = token.found().map(|token| token.1);
    Self(format!(
      "{found:?} for {:?}",
      token.expected().map(|kinds| format!("{kinds}"))
    ))
  }
}

impl From<crate::error::UnexpectedEot<usize, (), K>> for Wrong {
  fn from(end: crate::error::UnexpectedEot<usize, (), K>) -> Self {
    Self(format!("end at {}", end.offset()))
  }
}

impl<D, S> From<crate::error::Unclosed<D, S>> for Wrong {
  fn from(_: crate::error::Unclosed<D, S>) -> Self {
    Self("unclosed".into())
  }
}

type Cx<'a> = FatalContext<'a, Lex, Wrong>;
type In<'a> = Input<'a, Cx<'a>>;
type Out<'a, T> = PResult<'a, T, Cx<'a>>;

fn input(src: &str) -> In<'_> {
  Input::new(src, Fatal)
}

fn wrong<T>(text: &str) -> Out<'_, T> {
  Err(Failure::Error(Wrong(text.into())))
}

/// Tokens without a width are tokens: a loop over them goes on until they end, and a loop over an
/// element that takes nothing runs it once.
#[test]
fn a_loop_goes_on_while_tokens_are_taken() {
  let mut inp = input("a ~ b");
  assert_eq!(inp.skip_while(|token| token.data.0 != K::Dedent), Ok(2));
  let count = |n: usize, _: SimpleSpan| n + 1;
  let mut dedents = just::<K, Cx<'_>>(K::Dedent).fold(|| 0, count);
  assert_eq!(dedents.parse_input(&mut inp), Ok(3));
  assert_eq!(dedents.parse_input(&mut inp), Ok(0));

  let mut inp = input("~ b");
  drop(inp.next());
  let mut nothing = (|_: &mut In<'_>| Ok(ParseAttempt::Accept(()))).fold(|| 0, |n, ()| n + 1);
  assert_eq!(
    nothing.parse_input(&mut inp),
    Ok(1),
    "at a token without a width"
  );
  assert_eq!(inp.skip_while(|token| token.data.0 == K::Dedent), Ok(3));
  assert_eq!(nothing.parse_input(&mut inp), Ok(1), "at another one");
  // One that looks further, and one that takes and goes back, took nothing.
  let mut looks = (|inp: &mut In<'_>| {
    let _ = inp.kinds::<2>()?;
    inp.look_ahead(|inp| inp.next())?;
    Ok(ParseAttempt::Accept(()))
  })
  .fold(|| 0, |n, ()| n + 1);
  assert_eq!(looks.parse_input(&mut inp), Ok(1));
  // One that only changes the lexer's state took nothing either.
  let mut mode = (|inp: &mut In<'_>| {
    let state = *inp.state();
    inp.set_state(state);
    Ok(ParseAttempt::Accept(()))
  })
  .fold(|| 0, |n, ()| n + 1);
  assert_eq!(mode.parse_input(&mut input("a")), Ok(1));
  let mut inp = input("~");
  drop(inp.next());
  assert_eq!(mode.parse_input(&mut inp), Ok(1));
}

/// The two last dedents are taken in one step: the offset stays, and the count is another one.
#[test]
fn an_element_may_take_several_tokens_without_a_width() {
  let mut inp = input("~~");
  drop(inp.next());
  let mut two = (|inp: &mut In<'_>| {
    Ok(match (inp.eat(K::Dedent)?, inp.eat(K::Dedent)?) {
      (Some(_), _) => ParseAttempt::Accept(()),
      _ => ParseAttempt::Decline,
    })
  })
  .fold(|| 0, |n, ()| n + 1);
  assert_eq!(two.parse_input(&mut inp), Ok(2), "two, and the third alone");
}

/// Recovery is from errors. A stop passes through each of its forms.
#[test]
fn no_recovery_from_a_stop() {
  let limits = Limits {
    items: 1,
    ..Limits::DEFAULT
  };
  let stop = Err(Failure::Halt(Halt::Budget { at: 1, limit: 1 }));
  let two = |inp: &mut In<'static>| -> Out<'static, usize> {
    inp.next()?;
    inp.next()?;
    Ok(2)
  };
  let new = || In::with("a b c", 0, Fatal, limits);
  assert_eq!(two.recover(|_, _| Ok(0)).parse_input(&mut new()), stop);
  assert_eq!(
    two.inplace_recover(|_, _, _| Ok(0)).parse_input(&mut new()),
    stop
  );
  let neutral = |_: &K| Balance::<()>::Neutral;
  assert_eq!(
    two
      .skip_then_retry(neutral, |_| true)
      .parse_input(&mut new()),
    stop
  );
}

#[test]
fn a_recovery_stands_where_it_says() {
  fn pair<'a>(inp: &mut In<'a>) -> Out<'a, usize> {
    inp.expect(K::Word)?;
    inp.expect(K::Number)?;
    Ok(2)
  }
  let mut inp = input("a b 1");
  let from_the_start = pair.recover(|inp, error| {
    assert_eq!((inp.offset(), error.0.contains("Number")), (0, true));
    Ok(0)
  });
  let mut from_the_start = from_the_start;
  assert_eq!(from_the_start.parse_input(&mut inp), Ok(0));
  let mut from_there = pair.inplace_recover(|inp, start, _| {
    assert_eq!((start, inp.offset()), (0, 1));
    Ok(1)
  });
  assert_eq!(from_there.parse_input(&mut inp), Ok(1));
  assert_eq!(pair.parse_input(&mut inp), Ok(2), "`b 1` is left");
}

/// `skip_then_retry` tries at each place that it finds, and the last error is its own.
#[test]
fn a_retry_goes_from_place_to_place() {
  let item = |inp: &mut In<'static>| inp.expect(K::Number);
  let pairs = |kind: &K| match kind {
    K::Open => Balance::Open(()),
    K::Close => Balance::Close(()),
    _ => Balance::Neutral,
  };
  let at_semi = |token: Spanned<&Tok<'_>, &SimpleSpan>| matches!(token.data.0, K::Semi | K::Number);
  let mut retry = item.skip_then_retry(pairs, at_semi);
  let mut inp = input("a ( 1 ) ; b 7");
  assert_eq!(
    retry.parse_input(&mut inp),
    Ok(SimpleSpan::new(12, 13)),
    "the one in brackets is none"
  );
  let mut inp = input("a ; b ;");
  assert_eq!(
    retry.parse_input(&mut inp),
    wrong("Some(\";\") for Some(\"expected 'Number'\")")
  );
  let mut inp = input("a b");
  assert_eq!(
    retry.parse_input(&mut inp),
    wrong("Some(\"a\") for Some(\"expected 'Number'\")")
  );
}

/// What a place opens where a try has failed is open: the next try is not made inside of it. The token of
/// that place is part of what was passed over.
#[test]
fn a_retry_is_not_made_inside_of_what_has_failed() {
  type C<'a> = ParserContext<'a, Lex, Wrong, Verbose<Wrong>>;
  let item = |inp: &mut Input<'static, C<'static>>| {
    let open = inp.expect(K::Open)?;
    inp.expect(K::Number)?;
    inp.expect(K::Close)?;
    Ok(open.start())
  };
  let pairs = |kind: &K| match kind {
    K::Open => Balance::Open(()),
    K::Close => Balance::Close(()),
    _ => Balance::Neutral,
  };
  let at_open = |token: Spanned<&Tok<'_>, &SimpleSpan>| token.data.0 == K::Open;
  let mut inp = Input::<C<'_>>::new("( ( 1 ) ) ( 2 )", Verbose::new());
  let found = item.skip_then_retry(pairs, at_open).parse_input(&mut inp);
  assert_eq!(found, Ok(10));
  let skipped: Vec<_> = inp.emitter().skipped().collect();
  assert_eq!(skipped, [(&SimpleSpan::new(0, 9), 5)]);
}

/// A try that fails at the place where the parser began is not made twice, and does not end the search.
#[test]
fn a_retry_goes_on_from_where_the_parser_began() {
  let item = |inp: &mut In<'static>| {
    inp.expect(K::Semi)?;
    inp.expect(K::Number)
  };
  let neutral = |_: &K| Balance::<()>::Neutral;
  let at_semi = |token: Spanned<&Tok<'_>, &SimpleSpan>| token.data.0 == K::Semi;
  let mut retry = item.skip_then_retry(neutral, at_semi);
  // The first `;` is where the parser began, and two places may stand side by side.
  for (src, at) in [("; a ; 7", 6), ("; ; 7", 4), ("a ; ; ; 7", 8)] {
    let found = retry.parse_input(&mut input(src));
    assert_eq!(found, Ok(SimpleSpan::new(at, at + 1)), "{src}");
  }
  let mut inp = input("; ; a");
  let last = wrong("Some(\"a\") for Some(\"expected 'Number'\")");
  assert_eq!(retry.parse_input(&mut inp), last);
}

/// A parser that gets to the end of the text from each place, and fails there: what its tries read
/// grows as the text does, and no faster. Once enough was passed over, a place is tried again.
#[test]
fn what_retries_read_is_bounded_by_what_they_pass_over() {
  let neutral = |_: &K| Balance::<()>::Neutral;
  let at_semi = |token: Spanned<&Tok<'_>, &SimpleSpan>| token.data.0 == K::Semi;
  // From a `;` to the next `)`, or to the end. A number behind that is what it wants.
  fn late<'a>(inp: &mut In<'a>, read: &Cell<u64>) -> Out<'a, SimpleSpan> {
    inp.expect(K::Semi)?;
    while !inp.at(K::Close)? && inp.next()?.is_some() {
      read.set(read.get() + 1);
    }
    inp.expect(K::Close)?;
    inp.expect(K::Number)
  }
  let reads = |text: &str| {
    let read = Cell::new(0_u64);
    let mut retry = (|inp: &mut In<'_>| late(inp, &read)).skip_then_retry(neutral, at_semi);
    let found = retry.parse_input(&mut input(text)).is_ok();
    (found, read.get())
  };
  // The same, and it only looks.
  let looks = |text: &str| {
    let read = Cell::new(0_u64);
    let looks = |inp: &mut In<'_>| {
      inp.expect(K::Semi)?;
      let mut ahead = inp.ahead();
      while ahead.next()?.is_some() {
        read.set(read.get() + 1);
      }
      inp.expect(K::Number)
    };
    let found = { looks }.skip_then_retry(neutral, at_semi);
    let found = { found }.parse_input(&mut input(text)).is_ok();
    (found, read.get())
  };
  // Miri reads two short ones: 60 places are enough for some that are not tried.
  let texts: &[u64] = if cfg!(miri) {
    &[10, 60]
  } else {
    &[10, 1_000, 2_000, 4_000]
  };
  for &places in texts {
    let tokens = 2 * places + 1;
    // The last try may begin just in time, and reads up to the end.
    let most = RETRY_READS_PER_TOKEN * tokens + RETRY_READS_AT_FIRST + tokens;
    let text = "; a ".repeat(places as usize);
    // The first try, where the parser began, is one of them.
    for text in [format!("a {text}"), text] {
      for (found, read) in [reads(&text), looks(&text)] {
        assert!(!found);
        assert!(read <= most, "{places} places: {read} read, {most} allowed");
        if places == 10 {
          assert!(read >= places * places, "so few are all tried");
        }
      }
    }
  }
  if cfg!(miri) {
    return;
  }
  // One try reads far, and what it has read is passed over then: the next place is tried.
  let far = "a ".repeat(3 * RETRY_READS_AT_FIRST as usize);
  assert!(reads(&format!("a ; {far} ) ; ) 7")).0);
}

/// What counts as read is an item, each time that somebody reads it: one that a look has given back, too,
/// and one that was there before the look only once. The end of the source is none.
#[test]
fn what_a_try_has_read_is_counted_in_items() {
  let neutral = |_: &K| Balance::<()>::Neutral;
  let at_number = |token: Spanned<&Tok<'_>, &SimpleSpan>| token.data.0 == K::Number;
  let looks = |times: u64| {
    let one = move |inp: &mut In<'static>| {
      if inp.eat(K::Word)?.is_some() {
        for _ in 0..times {
          inp.look_ahead(|inp| inp.peek().is_ok());
        }
        return inp.expect(K::Semi);
      }
      inp.expect(K::Number)
    };
    { one }
      .skip_then_retry(neutral, at_number)
      .parse_input(&mut input("a 7"))
      .is_ok()
  };
  // One that was passed over pays for eight. The first try reads the word, and the number so many times and
  // once more.
  let most = RETRY_READS_AT_FIRST + RETRY_READS_PER_TOKEN;
  assert!(looks(most - 3));
  assert!(!looks(most - 2));

  // To look for one more than there are reads no more.
  const N: usize = RETRY_READS_AT_FIRST as usize + 7;
  let text = format!("a 7 {}", "b ".repeat(N - 2));
  let far = |inp: &mut In<'_>| {
    if !inp.at(K::Number)? {
      assert!(inp.kinds::<{ N + 1 }>()?[N].is_none());
    }
    inp.expect(K::Number)
  };
  assert!(
    { far }
      .skip_then_retry(neutral, at_number)
      .parse_input(&mut input(&text))
      .is_ok()
  );
}

#[test]
fn names_and_words() {
  let mut name = ident_except::<_, Cx<'_>>(&["let", "in"]);
  let at = |start, end, text| Ident::new(SimpleSpan::new(start, end), text);
  assert_eq!(name.parse_input(&mut input(" abc")), Ok(at(1, 4, "abc")));
  assert_eq!(
    name.parse_input(&mut input("let")),
    wrong("Some(\"let\") for None")
  );
  assert_eq!(name.parse_input(&mut input("")), wrong("end at 0"));
  let mut inp = input("let");
  assert_eq!(name.try_parse_input(&mut inp), Ok(ParseAttempt::Decline));
  assert_eq!(inp.offset(), 0);
  assert_eq!(ident::<Cx<'_>>().parse_input(&mut inp), Ok(at(0, 3, "let")));

  let mut inp = input("in let x");
  assert_eq!(
    keyword_exact::<str, Cx<'_>>("let").try_parse_input(&mut inp),
    Ok(ParseAttempt::Decline)
  );
  let word = keyword::<Cx<'_>>()
    .parse_input(&mut inp)
    .expect("a keyword");
  assert_eq!(
    (word.span(), word.source_ref().1),
    (SimpleSpan::new(0, 2), "in")
  );
  assert!(
    keyword_exact::<str, Cx<'_>>("let")
      .parse_input(&mut inp)
      .is_ok()
  );
  assert_eq!(
    keyword::<Cx<'_>>().parse_input(&mut inp).map(drop),
    wrong("Some(\"x\") for None")
  );
}

/// Which parsers of one token leave a wrong one where it stands, for whoever recovers.
#[test]
fn a_wrong_token_stays() {
  /// Where the input stands behind `parser` over the wrong token that `src` begins with.
  fn left_at<'a, P: ParseInput<'a, Cx<'a>>>(mut parser: P, src: &'a str) -> usize {
    let mut inp = input(src);
    assert!(parser.parse_input(&mut inp).is_err(), "{src}");
    let at = inp.offset();
    // All of it is there, the text that it is made of included.
    let first = inp.next().map(|token| token.map(|token| token.data.1));
    assert!(at != 0 || first == Ok(Some(&src[..1])), "{first:?}");
    at
  }
  assert_eq!(left_at(just(K::Semi), "a b"), 0);
  assert_eq!(left_at(ident(), "1 b"), 0);
  assert_eq!(left_at(ident_except::<&str, _>(&["x"]), "x b"), 0);
  assert_eq!(left_at(ident_except::<&str, _>(&["x"]), "1 b"), 0);
  assert_eq!(left_at(keyword(), "x b"), 0);
  assert_eq!(left_at(keyword_exact("let"), "x b"), 0);
  let number = |token: &Tok<'_>| match token.0 {
    K::Number => Ok(()),
    _ => Err(Expected::one(K::Number)),
  };
  assert_eq!(left_at(expect(number), "x b"), 1, "this one takes it");
}

#[test]
fn a_selection_takes_the_token_that_picked_it() {
  fn value<'a>(inp: &mut In<'a>) -> Out<'a, (char, &'a str)> {
    crate::select!(inp, {
      K::Word => (_, Tok(K::Word, text)) => ('w', text),
      K::Number => (_, Tok(K::Number, text)) => ('n', text),
      K::Semi => (_, Tok(K::Open, _)) => ('?', ""),
    })
  }
  let mut inp = input("a 12 ( ;");
  assert_eq!(value(&mut inp), Ok(('w', "a")));
  assert_eq!(value(&mut inp), Ok(('n', "12")));
  let table = "expected one of: 'Word', 'Number', 'Semi'";
  let missed = value(&mut inp);
  assert!(
    format!("{missed:?}").contains("Some(\\\"(\\\")"),
    "{missed:?}, {table}"
  );
  assert_eq!(
    inp.eat(K::Open),
    Ok(Some(SimpleSpan::new(5, 6))),
    "a kind that is not in it stays"
  );
  let no_arm = value(&mut inp);
  assert!(
    format!("{no_arm:?}").contains("Some(\\\";\\\")"),
    "{no_arm:?}"
  );
  assert_eq!(
    inp.eat(K::Semi),
    Ok(Some(SimpleSpan::new(7, 8))),
    "one that no arm is for stays"
  );
  assert_eq!(value(&mut inp), wrong("end at 8"));

  fn attempt<'a>(inp: &mut In<'a>) -> Out<'a, ParseAttempt<&'a str>> {
    crate::try_select!(inp, { K::Word => (_, Tok(K::Word, text)) => text })
  }
  let mut inp = input("a 1");
  assert_eq!(attempt(&mut inp), Ok(ParseAttempt::Accept("a")));
  assert_eq!(attempt(&mut inp), Ok(ParseAttempt::Decline));

  // A kind that is in the table, and a pattern that is not met.
  fn one<'a>(inp: &mut In<'a>) -> Out<'a, ParseAttempt<&'a str>> {
    crate::try_select!(inp, { K::Number => (_, Tok(K::Number, "1")) => "one" })
  }
  let mut inp = input("1 2");
  assert_eq!(one(&mut inp), Ok(ParseAttempt::Accept("one")));
  assert_eq!(one(&mut inp), Ok(ParseAttempt::Decline));
  assert_eq!(inp.eat(K::Number), Ok(Some(SimpleSpan::new(2, 3))));

  // An arm is for its own kind, however much its pattern would take.
  fn own<'a>(inp: &mut In<'a>) -> Out<'a, ParseAttempt<u8>> {
    crate::try_select!(inp, {
      K::Number => (_, Tok(_, "1")) => 1,
      K::Word => (_, _) => 2,
    })
  }
  let mut inp = input("1 2 a");
  assert_eq!(own(&mut inp), Ok(ParseAttempt::Accept(1)));
  assert_eq!(own(&mut inp), Ok(ParseAttempt::Decline));
  assert_eq!(inp.eat(K::Number), Ok(Some(SimpleSpan::new(2, 3))));
  assert_eq!(own(&mut inp), Ok(ParseAttempt::Accept(2)));
}

/// A label holds for what is told inside of it, and ends on every way out.
#[test]
fn a_label_ends_with_its_parser() {
  type V<'a> = ParserContext<'a, Lex, Wrong, Verbose<Wrong>>;
  fn tell<'a>(inp: &mut Input<'a, V<'a>>, text: &str) -> PResult<'a, (), V<'a>> {
    let at = inp.here()?;
    inp.emit(SimpleSpan::new(at, at), Wrong(text.into()))?;
    inp.next().map(drop)
  }
  fn inner<'a>(inp: &mut Input<'a, V<'a>>) -> PResult<'a, (), V<'a>> {
    tell(inp, "in both")
  }
  fn body<'a>(inp: &mut Input<'a, V<'a>>) -> PResult<'a, (), V<'a>> {
    tell(inp, "in one")?;
    inner.labelled("inner").parse_input(inp)?;
    Err(Failure::Error(Wrong("out".into())))
  }
  let mut inp = Input::<V<'_>>::new("a b c d", Verbose::new());
  let mut outer = labelled("outer", body);
  assert!(outer.parse_input(&mut inp).is_err());
  assert_eq!(tell(&mut inp, "in none"), Ok(()));
  let labels: Vec<_> = inp
    .emitter()
    .diagnostics()
    .map(|told| told.labels())
    .collect();
  assert_eq!(labels, [&["outer"][..], &["outer", "inner"], &[]]);
}

/// A tree that holds itself: each step into it needs memory, and the parse stops without.
#[test]
fn a_box_stops_the_parse_when_there_is_no_memory() {
  enum Tree<'a> {
    Word(&'a str),
    Within(std::boxed::Box<Tree<'a>, Few<'a>>),
  }
  type InFew<'a> = ParserContext<'a, Lex, Wrong, Fatal, (), Few<'a>, ()>;
  fn open<'a>(inp: &mut Input<'a, InFew<'a>>) -> PResult<'a, ParseAttempt<()>, InFew<'a>> {
    let mark = inp.eat(K::Open)?;
    Ok(mark.map_or(ParseAttempt::Decline, |_| ParseAttempt::Accept(())))
  }
  fn tree<'a>(inp: &mut Input<'a, InFew<'a>>) -> PResult<'a, Tree<'a>, InFew<'a>> {
    if let ParseAttempt::Accept(inner) = open.accepted().boxed().try_parse_input(inp)? {
      assert_eq!(*inner, (), "a box without a size takes no memory");
      let inner = tree.boxed().parse_input(inp)?;
      inp.expect(K::Close)?;
      return Ok(Tree::Within(inner));
    }
    let word = inp.expect(K::Word)?;
    Ok(Tree::Word(inp.text(&word)))
  }
  fn depth(tree: &Tree<'_>) -> usize {
    match tree {
      Tree::Word(word) => word.len(),
      Tree::Within(inner) => 10 + depth(inner),
    }
  }
  let pieces = Cell::new(0);
  for left in 0..4 {
    pieces.set(left);
    let mut inp = Input::<InFew<'_>>::new_in("(((ab)))", Fatal, Few(&pieces));
    let out = tree(&mut inp).map(|tree| depth(&tree));
    if left == 3 {
      assert_eq!(out, Ok(32));
    } else {
      // The innermost box is the first one that is asked for.
      let at = 5 + left;
      assert_eq!(out, Err(Failure::Halt(Halt::Memory { at })));
      assert_eq!(
        inp.next().map(drop),
        Err(Failure::Halt(Halt::Memory { at }))
      );
    }
  }

  // One box elsewhere.
  pieces.set(0);
  let mut inp = Input::<InFew<'_>>::new_in("a b", Fatal, Few(&pieces));
  let elsewhere = just(K::Word).boxed_in(Global).parse_input(&mut inp);
  assert_eq!(elsewhere.map(|span| *span), Ok(SimpleSpan::new(0, 1)));
}

/// A list that finds no memory stops the parse there: when it grows, or when it asks for room before
/// its first element.
#[test]
fn a_list_stops_the_parse_when_there_is_no_memory() {
  type InFew<'a> = ParserContext<'a, Lex, Wrong, Verbose<Wrong>, (), Few<'a>, ()>;
  type List<'a> = Vec<usize, Few<'a>>;
  fn word<'a>(inp: &mut Input<'a, InFew<'a>>) -> PResult<'a, ParseAttempt<usize>, InFew<'a>> {
    Ok(inp.eat(K::Word)?.map(|span| span.start()).into())
  }
  let text = "a b c d e f g h i j k l";
  let pieces = Cell::new(0);
  let input = |left| {
    pieces.set(left);
    Input::<InFew<'_>>::new_in(text, Verbose::new(), Few(&pieces))
  };
  // Two pieces are room for eight. The ninth word is taken, and finds no place.
  let full = Err(Failure::Halt(Halt::memory(17)));
  let mut inp = input(2);
  let mut kept = Vec::new_in(Few(&pieces));
  let out = word
    .repeated()
    .collect_into(&mut kept)
    .parse_input(&mut inp);
  assert_eq!(out.map(drop), full);
  assert_eq!(kept, [0, 2, 4, 6, 8, 10, 12, 14]);
  assert_eq!(inp.next().map(drop), full);
  assert_eq!(inp.emitter().errors().count(), 0);
  let list = word
    .repeated()
    .collect::<List<'_>>()
    .parse_input(&mut input(2));
  assert_eq!(list.map(drop), full);

  let mut roomy = word
    .repeated()
    .collect_with(|inp| inp.list_with_capacity(12));
  let mut inp = input(0);
  let none = Err(Failure::Halt(Halt::memory(0)));
  assert_eq!(
    roomy.parse_input(&mut inp).map(|list: List<'_>| drop(list)),
    none
  );
  assert_eq!(inp.next().map(drop), none);
  let list: List<'_> = roomy
    .parse_input(&mut input(1))
    .expect("one piece is enough");
  assert_eq!((list.len(), pieces.get()), (12, 0));
}

/// A callback sees from the first token that its parser took to the last, and may tell something.
#[test]
fn a_callback_sees_the_place() {
  type V<'a> = ParserContext<'a, Lex, Wrong, Verbose<Wrong>>;
  let mut inp = Input::<V<'_>>::new("  a 1  b", Verbose::new());
  let mut pair = just::<_, V<'_>>(K::Word)
    .then(just(K::Number))
    .and_then_with(|_, mut state| {
      let (span, text) = (state.span(), state.text());
      state.emit(span, Wrong(text.into()))?;
      Ok(state.span())
    });
  assert_eq!(pair.parse_input(&mut inp), Ok(SimpleSpan::new(2, 5)));
  let told: Vec<_> = inp.emitter().errors().collect();
  assert_eq!(told, [(&SimpleSpan::new(2, 5), &Wrong("a 1".into()))]);
  let mut fatal = input("a 1");
  let mut told = just(K::Word).map_with(|_, mut state: ParseState<'_, '_, Cx<'_>>| {
    let span = state.span();
    state.emit(span, Wrong("no".into()))
  });
  assert_eq!(
    told.parse_input(&mut fatal),
    Ok(Err(Wrong("no".into()).into()))
  );
}

/// The first of several that a look ahead picks, by as many tokens as that takes.
#[test]
fn a_choice_looks_as_far_as_it_takes() {
  let mut statement = (
    just::<_, Cx<'_>>(K::Word).map(|_| "a call"),
    just::<_, Cx<'_>>(K::Word).map(|_| "a name"),
  )
    .peek_then_try_choice(|ahead| {
      Ok(match (ahead.next()?, ahead.next()?) {
        (Some(K::Word), Some(K::Open)) => Some(Branch::B0),
        (Some(K::Word), _) => Some(Branch::B1),
        _ => None,
      })
    });
  for (src, out) in [
    ("f(", ParseAttempt::Accept("a call")),
    ("f", ParseAttempt::Accept("a name")),
    ("1", ParseAttempt::Decline),
  ] {
    assert_eq!(statement.try_parse_input(&mut input(src)), Ok(out), "{src}");
  }
}

/// What a wrong closing mark costs an emitter that goes on: the token stays, and the mark is empty.
#[test]
fn a_pair_without_its_closing_mark_goes_on() {
  type V<'a> = ParserContext<'a, Lex, Wrong, Verbose<Wrong>>;
  struct Round;
  impl<'a> crate::punct::Punct<'a, Tok<'a>> for (Round, K) {
    type At<S, Lang: ?Sized> = S;
    fn name() -> crate::utils::CowStr {
      crate::utils::CowStr::from_static("(")
    }
    fn kind() -> K {
      K::Open
    }
    fn at<S, Lang: ?Sized>(span: S) -> S {
      span
    }
  }
  impl<'a> crate::punct::Punct<'a, Tok<'a>> for Round {
    type At<S, Lang: ?Sized> = S;
    fn name() -> crate::utils::CowStr {
      crate::utils::CowStr::from_static(")")
    }
    fn kind() -> K {
      K::Close
    }
    fn at<S, Lang: ?Sized>(span: S) -> S {
      span
    }
  }
  impl<'a> crate::punct::Pair<'a, Tok<'a>> for Round {
    type Open = (Round, K);
    type Close = Round;
    const KIND: crate::delimiter::DelimiterKind = crate::delimiter::DelimiterKind::Custom("round");
    fn name() -> crate::utils::CowStr {
      crate::utils::CowStr::from_static("()")
    }
  }
  for (src, errors) in [("(a ;", 1), ("(a", 1), ("(a)", 0)] {
    let mut inp = Input::<V<'_>>::new(src, Verbose::new());
    let out = delimited::<Round, _>(just(K::Word)).parse_input(&mut inp);
    let out = out.expect("the emitter goes on");
    let end = if errors == 0 { 3 } else { 2 };
    assert_eq!(
      (out.span(), out.close()),
      (SimpleSpan::new(0, end), SimpleSpan::new(2, end)),
      "{src}"
    );
    assert_eq!(inp.emitter().errors().count(), errors);
    let whole = inp.since(0);
    assert_eq!(whole, out.span(), "what encloses it ends where it ends");
  }
}

/// A parser can be cloned and copied where all that it holds can. What it only names, a context, a
/// language, an output, need not be. The types are read out of the source, so that none is forgotten.
#[cfg(all(feature = "std", feature = "pratt", not(miri)))]
#[test]
fn every_parser_is_copied_where_what_it_holds_is() {
  use crate::pratt::{
    self, Checked, Flat, FlatFold, Fresh, Kept, NoCst, Pratt, PrattTable, PrattTableLHS,
    PrattTableRHS, WithCstKind, WithCstKinds,
  };
  use crate::repetition::{
    AtLeast, AtMost, Bounded, Collect, Declines, FromAlloc, FromContext, IdentLists, MadeBy,
    Repetition, Unbounded, While,
  };

  /// It is named, and never held.
  struct No;
  type Y = u8;

  fn name<T: ?Sized>() -> &'static str {
    let path = core::any::type_name::<T>();
    let path = path.split('<').next().unwrap_or(path);
    path.rsplit("::").next().unwrap_or(path)
  }
  fn copied<T: Copy>() -> &'static str {
    name::<T>()
  }

  let copied = [
    copied::<Accepted<Y>>(),
    copied::<AndThen<Y, Y>>(),
    copied::<AndThenWith<Y, Y>>(),
    copied::<Any<No>>(),
    copied::<AnyName<No>>(),
    copied::<AsLong<Y, Y>>(),
    copied::<AtLeast>(),
    copied::<AtMost>(),
    copied::<Between<No, Y>>(),
    copied::<Bounded>(),
    copied::<Boxed<Y>>(),
    copied::<BoxedIn<Y, Y>>(),
    copied::<Collect<Y, No, Y>>(),
    copied::<Declines>(),
    copied::<DispatchOnKind<Y, Y>>(),
    copied::<Empty<No>>(),
    copied::<Expect<Y, No>>(),
    copied::<Fail<Y, No, No>>(),
    copied::<FailWith<Y, No, No>>(),
    copied::<Fold<Y, Y, Y>>(),
    copied::<FromAlloc<Y>>(),
    copied::<FromContext>(),
    copied::<FusedDispatchOnKind<Y, Y>>(),
    copied::<IdentLists<No, No, No>>(),
    copied::<Ignored<Y>>(),
    copied::<IgnoreThen<Y, Y>>(),
    copied::<InPadding<Y>>(),
    copied::<InPlace<Y>>(),
    copied::<InplaceRecover<Y, Y>>(),
    copied::<InSpan<Y>>(),
    copied::<InText<Y>>(),
    copied::<Just<Y, No>>(),
    copied::<Labelled<Y>>(),
    copied::<MadeBy<Y>>(),
    copied::<Map<Y, Y>>(),
    copied::<MapWith<Y, Y>>(),
    copied::<Mark<No, No>>(),
    copied::<Name<'_, No, No>>(),
    copied::<Node<Y>>(),
    copied::<NodeAt<Y>>(),
    copied::<NodeOpt<Y>>(),
    copied::<Opt<Y>>(),
    copied::<Padded<Y>>(),
    copied::<PaddedLeft<Y>>(),
    copied::<PaddedRight<Y>>(),
    copied::<PeekThen<Y, Y>>(),
    copied::<PeekThenChoice<Y, Y>>(),
    copied::<Recover<Y, Y>>(),
    copied::<Repetition<Y, No, Y, No, No, Y, No>>(),
    copied::<ReservedWord<No, No>>(),
    copied::<RFold<Y, Y, Y>>(),
    copied::<SkipThenRetry<Y, Y, Y>>(),
    copied::<Then<Y, Y>>(),
    copied::<ThenIgnore<Y, Y>>(),
    copied::<ThenValue<Y, Y>>(),
    copied::<Todo<No, No>>(),
    copied::<TryFold<Y, Y, Y>>(),
    copied::<TryFoldWith<Y, Y, Y>>(),
    copied::<Unbounded>(),
    copied::<Until<Y>>(),
    copied::<UntilHead<Y>>(),
    copied::<Unwrapped<Y>>(),
    copied::<Validate<Y, Y>>(),
    copied::<ValidateWith<Y, Y>>(),
    copied::<While<Y>>(),
    copied::<WhileHead<Y>>(),
    copied::<WhileKind<Y>>(),
    copied::<Word<'_, No, No>>(),
    // Expressions.
    copied::<pratt::Bare>(),
    copied::<Checked<Y, No, Y>>(),
    copied::<Flat<No, No, Y, Y, Y>>(),
    copied::<FlatFold<No, Y, Y, Y, Y, Y>>(),
    copied::<Fresh<Y>>(),
    copied::<Kept<Y>>(),
    copied::<NoCst>(),
    copied::<pratt::Open>(),
    copied::<Pratt<Y, Y, Y, Y, Y, Y, Y>>(),
    copied::<PrattTable<No, No>>(),
    copied::<PrattTableLHS<No, No, Y>>(),
    copied::<PrattTableRHS<No, No>>(),
    copied::<WithCstKind>(),
    copied::<WithCstKinds<Y>>(),
  ];
  // They hold a borrow that nobody shares.
  let lent = ["ByRef", "CollectInto"];
  // The state of one parse, the words of the machine under an expression, and names of which there is
  // no value.
  let others = [
    "BareRun",
    "CheckedRun",
    "PrattStack",
    "PrattResolver",
    "PrattFrame",
    "PrattPrefixReduction",
    "PrattInfixReduction",
    "PrattPostfixReduction",
    "PrattRefused",
    "Precedenced",
    "Called",
    "By",
    "Within",
  ];

  fn files(dir: &std::path::Path, all: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("the source is there") {
      let path = entry.expect("a readable entry").path();
      if path.is_dir() {
        files(&path, all);
      } else {
        all.push(path);
      }
    }
  }
  let next = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
  let mut all = Vec::new();
  files(&next.join("combinator"), &mut all);
  files(&next.join("pratt"), &mut all);
  let mut found = 0;
  for file in all.iter().filter(|file| !file.ends_with("tests.rs")) {
    for line in std::fs::read_to_string(file).expect("readable").lines() {
      let Some(rest) = line.strip_prefix("pub struct ") else {
        continue;
      };
      let end = rest.find(|c: char| !c.is_alphanumeric());
      let name = &rest[..end.unwrap_or(rest.len())];
      found += 1;
      assert!(
        copied.contains(&name) || lent.contains(&name) || others.contains(&name),
        "{name}, in {}: is it copied where what it holds is?",
        file.display()
      );
    }
  }
  assert!(found >= copied.len(), "{found} types were found");
}

/// A span asks for no token. A parser that takes none stands at a place, also where the parse is stopped,
/// and who reads there hears of the stop as if nobody had looked before.
#[test]
fn a_place_is_there_where_nothing_can_be_read() {
  fn nothing<'a>(_: &mut In<'a>) -> Out<'a, ()> {
    Ok(())
  }
  type Place = for<'a> fn(&mut In<'a>) -> Out<'a, SimpleSpan>;
  let places: [Place; 8] = [
    |inp| nothing.spanned().map(|it| it.span).parse_input(inp),
    |inp| nothing.located().map(|it| it.span()).parse_input(inp),
    |inp| nothing.map_with(|(), at| at.span()).parse_input(inp),
    |inp| {
      nothing
        .and_then_with(|(), at| Ok(at.span()))
        .parse_input(inp)
    },
    |inp| {
      let mut place = None;
      let mut look = nothing.validate_with(|(), at| {
        place = Some(at.span());
        Ok(())
      });
      look.parse_input(inp)?;
      Ok(place.expect("it was asked"))
    },
    |inp| Ok(inp.spanning(|_| Ok(()))?.span),
    |inp| {
      let mut place = None;
      let mut mends = (|_: &mut In<'_>| wrong("here")).inplace_recover(
        |_: &mut In<'_>, start: usize, _: Wrong| {
          place = Some(start);
          Ok(())
        },
      );
      mends.parse_input(inp)?;
      let place = place.expect("it was asked");
      Ok(SimpleSpan::new(place, place))
    },
    |inp| {
      let text = nothing
        .sliced()
        .map(|it| it.slice().len())
        .parse_input(inp)?;
      let at = inp.offset();
      Ok(SimpleSpan::new(at, at + text))
    },
  ];
  let more = Limits::DEFAULT.with_is_final(false);
  let one = Limits::DEFAULT.with_items(1);
  let incomplete = |at| Failure::Halt(Halt::incomplete(at));
  // A text, its limits, how much of it is taken, and the stop behind that.
  let cases: [(&str, Limits, usize, Failure<Wrong>); 3] = [
    ("a", more, 0, incomplete(0)),
    ("a b", more, 1, incomplete(1)),
    ("a b", one, 1, Failure::Halt(Halt::budget(1, 1))),
  ];
  for (text, limits, at, stop) in cases {
    for (which, place) in places.iter().enumerate() {
      let name = format!("place {which} in {text:?}");
      let mut inp = In::with(text, 0, Fatal, limits);
      if at != 0 {
        assert!(inp.next().expect("the first is there").is_some());
      }
      for _ in 0..2 {
        assert_eq!(place(&mut inp), Ok(SimpleSpan::new(at, at)), "{name}");
      }
      assert_eq!(inp.peek(), Err(stop.clone()), "{name}");
      assert_eq!(inp.peek(), Err(stop.clone()), "{name}: it stays");
    }
  }
  // An error is no stop: it is given there, once, and the parse goes on behind it.
  for (which, place) in places.iter().enumerate() {
    let mut inp = input("? b");
    assert_eq!(place(&mut inp), wrong("lexer"), "place {which}");
    assert_eq!(inp.peek(), Ok(Some(K::Word)), "place {which}");
  }
}

/// A branch that goes back loses no error that was in front of it, and none turns into a stop that
/// nobody raised.
#[test]
fn an_error_in_front_of_a_branch_is_not_lost_with_a_place() {
  fn item<'a>(inp: &mut In<'a>) -> Out<'a, Option<K>> {
    // It is handed the error of the lexer, and makes nothing of it.
    let _ = inp.attempt(|inp| inp.next().ok()?.map(drop));
    Ok(inp.next()?.map(|token| token.data.0))
  }
  assert_eq!(item(&mut input("? a")), wrong("lexer"));
  let mut spanned = item.spanned().map(|it| it.data);
  assert_eq!(spanned.parse_input(&mut input("? a")), wrong("lexer"));
  // Behind a stop the same.
  let more = Limits::DEFAULT.with_is_final(false);
  let stop = Err(Failure::Halt(Halt::incomplete(0)));
  assert_eq!(item(&mut In::with("a", 0, Fatal, more)), stop);
  let mut inp = In::with("a", 0, Fatal, more);
  assert_eq!(spanned.parse_input(&mut inp), stop);
}

/// A parser that looks into a token itself tells what it finds there as the lexer would.
#[test]
fn an_error_of_the_lexers_is_told_by_a_parser() {
  #[derive(Default)]
  struct Apart {
    by_lexer: Vec<SimpleSpan>,
    ends: bool,
  }
  impl crate::Emitter<'_, Lex, Wrong> for Apart {
    type Mark = usize;
    fn mark(&mut self) -> usize {
      self.by_lexer.len()
    }
    fn rewind(&mut self, _: &usize, mark: usize) {
      self.by_lexer.truncate(mark);
    }
    fn error(&mut self, _: SimpleSpan, _: Wrong) -> crate::Answer<Wrong> {
      panic!("it is no error of the grammar")
    }
    fn lexer_error(&mut self, span: SimpleSpan, _: Bad) -> crate::Answer<Wrong> {
      self.by_lexer.push(span);
      if self.ends {
        return Err(crate::Ending::Stopped(7));
      }
      Ok(())
    }
  }
  type A<'a> = ParserContext<'a, Lex, Wrong, Apart>;
  fn odd<'a>(inp: &mut Input<'a, A<'a>>) -> PResult<'a, (), A<'a>> {
    let word = inp.take();
    let end = *word.end_ref();
    let last = SimpleSpan::new(end - 1, end);
    inp.parse_state(end).lexer_error(last, Bad)
  }

  let mut inp = Input::<A<'_>>::new("abc d", Apart::default());
  assert_eq!(inp.peek(), Ok(Some(K::Word)));
  assert_eq!(odd(&mut inp), Ok(()));
  assert_eq!(inp.emitter().by_lexer, [SimpleSpan::new(2, 3)]);
  // Its stop is one, as after every other thing that is told.
  inp.emitter_mut().ends = true;
  assert_eq!(inp.peek(), Ok(Some(K::Word)));
  let stop = Failure::Halt(Halt::stopped(5, 7));
  assert_eq!(odd(&mut inp), Err(stop.clone()));
  assert_eq!(inp.lexer_error(SimpleSpan::new(0, 1), Bad), Err(stop));
  assert_eq!(
    inp.emitter().by_lexer.len(),
    2,
    "a stopped parse tells nothing"
  );
}
