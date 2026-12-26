# The event-stream CST engine

The [checkpoint chapter](super::arch_checkpoint_rewind) closed on a composition it *sketched*: a
recording sink that buffers a second log — the CST event stream — under the very same mark the input
already uses to rewind position and diagnostics, so a declined branch drops its tree exactly as it
drops its tokens. The [atomic-emitter chapter](super::arch_atomic_emitter) one-lined the sink itself:
[`Sink`](crate::cst::Sink), the recording [`CstEmitter`](crate::CstEmitter) that wraps
an inner diagnostics emitter, forwards its diagnostics, and *also* records structure. This chapter
owns the sink's internals — the deepest seam in Part III. It keeps the part's register: less *how to
call it* (that is [chapter 16](super::ch16_lossless_cst), the tutorial, which deliberately treats the
event stream as an implementation detail), more *why every mechanism is shaped the way it is*.

The details it documents are load-bearing: an era that rewinds by one, a witness dropped from a
mark, a gap tiled without a covering diagnostic — each is a *wrong tree with no witness*, the
failure class the whole design is bent to make unrepresentable. So this chapter is precise about
the invariants, not just the shapes.

## Events, not eager nodes

The obvious way to build a tree while parsing is to call a builder as you go: open a node here, push
a token there, close the node on the way out. It is also the way that does not survive backtracking.
A tree builder holds interior state — a stack of half-open nodes — that a speculative branch mutates
as it parses; when the branch declines, that state has to be *surgically undone*, node by node, or
the tree keeps a phantom of work the parse rolled back. An eager builder like rowan's
`GreenNodeBuilder` — which tokora exposes thinly as
[`SyntaxTreeBuilder`](crate::cst::SyntaxTreeBuilder) — has no rollback of its own, so tokora drives no
builder at all *during* the parse; it drives one exactly once, at materialization, from the finished
log.

Instead — following the lineage of rust-analyzer and Biome — tokora records the parse as a **flat log
of events** and *derives* the tree from the surviving events exactly once, at the end. An event is a
tiny value: *open a node of this kind*, *here is a committed token*, *close a node*. Nothing is built
while parsing; the log is just appended to. The payoff is the whole reason the design exists:

- **Backtracking rewinds the tree for free.** The events live in the emitter's rewindable channel, so
  the one mark that truncates diagnostics on a declined branch truncates its tree events in the same
  motion. There is no tree surgery on decline, because there is no tree yet — only a log, and a log
  rewinds by throwing away its suffix. A rolled-back branch's structure vanishes exactly as its
  cursor movement does.
