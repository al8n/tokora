use std::string::{String, ToString};

use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Own(String);

impl From<&str> for Own {
  fn from(text: &str) -> Self {
    Self(text.into())
  }
}

impl From<Halt> for Own {
  fn from(halt: Halt) -> Self {
    Self(halt.to_string())
  }
}

impl fmt::Display for Own {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(&self.0)
  }
}

impl core::error::Error for Own {}

#[test]
fn a_grammar_s_error_becomes_one_by_itself() {
  fn number(text: &str) -> Result<u8, Failure<Own>> {
    let value: u32 = text.parse().map_err(|_| Own("no number".into()))?;
    u8::try_from(value).map_err(|_| Failure::new("too large"))
  }
  assert_eq!(number("7"), Ok(7));
  assert_eq!(number("x"), Err(Failure::Error(Own("no number".into()))));
  assert_eq!(number("300"), Err(Failure::Error(Own("too large".into()))));
}

#[test]
fn an_error_and_a_stop_stay_apart() {
  let stop: Failure<Own> = Failure::Halt(Halt::Depth { at: 3, limit: 128 });
  let error: Failure<Own> = Own("e".into()).into();
  assert_eq!(stop.halt(), Some(&Halt::Depth { at: 3, limit: 128 }));
  assert_eq!(error.halt(), None);
  assert_eq!(stop.clone().error(), None);
  assert_eq!(error.clone().error(), Some(Own("e".into())));
  assert_eq!(
    stop.clone().map(|own| own.0.len()),
    Failure::Halt(Halt::Depth { at: 3, limit: 128 })
  );
  assert_eq!(error.clone().map(|own| own.0.len()), Failure::Error(1));
  assert_eq!(error.into_error(), Own("e".into()));
  assert_eq!(
    stop.into_error(),
    Own("the text is nested too deeply at 3 (the limit is 128)".into())
  );
}

#[test]
fn each_stop_says_what_and_where() {
  let all = [
    Halt::Budget { at: 1, limit: 10 },
    Halt::Depth { at: 2, limit: 20 },
    Halt::Incomplete { at: 3 },
    Halt::Lexer { at: 4 },
    Halt::Stuck { at: 5 },
    Halt::Stopped { at: 6, reason: 9 },
    Halt::Operators { at: 7, limit: 70 },
    Halt::Bytes { at: 8, limit: 80 },
  ];
  for (i, halt) in all.into_iter().enumerate() {
    assert_eq!(*halt.at(), i + 1);
    assert_eq!(halt.is_incomplete(), i == 2);
    let mut end = std::format!(" at {}", i + 1);
    if let Some(limit) = halt.limit() {
      end += &std::format!(" (the limit is {limit})");
    }
    if let Some(reason) = halt.reason() {
      end += &std::format!(" (reason {reason})");
    }
    assert!(halt.to_string().ends_with(&end), "{halt}");
    let fail: Failure<Own> = Failure::Halt(halt);
    assert_eq!(fail.to_string(), halt.to_string());
    assert!(core::error::Error::source(&fail).is_none());
  }
  let error: Failure<Own> = Failure::Error(Own("e".into()));
  assert_eq!(error.to_string(), "e");
}

/// Each parser's answer has room for a stop.
#[cfg(target_pointer_width = "64")]
#[test]
fn a_stop_is_two_words() {
  assert_eq!(size_of::<Halt>(), 16);
  assert_eq!(size_of::<Failure<()>>(), 16);
  assert_eq!(size_of::<Failure<u64>>(), 16);
}

/// A limit that is larger than a stop can say is left out, and never said wrong.
#[test]
fn a_limit_beyond_a_u32_has_no_number() {
  let halt = |limit| Halt::Bytes {
    at: 7,
    limit: shown(limit),
  };
  let last = u64::from(u32::MAX) - 1;
  assert_eq!(halt(last).limit(), Some(u32::MAX - 1));
  assert!(
    halt(last)
      .to_string()
      .ends_with("(the limit is 4294967294)")
  );
  for more in [last + 1, last + 2, u64::MAX] {
    let halt = halt(more);
    assert_eq!((halt.limit(), *halt.at()), (None, 7));
    assert!(halt.to_string().ends_with("their budget of bytes at 7"));
  }
}
