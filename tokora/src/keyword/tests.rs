use crate::{ScanLookahead, SimpleSpan, Token as _, token::KeywordToken};

/// A word, by its text.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Token(&'static str);

impl crate::Token<'_> for Token {
  type Kind = &'static str;
  type Error = ();

  const SCAN_LOOKAHEAD: ScanLookahead = ScanLookahead::WithinSpan;

  fn kind(&self) -> &'static str {
    self.0
  }

  fn is_trivia(&self) -> bool {
    false
  }
}

impl KeywordToken<'_> for Token {
  fn keyword(&self) -> Option<&'static str> {
    ["if", "else"].contains(&self.kind()).then_some(self.0)
  }
}

keyword! {
  (If, "IF_KW", "if"),
  (Else, "ELSE_KW", "else"),
}

#[test]
fn lang_defaulted_type_name_compiles() {
  let kw: If<SimpleSpan> = If::new(SimpleSpan::new(0, 2));
  assert_eq!(kw.as_str(), "if");
}

// ── as_str / raw consistency + PartialEq<str> both directions ───────────

#[test]
fn as_str_and_raw_are_consistent() {
  let kw = If::new(SimpleSpan::new(0, 2));
  assert_eq!(kw.as_str(), "if");
  assert_eq!(If::<SimpleSpan>::raw(), "if");
  assert_eq!(kw.as_str(), If::<SimpleSpan>::raw());
}

#[test]
fn partial_eq_str_round_trip() {
  let kw = If::new(SimpleSpan::new(0, 2));
  assert!(kw == *"if");
  assert!(*"if" == kw);
  assert!(kw != *"else");
  assert!(*"else" != kw);
}

// ── UNIT / unit / change_language ───────────────────────────────────────

#[test]
fn unit_is_zero_sized_and_matches_literal() {
  assert_eq!(core::mem::size_of::<If<()>>(), 0);
  let kw = If::<()>::unit();
  assert_eq!(kw.as_str(), "if");
  assert_eq!(If::<()>::UNIT.as_str(), "if");
}

#[test]
fn change_language_preserves_literal() {
  struct LangA;
  struct LangB;
  let kw: If<SimpleSpan, (), LangA> = If::new(SimpleSpan::new(0, 2)).change_language();
  let kw2: If<SimpleSpan, (), LangB> = kw.change_language();
  assert_eq!(kw2.as_str(), "if");
}

// ── Check impl against KeywordToken ─────────────────────────────────────

#[test]
fn check_matches_only_its_own_keyword() {
  use crate::parse::Check;
  let if_kw = If::new(SimpleSpan::new(0, 2));
  assert!(if_kw.check(&Token("if")));
  assert!(!if_kw.check(&Token("else")));
  assert!(!if_kw.check(&Token("other")));
}
