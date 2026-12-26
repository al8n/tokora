//! Parsers made of others.
//!
//! Most of them are made by a method of [`ParseInput`]; the types here are what
//! those methods give. A parser that is no function and holds none names its context, so that
//! `expect(Comma).spanned()` leaves nothing open.

/// `Clone` and `Copy` for a parser, where all that it holds is. A derive would ask the same of what the
/// type only names: a context, a language, an output. The first field holds nothing.
macro_rules! copied {
  ($([$($param:tt)*] $name:ident<$($arg:tt),*> { $nothing:tt $(, $field:ident: $held:ty)* })+) => {$(
    #[allow(clippy::non_canonical_clone_impl)] // it is `Copy` only if what it holds is
    impl<$($param)*> Clone for $name<$($arg),*>
    where
      $($held: Clone,)*
    {
      #[inline]
      fn clone(&self) -> Self {
        Self {
          $($field: Clone::clone(&self.$field),)*
          $nothing: core::marker::PhantomData,
        }
      }
    }

    impl<$($param)*> Copy for $name<$($arg),*> where $($held: Copy,)* {}
  )+};
}
#[cfg(feature = "pratt")]
pub(crate) use copied;

mod attempt;
mod delimited;
mod fold;
mod label;
mod map;
mod node;
pub(crate) mod peek;
mod place;
pub(crate) mod recover;
mod then;
mod token;

pub use crate::repetition::list::try_ident_list;
#[cfg(any(feature = "std", feature = "alloc"))]
pub use crate::repetition::list::{list, separated1};
#[cfg(feature = "trace")]
#[cfg_attr(docsrs, doc(cfg(feature = "trace")))]
pub use crate::trace::line::Traced;
pub use crate::trace::line::traced;
pub use attempt::{Accepted, Empty, Fail, FailWith, Opt, Todo, empty, fail, fail_with, opt, todo};
pub use delimited::{
  Between, DelimitedOf, angles, braces, brackets, delimited, parens, try_angles, try_braces,
  try_brackets, try_delimited, try_parens,
};
#[cfg(any(feature = "std", feature = "alloc"))]
pub use fold::RFold;
pub use fold::{AsLong, Fold, TryFold, TryFoldWith};
pub use label::{Labelled, labelled};
pub use map::{AndThen, AndThenWith, Ignored, Map, MapWith, Unwrapped, Validate, ValidateWith};
#[cfg(any(feature = "std", feature = "alloc"))]
pub use map::{Boxed, BoxedIn};
pub use node::{Node, NodeAt, NodeOpt, node, node_at, node_opt};
pub use peek::{
  DispatchOnKind, FusedDispatchOnKind, PeekThen, PeekThenChoice, Until, UntilHead, WhileHead,
  WhileKind, until, until_head, while_head, while_kind,
};
pub use place::{InPadding, InPlace, InSpan, InText, Padded, PaddedLeft, PaddedRight};
pub use recover::{
  InplaceRecover, RETRY_READS_AT_FIRST, RETRY_READS_PER_TOKEN, Recover, SkipThenRetry,
};
pub use then::{ByRef, IgnoreThen, Then, ThenIgnore, ThenValue};
pub use token::{
  Any, AnyName, Expect, Just, Mark, Name, ReservedWord, Word, any, dispatch_take, expect, ident,
  ident_except, just, keyword, keyword_exact, peek_kind, punct, reserved, try_dispatch_take,
  try_expect,
};

use super::{
  context::Context,
  failure::{Failure, FailureOf, PResult},
  input::Input,
  parse::{ParseAttempt, ParseInput, ParseState, TryParseInput},
};

#[cfg(all(test, feature = "std", feature = "logos_0_16"))]
mod tests;
