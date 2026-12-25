//! What the programs do, and how much of it was done.

use std::vec::Vec;

macro_rules! define_ops {
  ($($(#[cfg($cfg:meta)])? $(#[doc = $doc:literal])+ $op:ident => $label:literal,)+) => {
    /// One thing that a program does with an input, or with a tree.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    #[non_exhaustive]
    pub enum Op {
      $($(#[cfg($cfg)])? $(#[doc = $doc])+ $op,)+
    }

    impl Op {
      /// All of them.
      pub const ALL: &'static [Self] = &[$($(#[cfg($cfg)])? Self::$op,)+];

      /// How many there are.
      pub const COUNT: usize = Self::ALL.len();

      /// What it is called in a report.
      #[must_use]
      pub const fn label(self) -> &'static str {
        match self {
          $($(#[cfg($cfg)])? Self::$op => $label,)+
        }
      }
    }
  };
}

define_ops! {
  /// [`Input::peek`](crate::next::Input::peek).
  Peek => "peek",
  /// [`Input::next`](crate::next::Input::next).
  Next => "next",
  /// [`Input::eat`](crate::next::Input::eat), of a kind that is there and of one that is not.
  Eat => "eat",
  /// [`Input::expect`](crate::next::Input::expect), likewise.
  Expect => "expect",
  /// What the next token shows: [`Input::head`](crate::next::Input::head) and its like.
  Head => "head",
  /// [`Input::try_expect`](crate::next::Input::try_expect).
  TryExpect => "try_expect",
  /// [`Input::try_expect_map`](crate::next::Input::try_expect_map).
  TryExpectMap => "try_expect_map",
  /// [`Input::try_expect_and_then`](crate::next::Input::try_expect_and_then), also where its answer
  /// is an error.
  TryExpectAndThen => "try_expect_and_then",
  /// [`Input::try_expect_take`](crate::next::Input::try_expect_take) of a token whose value is an
  /// error.
  TryExpectTake => "try_expect_take",
  /// [`next_select!`](crate::next_select), also where its arm is not for the token that is there.
  Select => "select",
  /// [`Input::ahead`](crate::next::Input::ahead), with all that a look shows.
  Ahead => "ahead",
  /// [`Ahead::accept`](crate::next::Ahead::accept).
  Accept => "ahead.accept",
  /// [`Input::set_state`](crate::next::Input::set_state), and a write into the state.
  SetState => "set_state",
  /// [`Input::here`](crate::next::Input::here), with the span and the text since then.
  Here => "here",
  /// [`Input::spanning`](crate::next::Input::spanning) of nothing: a place that asks for no token.
  Spanning => "spanning",
  /// [`Input::emit`](crate::next::Input::emit).
  Emit => "emit",
  /// [`Input::warn`](crate::next::Input::warn).
  Warn => "warn",
  /// [`Input::problem`](crate::next::Input::problem), also after a stop.
  Problem => "problem",
  /// [`Input::skip_while`](crate::next::Input::skip_while).
  SkipWhile => "skip_while",
  /// [`Input::sync_to`](crate::next::Input::sync_to).
  SyncTo => "sync_to",
  /// [`Input::sync_through`](crate::next::Input::sync_through).
  SyncThrough => "sync_through",
  /// [`Input::sync_balanced`](crate::next::Input::sync_balanced).
  SyncBalanced => "sync_balanced",
  /// [`Input::fold`](crate::next::Input::fold).
  Fold => "fold",
  /// [`Input::foldn`](crate::next::Input::foldn).
  Foldn => "foldn",
  /// [`Input::foldr_within`](crate::next::Input::foldr_within).
  FoldrWithin => "foldr_within",
  /// [`Input::foldrn`](crate::next::Input::foldrn).
  Foldrn => "foldrn",
  /// [`Input::attempt`](crate::next::Input::attempt) whose branch stays.
  AttemptKeeps => "attempt(keeps)",
  /// [`Input::attempt`](crate::next::Input::attempt) whose branch is taken back.
  AttemptDeclines => "attempt(declines)",
  /// [`Input::try_attempt`](crate::next::Input::try_attempt) whose branch stays.
  TryAttemptKeeps => "try_attempt(keeps)",
  /// [`Input::try_attempt`](crate::next::Input::try_attempt) whose branch is taken back.
  TryAttemptFails => "try_attempt(fails)",
  /// [`Input::attempt_parse`](crate::next::Input::attempt_parse) that accepts.
  AttemptParseAccepts => "attempt_parse(accepts)",
  /// [`Input::attempt_parse`](crate::next::Input::attempt_parse) that declines.
  AttemptParseDeclines => "attempt_parse(declines)",
  /// [`Input::look_ahead`](crate::next::Input::look_ahead).
  LookAhead => "look_ahead",
  /// A [`Transaction`](crate::next::Transaction) that is committed.
  TransactionCommit => "transaction.commit",
  /// One that is taken back by hand.
  TransactionRollback => "transaction.rollback",
  /// One that is dropped, which takes it back.
  TransactionDrop => "transaction.drop",
  /// One that is dropped, and that was made to stay then.
  TransactionDropKeeps => "transaction.drop(keeps)",
  /// A stacked transaction that is committed.
  StackedCommit => "stacked.commit",
  /// One that is taken back by hand.
  StackedRollback => "stacked.rollback",
  /// One that is dropped, which takes it back.
  StackedDrop => "stacked.drop",
  /// One that is dropped, and that was made to stay then.
  StackedDropKeeps => "stacked.drop(keeps)",
  /// A savepoint in a stacked transaction.
  Savepoint => "savepoint",
  /// Back to a savepoint. The names of those behind it are refused then.
  RollbackTo => "rollback_to",
  /// Savepoints that are forgotten.
  Release => "release",
  /// [`Input::begin_point`](crate::next::Input::begin_point).
  BeginPoint => "begin_point",
  /// [`Input::commit_point`](crate::next::Input::commit_point).
  CommitPoint => "commit_point",
  /// [`Input::rollback_point`](crate::next::Input::rollback_point), and one that is refused, since a
  /// younger branch is open.
  RollbackPoint => "rollback_point",
  /// The same once more, as a list does it with an element that tells something, and in front of which a
  /// separator is missing.
  Again => "again",
  #[cfg(any(feature = "unstable-raw", test))]
  /// A raw checkpoint that is gone back to.
  Restore => "restore",
  #[cfg(any(feature = "unstable-raw", test))]
  /// A raw checkpoint that is let go of.
  Commit => "commit",
  /// [`Input::descend`](crate::next::Input::descend).
  Descend => "descend",
  /// The same where no level is left.
  TooDeep => "descend(too deep)",
  /// [`Input::stop`](crate::next::Input::stop).
  Stop => "stop",
  /// [`Input::lift_stop`](crate::next::Input::lift_stop) of a stop that was met.
  LiftStop => "lift_stop",
  /// More was read than the budget allows.
  OverBudget => "over the budget",
  /// [`Input::seal`](crate::next::Input::seal): the source that might have gone on is whole.
  Seal => "seal",
  /// [`Input::resume`](crate::next::Input::resume), and another input that goes on there.
  Resume => "resume",
  /// The same where more of the source has come.
  Grow => "resume(more)",
  /// A [`PartialSession`](crate::next::input::PartialSession) over a text that comes in pieces.
  Session => "partial session",
  /// A hook of the user's panics: the lexer, the drop of a token, the emitter.
  Panic => "a hook that panics",
  #[cfg(feature = "rowan_0_17")]
  /// [`node`](crate::next::combinator::node()), of a parser that gives something and of one that fails.
  Node => "node",
  #[cfg(feature = "rowan_0_17")]
  /// A node that is tried, and [`node_opt`](crate::next::combinator::node_opt).
  NodeOpt => "node_opt",
  #[cfg(feature = "rowan_0_17")]
  /// A place where a node may begin.
  Mark => "cst_mark",
  #[cfg(feature = "rowan_0_17")]
  /// A node from such a place on.
  NodeAt => "node_at",
  #[cfg(feature = "rowan_0_17")]
  /// A node by hand, which ends, or is taken back, or is left open.
  Start => "cst_start",
  #[cfg(feature = "rowan_0_17")]
  /// A recovery whose tokens lie in one error node.
  Hole => "a hole",
  #[cfg(feature = "rowan_0_17")]
  /// Nodes and marks in a branch that is taken back.
  NodesTakenBack => "nodes taken back",
}

impl Op {
  fn index(self) -> usize {
    let place = Self::ALL.iter().position(|op| *op == self);
    place.expect("the list has every one")
  }
}

/// Which [`Op`]s were done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Coverage([bool; Op::COUNT]);

impl Coverage {
  /// None yet.
  #[must_use]
  pub const fn new() -> Self {
    Self([false; Op::COUNT])
  }

  /// `op` was done.
  pub fn mark(&mut self, op: Op) {
    self.0[op.index()] = true;
  }

  /// What was done here or there.
  pub fn merge(&mut self, other: &Self) {
    for (mine, theirs) in self.0.iter_mut().zip(other.0) {
      *mine |= theirs;
    }
  }

  /// What was not done.
  #[must_use]
  pub fn missing(&self) -> Vec<Op> {
    let ops = Op::ALL.iter().zip(self.0);
    ops.filter(|(_, done)| !done).map(|(op, _)| *op).collect()
  }

  /// Was everything done?
  #[must_use]
  pub fn is_complete(&self) -> bool {
    self.0.iter().all(|done| *done)
  }
}

impl Default for Coverage {
  fn default() -> Self {
    Self::new()
  }
}
