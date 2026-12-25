//! Which emitters may hear the start of a source more than once.

#[cfg(doc)]
#[cfg(any(feature = "std", feature = "alloc"))]
use super::Verbose;
#[cfg(doc)]
use super::{Fatal, Silent};

/// Marks an [`Emitter`](crate::Emitter) that may be told the start of one source more than once.
///
/// [`PartialSession`](crate::input::PartialSession) drives every attempt from the base again, so an
/// emitter that outlives an attempt (a `&mut` to a collector) hears the replayed prefix once for
/// each attempt. This marker states that such a repeat is harmless: at worst the same diagnostic
/// is there twice.
///
/// It is **not** harmless for an emitter that builds something out of what it is told. The
/// recording CST `Sink` would hold the prefix's tokens and nodes twice, and a tree of them can
/// look like the tree of one legal parse. So `Sink` is deliberately **not** an implementor, and a
/// session refuses it at compile time. A session takes a fresh sink for each attempt instead.
///
/// The type system cannot check the promise. Implement it for your own emitter if a repeated
/// prefix does no harm to what it holds.
///
/// # Implementors
///
#[cfg_attr(
  any(feature = "std", feature = "alloc"),
  doc = " [`Verbose`], [`Fatal`], [`Silent`],"
)]
#[cfg_attr(
  not(any(feature = "std", feature = "alloc")),
  doc = " `Verbose`, [`Fatal`], [`Silent`],"
)]
/// [`Ignored`](crate::utils::Ignored), and `&mut U` where `U` is one.
pub trait ReplaySafeEmitter {}
