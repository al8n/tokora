//! A language of one's own: marks, pairs and lists in a context whose problems carry it.

use crate::support::*;

/// The language of these problems. It need not be `Sized`, `Clone` or anything else.
struct Mine([u8]);

type MyCx<'inp> = ParserContext<'inp, TestLexer<'inp>, Said, Verbose<Said>, Mine>;

/// Each problem, if it comes from this language, and with it the pair that it is about.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Said(&'static str, String);

macro_rules! said {
  ($($name:literal [$($generics:tt)*] $of:ty, |$e:ident| $detail:expr;)+) => {$(
    impl<$($generics)*> From<$of> for Said {
      fn from($e: $of) -> Self {
        Self($name, $detail)
      }
    }
  )+};
}

said! {
  "lexer" [] (), |_e| String::new();
  "unexpected" ['a, T, K: Clone + std::fmt::Display, S] UnexpectedToken<'a, T, K, S, Mine>,
    |e| e.expected().map(|kind| kind.to_string()).unwrap_or_default();
  "end" [K: Clone + 'static] UnexpectedEot<usize, Mine, K>, |_e| String::new();
  "unclosed" [D] Unclosed<D, SimpleSpan, Mine>, |e| format!("{:?} {}", e.kind(), e.name_ref());
  "too few" [] TooFew<SimpleSpan, Mine>, |e| format!("{} of {}", e.nums(), e.limit());
  "no element" [] MissingSyntax<usize, Mine>, |e| e.offset().to_string();
  "no separator" ['a, K: Clone, At: Position] MissingSeparator<'a, K, usize, At, Mine>,
    |e| e.name().to_string();
  "separator" ['a, T, K: Clone, S, At: Edge] UnexpectedSeparator<'a, T, K, S, At, Mine>,
    |e| e.name().to_string();
}

fn word<'inp>(
  inp: &mut Input<'inp, MyCx<'inp>>,
) -> PResult<'inp, ParseAttempt<&'inp str>, MyCx<'inp>> {
  Ok(match inp.eat(TokenKind::Ident)? {
    Some(span) => ParseAttempt::Accept(inp.text(&span)),
    None => ParseAttempt::Decline,
  })
}

fn said<'inp>(inp: &Input<'inp, MyCx<'inp>>) -> Vec<Said> {
  let all = inp.emitter().diagnostics();
  all.filter_map(|told| told.payload().cloned()).collect()
}

/// A mark that names the language and one that does not are the same mark.
#[test]
fn marks_of_the_language() {
  let mut inp = Input::<MyCx<'_>>::new(", ,", Verbose::new());
  let mine = punct::<Comma<(), (), Mine>, _>().parse_input(&mut inp);
  let plain = punct::<Comma, _>().parse_input(&mut inp);
  let places = (
    mine.map(|mark| *mark.span()),
    plain.map(|mark| *mark.span()),
  );
  assert_eq!(
    places,
    (Ok(SimpleSpan::new(0, 1)), Ok(SimpleSpan::new(2, 3)))
  );
}

#[test]
fn pairs_and_lists_of_the_language() {
  for (src, words, told) in [
    ("[a, b]", 2, vec![]),
    (
      "[a b,",
      2,
      vec![
        Said("no separator", "COMMA".into()),
        Said("unclosed", "Bracket []".into()),
        Said("separator", "COMMA".into()),
      ],
    ),
    (
      "[a;",
      1,
      vec![
        Said("unexpected", "expected ']'".into()),
        Said("too few", "1 of 2".into()),
      ],
    ),
  ] {
    let mut inp = Input::<MyCx<'_>>::new(src, Verbose::new());
    let list = word.separated::<Comma<(), (), Mine>>().at_least(2);
    let list = list
      .delimited::<Bracket<(), (), Mine>>()
      .collect::<Vec<_>>();
    let mut list = list;
    assert_eq!(
      list.parse_input(&mut inp).map(|words| words.len()),
      Ok(words),
      "{src}"
    );
    assert_eq!(said(&inp), told, "{src}");
  }
  // Each pair says which one it is.
  for (src, pair) in [("(a", "Paren ()"), ("{a", "Brace {}"), ("<a", "Angle <>")] {
    let mut inp = Input::<MyCx<'_>>::new(src, Verbose::new());
    let list = || word.repeated();
    let out = match src.as_bytes()[0] {
      b'(' => list().delimited_by_parens().collect().parse_input(&mut inp),
      b'{' => list().delimited_by_braces().collect().parse_input(&mut inp),
      _ => list().delimited_by_angles().collect().parse_input(&mut inp),
    };
    assert_eq!(out, Ok(vec!["a"]));
    assert_eq!(said(&inp), [Said("unclosed", pair.into())]);
  }
}

// ── two languages over one emitter ──

/// Another language over the same tokens.
struct Yours;

/// What a language is called.
trait Tongue {
  const NAME: &'static str;
}

impl Tongue for Mine {
  const NAME: &'static str = "mine";
}

impl Tongue for Yours {
  const NAME: &'static str = "yours";
}

/// An error that two languages share: what was wrong, and in which of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Whose(&'static str, &'static str);

impl From<()> for Whose {
  fn from((): ()) -> Self {
    Self("lexer", "")
  }
}

impl<'a, T, K: Clone, S, L: Tongue + ?Sized> From<UnexpectedToken<'a, T, K, S, L>> for Whose {
  fn from(_: UnexpectedToken<'a, T, K, S, L>) -> Self {
    Self("unexpected", L::NAME)
  }
}

impl<K: Clone + 'static, L: Tongue + ?Sized> From<UnexpectedEot<usize, L, K>> for Whose {
  fn from(_: UnexpectedEot<usize, L, K>) -> Self {
    Self("end", L::NAME)
  }
}

