use super::*;
use crate::next::input::{Limits, Parts, Src, State};

/// Runs `parser` over `src` in context `C`, whose emitter needs no setting up.
///
/// The parser need not come to the end of the source: a grammar that wants that says so with
/// [`Input::is_end`].
///
/// ```ignore
/// let tree = parse::<Cx<'_>, _>(document, source)?;
/// ```
#[inline]
pub fn parse<'inp, C, P>(mut parser: P, src: &'inp Src<'inp, C>) -> PResult<'inp, P::Output, C>
where
  C: Context<'inp, Emitter: Default, Alloc: Default>,
  State<'inp, C>: Default,
  P: ParseInput<'inp, C>,
{
  parser.parse_input(&mut Input::new(src, C::Emitter::default()))
}

/// Runs `parser` over `src` from a state, with an emitter and within limits, and gives the emitter
/// back.
#[inline]
pub fn parse_with<'inp, C, P>(
  mut parser: P,
  src: &'inp Src<'inp, C>,
  state: State<'inp, C>,
  emitter: C::Emitter,
  limits: Limits,
) -> (PResult<'inp, P::Output, C>, C::Emitter)
where
  C: Context<'inp, Alloc: Default>,
  P: ParseInput<'inp, C>,
{
  let mut input = Input::with(src, state, emitter, limits);
  let out = parser.parse_input(&mut input);
  (out, input.into_emitter())
}

/// Runs `parser` over `src` with all that the parse needs by name, such as an
/// [allocator](crate::next::alloc) of the caller's, and gives that back.
///
/// ```ignore
/// let (out, parts) = parse_in::<Cx<'_>, _>(document, src, Parts::new_in(emitter, &arena));
/// ```
#[inline]
pub fn parse_in<'inp, C, P>(
  mut parser: P,
  src: &'inp Src<'inp, C>,
  parts: Parts<'inp, C>,
) -> (PResult<'inp, P::Output, C>, Parts<'inp, C>)
where
  C: Context<'inp>,
  P: ParseInput<'inp, C>,
{
  let mut input = Input::from_parts(src, parts);
  let out = parser.parse_input(&mut input);
  (out, input.into_parts())
}