- **Materialization is a single validated pass.** Building once, from a complete log, means the
  builder is only ever driven with already-checked operations — so rowan can never panic under it,
  and every losslessness and balance law is enforced in one place (see
  [materialization](#materialization-one-walk-that-builds-and-validates) below).

The event stream is therefore not an optimization detail; it is the data structure that makes
*"the tree participates in the one rollback contract"* true rather than aspirational.

## The event vocabulary

The vocabulary lives in [`cst`](crate::cst), and it is rowan-free — it compiles in
every build, because the *recording* half of the CST design (the marks, the `node` combinators) is
unconditional; only the *materializing* half is gated on `rowan`. The log itself is a `Vec` of one
crate-internal `Event` enum, and the governing law is stated up front: **the parse-time event buffer
changes in exactly two ways** — *append* (the `cst_*` emission methods) and *suffix-truncate* (a
[`rewind`](crate::Emitter::rewind)). No emission ever rewrites the *kind* of an interior slot: both
directions of that rewrite — completing a tombstone into a real node, and un-opening a real node
back into a tombstone — are encoded as **appended events naming the earlier slot** (`StartAt` and
`Demote` below), and the kind writes they stand for land at materialization, on a buffer the
consumed sink owns and no mark can still name. That two-verb discipline is what makes
rewind-by-truncation exact: the prefix below any live mark is immutable, so truncating to a mark
restores the buffer to precisely the state it had when the mark was captured. (There is one
journaled exception — an acceleration field — developed with the sink below; it is legal *only
because* it is reversed on rewind, so the law holds observationally.)

### The seven events

- **`StartNode { kind, forward_parent }`** opens a node of `kind`, closed by a matching `FinishNode`
  — *unless* `kind` is the reserved [`TOMBSTONE`](crate::cst::TOMBSTONE) value (`u16::MAX`), in
  which case the slot is an **inert mark** that pairs with no finish and materializes into nothing.
  The `forward_parent` field is the journaled acceleration; ignore it until the sink.
- **`Token { kind, span }`** is one taken token: the lexer's kind of it and its source span,
  appended exactly once for each token that is taken. Looks and declines append nothing — only a
  take records a token (the [`token`](crate::Emitter::token) method of the emitter). The
  dialect's kind of it is asked of the profile's mapper when the tree is made, from this kind and
  the token's text.
- **`FinishNode { kind }`** closes the innermost open node — plain stack discipline. The `kind` is
  the one the emitter *intended* to close, and it is the leaked-finish detector: materialization
  compares it against the frame the finish actually lands on and refuses a mismatch
  ([`MismatchedFinish`](crate::cst::FinishError::MismatchedFinish)), which is the one signal that
  separates a legal cross-checkpoint close from a finish whose start was rolled back out from under
  it — two histories that otherwise leave byte-identical buffers.
- **`StartAt { kind, target, prev }`** retro-opens a node of `kind` at the buffer position of the
  tombstone named by `target`. This is the **append-only form of retro-parenting**: rather than
  rewrite a tombstone into a real start in place, you *append* a `StartAt` that names it.
  Same-target `StartAt`s open in **reverse buffer order** at materialization — the later wrap becomes
  the *outer* node, because its finish is necessarily appended later — and `prev` is the chain link
  that makes recovering them cheap: it holds the `forward_parent` value this wrap displaced on its
  target, so materialization walks the target's wrap list newest-first instead of rebuilding a keyed
  index. The in-place alternative (rewriting the tombstone's kind) is banned by law: an interior
  write below a live emitter mark would survive the truncation that was supposed to erase the branch
  that made it.
- **`Demote { target }`** un-opens the node the `StartNode` at `target` opened — the **failing exit**
  of an up-front bracket, and the exact mirror of `StartAt`: an appended event naming an earlier
  slot, never an in-place rewrite of it. It is what a [`node`](crate::combinator::node()) bracket emits
  when its sub-parser unwinds with an error (see [the combinator surface](#the-combinator-surface)),
  so a stream carries one per failing bracket and a parse with no failing bracket carries none.
  Appending rather than rewriting is what gives the bracket's two exits **one** rollback law: a
  rollback into the window between the start and the demote truncates the demote and the node is
  open again, exactly as it would truncate a `FinishNode`. A rewrite would not truncate — the
  rollback would keep the slot *and* the rewrite — so the failing exit would silently drop a node the
  restore contract had just promised was open again. Materialization **canonicalizes** the demotion:
  one pass over the owned buffer writes `TOMBSTONE` onto every surviving demote's target before the
  walk, after which the abandoned node is indistinguishable from the inert slot an unspent
  `cst_mark` leaves, and the walk is blind to both. A `Demote` can never outlive its target —
  `target` is strictly below the demote's own index, and truncation is a suffix operation — so the
  pass has nothing to reconcile.
- **`Wrap { kind, first, len }`** is a node of `kind` around the `len` events from `first` on: the
  tokens that a [recovery](super::ch08_recovery) has passed over, with the diagnostics among them. It
  is told when the recovery is over, and it ends its node itself, so no `FinishNode` belongs to it. The
  walk opens the node in front of `first` and closes it behind its last token. It, too, is appended and
  names older events, so nothing moves, whatever checkpoints were taken among the tokens: a rollback to
  one of them truncates the `Wrap`, and the tokens lie bare again.
- **`Diag { error_span }`** is a forwarded-diagnostic slot — a marker in the *event* log for one
  diagnostic that was forwarded to the wrapped emitter, on `Ok` and `Err` alike. It is skipped at
  materialization, with one exception that is the design's single deliberate channel coupling: a
  **lexer-error** slot carries the offending source span in `error_span`, so `finish` can tell a byte
  a lexer legitimately refused from a byte a dropped token lost. Living *in the event log* means the
  span rewinds with the branch that saw it — an abandoned lexer error stops covering anything, for
  free. Every other diagnostic (unexpected token, missing element, …) points at tokens that settled
  or at zero-width absences, covers no gap, and stores `None`.

Balance is **derived** from the log, never cached beside it: a real `StartNode` or a `StartAt` is
`+1`, a `FinishNode` or a `Demote` is `−1`, and a tombstone, a `Token`, a `Wrap`, and a `Diag` are all `0` —
so the pair `StartNode(+1) … Demote(−1)` nets exactly what a canonicalized `StartNode(TOMBSTONE)`
does, which is why an up-front bracket's two exits cost balance the same thing whichever it takes. A
malformed buffer is *representable* — the raw `cst_*` surface is sharp on purpose — but it is
*unrepresentable as a successful materialization*: `finish` walks the log and returns a typed error
rather than building a wrong tree.

### Marks carry an era and a witness

A retro-wrap needs a handle to the tombstone it will anchor at, and an up-front bracket needs one to
the start it may have to demote. Both are the same handle — an
[`EventMark`](crate::cst::EventMark), one positional surface with one staleness rule rather
than two — and the subtle part is that *index-in-bounds is not
validity*. Truncate-and-regrow is the normal backtracking rhythm, so "the buffer has an event at
index 3" says nothing about whether that event is still the slot a mark was minted for — a
rewind can truncate it away and unrelated events can regrow over index 3. So a mark is a **positional
witness plus identity**, three fields:

- **`index`** — the named slot's position in the buffer;
- **`era`** — the truncation history the mark was issued under;
- **`sink`** — the identity of the one recording sink that minted it.

Two `(index, era)` pairs coincide trivially — two fresh sinks both mint `(0, 0)` — so identity is not
optional decoration. A recording sink validates all three at *every* spend and **panics in every
build** on a stale *or foreign* mark. This is the savepoint posture, and it is deliberate: both are
parser bugs (the branch that conceived the wrap was rolled back, or the mark belongs to another parse
entirely), not input-dependent conditions, and the silent alternative — wrapping whatever sits at
that index — is a wrong tree nothing downstream can detect. An emitter with no event channel returns
an **inert** mark (index `u64::MAX`, the reserved witness id `0`), which fails a recording sink's
identity wall deterministically rather than wrapping anything.

Why brand marks at all, rather than trust the parser to only spend live ones? Because stale- and
foreign-mark misuse is precisely the bug class earlier iterations shipped, and the type system cannot
catch it: a mark is `Copy` and may legitimately outlive its combinator frame (a pratt driver holds
one across arbitrarily many operator iterations, spending it once per fold). Branding moves the
detection from "hope" to "panics at the spend, at the cause."

## The rewindable sink

[`Sink`](crate::cst::Sink) is where the vocabulary meets the emitter contract. It wraps an
inner emitter, forwards to it everything that it is told, and buffers the event stream — one
timeline for tree and diagnostics alike.

A sink is **made by the parse, never beside it**:
[`parse_lossless`](crate::cst::parse_lossless) takes the source once and uses that one
argument for the input that it drives, and the input hands its source to the sink
([`bind`](crate::Emitter::bind)), so the buffer that the tree's text is cut out of and the
buffer that the parse reads cannot be two. What comes back is a [`Cst`](crate::cst::Cst) — the
spent sink, holding the one door to the tree, and no emitter, so it cannot be aimed at a second
parse.

### One timeline: events beside diagnostics

The sink's [`mark`](crate::Emitter::mark) captures the event-log length: one positional mark
over one log. Every diagnostic that is forwarded to the inner emitter takes a `Diag` slot *inside*
the event buffer, whether the inner emitter says `Ok` or `Err` (record, then hand on: an ending
that skipped the slot would lose a span that a later `finish` needs). So the whole of
[`rewind`](crate::Emitter::rewind) is: cut the buffer to the mark, undo what was written into
older events, and rewind the inner emitter to the mark that it gave at the same moment. One mark
governs both, because both *are* the one log.

There is deliberately **no** `&mut` accessor to the inner emitter, only a shared
[`inner_ref`](crate::cst::Sink::inner_ref). A caller who could drive the inner emitter's `rewind`
directly would shear the event log from the diagnostic log with no witness — the exact desync the
one-timeline law forbids. Ownership of the inner comes back only from materialization, which consumes
the [`Cst`](crate::cst::Cst) handle.

### The mark, the journal, and the era ledger

Three things carry the rewind machinery, and each has a *distinct* restore rule — the reason the
census matters.

The **mark** ([`SinkMark`](crate::cst::SinkMark)) is a value, and the sink keeps no table of the ones
it gave. It holds facts about the prefix it names: the event-log length, the open-node `depth` and the
start of the trailing `Diag` run at capture time, and the **inner emitter's own mark**. A rewind
restores each by a copy. It is neither `Copy` nor `Clone`, so a capture is spent once at most.

The **undo journal** exists for the one law-breaking write the design permits. When
[`cst_start_at`](crate::CstEmitter::cst_start_at) appends a `StartAt`, it also writes back
onto its *target tombstone* a `forward_parent`: the relative offset to the newest `StartAt` naming
that tombstone. This is an in-place mutation of an interior slot — otherwise banned outright — and it
is legal *only because every write is journaled*. The journal records `(at_len, index,
old_forward_parent)`, and a rewind reverse-replays the entries whose `StartAt` died, restoring each
overwritten value newest-first. The pointer is never required for correctness — materialization
recovers every wrap from the `StartAt` events themselves — but it is both an acceleration and an
integrity canary: `finish` checks that a set `forward_parent` still names a live `StartAt` of its
target, and the **dangling pointer of an abandoned branch** (a
[`DanglingForwardParent`](crate::cst::FinishError)) is exactly the silent corruption the journal
exists to kill. In-place mutation plus a reverse-replay journal is the pure-copy discipline of the
checkpoint chapter, lifted to events.

The **era ledger** (`TruncationLedger`) is the cell that makes stale marks detectable, and it is the
one most worth being exact about. It is two parts — a monotone **era source** and a merged
**truncation stack** — and both are *monotone, never rewound*. This inverts the usual rewind
instinct, and the inversion is the point:

- The era source is bumped by `+1` on every recorded truncation and **never rolled back**. Rewinding
  it would reissue an era a dead mark was minted under, and let that dead mark validate.
- The truncation stack is a *witness of truncations*: a rewind **appends** to it (a rewind *is* a
  truncation), and nothing removes from it. Forgetting a truncation would false-accept exactly the
  stale mark the record existed to kill. So none is forgotten for want of memory either: a checkpoint
  makes the room for the record that a rewind to it writes. Whatever is recorded until then lies above
  it and is merged away first, so one place is enough, and a rewind needs no memory.

A mark is stale iff **some truncation younger than the mark's era reached the mark's index or below**.
The staleness query answers a mark of the current era from the era alone, and an older mark by one binary search: the stack is kept strictly increasing in both era and
low-water mark (a new truncation subsumes every recorded truncation at an equal-or-higher low-water
mark — anything an older, shallower entry would invalidate, the newer, deeper one also invalidates —
so subsumed entries are merged away on push). The entries younger than a mark's era are therefore a
suffix, the smallest low-water mark among them is that suffix's first entry, and a single lookup
decides. A truncation strictly *above* a mark's index leaves it live; one that *reaches* its index
kills it forever; and a mark issued *after* a truncation is untouched by it. Regrow-then-truncate-
shallow keeps both records, because they invalidate different ranges. This is the mechanism behind
the flat claim "truncation makes old marks stale forever."

The sink's identity — the `witness` stamped into every mark — comes from a process-unique, 1-based
atomic counter (`0` is reserved for the inert mark). It is minted unconditionally in every build,
because the witness is the *every-build* half of mark validation, and it is **never reissued**: the
allocator is a compare-exchange loop that *panics* rather than wrap `usize::MAX` back to `0`
— a wrap would be doubly wrong (`0` is the inert id, and every id after it reissues a live one). Sinks
move and a dead sink's address can be reused, so an address would not do; a monotone counter is never
reused for the process's life.

### The inner emitter, developed

Here is the composition that the checkpoint chapter sketched. `mark` takes the inner emitter's
mark in the same call and puts it into the sink's own. `rewind` hands it back. A branch that is
kept drops both. So the inner emitter sees exactly the calls that it would see without the sink,
and **any** emitter can be the inner one, whatever its mark is.

What keeps the two logs together is that every inner advance appends an event: a forwarded diagnostic
takes a `Diag` slot, a settled token a `Token`. An inner mark is therefore good exactly as long as
the sink's own mark is, and one question answers for both: does the log still hold the prefix that this
mark names? The era ledger knows.

One way is left to hand in a mark for which it does not: a raw `restore` of an older checkpoint
and then of a younger one. That is a parser bug, never something that a text can provoke. The sink
**panics in every build**. The question is asked before anything is cut or written, so a host that
catches the panic holds the sink that it had.
(A younger checkpoint of the *same* length is not dead: nothing below it was cut, and going back to it
is exact. Only one that was taken while the log had no memory is over when the log is whole again: what
was told then is not in the log, so the length does not say which moment it was.)
The one exception is a panic already unwinding, where raising a second one aborts the process rather
than reporting anything: there the rewind degrades to a **total no-op** — both logs left describing
the same history, rather than one of them rewound — and **latches**, so
[`finish`](crate::cst::Cst::finish) and [`finish_partial`](crate::cst::Cst::finish_partial) refuse
afterwards with [`UnpairedSettle`](crate::cst::FinishError::UnpairedSettle). Silence there is
permissible only because it is recorded.

One more append deserves a note: the **recovery-hole wrap**. When [chapter 8](super::ch08_recovery)'s
recovery skips a garbage region, the hole's tokens are in the buffer already, and the error node has to
begin in front of them. The sink does not put a start there: every later event would move, and a mark
that names one of them would name another. It appends a `Wrap` that names the first of them. It looks for
as many tokens as the recovery says it has passed over, back from the end of the log, and where fewer
lie there side by side, because a node began or ended among them, there is no error node: it would hold
less than what was passed over.

## Materialization: one walk that builds and validates

[`finish`](crate::cst::Cst::finish) consumes the sink and turns the surviving events into a rowan
green tree in a single forward walk — driving the builder only with operations it has *already*
checked, so rowan can never panic under it, and returning a typed
[`FinishError`](crate::cst::FinishError) on the first violation instead. It **never panics**. The one
walk enforces, together: balance (an orphan finish or a leftover open is a typed error — rowan's
silent one-level absorb under a root wrapper is unreachable, because the walk refuses first);
retro-wrap integrity (a `StartAt` whose target is not a live tombstone is a
[`StaleStartAt`](crate::cst::FinishError); a dangling `forward_parent` is the journal's finish-time
canary); kind hygiene (the reserved tombstone band); span discipline (monotone, non-overlapping,
in-bounds, `u32`-fitting); and the two losslessness laws below. One refusal precedes the walk instead
of arising from it: a sink that had to degrade a rewind it could not perform refuses here
([`UnpairedSettle`](crate::cst::FinishError::UnpairedSettle)) rather than materialize a log that
describes a rollback that never happened.

Two pre-passes run ahead of that walk, and both are legal for one reason: `finish` has consumed the
sink, so no [`EventMark`](crate::cst::EventMark) and no checkpoint can still name a slot,
and nothing can observe the buffer between them and the walk. This is the one moment an interior
kind write is unconditionally safe.

**Canonicalization** is the first, and it is what makes the failing exit's *appended* event
equivalent to the eager rewrite it replaced: one linear pass applies every surviving `Demote` to its
target (`events[target].kind = TOMBSTONE`), after which the walk simply skips the `Demote` and sees
an abandoned node as the inert slot it is. The pass is latched off when the parse took no failing
bracket exit — which is every parse of a predictive grammar — so a grammar that never demotes never
pays for it. The pass knows which nodes are open. A demote whose target is not one of them, since it
has ended or was demoted before, is a [`StaleDemote`](crate::cst::FinishError::StaleDemote): the
release-build half of the check (the debug half panics at the emit site), and the backstop for the
positional shape a raw injection could otherwise use to erase a node with a perfectly balanced
buffer left behind.

Same-target wraps are resolved in the second pre-pass, which groups the `StartAt`s by target and
validates every `forward_parent` canary; the main walk then opens each target's wraps *latest-first*
at the tombstone's position (so the last-declared wrap is the outermost node), and a hoisted wrap
that would close *before* its own declaration is an [`ImproperWrap`](crate::cst::FinishError) — a
wrap crossing a node boundary instead of enclosing whole subtrees.

### Gap-tiling and the coverage law

Losslessness — `tree.text() == source`, byte for byte — is **structural**, not a property the lexer is
trusted to provide. As the walk lays down committed tokens in source order, any run of source bytes no
committed token covers is *tiled* with a `gap_kind` token in the currently open node. A skipped-
whitespace region, an undrained tail, a poisoned truncation: whatever the events left uncovered
becomes a gap tile, so the round-trip holds for *every* input, lexer errors included.

"The currently open node" is more precise than it looks, and the precision is the whole of the
placement rule: **a gap is tiled where it opens**, not where it is noticed. An uncovered run opens the
instant the token before it settles — that is the moment the parse stopped covering the source — so it
is emitted immediately after that token, in the node open then, and it is in the tree before the next
event is read. The **trailing** run is therefore not a case: the bytes after the last committed token
are tiled by that token like any other run, so `Root[Document[Tok] Gap]` is `Root[Document[Tok Gap]]`
and the node widens over the tail. The one clause left over is a run that **no token precedes** — a
source that begins with bytes no token claims — which has no such moment and so tiles where the walk
first sees it: at the first committed token, or, with no committed token anywhere, at the end of the
walk, in whatever node is open there. A wholly unlexable source consequently keeps its run beside the
document node rather than inside it, and [`finish_partial`](crate::cst::Cst::finish_partial) tiles
before it closes the frames an unbalanced stream left open, so there the fallback lands in the
innermost **open** node.

Two invariances follow, and they are why the rule is stated at the *opening* moment rather than at any
later one. First, nothing that follows a run can move it: two streams sharing a prefix through the
token a run trails place that run identically, including when one of them simply stops there — so
placement never depends on whether more input happened to follow. Second, no **diagnostic** can move it
either, because placement reads the token and structure events only. That second one is load-bearing
rather than tidy: a prefilled lookahead cache emits the lexer errors it crosses when it crosses them,
so prefetching *hoists* a lexer-class diagnostic earlier in the event stream. The token stream is
exactly invariant under prefill and the diagnostic stream is not, so a rule that read a diagnostic's
position would make the materialized tree a function of how far the caller happened to peek. Coverage —
the next paragraph's subject — still consults every diagnostic, but through the merged *set* of
recorded spans, which is order-independent for the same reason.

But tiling is not unconditional, and the condition is the design's **one deliberate coupling of the
diagnostic and CST channels**. Elsewhere the two are independent — a `Diag` slot is invisible to the
tree. At `finish`, though, a tiled byte must be *explained*: `finish` tiles a gap only where a recorded
**lexer-error** diagnostic covers it (the lexer saw bytes it could not tokenize, said so, and
committed no token there). A report through [`Input::lexer_error`](crate::Input::lexer_error) covers its
span in the same way as a refusal of the scanner does: a parser that speaks in the lexer's place vouches
for that text. A gap with no covering error and no covering token is a **dropped committed
token** — the partial-forwarding-wrapper signature — and is refused as an
[`UncoveredGap`](crate::cst::FinishError::UncoveredGap) rather than dressed up as a plausible-but-lossy
tree. This is why the lexer-error span rides *in the event log* (the `error_span` of a `Diag` slot):
so it rewinds with its branch, and so its *span* is available to license its gap at exactly the one
moment the channels are allowed to cross.

**"Recorded" is narrower than "reported", and the narrowing is the whole guarantee.** A licence has
to be earned by the same thing that a token span is earned by — the input lexing those bytes and
refusing them. Only the input's own report reaches the sink through
[`lexer_error`](crate::Emitter::lexer_error), and only that one carries an `error_span`. What
a parser tells with [`emit`](crate::Input::emit) takes its `Diag` slot, reaches the inner
emitter, and records **no span**: a parser has no door that would license a gap over a range of its
own choosing.

Two more walls guard the same seam. A balanced stream that builds structure but carries **no committed
token at all** over a nonempty source *no lexer error explains* is a
[`StructureWithoutTokens`](crate::cst::FinishError): the signature of a wrapper emitter that forwarded
the `CstEmitter` methods but left `token` to its body that does nothing, so every token silently
vanished. It is refused ahead of the gap-coverage law so the all-dropped case earns that precise
message rather than an uncovered-gap report over the whole source. The qualifier is what keeps the wall
off a legitimate shape it would otherwise share a symptom with: the wall reads the **same** evidence the
coverage law does, and a **lossless** grammar opens its root node before it can know whether any token
follows — so a buffer holding nothing lexable (an unterminated string mid-edit) reaches `finish` as one
error span, one open-then-closed node, and zero tokens. Every byte is explained there, so that tree
tiles rather than being refused.
And [`finish_partial`](crate::cst::Cst::finish_partial) is the tooling door for an *incomplete*
parse: it **closes** open nodes rather than reporting [`UnclosedNodes`](crate::cst::FinishError), and
**tiles** every gap rather than refusing an uncovered one — the two ways an incomplete parse
legitimately differs from a complete one (a fatal abort leaves nodes open; a fail-fast lexer error
leaves an un-diagnosed tail). Every other law is enforced identically; the exemptions are exactly the
incompleteness signals, nothing more.

### The compile-time trivia wall

The coverage law only closes if *every source byte reaches the sink* as a token or a reported lexer
error. A lexer that silently skips whitespace breaks that premise: a skipped-whitespace gap would be
**indistinguishable** from a dropped committed token, and the sink could not tell the lossless case
from the corrupt one. So [`parse_lossless`](crate::cst::parse_lossless) refuses a skipping lexer at **compile
time**: an inline-`const` assertion on `L::SURFACES_TRIVIA` fires a post-monomorphization error at the
offending call site (at build/test/doc time — *not* under `cargo check`, which never monomorphizes the
call). A lossless sink structurally requires a trivia-surfacing lexer; the wall makes that a
type-level fact rather than a runtime hope.

One materialization-time policy remains configurable: [`TriviaPolicy`](crate::cst::TriviaPolicy). Its
only variant today is the provable one, `AsEmitted` — a committed trivia token materializes into
whichever node was open when it settled (call-site placement), which is deterministic, cache-
transparent, and origin-blind. This is deliberately *not* the Roslyn/Swift "leading trivia attaches
forward" policy; a token-attached view is a later materialization-time extension, which is the only
reason the enum exists at all.

## The combinator surface

You rarely emit events by hand. The [`node`](crate::combinator::node()) family is the blessed bracketing
over the sink, and its encoding is worth one architectural note because it explains why backtracking
stays clean: every combinator in the family is a **both-exits bracket whose exits are all appends**.
They differ only in *when* the node's kind is named, and that split is measured rather than
stylistic.

**Up front.** [`node`](crate::combinator::node()) driven as a plain parser cannot decline, so its kind is
known at entry: it appends a `StartNode` immediately (`cst_start`, which hands back the mark naming
that slot) and closes on both exits — `cst_finish` on success, `cst_demote` on an error-path unwind.
Two events per successful node instead of three, no tombstone whose only purpose is to be named
later, and an open node that exists *only* inside the frame.

**Retro.** Every other shape — `node` over a declining parser,
[`node_opt`](crate::combinator::node_opt()), and [`node_at`](crate::combinator::node_at()) — mints an inert
tombstone at entry and spends it as a retro-wrap (`cst_start_at` + `cst_finish`) only on a
*successful* exit, so no node is ever open between entry and exit. That is not a leftover: a
declining parser's kind is not knowable at entry, and `node_at`'s whole purpose is a kind decided
after its first child was parsed.

Neither shape leaves a dangling `StartNode` for a later finish to mispair with, and neither leaves
anything for a rollback to surgically undo. On a non-success return the two **materialize
identically** — the retro bracket by never spending its mark, the up-front bracket by appending a
`Demote` that canonicalization applies to its own start — so the buffers differ and the trees do
not. The `labelled` finish-on-both-exits discipline, made structural rather than dutiful.

[`node_at`](crate::combinator::node_at()) spends a *caller-held* mark — the retro-wrap shape: mark, parse a
prefix, then decide it was the start of something bigger. For the common single-wrap decision,
[`Marker`](crate::cst::Marker) wraps a raw mark in a compile-time single-use typestate:
`complete` spends it into a node and yields a [`CompletedMarker`](crate::cst::CompletedMarker),
`abandon` consumes it leaving the tombstone inert, and `precede` — a further *outer* wrap — exists
*only* on `CompletedMarker`, so wrapping an abandoned or still-open intent is unrepresentable rather
than merely checked. The raw `EventMark` stays `Copy` and multi-spend for the pratt shape that needs
it. The [combinator reference](super::ref_combinators) catalogs the full surface; the point here is
only that every one of these lowers to the append-only vocabulary above.

## The rewind, in one parse

The headline claim compiles: a speculative branch builds a *whole node* — tokens and structure, all
recorded — then declines, and its events truncate as if they never happened; the real parse then
builds the tree for keeps, and [`finish`](crate::cst::Cst::finish) materializes a lossless tree. The
proof is an equivalence: the same source, parsed straight and parsed through the declined speculation,
materializes **byte-identical green trees**. That equivalence is a tested law of the sink, not an
accident of the example. The lexer is a tiny hand-written lossless `CharLexer` — every byte surfaces
as a token, so `SURFACES_TRIVIA` is honestly `true` — and nothing but core tokora types is in play.

```rust
# use tokora::{
#   SimpleSpan, Token,
#   error::{UnexpectedEot, UnexpectedToken},
#   Aside, Lexer, Scan,
# };
# #[derive(Debug, PartialEq)]
# struct Error;
# impl From<core::convert::Infallible> for Error {
#   fn from(e: core::convert::Infallible) -> Self { match e {} }
# }
# impl<'a, T, K: Clone, S, G: ?Sized> From<UnexpectedToken<'a, T, K, S, G>> for Error {
#   fn from(_: UnexpectedToken<'a, T, K, S, G>) -> Self { Error }
# }
# impl<O, G: ?Sized, K: Clone + 'static> From<UnexpectedEot<O, G, K>> for Error {
#   fn from(_: UnexpectedEot<O, G, K>) -> Self { Error }
# }
#
# #[derive(Debug, Clone, PartialEq)]
# enum Tok { Digit(u32), Plus }
# #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
# enum Kind { Digit, Plus }
# impl core::fmt::Display for Kind {
#   fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result { write!(f, "{self:?}") }
# }
# impl Token<'_> for Tok {
#   type Kind = Kind;
#   type Error = core::convert::Infallible;
#   const SURFACES_TRIVIA: bool = true;
#   const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;
#   fn kind(&self) -> Kind {
#     match self { Tok::Digit(_) => Kind::Digit, Tok::Plus => Kind::Plus }
#   }
#   fn is_trivia(&self) -> bool { false }
# }
#
# /// A lexer is a type without a value.
# struct CharLexer;
#
# impl<'a> Lexer<'a> for CharLexer {
#   type Offset = usize;
#   type Source = str;
#   type Token = Tok;
#   type State = ();
#   type Scratch = ();
#   type Span = SimpleSpan;
#
#   fn scan(
#     src: &'a str,
#     mut at: usize,
#     _: &mut (),
#     out: &mut Aside<Tok, core::convert::Infallible>,
#     _: &mut (),
#   ) -> Scan<Kind> {
#     let bytes = src.as_bytes();
#     while bytes.get(at) == Some(&b' ') { at += 1; }
#     let Some(&c) = bytes.get(at) else { return Scan::End { at } };
#     let kind = if c == b'+' {
#       Kind::Plus
#     } else {
#       // A digit is more than its kind: the token itself is left aside.
#       out.token(Tok::Digit(u32::from(c - b'0')));
#       Kind::Digit
#     };
#     Scan::Token { kind, start: at, end: at + 1 }
#   }
#
#   // Only `+` leaves nothing aside.
#   fn token(_: Kind, _: &'a str) -> Tok { Tok::Plus }
# }
#
use tokora::rowan::Language;
use tokora::{
  Context, CstEmitter, Fatal, Input, Limits, PResult, ParseInput,
  combinator::node,
  cst::{CstProfile, KindValidator, LosslessContext, parse_lossless},
};

// The dialect's whole u16 kind space: token images, then the node kind, then bookkeeping.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u16)]
enum K { Num, Plus, Expr, Error, Gap, Root }

// The sink-side mapper: committed tokens enter the tree through this one match.
fn map_token(kind: Kind, _: &str) -> u16 {
  (match kind { Kind::Digit => K::Num, Kind::Plus => K::Plus }) as u16
}

// The dialect's CST profile: the mapper, the predicate that names the whole kind space
// (every discriminant up to `Root`), and the two bookkeeping kinds.
fn profile() -> CstProfile<Kind> {
  CstProfile::new(
    map_token,
    KindValidator::new(|k| k <= K::Root as u16),
    K::Error as u16,
    K::Gap as u16,
  )
}

// Rowan's raw <-> typed bargain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Lang {}
impl Language for Lang {
  type Kind = K;
  fn kind_from_raw(raw: tokora::rowan::SyntaxKind) -> K {
    const KINDS: [K; 6] = [K::Num, K::Plus, K::Expr, K::Error, K::Gap, K::Root];
    KINDS[raw.0 as usize]
  }
  fn kind_to_raw(k: K) -> tokora::rowan::SyntaxKind { tokora::rowan::SyntaxKind(k as u16) }
}

// What the productions ask of their context: the lexer, the error, an emitter that hears of nodes.
trait Tree<'a>:
  Context<'a, Lexer = CharLexer, Error = Error, Emitter: CstEmitter<'a, CharLexer, Error>>
{
}
impl<'a, C> Tree<'a> for C where
  C: Context<'a, Lexer = CharLexer, Error = Error, Emitter: CstEmitter<'a, CharLexer, Error>>
{
}

// One `Expr` node around every token that the parse inside takes. Driven through
// `parse_input` this is the UP-FRONT bracket: `cst_start` opens the node, and the exit closes
// it either way — `cst_finish` here, `cst_demote` had the parse inside failed. Both exits are
// appends, which is exactly why a rolled-back branch leaves nothing behind.
fn expr<'a, C: Tree<'a>>(inp: &mut Input<'a, C>) -> PResult<'a, (), C> {
  node(K::Expr as u16, |inp: &mut Input<'a, C>| {
    // Each token that is taken is told to the sink, which records a `Token` event for it.
    while inp.next()?.is_some() {}
    Ok(())
  })
  .parse_input(inp)
}

// Build the WHOLE node speculatively, then decline: every event that the branch buffered — the
// node's start, the takes, its finish — is cut away by the one mark. Then build it again, for
// keeps.
fn decline_then_parse<'a, C: Tree<'a>>(inp: &mut Input<'a, C>) -> PResult<'a, (), C> {
  let declined: Option<()> = inp.attempt(|inp| {
    expr(inp).ok()?;
    None // the branch did real work; declining takes all of it back
  });
  assert!(declined.is_none());
  expr(inp)
}

type Cx<'a> = LosslessContext<'a, CharLexer, Error, Fatal>;

let src = "1+2";

// Straight drive. The driver mints the sink from `src` itself, so the buffer the tree's
// text comes from and the buffer the parse reads are the same argument of the same call.
let (straight, parsed) = parse_lossless::<Cx<'_>, _, _>(
  src,
  (),
  Fatal,
  profile(),
  Limits::DEFAULT,
  expr,
);
parsed.unwrap();
let (green_straight, _) = straight.finish(K::Root as u16);

// Same source, through the declined speculation.
let (backtracked, parsed) = parse_lossless::<Cx<'_>, _, _>(
  src,
  (),
  Fatal,
  profile(),
  Limits::DEFAULT,
  decline_then_parse,
);
parsed.unwrap();
let (green_backtracked, _) = backtracked.finish(K::Root as u16);

// The declined branch left NO phantom: the two green trees are byte-identical.
let green = green_straight.unwrap();
assert_eq!(green, green_backtracked.unwrap());

// And the round-trip law holds — the reason to build a CST at all.
let tree = tokora::rowan::SyntaxNode::<Lang>::new_root(green);
assert_eq!(tree.text().to_string(), src);

// The structure is the grammar's: Root > Expr > [Num "1", Plus "+", Num "2"].
let expr_node = tree.first_child().unwrap();
assert_eq!(expr_node.kind(), K::Expr);
assert_eq!(expr_node.children_with_tokens().count(), 3);
```

Had the declined branch's events *not* rewound, the backtracked tree would carry a phantom `Expr` and
a duplicate run of tokens, and both the byte-identity assertion and the round-trip would fail. They
hold because one checkpoint mark pinned the event log, the diagnostics, and the cursor to the begin
point, and one rewind released all three from it — the tree rewound for free.

## Where to go next

This chapter is the last of Part III's four seams onto the one engine:

- **The mark the sink rides** — the [checkpoint chapter](super::arch_checkpoint_rewind), where
  the composition developed above was first sketched.
- **The emitter the sink wraps** — the [emitter chapter](super::arch_atomic_emitter).
- **The tutorial, end to end** — building a real GraphQL-shaped CST with the `node` combinators, the
  typed tree views, recovery error-nodes, and the round-trip oracle, without ever touching an event:
  [chapter 16](super::ch16_lossless_cst).
- **The flat catalog** — every `node` combinator, the marks, and the emitter surface as terse
  reference entries: the [combinator reference](super::ref_combinators) and the
  [errors, emitters & context reference](super::ref_errors_emitters_context).