impl<D, S, L: Tongue + ?Sized> From<Unclosed<D, S, L>> for Whose {
  fn from(_: Unclosed<D, S, L>) -> Self {
    Self("unclosed", L::NAME)
  }
}

/// Keeps what it is told, by whomever.
#[derive(Debug, Default)]
struct Log(Vec<Whose>);

impl<'inp> Emitter<'inp, TestLexer<'inp>, Whose> for Log {
  type Mark = usize;

  fn mark(&mut self) -> usize {
    self.0.len()
  }

  fn rewind(&mut self, _: &usize, mark: usize) {
    self.0.truncate(mark);
  }

  fn error(&mut self, _: SimpleSpan, error: Whose) -> Answer<'inp, TestLexer<'inp>, Whose> {
    self.0.push(error);
    Ok(())
  }

  fn lexer_error(&mut self, _: SimpleSpan, (): ()) -> Answer<'inp, TestLexer<'inp>, Whose> {
    self.0.push(Whose::from(()));
    Ok(())
  }
}

/// The context of either.
struct Shared<'inp, L: ?Sized>(std::marker::PhantomData<(&'inp (), fn(&L))>);

impl<'inp, L: ?Sized + 'inp> Context<'inp> for Shared<'inp, L> {
  type Lexer = TestLexer<'inp>;
  type Lang = L;
  type Error = Whose;
  type Emitter = &'inp mut Log;
  type Memory = ();
  type Alloc = DefaultAlloc;
}

/// One grammar, one error and one emitter for two languages: each problem carries the language that
/// it comes from, so the error that is made of it can say so.
#[test]
fn an_emitter_hears_of_two_languages() {
  fn parens<'inp, L: Tongue + ?Sized + 'inp>(src: &'inp str, log: &'inp mut Log) {
    let mut inp = Input::<Shared<'inp, L>>::new(src, log);
    let one = |inp: &mut Input<'inp, Shared<'inp, L>>| Ok(inp.eat(TokenKind::Ident)?.is_some());
    let out = delimited::<Paren, _>(one).parse_input(&mut inp);
    assert!(out.is_ok(), "the emitter goes on");
  }

  let mut log = Log::default();
  parens::<Yours>("(a", &mut log);
  parens::<Yours>("(a ;", &mut log);
  parens::<Mine>("(a", &mut log);
  assert_eq!(
    log.0,
    [
      Whose("unclosed", "yours"),
      Whose("unexpected", "yours"),
      Whose("unclosed", "mine"),
    ]
  );
}
