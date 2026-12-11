//! Conformance test kit for custom [`Lexer`] implementations.
//!
//! Provides [`Harness`], a builder that drives a lexer against
//! the [`Lexer`] contract — replay identity, state-resume faithfulness, monotone
//! progress, item positions, sticky exhaustion, span/slice coherence, optional gap-free
//! tiling — and, through the input machinery, a set of deterministic save/peek/drain/restore
//! schedules. Requires the `conformance` feature, which implies `alloc` — **not** `std`: the kit
//! allocates but needs no operating system, and it builds on a no-std target. Reading it as
//! `std` is how `core`-only items get imported through the crate's `extern crate alloc as std`
//! alias, which resolves under `--all-features` and fails on the `conformance`-alone leg.
//!
//! Two smaller kits sit beside it, documented at the end of this page: [`CacheHarness`] for
//! custom [`Cache`](crate::cache::Cache) implementations ([the cache kit](self#the-cache-kit)),
//! and [`assert_binds_source`] / [`assert_forwards_bound_source`] for emitters that bind a source
//! ([the source-binding emitter kit](self#the-source-binding-emitter-kit)).
//!
//! tokora's input machinery (prefix replay after a checkpoint restore, cache
//! truncation, re-lexing a rewound region on demand) relies on the properties written
//! down in the [`Lexer`] contract. This module ships [`Harness`],
//! a small builder that
//! **drives a lexer against that contract** and panics — with precise context — on the
//! first violation. It is a test tool: assert-with-context is the intended failure
//! mode, so custom-lexer authors run it from their own `#[test]`s.
//!
//! # What it checks
//!
//! **Trait tier** — driving the [`Lexer`] surface directly:
//!
//! 1. **Replay identity** — two fresh `L::new(src)` runs produce the identical
//!    token/error + span + slice sequence, to exhaustion. **Identical by value**: the whole
//!    [`Token`], the whole [`Token::Error`], never a rendering of either and never the token's
//!    [`kind`](Token::kind) standing in for the token. That is what
//!    [`run`](crate::conformance::Harness::run)'s two `PartialEq` bounds buy, and what a green
//!    from it did not mean before 0.10.0 — see `run`'s own docs for who pays.
//! 2. **State-resume faithfulness** — for *every* position `k`, capturing the lexer
//!    [`State`](crate::state::State) there and resuming with
//!    `L::with_state(src, saved)` + [`bump`](crate::Lexer::bump) to `k`'s offset
//!    reproduces the original suffix from `k`. This is the prefix-replay assumption
//!    verbatim (position is threaded via `bump`, not encoded in `State`). It is checked
//!    **chained** too: a lexer rebuilt after every item, errors included, from the state and
//!    offset the rebuild before it left, as the input layer rebuilds under an emitter that
//!    rejects lexer errors, must reproduce the run one item per rebuild.
//! 3. **Monotone progress** — span starts are non-decreasing, every item's span is
//!    nonempty (`start < end`), and the run terminates within a generous multiple of
//!    the source length (an anti-hang guard so the kit itself never spins).
//! 4. **Sticky exhaustion** — after [`lex`](crate::Lexer::lex) returns `None`, further
//!    calls keep returning `None`; and the **span survives that exhaustion** —
//!    [`span`](crate::Lexer::span) keeps answering, well-formed, with the lexer's final
//!    position (at least the last item's end, or the offset a rebuilt lexer started from, and at
//!    most the source length), over a range the source can slice, and answers the same on every
//!    later call and after every later `None`. It is checked wherever a lexer the kit drives
//!    returns `None`. The input layer reads that value at two sites, so an unspecified one is not
//!    academic: a `to`-shaped scan commits there at end of input, and the partial-input frontier
//!    reports `Incomplete(offset)` from it — the offset a refill driver resumes at.
//! 5. **Span / slice coherence** — every item's [`slice`](crate::Lexer::slice) equals
//!    the source over its [`span`](crate::Lexer::span), and spans lie within bounds.
//! 6. **Gap-free tiling** (optional, [`lossless`](crate::conformance::Harness::lossless)) — consecutive
//!    spans abut, the first starts at `0`, and the last ends at the source end. Off by
//!    default, since a syntactic lexer legitimately skips trivia.
//! 7. **Read-frontier purity** — [`read_frontier`](crate::Lexer::read_frontier) answers the same
//!    on every call within an item's window, and asking does not move the lexer. The *value* it
//!    reports is checked by the partial tier below, not here; this checks only that it is a read
//!    rather than a scan.
//! 8. **Item positions** — no two items stand at one position: every item, a lexer error
//!    included, starts at or after the end of the item before it, or the position the lexer
//!    started from, and ends after it. So token starts strictly increase, and an item that ends at
//!    the end of the source is the last. Every item a lexer the kit drives produces is held to it,
//!    with checks 3 and 5, against the position that lexer started from and the buffer it lexes.
//!    Once more where the run ended, a lexer resumed with the state and offset the run ended at
//!    must produce nothing — both after a fresh run and after the final link of the chained
//!    rebuild — and [`run_refill`](crate::conformance::Harness::run_refill) probes that replay
//!    after ordinary exhaustion too. For a lexer mode the parser enters explicitly via
//!    [`InputRef::set_state`](crate::InputRef::set_state) rather than by scanning,
//!    [`run_from`](crate::conformance::Harness::run_from) drives the same trait-tier suite from a
//!    caller-supplied `(offset, state)` pair. Tagged `token-position`. See the [`Lexer`] contract
//!    for the offsets the input layer takes for places in the stream.
//!
//! The kit drives every lexer of the trait tier, [`run_from`](crate::conformance::Harness::run_from),
//! the refill tier, and the `Input` sessions of the partial and integration tiers through one
//! private observing type, and nothing outside that module touches the raw lexer: every item is
//! checked before anything reads it, and every span a `None` leaves before anything bumps to or
//! reports it. Spans are compared by their start offset, their end offset, and the whole span
//! value together, so neither width-only span equality nor endpoint-only comparison can hide a
//! difference.
//!
//! **Integration tier** — driving an `Input` session through the machinery itself over
//! a fixed set of named, deterministic save/peek/drain/restore schedules
//! (`peek-heavy`, `save-early-restore-late`, `drain-then-restore-across-cache`,
//! `nested-savepoints`) and requiring every schedule to observe the layer the way the straight
//! drain did: the same **committed tokens** and the same **raised lexer errors**, both by value.
//! The straight drain's tokens are additionally required to equal the raw-lex tokens up to the
//! first limit trip, where the layer stops and a raw lexer may go on. No randomness — the
//! schedules are enumerated.
//!
//! The two arms are compared as two sequences rather than as one interleaved stream, and the
//! error arm is not cross-checked against the raw lexer. Both are facts about the input layer,
//! not weaker claims: a `peek` reports a refusal the moment it lexes the region, so where an
//! error sits *between* two committed tokens varies by schedule on a conforming lexer; and the
//! layer reports each refused region once, keyed on its end, so what it raises is its own
//! sequence and not a copy of the lexer's. See `check_integration`.
//!
//! **Partial-input tier** (`run_partial`, a separate entry point for
//! `usize`-offset `str` / `[u8]` sources) — driving the input in
//! [`Partial`] mode over **every split point** and requiring
//! chunked-equivalence under the frontier rules: a non-final drain of each prefix yields a
//! **prefix of** the complete-parse items before the cut and always ends incomplete, while a
//! final drain of the whole source reproduces the complete parse **exactly**. Catches lexers that
//! are unfaithful under truncation (item identity depending on input beyond `(state, offset)`),
//! and it is what falsifies a wrong
//! [`read_frontier`](crate::Lexer::read_frontier) — including a wrong
//! [`SCAN_LOOKAHEAD`](crate::Token::SCAN_LOOKAHEAD) claim behind the logos
//! adapter.
//!
//! **Refill tier** (`run_refill`, the same `usize`-offset sources, plus a caller-supplied
//! [`RefillDriver`]) — carrying a
//! `(state, offset)` pair — the [lexer state](crate::state::State) and the position it was left at
//! — from the end of one buffer into a **grown** buffer and lexing on there, which is what a
//! refilling driver does and what neither tier above covers.
//! `run_partial` drives every prefix with a **fresh** lexer, so no `L::State` ever crosses a cut;
//! check 2 above carries state but resumes over the **same** source. The distinction is not *does
//! state survive* but ***does state survive a change of buffer***, and that is the mode
//! `Incomplete` exists for. It drives the [`Lexer`] surface directly —
//! [`with_state`](crate::Lexer::with_state) + [`bump`](crate::Lexer::bump) over a longer source —
//! because the input layer has no offset-resuming constructor to hand a carried state to, and each
//! leg is bounded by the same per-loop item budget the trait-tier checks carry, for the same
//! reason: the counter and the [`lex`](crate::Lexer::lex) call are in one loop body. What lives in
//! that gap is a lexer that forgets, at end of input, what it was in the middle of — a comment, a
//! string, a multi-byte prefix — and whose next buffer therefore starts in the wrong mode.
//!
//! The **cuts** are derived, as everywhere else here; the **buffers** are not, and cannot be. A
//! `L::Source` is `?Sized`, so the kit cannot own one, and every item a leg produces borrows its
//! slice for the corpus lifetime, so a buffer the kit allocated per leg could not outlive the leg
//! that made it. The caller therefore supplies a driver, which answers where one of its chunks may
//! end and what buffer that chunk lives in as **one** question — because the thing that produces
//! chunks is the thing that knows where a chunk may end. It is a required argument so that
//! [`SameAllocation`], which drives every leg over one buffer
//! and therefore tests a change of *length*, is a choice somebody wrote rather than a default they
//! inherited; and the run hands back a
//! [`RefillCoverage`] so that a narrow chunk rule is a number
//! rather than a silence. Both shipped drivers derive their buffers by indexing the source, so both
//! are confined to a [`SemanticPrefix`] source — a sealed
//! promise, because a promise the kit cannot check is not one a caller may make on its behalf.
//! See [`run_refill`](crate::conformance::Harness::run_refill).
//!
//! What this tier will **not** drive is a refill past a **terminal** stop. A failing
//! [`Lexer::check`] is the crate's terminal predicate, and the input layer ranks it ahead of the
//! partial-input holdback: it emits the item, latches its poison boundary and never
//! refills, so the document ends there. A schedule reaching one therefore stops and certifies
//! nothing — the alternative would be to withhold the trip and re-lex it on a buffer production
//! never reaches, which is a pass for a transition that does not exist. Those schedules are counted
//! in the certificate, and an input made only of them is refused.
//!
//! Both tiers that drive an `Input` are bounded by a single non-rewindable counter per input,
//! `LexTally`, and not by the item budgets their drain loops also carry. The rule is that **a
//! budget bounds only the loops that increment it**: between a drain loop and the `Lexer::lex` call
//! sit `InputRef::next`/`peek` and the scanner's own loop, neither of which the kit owns, and the
//! input layer builds a fresh lexer for every one of those calls — so an item budget per drain and
//! an attempt ceiling per lexer instance are both restarted by a loop underneath them. The private
//! `LexTally` carries the full statement, the argument for why the tier entry is the last boundary
//! available, and why the counter cannot be refunded by a checkpoint restore.
//!
//! An **item** is a committed token *or* a lexer error the input layer raised, and both halves are
//! load-bearing: the layer lexes bytes and then either commits or refuses, and truncation can turn
//! one into the other. A tier that compared only tokens could not see the error arm at all — a
//! refusal leaves no token behind, so a lexer that errors on a truncated prefix and tokenizes the
//! full input showed up as "nothing yielded yet", which is a legal prefix.
//!
//! Both arms are compared on **value**, and this is the rule for *every* tier rather than for
//! this one: a token contributes its kind, its span and the **token itself**; an error contributes
//! that it *was* an error, its span and the **payload itself**. Not a rendering — both
//! `run` and `run_partial` ask for `PartialEq` on the token and the error and compare the values,
//! because a `Debug` string is neither injective (two payloads can render alike, so a real drift
//! passes) nor stable (a rendering carrying an address or a counter fails on a conforming lexer).
//! Comparing only the token's *kind* had the same shape on the other arm: a payload decided by a
//! byte that has not arrived kept its kind and its span, so both runs passed while the value a
//! parser callback receives changed. The trait tier held the weaker key for one release longer
//! than the partial tier did, and that gap was #269.
//!
//! Nothing from the *diagnostic* channel is compared: no rendered message, no
//! [`Severity`](crate::emitter::Severity), no label stack.
//!
//! The non-final leg asks for a *prefix*, not equality, because **over-withholding is sound**: a
//! lexer that reports reading past what it emits withholds more than the pre-0.10.0 span rule did,
//! and one that reports [`Unbounded`](crate::ReadFrontier::Unbounded) withholds everything until
//! the stream is sealed. Requiring equality would fail every conforming lookahead lexer. The final
//! leg is where full equality is pinned. That relaxation is also why the items have to carry
//! errors: once the length may legitimately be short, "withheld" and "reported and thrown away"
//! are the same observation, and only an arm the harness *records* can be told apart.
//!
//! # Violation posture
//!
//! A failing check is a bug in the *lexer* (or a mismatch with the documented
//! contract), surfaced loudly. The kit never mutates the lexer's behavior; it only
//! observes and asserts.
//!
//! **The kit reports exactly what it established — no more and no less.** Those are one rule with
//! two halves, and both halves are enforced in the machinery every comparison is built from
//! rather than at the sites that draw verdicts from it.
//!
//! **No more: it never reports a failure that is a fact about a value type rather than about the
//! lexer.** Every verdict here rests on an equality the kit does not own. [`PartialEq`] promises
//! symmetry and transitivity but **not** reflexivity, so a payload holding an `f64` that can be
//! `NaN` is not equal to itself — and [`Eq`] and [`Ord`] *do* promise reflexivity while nothing
//! checks the promise, so a `Kind`, a span, an offset or a source slice can break it too. The
//! guarded population is therefore **every** equality any tier draws a verdict from, and it is
//! defined by construction rather than by a list: a comparison is built by `compare_by`, its
//! answer names the **component that decided it**, and building it is the only way to reach either
//! a verdict or a refusal. Once such a comparison has already failed, the kit asks whether *that*
//! operation is equal to itself, and a side whose is not gets a refusal tagged
//! `non-reflexive-payload` naming the component and the obligation, instead of a verdict whose
//! expected-vs-got renders identically on both sides (#295). The obligation is unchanged and is
//! the caller's: such a type hand-writes the impl that says what equality means for it.
//!
//! **No less: it never withholds a verdict it did establish.** Some differences rest on no caller
//! equality at all — a difference at the **discriminant** (an item that is a lexer error on one
//! side and a committed token on the other) or in item **count** — and a component comparison over
//! two values that each equal themselves is sound too, which is the ordinary case and the whole
//! population of honest failures. All of those are **conclusive**, and a conclusive difference
//! outranks an inconclusive one wherever both are available: the first inconclusive difference is
//! retained as a fallback while the search continues into the remaining components of the item,
//! the later positions of the stream, the item count, and — where a law is decided by two whole
//! answers rather than by components — the second arm of the integration tier's observation and
//! the second half of a prefilled peek's buffer. It is reported only if nothing conclusive is
//! found anywhere. `Ranking` carries that rule and the argument for it.
//!
//! The search is bounded by one **verdict**, and that is the honest edge of it. Two checks under
//! two different tags are two laws, and the kit keeps its assert-with-context posture across
//! them: a refusal at replay identity ends the run without asking what state-resume would have
//! said. Widening that would make the harness accumulate failures instead of stopping at the
//! first, which is a different tool from the one this module says it is.
//!
//! Both halves were learned from the same failure, one direction at a time. Answering `false` and
//! then scanning the whole item for a non-reflexive value asked a different question from the one
//! the comparison had asked, and hid the truncation nonconformance the partial tier exists to
//! report behind a refusal saying the kit had convicted the lexer of nothing. Stopping at the
//! first difference reached hid a decisive item count behind a `NaN` at position 0, and a
//! corrupted `L::State` behind a `NaN` in the token beside it.
//!
//! # The cache kit
//!
//! Conformance test kit for custom [`Cache`](crate::cache::Cache) implementations.
//!
//! ## Why this exists
//!
//! `Cache::rewind` used to be part of this trait, and it could not be implemented correctly from
//! what it was given: the method received a `&Checkpoint`, whose public surface is the cursor and
//! the state, while the datum its own documentation named — which entries were pushed after the
//! save — is crate-private. A third-party implementation had no way to be right, and one that
//! tried over-dropped pre-save lookahead: the region then re-lexes, so limit budgets are
//! re-burnt, instrumentation doubles, and poison can latch at a position the original lineage
//! never reached.
//!
//! So the method is gone and the geometry moved into the input layer, which has both halves of
//! the facts. What is left for a cache to uphold is a **queue contract** — and a contract that
//! only exists as prose is a contract nobody can check. This kit is its executable form: build a
//! [`CacheHarness`] over a source your lexer can read and call [`run`](CacheHarness::run). It
//! panics, with precise context, on the first violation.
//!
//! ## What it checks
//!
//! The kit's fundamental observable is the **cached entry** — the triple
//! (`L::Span`, `L::Token`, `L::State`) that a [`CachedToken`](crate::cache::CachedToken)
//! carries. Wherever a check reads an
//! entry back out of a cache — through `front`, `back`, `pop_front`, `pop_back`, `peek`,
//! `peek_one`, the token a refused push hands back, `push_many`'s overflow, or the entry a
//! `pop_front_if` predicate is given — all three components are compared, componentwise, against
//! what the kit stored at that position, each with its own message.
//!
//! The `L::State` half is the one with teeth. It is what the input layer restores a lexer
//! **from**: `InputRef::lexer` rebuilds the lexer at the lookahead frontier out of the state the
//! newest retained entry carries ([`crate::Lexer::with_state`] + [`crate::Lexer::bump`]), and
//! the rollback path reads the same field off the entries
//! `pop_back` hands out. A cache that returns the right spans beside the wrong states is not a
//! cosmetic failure: a span-only kit **passes** it, in full, and it then corrupts every restore
//! that resumes from it (#183).
//!
//! Each check is one law from the [`Cache`](crate::cache::Cache) trait contract:
//!
//! 1. **Empty invariants** — a fresh cache is empty on every observable at once: `len` 0,
//!    `is_empty`, no `front`/`back`, nothing to pop, no `span`, an empty `peek`.
//! 2. **`RETAINS_FRONT` honesty** — a cache that declares `true` must accept a `push_front` into
//!    an empty cache: both into a *fresh* one, where that push is the first operation the cache
//!    ever sees, and into one that has been used and emptied. (The input layer compiles its
//!    parked-slot fallback *out* on that declaration, so a cache that declares it and then
//!    refuses is losing tokens.) The *law* underneath — an empty cache with capacity accepts a
//!    front push, because a push is refused only by a full one — belongs to check 5 and is driven
//!    for **every** nonzero capacity whatever the declaration says. What this check adds is what
//!    the declaration costs.
//! 3. **FIFO append and exact length** — `push_back` places each token after every resident one;
//!    `len` is exactly the resident count and `remaining` exactly how many more `push_back`s will
//!    be accepted, at every step; and a refused push **returns the token unchanged** and leaves
//!    every observable untouched. `is_empty` is checked against the same residency here too, not
//!    only at check 1's fresh cache: `is_empty` is a *default* method (`len() == 0`) a fixture
//!    can override, and check 1 alone only ever calls it where `len` has already established the
//!    answer is `true` — a constant-`true` override was otherwise indistinguishable from a
//!    correct one at every OTHER residency this kit drives.
//! 4. **Order** — `pop_front` removes the oldest and `pop_back` the newest, and `front`/`back`
//!    view those same two entries without removing them. The input layer's restore path is built
//!    on the `pop_back` half. `front`/`back` are read **themselves**, at every residency the kit
//!    builds, and not only through `front_span`/`back_span`: those two are *default* methods
//!    derived from these, but a cache is free to specialize them off a head and tail index, and
//!    then the entry a caller reads — the one carrying the token and the `L::State` a restore
//!    resumes from — can name a different slot than the span accessor does.
//! 5. **`push_front` prepends** — before every resident entry, with the same refusal
//!    round-trip, and the same requirement that a refusal be **warranted**: a push is refused
//!    only by a full cache, on this arm exactly as on `push_back`'s. The prepend order is
//!    checked in **full**, not at its two ends: the resident sequence is drained after each
//!    accepted prefix — from the front, and then from the back, since every other `pop_back` the
//!    kit drives runs against a cache `push_back` filled from empty, and a tail index a prepend
//!    invalidated is wrong only on a residency a prepend built — because a `push_front` that
//!    lands its token at the front and permutes what
//!    is behind it has the right front, the right back and the right length. The two arms are
//!    also **interleaved**, not run one after the other: a mixed residency built as one
//!    `push_back` and then every `push_front` never once puts an append after a prepend, so a
//!    cache whose append computes its slot from a head index a prepend has since moved is
//!    correct in every sequence the rest of the kit builds. And the refusal law
//!    is driven at the **empty** cache too, at every nonzero capacity — the one state the
//!    prepend driver cannot reach, because it has to seed the cache with a `push_back` before
//!    there is anything to prepend before. And it is driven at **capacity 1**, where the seeding
//!    push fills the cache and so every front push after it is refused: the prepend order is not
//!    observable at that capacity, but the refusal is the only thing observable there, and no
//!    other check reaches a refused push on this arm — check 3 drives the round-trip for
//!    `push_back`, and the two accepted-front-push checks never see one refused.
//! 6. **Bounded, pure `peek`** — appends exactly `min(len, the buffer's REMAINING capacity at
//!    call time)` entries, oldest first, each resident token once, leaving whatever the buffer
//!    already held untouched; changes no observable; and answers identically when called twice
//!    on an unchanged cache. Driven against an empty buffer *and* against a prefilled one — both
//!    are real. Remaining and total capacity are the same number only while the buffer is empty,
//!    which is what the real call site hands over on a cache hit or an overflow-free fill;
//!    otherwise it hands over a prefilled one, already holding the parked token or staged
//!    overflow. The prefilled driver sweeps **every prefix
//!    depth** the window can hold, from one entry to a buffer with no room left, rather than
//!    fixing one: at a single depth a `peek` that is correct behind that prefix and wrong behind
//!    a deeper one is indistinguishable from a conforming one. The whole of it is driven at
//!    **every residency**, from a full cache down to one drained empty, since at
//!    `len == capacity` a `peek` bounded by the backing store and a `peek` bounded by the live
//!    run are the same number — and each residency is reached from **both ends**, by
//!    `pop_front` and by `pop_back`, since removed entries a cache fails to clear sit ahead of
//!    the live run on the first path and behind it on the second, and only the sweep that drains
//!    that end reads them. `pop_back` is the input layer's restore path. The whole of it is then
//!    driven once more against **one instance**, peeked in full and then popped and re-peeked at
//!    every residency down to empty — because a sweep that builds a fresh cache per residency
//!    only ever asks a cache its FIRST question, and a `peek` that memoises its first answer and
//!    serves it after later pops is pure, is correct at the residency it latched, and is
//!    otherwise invisible. Those pops are the only ones in the kit that run on an already-peeked
//!    instance, so the **entry** each of them returns is compared there too: a `peek` that leaves
//!    a cached lookahead frontier behind and lets a later pop report its `L::State` out of that
//!    instead of out of the entry it removed keeps every span and every residency correct, and
//!    hands the caller a lexer position no entry ever had. And the bound and order are read through **three window types**, not
//!    one: `peek` is generic over `W` and may read `W::CAPACITY` off it, so a single fixed window
//!    leaves a branch on that parameter unreachable — the single-slot fast path the trait invites
//!    (`peek_one`'s default body is `peek::<U1>`), and the truncating path a cache takes when the
//!    residency does not fit in the window, which never runs while the window is as wide as every
//!    residency driven. Sweeping the prefill depth does not stand in for this: that varies the
//!    room LEFT in the buffer, not the type. The prefilled half is also driven with the buffer's
//!    entries **before** the residency in source order, not only after it: that relation was one
//!    fixed value in every prefilled call the kit made, and the value it was fixed at is the
//!    inverse of the real one — the peek fill pushes the parked token first, because the parked
//!    token is the front of the stream. Both are now driven, and they catch different things: a
//!    `peek` that sorts or merges the buffer by span is caught by the *later* arrangement, where
//!    a correct append leaves the buffer unsorted, and a `peek` that reads the buffer as a prefix
//!    of its own run and skips an entry it decides the caller already holds can only act in the
//!    *earlier* one. `peek_one` agrees with
//!    `front`, answers nothing where there is no front, and — like `peek` — answers **the same
//!    on a second call** against an unchanged cache: it takes `&self`, so the two calls are the
//!    same question.
//! 7. **`clear`** — returns the cache to the check-1 state, AND the cache stays usable
//!    afterward: it is refilled with `cap` fresh pushes and checked against check 3's oracle,
//!    so a `clear` that empties the cache but also permanently disables it (poisons it, zeroes
//!    its capacity) does not pass by never being asked to accept another token.
//! 8. **`span`** — the combined span runs from the front entry's start to the back entry's end,
//!    swept at every residency check 6 sweeps (full, and partially drained from both ends), not
//!    checked once against a freshly filled cache: a `span` that is correct immediately after a
//!    fill and stale after any pop is indistinguishable from a conforming one at the one
//!    residency a single check reaches.
//!
//!    Checks 6 and 8 are then both re-run against a **rotated** residency — drained off the front
//!    and topped back up to capacity — because those two are the operations that WALK from the
//!    head, and a ring's live run only ever wraps past the end of its backing array when
//!    something is pushed *after* something was popped. Every other residency the kit builds
//!    starts from an empty cache and only shrinks, so the classic missing `% capacity` truncates
//!    by zero at all of them. `front`, `back` and the pops name a single slot rather than walking
//!    to one, and an index that names the wrong slot is already caught by the residency oracle.
//! 9. **`pop_front_if` / `try_pop_front_if`** — the predicate sees the front entry and nothing
//!    else; a `false` (or `Err`) answer removes nothing and leaves every observable untouched; a
//!    `true` (or `Ok(())`) answer removes exactly the front entry, matching what a bare
//!    `pop_front` would return from an identically filled cache. Against an empty cache, both
//!    answer `None` and the predicate never runs at all — there is no front to hand it. The
//!    predicate's **argument** is recorded and compared at **every arm that runs it** — both
//!    methods, and the DECLINING answer as well as the accepting one. Throwing the argument away
//!    in a closure, or filing a `pop_front_if` site that answers `None` under "absence is the
//!    law" — a classification made on what the call RETURNS, when what makes these two methods
//!    different is that they hand an entry to caller code BEFORE they know what to return — would
//!    let an override that ran the caller's validation predicate against `back()`, and then
//!    produced the conforming return and the conforming residency, satisfy all of it: a cache
//!    whose caller-supplied predicate decides whether to remove or retain the front on the
//!    strength of unrelated lookahead, certified by a check whose own prose named the property it
//!    was not testing.
//! 10. **`push_many`** — accepts tokens in order until the cache is full, then hands the
//!     remainder back through the returned iterator, unchanged and in the order they arrived.
//!
//! The kit adapts to capacity: it runs every check a cache of that capacity can express, so the
//! capacity-0 `()` cache, the capacity-1 `Option` cache and an arbitrarily wide ring are all
//! driven by the same call.
//!
//! **Both constructors.** `Cache` has two — [`new`](crate::cache::Cache::new) and
//! [`with_options`](crate::cache::Cache::with_options) — and the kit builds with the first. Hand it
//! [`also_built_by`](CacheHarness::also_built_by) and it runs the whole contract a second time
//! against caches the second one builds, re-reading the capacity from each pass so the two may
//! differ, and tagging every message with which constructor it is talking about. It cannot reach
//! `with_options` on its own: [`Options`](crate::cache::Cache::Options) is an associated type the
//! kit has no way to fabricate a value of.
//!
//! **`Clone`, for a cache that has it.** The contract's `Clone` law — a clone is an independent
//! snapshot of the queue — binds only a cache that implements `Clone`, which is what a
//! [look-ahead](crate::InputRef::look_ahead) requires of one. So it has its own entry,
//! [`run_clone`](CacheHarness::run_clone), bounded on `Clone`, and `run` asks nothing of a cache
//! but `Cache`. At every residency from empty to full it clones a filled cache and drains the
//! clone, comparing every entry, the length and `remaining`, and it checks the original is as it
//! was. Then it checks the two are independent: it drains or clears one handle, then the other,
//! and the one left alone must still hold every entry in order. It makes the same two passes
//! `run` makes.
//!
//! ## What it deliberately does not check
//!
//! **Whether `with_options` honours the options it was given.** The pass above certifies that a
//! `with_options`-built cache obeys the whole contract, which is what catches the shapes that
//! matter — one that comes back non-empty, or that reports a capacity it will not honour. What
//! no oracle generic over `L` and `C` can check is the *relation* between the options and the
//! cache: `Options` is opaque, so a `with_options(16)` that hands back a capacity-3 cache is
//! internally consistent, and internally consistent is all the kit can see. That relation is the
//! implementor's to test, in a test that knows what the options mean.
//!
//! **The zero-re-scan law** (a probed closer is committed exactly once, cache-independently, in
//! any capacity) is an *input-layer* law, not a queue law: its oracle drives `probe_close` and
//! `commit_probed`, which are crate-internal, and reaching it through public API needs a
//! delimited grammar that a kit generic over `L` cannot synthesize. It is covered in-tree
//! instead, at the mechanism level and through the `separated` driver, over capacities 0, 1, 3
//! and 8 — see `commit_probed_lexes_the_closer_once_under_every_cache` and
//! `tests/probe_close_no_rescan.rs`. Said here rather than implied by omission.
//!
//! **A `peek` bounded by the buffer's TOTAL capacity, when it discards the overflow in
//! silence.** Check 6 states the bound as the buffer's *remaining* capacity and drives it with a
//! prefilled buffer, which is the only shape where remaining and total differ at all — but a
//! cache that reads the wrong one and then simply ignores what `push_back` hands back is
//! **provably invisible** to this kit, and to any caller of the `Cache` trait.
//!
//! Two facts make it so. `ArrayDeque::push_back` on a full deque returns the value and
//! leaves the deque *unmodified*, so an over-count leaves no trace in the buffer; and the
//! arithmetic collapses — with `W` the buffer's capacity, `P` what it already holds and
//! `R = W - P` the room left, a `peek` that pushes the oldest `min(len, W)` entries in order
//! lands `min(min(len, W), R) = min(len, R)` of them, which is the correct count, in the correct
//! order, for **every** `len`, `W` and `P`. No window size, prefill depth or cache capacity the
//! kit could choose separates the two, `peek` takes `&self` so there is no residency to differ,
//! and the surplus entries are dropped inside the cache where the kit has no hook. There is
//! nothing left to assert on.
//!
//! So the kit does not claim to catch it. What it does claim, and checks, is the observable half
//! of the same law: a `peek` that **writes over** the entries the buffer already held, rather
//! than appending behind them, fails check 6 — that one has a consequence, and the prefilled
//! driver is what exposes it. `cache/tests.rs` pins both halves: one fixture that the kit
//! catches, and one silent total-capacity fixture that the kit is asserted to **accept**, so
//! this paragraph stops being true the moment that assertion starts failing.
//!
//! **What an empty cache's `pop_front_if`/`try_pop_front_if` predicate is SHOWN, if it wrongly
//! runs at all.** These two methods are the only ones on `Cache` that hand an entry to caller
//! code, and they do it before they know what to return — so for them a `None` return is not
//! evidence that nothing was handed over. Every arm the kit drives against a *non-empty* cache
//! therefore records the predicate's argument and compares it, the declining arm included. The
//! two empty-cache probes do not: their law is that the predicate must **never run**, which is
//! asserted directly, and a cache that runs one has already failed on the louder violation. What
//! the kit does not then say is which entry it conjured to run it with. No cache is certified
//! because of this — reaching the case requires failing the check — and it is written down here
//! rather than left implied, because the round that closed the declining arm found it by
//! noticing that exactly this sentence had never been written for it.
//!
//! **The non-panicking restore path** cannot be checked by running code: the input layer calls
//! `pop_front`, `pop_back`, `clear`, `front`, `front_span` and `len` from guard drops that may
//! run mid-unwind, where a panic aborts the process. A test cannot survive its own witness. The
//! law is on the trait; this kit exercises those six operations so a panicking one fails *here*,
//! in a test, rather than in a consumer's rollback.
//!
//! **A permutation of entries that are equal to begin with.** Every oracle compares the whole
//! entry — span, token and state — so a *substitution*, an entry that differs from the one the
//! kit stored at that position, is always caught. What no comparison can see is a permutation of
//! values that were already indistinguishable. The kit's discrimination is therefore exactly the
//! **pairwise distinctness of the tokens and the states your corpus carries**.
//!
//! Spans are pairwise distinct from every source, because `corpus` lexes successive items and
//! successive items occupy successive positions — so the ordering laws never lose discrimination,
//! whatever the kit is pointed at. Tokens and states are not free that way. A corpus of one
//! fieldless token variant has one inhabitant, so a token comparison over it is vacuous; a lexer
//! whose `L::State` is `()` — which is every logos `Extras` that was not given one — makes the
//! state comparison vacuous in the same way.
//!
//! A constant state is not a gap for **that** lexer: a single-valued state has nothing to be
//! re-associated with, so a cache cannot corrupt it. It is a gap for a cache **intended for
//! stateful lexers** and certified under a stateless one, which is the one combination this
//! paragraph exists to warn about. Certify such a cache under a corpus whose tokens and states
//! are pairwise distinct — see [`new`](CacheHarness::new) — and the entry comparison discriminates
//! every re-association a cache can make.
//!
//! ## Violation posture
//!
//! A failing check is a bug in the *cache* (or a mismatch with the documented contract),
//! surfaced loudly. The kit never mutates behaviour; it observes and asserts.
//!
//! # The source-binding emitter kit
//!
//! Conformance kit for emitters that **bind a source**.
//!
//! ## Why this exists
//!
//! [`Emitter::bound_source`] is a *defaulted* member. That is the right shape — its default,
//! `None`, is the true statement *"I bind no source"* for every emitter that only carries
//! diagnostics, which is 30 of the 31 core `Emitter` implementations in this crate and, as far
//! as the crate can measure, all of the external ones. A required member would force *an*
//! answer rather than the right one: a cargo-culted `None` written to silence a compile error
//! is byte-identical to a forgotten override, so requiring it buys a keystroke, not a thought.
//!
//! But a default that is right for the majority is wrong for the minority, and the minority
//! here is exactly the population that needs it: an emitter that **stores a source and slices
//! it later**. If such an emitter inherits the default, it compiles, it runs, and it silently
//! gives up the guarantee — the parse entry has nothing to compare, so a sink bound to a
//! foreign buffer is accepted and materializes a tree whose text came from one source and
//! whose structure came from another. Nothing downstream can see it: the event log is
//! byte-identical to one a legal single parse could produce.
//!
//! So the obligation is stated, and made runnable. This is the same answer the crate gives for
//! the [`Cache`](crate::cache::Cache) queue laws and the [`Lexer`] contract clauses: a
//! contract that only exists as prose is a contract nobody can check.
//!
//! ## What it checks
//!
//! 1. [`assert_binds_source`] — a source-binding emitter answers `Some`, and answers with the
//!    identity of the source it was actually given. An emitter that inherits the default fails
//!    here, which is the whole point.
//! 2. [`assert_forwards_bound_source`] — a *wrapper* around a source-binding emitter reports
//!    the same identity as the emitter it wraps. The `&mut U` blanket in this crate forwards
//!    it; a hand-written wrapper that forwards every emission but not this one disables the
//!    check for whatever it wraps, and that is invisible from inside tokora.
//!
//! ## Violation posture
//!
//! Assert-with-context, like the rest of `conformance`: these are test tools, run from the
//! implementor's own `#[test]`s, and a failure is a bug in the emitter.

// The cache harness and the emitter source-binding assertions. Their public path is
// `tokora::conformance::Item`: the submodule files stay private and the parent re-exports, so no
// public path is deeper than `tokora::<module>::<Item>`. The submodules stay `pub(crate)` so the
// crate's own paths into them keep resolving.
pub use cache::*;
pub use emitter::*;

pub(crate) mod cache;
pub(crate) mod emitter;

use core::cell::RefCell;
// `std` is `alloc` on a no-std build (`extern crate alloc as std`), and that is exactly the
// configuration `conformance` selects — the feature enables `alloc`, not `std`. So `Rc` comes
// through this alias and `RefCell` cannot: `cell` lives in `core`.
use std::{borrow::ToOwned, format, rc::Rc, string::String, vec, vec::Vec};

use crate::{
  Lexer, ReadFrontier, Slice, Source, Span, Token,
  cache::DefaultCache,
  emitter::Emitter,
  error::{Incomplete, MaybeIncomplete, UnexpectedTokenOf},
  input::{Complete, Cursor, Input, InputRef, Partial},
  span::Spanned,
};

/// Default anti-hang budget: a run may not exceed `8 * source_len + 64` items.
const DEFAULT_BUDGET_MULTIPLE: usize = 8;
/// Floor added to the budget so a short source still has generous headroom.
const BUDGET_FLOOR: usize = 64;
/// Full re-lexing passes of a source one drain of it may cost. See [`lex_attempt_ceiling`].
const ATTEMPTS_PER_DRAIN_MULTIPLE: usize = 4;
/// The largest per-unit multiple either budget knob honours —
/// [`Harness::budget_multiple`] and
/// [`CacheHarness::lex_attempts_multiple`](cache::CacheHarness::lex_attempts_multiple).
///
/// # A ceiling nobody arrives at is not a ceiling
///
/// Both knobs scale a per-source-unit multiple, and every ceiling either one feeds is compared
/// `>=` before its counter moves. Set one to [`usize::MAX`] and the ceiling it computes is
/// `usize::MAX` too — a value those comparisons *do* reach, but only after `usize::MAX` attempts,
/// which on a 64-bit target is not a refusal anybody is present for. The guard is then configured
/// into uselessness: an endless lexer spins for as long as the process lives, instead of reaching
/// the `lex-budget` refusal the knob's documentation promises. Under a `spent += 1; spent > limit`
/// order it would be worse than useless — the comparison genuinely never holds and the increment
/// overflows first — but a bound no run arrives at is the same absent guard either way.
///
/// So the multiples are bounded here, and every ceiling derived from one is computed with checked
/// arithmetic (see [`Harness::budget`] and `CacheHarness::corpus`) so that the *product* cannot
/// silently saturate either. What the cap costs is the ability to drive a lexer that emits more
/// than 65536 items per source unit — which is not a lexer this kit can tell apart from a
/// nonterminating one, and saying so is the honest limit. No conforming lexer pays it: every item
/// ends after the one before it, so a conforming run has at most one item per source unit.
///
/// # A cap is enforced by refusing, not by clamping
///
/// A clamp to this value *is* a silent lowering of the caller's budget: the kit would then refuse
/// the dense-but-finite lexer that fits the requested budget and not the clamped one, reporting it
/// as nonterminating — a finite lexer rejected, from a setting accepted without a word. So
/// both knobs panic above this cap and name themselves and this number, and a caller who needs
/// more is told the kit cannot certify it instead of being handed a verdict about their lexer.
/// Below `1` they still adjust silently: that direction only widens the
/// budget, and a wider budget cannot manufacture a failure.
///
/// # And a ceiling has to be one the arithmetic survives
///
/// The comparison is `>=` and it runs *before* the counter is incremented, on every counter here,
/// which is what keeps a ceiling at the top of a counter's range an enforced-but-useless one
/// rather than a destructive one: that many attempts pass and the next is refused.
/// `spent += 1; spent > limit` would overflow at such a ceiling before it compared — debug
/// panicking with the wrong message and release wrapping the count to zero and running on.
///
/// The cap above keeps a *configured* ceiling in a range a run reaches. A *derived* one is kept in
/// range by width instead: [`lex_attempt_ceiling`] is quadratic in the source, so it computes and
/// counts in `u128` rather than in a `usize` it would outgrow — see there for the ordinary lexer
/// over an ordinary source that a 32-bit `usize` would falsely refuse.
const MAX_BUDGET_MULTIPLE: usize = 1 << 16;

/// A conformance harness that drives a [`Lexer`] implementation `L` against the lexer
/// contract.
///
/// Build one over one or more source inputs, set any knobs, then call [`run`](Self::run).
/// `run` panics on the first contract violation with the input index, position,
/// operation, and expected-vs-got values; on success it returns normally. See the
/// [module docs](crate::conformance) for the full list of checks.
///
/// # Example
///
/// ```
/// use core::convert::Infallible;
/// use tokora::{Lexer, SimpleSpan, Source, Token};
/// use tokora::conformance::Harness;
///
/// // A tiny hand-rolled lexer: one token per byte, gap-free over the source.
/// #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
/// struct CharKind;
/// impl core::fmt::Display for CharKind {
///   fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
///     f.write_str("char")
///   }
/// }
///
/// // `PartialEq` because `run` compares the token by VALUE (#269) — this is the one line
/// // the new bound costs a vocabulary that is plain data, which is nearly all of them.
/// #[derive(Clone, Debug, PartialEq)]
/// struct CharTok;
/// impl Token<'_> for CharTok {
///   type Kind = CharKind;
///   type Error = Infallible;
///   const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::Unbounded;
///   fn kind(&self) -> CharKind { CharKind }
///   fn is_trivia(&self) -> bool { false }
/// }
///
/// struct CharLexer<'a> { src: &'a str, start: usize, end: usize, state: () }
/// impl<'a> Lexer<'a> for CharLexer<'a> {
///   type State = ();
///   type Source = str;
///   type Token = CharTok;
///   type Span = SimpleSpan;
///   type Offset = usize;
///
///   fn new(src: &'a str) -> Self { Self { src, start: 0, end: 0, state: () } }
///   fn with_state(src: &'a str, state: ()) -> Self { Self { src, start: 0, end: 0, state } }
///   fn check(&self) -> Result<(), Infallible> { Ok(()) }
///   fn state(&self) -> &() { &self.state }
///   fn state_mut(&mut self) -> &mut () { &mut self.state }
///   fn into_state(self) -> () { self.state }
///   fn source(&self) -> &'a str { self.src }
///   fn span(&self) -> SimpleSpan { SimpleSpan::new(self.start, self.end) }
///   fn slice(&self) -> &'a str { &self.src[self.start..self.end] }
///   fn lex(&mut self) -> Option<Result<CharTok, Infallible>> {
///     self.start = self.end;
///     if self.start >= self.src.len() { return None; }
///     let mut e = self.start + 1;
///     while e < self.src.len() && !self.src.is_char_boundary(e) { e += 1; }
///     self.end = e;
///     Some(Ok(CharTok))
///   }
///   fn read_frontier(&self) -> tokora::ReadFrontier<usize> { tokora::ReadFrontier::SpanEnd }
///   fn bump(&mut self, n: &usize) { self.end += *n; }
/// }
///
/// // A gap-free per-byte lexer passes every check, including the lossless knob.
/// Harness::<CharLexer<'_>>::new("hello world").lossless().run();
/// ```
pub struct Harness<'inp, L>
where
  L: Lexer<'inp>,
{
  inputs: Vec<&'inp L::Source>,
  lossless: bool,
  budget_multiple: usize,
  /// What the trait tier holds this lexer to. See [`Positions`].
  positions: Positions,
}

impl<'inp, L> Harness<'inp, L>
where
  L: Lexer<'inp>,
{
  /// Creates a harness over a single source input.
  #[must_use]
  pub fn new(input: &'inp L::Source) -> Self {
    Self {
      inputs: vec![input],
      lossless: false,
      budget_multiple: DEFAULT_BUDGET_MULTIPLE,
      positions: Positions::Checked,
    }
  }

  /// Creates a harness over many source inputs.
  #[must_use]
  pub fn over<I>(inputs: I) -> Self
  where
    I: IntoIterator<Item = &'inp L::Source>,
  {
    Self {
      inputs: inputs.into_iter().collect(),
      lossless: false,
      budget_multiple: DEFAULT_BUDGET_MULTIPLE,
      positions: Positions::Checked,
    }
  }

  /// Exempts this lexer from the trait tier's `token-position` check, for one of the kit's own
  /// tests whose lexer breaks *No two items stand at one position* on purpose.
  #[cfg(test)]
  #[must_use]
  pub(crate) fn unsupported_positions(mut self) -> Self {
    self.positions = Positions::Unsupported;
    self
  }

  /// Adds another source input to the corpus (builder style).
  #[must_use]
  pub fn and_input(mut self, input: &'inp L::Source) -> Self {
    self.inputs.push(input);
    self
  }

  /// Additionally requires **gap-free tiling**: consecutive spans abut (`end` equals
  /// the next `start`), the first span starts at `0`, and the last span ends at the
  /// source end. Off by default — a syntactic lexer that skips trivia legitimately
  /// leaves gaps, so only enable this for a lossless lexer.
  #[must_use]
  pub fn lossless(mut self) -> Self {
    self.lossless = true;
    self
  }

  /// Overrides the anti-hang budget multiple: a run may produce at most
  /// `multiple * source_len + 64` items before the kit declares the lexer
  /// non-terminating. The default is `8`.
  ///
  /// Values below `1` are treated as `1`. That *raises* the budget above what was asked for, so it
  /// cannot turn a conforming lexer into a failure, which is why it stays a silent adjustment.
  ///
  /// Values above `65536` **panic**. See below — that direction is not symmetric.
  ///
  /// # Why the maximum is a refusal and not a clamp
  ///
  /// The cap itself is not tidiness, and what an uncapped `usize::MAX` would do is **three
  /// separate failures** rather than a single "the guards stop working". A budget of `usize::MAX`
  /// feeds three different guards and breaks each one differently:
  ///
  /// - **The item guards go out of reach, and only those.** `out.len() > budget` cannot hold when
  ///   `budget` is `usize::MAX`, because no `Vec` holds that many items.
  /// - **The per-instance ceiling *overflows*.** It is `budget + 1`, so at `usize::MAX` it wraps
  ///   to `0` in release and panics with an arithmetic message in debug. A per-instance ceiling of
  ///   zero is not an inert guard — it refuses every lexer on its **first** attempt. The failure
  ///   is the opposite of the one the old wording named.
  /// - **The aggregate tally still fires.** It compares `spent >= limit` before it increments and
  ///   counts in `u128`, over a ceiling that is *derived* from the budget rather than equal to it.
  ///   So it is enforced — just at a number no run reaches while anybody is waiting, which is a
  ///   *useless* ceiling and not an absent one.
  ///
  /// None of the three is the reason the cap is a **refusal**. That reason is below, and it is a
  /// different problem again: it is about what a clamp does to a caller the kit accepts.
  ///
  /// But *clamping* to the cap is the wrong way to enforce it, because a clamp is silent and it
  /// hands back a **smaller budget than the caller asked for**. The clamp had a reachable victim:
  /// on a one-unit source `budget_multiple(65_601)` should allow 65,665 items, the clamp allowed
  /// 65,600, and a lexer that emits 65,601 errors and then `None` was refused on its exhaustion
  /// probe by [`run_partial`](Self::run_partial) while [`run`](Self::run) reported it as possibly
  /// nonterminating. Both are the same outcome — a finite lexer rejected — reached from a setting
  /// the builder accepted without a word, which is the failure a test kit can least afford: the
  /// caller reads it as a verdict on their lexer. The `Lexer` contract no longer admits that lexer,
  /// since every item must end after the one before it, so every `Harness` entry point now refuses
  /// it as `token-position`.
  ///
  /// Above the cap this kit genuinely cannot tell a dense lexer from a nonterminating one. The
  /// honest answer to a caller who needs more is to say that, at the call site, rather than to
  /// certify a different budget and report the difference as their bug.
  ///
  /// # Panics
  ///
  /// Panics when `multiple` exceeds `65536`, naming this knob and that maximum. The panic is
  /// raised by the builder, before any lexing, so it can never be mistaken for a `lex-budget`
  /// refusal of the lexer under test.
  #[must_use]
  pub fn budget_multiple(mut self, multiple: usize) -> Self {
    let cap = MAX_BUDGET_MULTIPLE;
    assert!(
      multiple <= cap,
      "tokora conformance: Harness::budget_multiple is capped at {cap} items per source unit and \
       was given {multiple}. The request is refused rather than lowered to {cap}: a silent clamp \
       certifies a budget you did not ask for, and a lexer that emits more than the clamped \
       budget allows is then reported as nonterminating — a failure that reads as the \
       lexer's and is the kit's. Above {cap} per unit this kit cannot tell a dense lexer from an \
       endless one."
    );
    self.budget_multiple = multiple.max(1);
    self
  }

  /// The anti-hang budget for `src`: `budget_multiple * source_units + BUDGET_FLOOR`.
  ///
  /// Checked, not saturating. Saturation here would hand back [`usize::MAX`], and the guards built
  /// out of this number do not all survive that value: [`instance_ceiling`] adds one to it and
  /// **overflows** — wrapping to a ceiling of `0` in release, which refuses every lexer on its
  /// first attempt — and the item guards `out.len() > budget` become comparisons no `Vec` length
  /// can satisfy. (The aggregate tally is unaffected: it derives its own `u128` ceiling from this
  /// number rather than using it, so it would still fire.) One broken guard is enough, and a
  /// budget that has stopped describing the source it came from is not a budget in any case.
  /// [`MAX_BUDGET_MULTIPLE`] already bounds the multiple; this bounds the product, which on a
  /// 32-bit target the multiple alone does not.
  ///
  /// # Panics
  ///
  /// Panics when `budget_multiple * source_units + 64` does not fit in a `usize` with room above
  /// it for the exhaustion probe. Reaching it needs a source of more than `usize::MAX / 65536`
  /// units — 256 TiB on a 64-bit target — so the panic replaces no run that could work: the
  /// alternative is a budget silently swapped for one the caller never asked for.
  fn budget(&self, src: &'inp L::Source) -> usize {
    let units = src.slice(..).map(|s| s.len()).unwrap_or(0);
    representable_budget(self.budget_multiple, units).unwrap_or_else(|| {
      panic!(
        "tokora conformance: the anti-hang budget for a source of {units} units at a multiple of \
         {} does not fit in a usize. This is a limit of the kit's arithmetic and not a verdict on \
         the lexer, which has not been run. Lower the multiple with Harness::budget_multiple: an \
         unrepresentable budget has to be replaced by some other number, and every replacement is \
         wrong — usize::MAX overflows the per-instance ceiling derived from it and puts the item \
         guards past any Vec length, and anything smaller certifies a budget you did not ask for.",
        self.budget_multiple
      )
    })
  }
}

impl<'inp, L> Harness<'inp, L>
where
  L: Lexer<'inp>,
  // Semantic equality on the two values every trait-tier comparison is drawn from. These are the
  // only bounds this entry point asks for beyond `Lexer` itself; see `run`'s own docs for who
  // pays and what the alternatives cost, and `Item::compare` for why a `Debug` rendering and a
  // `kind` projection are each the wrong key.
  L::Token: PartialEq,
  <L::Token as Token<'inp>>::Error: PartialEq,
{
  /// Runs every check against every input, panicking on the first violation.
  ///
  /// # Who pays for `PartialEq`, and what a green means without it
  ///
  /// This asks for `L::Token: PartialEq` and `<L::Token as Token>::Error: PartialEq`. Before
  /// 0.10.0 it asked for nothing beyond [`Lexer`], and **that is what the defect was** (#269):
  /// check 1 is documented as identity of the item, and with no equality to call the kit
  /// substituted the two things it could reach — the error's `Debug` rendering and the token's
  /// [`kind`](Token::kind). Neither is an equality relation. A rendering is not injective, so two
  /// unequal error values that print alike replayed green; it is not stable either, so a payload
  /// rendering a counter or an address reddened a *conforming* lexer; and a kind is a projection,
  /// so a token payload could move between two fresh runs with the kind, the span and the slice
  /// all holding still. A certificate that says "identical" and checks something weaker is worth
  /// less than no certificate, because the caller stops looking.
  ///
  /// The alternative to the bound is a caller-supplied comparator or key, and
  /// [`run_partial`](Self::run_partial) already settled that trade for the other tier: a
  /// hand-written projection is silently escaped by the next field added, which is the failure
  /// mode the rendering had. The bound is the narrower obligation and the stronger guarantee.
  ///
  /// **What it excludes.** A vocabulary whose token or error type cannot be `PartialEq` — a
  /// payload holding an `Arc<dyn Error>`, a closure, a handle — loses this entry point outright,
  /// and with it the whole kit, since every tier hangs off `run` or
  /// [`run_partial`](Self::run_partial) and the latter already required both bounds. Recovering
  /// it costs a `#[derive(PartialEq)]`, or a hand-written impl where derivation is wrong, or a
  /// newtype whose equality is the one the vocabulary means. Nothing about the *lexer* has to
  /// change. There is no in-tree vocabulary among the excluded: this crate ships no concrete
  /// [`Token`] implementation at all, and the bundled logos adapter is transparent —
  /// `LogosLexer<T>` takes its `Token` and `Error` from the caller and constrains neither.
  ///
  /// One caveat that comes with value equality rather than with this kit, and it is the same one
  /// [`run_partial`](Self::run_partial) carries: a payload holding an `f64` that can be `NaN` is
  /// not equal to itself, and such a type must hand-write an impl that says what it means. Until
  /// it does, this kit will not pretend to have checked it — where nothing conclusive outranks
  /// that comparison it refuses, tagged `non-reflexive-payload`, rather than reporting the lexer
  /// as non-conforming. The same holds for a `Kind`, span, slice or offset whose `Eq` or `Ord`
  /// breaks the reflexivity those traits promise.
  ///
  /// # Panics
  ///
  /// Panics — with the offending input index, position, operation, and expected-vs-got
  /// values — the moment a contract check fails. Returns normally on full conformance.
  pub fn run(&self) {
    assert!(
      !self.inputs.is_empty(),
      "tokora conformance: Harness has no inputs; construct it with `new`/`over` over at least one source"
    );
    for (idx, &src) in self.inputs.iter().enumerate() {
      let budget = self.budget(src);
      // Every lexer the trait tier drives is built by this, and checked as it goes.
      let subject = Subject::<L>::new(src, self.positions);

      // Trait tier: capture a reference run (this enforces monotone progress, nonempty
      // spans, item positions, span/slice coherence, in-bounds spans, the span exhaustion
      // leaves, and the anti-hang budget inline).
      let reference = lex_run::<L>(idx, subject.fresh(), budget);

      // 1. Replay identity: a second fresh run must match the reference exactly.
      let replay = lex_run::<L>(idx, subject.fresh(), budget);
      assert_run_eq::<L>(idx, "replay-identity", &reference, &replay);

      // 4. Sticky exhaustion, and the span that must survive it.
      check_sticky::<L>(idx, subject.fresh(), budget);

      // 2. State-resume faithfulness (every position k).
      check_resume::<L>(idx, &subject, &reference, budget);

      // 2 and 8, chained: every rebuild from the state and offset the rebuild before it left.
      check_chained_resume::<L>(idx, &subject, &reference);

      // 2 and 8. The one resume point the reference run does not pass through: where it met the
      // end of input.
      check_resume_at_exhaustion::<L>(idx, &subject, subject.fresh(), budget, ExhaustionProbe::Raw);

      // 6. Gap-free tiling (opt-in).
      if self.lossless {
        check_lossless::<L>(idx, src, &reference);
      }

      // Integration tier: the input machinery over deterministic schedules.
      check_integration::<L>(idx, src, &subject, &reference, budget);
    }
  }

  /// Runs the trait-tier contract checks from a caller-supplied committed offset `at` and lexer
  /// `state`, modeling a parser-selected mode change via [`InputRef::set_state`].
  ///
  /// [`run`](Self::run) reaches only the initial state and the states the lexer enters on its own
  /// while scanning from `0`. When a grammar switches modes explicitly at a committed cursor —
  /// entering a string-interpolation body, a template literal, or a raw-text block via
  /// [`InputRef::set_state`] — the next read rebuilds the lexer with
  /// [`Lexer::with_state`] and [`Lexer::bump`]s it to `at`. A defect confined to that mode (for
  /// example, returning the preceding byte at `at - 1..at` or retracting the post-exhaustion span
  /// behind `at`) is unreachable from `0` and therefore invisible to [`run`](Self::run).
  ///
  /// For every input in the harness, this entry point validates that `at` is a valid boundary of
  /// the source in `0..=src.len()`, builds the resumed lexer at `(state, at)` through the kit's
  /// single checking wrapper, and runs the full trait-tier suite over the suffix from `at`:
  ///
  /// - inline item and end-of-input checks (monotone progress, nonempty spans, item positions at
  ///   or past `at`, span/slice coherence, read-frontier purity, post-exhaustion span at or past
  ///   `at`, and the anti-hang budget);
  /// - replay identity across two independent `(state, at)` resumes;
  /// - sticky exhaustion from `(state, at)`;
  /// - state-resume faithfulness from `(state, at)` and every suffix item reached after it;
  /// - chained one-item-per-rebuild resume starting at `(state, at)`, including a final rebuild
  ///   from the checked end-of-input offset and state;
  /// - end-of-input replay after exhausting from `(state, at)`;
  /// - optional gap-free tiling over `at..src.len()` when [`lossless`](Self::lossless) is set.
  ///
  /// # Example
  ///
  /// ```
  /// use core::convert::Infallible;
  /// use tokora::{Lexer, SimpleSpan, Token, state::State};
  /// use tokora::conformance::Harness;
  ///
  /// #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
  /// enum Mode {
  ///   #[default]
  ///   Normal,
  ///   // Selected by the parser via `InputRef::set_state` at a committed offset.
  ///   RawTail,
  /// }
  ///
  /// impl State for Mode {
  ///   type Error = Infallible;
  ///   fn check(&self) -> Result<(), Infallible> { Ok(()) }
  /// }
  ///
  /// #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
  /// struct MKind;
  /// impl core::fmt::Display for MKind {
  ///   fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result { f.write_str("m") }
  /// }
  ///
  /// #[derive(Clone, Debug, PartialEq)]
  /// struct MTok;
  /// impl Token<'_> for MTok {
  ///   type Kind = MKind;
  ///   type Error = Infallible;
  ///   const SCAN_LOOKAHEAD: tokora::ScanLookahead = tokora::ScanLookahead::WithinSpan;
  ///   fn kind(&self) -> MKind { MKind }
  ///   fn is_trivia(&self) -> bool { false }
  /// }
  ///
  /// struct ModalLexer<'a> { src: &'a str, start: usize, end: usize, mode: Mode }
  /// impl<'a> Lexer<'a> for ModalLexer<'a> {
  ///   type State = Mode;
  ///   type Source = str;
  ///   type Token = MTok;
  ///   type Span = SimpleSpan;
  ///   type Offset = usize;
  ///   fn new(src: &'a str) -> Self { Self::with_state(src, Mode::Normal) }
  ///   fn with_state(src: &'a str, mode: Mode) -> Self { Self { src, start: 0, end: 0, mode } }
  ///   fn check(&self) -> Result<(), Infallible> { Ok(()) }
  ///   fn state(&self) -> &Mode { &self.mode }
  ///   fn state_mut(&mut self) -> &mut Mode { &mut self.mode }
  ///   fn into_state(self) -> Mode { self.mode }
  ///   fn source(&self) -> &'a str { self.src }
  ///   fn span(&self) -> SimpleSpan { SimpleSpan::new(self.start, self.end) }
  ///   fn slice(&self) -> &'a str { &self.src[self.start..self.end] }
  ///   fn lex(&mut self) -> Option<Result<MTok, Infallible>> {
  ///     self.start = self.end;
  ///     if self.start >= self.src.len() { return None; }
  ///     self.end = match self.mode {
  ///       Mode::Normal => {
  ///         let mut e = self.start + 1;
  ///         while e < self.src.len() && !self.src.is_char_boundary(e) { e += 1; }
  ///         e
  ///       }
  ///       Mode::RawTail => self.src.len(),
  ///     };
  ///     Some(Ok(MTok))
  ///   }
  ///   fn read_frontier(&self) -> tokora::ReadFrontier<usize> { tokora::ReadFrontier::SpanEnd }
  ///   fn bump(&mut self, n: &usize) {
  ///     self.start += *n;
  ///     self.end += *n;
  ///   }
  /// }
  ///
  /// Harness::<ModalLexer<'_>>::new("hdr:payload").run_from(4, Mode::RawTail);
  /// ```
  ///
  /// # Panics
  ///
  /// Panics if the harness has no inputs, if `at` is not a valid boundary of an input in
  /// `0..=src.len()`, or on the first contract violation reached from `(state, at)`.
  pub fn run_from(&self, at: L::Offset, state: L::State) {
    assert!(
      !self.inputs.is_empty(),
      "tokora conformance: Harness has no inputs; construct it with `new`/`over` over at least one source"
    );
    for (idx, &src) in self.inputs.iter().enumerate() {
      let len = src.len();
      assert!(
        at.cmp(&len) != core::cmp::Ordering::Greater
          && src.is_boundary(at.clone())
          && src.slice(at.clone()..at.clone()).is_some(),
        "tokora conformance [input #{idx}]: Harness::run_from offset {at:?} is not a valid boundary of a source of length {len:?}; `InputRef::set_state` only ever resumes at a committed source boundary in `0..=src.len()`"
      );
      let budget = self.budget(src);
      let subject = Subject::<L>::new(src, self.positions);

      let reference = lex_run::<L>(idx, subject.resume(state.clone(), at.clone()), budget);

      let replay = lex_run::<L>(idx, subject.resume(state.clone(), at.clone()), budget);
      assert_run_eq::<L>(idx, "replay-identity", &reference, &replay);

      check_sticky::<L>(idx, subject.resume(state.clone(), at.clone()), budget);

      check_resume_from::<L>(idx, &subject, state.clone(), at.clone(), &reference, budget);

      check_chained_resume_from::<L>(idx, &subject, state.clone(), at.clone(), &reference);

      check_resume_at_exhaustion::<L>(
        idx,
        &subject,
        subject.resume(state.clone(), at.clone()),
        budget,
        ExhaustionProbe::Raw,
      );

      if self.lossless {
        check_lossless_from::<L>(idx, src, &at, &reference);
      }
    }
  }
}

impl<'inp, L> Harness<'inp, L>
where
  L: Lexer<'inp, Offset = usize>,
  L::State: Clone,
  // A prefix of the source is itself a `&L::Source` — true for the byte/`str` sources partial
  // parsing targets (`str[..k] : str`, `[u8][..k] : [u8]`). This is what lets the check feed the
  // lexer honest truncations without a growable source.
  L::Source: core::ops::Index<core::ops::RangeTo<usize>, Output = L::Source>,
  <L::Token as Token<'inp>>::Kind: PartialEq + core::fmt::Debug,
  // Semantic equality on the compared values. Since 0.10.0 `run` asks for these two as well, so
  // what separates the tiers is the three above and nothing about equality. See
  // `StreamItem::compare` for why a `Debug` rendering cannot stand in, and `run_partial`'s own
  // docs for who pays.
  L::Token: PartialEq,
  <L::Token as Token<'inp>>::Error: PartialEq,
{
  /// Runs the **partial-input (Sans-I/O) chunked-equivalence** check against every input.
  ///
  /// A separate entry point from [`run`](Self::run) because it needs a `usize`-offset,
  /// prefix-sliceable source (`str` / `[u8]`) and drives the input in
  /// [`Partial`] mode. For every split point `k` of each source it verifies that a **non-final**
  /// drain of the prefix `src[0..k]` yields a **prefix of** the complete-parse items lying
  /// strictly before `k` and always terminates as incomplete, while a **final** drain of the whole
  /// source reproduces the complete parse **exactly**. Together these are the chunked-equivalence
  /// guarantee: reassembling the chunk-by-chunk prefixes reproduces the single-shot parse.
  ///
  /// The sequence is **tokens and lexer errors interleaved**, not tokens alone: refusing a region
  /// is as much a decision about bytes as tokenizing it, and turning one into the other on append
  /// is precisely the unfaithfulness this tier exists to reject. Both arms are compared on
  /// discriminant, span and **value** — the whole [`Token`], the whole
  /// [`Token::Error`] — never on a rendering. Nothing from the diagnostic
  /// channel is compared. See the [module docs](crate::conformance) for what that does and does not
  /// assert.
  ///
  /// # Who pays for `PartialEq`, and what it buys
  ///
  /// This entry point requires `L::Token: PartialEq` and `<L::Token as Token>::Error: PartialEq`.
  /// It asked for them one release before [`run`](Self::run) did, which is why the argument is
  /// written out here; it is a deliberate choice between the two ways to compare a value the kit
  /// does not own:
  ///
  /// - a **bound**, as here: the caller derives `PartialEq` — one line for the overwhelming
  ///   majority of vocabularies, which are plain data — and the comparison is then *total*. Every
  ///   field participates, including one added next year, so no future payload can slip past the
  ///   check by being invisible to it.
  /// - a **caller-supplied key or comparator**: no bound, so a token that genuinely cannot be
  ///   `PartialEq` stays testable — but the key is a *projection* written by hand, the next field
  ///   added escapes it silently, and a key that omits the drifting field re-opens exactly the hole
  ///   this closes. That failure mode is the one the `Debug` rendering already had.
  ///
  /// The bound is the narrower of the two obligations in practice and the stronger guarantee, so it
  /// is what this asks for. What still separates this entry point from [`run`](Self::run) is
  /// [`Offset = usize`](crate::Lexer::Offset), a prefix-sliceable source and `L::State: Clone` —
  /// all required here and not there. Equality is no longer part of that list: `run` compared an
  /// error's `Debug` rendering and a token's kind until 0.10.0, and reported an identity it had
  /// not checked for it (#269), so both entry points now ask for the same two bounds.
  ///
  /// **A vocabulary with neither** loses the kit. Recovering it costs a `#[derive(PartialEq)]`,
  /// or a hand-written impl where derivation is wrong.
  /// One caveat that comes with value equality rather than with this kit: a payload holding a
  /// `f64` that can be `NaN` is not equal to itself, and such a type must hand-write an impl that
  /// says what it means. The kit does not silently accept one — a comparison such a value decides,
  /// and that nothing conclusive outranks, is refused, tagged `non-reflexive-payload`, rather than
  /// reported as a conformance failure of the lexer (#295, #324).
  ///
  /// # What it does not cover, and where that went
  ///
  /// **No `L::State` crosses a cut here.** Every prefix is driven with a *fresh* lexer, so a
  /// lexer that loses at end of input what it was in the middle of — a comment, a string, a
  /// multi-byte prefix — is certified by this entry point and fails on the first refill a real
  /// driver performs. That is [`run_refill`](Self::run_refill)'s tier, and it is a separate one
  /// because the input layer cannot be handed a state to resume at an offset.
  ///
  /// This is where a lexer that is not faithful under truncation is caught — one whose item
  /// identity depends on input beyond what it reports having read (lookahead past a token that
  /// [`read_frontier`](crate::Lexer::read_frontier) does not admit to, or a
  /// [`with_state`](crate::Lexer::with_state) + [`bump`](crate::Lexer::bump) resume that does not
  /// reproduce the suffix) diverges from the complete prefix and trips this check.
  ///
  /// # Why the non-final leg asks for a prefix, not equality
  ///
  /// Because **over-withholding is sound and equality is not attainable**. A lexer that honestly
  /// reports reading past what it emits withholds more items than the pre-0.10.0 span rule did,
  /// and one that reports [`Unbounded`](crate::ReadFrontier::Unbounded) — the answer the bundled
  /// logos adapter gives by default — withholds every item until the stream is sealed. Both
  /// converge, because a refill strictly grows the buffer and sealing ends the game. Requiring
  /// equality would therefore reject every conforming lookahead lexer while testing precision
  /// rather than correctness. Yielding an item the complete parse does not have there, or a
  /// different one, still fails, and the final leg still pins full equality.
  ///
  /// # Panics
  ///
  /// Panics — tagged `partial-equivalence`, with the input index, split point, and expected-vs-got
  /// — on the first stream or resume-boundary divergence, or with the owning trait-tier check tag
  /// (`token-position`, `span-survives-exhaustion`, `monotone-progress`, `span/slice-coherence`,
  /// `sticky-exhaustion`) if any prefix or complete drain violates a lexer invariant. Returns
  /// normally on full conformance.
  pub fn run_partial(&self) {
    assert!(
      !self.inputs.is_empty(),
      "tokora conformance: Harness has no inputs; construct it with `new`/`over` over at least one source"
    );
    for (idx, &src) in self.inputs.iter().enumerate() {
      let budget = self.budget(src);
      check_partial::<L>(idx, src, budget, self.positions);
    }
  }
}

impl<'inp, L> Harness<'inp, L>
where
  L: Lexer<'inp, Offset = usize>,
  // NOT `L::Source: Index<RangeTo<usize>>`, which this block carried while the tier sliced its own
  // legs. It no longer does: a leg's buffer comes from the caller's [`RefillDriver`], so being able
  // to make one is that driver's obligation and the bound sits on the drivers that need it
  // ([`SameAllocation`] slices, [`OwnedChunks`] copies). Left here it would deny the tier to a
  // source that cannot be prefix-sliced but can hand over a buffer. tokora owns no growable source
  // deliberately — the caller owns the buffer and grows it (see the [`input`](crate::input) module
  // docs), and that is the shape this tier models.
  //
  // The two equalities every verdict in this kit is drawn from. See `run`'s docs for who pays and
  // `Item::compare` for why a `Debug` rendering and a `kind` projection are each the wrong key.
  L::Token: PartialEq,
  <L::Token as Token<'inp>>::Error: PartialEq,
{
  /// Runs the **refill** check against every input: `L::State` carried from the end of one buffer
  /// into a **grown** buffer, and lexing continued there.
  ///
  /// This is the contract's own streaming mode. A driver that reaches
  /// [`Incomplete`] appends the next chunk to its buffer and continues
  /// from the offset that error reported; a resuming one carries the lexer
  /// [`State`](crate::state::State) with it. Everything that can go wrong there goes wrong at the
  /// **change of buffer**, and no other entry point puts a state across one:
  /// [`run_partial`](Self::run_partial) builds a fresh lexer for every prefix, and check 2 of
  /// [`run`](Self::run) carries a state but resumes it over the *same* source. So the property
  /// here is not *does state survive* — that is check 2 — but ***does state survive a change of
  /// buffer***.
  ///
  /// For every cut of every input it drives a **refill schedule**: a strictly growing series of
  /// buffers ending at the whole source, each resumed with
  /// [`with_state`](crate::Lexer::with_state) + [`bump`](crate::Lexer::bump) from the pair the
  /// previous buffer left, committing only what a partial driver may commit. The items committed
  /// across the whole schedule must equal the **complete-input** lex of the source, exactly.
  ///
  /// # Why a third entry point, and not a mode on something that exists
  ///
  /// Three walls, and each one is somebody's cost:
  ///
  /// - **The input layer cannot be handed a state to resume *at a position*.** An `Input` is
  ///   constructed at offset `0`; the resume pair it threads is one it derives from its own
  ///   committed frontier. So there is no way to express this cut through
  ///   [`run_partial`](Self::run_partial) — which is exactly what the consumer that found the gap
  ///   reported: the harness owns lexer construction. Resuming is a [`Lexer`]-surface operation,
  ///   so this tier drives that surface, as check 2 does.
  /// - **Check 2's signature is one source.** It takes a single `src` and its loop runs over the
  ///   reference items *on that source*; a growing-source mode needs a second buffer, a second
  ///   commit rule, and a reference the second buffer did not produce. That is a different check
  ///   wearing the same name.
  /// - **[`run`](Self::run)'s bounds are deliberately weaker.** It asks nothing of the offset type
  ///   and nothing of the source beyond [`Lexer`]. This tier needs
  ///   [`Offset = usize`](crate::Lexer::Offset), and it takes a [`RefillDriver`] besides, so
  ///   folding it into `run` would narrow `run` and change its signature for every lexer that
  ///   cannot even reach this defect. The narrowing is where the cost would land, so the tier sits
  ///   beside [`run_partial`](Self::run_partial). It does **not** inherit that entry point's
  ///   prefix-sliceable source: making a buffer is the driver's obligation now, so the bound lives
  ///   on the drivers that need it.
  ///
  /// # The buffers, and the one thing the caller supplies
  ///
  /// The cuts stay **derived**: the kit walks every position [`Source::is_boundary`] admits and
  /// builds every schedule shape itself. A caller-chosen cut would be a caller-chosen exemplar, and
  /// a checker that passes its own exemplar is the failure this tier exists to end.
  ///
  /// What the caller supplies is the [`RefillDriver`] — the **backing** each leg lexes over, and,
  /// as the same answer, which cuts that driver's chunks can end at. The kit cannot supply it:
  /// [`L::Source`](Lexer::Source) is `?Sized`, so the kit cannot own one, and every item a leg
  /// produces borrows its [`slice`](Lexer::slice) for `'inp`, so a buffer allocated per leg could
  /// not outlive the leg that made it. Both are the wall the whole tier rests on — the caller owns
  /// the buffer — so the driver is an argument rather than a mode.
  ///
  /// It is a **required** argument, and that is the point. The two shipped drivers cover different
  /// amounts of ground:
  ///
  /// | driver | what a leg gets | what it can catch |
  /// |---|---|---|
  /// | [`OwnedChunks`] | a separately allocated copy of the prefix | the whole subject: state carried across a **change of buffer** |
  /// | [`SameAllocation`] | `&src[..k]`, one allocation throughout | state carried across a change of **length** |
  ///
  /// `SameAllocation` is the weaker one and it is not a default anybody inherits, for
  /// [`Budget`](crate::input::Budget)'s reason: a reduction in what a run certifies has to be
  /// *written* so that it surfaces in review. A lexer whose `State` carries anything derived from
  /// where the bytes are — a raw pointer, an interner keyed by address, a cached slice — passes
  /// under `SameAllocation` and fails on the first real refill, and a kit that chose that mode for
  /// you would be certifying less than this paragraph claims.
  ///
  /// The return value is the [`RefillCoverage`] the run actually reached: how many cut positions it
  /// drove schedules from, how many the sources offered, how many of those cuts got a buffer at
  /// an address the source does not share, and how many of the schedules it drove certified
  /// nothing because the document ended inside them. A driver that admits **no** cut below the
  /// source length certifies nothing about any change of buffer, and is refused rather than passed.
  ///
  /// What the kit checks about a supplied buffer is that it is a content-preserving prefix, and it
  /// checks that more than once — being asked for a buffer once stops a driver giving a second
  /// answer and does not stop it writing through a reference it already gave. What none of those
  /// checks establish is the gap *between* two of them, so a driver's buffers holding still for the
  /// duration of a run is stated as a requirement; [`RefillDriver`] carries it.
  ///
  /// What the kit cannot check at all is that a buffer *means* what the prefix means: the
  /// comparison is over [`Source::Slice`] values while the lexer is handed the whole
  /// [`L::Source`](Lexer::Source), so **this tier assumes a source whose lexical semantics are
  /// fully represented by its [`Slice`](Source::Slice)**. Where they are not — a source carrying a
  /// mode, a keyword table, a dialect the slice does not show — handing back a buffer that lexes
  /// like the prefix it stands for is the driver's obligation, and it is the caller's the way the
  /// reflexivity of a payload's `PartialEq` is. [`RefillDriver`] carries the argument, including
  /// why it is stated rather than hooked or bounded. The two **shipped** drivers do not rest on
  /// that obligation, because their buffers are derived by the kit rather than supplied by the
  /// caller: they apply only to a [`SemanticPrefix`] source, which is the same promise sealed
  /// where it can be kept.
  ///
  /// # The oracle, and the comparison it is drawn with
  ///
  /// The oracle is the **complete-input lex of the whole source** — the same reference
  /// [`run`](Self::run) captures, so the always-on trait-tier invariants are enforced here too and
  /// this entry point stands alone.
  ///
  /// Nothing about *what counts as equal* is decided here. The items are compared by
  /// `Item::compare` through `diverge`, which is the ranked search every other stream comparison
  /// in this module reads its answer from: a conclusive difference outranks an inconclusive one,
  /// a comparison a non-reflexive value decided is refused as `non-reflexive-payload` rather than
  /// reported as the lexer's fault, and a difference at the discriminant or in item count is
  /// conclusive by construction. A second implementation of that rule would be a second place for
  /// it to be wrong.
  ///
  /// # The driver this models, and where its rules come from
  ///
  /// A leg commits an item only when a [`Partial`] input would: an item whose **effective read
  /// frontier** (`max(span.end, `[`read_frontier`](crate::Lexer::read_frontier)`)`) reaches the
  /// non-final buffer end is withheld, because the decision consulted the end and later bytes
  /// could change it. Withholding is what keeps this from being stricter than the contract:
  /// without it, `"ab"` cut out of `"abc"` would commit a truncated token and resume behind the
  /// `c`, and **every** conforming lexer would red.
  ///
  /// When nothing is withheld and the lexer simply runs out of bytes, the leg carries the pair
  /// the layer reports at that point: the lexer's **post-exhaustion position** — clamped exactly
  /// as `InputRef::scan_with` clamps it, into `[last committed end, buffer len]` — and the state
  /// there. That is the case the whole tier is about. Bytes the lexer *skipped* before running
  /// out (trailing whitespace, a comment tail) are past the last item's end, so a driver that
  /// resumes at the reported offset resumes **inside** whatever the lexer was skipping — and a
  /// lexer that did not keep that fact in its state resumes in the wrong mode.
  ///
  /// The last buffer of a schedule is **final**, so the holdback is inert there and everything
  /// the lexer produces is committed — the same relaxation a sealed [`Partial`] input gets.
  ///
  /// A **terminal** item outranks all of that, exactly as it does in the layer. `InputRef::classify`
  /// asks the crate's terminal predicate — a failing [`Lexer::check`] — before
  /// the holdback is even consulted, and a driver that gets that answer emits, latches and **stops**.
  /// So a leg reaching one ends its schedule where it stands, and the schedule draws no comparison:
  /// what it holds is the prefix of a truncated document, and the oracle is the complete input.
  /// Those schedules are counted in [`RefillCoverage::non_certifying`], and an input all of whose
  /// schedules end that way is refused (`refill-terminal`) rather than passed.
  ///
  /// # What it covers, and what it does not
  ///
  /// Covered, by derivation rather than by example: every cut position the source admits **and the
  /// driver can end a chunk at** (which for the default rule includes a cut inside a token, at a
  /// token boundary, inside trivia, at end of input and at offset zero), a tail delivered in one
  /// refill, a tail delivered one unit at a time, a two-refill schedule from every cut, and a
  /// refill that **adds nothing**.
  ///
  /// Not covered, deliberately: a cut the source itself cannot be sliced at (`str[..k]` is not a
  /// `str` mid-code-point, and the kit never asks a driver about such a position); a cut the driver
  /// answered `None` for, which is the caller's stated fact about their own chunks and is counted
  /// in [`RefillCoverage`] rather than assumed away; a buffer that *shrinks* or whose delivered
  /// bytes change (that is not a refill; a refill appends, and a driver that returns different
  /// bytes is refused); a driver that commits an item the frontier withheld (not a driver the
  /// contract admits); anything past a **terminal** stop, which is not a refill at all and is
  /// counted rather than compared; and the diagnostic channel, which no tier here compares.
  ///
  /// # Panics
  ///
  /// Panics — tagged `refill-equivalence`, with the input index, the schedule, the position and
  /// expected-vs-got — on the first divergence. Returns the run's [`RefillCoverage`] on full
  /// conformance.
  ///
  /// Three further panics are the kit refusing to draw a verdict rather than reporting one, and are
  /// worded as such: `refill-buffer`, when the driver hands back something that is not a
  /// content-preserving prefix of the source; `refill-coverage`, when the driver admits no cut
  /// below the source length while the source offers one; and `refill-terminal`, when every
  /// schedule of an input ended on a terminal item. All three are runs that certified nothing.
  ///
  /// # Reading the certificate is not optional
  ///
  /// The two facts the caller supplies here — which cuts a chunk can end at, and what a leg's
  /// buffer is — are the two the kit cannot check. What it *can* do is count them, and that count
  /// is the return value. `harness.run_refill(driver);` throws it away at the semicolon, and a run
  /// whose driver admitted one cut out of five then reads exactly like a run that admitted all
  /// five. So this method and [`RefillCoverage`] are both `#[must_use]`, and the two requirements
  /// a caller actually has are one call each —
  /// [`require_every_admissible_cut`](RefillCoverage::require_every_admissible_cut) and
  /// [`require_every_cut_relocated`](RefillCoverage::require_every_cut_relocated) — so the strong
  /// spelling is a chain rather than a hand-rolled comparison against numbers read back out.
  ///
  /// The weak spelling does not compile where the lint is denied:
  ///
  /// ```compile_fail
  /// #![deny(unused_must_use)]
  #[doc = include_str!("doctest_char_lexer.md")]
  /// let corpus = ["hello", "a b"];
  /// let chunks = OwnedChunks::over(corpus);
  /// // The certificate is dropped at the semicolon: a driver that admitted one cut and a driver
  /// // that admitted every cut leave the same trace behind, which is none.
  /// Harness::<CharLexer<'_>>::over(corpus).run_refill(&chunks);
  /// ```
  ///
  /// and the strong one does, under the same denial and over the same lexer — the two cells differ
  /// in their last statement and in nothing else:
  ///
  /// ```
  /// #![deny(unused_must_use)]
  #[doc = include_str!("doctest_char_lexer.md")]
  /// let corpus = ["hello", "a b"];
  /// let chunks = OwnedChunks::over(corpus);
  /// Harness::<CharLexer<'_>>::over(corpus)
  ///   .run_refill(&chunks)
  ///   .require_every_admissible_cut()
  ///   .require_every_cut_relocated();
  /// ```
  ///
  /// The two requirements return `&Self` rather than `Self` precisely so that the chain is a
  /// statement the `must_use` is satisfied by, instead of one more value to drop.
  #[must_use = "a refill run's certificate is the RefillCoverage it hands back. A RefillDriver may \
                narrow the cut set to a single position, and a run under `SameAllocation` \
                relocates no buffer at all, so dropping this drops the only evidence that anything \
                was covered — the run reads as a pass either way. Read the numbers, or require \
                them with `RefillCoverage::require_every_admissible_cut` and \
                `RefillCoverage::require_every_cut_relocated`"]
  pub fn run_refill<D>(&self, driver: D) -> RefillCoverage
  where
    D: RefillDriver<'inp, L::Source>,
  {
    assert!(
      !self.inputs.is_empty(),
      "tokora conformance: Harness has no inputs; construct it with `new`/`over` over at least one source"
    );
    let mut coverage = RefillCoverage::default();
    for (idx, &src) in self.inputs.iter().enumerate() {
      let budget = self.budget(src);
      // The oracle, and the same reference `run` captures — so a lexer that reaches this entry
      // point without having passed `run` still meets the always-on trait-tier invariants
      // `lex_run` enforces inline, instead of having its refill verdict decided by a broken span.
      let subject = Subject::<L>::new(src, self.positions);
      let reference = lex_run::<L>(idx, subject.fresh(), budget);
      // The resume `run` checks at the end of input, which no refill schedule passes through:
      // every leg is driven from the state a cut left, never from the one the run ended in. When
      // an error item fails `Lexer::check()`, the run ended on a terminal limit trip rather than
      // ordinary exhaustion, so the probe stops there and leaves terminal classification to
      // `check_refill`.
      check_resume_at_exhaustion::<L>(
        idx,
        &subject,
        subject.fresh(),
        budget,
        ExhaustionProbe::Refill,
      );
      coverage.per_input.push(check_refill::<L, D>(
        idx,
        src,
        &reference,
        budget,
        &driver,
        self.positions,
      ));
    }
    coverage
  }
}

/// The refilling **driver** a [`run_refill`](Harness::run_refill) run models: where one of its
/// chunks may end, and the buffer that chunk lives in.
///
/// # Why those two questions are one method
///
/// The thing that produces chunks is the thing that knows where a chunk may end, and the buffer for
/// a cut a driver can never produce is a buffer it would never hold. [`buffer`](Self::buffer)
/// therefore answers both at once: `Some(buf)` is *this is what I hold once `k` units have
/// arrived*, `None` is *no chunk of mine ends at `k`*. Splitting them into a predicate and a
/// factory would create a state — a cut admitted with no buffer behind it — that the tier has no
/// action for, and a second place for the two answers to disagree.
///
/// # Why the kit cannot supply this itself
///
/// [`L::Source`](Lexer::Source) is `?Sized` (`str`, `[u8]`), so the kit cannot own one; and every
/// item a leg produces borrows its [`slice`](Lexer::slice) for `'inp`, so a buffer the kit
/// allocated for the duration of a leg could not outlive the leg that made it. Both are the wall
/// the whole tier rests on: tokora has no growable source, deliberately, and the caller owns the
/// buffer and grows it.
///
/// # What the kit checks about what you hand back
///
/// A returned buffer must be a **content-preserving prefix** — exactly `k` units long, equal unit
/// for unit to the first `k` units of `src`. A driver that returns different bytes turns every
/// verdict downstream of it into noise, so the kit refuses one, tagged `refill-buffer` and worded
/// as the kit's refusal rather than as the lexer's failure.
///
/// The kit asks **only** at positions [`Source::is_boundary`] already admits, and it asks about
/// each of them **once** per input. So a driver can narrow the cut set and can never widen it, and
/// an implementation that answered differently on a second call could not change what was driven.
///
/// Asking once is not the same as the answer holding still, so every buffer is checked twice: once
/// as it arrives, and once after the driver has answered every cut of that input and cannot be
/// called again. A driver that hands back a reference it can still write through — through a
/// `Cell`, a `RefCell`, an arena it reuses — would otherwise be able to rewrite a buffer that had
/// already passed while a later cut was being answered, and the schedules are built out of the
/// whole table at once. The second refusal says so in as many words.
///
/// The kit does not ask for the buffer at the source length: a schedule's last leg is the source
/// itself, sealed, because that is what makes the oracle comparison an equality over the value the
/// oracle lexed rather than over one that merely equals it.
///
/// # What it cannot check, and the obligation that covers it
///
/// That comparison is over [`Source::Slice`] values, and **slice equality is not source
/// equivalence**. A leg is handed the whole `S`, and a source is free to carry more than its slice
/// does: a mode flag, a keyword table, a dialect, an interner handle. Over such a source two values
/// can compare equal here and lex differently — a source of `{ text, keywords }` whose buffer holds
/// the right text under the wrong keyword set passes this check, and the lexer then commits an
/// identifier where the oracle has a keyword. The kit reports that as `refill-equivalence`, against
/// the lexer, which is exactly the mis-attribution the rest of this tier is built to avoid.
///
/// So the tier assumes a source **whose lexical semantics are fully represented by its
/// [`Slice`](Source::Slice)**, and where they are not, supplying a buffer that lexes like the
/// prefix it stands for is the driver's obligation. That is written here rather than checked, in
/// the same posture as [`run`](Harness::run)'s reflexivity obligation and the `Eq` that promises
/// reflexivity and does not keep it: the kit says what it has not checked instead of checking
/// something weaker and calling it the same thing.
///
/// **Why it is not a hook.** The check that would close it is a caller-supplied predicate saying
/// *this buffer means what that prefix means* — and a caller-supplied predicate is a
/// caller-supplied exemption. There is one such channel already,
/// [`over_cuts`](OwnedChunks::over_cuts), and it is a value in the caller's own source, seen in
/// review, precisely because no kit can tell a real rule from a convenient one. A second one here
/// would have the kit asking the driver to certify the driver, which is not evidence about
/// anything.
///
/// **Why it is not a bound.** A bound is what this kit reaches for first — [`run`](Harness::run)
/// buys item identity with `PartialEq` rather than with a caller's comparator — so the alternative
/// is worth writing down. The equality that would settle this is `buf` against *the first `k` units
/// of `src` as an `S`*, and the kit has no such value: constructing one needs
/// `S: Index<RangeTo<usize>, Output = S>`, which is the bound this tier dropped in order to exist,
/// since a source that cannot slice itself but can hand over a buffer is the caller a driver is
/// *for*. Re-adding it would deny the tier to that caller in order to check them. The other
/// spelling — a marker trait the caller implements to promise the property — is this obligation
/// with a compile step in front of it: unverifiable in the same way, and additionally denying the
/// tier to every source that has not written the impl. Neither buys a check; both buy an exclusion.
///
/// [`SemanticPrefix`] is neither of those, and the difference is what makes it possible: it bounds
/// the two **shipped** drivers rather than this trait, so no source loses the tier; and it is
/// **sealed**, so it is not a promise a caller makes about themselves. It is the crate naming the
/// sources whose buffers the kit is entitled to derive on its own.
///
/// What is left is a boundary a reader can see, and it binds a **hand-written** driver over a
/// source with slice-invisible state: hand back the buffer your own chunking would hold, not one
/// that merely slices the same.
///
/// The shipped drivers do not stand on that obligation, because it is not theirs to keep. They
/// derive their buffers by indexing the source, which is caller code, and `Index<RangeTo<usize>,
/// Output = S>` proves nothing about meaning — a source of `{ text, keywords }` may legally index
/// to stored prefixes under the wrong flag, and then a driver the kit ships produces a
/// lexer-blaming red over identical validated slices. So [`SameAllocation`] and [`OwnedChunks`]
/// require [`SemanticPrefix`], which is where that promise is written down and why it is sealed.
///
/// # The buffers do not change while the run does
///
/// The kit validates a buffer as it arrives, again once the driver has answered every cut, again
/// before any divergence is blamed on the lexer, and again once every schedule of that input has
/// run. What none of that establishes is the *gap between* two of those checks: the schedules lex
/// through the driver's own `Source` impl, through the slice type's equality and destructor, and
/// through whatever handle the driver kept, and a buffer that is rewritten and put back between
/// two checks is a buffer the kit has no way to see.
///
/// So it is a requirement rather than a check, in the same posture as the obligation above: **the
/// bytes behind a buffer you hand back do not change for the duration of the run.** A driver that
/// owns its buffers outright — [`OwnedChunks`] — keeps it by construction. One that hands out
/// references into storage it can still write through keeps it by not writing.
pub trait RefillDriver<'inp, S>
where
  S: Source<usize> + ?Sized,
{
  /// The buffer this driver holds once the first `k` units of the corpus's input `idx` have
  /// arrived, or `None` when no chunk of this driver's can end at `k`.
  ///
  /// `idx` is the input's position in the [`Harness`]'s corpus, counting from zero, which is what
  /// lets a driver keep per-input storage; `src` is that input.
  fn buffer(&self, idx: usize, src: &'inp S, k: usize) -> Option<&'inp S>;
}

/// The sources whose **prefix by indexing is the prefix**, and therefore the only sources the two
/// shipped [`RefillDriver`]s will derive a buffer for.
///
/// # What the bound this replaced actually proved
///
/// [`SameAllocation`] used to ask a source only for `Index<RangeTo<usize>, Output = Self>`, and
/// [`OwnedChunks`] for that plus [`ToOwned`]. Neither says anything about *meaning*. `Index` is
/// caller code handing back a reference to caller storage, so a source of `{ text, keywords }`
/// may perfectly legally index to stored prefixes carrying `keywords = false`. The kit's
/// validation — a comparison over [`Slice`](Source::Slice) values — passes, because the text
/// really is the prefix's text; the leg then lexes in a mode the source does not have, commits an
/// identifier where the oracle has a keyword, and the divergence is reported as
/// `refill-equivalence`, **against the lexer**. That is the mis-attribution the whole tier is
/// built to avoid, reached from a driver the kit ships and over slices that validate as equal.
///
/// [`RefillDriver`] states the obligation that covers it, and an obligation is the right shape for
/// a driver somebody writes. It is the wrong shape for a driver the kit hands out: the caller of
/// `run_refill(SameAllocation)` never wrote the code that derives the buffer, so there is nobody
/// for the obligation to bind. What binds instead is this trait, and the two shipped drivers
/// require it:
///
/// - `src[..k]` lexes exactly as the first `k` units of `src` do — every fact the lexer reads off
///   the *source* rather than off the slice (a mode, a keyword table, a dialect, an interner
///   handle) is the same in both;
/// - and where the source is also [`ToOwned`], the round trip through
///   [`Owned`](ToOwned::Owned) and back through [`Borrow`](core::borrow::Borrow) preserves that
///   too, which is the buffer [`OwnedChunks`] actually hands over.
///
/// # Why it is sealed
///
/// Because an `impl` of it is a promise nobody can check, and a caller-supplied promise is a
/// caller-supplied exemption — the argument [`RefillDriver`] makes about the semantic hook this
/// kit deliberately does not have. An unsealed marker would be that hook with a compile step in
/// front of it. Sealed, the trait says something the kit is actually in a position to say: *tokora
/// knows these sources, and for these it may derive the buffer itself.*
///
/// It costs a slice-invisible source nothing but the shortcut. The tier stays open to it —
/// [`RefillDriver`] is public, and a driver that hands back the buffers your own chunking would
/// hold is a handful of lines — which is exactly where [`RefillDriver`]'s obligation already said
/// the answer lives.
///
/// # The two cells
///
/// A source of `{ text, keywords, prefixes }` whose `Index<RangeTo<usize>>` returns stored prefixes
/// under the other mode. It is a [`Source`], it indexes to itself, and every buffer it yields
/// validates as an equal slice — which is everything [`SameAllocation`] used to require. The
/// shipped driver does not apply to it:
///
/// ```compile_fail
#[doc = include_str!("doctest_mode_source.md")]
/// takes_a_driver::<ModeSource, _>(SameAllocation);
/// ```
///
/// and a driver of the caller's own does, over the same source, differing in that one statement:
///
/// ```
#[doc = include_str!("doctest_mode_source.md")]
/// let chunks = OwnChunks((0..4).map(|k| ModeSource::new(&"kw x"[..k], true, true)).collect());
/// takes_a_driver::<ModeSource, _>(&chunks);
/// ```
pub trait SemanticPrefix:
  Source<usize> + core::ops::Index<core::ops::RangeTo<usize>, Output = Self> + sealed::Sealed
{
}

impl SemanticPrefix for str {}
impl SemanticPrefix for [u8] {}

/// The seal on [`SemanticPrefix`], in a private module so that the promise cannot be made from
/// outside this crate.
pub(crate) mod sealed {
  /// Implemented for exactly the sources whose slice carries all of their lexical semantics.
  pub trait Sealed {}

  impl Sealed for str {}
  impl Sealed for [u8] {}
}

/// The driver that hands back **prefixes of the caller's one buffer**: `&src[..k]`, at every cut
/// the source admits.
///
/// This is what the tier drove before there was a driver, and it is the weaker of the two shipped
/// modes — so it is a value you write and never a default you inherit, for
/// [`Budget`](crate::input::Budget)'s reason: a reduction in what a run certifies has to surface in
/// review. Every leg of every schedule shares one allocation and one base address, so what changes
/// between legs is the buffer's **length** and not the buffer. A lexer whose
/// [`State`](crate::state::State) carries anything derived from *where* the bytes are — a raw
/// pointer, an interner keyed by address, a cached slice — passes this and fails on the first
/// refill a real driver performs.
///
/// Reach for it when [`L::Source`](Lexer::Source) has no owned form to copy into, or when the
/// deployment genuinely re-uses one buffer and never relocates it. Otherwise reach for
/// [`OwnedChunks`].
///
/// It applies to a [`SemanticPrefix`] source and no other, because `&src[..k]` is a buffer the
/// *kit* derived rather than one the driver was asked for — see that trait for the red a shipped
/// driver could otherwise produce against a conforming lexer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SameAllocation;

impl<'inp, S> RefillDriver<'inp, S> for SameAllocation
where
  S: SemanticPrefix + ?Sized,
{
  fn buffer(&self, _idx: usize, src: &'inp S, k: usize) -> Option<&'inp S> {
    // This driver's whole claim is that it narrows nothing, so the only `None` is the position no
    // buffer exists at. The kit already filters those out before asking; the guard is here so that
    // the impl is total for a caller who reaches it another way, rather than a panic on `[..k]`.
    src.is_boundary(k).then(|| &src[..k])
  }
}

/// A driver that **owns** its buffers: one separately allocated copy of every prefix its cut rule
/// admits, for every input in the corpus.
///
/// This is the driver a refilling caller actually is. Each leg is handed a buffer whose bytes live
/// in storage of the driver's own, so the address a leg lexes at is not the address the leg before
/// it lexed at and is not the source's — which is what makes ***does state survive a change of
/// buffer*** the thing under test rather than *does state survive a change of length*.
///
/// The buffers are keyed by the input's **position in the corpus**, so build this from the same
/// inputs, in the same order, as the [`Harness`].
///
/// Like [`SameAllocation`] it applies to a [`SemanticPrefix`] source and no other: the copy it
/// keeps is `src[..k].to_owned()`, which is the kit deriving a buffer through the source's own
/// indexing and its own `ToOwned` rather than being handed one.
///
/// # Cost
///
/// One copy per admitted cut, so Θ(n²) bytes for an input of n units, held for as long as the
/// driver lives. A conformance corpus is small by construction — every tier here is already Θ(n²)
/// in lexing for the same reason.
pub struct OwnedChunks<S>
where
  S: ToOwned + ?Sized,
{
  /// `bufs[idx][k]` is the buffer for cut `k` of input `idx`, or `None` where the cut rule refused
  /// it. Only `k < len` is stored: the last leg of a schedule is the source itself.
  bufs: Vec<Vec<Option<S::Owned>>>,
}

impl<S> core::fmt::Debug for OwnedChunks<S>
where
  S: ToOwned + ?Sized,
{
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    // The buffers themselves are the corpus repeated Θ(n) times; what a reader wants is the shape.
    f.debug_struct("OwnedChunks")
      .field("inputs", &self.bufs.len())
      .field(
        "buffers",
        &self
          .bufs
          .iter()
          .map(|per| per.iter().filter(|b| b.is_some()).count())
          .sum::<usize>(),
      )
      .finish()
  }
}

impl<S> OwnedChunks<S>
where
  S: SemanticPrefix + ToOwned + ?Sized,
{
  /// Copies every prefix of every input that the source admits a cut at — the widest rule there is,
  /// and the one to use unless the driver being modelled genuinely cannot end a chunk somewhere.
  #[must_use]
  pub fn over<'a, I>(inputs: I) -> Self
  where
    I: IntoIterator<Item = &'a S>,
    S: 'a,
  {
    Self::over_cuts(inputs, |_, _| true)
  }

  /// Copies every prefix of every input that the source admits a cut at **and** `admits` accepts.
  ///
  /// # A cut rule is an exemption, and it is one you write
  ///
  /// [`Source::is_boundary`] answers *where can this source be sliced*, which for `[u8]` is every
  /// byte index — including one inside a UTF-8 code point. A driver whose chunks are always code
  /// point aligned never delivers that buffer, so a lexer written for it can be reported diverging
  /// on a schedule its driver cannot produce: the kit convicting a lexer of something that is not
  /// the lexer's, which is the one failure a test kit can least afford (#295). This is the channel
  /// for saying which cuts are real.
  ///
  /// It is also, unavoidably, a channel for saying *do not test the cut where I am broken*. The kit
  /// narrows that as far as it can and no further: the rule sees only `(src, k)` and never the
  /// lexer, it can only remove cuts the source already admits, a rule that admits nothing below the
  /// source length is **refused** rather than certified, and [`RefillCoverage`] hands back the
  /// number of cuts the run actually drove against the number the source offered, so a suspiciously
  /// small one is a number rather than a silence. What no kit can do is tell a driver's real chunk
  /// rule from a convenient one. That is why this is a value in the caller's own source, reviewable
  /// the way [`Budget::Unbounded`](crate::input::Budget::Unbounded) is, rather than a knob with a
  /// permissive default.
  #[must_use]
  pub fn over_cuts<'a, I, F>(inputs: I, admits: F) -> Self
  where
    I: IntoIterator<Item = &'a S>,
    S: 'a,
    F: Fn(&S, usize) -> bool,
  {
    Self {
      bufs: inputs
        .into_iter()
        .map(|src| {
          let len = <S as Source<usize>>::len(src);
          (0..len)
            .map(|k| (src.is_boundary(k) && admits(src, k)).then(|| src[..k].to_owned()))
            .collect()
        })
        .collect(),
    }
  }
}

impl<'inp, S> RefillDriver<'inp, S> for &'inp OwnedChunks<S>
where
  S: SemanticPrefix + ToOwned + ?Sized,
{
  fn buffer(&self, idx: usize, _src: &'inp S, k: usize) -> Option<&'inp S> {
    // Copied out of `&self` first: `Self` is itself a `&'inp _`, and a field read through the outer
    // borrow would hand back the outer borrow's lifetime rather than `'inp`.
    let owner: &'inp OwnedChunks<S> = self;
    owner
      .bufs
      .get(idx)?
      .get(k)?
      .as_ref()
      .map(core::borrow::Borrow::borrow)
  }
}

/// What a [`run_refill`](Harness::run_refill) run actually reached: the cut positions it drove
/// schedules from, the positions the sources offered it, and the cuts whose buffer really did
/// change allocation.
///
/// This exists because a [`RefillDriver`] is allowed to narrow the cut set and the kit cannot tell
/// a driver's real chunk rule from a convenient one. What it can do is hand the numbers back, so a
/// run that covered three cuts out of ninety is a fact in the caller's test rather than a silence.
///
/// That is why the type is `#[must_use]` as well as the method that returns it: a number nobody
/// reads is the silence it was built to replace. The two requirements a caller actually has are
/// [`require_every_admissible_cut`](Self::require_every_admissible_cut) and
/// [`require_every_cut_relocated`](Self::require_every_cut_relocated), which return `&Self` so
/// that requiring both is one chain and the chain is a statement rather than another value to
/// drop.
///
/// # What is and is not counted
///
/// A **cut** here is a position `k` strictly below the source length. The source length itself is
/// every schedule's last leg unconditionally — it is what the oracle comparison is against — so
/// counting it would add one to every input and distinguish nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[must_use = "this is what the refill run certified, and the kit cannot check the two facts it \
              counts; see `Harness::run_refill`"]
pub struct RefillCoverage {
  /// One entry per corpus input, in corpus order.
  per_input: Vec<InputCoverage>,
}

/// One input's share of a [`RefillCoverage`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct InputCoverage {
  exercised: usize,
  admissible: usize,
  relocated: Option<usize>,
  schedules: usize,
  terminal: usize,
}

impl RefillCoverage {
  /// The number of corpus inputs the run covered.
  #[must_use]
  pub fn inputs(&self) -> usize {
    self.per_input.len()
  }

  /// Cut positions the run drove schedules from, over the whole corpus.
  #[must_use]
  pub fn exercised(&self) -> usize {
    self.per_input.iter().map(|i| i.exercised).sum()
  }

  /// Cut positions the **sources** offered, over the whole corpus: what a driver that narrows
  /// nothing would have reached, and the number [`exercised`](Self::exercised) is read against.
  #[must_use]
  pub fn admissible(&self) -> usize {
    self.per_input.iter().map(|i| i.admissible).sum()
  }

  /// Exercised cuts whose buffer sat at a **different address** from the source's — the number that
  /// separates a change of buffer from a change of length.
  ///
  /// `None` when [`L::Source`](Lexer::Source) cannot answer an address comparison honestly, which
  /// is every source whose [`REFERENT_IS_BYTES`](Source::REFERENT_IS_BYTES) is `false`: for a sized
  /// backing `&Self` addresses the pointer variable and not the bytes, so an inequality there
  /// proves nothing and the crate refuses to read one anywhere else either.
  ///
  /// A run under [`SameAllocation`] over a source that *can* answer reports `Some(0)`, and that
  /// zero is the whole point of the number: every leg shared one base address, so nothing about a
  /// *change* of buffer was tested.
  #[must_use]
  pub fn relocated(&self) -> Option<usize> {
    self
      .per_input
      .iter()
      .try_fold(0, |acc, i| Some(acc + i.relocated?))
  }

  /// Refill schedules the run drove, over the whole corpus.
  ///
  /// The count is derived from the cut set — four shapes around each admitted cut, plus the one
  /// that crosses every cut in turn — so it is a fact about the driver's chunk rule and not
  /// something a caller chooses. It is here to be read against
  /// [`non_certifying`](Self::non_certifying).
  #[must_use]
  pub fn schedules(&self) -> usize {
    self.per_input.iter().map(|i| i.schedules).sum()
  }

  /// Of those schedules, the ones that **certified nothing**: a leg ended on a terminal item — a
  /// lexer error the lexer's own [`Lexer::check`] rejects — so the document ended there and the
  /// schedule drew no comparison at all.
  ///
  /// The input layer ranks a terminal condition ahead of the partial-input holdback: it emits the
  /// item, latches its poison boundary, and never refills. A schedule that reaches one is
  /// therefore not a refill this kit may certify, and the honest report is this number rather
  /// than a comparison against an oracle that ran past the stop.
  ///
  /// Zero on a lexer with no resource limit, which is most of them. A run in which *every*
  /// schedule of some input ended this way is refused outright, tagged `refill-terminal`; a
  /// non-zero count below that is the caller's to read, and `assert_eq!(coverage.non_certifying(),
  /// 0)` is how a caller who expects none says so.
  #[must_use]
  pub fn non_certifying(&self) -> usize {
    self.per_input.iter().map(|i| i.terminal).sum()
  }

  /// [`exercised`](Self::exercised) for one input, by corpus position.
  #[must_use]
  pub fn exercised_at(&self, idx: usize) -> Option<usize> {
    self.per_input.get(idx).map(|i| i.exercised)
  }

  /// [`admissible`](Self::admissible) for one input, by corpus position.
  #[must_use]
  pub fn admissible_at(&self, idx: usize) -> Option<usize> {
    self.per_input.get(idx).map(|i| i.admissible)
  }

  /// Requires that the run drove a schedule from **every cut the sources offered** —
  /// [`exercised`](Self::exercised) equal to [`admissible`](Self::admissible) — and panics
  /// otherwise.
  ///
  /// This is the requirement a caller has whenever the driver is meant to model chunks that can
  /// end anywhere, which is what [`OwnedChunks::over`] builds. It is *not* the requirement of a
  /// caller whose chunks are genuinely narrower — a UTF-8-aligned byte driver exercises fewer cuts
  /// than `[u8]` offers **by construction**, and that gap is the cut rule doing its job. Such a
  /// caller reads the numbers instead, which is why this is a method and not a check inside the
  /// run.
  ///
  /// # Panics
  ///
  /// Panics, tagged `refill-coverage`, when any admissible cut went undriven. Like every other
  /// refusal in this kit it is worded as the kit declining to certify what it was asked for,
  /// because an unmet requirement here is a fact about the driver and never about the lexer.
  pub fn require_every_admissible_cut(&self) -> &Self {
    let (exercised, admissible) = (self.exercised(), self.admissible());
    assert!(
      exercised == admissible,
      "tokora conformance [refill-coverage] the run drove schedules from {exercised} of the \
       {admissible} cut positions the corpus offers, and this call required every one of them. \
       The RefillDriver narrowed the cut set: widen its rule, or — if its chunks really do end \
       only where it says — drop this requirement and read the two numbers, which is the whole \
       reason they are handed back. This is not a verdict on the lexer, which has not been \
       convicted of anything."
    );
    self
  }

  /// Requires that **every exercised cut** got a buffer at an address the source does not share —
  /// [`relocated`](Self::relocated) equal to `Some(exercised())` — and panics otherwise.
  ///
  /// This is the requirement that separates the tier's subject from its neighbour. A run whose
  /// legs all share one allocation certifies that state survives a change of *length*; the
  /// property this tier exists for is that state survives a change of *buffer*, and only a
  /// relocated leg tests it. [`SameAllocation`] cannot satisfy this by construction, and that is
  /// the mode's stated reduction rather than a surprise.
  ///
  /// # Panics
  ///
  /// Panics, tagged `refill-coverage`, when some exercised cut kept the source's address — and,
  /// separately, when the count is [`None`] because
  /// [`REFERENT_IS_BYTES`](Source::REFERENT_IS_BYTES) is `false` for this source and no address
  /// comparison over it proves anything. The second is the kit reporting the requirement
  /// *unanswerable* rather than unmet, which is not the same verdict and is not worded as one.
  pub fn require_every_cut_relocated(&self) -> &Self {
    let exercised = self.exercised();
    let Some(relocated) = self.relocated() else {
      panic!(
        "tokora conformance [refill-coverage] this call required every exercised cut to change \
         allocation, and over this source the kit cannot answer that honestly: \
         `Source::REFERENT_IS_BYTES` is `false`, so `&Self` addresses a pointer variable rather \
         than the bytes and an inequality between two of them proves nothing. The requirement is \
         unanswerable here, not unmet — take it off, or drive the tier over a source whose \
         reference is its data. This is not a verdict on the lexer."
      );
    };
    assert!(
      relocated == exercised,
      "tokora conformance [refill-coverage] {relocated} of the {exercised} cuts this run \
       exercised got a buffer at an address the source does not share, and this call required all \
       of them. A leg that keeps the source's address tests a change of *length*; the property \
       this tier exists for is state surviving a change of *buffer*. `SameAllocation` cannot \
       satisfy this by construction — reach for `OwnedChunks`, or for a driver of your own that \
       owns its buffers. This is not a verdict on the lexer, which has not been convicted of \
       anything."
    );
    self
  }
}

/// The **one** bound on raw lexing the kit has, and the invariant that says why it sits here.
///
/// The counter lives in this private submodule so that its field is unreachable from the rest of
/// the kit; [`LexTally`](tally::LexTally) is the type, re-exported below.
///
/// > **Every [`Lexer::lex`] attempt the kit causes through the input layer, anywhere beneath one
/// > tier's work on one input, is charged to one `LexTally`. The tally is non-rewindable: its only
/// > mutator increments it, and no lexer construction, state clone, cache entry or checkpoint
/// > restore returns capacity to it. Every narrower budget — items per drain, attempts per lexer
/// > instance — exists for a sharper message and is not the bound.**
///
/// # A budget bounds only the loops that increment it
///
/// That sentence is the whole rule, and it is easy to get wrong. The kit lexes in two shapes:
///
/// - **directly**, in [`lex_run`], [`check_sticky`], [`check_resume`] and
///   [`CacheHarness::corpus`](cache::CacheHarness) — there the counter and the
///   `lex()` call are in the *same loop body*, so the counter is the loop's own trip count and
///   bounds it by construction. Those need nothing from here.
/// - **through the input layer**, where the nesting is `Harness` → prefix or schedule → drain loop
///   → [`InputRef::next`](crate::InputRef::next) / [`peek`](crate::InputRef::peek) → the scanner's
///   `while let Some(item)` loop → `lex()`. The kit owns the outermost loops and the innermost
///   call and **none of the ones in between**. Every guard placed on one of those boundaries was
///   escaped by a loop underneath it:
///
///   | guard at | escaped by |
///   |---|---|
///   | one clear per `lex` | `logos` resolving `Skip` with several scans inside one `lex` |
///   | items per `next()` | the scanner looping over the lexer errors it accepts, which the span-end dedup keeps out of the log |
///   | attempts per lexer instance | the layer building a **fresh lexer for every `next()`**, so the counter restarts on every call |
///
///   The third is the trap this type exists to close: a per-instance counter *looks* like it is
///   "inside `next()`", and it is — but a fresh instance per call makes it a per-call counter, and
///   a lexer that spends `limit - 1` attempts before each token walks a `run_partial` corpus in
///   Θ(n³) raw lex work with the item budget flat (the dedup hides the repeats) and the instance
///   budget reset (a new lexer holds it).
///
/// # Why this boundary is the last one
///
/// Two reasons, and the second is the one that matters.
///
/// **There is no loop left above it that lexer behaviour can drive.** The tally is created once per
/// input by the tier entry ([`check_partial`], [`check_integration`]); the only loop above that is
/// `for (idx, src) in self.inputs`, whose trip count is the caller's own input list — data, not
/// behaviour. Everything below it — prefixes, schedules, drains, `next`/`peek` calls, lexer
/// instances, scanner iterations — charges the same counter.
///
/// **And there is nothing left below it to subdivide.** Each guard before this one counted a
/// *proxy* for lexer work — probe clears, items a drain yielded, attempts by one instance — and
/// every proxy had a finer loop underneath it to hide in, which is why the same defect kept
/// reappearing one boundary further out. This counts [`Lexer::lex`] itself, which is the primitive
/// the kit is trying to bound: there is no finer operation for a loop to sit between it and the
/// counter, because the counter *is* at the operation. Raw lexing is also the only unbounded
/// resource down there — a token served from the cache costs no lex, and every other observable the
/// layer reads (`span`, `slice`, `read_frontier`, `bump`) is called a bounded number of times per
/// attempt or per item.
///
/// What that leaves open is only *where the handle is created*, and that is a parameter rather than
/// a mechanism. If a loop is ever added above a tier entry — a repeat knob, a second corpus pass —
/// the repair is to construct the tally one level further out and pass the same handle down. The
/// four relocations before this one each needed a new mechanism; this one would need an argument
/// moved.
///
/// # What it still cannot bound, and why nothing could
///
/// A [`Lexer::lex`] call that never returns. Every lever the kit has is *between* calls, so a lexer
/// that loops inside one is beyond this counter and beyond any counter a kit could hold. What this
/// bounds is the case that looks identical from outside and is not: a lexer that returns promptly,
/// every time, forever.
///
/// # Why it cannot be refunded
///
/// The count lives in a `Cell` behind an [`Rc`] and the handle rides in the lexer's `State`
/// ([`Tallied`]), which is the one channel [`Lexer::with_state`] has. Everything the input layer
/// does to a state — clone it into a [`CachedToken`](crate::cache::CachedToken), stash it in a
/// checkpoint, restore an older one, hand it to a rebuilt lexer — copies the **handle**, and every
/// handle addresses the one cell. So a rollback rewinds the lexer and cannot rewind the tally:
/// what it restores is a pointer, not the count.
///
/// That is the difference from a tally kept *as a field* of the thing being rolled back, which is
/// refunded by the rollback and is therefore not a budget at all.
///
/// # Monotone by construction, not by convention
///
/// The count is a private field of a type in a **private submodule**, so "nothing writes it but
/// [`spend`](LexTally::spend)" is enforced by the compiler rather than asserted in this comment:
/// outside `tally`, the only reachable operations are constructing one, charging one attempt, and
/// reading the total. There is no reset and no setter to reach.
///
/// Nor is there a constructor reachable from a lexer: [`Lexer::new`] is handed only a source, so
/// [`Budgeted::new`] cannot obtain a tally — it builds an already-spent one, so a drive the kit did
/// not seed refuses on its first attempt instead of running unbounded.
/// Which `Input` session a [`Watched`] inside [`Budgeted`] is currently serving, rendered only on
/// a contract violation so passing runs format nothing.
#[derive(Clone, Copy)]
enum SessionCtx {
  /// A standalone or test-driven session named by its tier label.
  Named(&'static str),
  /// `check_partial`'s complete-mode oracle drain.
  PartialComplete,
  /// `check_partial`'s sealed final partial drain.
  PartialFinal,
  /// `check_partial`'s non-final prefix drain at split `k`.
  PartialSplit(usize),
  /// One of `check_integration`'s named schedules.
  Integration(&'static str),
}

impl core::fmt::Display for SessionCtx {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    match *self {
      Self::Named(tier) => f.write_str(tier),
      Self::PartialComplete => f.write_str("partial-equivalence, complete drain"),
      Self::PartialFinal => f.write_str("partial-equivalence, final partial drain"),
      Self::PartialSplit(k) => write!(f, "partial-equivalence, split k={k}"),
      Self::Integration(schedule) => write!(f, "integration/{schedule}"),
    }
  }
}

mod tally {
  use core::cell::Cell;

  use super::{AttemptCeiling, Positions, Rc, SessionCtx};

  /// See the module-level block above this `mod` for the invariant this type carries.
  pub(super) struct LexTally {
    /// Attempts charged so far. Unreachable outside this module, which is what makes
    /// [`spend`](Self::spend) the only writer.
    ///
    /// `u128` rather than `usize` because the ceiling it is compared against is quadratic in the
    /// source while a `usize` is not — see [`lex_attempt_ceiling`](super::lex_attempt_ceiling).
    /// A counter narrower than its own ceiling is a counter that decides verdicts by target width.
    spent: Cell<u128>,
    /// The ceiling, fixed at construction.
    limit: u128,
    /// Whether `limit` is the derived bound or the kit's own counting capacity — the thing that
    /// decides whether exceeding it is a statement about the lexer or about this kit. See
    /// [`AttemptCeiling`](super::AttemptCeiling).
    capacity_bound: bool,
    /// The tier's early-refusal ceiling for a *single* lexer instance, fixed at construction.
    ///
    /// It rides on the tally because the tally is the only thing that reaches a lexer the kit
    /// never constructs — the same channel argument the count itself rests on — and because that
    /// is what makes it a property of the *tier's configured budget* rather than of whichever
    /// prefix the instance happens to be lexing. See [`Budgeted`](super::Budgeted).
    per_instance: usize,
    /// Source units, so the refusal can say what the ceiling was derived from.
    units: usize,
    /// The input index, so the refusal reads like every other message the kit prints.
    idx: usize,
    /// Which tier's work this tally covers.
    tier: &'static str,
    /// Whether [`Watched`](super::Watched) holds sessions under this tally to the position clause.
    positions: Positions,
    /// Which drain or schedule is running right now, for [`Violation::report`](super::Violation::report).
    session: Cell<SessionCtx>,
  }

  impl LexTally {
    /// A tally for one tier's work on one input, enforcing [`Positions::Checked`].
    pub(super) fn new(
      idx: usize,
      tier: &'static str,
      units: usize,
      ceiling: AttemptCeiling,
      per_instance: usize,
    ) -> Rc<Self> {
      Self::with_positions(idx, tier, units, ceiling, per_instance, Positions::Checked)
    }

    /// A tally for one tier's work on one input under `positions`.
    pub(super) fn with_positions(
      idx: usize,
      tier: &'static str,
      units: usize,
      ceiling: AttemptCeiling,
      per_instance: usize,
      positions: Positions,
    ) -> Rc<Self> {
      Rc::new(Self {
        spent: Cell::new(0),
        limit: ceiling.limit(),
        capacity_bound: matches!(ceiling, AttemptCeiling::Capacity),
        per_instance,
        units,
        idx,
        tier,
        positions,
        session: Cell::new(SessionCtx::Named(tier)),
      })
    }

    /// A tally that starts with `spent` attempts already charged — **test-only**, and the one
    /// thing in this module that is not reachable from a shipped build.
    ///
    /// It is a *constructor*, not a writer, which is why it does not weaken the wall above: it
    /// mints a new count, so it cannot return capacity to a tally that already exists, and every
    /// handle a run holds still addresses the one cell it was built with. Nothing outside gains a
    /// reset or a setter.
    ///
    /// It exists because the boundaries [`spend`](Self::spend) is asserted at sit at
    /// [`u128::MAX`], and the only way to reach that count by charging it is to charge it
    /// `u128::MAX` times. A regression that cannot be run is not a regression.
    #[cfg(test)]
    pub(super) fn preloaded(
      idx: usize,
      tier: &'static str,
      units: usize,
      spent: u128,
      ceiling: AttemptCeiling,
      per_instance: usize,
    ) -> Rc<Self> {
      Rc::new(Self {
        spent: Cell::new(spent),
        limit: ceiling.limit(),
        capacity_bound: matches!(ceiling, AttemptCeiling::Capacity),
        per_instance,
        units,
        idx,
        tier,
        positions: Positions::Checked,
        session: Cell::new(SessionCtx::Named(tier)),
      })
    }

    /// Attempts charged so far. Read-only: there is no counterpart that writes it.
    pub(super) fn spent(&self) -> u128 {
      self.spent.get()
    }

    /// The ceiling this tally was built with.
    pub(super) fn limit(&self) -> u128 {
      self.limit
    }

    /// The single-instance early-refusal ceiling this tally was built with.
    pub(super) fn per_instance(&self) -> usize {
      self.per_instance
    }

    /// The input index this tally reports against.
    pub(super) fn idx(&self) -> usize {
      self.idx
    }

    /// Whether lexers built under this tally are held to the position clause.
    pub(super) fn positions(&self) -> Positions {
      self.positions
    }

    /// The current drain or schedule context.
    pub(super) fn session(&self) -> SessionCtx {
      self.session.get()
    }

    /// Updates the current drain or schedule context before an `Input` session runs.
    pub(super) fn set_session(&self, session: SessionCtx) {
      self.session.set(session);
    }

    /// Charges one [`Lexer::lex`](crate::Lexer::lex) attempt. The only mutator, and it only
    /// increments.
    ///
    /// # The check comes before the increment, which is what makes the arithmetic total
    ///
    /// `spent += 1; if spent > limit` cannot be evaluated at all when `limit` is the largest
    /// value the counter holds — the increment overflows before the comparison is reached — so
    /// such a ceiling is not merely one the count stops short of, it is *destructive*. That was a
    /// ceiling the kit handed itself while both were `usize`:
    /// [`lex_attempt_ceiling`](super::lex_attempt_ceiling) saturated to `usize::MAX`, which a
    /// 32-bit target reached at the default multiple over an 11,580-unit source.
    ///
    /// The failure was profile-dependent and release held the bad arm. Debug panicked on the
    /// overflow: the wrong message, but a stop. Release **wrapped the count to zero** and let the
    /// run carry on from there, wrapping again as often as the work asked, with no `lex-budget`
    /// refusal ever printed — precisely the switched-off guard the tally exists to prevent,
    /// arrived at by arithmetic instead of by configuration.
    ///
    /// Asking `spent >= limit` first and incrementing only on the allowed path *removes* the
    /// overflow rather than making it unlikely: the `+ 1` runs only when `spent < limit`, so its
    /// result is at most `limit`, which is at most [`u128::MAX`]. The allowance is unchanged —
    /// `limit` attempts pass and the `limit + 1`-th refuses — so no lexer's verdict moves. The
    /// order is kept even though the ceiling is now `u128` and
    /// [`AttemptCeiling`](super::AttemptCeiling) is exact, because a counter that stays total only
    /// because of a bound proved somewhere else is the one that breaks when that bound moves.
    ///
    /// # Two refusals, because there are two things that can be exceeded
    ///
    /// A [`Derived`](super::AttemptCeiling::Derived) ceiling is the tier's budget, and exceeding
    /// it is a statement about the lexer: it did more raw work than the configured budget allows.
    /// A [`Capacity`](super::AttemptCeiling::Capacity) ceiling is `u128::MAX` because the
    /// derivation did not fit, and exceeding it is a statement about **this kit** — the counter
    /// ran out, and nothing was learned about the lexer either way.
    ///
    /// They are different verdicts, so they are different messages under different tags. Printing
    /// the second as the first is the kit blaming the lexer for the kit's own limit, and a caller
    /// who reads `lex-budget` reasonably takes it as a verdict on their code.
    ///
    /// # Panics
    ///
    /// Panics on the attempt that would exceed the ceiling — tagged `lex-budget` when the ceiling
    /// is the derived bound, and `kit-capacity`, reported as inconclusive, when it is the kit's
    /// counting capacity. The `lex-budget` arm is the intended failure mode: the alternative is
    /// not a passing run, it is a run that does not end, or ends after cubic work.
    pub(super) fn spend(&self) {
      let spent = self.spent.get();
      if spent >= self.limit {
        self.refuse_aggregate();
      }
      self.spent.set(spent + 1);
    }

    /// The aggregate refusal, in whichever of its two kinds this tally's ceiling calls for.
    ///
    /// Split out of [`spend`](Self::spend) so the hot path is the comparison and the increment,
    /// and so the two messages sit beside each other where the difference between them is legible.
    fn refuse_aggregate(&self) -> ! {
      let (idx, tier, limit, units) = (self.idx, self.tier, self.limit, self.units);
      if self.capacity_bound {
        panic!(
          "tokora conformance [input #{idx} {tier} kit-capacity] INCONCLUSIVE — this is a limit \
           of the conformance kit and NOT a verdict on the lexer. The aggregate attempt ceiling \
           this tier derives from its budget over {units} source units does not fit in the u128 \
           the tally counts in, so the kit counted to {limit} attempts and stopped. Nothing here \
           says the lexer failed to terminate, exceeded its budget or broke the contract: the run \
           was abandoned before any of those could be decided. Certify this lexer over a shorter \
           source — the ceiling is quadratic in the source length, so a shorter one is \
           representable long before the lexer's behaviour changes."
        );
      }
      panic!(
        "tokora conformance [input #{idx} {tier} lex-budget] the lexer was asked to lex more \
         than {limit} times over a source of {units} units. This counts every raw Lexer::lex \
         attempt the whole tier made, across every lexer instance the input layer built, in \
         every prefix, schedule and checkpoint lineage — because each of those is a loop the \
         kit does not own, and a per-call or per-instance ceiling resets inside them. The lexer \
         errors one InputRef::next consumes internally are counted too: the span-end dedup keeps \
         repeats out of the item log, so the item budget never sees them. Spans must be monotone \
         and nonempty and the lexer must exhaust."
      );
    }

    /// The refusal for [`Budgeted`](super::Budgeted)'s per-instance early guard, built here so
    /// every `lex-budget` message and every field it reads stays beside the counter.
    pub(super) fn refuse_instance(&self) -> ! {
      let (idx, tier, units, ceiling) = (self.idx, self.tier, self.units, self.per_instance);
      panic!(
        "tokora conformance [input #{idx} {tier} lex-budget] one lexer instance was asked to lex \
         more than {ceiling} times without yielding a token or exhausting — that is one attempt \
         for every item this run's budget allows over its {units} units, plus the probe that \
         would end it, spent inside a single scan. One \
         InputRef::next is served by one lexer, so a single instance spending a whole run's worth \
         of attempts is a scan that is not going to return. This is the early-refusal guard and \
         not the bound — the bound is the tier's whole-run tally, which every one of these \
         attempts was charged to first. Spans must be monotone and nonempty and the lexer must \
         exhaust."
      );
    }
  }
}

use tally::LexTally;

/// A lexer state carrying the run's [`LexTally`] handle beside the wrapped lexer's own state.
///
/// This is how the counter reaches a lexer the kit never constructs: the input layer rebuilds the
/// lexer from `(source, state)` on every operation, so the state is the only channel that survives
/// a rebuild — and, because the handle is an [`Rc`], the only one a checkpoint restore cannot
/// rewind. See [`LexTally`].
struct Tallied<S> {
  /// The wrapped lexer's own state, mirrored — see [`Budgeted`].
  inner: S,
  /// The shared, non-rewindable counter. Cloning this state shares it; nothing copies the count.
  tally: Rc<LexTally>,
}

impl<S> Clone for Tallied<S>
where
  S: Clone,
{
  fn clone(&self) -> Self {
    Self {
      inner: self.inner.clone(),
      tally: Rc::clone(&self.tally),
    }
  }
}

impl<S> core::fmt::Debug for Tallied<S>
where
  S: core::fmt::Debug,
{
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    f.debug_struct("Tallied")
      .field("inner", &self.inner)
      .field("spent", &self.tally.spent())
      .field("limit", &self.tally.limit())
      .finish()
  }
}

impl<S> crate::state::State for Tallied<S>
where
  S: crate::state::State,
{
  type Error = S::Error;

  fn check(&self) -> Result<(), Self::Error> {
    self.inner.check()
  }

  fn take_probe(&mut self) -> Option<crate::state::Probe> {
    self.inner.take_probe()
  }
}

/// `L` under [`Watched`] and the kit's attempt tally — the lexer every [`Input`] in this module
/// actually runs.
type Bud<'inp, L> = Budgeted<'inp, L>;

/// A [`Lexer`] wrapper around [`Watched`] that charges every [`lex`](Lexer::lex) attempt to a
/// shared [`LexTally`].
///
/// Wrapping [`Watched`] rather than raw `L` enforces by type that every `Input` session — partial
/// prefix drains, complete drains, and integration schedules alike — checks every item and every
/// post-exhaustion span against the actual buffer and resume offset before the input layer reads
/// them. Every read the input layer makes is answered from [`Watched`]: `span` with the span it
/// checked, `check` with the verdict its `lex` read, and `read_frontier` with
/// [`Watched::frontier`], so the frontier the holdback acts on is held to check 7 when it is read.
/// `state` answers with the copy described below, and `source` with the buffer the kit built the
/// lexer over. `slice`, which the layer never calls, still reads the lexer, through
/// [`Watched::slice`].
///
/// # The instance ceiling is an optimisation, not the bound
///
/// [`spend`](Self::spend) also refuses once *one instance* has made
/// [`instance_ceiling(budget)`](instance_ceiling) attempts — one for every item the tier's own
/// budget allows, plus the exhaustion probe. It is **not** what bounds the run: [`LexTally`] is. A
/// guard is allowed to be narrower than the bound; it is not allowed to *be* the bound while a
/// loop underneath it resets it, which a count per instance does.
///
/// ## The case it makes clearer
///
/// A lexer that never returns from a single [`InputRef::next`](crate::InputRef::next) — the
/// scanner accepting the same error forever inside one call. The tally catches that too, but only
/// after the whole tier's allowance: `O(units²)` attempts in the partial tier, against `O(units)`
/// here. And the message differs in kind, not only in latency — "one lexer instance was asked to
/// lex more than N times without yielding a token or exhausting" names a scan that will not
/// return, where the aggregate can only report that the tier as a whole did too much work.
///
/// ## Why the number may only come from the tally
///
/// `DEFAULT_BUDGET_MULTIPLE * units + BUDGET_FLOOR`, computed in [`wrap`](Self::wrap) from the
/// source *this instance* was handed, would be wrong twice over: it ignores
/// [`Harness::budget_multiple`], so a lexer certified under a raised budget is refused at the
/// default anyway; and in the partial tier the source is a *prefix*, so the ceiling shrinks with
/// the cut while the run it is bounding does not. Both directions produce the same failure — a
/// **conforming lexer rejected** — which is the one failure a narrower guard may never cause,
/// because the sharper message it exists to give is worth nothing if it is a lie.
///
/// So the number is derived once, from the configured budget, and carried on the tally: every
/// instance under one tier gets the same ceiling, and it is one this run's own item budget already
/// says a conforming lexer stays under. A scan produces at most the items left in the run, and the
/// run may produce at most `budget` of them, so `budget + 1` attempts inside one scan cannot be
/// reached by a lexer the item budget accepts.
///
/// # Why the state is a copy, and taken from the item
///
/// `Self::State` has to be [`Tallied<L::State>`](Tallied) — that is the channel — and
/// [`Lexer::state`] must hand out a `&Tallied<L::State>`, which cannot be synthesised from the
/// inner lexer's `&L::State`. So this holds the composite, and its lexer state is a copy: the seed
/// it was built with until the first item, and then the state [`Watched::lex`] read right after
/// the item it produced last. That is the only window in which the input layer reads `state()` —
/// after a token it caches, puts back or skips, and after a lexer error an emitter rejected — and
/// nothing reads the lexer to refresh the copy: `bump` keeps the seed, and `None` keeps the last
/// item's state, because the layer takes the state at the end of input by `into_state`, which
/// comes from the lexer.
///
/// Nothing goes the other way. [`Lexer::state_mut`] is unreachable here: nothing in the kit or the
/// input layer calls it on a lexer — `InputRef::state_mut` re-keys the *input's* stored state and
/// never reaches the lexer's — and a lexer whose `State` is `()` is entitled to leave that method
/// `unreachable!()`, as in-tree fixtures do, so a wrapper that only exists to count makes no call
/// the input layer does not make.
struct Budgeted<'inp, L>
where
  L: Lexer<'inp>,
{
  inner: Watched<'inp, L>,
  /// The tally handle, beside a copy of the lexer state: the seed until the first item, then the
  /// state [`Watched::lex`] handed back with the item it produced last.
  state: Tallied<L::State>,
  /// Attempts *this instance* has made. The ceiling it fast-fails at is the tally's — see the
  /// type docs for why it may not be computed here. Not the bound.
  spent_here: usize,
}

impl<'inp, L> Budgeted<'inp, L>
where
  L: Lexer<'inp>,
{
  /// Charges one attempt to the shared tally, then to this instance's fast-fail ceiling.
  ///
  /// Both charges check *before* they increment, and this one for the same reason
  /// `LexTally::spend` does: the ceiling it compares against is
  /// [`instance_ceiling(budget)`](instance_ceiling), which is `budget + 1`, and
  /// [`representable_budget`] is permitted to return `usize::MAX - 1` — so `per_instance` can be
  /// [`usize::MAX`], a value `spent_here` cannot exceed.
  ///
  /// Under an increment-first order that is where `spent_here += 1` would overflow. Checking first
  /// is what removes it rather than making it unlikely: the increment runs only when
  /// `spent_here < per_instance`, so the count lands exactly on the ceiling and the next attempt
  /// takes the refusal. The tally is charged before either, so the aggregate bound sees every
  /// attempt this guard is about to refuse.
  fn spend(&mut self) {
    self.state.tally.spend();
    if self.spent_here >= self.state.tally.per_instance() {
      self.state.tally.refuse_instance();
    }
    self.spent_here += 1;
  }

  /// Wraps `inner` around the state that carries the tally — which is also where the instance
  /// ceiling comes from, so nothing about this instance's own source enters it.
  fn wrap(inner: Watched<'inp, L>, state: Tallied<L::State>) -> Self {
    Self {
      inner,
      state,
      spent_here: 0,
    }
  }

  /// Reports what [`Watched`] found against the session this instance is lexing for.
  fn report(&self, violation: Violation<'inp, L>) -> ! {
    violation.report(
      self.state.tally.idx(),
      format_args!("{}", self.state.tally.session()),
    )
  }
}

impl<'inp, L> Lexer<'inp> for Budgeted<'inp, L>
where
  L: Lexer<'inp>,
{
  type State = Tallied<L::State>;
  type Source = L::Source;
  type Token = L::Token;
  type Span = L::Span;
  type Offset = L::Offset;

  const SURFACES_TRIVIA: bool = L::SURFACES_TRIVIA;

  /// The one constructor with no channel for the shared tally, so it mints **no capacity**: the
  /// tally it builds is already spent and the first attempt refuses. The kit never takes this
  /// path — every drive is seeded through [`Input::with_state_and_context`] with a state the tier
  /// built — and a drive that did would be a drive with no bound, which is the defect this whole
  /// type exists to make impossible.
  fn new(src: &'inp Self::Source) -> Self {
    let units = src.slice(..).map(|s| s.len()).unwrap_or(0);
    let subject = Subject::<L>::new(src, Positions::Checked);
    let state = Tallied {
      inner: subject.initial_state(),
      tally: LexTally::new(usize::MAX, "unseeded", units, AttemptCeiling::Derived(0), 0),
    };
    Self::wrap(subject.fresh(), state)
  }

  fn with_state(src: &'inp Self::Source, state: Self::State) -> Self {
    let inner = Subject::<L>::new(src, state.tally.positions()).with_state(state.inner.clone());
    Self::wrap(inner, state)
  }

  fn check(&self) -> Result<(), <Self::Token as Token<'inp>>::Error> {
    self.inner.verdict().map_err(Clone::clone)
  }

  fn state(&self) -> &Self::State {
    &self.state
  }

  fn state_mut(&mut self) -> &mut Self::State {
    unreachable!(
      "tokora conformance: nothing in the kit or the input layer calls Lexer::state_mut on a lexer — InputRef::state_mut re-keys the input's own stored state — so Budgeted has no state to hand out"
    )
  }

  fn into_state(self) -> Self::State {
    Tallied {
      inner: self.inner.into_state(),
      tally: self.state.tally,
    }
  }

  fn source(&self) -> &'inp Self::Source {
    self.inner.buffer()
  }

  fn span(&self) -> Self::Span {
    self.inner.span()
  }

  fn slice(&self) -> <Self::Source as Source<Self::Offset>>::Slice<'inp> {
    self.inner.slice()
  }

  fn lex(&mut self) -> Option<Result<Self::Token, <Self::Token as Token<'inp>>::Error>> {
    self.spend();
    match self.inner.lex() {
      Ok(Some(item)) => {
        self.state.inner = item.state;
        Some(item.item)
      }
      Ok(None) => None,
      Err(violation) => self.report(violation),
    }
  }

  fn read_frontier(&self) -> ReadFrontier<Self::Offset> {
    self
      .inner
      .frontier()
      .unwrap_or_else(|violation| self.report(violation))
  }

  fn bump(&mut self, n: &Self::Offset) {
    self.inner.bump(n);
  }
}

/// `multiple * units + BUDGET_FLOOR`, or `None` when that does not fit in a `usize` **with room
/// left above it for the exhaustion probe**.
///
/// The one place either budget knob turns into a number, so the "a ceiling must be a value a
/// counter can exceed" rule is stated once. `None` is not a clamp on purpose, and the two
/// directions fail differently rather than both being "the guard stops working":
///
/// - **Clamping to [`usize::MAX`]** does not leave the guards inert. It makes
///   [`instance_ceiling`]'s `+ 1` **overflow** — a ceiling of `0` in release, refusing every lexer
///   immediately — and puts the item guards `out.len() > budget` past any length a `Vec` reaches.
///   The one guard that keeps working is the aggregate tally, which derives a `u128` ceiling from
///   this number rather than comparing against it.
/// - **Clamping to anything smaller** silently substitutes a ceiling the caller did not ask for,
///   and then reports the difference as their lexer's fault.
///
/// Both callers panic instead and say which knob to lower.
///
/// The **strict** upper bound is what makes [`instance_ceiling`]'s `+ 1` total.
/// `checked_add(BUDGET_FLOOR)` alone permits `usize::MAX`, and a derivation that adds to the
/// budget overflows there — arithmetic reaching the same broken ceiling the clamp above would have
/// configured.
fn representable_budget(multiple: usize, units: usize) -> Option<usize> {
  let budget = multiple.checked_mul(units)?.checked_add(BUDGET_FLOOR)?;
  (budget < usize::MAX).then_some(budget)
}

/// The per-lexer-instance early-refusal ceiling for a tier whose item budget is `budget`.
///
/// One full pass: every item the run is allowed to produce, plus the exhaustion probe that ends
/// it. See [`Budgeted`] for why the guard exists and why this is the only number it may use.
///
/// Cannot overflow: every budget in the kit comes from [`representable_budget`], which returns only
/// values strictly below [`usize::MAX`].
fn instance_ceiling(budget: usize) -> usize {
  budget + 1
}

/// A tier's aggregate attempt ceiling, and **whose limit it is** — the lexer's budget, or the
/// kit's own arithmetic.
///
/// The distinction exists because the two are different verdicts and only one of them is about the
/// lexer. Exceeding a [`Derived`](Self::Derived) ceiling says the lexer did more raw work than the
/// configured budget allows; exceeding a [`Capacity`](Self::Capacity) one says the kit stopped
/// counting. Reporting the second as the first is the kit blaming the lexer for its own limit, and
/// the caller reads a `lex-budget` refusal as a verdict on their code. See
/// [`LexTally::spend`](tally::LexTally::spend), which chooses the message from this.
#[derive(Clone, Copy)]
enum AttemptCeiling {
  /// The number [`lex_attempt_ceiling`]'s formula asks for, represented exactly.
  Derived(u128),
  /// The derivation exceeded [`u128::MAX`], so this is the widest total the tally can count to
  /// rather than the bound the formula asks for. Unreachable by any source a machine can hold —
  /// see [`lex_attempt_ceiling`] — and handled anyway, because a caller who does arrive here must
  /// be told the truth about why.
  Capacity,
}

impl AttemptCeiling {
  /// The number the tally compares against, either way.
  fn limit(self) -> u128 {
    match self {
      Self::Derived(limit) => limit,
      Self::Capacity => u128::MAX,
    }
  }
}

/// The aggregate ceiling for a tier that performs `drains` full drains of a source whose item
/// budget is `budget`.
///
/// Derived, not guessed, and deliberately loose. One drain yields at most `budget` items before
/// its own item guard fires, and a conforming lexer spends about one attempt per item plus one
/// exhaustion probe — so `budget + 1` is a full pass. [`ATTEMPTS_PER_DRAIN_MULTIPLE`] passes per
/// drain is the slack for everything the layer legitimately re-lexes: a peek window refilled
/// behind a restore, a region re-scanned after a checkpoint, a partial-mode holdback re-read once
/// the buffer grows.
///
/// Loose is the right direction here. The failure this bounds is *asymptotic* — a lexer evading it
/// needs work that grows faster than the ceiling, so any constant works — while the failure a
/// tight ceiling would cause is a **false refusal** of a legitimate lexer, which no constant fixes.
///
/// # Why the arithmetic is `u128` and not the host's `usize`
///
/// The formula is **quadratic in the source** — `drains` is `units + 3` in the partial tier,
/// because [`check_partial`] drives every split point — while a `usize` is not. Computed in
/// `usize` it saturated, and on a 32-bit target it saturated at **127** units at the maximum
/// multiple and at **11,580** units at the default one. The tally then stopped being a bound
/// derived from the source and became a flat cap of `usize::MAX` attempts, flat while the formula
/// it replaced kept growing: about **75× short** at 100,000 units, against the 320,035,600,844 the
/// derivation asks for.
///
/// **That cap was reachable by an ordinary lexer over an ordinary source**, which is what made it
/// a defect rather than a recorded cost. A conforming [`SpanEnd`](ReadFrontier::SpanEnd) lexer
/// emitting one item per byte spends about one attempt per item, and the partial sweep drives it
/// over every split of the source: over 100 KB that is on the order of five billion prefix
/// attempts — already past `usize::MAX` at 32 bits before the two full-input drains are counted.
/// Such a lexer passed at 64 bits and took an ordinary `lex-budget` refusal at 32, and no
/// [`budget_multiple`](Harness::budget_multiple) setting helped, because every permitted one
/// collapses to the same cap.
///
/// So the ceiling and the count are `u128`, which is width-independent: the number this returns is
/// the same on every target, and the 32-bit refusal is gone rather than merely raised. What that
/// costs is 16-byte arithmetic on a comparison made once per [`Lexer::lex`] attempt in a
/// conformance kit — a test harness that already clones a lexer state per attempt.
///
/// # The residue, and why it is reported as the kit's limit
///
/// `u128` is still finite, so the product is computed with **checked** arithmetic and
/// [`AttemptCeiling::Capacity`] records the one case it does not fit. That is exact rather than a
/// saturation sniffed after the fact: `Capacity` is returned when and only when the derivation
/// genuinely overflowed, so the flag never mislabels a ceiling that happens to be large.
///
/// Reaching it needs roughly 2⁵⁵ source units — about 36 petabytes in one slice — so nothing that
/// runs will see it. It is distinguished anyway, because the alternative is the failure this
/// function just stopped committing: telling a caller their lexer violated the contract when what
/// happened is that the kit ran out of counter. A `Capacity` refusal is reported as
/// **inconclusive** and tagged `kit-capacity`, not `lex-budget`.
///
/// Checked here does not mean panicking here, which is the choice the saturating version got right
/// and this one keeps. Refusing at derivation time rejects *every* lexer over such a source rather
/// than only the one that outruns the counter, and a kit that will not run is worth less than one
/// that runs and says honestly where it stopped.
fn lex_attempt_ceiling(drains: usize, budget: usize) -> AttemptCeiling {
  (drains as u128)
    .checked_mul(ATTEMPTS_PER_DRAIN_MULTIPLE as u128)
    // `budget` is a `usize`, so `+ 1` is exact in `u128` at every width.
    .and_then(|passes| passes.checked_mul(budget as u128 + 1))
    .and_then(|total| total.checked_add(BUDGET_FLOOR as u128))
    .map_or(AttemptCeiling::Capacity, AttemptCeiling::Derived)
}

/// The emitter error the partial check surfaces: the input layer builds it from the frontier
/// [`Incomplete`] (via [`SurfaceIncomplete`](crate::input::SurfaceIncomplete)), and it is the only
/// thing that reaches the `Err` channel — [`ItemRecorder`] never rejects a diagnostic. Retains the
/// reported resume offset so [`check_partial`] can verify it is a valid boundary of the prefix and
/// source.
#[derive(Debug)]
struct PartialProbe<O>(O);

impl<O> From<Incomplete<O>> for PartialProbe<O> {
  #[inline(always)]
  fn from(incomplete: Incomplete<O>) -> Self {
    Self(incomplete.into_offset())
  }
}

impl<O> MaybeIncomplete for PartialProbe<O> {
  #[inline(always)]
  fn is_incomplete(&self) -> bool {
    true
  }
}

/// One item of a committed stream — the unit **both** tiers that drive an `Input` compare, the
/// partial one and the integration one.
///
/// A committed **token** and a **lexer error** are both items, because the input layer lexes bytes
/// and then either commits a token or refuses the region and reports it. Truncation can turn one
/// into the other, and a comparison over tokens alone cannot see that: a refusal leaves no trace
/// in the token stream at all. So the error is an item here, and the prefix property is asked of
/// the interleaved sequence.
///
/// The integration tier holds the same values in the same enum, and reached them a release later:
/// it reduced every committed token to `(kind, span)` and discarded the `L::Token` its drain loop
/// already had in hand, which is #269's projection surviving at the one tier neither #269 nor
/// #295 touched. The two tiers differ in *how* they sequence the arms and not in what an item is
/// or in how two of them are compared — see [`check_integration`] for the sequencing difference
/// and why it is a property of the input layer rather than of this type.
enum StreamItem<'inp, L>
where
  L: Lexer<'inp>,
{
  /// A committed token — the **whole token**, not only its kind, plus its span.
  ///
  /// The kind alone was not enough, and the gap was not academic: a `Value(last_byte)`-shaped
  /// token can hold one kind and a one-byte span while its payload is decided by a byte that has
  /// not arrived, so the prefix and the complete parse yield tokens that agree on everything this
  /// tier compared and disagree on the value a parser callback receives. Both runs passed and the
  /// AST changed. The token is `Clone`, so keeping it costs a clone per item in a test kit.
  Token(L::Token, L::Span),
  /// A lexer error the input layer raised over bytes it lexed and refused: its span and the
  /// **payload itself** — see [`ItemRecorder`] for what that does and does not assert.
  LexerError(L::Span, <L::Token as Token<'inp>>::Error),
}

impl<'inp, L> Clone for StreamItem<'inp, L>
where
  L: Lexer<'inp>,
{
  fn clone(&self) -> Self {
    match self {
      Self::Token(tok, span) => Self::Token(tok.clone(), span.clone()),
      Self::LexerError(span, payload) => Self::LexerError(span.clone(), payload.clone()),
    }
  }
}

impl<'inp, L> StreamItem<'inp, L>
where
  L: Lexer<'inp>,
{
  /// The item's span end — the offset the "strictly before the cut" filter reads.
  fn end(&self) -> &L::Offset {
    match self {
      Self::Token(_, span) | Self::LexerError(span, _) => span.end_ref(),
    }
  }

  /// Whether two items agree on discriminant, span, and **value** — the token itself on one arm,
  /// the error payload on the other — and, when they do not, **which of those decided it**.
  ///
  /// # The order the components are consulted in, and what rests on it
  ///
  /// Discriminant, then the components bounded to a *total* equality ([`kind`](Token::kind) is
  /// `Eq`, the span is `Ord`), then the payload, whose [`PartialEq`] promises no reflexivity.
  /// Two sides can differ in several components at once, and this names the first **conclusive**
  /// one in that order — the first whose own comparison the kit can convict on. A divergence a
  /// sound total equality settles is therefore never attributed to a partial one, and the answer
  /// is a true statement about a comparison that really failed either way.
  ///
  /// The word doing the work is *conclusive*. `Eq` promises reflexivity and nothing checks the
  /// promise, so a `Kind` or a span can be as unusable as a `NaN`; when the earlier component is
  /// the unusable one, [`Ranking`] holds it as a fallback and the payload behind it gets to
  /// speak. That is not the order failing — it is the order applying to the evidence the kit
  /// actually has.
  ///
  /// Nothing about **correctness** rests on the order, which is the point of stating it. The
  /// refusal asks its question of whichever component is named, so it fires exactly when nothing
  /// the kit could convict on was found — under this order or any other. What the order buys is a
  /// *diagnosis*: the strongest evidence available gets to speak.
  ///
  /// # Semantically, never by rendering
  ///
  /// The error arm compared `format!("{payload:?}")` until this. Both sides do come from the same
  /// build of the same lexer inside one [`run_partial`](Harness::run_partial) call, so that was
  /// proof against *wording drift* — and silent about the two properties a comparison key actually
  /// needs:
  ///
  /// - `Debug` is not **injective**. Two distinct payloads may render identically (a hand-written
  ///   `Debug` that prints one string for several variants is legal and not rare), and then a
  ///   payload that genuinely moves between the prefix and the complete input compares equal. The
  ///   defect is present and the check is green.
  /// - `Debug` is not **stable**. A rendering that includes an address, a counter or any other
  ///   incidental fails between the separately constructed oracle and prefix lexers even though
  ///   the payloads are equal — a red on a conforming lexer.
  ///
  /// The two errors run in opposite directions, so no amount of care with the *rendering* fixes
  /// both. Value equality fixes both at once, which is why [`run_partial`](Harness::run_partial)
  /// asks for `PartialEq` on the token and the error rather than for a well-behaved `Debug`.
  ///
  /// # The kind is compared as well as the token
  ///
  /// Redundant for any token whose `PartialEq` agrees with its [`kind`](Token::kind), which is
  /// every sane one. It is kept because the two are independent caller code: a `PartialEq` that
  /// ignores a field [`kind`](Token::kind) reads is coarser than the classification the parser
  /// sees, and this comparison is the only thing standing between that and a silent pass. It can
  /// only ever red *more*.
  fn compare(&self, other: &Self) -> Comparison
  where
    <L::Token as Token<'inp>>::Kind: PartialEq,
    L::Token: PartialEq,
    <L::Token as Token<'inp>>::Error: PartialEq,
  {
    match (self, other) {
      (Self::Token(a, sa), Self::Token(b, sb)) => Comparison::ranked(&[
        &|| compare_by(Decided::KIND, &a.kind(), &b.kind()),
        &|| compare_span(sa, sb),
        &|| compare_by(Decided::TOKEN_PAYLOAD, a, b),
      ]),
      (Self::LexerError(sa, a), Self::LexerError(sb, b)) => {
        Comparison::ranked(&[&|| compare_span(sa, sb), &|| {
          compare_by(Decided::ERROR_PAYLOAD, a, b)
        }])
      }
      // A committed token against a lexer error. This tier exists to catch exactly that, and no
      // caller equality was consulted to find it — see [`Decided::Discriminant`].
      _ => Comparison::Differs(Decided::Discriminant),
    }
  }

  /// A human-readable one-line rendering for panic context.
  ///
  /// `Debug` is the right tool *here* and the wrong one in [`compare`](Self::compare): this text is
  /// read by a person diagnosing a failure, and nothing is decided from it.
  fn describe(&self) -> String
  where
    <L::Token as Token<'inp>>::Kind: core::fmt::Debug,
  {
    match self {
      Self::Token(tok, span) => format!("token {:?}@{span:?} (payload {tok:?})", tok.kind()),
      Self::LexerError(span, payload) => format!("lexer error {payload:?}@{span:?}"),
    }
  }
}

/// The shared, ordered log both partial-tier drains append to: [`ItemRecorder`] pushes each
/// lexer error the input layer reports, the drain loop pushes each token `next` hands back, and
/// because the layer reports an error during the very `next` call that goes on to find the
/// following token, the vector ends up being the interleaved item stream in production order.
type StreamLog<'inp, L> = Rc<RefCell<Vec<StreamItem<'inp, L>>>>;

/// The emitter **both** `Input`-driving tiers run under, and the reason neither is [`Silent`].
///
/// `Silent` discards every lexer error, which made the whole error arm invisible to chunked
/// equivalence: a lexer could refuse a region on a truncated buffer and tokenize the same region
/// once the missing bytes arrived, and the check saw an empty token list on one side and a token
/// on the other — a legal *prefix*, and green.
///
/// The integration tier ran under `Silent` for one release longer, and the same sentence applies
/// to it with "truncated buffer" replaced by "schedule": a refusal raised by the straight drain
/// and not by `peek-heavy` — or raised by both with a payload that moved — left the two token
/// streams identical, so the whole error arm of the committed stream was outside every one of
/// that tier's five comparisons. See [`check_integration`].
///
/// # What it compares, and what it deliberately does not
///
/// It records exactly three things per error: that the item **was** an error, its **span**, and
/// the lexer's error **payload itself**. That is the minimum that separates the two divergences the
/// token-only comparison could not see — an error that becomes a token at the same span, and an
/// error whose payload changes once the missing bytes arrive.
///
/// It deliberately records **nothing from the diagnostic channel**: no rendered message, no
/// [`Severity`](crate::emitter::Severity), no label stack, no `Diagnostic`. That is why this is a
/// purpose-built recorder and not [`Verbose`](crate::emitter::Verbose) — collecting diagnostics
/// would put presentation into a correctness check. Nor does it record the parser-facing doors
/// ([`emit_error`](Emitter::emit_error),
/// [`emit_unexpected_token`](Emitter::emit_unexpected_token)); the tier runs no parser, so the
/// only route into [`emit_lexer_error`](Emitter::emit_lexer_error) is the input layer's own
/// deduped refusal, arriving through the default
/// [`commit_lexer_error`](Emitter::commit_lexer_error) forward.
///
/// # It records the payload, not a rendering of it
///
/// This recorded `format!("{payload:?}")` until 0.11.0, defended on the ground that both sides of
/// every comparison come from the same build of the same lexer inside one
/// [`run_partial`](Harness::run_partial) call — the complete parse is the oracle, never a recorded
/// string — so editing an error type's `Debug` moves `expected` and `got` together. That argument
/// is **true**, and it answers only the question of wording drift. It is silent about the two
/// properties a comparison key has to have, and `Debug` has neither: it is not injective, so a
/// payload that really does move can render identically and pass; and it is not stable, so a
/// payload rendering an address or a counter reds on a conforming lexer. See
/// [`StreamItem::compare`] for the full argument and for what the bound on
/// [`run_partial`](Harness::run_partial) buys.
struct ItemRecorder<'inp, L>
where
  L: Lexer<'inp>,
{
  log: StreamLog<'inp, L>,
}

impl<'inp, L> Emitter<'inp, L> for ItemRecorder<'inp, L>
where
  L: Lexer<'inp>,
{
  type Error = PartialProbe<L::Offset>;

  fn emit_lexer_error(
    &mut self,
    err: Spanned<<L::Token as Token<'inp>>::Error, L::Span>,
  ) -> Result<(), Self::Error> {
    let (span, payload) = err.into_components();
    self
      .log
      .borrow_mut()
      .push(StreamItem::LexerError(span, payload));
    Ok(())
  }

  fn emit_unexpected_token(&mut self, _: UnexpectedTokenOf<'inp, L>) -> Result<(), Self::Error> {
    Ok(())
  }

  fn emit_error(&mut self, _: Spanned<Self::Error, L::Span>) -> Result<(), Self::Error> {
    Ok(())
  }

  /// A recording emitter owes the log the same rollback discipline a collecting one does, so the
  /// mark is the log's length and a rewind truncates to it. The partial tier's two drains are
  /// straight forward drains and never save or restore, so this was written for a schedule that
  /// did not exist yet; three of the integration tier's five now do exactly that, and the
  /// discipline is what makes their error streams comparable at all — a restore that rewinds the
  /// dedup watermark without rewinding the log would leave every re-lexed refusal recorded twice.
  fn checkpoint(&mut self) -> u64 {
    self.log.borrow().len() as u64
  }

  fn rewind(&mut self, _: &Cursor<'inp, '_, L>, checkpoint: u64) {
    self.log.borrow_mut().truncate(checkpoint as usize);
  }
}

/// The context both `Input`-driving tiers parse under: an [`ItemRecorder`] over [`PartialProbe`]
/// and the default cache.
///
/// One alias for both, because the tiers differ in the input's *completeness mode* and in nothing
/// the context carries. [`PartialProbe`] is uninhabited on the integration tier — its only
/// constructor is `From<Incomplete>`, which a [`Complete`](crate::input::Complete) input never
/// raises — so a `next()` there still cannot fail, exactly as it could not under [`Silent`].
type RecordingCtx<'inp, L> = (ItemRecorder<'inp, L>, DefaultCache<'inp, L>);

/// Seeds the state every drive in this module starts from: the caller's lexer state under the
/// tier's shared [`LexTally`].
///
/// This is the *only* way an `Input` in this module is constructed, and it is why no drive site can
/// forget the tally: [`Lexer::new`] on [`Budgeted`] mints no capacity, so a drive that skipped this
/// would refuse on its first attempt rather than run unbounded.
fn seeded<'inp, L>(src: &'inp L::Source, tally: &Rc<LexTally>) -> Tallied<L::State>
where
  L: Lexer<'inp>,
{
  Tallied {
    inner: Subject::<L>::new(src, tally.positions()).initial_state(),
    tally: Rc::clone(tally),
  }
}

/// Drives a partial input over `src` at `is_final`, returning the committed **item** stream —
/// tokens and lexer errors interleaved in production order — and the reported [`Incomplete`]
/// resume offset when the drain terminated incomplete (`None` at genuine end of input).
fn partial_stream<'inp, L>(
  src: &'inp L::Source,
  tally: &Rc<LexTally>,
  is_final: bool,
  budget: usize,
  idx: usize,
) -> (Vec<StreamItem<'inp, Bud<'inp, L>>>, Option<L::Offset>)
where
  L: Lexer<'inp>,
  L::State: Clone,
{
  let log: StreamLog<'inp, Bud<'inp, L>> = Rc::new(RefCell::new(Vec::new()));
  let context = crate::input::InputContext::new(
    ItemRecorder {
      log: Rc::clone(&log),
    },
    DefaultCache::<'inp, Bud<'inp, L>>::default(),
  );
  let state = seeded::<L>(src, tally);
  let mut input = Input::<
    'inp,
    Bud<'inp, L>,
    RecordingCtx<'inp, Bud<'inp, L>>,
    (),
    Partial,
  >::with_state_and_context(src, state, context);
  // The driver states the world fact before any handle exists — the only place it can.
  if is_final {
    input.seal();
  }
  let mut ir = input.as_ref();
  let incomplete = loop {
    if log.borrow().len() > budget {
      panic!(
        "tokora conformance [input #{idx} partial-equivalence] a partial drain exceeded the budget of {budget} items (the lexer may not terminate or re-lexes without progress)"
      );
    }
    match ir.next() {
      Ok(Some(spanned)) => {
        let (span, tok) = spanned.into_components();
        log.borrow_mut().push(StreamItem::Token(tok, span));
      }
      Ok(None) => break None,
      Err(PartialProbe(at)) => break Some(at),
    }
  };
  let out = core::mem::take(&mut *log.borrow_mut());
  (out, incomplete)
}

/// Drives a complete input over `src`, returning the committed item stream — the oracle a chunked
/// partial run is checked against.
fn complete_stream<'inp, L>(
  src: &'inp L::Source,
  tally: &Rc<LexTally>,
  budget: usize,
  idx: usize,
) -> Vec<StreamItem<'inp, Bud<'inp, L>>>
where
  L: Lexer<'inp>,
  L::State: Clone,
{
  let log: StreamLog<'inp, Bud<'inp, L>> = Rc::new(RefCell::new(Vec::new()));
  let context = crate::input::InputContext::new(
    ItemRecorder {
      log: Rc::clone(&log),
    },
    DefaultCache::<'inp, Bud<'inp, L>>::default(),
  );
  let state = seeded::<L>(src, tally);
  let mut input = Input::<
    'inp,
    Bud<'inp, L>,
    RecordingCtx<'inp, Bud<'inp, L>>,
    (),
    Complete,
  >::with_state_and_context(src, state, context);
  let mut ir = input.as_ref();
  loop {
    if log.borrow().len() > budget {
      panic!(
        "tokora conformance [input #{idx} partial-equivalence] a complete drain exceeded the budget of {budget} items"
      );
    }
    match ir
      .next()
      .unwrap_or_else(|_| unreachable!("complete mode never surfaces Incomplete"))
    {
      Some(spanned) => {
        let (span, tok) = spanned.into_components();
        log.borrow_mut().push(StreamItem::Token(tok, span));
      }
      None => break,
    }
  }
  core::mem::take(&mut *log.borrow_mut())
}

/// The partial-equivalence check for one source: exhaustive over every split point.
fn check_partial<'inp, L>(idx: usize, src: &'inp L::Source, budget: usize, positions: Positions)
where
  L: Lexer<'inp, Offset = usize>,
  L::State: Clone,
  L::Source: core::ops::Index<core::ops::RangeTo<usize>, Output = L::Source>,
  <L::Token as Token<'inp>>::Kind: PartialEq + core::fmt::Debug,
  L::Token: PartialEq,
  <L::Token as Token<'inp>>::Error: PartialEq,
{
  // ONE tally for the whole tier's work on this input, and it is the bound. The `log.len()`
  // budgets these drains also carry are per-`next()`; the instance ceiling inside `Budgeted` is
  // per lexer; both are loops the layer restarts underneath. This counter is restarted by nothing
  // — see `LexTally`, which also says why nothing above it can loop.
  //
  // The drain count it is sized for: one complete drain, one final partial drain, and one per
  // split point of the source, which is at most `len + 1`.
  let units = src.slice(..).map(|s| s.len()).unwrap_or(0);
  let tally = LexTally::with_positions(
    idx,
    "partial-equivalence",
    units,
    lex_attempt_ceiling(units.saturating_add(3), budget),
    instance_ceiling(budget),
    positions,
  );

  tally.set_session(SessionCtx::PartialComplete);
  let complete = complete_stream::<L>(src, &tally, budget, idx);

  // The "complete over the full input" leg: a final partial drain reproduces the complete parse.
  tally.set_session(SessionCtx::PartialFinal);
  let (final_items, final_incomplete) = partial_stream::<L>(src, &tally, true, budget, idx);
  if let Some(at) = final_incomplete {
    panic!(
      "tokora conformance [input #{idx} partial-equivalence] a FINAL partial drain surfaced Incomplete({at}); a final input must reach genuine end of input like a complete parse"
    );
  }
  assert_partial_stream_eq::<Bud<'inp, L>>(idx, usize::MAX, &complete, &final_items);

  let len = src.len();
  for k in 0..=len {
    if !src.is_boundary(k) {
      continue;
    }
    let prefix: &L::Source = &src[..k];
    tally.set_session(SessionCtx::PartialSplit(k));
    let (prefix_items, incomplete) = partial_stream::<L>(prefix, &tally, false, budget, idx);

    // A non-final prefix yields a PREFIX of the complete ITEMS strictly before the cut. Equality
    // is not the property, and since 0.10.0 it is not even attainable: the holdback keys on the
    // lexer's reported read frontier, so a lexer that reads past what it emits withholds more than
    // the span rule did, and one that reports `Unbounded` withholds everything. Over-withholding
    // is sound — it converges, since a refill strictly grows the buffer and sealing ends the game
    // — so requiring equality here would fail every conforming lookahead lexer, and the check
    // would be a check on precision rather than on correctness.
    //
    // What is never sound, and still fails: an item the complete parse does not have before the
    // cut, or a different one at the same position. "Different" includes an error where the
    // complete parse has a token and an error whose payload moved, which is why the sequence
    // carries lexer errors and not only tokens: relaxing the LENGTH to a prefix is what makes
    // "withheld" indistinguishable from "reported and discarded", so an arm the harness discards
    // is an arm the relaxation makes invisible. Those are exactly what a lexer whose items change
    // under truncation produces, and they are what the *final* leg above pins in full.
    let expected: Vec<_> = complete
      .iter()
      .filter(|item| *item.end() < k)
      .cloned()
      .collect();
    assert_partial_prefix_of::<Bud<'inp, L>>(idx, k, &expected, &prefix_items);

    let Some(resume_at) = incomplete else {
      panic!(
        "tokora conformance [input #{idx} partial-equivalence] split k={k}: a non-final prefix drain reached genuine end of input; it must surface Incomplete (more input may arrive)"
      );
    };
    let floor = prefix_items.last().map_or(0, |item| *item.end());
    if resume_at > k
      || (positions == Positions::Checked && resume_at < floor)
      || !prefix.is_boundary(resume_at)
      || prefix.slice(resume_at..resume_at).is_none()
      || !src.is_boundary(resume_at)
      || src.slice(resume_at..resume_at).is_none()
    {
      panic!(
        "tokora conformance [input #{idx} partial-equivalence] split k={k}: non-final prefix drain reported Incomplete({resume_at}), which is not a valid resume boundary of the prefix in {floor}..={k}"
      );
    }
  }
}

/// Asserts two committed item streams are identical, tagged `partial-equivalence`.
fn assert_partial_stream_eq<'inp, L>(
  idx: usize,
  k: usize,
  expected: &[StreamItem<'inp, L>],
  got: &[StreamItem<'inp, L>],
) where
  L: Lexer<'inp>,
  <L::Token as Token<'inp>>::Kind: PartialEq + core::fmt::Debug,
  L::Token: PartialEq,
  <L::Token as Token<'inp>>::Error: PartialEq,
{
  match diverge(expected, got, expected.len() != got.len(), |a, b| {
    a.compare(b)
  }) {
    None => {}
    Some(Divergence::At(i, decided)) => {
      // The final leg compares the complete stream against a final drain of the SAME source, so
      // this is the site #295 arrived through. See `refuse_non_reflexive`: reached only after the
      // comparison has already failed, so it re-labels a failure and never creates one — and it
      // is asked about the component that failed, so a divergence the discriminant settled falls
      // straight through to the verdict below.
      let at = format!("split k={k}, position {i}");
      refuse_decided(
        idx,
        "partial-equivalence",
        &at,
        &decided,
        &expected[i].describe(),
        &got[i].describe(),
      );
      panic!(
        "tokora conformance [input #{idx} partial-equivalence] split k={k}, position {i}: prefix item diverges from the complete prefix: expected {}, got {}",
        expected[i].describe(),
        got[i].describe()
      );
    }
    Some(Divergence::Count) => panic!(
      "tokora conformance [input #{idx} partial-equivalence] split k={k}: prefix item count diverges from the complete prefix: expected {}, got {}",
      expected.len(),
      got.len()
    ),
  }
}

/// Asserts a non-final prefix drain is a **prefix of** the complete items before the cut: every
/// item it yielded matches — a token against a token, an error against the same error — and it
/// yielded no *extra* one. Withholding more is allowed; changing what an item **is** never was —
/// see [`check_partial`] for why that is the property rather than equality.
fn assert_partial_prefix_of<'inp, L>(
  idx: usize,
  k: usize,
  expected: &[StreamItem<'inp, L>],
  got: &[StreamItem<'inp, L>],
) where
  L: Lexer<'inp>,
  <L::Token as Token<'inp>>::Kind: PartialEq + core::fmt::Debug,
  L::Token: PartialEq,
  <L::Token as Token<'inp>>::Error: PartialEq,
{
  // `got` longer than `expected` is this leg's cardinality difference and nothing else:
  // withholding MORE is sound here, so a short `got` is not a divergence to rank at all.
  match diverge(expected, got, got.len() > expected.len(), |a, b| {
    a.compare(b)
  }) {
    None => {}
    Some(Divergence::At(i, decided)) => {
      // The sibling guard to `assert_partial_stream_eq`'s. A guard at one comparison and not the
      // other is the same defect relocated: this leg compares two different drains, so a payload
      // that will not equal itself fails here too, and reads as a truncation defect.
      //
      // And this is the leg where the whole-item scan cost the most: an error on the truncated
      // buffer against a token on the full one is what the panic below is *about*, and a scan
      // that found a `NaN` on either side buried it under a refusal.
      let at = format!("split k={k}, position {i}");
      refuse_decided(
        idx,
        "partial-equivalence",
        &at,
        &decided,
        &expected[i].describe(),
        &got[i].describe(),
      );
      panic!(
        "tokora conformance [input #{idx} partial-equivalence] split k={k}, position {i}: prefix item diverges from the complete prefix: expected {}, got {}. An item that is an ERROR on the truncated buffer and a TOKEN on the full one — or an error whose payload moved — was decided from bytes that had not arrived.",
        expected[i].describe(),
        got[i].describe()
      );
    }
    Some(Divergence::Count) => panic!(
      "tokora conformance [input #{idx} partial-equivalence] split k={k}: a non-final prefix drain yielded {} items but the complete parse has only {} ending strictly before the cut. The extra one was decided from bytes that had not arrived; report a read frontier that reaches the buffer end (Lexer::read_frontier) so it is withheld.",
      got.len(),
      expected.len()
    ),
  }
}

/// The second half of every `non-reflexive-payload` refusal, shared by the trait/partial tiers
/// here and by the cache kit in `cache` so that the two cannot drift apart on what the
/// diagnosis means or on what it asks the caller to do about it.
const NON_REFLEXIVE_BODY: &str = "`PartialEq` is partial: it promises symmetry and transitivity, \
   never reflexivity, and a payload holding an `f64` that can be `NaN` is the case that reaches \
   this kit. `Eq` and `Ord` DO promise it, and nothing checks that promise — so a component \
   bounded to a TOTAL equality reaches this line too, and a refusal naming one reports a broken \
   total-equality promise rather than the partial one a payload carries. Either way, such a type \
   must hand-write the impl that says what equality means for it — `Harness::run_partial`'s \
   documentation has carried that obligation since the value comparison landed. Until it does, \
   this kit cannot tell a value that will not compare from an implementation that diverges, and \
   the failure it would otherwise report renders expected and got identically.";

/// Whether `value` compares equal to **itself**.
///
/// Written as a call rather than as `value == value` because the two read as opposites: the
/// operator form is a tautology — `clippy::eq_op` refuses it, and rightly, in the code this kit is
/// made of — while here the answer really can be `false`. [`PartialEq`] is *partial*, and it
/// promises symmetry and transitivity and **not** reflexivity; a payload holding an `f64` that can
/// be `NaN` is the case that reaches this kit.
fn self_equal<T>(value: &T) -> bool
where
  T: PartialEq + ?Sized,
{
  let mirror = value;
  value == mirror
}

/// What a verdict-drawing comparison found: the two sides agreed, or they differed and the
/// answer says **which operation decided it**.
///
/// A `bool` said only *whether*. The refusal below then had to guess *why*, and the only tool it
/// had was a scan of everything the item holds — a second question, asked of values the
/// comparison may never have looked at. Nothing linked the two, and the gap is not academic: a
/// committed token on one side and a lexer error on the other differ at the **discriminant**,
/// with no caller comparison run at all, and a whole-item scan still found a `NaN` in the payload
/// and refused. That refusal states a diagnosis the kit did not establish, over exactly the
/// truncation nonconformance the partial tier exists to report.
enum Comparison {
  /// Every component the comparison consults agreed.
  Equal,
  /// The two sides differ, and [`Decided`] names the operation the verdict rests on.
  Differs(Decided),
}

impl Comparison {
  /// [`Ranking`] over a fixed list of comparisons, in the caller's declared order: the first
  /// **conclusive** difference, or — when none of them is conclusive — the first inconclusive
  /// one, or [`Equal`](Self::Equal).
  ///
  /// A thin adapter and deliberately so: the rule lives in [`Ranking`] and this only spells it
  /// for the sites that need no tag on the step that answered. Each step is a closure because
  /// **the search short-circuits**: the moment one of them is conclusive the rest are never run,
  /// so a comparison that agrees, and one that fails the ordinary way, pay exactly what they paid
  /// before.
  fn ranked(steps: &[&dyn Fn() -> Self]) -> Self {
    let mut ranking = Ranking::new();
    for step in steps {
      if let Some(((), decided)) = ranking.settle((), step().differs()) {
        return Self::Differs(decided);
      }
    }
    ranking
      .refusal()
      .map_or(Self::Equal, |((), decided)| Self::Differs(decided))
  }

  /// The difference, when there is one — [`Ranking`]'s input shape. `Equal` and "nothing to
  /// rank" are the same fact, and this is where the two spellings meet.
  const fn differs(self) -> Option<Decided> {
    match self {
      Self::Equal => None,
      Self::Differs(decided) => Some(decided),
    }
  }
}

/// One component's equality, asked as a [`Comparison`] so that the answer carries the operation
/// that produced it.
///
/// **Every equality this kit draws a verdict from is built here.** That is what makes the guarded
/// population a matter of construction rather than of a count in a comment: a comparison that
/// does not come through this cannot produce a [`Decided`], and so cannot reach either the
/// verdict or the refusal. Reflexivity is probed only on the failure path — see [`decided_by`].
fn compare_by<T>(name: &'static str, expected: &T, got: &T) -> Comparison
where
  T: PartialEq + ?Sized,
{
  if expected == got {
    Comparison::Equal
  } else {
    Comparison::Differs(decided_by(name, expected, got))
  }
}

/// Compares two spans by their start offset, their end offset, and the whole span value.
///
/// Neither half stands in for the other:
/// - the span's own [`PartialEq`] is caller code and may project away position (for example,
///   comparing width alone), which would call two items at different places the same span;
/// - endpoint equality alone ignores everything beyond the two offsets (for example, a source or
///   file identifier carried on the span), which would accept an item replayed with a different
///   attribution at the same offsets.
///
/// Ranking all three through [`Comparison::ranked`] catches both directions and still lets a
/// conclusive difference on one outrank a non-reflexive comparison on another.
fn compare_span<S>(expected: &S, got: &S) -> Comparison
where
  S: Span + PartialEq,
{
  Comparison::ranked(&[
    &|| compare_by(Decided::OFFSET, expected.start_ref(), got.start_ref()),
    &|| compare_by(Decided::OFFSET, expected.end_ref(), got.end_ref()),
    &|| compare_by(Decided::SPAN, expected, got),
  ])
}

/// The ranked search for the difference a verdict is drawn from: **a conclusive difference
/// outranks an inconclusive one, wherever both are available.**
///
/// # The other half of the rule
///
/// [`refuse_non_reflexive`] is the half that says the kit never reports a diagnosis it did not
/// establish. This is the half that says it never withholds one it did. Without it the first
/// difference a comparison happens to reach decides everything, and an inconclusive one reached
/// first buries every conclusive one behind it:
///
/// - `[Tok(NaN)]` against `[Tok(NaN), Tok(0.0)]` refused at position 0 over the payload and never
///   reached the length check — while the **extra item** proves replay divergence with no caller
///   equality consulted at all.
/// - A cache that returns the right span and the right token beside a corrupted, perfectly
///   reflexive `L::State` refused over the token, because `NaN != NaN` came first in
///   `triple_compare`'s order — while the unexamined state difference convicts the cache on its
///   own.
///
/// So the first inconclusive difference is *retained as a fallback* and the search goes on. It is
/// reported only if nothing conclusive is found anywhere: in the remaining components of the same
/// item, at a later position of the same stream, or in the item **count**.
///
/// # What counts as conclusive
///
/// [`Decided::is_conclusive`] is the test, and it is a question about the two values the
/// comparison actually ran on rather than about the bound the component carries:
///
/// - a difference at the **discriminant** — no caller equality ran at all;
/// - a difference in item **count** — likewise, which is why it carries no [`Decided`] and is
///   conclusive by construction (see [`Divergence::Count`]);
/// - a component whose comparison **is** sound on both sides: each value equals itself. That
///   covers every component bounded to a total equality whose promise holds, and it covers the
///   ordinary `PartialEq` case — two self-equal payloads that disagree with each other. The
///   ordinary case is the whole population of honest failures and is **not** demoted by any of
///   this.
///
/// Inconclusive is the complement and nothing else: a comparison one of whose two values will not
/// equal itself.
///
/// # Ordering still chooses among conclusive answers
///
/// Each site declares the order its components are consulted in, and that order still picks which
/// *conclusive* difference speaks — `triple_compare`'s "span first, always" is unchanged for
/// every entry whose span comparison is sound. Ranking only ever moves an answer past a step the
/// kit could not have drawn a verdict from.
struct Ranking<T, D = Decided> {
  /// The first inconclusive difference seen, and what the caller calls the step that produced
  /// it. Never overwritten: "first" is in the site's own declared order.
  inconclusive: Option<(T, D)>,
}

impl<T, D> Ranking<T, D>
where
  D: Conclusive,
{
  /// A search with nothing found yet.
  const fn new() -> Self {
    Self { inconclusive: None }
  }

  /// Feeds the next step's answer, tagged with whatever the caller needs back to render its own
  /// message — which component of an entry, which position in a stream, which half of a buffer,
  /// or `()` where the answer already says everything.
  ///
  /// `Some` ends the search: this step is conclusive and outranks anything held. `None` means
  /// keep going, either because the step found nothing or because it is now the fallback.
  fn settle(&mut self, tag: T, answer: Option<D>) -> Option<(T, D)> {
    let found = answer?;
    if found.is_conclusive() {
      return Some((tag, found));
    }
    if self.inconclusive.is_none() {
      self.inconclusive = Some((tag, found));
    }
    None
  }

  /// The answer once every step has run without one of them being conclusive: the retained
  /// fallback, which is what the refusal is drawn from, or `None` when nothing differed.
  fn refusal(self) -> Option<(T, D)> {
    self.inconclusive
  }
}

/// What [`Ranking`] needs of a step's answer, and the only thing it needs: whether the kit may
/// convict on it.
///
/// A trait rather than a method on [`Decided`] because the rule composes. A whole stream's
/// [`Divergence`] is a step of a bigger search — the two arms of one integration observation, the
/// two halves of one prefilled peek — and those compositions were the two extra instances round
/// 5's header audit turned up. One rule, one place, three levels.
trait Conclusive {
  /// Whether this difference rests on no equality the kit cannot trust.
  fn is_conclusive(&self) -> bool;
}

impl Conclusive for Decided {
  fn is_conclusive(&self) -> bool {
    Self::is_conclusive(self)
  }
}

impl Conclusive for Divergence {
  fn is_conclusive(&self) -> bool {
    match self {
      // A count is the kit's own `len()`; see [`Divergence::Count`].
      Self::Count => true,
      Self::At(_, decided) => decided.is_conclusive(),
    }
  }
}

/// The difference between two item streams a verdict is drawn from — [`Ranking`]'s answer with
/// the one step a [`Comparison`] cannot express folded in.
enum Divergence {
  /// A position differs, and [`Decided`] names the operation that decided it.
  At(usize, Decided),
  /// Every shared position agreed, or every difference among them was inconclusive: the two
  /// streams differ in item **count**.
  ///
  /// **Conclusive by construction.** A count is the kit's own `len()`, so no caller equality
  /// stands behind it and there is nothing here that could fail to equal itself — which is
  /// exactly why it outranks a retained fallback instead of queueing behind one.
  Count,
}

/// [`Ranking`] over two item streams: the first **conclusive** difference among the shared
/// positions, else a cardinality difference if there is one, else the first inconclusive
/// position, else `None`.
///
/// The four stream comparisons in this module and `cache`'s purity comparison all read their
/// answer from here, so the ordering between a position and a count cannot come to hold at one of
/// them and not at another — the shape that repairing one site at a time keeps missing.
///
/// `counts_differ` is the caller's, because the two legs do not agree on what a count difference
/// *is*: inequality for a stream compared against a stream, and `got` longer than `expected` for
/// the prefix leg, where withholding more is sound (see [`assert_partial_prefix_of`]).
fn diverge<T, F>(expected: &[T], got: &[T], counts_differ: bool, compare: F) -> Option<Divergence>
where
  F: Fn(&T, &T) -> Comparison,
{
  let mut ranking = Ranking::new();
  for i in 0..expected.len().min(got.len()) {
    if let Some((i, decided)) = ranking.settle(i, compare(&expected[i], &got[i]).differs()) {
      return Some(Divergence::At(i, decided));
    }
  }
  if counts_differ {
    return Some(Divergence::Count);
  }
  ranking
    .refusal()
    .map(|(i, decided)| Divergence::At(i, decided))
}

/// The operation a failed comparison was decided by, carrying the reflexivity question asked of
/// **that** operation — and of nothing else — on each side.
///
/// The probe is computed by [`decided_by`] from the same two values the failed comparison was
/// drawn from, on the same statement. That adjacency is the repair: a refusal can no longer speak
/// about a component the comparison never consulted, because the only way to build one is from
/// the comparison that ran.
enum Decided {
  /// The kit's own `match` on the two discriminants: a committed token on one side and a lexer
  /// error on the other.
  ///
  /// **No caller comparison ran.** There is no equality behind this to be non-reflexive, so
  /// there is nothing to refuse and the divergence is reported directly — which is right, since
  /// an item that is an error on a truncated buffer and a token on the full one is precisely the
  /// truncation nonconformance the partial tier is for.
  Discriminant,
  /// One named component's comparison decided it, and it is sound on whichever side is marked
  /// reflexive.
  Component {
    /// The component, named as the refusal names it.
    name: &'static str,
    /// Whether the expected side's `name` compares equal to itself.
    expected_reflexive: bool,
    /// Whether the got side's `name` compares equal to itself.
    got_reflexive: bool,
  },
}

impl Decided {
  /// ``"the token's `Kind`"`` — bounded [`Eq`], so a refusal naming it is a broken **total**
  /// equality promise rather than the partial one a payload carries.
  const KIND: &'static str = "the token's `Kind`";
  /// `"the span"` — [`Lexer::Span`] is bounded `Ord`, so this too is a total promise.
  const SPAN: &'static str = "the span";
  /// `"the slice"` — [`Slice`] is bounded `Eq`, so this too is a total promise.
  const SLICE: &'static str = "the slice";
  /// `"the token payload"` — the caller's [`PartialEq`] on [`Lexer::Token`], where reflexivity is
  /// promised by nothing. This is #295's home.
  const TOKEN_PAYLOAD: &'static str = "the token payload";
  /// `"the lexer error payload"` — the caller's [`PartialEq`] on [`Token::Error`], the other half
  /// of that population.
  const ERROR_PAYLOAD: &'static str = "the lexer error payload";
  /// ``"the `L::State`"`` — the caller's [`PartialEq`] on [`Lexer::State`], which only the cache
  /// tier compares.
  const STATE: &'static str = "the `L::State`";
  /// `"the span offset"` — [`Lexer::Offset`] is bounded `Ord`, another total promise. The
  /// endpoint comparisons the tiling and combined-span laws are drawn from name this rather than
  /// [`SPAN`](Self::SPAN), because a start or an end is what those laws compare and a reader
  /// looking for the value in the message needs the same noun.
  const OFFSET: &'static str = "the span offset";
  /// `"the read frontier"` — [`ReadFrontier`] derives its equality from [`Lexer::Offset`]'s, so
  /// this is the total promise again, one type further out.
  const FRONTIER: &'static str = "the read frontier";
  /// `"the span vector"` — a whole run of spans compared as **one** value, which is what the
  /// cache kit's order laws do. A slice's equality is elementwise, so one lying [`Lexer::Span`]
  /// anywhere in the run makes the run unequal to itself and the refusal names the run.
  const SPANS: &'static str = "the span vector";

  /// Whether the difference this describes is **conclusive**: the kit can convict on it, because
  /// no equality it cannot trust decided it.
  ///
  /// This is [`Ranking`]'s test, written here so it is one statement rather than an inference
  /// from two `Option`s at each site. `true` exactly when the refusal has nothing to say — at the
  /// discriminant, where no caller comparison ran, and at a component both of whose values equal
  /// themselves, which is the ordinary case and the one that must never be demoted.
  const fn is_conclusive(&self) -> bool {
    self.expected().is_none() && self.got().is_none()
  }

  /// The component to refuse over on the **expected** side, and `None` when the operation that
  /// failed is sound there — or when no caller comparison ran at all.
  const fn expected(&self) -> Option<&'static str> {
    match self {
      Self::Discriminant => None,
      Self::Component {
        name,
        expected_reflexive,
        ..
      } => {
        if *expected_reflexive {
          None
        } else {
          Some(*name)
        }
      }
    }
  }

  /// [`expected`](Self::expected) on the **got** side.
  const fn got(&self) -> Option<&'static str> {
    match self {
      Self::Discriminant => None,
      Self::Component {
        name,
        got_reflexive,
        ..
      } => {
        if *got_reflexive {
          None
        } else {
          Some(*name)
        }
      }
    }
  }
}

/// One component's comparison that **failed**, together with the reflexivity question asked of
/// that same comparison on both sides.
///
/// Every [`Decided::Component`] in the kit is built here, from the two values the caller has just
/// compared, so the probe and the failure cannot be about different operations. Reached only on
/// the failure path, so a passing comparison pays for none of it.
fn decided_by<T>(name: &'static str, expected: &T, got: &T) -> Decided
where
  T: PartialEq + ?Sized,
{
  Decided::Component {
    name,
    expected_reflexive: self_equal(expected),
    got_reflexive: self_equal(got),
  }
}

/// Both sides' [`refuse_non_reflexive`] for one failed item comparison, asked of the operation
/// that decided it. Shared by every site that compares two items — no count is given, because a
/// count in a comment is a thing that drifts: the population is whichever sites call this, and
/// calling it is the only way to reach the refusal.
fn refuse_decided(idx: usize, op: &str, at: &str, decided: &Decided, expected: &str, got: &str) {
  refuse_component(idx, op, at, "item", decided, expected, got);
}

/// [`refuse_decided`] where the two sides are not items: one `slice()` against the source, one
/// `read_frontier()` reading against the next, one span endpoint against another.
///
/// `noun` is what the side being refused *is*, and it is a parameter rather than a constant
/// because these comparisons draw verdicts from values no item holds. A refusal that
/// called a source slice an "item" would be describing something the comparison never had.
fn refuse_component(
  idx: usize,
  op: &str,
  at: &str,
  noun: &str,
  decided: &Decided,
  expected: &str,
  got: &str,
) {
  refuse_non_reflexive(idx, op, at, "expected", noun, decided.expected(), expected);
  refuse_non_reflexive(idx, op, at, "got", noun, decided.got(), got);
}

/// Refuses to draw a conformance verdict from a comparison that a value decided by failing to
/// equal itself, and returns without a word when there is nothing to refuse.
///
/// # Why the kit refuses instead of reporting the failure it found
///
/// Every tier here decides pass/fail with equality on values it does not own — the token, the
/// lexer's error payload, the cache kit's lexer state, and, no differently, the token's `Kind`,
/// the span, the source slice, the span offsets and the read frontier. Reflexivity is the one law
/// of an equivalence relation that `PartialEq` does not promise, and when a payload breaks it the
/// comparison fails for a reason that is a **fact about the value type** and not about the lexer,
/// the cache or the input layer under test.
///
/// The components bounded to a *total* equality reach this line too, and that is deliberate
/// rather than an oversight. `Eq` and `Ord` do promise reflexivity — but they are markers,
/// nothing verifies the promise, and a caller who breaks one has broken a **stronger** contract,
/// not put themselves outside this kit's reach. Refusing there says the same true thing: the
/// comparison that failed was the caller's and the kit convicted nobody. The tag stays
/// `non-reflexive-payload` for every component, because the tag names the *diagnosis* #295
/// established and every cell and downstream grep keys on it; the component the refusal names is
/// what says whether a total or a partial promise was the one broken.
///
/// The failure that produced is not merely mislabelled, it is unreadable: a final partial drain
/// compares a stream against itself, so `expected` and `got` are the same item, and the
/// `partial-equivalence` panic hands the consumer a red accusing their lexer with two values that
/// **render identically** (`NaN` and `NaN`). That was #295, and 38 corpus queries in one
/// downstream reached it.
///
/// So before a tier reports divergence it asks whether the **operation that decided it** is equal
/// to itself, and a side whose is not gets this refusal instead — a distinct tag, the component
/// that will not compare, and the obligation it comes from. The kit says what it cannot check
/// rather than naming a culprit it has not identified.
///
/// # It asks about the comparison that ran, and about nothing else
///
/// `component` comes from [`Decided`], which every [`Comparison`] in the kit produces from the
/// two values whose comparison failed. It is never a scan of the item, and the difference is the
/// whole of what a scan got wrong: a scan runs afterwards and knows nothing about *why*, so a
/// divergence settled at the **discriminant** — a committed token on one side, a lexer error on
/// the other, no caller equality consulted at all — still turned up a `NaN` somewhere in the
/// payload and was refused. That is a diagnosis stated without having been established, and the
/// thing it hid is the truncation nonconformance the partial tier is built to report. A
/// difference at the discriminant, or at a component whose comparison is sound, is therefore
/// terminal here: this returns without a word and the ordinary verdict follows.
///
/// # It can only ever re-label a failure, never create one
///
/// Every call site reaches this **after** its own comparison has already failed, so a run that
/// passes cannot be turned red by it and a run this refuses was already going to be reported as a
/// failure. That is what keeps the repair from trading a false red for a false green: a
/// genuinely non-conforming lexer whose payloads *are* reflexive never reaches this line and
/// still fails the ordinary way, with the ordinary tag.
///
/// It is reached later still: only once [`Ranking`] has run every remaining step of the same
/// search — the rest of the item, the rest of the stream, the item count, the other arm — and
/// found nothing the kit could convict on. A refusal is the answer of last resort in the strict
/// sense, and that is the second half of the same rule.
///
/// # This is not a relaxation of the contract
///
/// The obligation predates the report: [`Harness::run_partial`]'s documentation has said since
/// 0.10.0 that a payload holding a `NaN`-capable `f64` must hand-write the impl that says what
/// equality means for it. Nothing here excuses that. What changes is the *diagnosis* — the kit
/// stops calling an unmet obligation a lexer defect.
fn refuse_non_reflexive(
  idx: usize,
  op: &str,
  at: &str,
  side: &str,
  noun: &str,
  component: Option<&'static str>,
  rendered: &str,
) {
  let Some(component) = component else {
    return;
  };
  panic!(
    "tokora conformance [input #{idx} non-reflexive-payload] {op} {at}: INCONCLUSIVE — \
     {component} of the {side} {noun} {rendered} is not equal to ITSELF, so the comparison that \
     just failed was decided by the value type and not by the lexer, which this kit has \
     therefore not convicted of anything. {NON_REFLEXIVE_BODY}"
  )
}

/// One observed lexer item, captured with everything the checks compare or resume from.
struct Item<'inp, L>
where
  L: Lexer<'inp>,
{
  /// The item **itself**, by value: the token the lexer yielded or the error it raised.
  ///
  /// [`Lexer::lex`] hands this back owned, so keeping it costs *less* than the pair it replaced —
  /// a `format!("{err:?}")` `String` allocated per error item, plus the kind projected out of the
  /// token. See [`compare`](Self::compare) for why the value and never a rendering of it.
  item: Result<L::Token, <L::Token as Token<'inp>>::Error>,
  /// The item's span.
  span: L::Span,
  /// The item's slice.
  slice: <L::Source as Source<L::Offset>>::Slice<'inp>,
  /// The span end = the offset a resume from *after* this item bumps to.
  end: L::Offset,
  /// The lexer state observed right after this item was produced.
  state: L::State,
}

impl<'inp, L> Item<'inp, L>
where
  L: Lexer<'inp>,
{
  /// Whether two items agree on discriminant, **value**, span and slice — and, when they do not,
  /// **which of those decided it**.
  ///
  /// The components are consulted in [`StreamItem::compare`]'s order and for its reason, with
  /// the slice — bounded [`Eq`], another total promise — between the span and the payload.
  ///
  /// # Semantically, never by rendering
  ///
  /// This compared `format!("{err:?}")` on the error arm, and the token's
  /// [`kind`](Token::kind) alone on the token arm, until 0.10.0 — and both halves reported an
  /// identity the kit had not checked (#269). The argument is [`StreamItem::compare`]'s,
  /// verbatim, and it had already been made there for the partial tier:
  ///
  /// - `Debug` is not **injective**, so two distinct error payloads may render identically — a
  ///   hand-written `Debug` printing one label for a family of variants is legal and not rare —
  ///   and then a lexer whose error *value* changes between two fresh runs passes replay
  ///   identity.
  /// - `Debug` is not **stable**, so a rendering carrying an address, a counter or any other
  ///   incidental differs between the two separately constructed lexers and reds a **conforming**
  ///   one. Both directions have in-tree cells; a rendering is the wrong key in each of them, and
  ///   no amount of care with the rendering fixes both, because they run in opposite directions.
  /// - the token arm compared only the kind, so a payload that moved between two fresh runs kept
  ///   its kind, its span and its slice — everything this looked at — while the value a parser
  ///   callback receives changed.
  ///
  /// The module header states check 1 as identity of the *item*, and identity of a rendering or
  /// of a projection is a weaker claim wearing that word. Value equality is the claim, which is
  /// what [`run`](Harness::run) now asks `PartialEq` for.
  fn compare(&self, other: &Self) -> Comparison
  where
    L::Token: PartialEq,
    <L::Token as Token<'inp>>::Error: PartialEq,
  {
    match (&self.item, &other.item) {
      // The kind is compared as well as the token, for [`StreamItem::compare`]'s reason: the two
      // are independent caller code, and a `PartialEq` coarser than the classification the parser
      // sees is exactly what this comparison stands between.
      (Ok(a), Ok(b)) => Comparison::ranked(&[
        &|| compare_by(Decided::KIND, &a.kind(), &b.kind()),
        &|| self.compare_shared(other),
        &|| compare_by(Decided::TOKEN_PAYLOAD, a, b),
      ]),
      (Err(a), Err(b)) => Comparison::ranked(&[&|| self.compare_shared(other), &|| {
        compare_by(Decided::ERROR_PAYLOAD, a, b)
      }]),
      // A token on one side and a lexer error on the other — see [`Decided::Discriminant`].
      _ => Comparison::Differs(Decided::Discriminant),
    }
  }

  /// The span (both endpoints and the whole span value) and the slice — the components both arms
  /// of [`compare`](Self::compare) share, consulted in its order and answering in its terms.
  ///
  /// [`compare_span`] checks start offset, end offset, and whole-span equality together so neither
  /// a width-only span equality nor an endpoint-only check that ignores span metadata (such as a
  /// file identifier) can let two distinct spans pass as identical.
  ///
  /// All four checks are bounded to a *total* equality (`Ord` on the offsets and span, `Eq` on the
  /// slice), which is why they are asked before either payload: a divergence one of them can
  /// settle is never attributed to a `PartialEq` that promises no reflexivity. "Can settle" is
  /// [`Ranking`]'s test and not the bound — an offset or span whose own `Ord` will not equal
  /// itself settles nothing, and the payload behind it is then what speaks.
  fn compare_shared(&self, other: &Self) -> Comparison {
    Comparison::ranked(&[&|| compare_span(&self.span, &other.span), &|| {
      compare_by(Decided::SLICE, &self.slice, &other.slice)
    }])
  }

  /// A human-readable one-line rendering for panic context.
  ///
  /// `Debug` is the right tool *here* and the wrong one in [`compare`](Self::compare): this text is
  /// read by a person diagnosing a failure, and nothing is decided from it.
  fn describe(&self) -> String {
    match &self.item {
      Ok(tok) => format!(
        "token {:?}@{:?} (payload {tok:?}, slice {:?})",
        tok.kind(),
        self.span,
        self.slice
      ),
      Err(err) => format!(
        "lexer error {err:?}@{:?} (slice {:?})",
        self.span, self.slice
      ),
    }
  }
}

/// Whether [`Watched`] holds a lexer to the contract's *No two items stand at one position*.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Positions {
  /// Every item ends after the end of the item before it, and every token starts after the start
  /// of the token before it. Always, outside the kit's own tests.
  Checked,
  /// The kit's own tests drive a few lexers that break the clause on purpose, to reach a guard
  /// behind it. Each names the test it serves.
  #[cfg(test)]
  Unsupported,
}

/// What the lexer under test did that its contract does not admit, as [`Watched`] found it: the
/// check it failed and the values that show it.
///
/// Data rather than a message. The path that drove the lexer names itself only when it reports
/// one, through [`Violation::report`], so a run that passes renders nothing: a refill schedule
/// names itself by its cuts, and over an input with every cut admitted that name is longer than
/// the input.
enum Breach<'inp, L>
where
  L: Lexer<'inp>,
{
  /// Check 4: `lex` produced an item after it had returned `None`.
  AfterEnd,
  /// Check 8: `lex` produced an item with the lexer at `c`, the end of the source.
  PastSource { token: bool, c: L::Offset },
  /// Check 3: a zero-width or reversed span.
  Empty { span: L::Span },
  /// Check 3: a span starting before the item before it.
  Backward { previous: L::Offset, span: L::Span },
  /// Check 8: a span that does not lie past `c`.
  Behind {
    token: bool,
    c: L::Offset,
    span: L::Span,
  },
  /// Check 5: a span that ends past the end of the source.
  OutOfBounds { span: L::Span, len: L::Offset },
  /// Check 5: a span the source cannot slice.
  Unsliceable { span: L::Span },
  /// Check 5: a `slice()` other than the source's own slice at the span.
  SliceDiffers {
    span: L::Span,
    decided: Decided,
    source: <L::Source as Source<L::Offset>>::Slice<'inp>,
    slice: <L::Source as Source<L::Offset>>::Slice<'inp>,
  },
  /// Check 7: `read_frontier()` answered differently on a later call.
  FrontierChanged {
    decided: Decided,
    first: ReadFrontier<L::Offset>,
    again: ReadFrontier<L::Offset>,
    probe: usize,
  },
  /// Check 7: asking `read_frontier()` moved the span.
  FrontierMoved {
    decided: Decided,
    before: L::Span,
    after: L::Span,
  },
  /// Check 4: after `None`, a span whose start is past its end.
  EndMalformed { span: L::Span },
  /// Check 4: after `None`, a span that ends before `c`.
  EndBehind { span: L::Span, c: L::Offset },
  /// Check 4: after `None`, a span that ends past the end of the source.
  EndOutOfBounds { span: L::Span, len: L::Offset },
  /// Check 4: after `None`, a span the source cannot slice.
  EndUnsliceable { span: L::Span },
  /// Check 4: a later read of the span after `None` with other offsets than the first.
  EndChanged {
    decided: Decided,
    first: L::Span,
    again: L::Span,
  },
}

impl<'inp, L> Breach<'inp, L>
where
  L: Lexer<'inp>,
{
  /// Whether this is about the span a `None` left rather than about an item.
  fn after_none(&self) -> bool {
    matches!(
      self,
      Self::EndMalformed { .. }
        | Self::EndBehind { .. }
        | Self::EndOutOfBounds { .. }
        | Self::EndUnsliceable { .. }
        | Self::EndChanged { .. }
    )
  }
}

/// What a message calls the item a breach is about.
const fn noun(token: bool) -> &'static str {
  if token { "token" } else { "lexer error" }
}

/// A [`Breach`] and where in the lexer's run [`Watched`] found it.
struct Violation<'inp, L>
where
  L: Lexer<'inp>,
{
  /// What the lexer did.
  breach: Breach<'inp, L>,
  /// How many items the lexer had produced before the one this is about.
  index: usize,
}

impl<'inp, L> Violation<'inp, L>
where
  L: Lexer<'inp>,
{
  /// Panics with the verdict, placed by `ctx`: the name the reporting path gives itself, empty for
  /// a fresh lexer.
  ///
  /// `ctx` is rendered here and nowhere else, so a path that passes never formats it.
  fn report(self, idx: usize, ctx: core::fmt::Arguments<'_>) -> ! {
    let Self { breach, index } = self;
    let ctx = format!("{ctx}");
    let tail = if breach.after_none() {
      "after exhaustion".to_owned()
    } else {
      format!("position {index}")
    };
    let at = if ctx.is_empty() {
      tail
    } else {
      format!("{ctx}, {tail}")
    };
    match breach {
      Breach::AfterEnd => panic!(
        "tokora conformance [input #{idx} sticky-exhaustion] {at}: lex() returned Some after returning None; exhaustion must be sticky"
      ),
      Breach::PastSource { token, c } => panic!(
        "tokora conformance [input #{idx} token-position] {at}: lex() produced a {} with the lexer at {c:?}, the end of the source; once an item ends at the end of the source, lex() must return None",
        noun(token)
      ),
      Breach::Empty { span } => panic!(
        "tokora conformance [input #{idx} monotone-progress] {at}: zero-width or reversed span {span:?}; every item must satisfy start < end"
      ),
      Breach::Backward { previous, span } => panic!(
        "tokora conformance [input #{idx} monotone-progress] {at}: span start moved backward: previous start {previous:?}, this span {span:?}"
      ),
      Breach::Behind { token, c, span } => panic!(
        "tokora conformance [input #{idx} token-position] {at}: {} span {span:?} does not lie past {c:?}, the end of the item before it or the position the lexer started from; every item must start at or after it and end after it, because the input layer names a place in the stream by the end of the item lexed there and lexes nothing twice",
        noun(token)
      ),
      Breach::OutOfBounds { span, len } => panic!(
        "tokora conformance [input #{idx} span/slice-coherence] {at}: span {span:?} ends past the source length {len:?}"
      ),
      Breach::Unsliceable { span } => panic!(
        "tokora conformance [input #{idx} span/slice-coherence] {at}: span {span:?} does not address a valid source slice"
      ),
      Breach::SliceDiffers {
        span,
        decided,
        source,
        slice,
      } => {
        // Through `compare_by` for the reason every other verdict-drawing equality here is: the
        // `Slice` bound is `Eq`, but `Eq` is a marker and nothing checks its promise, so a caller
        // whose slice comparison answers `false` to everything — itself included — got a red
        // naming their lexer for a fact about their own `PartialEq`. Same population, same refusal.
        refuse_component(
          idx,
          "span/slice-coherence",
          &at,
          "reading",
          &decided,
          &format!("{source:?}"),
          &format!("{slice:?}"),
        );
        panic!(
          "tokora conformance [input #{idx} span/slice-coherence] {at}: slice() disagrees with the source at span {span:?}: source {source:?}, slice() {slice:?}"
        )
      }
      Breach::FrontierChanged {
        decided,
        first,
        again,
        probe,
      } => {
        refuse_component(
          idx,
          "read-frontier",
          &at,
          "reading",
          &decided,
          &format!("{first:?}"),
          &format!("{again:?}"),
        );
        panic!(
          "tokora conformance [input #{idx} read-frontier] {at}: read_frontier() changed between calls: first read {first:?}, probe #{probe} read {again:?}. It must be a pure read of recorded fact — the input layer's contract lets it be called at most once per item, but nothing may depend on that."
        )
      }
      Breach::FrontierMoved {
        decided,
        before,
        after,
      } => {
        refuse_component(
          idx,
          "read-frontier",
          &at,
          "reading",
          &decided,
          &format!("{before:?}"),
          &format!("{after:?}"),
        );
        panic!(
          "tokora conformance [input #{idx} read-frontier] {at}: read_frontier() moved the lexer: span() was {before:?} before the call and {after:?} after. It must not advance the lexer or probe new input."
        )
      }
      Breach::EndMalformed { span } => panic!(
        "tokora conformance [input #{idx} span-survives-exhaustion] {at}: span() is malformed: {span:?} has start > end. It must stay well-formed — the partial-input frontier reports this offset to a refill driver."
      ),
      Breach::EndBehind { span, c } => panic!(
        "tokora conformance [input #{idx} span-survives-exhaustion] {at}: span() is {span:?}, which ends before {c:?}, the end of the last item the lexer produced or the position it started from. The final position can only be at or past it: a scan that meets the end of input commits this end, and a retracting one hands back what was already consumed."
      ),
      Breach::EndOutOfBounds { span, len } => panic!(
        "tokora conformance [input #{idx} span-survives-exhaustion] {at}: span() is {span:?}, which ends past the source length {len:?}. The final position is bounded by the source; an over-reporting span hands a refill driver an offset past its own buffer."
      ),
      Breach::EndUnsliceable { span } => panic!(
        "tokora conformance [input #{idx} span-survives-exhaustion] {at}: span() is {span:?}, a range the source cannot slice. A scan that meets the end of input commits it, and InputRef::slice() slices what was committed."
      ),
      Breach::EndChanged {
        decided,
        first,
        again,
      } => {
        refuse_component(
          idx,
          "span-survives-exhaustion",
          &at,
          "reading",
          &decided,
          &format!("{first:?}"),
          &format!("{again:?}"),
        );
        panic!(
          "tokora conformance [input #{idx} span-survives-exhaustion] {at}: span() changed: it read {first:?} at the first None and {again:?} on a later read. Every read must agree, after every None — the input layer reads it more than once."
        )
      }
    }
  }
}

use watched::{Subject, Watched};

/// The lexer under test, as every path in the kit — raw checks, refill legs, and [`Budgeted`]
/// `Input` sessions alike — drives it.
///
/// A private module, so that the lexer inside a [`Watched`] is out of reach of every path that
/// drives one: a path can only ask the wrapper, and the wrapper answers with what it has checked.
/// Every item `lex` produces is held to checks 3, 5 and 8 before anything reads it — the refill
/// holdback, an input session, a comparison, a bump — and after a lexer error `lex` reads
/// `check()` where the input layer reads it, once, and keeps the verdict for every terminal probe
/// to ask. The span the first `None` leaves is held to check 4, then compared with every later
/// read and every later `None`'s through [`compare_span`]. The read frontier is read only through
/// [`Watched::frontier`], which holds it to check 7 at the read.
///
/// [`Subject`] is the only way to build one, and [`Budgeted`] wraps [`Watched`] directly, so no
/// path outside this module can hold or call an unwatched lexer.
mod watched {
  use super::*;

  /// The lexer under test over one source, and the only constructor of a [`Watched`].
  pub(super) struct Subject<'inp, L>
  where
    L: Lexer<'inp>,
  {
    /// The source every lexer it builds lexes.
    buf: &'inp L::Source,
    /// Whether those lexers are held to the position clause.
    positions: Positions,
  }

  impl<'inp, L> Subject<'inp, L>
  where
    L: Lexer<'inp>,
  {
    /// The lexer under test over `buf`.
    pub(super) fn new(buf: &'inp L::Source, positions: Positions) -> Self {
      Self { buf, positions }
    }

    /// Whether lexers built from this subject enforce the position clause.
    pub(super) fn positions(&self) -> Positions {
      self.positions
    }

    /// A lexer built with `L::new`, at the start of the source.
    pub(super) fn fresh(&self) -> Watched<'inp, L> {
      Watched::wrap(
        L::new(self.buf),
        self.buf,
        self.positions,
        L::Offset::default(),
      )
    }

    /// A lexer built with `L::with_state`, ready for its pre-lex [`Watched::bump`].
    pub(super) fn with_state(&self, state: L::State) -> Watched<'inp, L> {
      Watched::wrap(
        L::with_state(self.buf, state),
        self.buf,
        self.positions,
        L::Offset::default(),
      )
    }

    /// A lexer built with `L::with_state` and bumped to `at`: the resume every input-layer read
    /// performs.
    pub(super) fn resume(&self, state: L::State, at: L::Offset) -> Watched<'inp, L> {
      let mut watched = self.with_state(state);
      watched.bump(&at);
      watched
    }

    /// The state a lexer over the source starts in.
    pub(super) fn initial_state(&self) -> L::State {
      L::new(self.buf).into_state()
    }
  }

  /// One lexer under test, which checks every item and every end of input it reports before
  /// anything else can read them.
  pub(super) struct Watched<'inp, L>
  where
    L: Lexer<'inp>,
  {
    /// The lexer. Nothing outside this module reaches it.
    inner: L,
    /// The source it lexes.
    buf: &'inp L::Source,
    /// Whether it is held to the position clause.
    positions: Positions,
    /// `c` of the contract's *No two items stand at one position*: the position the lexer started
    /// from, `0` after `new` and the offset it was bumped to after `with_state`, and then the end
    /// of the item it produced last.
    c: L::Offset,
    /// The start of the item it produced last.
    previous: Option<L::Offset>,
    /// The span of the item it produced last, checked.
    last_span: Option<L::Span>,
    /// How many items it has produced.
    produced: usize,
    /// The span it reported at its first `None`, checked, once there was one.
    eof: Option<L::Span>,
    /// What `check()` answered when `lex` read it after the last lexer error, once there was one.
    verdict: Option<Result<(), <L::Token as Token<'inp>>::Error>>,
    /// Whether the pre-lex resume `bump` has already run on this instance.
    bumped: bool,
  }

  impl<'inp, L> Watched<'inp, L>
  where
    L: Lexer<'inp>,
  {
    fn wrap(inner: L, buf: &'inp L::Source, positions: Positions, c: L::Offset) -> Self {
      Self {
        inner,
        buf,
        positions,
        c,
        previous: None,
        last_span: None,
        produced: 0,
        eof: None,
        verdict: None,
        bumped: false,
      }
    }

    /// Bumps a freshly rebuilt lexer to its resume offset `n` before any `lex` call.
    pub(super) fn bump(&mut self, n: &L::Offset) {
      assert!(
        self.produced == 0 && self.eof.is_none() && !self.bumped,
        "tokora conformance: Watched::bump is the single pre-lex resume step after with_state"
      );
      self.inner.bump(n);
      self.c = n.clone();
      self.bumped = true;
    }

    /// The next item, checked, or `None` once the lexer is exhausted, its span checked.
    pub(super) fn lex(&mut self) -> Result<Option<Item<'inp, L>>, Violation<'inp, L>> {
      let index = self.produced;
      let checked = match self.inner.lex() {
        Some(item) => self.check_item(item).map(Some),
        None => self.check_end().map(|()| None),
      };
      checked.map_err(|breach| Violation { breach, index })
    }

    /// Checks 3, 5 and 8 on the item `lex` just produced, in this order: nothing after the end,
    /// nothing at the end of the source, a nonempty span, a start not behind the item before, a
    /// span past `c`, inside the source, and one the source slices to what `slice()` returns. Then
    /// the reads the input layer makes after an item: `check()` after a lexer error, kept as the
    /// verdict, and the state.
    fn check_item(
      &mut self,
      item: Result<L::Token, <L::Token as Token<'inp>>::Error>,
    ) -> Result<Item<'inp, L>, Breach<'inp, L>> {
      if self.eof.is_some() {
        return Err(Breach::AfterEnd);
      }
      let token = item.is_ok();
      let buf: &'inp L::Source = self.buf;
      let len = buf.len();
      // Asked before the span is read: an item here cannot lie inside the source.
      if self.positions == Positions::Checked && self.c >= len {
        return Err(Breach::PastSource {
          token,
          c: self.c.clone(),
        });
      }
      let span = self.inner.span();
      let start = span.start_ref().clone();
      let end = span.end_ref().clone();
      if end <= start {
        return Err(Breach::Empty { span });
      }
      if let Some(previous) = &self.previous
        && start < *previous
      {
        return Err(Breach::Backward {
          previous: previous.clone(),
          span,
        });
      }
      // After the two above, so a zero-width or backward span is reported as what it is. Token
      // starts then strictly increase with nothing further to ask.
      if self.positions == Positions::Checked && (start < self.c || end <= self.c) {
        return Err(Breach::Behind {
          token,
          c: self.c.clone(),
          span,
        });
      }
      if end > len {
        return Err(Breach::OutOfBounds { span, len });
      }
      // The source is asked before the lexer's own `slice` is, so a lexer is never asked for a
      // range the source refuses.
      let Some(source) = buf.slice(start.clone()..end.clone()) else {
        return Err(Breach::Unsliceable { span });
      };
      if !buf.is_boundary(start.clone()) || !buf.is_boundary(end.clone()) {
        return Err(Breach::Unsliceable { span });
      }
      let slice = self.inner.slice();
      if let Comparison::Differs(decided) = compare_by(Decided::SLICE, &source, &slice) {
        return Err(Breach::SliceDiffers {
          span,
          decided,
          source,
          slice,
        });
      }
      // `InputRef::classify` asks `check()` on the error arm and never after a token. Asked here,
      // once, so every path's terminal probe answers from the read the layer makes, in its order.
      if !token {
        self.verdict = Some(self.inner.check());
      }
      let state = self.inner.state().clone();
      self.produced += 1;
      self.previous = Some(start);
      self.last_span = Some(span.clone());
      self.c = end.clone();
      Ok(Item {
        item,
        span,
        slice,
        end,
        state,
      })
    }

    /// Check 4 on the span `lex` left by returning `None`. At the first `None` it is well-formed,
    /// ends at or past `c` and inside the source, slices, and reads the same three more times;
    /// at every later one it reads the same as the first.
    fn check_end(&mut self) -> Result<(), Breach<'inp, L>> {
      let span = self.inner.span();
      if let Some(first) = &self.eof {
        return match Self::moved(first, &span) {
          Some(decided) => Err(Breach::EndChanged {
            decided,
            first: first.clone(),
            again: span,
          }),
          None => Ok(()),
        };
      }
      let start = span.start_ref().clone();
      let end = span.end_ref().clone();
      if end < start {
        return Err(Breach::EndMalformed { span });
      }
      if end < self.c {
        return Err(Breach::EndBehind {
          span,
          c: self.c.clone(),
        });
      }
      let buf: &'inp L::Source = self.buf;
      let len = buf.len();
      if end > len {
        return Err(Breach::EndOutOfBounds { span, len });
      }
      if buf.slice(start.clone()..end.clone()).is_none()
        || !buf.is_boundary(start)
        || !buf.is_boundary(end)
      {
        return Err(Breach::EndUnsliceable { span });
      }
      // The input layer reads this span more than once.
      for _ in 0..3 {
        let again = self.inner.span();
        if let Some(decided) = Self::moved(&span, &again) {
          return Err(Breach::EndChanged {
            decided,
            first: span,
            again,
          });
        }
      }
      self.eof = Some(span);
      Ok(())
    }

    /// The read frontier after the item `lex` produced last, held to check 7 as it is read: four
    /// reads of `read_frontier()` that agree, and then `span()` read again, which must answer what
    /// `lex` checked (offsets and whole-span value), so asking did not move the lexer.
    ///
    /// Every read of the frontier in the kit is this one — the trait tier's, the refill holdback's
    /// and, through [`Budgeted`], the input layer's own — so no path acts on a value that was not
    /// checked when it was asked for.
    ///
    /// # Panics
    ///
    /// Outside the window after an item: before the first one, or once the lexer has returned
    /// `None`. The contract leaves the value unspecified there and the input layer never reads it,
    /// so a read there is the kit's defect, not the lexer's.
    pub(super) fn frontier(&self) -> Result<ReadFrontier<L::Offset>, Violation<'inp, L>> {
      let (Some(before), None) = (&self.last_span, &self.eof) else {
        panic!(
          "tokora conformance: the kit asked for a read frontier outside the window after an item, where the contract leaves it unspecified and the input layer never reads it; this is a defect in the kit, not in the lexer"
        );
      };
      let index = self.produced.saturating_sub(1);
      let frontier = self.inner.read_frontier();
      for probe in 0..3 {
        let again = self.inner.read_frontier();
        if let Comparison::Differs(decided) = compare_by(Decided::FRONTIER, &frontier, &again) {
          return Err(Violation {
            breach: Breach::FrontierChanged {
              decided,
              first: frontier,
              again,
              probe,
            },
            index,
          });
        }
      }
      let after = self.inner.span();
      match Self::moved(before, &after) {
        Some(decided) => Err(Violation {
          breach: Breach::FrontierMoved {
            decided,
            before: before.clone(),
            after,
          },
          index,
        }),
        None => Ok(frontier),
      }
    }

    /// Which component of two spans differs, as [`compare_span`] decides it, or `None` when their
    /// start offsets, end offsets, and whole-span values all agree.
    fn moved(first: &L::Span, again: &L::Span) -> Option<Decided> {
      compare_span(first, again).differs()
    }

    /// The source the kit built this lexer over: the kit's own value, not the lexer's `source()`,
    /// which the input layer never reads either.
    pub(super) fn buffer(&self) -> &'inp L::Source {
      self.buf
    }

    /// The span `lex` checked: the one the first `None` left, once there is one, and otherwise the
    /// span of the item it produced last. Every caller, `InputRef` through [`Budgeted`] included,
    /// reads only a span this wrapper already checked.
    ///
    /// # Panics
    ///
    /// Before the lexer has produced an item or returned `None`. There is no checked span to
    /// answer with, and no kit path reads there: the one input-layer path that does is a met
    /// token budget (#396), which no kit session sets.
    pub(super) fn span(&self) -> L::Span {
      if let Some(eof) = &self.eof {
        eof.clone()
      } else if let Some(last) = &self.last_span {
        last.clone()
      } else {
        panic!(
          "tokora conformance: the kit read a span before the lexer produced an item or returned None, where there is no checked span to answer with; this is a defect in the kit, not in the lexer"
        )
      }
    }

    /// `Lexer::slice`, read from the lexer again. `lex` has already held the item's slice to the
    /// source, and only [`Budgeted::slice`] asks here, which the input layer never calls.
    pub(super) fn slice(&self) -> <L::Source as Source<L::Offset>>::Slice<'inp> {
      self.inner.slice()
    }

    /// What `check()` answered when `lex` read it, after the last lexer error this lexer produced:
    /// the terminal probe, read once and where the input layer reads it, for every path to ask.
    ///
    /// # Panics
    ///
    /// Before the lexer has produced a lexer error. The input layer asks only on the error arm,
    /// and so does every path in the kit, so a question before one is the kit's defect.
    pub(super) fn verdict(&self) -> Result<(), &<L::Token as Token<'inp>>::Error> {
      match &self.verdict {
        Some(Ok(())) => Ok(()),
        Some(Err(error)) => Err(error),
        None => panic!(
          "tokora conformance: the kit asked for the check() verdict before the lexer produced a lexer error; the input layer asks only after one, so this is a defect in the kit, not in the lexer"
        ),
      }
    }

    /// The span the first `None` left, checked, once `lex` has returned one.
    pub(super) fn end_of_input(&self) -> Option<&L::Span> {
      self.eof.as_ref()
    }

    /// The lexer's state, by the accessor a consumed token's commit and an end-of-input commit
    /// take.
    pub(super) fn into_state(self) -> L::State {
      self.inner.into_state()
    }
  }
}

/// Runs a fresh lexer to its end and returns what it produced: the trait tier's reference run.
/// [`Watched`] holds every item and the end to checks 3, 4, 5 and 8; this adds check 7 after every
/// item, and the anti-hang budget.
fn lex_run<'inp, L>(idx: usize, mut lexer: Watched<'inp, L>, budget: usize) -> Vec<Item<'inp, L>>
where
  L: Lexer<'inp>,
{
  let mut out: Vec<Item<'inp, L>> = Vec::new();
  loop {
    if out.len() > budget {
      panic!(
        "tokora conformance [input #{idx} monotone-progress] position {}: lex() produced more than the budget of {budget} items without exhausting; the lexer may not terminate",
        out.len()
      );
    }
    let next = lexer
      .lex()
      .unwrap_or_else(|violation| violation.report(idx, format_args!("")));
    let Some(item) = next else { break };
    // 7. The read frontier is a pure read of recorded fact: repeated calls agree, and asking does
    // not advance the lexer or probe new input. Only the after-an-item window is specified, which
    // is exactly where this asks — the same window `span()` and `slice()` answer in.
    if let Err(violation) = lexer.frontier() {
      violation.report(idx, format_args!(""));
    }
    out.push(item);
  }
  out
}

/// Asserts two captured runs are item-for-item identical (check 1 / used by resume).
fn assert_run_eq<'inp, L>(idx: usize, op: &str, expected: &[Item<'inp, L>], got: &[Item<'inp, L>])
where
  L: Lexer<'inp>,
  L::Token: PartialEq,
  <L::Token as Token<'inp>>::Error: PartialEq,
{
  // The item comparisons and the length check are ONE ranked search, because running them in
  // sequence is the defect: a `[Tok(NaN)]` against a `[Tok(NaN), Tok(0.0)]` would refuse at
  // position 0 and never reach the length check, while the extra item proves replay divergence
  // with no caller equality consulted at all. See `diverge` and `Ranking`.
  match diverge(expected, got, expected.len() != got.len(), |a, b| {
    a.compare(b)
  }) {
    None => {}
    Some(Divergence::At(i, decided)) => {
      // Before naming a culprit, ask whether the comparison that decided this is even comparable
      // to itself. See `refuse_non_reflexive`: reached only once the comparison has failed, and
      // only once the search has established that nothing conclusive outranks it, so it can
      // re-label this failure and can never manufacture one.
      let at = format!("position {i}");
      refuse_decided(
        idx,
        op,
        &at,
        &decided,
        &expected[i].describe(),
        &got[i].describe(),
      );
      panic!(
        "tokora conformance [input #{idx} {op}] position {i}: item mismatch: expected {}, got {}",
        expected[i].describe(),
        got[i].describe()
      );
    }
    Some(Divergence::Count) => panic!(
      "tokora conformance [input #{idx} {op}] length mismatch: expected {} items, got {}",
      expected.len(),
      got.len()
    ),
  }
}

/// Check 4: after the first `None`, `lex()` keeps returning `None`, and the span it left keeps
/// answering. [`Watched`] checks that span at the first `None` and compares the span every later
/// `None` leaves with it; this polls four more times.
fn check_sticky<'inp, L>(idx: usize, mut lexer: Watched<'inp, L>, budget: usize)
where
  L: Lexer<'inp>,
{
  let mut n = 0usize;
  while lexer
    .lex()
    .unwrap_or_else(|violation| violation.report(idx, format_args!("")))
    .is_some()
  {
    n += 1;
    if n > budget {
      panic!(
        "tokora conformance [input #{idx} sticky-exhaustion] lex() produced more than the budget of {budget} items without exhausting"
      );
    }
  }
  // An item after the end is a breach the wrapper reports, so `Ok` is always `Ok(None)` here.
  for probe in 0..4 {
    if let Err(violation) = lexer.lex() {
      violation.report(idx, format_args!("sticky probe #{probe}"));
    }
  }
}

/// Whether [`check_resume_at_exhaustion`] runs in the raw trait tier or the refill tier.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ExhaustionProbe {
  /// The raw trait tier (`run` / `run_from`): drives the lexer to its own `None`, even past a
  /// failing `Lexer::check()`.
  Raw,
  /// The refill tier (`run_refill`): stops if an error item makes `Lexer::check()` fail, because a
  /// refilling driver terminates there rather than reaching ordinary replayable exhaustion (and
  /// `LogosLexer` latches an instance-only poison flag on `check()` failure that `with_state`
  /// clears).
  Refill,
}

/// Checks 2 and 8 at the resume point the reference run does not pass through: the end of input.
///
/// A scan that meets the end of input commits the lexer's span there and its state after `None`,
/// and the next read resumes a lexer from that pair. Resumed there, a lexer must reproduce the rest
/// of its run, which is nothing. This is also where a lexer whose state changes at the end of input
/// can show an item it never yields from `0`: one that does not lie past the offset it resumed
/// from is reported as `token-position`, and any other as `state-resume`.
fn check_resume_at_exhaustion<'inp, L>(
  idx: usize,
  subject: &Subject<'inp, L>,
  mut lexer: Watched<'inp, L>,
  budget: usize,
  probe: ExhaustionProbe,
) where
  L: Lexer<'inp>,
{
  let mut n = 0usize;
  while let Some(item) = lexer
    .lex()
    .unwrap_or_else(|violation| violation.report(idx, format_args!("")))
  {
    if probe == ExhaustionProbe::Refill && item.item.is_err() && lexer.verdict().is_err() {
      return;
    }
    n += 1;
    if n > budget {
      panic!(
        "tokora conformance [input #{idx} state-resume] resume at the end of input: lex() produced more than the budget of {budget} items without exhausting"
      );
    }
  }
  let at = lexer
    .end_of_input()
    .map(|span| span.end_ref().clone())
    .expect("the loop above stops at the first None, and the lexer checked and kept its span");
  let mut resumed = subject.resume(lexer.into_state(), at.clone());
  match resumed.lex() {
    Ok(None) => {}
    Ok(Some(item)) => panic!(
      "tokora conformance [input #{idx} state-resume] resume at the end of input: a lexer resumed at {at:?} with the state the run ended in produced a {} over {:?}; that pair must reproduce the rest of the run, which is nothing",
      noun(item.item.is_ok()),
      item.span
    ),
    Err(violation) => violation.report(idx, format_args!("resume at the end of input")),
  }
}

/// Check 2: for every position `k`, resuming from the captured (state, offset) pair via
/// `with_state` + `bump` reproduces the original suffix from `k`.
fn check_resume<'inp, L>(
  idx: usize,
  subject: &Subject<'inp, L>,
  reference: &[Item<'inp, L>],
  budget: usize,
) where
  L: Lexer<'inp>,
  L::Token: PartialEq,
  <L::Token as Token<'inp>>::Error: PartialEq,
{
  check_resume_from::<L>(
    idx,
    subject,
    subject.initial_state(),
    L::Offset::default(),
    reference,
    budget,
  );
}

/// Check 2 starting from `(seed_state, seed_at)`: `k == 0` resumes at `(seed_state, seed_at)`, and
/// every later `k` resumes from `reference[k - 1]`.
fn check_resume_from<'inp, L>(
  idx: usize,
  subject: &Subject<'inp, L>,
  seed_state: L::State,
  seed_at: L::Offset,
  reference: &[Item<'inp, L>],
  budget: usize,
) where
  L: Lexer<'inp>,
  L::Token: PartialEq,
  <L::Token as Token<'inp>>::Error: PartialEq,
{
  for k in 0..=reference.len() {
    // The resume point before item k: for k == 0 the seed state and offset, else
    // the state captured right after item k-1, at that item's span end.
    let (state, offset) = if k == 0 {
      (seed_state.clone(), seed_at.clone())
    } else {
      (reference[k - 1].state.clone(), reference[k - 1].end.clone())
    };
    let mut resumed = subject.resume(state, offset);

    // Collected and then ranked, rather than compared item-by-item as it is produced. The
    // streaming shape settled the verdict at the first position that differed, which is the same
    // ordering defect `assert_run_eq` carried: an inconclusive difference at position 0 buried a
    // decisive item-count difference the suffix comparison had already established. The cost is
    // paid only on a failure path — a run that would have stopped early now lexes on to
    // exhaustion, under the SAME budget the passing path is already bounded by, and holds the
    // suffix it produced for the length of one `k`.
    let mut observed: Vec<Item<'inp, L>> = Vec::new();
    loop {
      if observed.len() > budget {
        panic!(
          "tokora conformance [input #{idx} state-resume] resume-from k={k}: produced more than the budget of {budget} items without exhausting"
        );
      }
      let next = resumed
        .lex()
        .unwrap_or_else(|violation| violation.report(idx, format_args!("resume-from k={k}")));
      let Some(item) = next else { break };
      observed.push(item);
    }

    let suffix = &reference[k..];
    let produced = observed.len();
    match diverge(suffix, &observed, produced != suffix.len(), |a, b| {
      a.compare(b)
    }) {
      None => {}
      Some(Divergence::At(i, decided)) => {
        // The same guard `assert_run_eq` carries, for the same reason and under the same "only
        // after a failed comparison, and only about the comparison that failed" rule. See
        // `refuse_non_reflexive`.
        let at = format!("resume-from k={k}, position {i}");
        refuse_decided(
          idx,
          "state-resume",
          &at,
          &decided,
          &suffix[i].describe(),
          &observed[i].describe(),
        );
        panic!(
          "tokora conformance [input #{idx} state-resume] resume-from k={k}, position {i}: resumed item diverges from the original suffix: expected {}, got {}",
          suffix[i].describe(),
          observed[i].describe()
        );
      }
      // One cardinality difference, reported from the side it fell on so both wordings survive.
      Some(Divergence::Count) if produced > suffix.len() => panic!(
        "tokora conformance [input #{idx} state-resume] resume-from k={k}, position {}: resume produced MORE items than the original suffix ({} remaining)",
        suffix.len(),
        suffix.len()
      ),
      Some(Divergence::Count) => panic!(
        "tokora conformance [input #{idx} state-resume] resume-from k={k}: resume produced FEWER items than the original suffix: expected {}, got {produced}",
        suffix.len()
      ),
    }
  }
}

/// Check 2, chained, with check 8 at every link: the input layer rebuilds a lexer after every item
/// it commits, and under an emitter that rejects lexer errors after every error too, each time from
/// the state and offset the rebuild before it left. Check 2 resumes from states the fresh run
/// captured, so a lexer that goes wrong only from a state a rebuild produced passes it.
///
/// Every link here is a fresh lexer, built from the state the previous link left and bumped to the
/// end of its item, that lexes one item, which [`Watched`] checks against the offset it resumed
/// from before anything compares it. The chain is then compared with the reference run. When the
/// last link returns `None`, its checked end offset and `into_state()` — the exact pair a
/// committing `sync_to` / `skip_while` stores at end of input — are resumed once more and required
/// to return a checked `None`.
fn check_chained_resume<'inp, L>(
  idx: usize,
  subject: &Subject<'inp, L>,
  reference: &[Item<'inp, L>],
) where
  L: Lexer<'inp>,
  L::Token: PartialEq,
  <L::Token as Token<'inp>>::Error: PartialEq,
{
  check_chained_resume_from::<L>(
    idx,
    subject,
    subject.initial_state(),
    L::Offset::default(),
    reference,
  );
}

/// [`check_chained_resume`] starting from `(seed_state, seed_at)`.
fn check_chained_resume_from<'inp, L>(
  idx: usize,
  subject: &Subject<'inp, L>,
  mut state: L::State,
  mut at: L::Offset,
  reference: &[Item<'inp, L>],
) where
  L: Lexer<'inp>,
  L::Token: PartialEq,
  <L::Token as Token<'inp>>::Error: PartialEq,
{
  let mut eof: Option<(L::State, L::Offset)> = None;
  let mut chained: Vec<Item<'inp, L>> = Vec::new();
  loop {
    let link = chained.len();
    let mut lexer = subject.resume(state, at);
    let next = lexer.lex().unwrap_or_else(|violation| {
      violation.report(idx, format_args!("chained resume, link {link}"))
    });
    let Some(item) = next else {
      let end = lexer
        .end_of_input()
        .map(|span| span.end_ref().clone())
        .expect("lexer.lex() returned Ok(None), so Watched checked and kept its EOF span");
      eof = Some((lexer.into_state(), end));
      break;
    };
    at = item.end.clone();
    // The state the input layer carries on, by the accessor it commits with: a consumed token's
    // commit takes the lexer's `into_state`, and a rejected lexer error's takes `state().clone()`,
    // leaving the lexer where it stands, which is the state the item already holds.
    state = if item.item.is_ok() {
      lexer.into_state()
    } else {
      item.state.clone()
    };
    chained.push(item);
    // One link past the run is enough to report the difference in count.
    if chained.len() > reference.len() {
      break;
    }
  }
  assert_run_eq::<L>(idx, "chained-resume", reference, &chained);
  if let Some((eof_state, eof_at)) = eof {
    let mut resumed = subject.resume(eof_state, eof_at.clone());
    match resumed.lex() {
      Ok(None) => {}
      Ok(Some(item)) => panic!(
        "tokora conformance [input #{idx} chained-resume] chained resume after the end of input: a lexer resumed at {eof_at:?} with the state the final chained link ended in produced a {} over {:?}; that pair must reproduce the rest of the run, which is nothing",
        noun(item.item.is_ok()),
        item.span
      ),
      Err(violation) => {
        violation.report(idx, format_args!("chained resume after the end of input"))
      }
    }
  }
}

/// The refill tier for one source: resolve the driver's buffers, derive the cut schedules over the
/// cuts it admitted, and drive every one of them.
///
/// # The shapes are derived, and this is the list
///
/// A cut is any position the source can be sliced at **and** the driver can end a chunk at — so the
/// named shapes (inside a token, at a token boundary, inside trivia, at end of input, at offset
/// zero) are covered by construction rather than by being listed, for a driver that narrows
/// nothing. What is enumerated here is the *schedule* around a cut, because a schedule is not
/// derivable from a position:
///
/// | schedule | what only it reaches |
/// |---|---|
/// | `[k, len]` | one refill delivering the whole tail — the shape a driver takes on the last chunk |
/// | `[k, k, len]` | a refill that **adds nothing**: a driver handed a zero-byte chunk re-drives a buffer that grew by nothing, so the carried pair has to survive being spent on it |
/// | `[k, k', len]` | a minimal refill of one admitted cut and then the rest: two carries from one cut, the first landing at the driver's next legal chunk end |
/// | every admitted cut | the tail one chunk at a time, from the first admitted buffer to the whole source — the state crossing as many buffers as the driver has legal chunk ends |
///
/// Every schedule ends at the source length and that leg is **final**, so each one that runs to
/// the end reaches the same equality against the complete-input parse. A schedule whose leg goes
/// [`LegEnd::Terminal`] does not run to the end and draws no comparison — see below.
///
/// The cost is one leg per cut per schedule shape, and a leg lexes at most the source: Θ(n²) raw
/// lexing per input, the order [`check_partial`] and [`check_resume`] already cost.
///
/// # A terminal stop is counted, and an input made only of them is refused
///
/// The promise this tier makes about a terminal leg is **non-certifying**, not *compared
/// differently*, and the two are different promises. Comparing differently would need a second
/// oracle — the complete input lexed under the same terminal-first ranking — and the two runs stop
/// at legitimately different items: the tally a limit trips on is per lexer, and a refilling driver
/// builds a fresh lexer for every leg, which is the very reason the layer latches the boundary at
/// the *input* level. Comparing two streams that stop in different places would report a count
/// divergence against the lexer for something that is not a refill defect at all, and truncating
/// both to the shorter would leave a comparison whose length the lexer chooses — vacuous exactly
/// where the trip is early. So the schedule certifies nothing, and the run says so out loud.
///
/// Saying so is two things. Every schedule is counted, and every terminal one too, so
/// [`RefillCoverage`] carries the ratio for a caller to read the way it reads a narrowed cut set.
/// And an input **all** of whose schedules ended terminally certified nothing whatever about a
/// change of buffer, which is [`resolve_buffers`]'s refusal in a different coat: it is refused
/// rather than passed, tagged `refill-terminal`, and worded as the kit declining a verdict.
fn check_refill<'inp, L, D>(
  idx: usize,
  src: &'inp L::Source,
  reference: &[Item<'inp, L>],
  budget: usize,
  driver: &D,
  positions: Positions,
) -> InputCoverage
where
  L: Lexer<'inp, Offset = usize>,
  L::Token: PartialEq,
  <L::Token as Token<'inp>>::Error: PartialEq,
  D: RefillDriver<'inp, L::Source>,
{
  let len = src.len();
  let (buffers, mut coverage) = resolve_buffers::<L, D>(idx, src, driver);
  // The source length closes every schedule and is not a cut anybody chose, so it is appended here
  // rather than counted in the coverage above.
  let mut cuts: Vec<usize> = (0..len).filter(|k| buffers[*k].is_some()).collect();
  cuts.push(len);

  let mut schedules = 0usize;
  let mut terminal = 0usize;
  let mut record = |end: LegEnd| {
    schedules += 1;
    if end == LegEnd::Terminal {
      terminal += 1;
    }
  };

  for (i, &k) in cuts.iter().enumerate() {
    if k < len {
      record(refill_schedule::<L>(
        idx,
        src,
        reference,
        &buffers,
        &[k, len],
        budget,
        positions,
      ));
    }
    record(refill_schedule::<L>(
      idx,
      src,
      reference,
      &buffers,
      &[k, k, len],
      budget,
      positions,
    ));
    if let Some(&next) = cuts.get(i + 1)
      && next < len
    {
      record(refill_schedule::<L>(
        idx,
        src,
        reference,
        &buffers,
        &[k, next, len],
        budget,
        positions,
      ));
    }
  }

  record(refill_schedule::<L>(
    idx, src, reference, &buffers, &cuts, budget, positions,
  ));

  // The last validation of the table, and the one the *lexing* is behind. The settled pass closes
  // the window the driver's own callbacks open; nothing closes the one its `Source` impl, its
  // `Slice`'s destructor or a handle it retained keeps open while the schedules run. A buffer that
  // is no longer the prefix means every leg over it lexed bytes the oracle never saw — and where
  // that produced no divergence, this is the only thing standing between the run and a green
  // earned over the wrong bytes.
  for (k, buf) in buffers.iter().enumerate() {
    if let Some(buf) = *buf {
      assert_supplied_prefix::<L>(idx, src, k, buf, BufferCheck::Lexed);
    }
  }

  assert!(
    terminal < schedules,
    "tokora conformance [input #{idx} refill-terminal] every one of the {schedules} refill \
     schedules this input offers ended on a TERMINAL item — a lexer error the lexer's own \
     `Lexer::check` rejects. The input layer ranks that ahead of the partial-input holdback: it \
     emits the item, latches its poison boundary and never refills, so the document ends there \
     and no state of this input's ever crosses a change of buffer. This input certified nothing, \
     and the kit refuses rather than report a pass it did not earn — it is not a verdict on the \
     lexer, which has not been convicted of anything. Put a source in the corpus whose prefixes \
     do not trip, or raise the limit they trip against."
  );

  coverage.schedules = schedules;
  coverage.terminal = terminal;
  coverage
}

/// Asks the driver for every buffer this input's schedules can be built out of, once per cut, and
/// refuses anything that is not a content-preserving prefix.
///
/// # Why the driver is consulted here and never again
///
/// A schedule reaches the same cut from several shapes, so asking per leg would ask the same
/// question up to four times and let a driver whose answer drifts between calls put two different
/// buffers into one comparison. Resolving the whole table first makes "the driver is a function of
/// `(idx, src, k)`" a property of the kit rather than an obligation on the implementor.
///
/// # Why `is_boundary` is checked before the driver is asked and not after
///
/// A driver can then only ever *narrow* the cut set. If the source cannot be sliced at `k` there is
/// no buffer for the kit to compare against, so a driver answering `Some` there could not be
/// checked — and an unverifiable buffer is exactly what turns every later verdict into noise.
///
/// # Why a buffer is validated more than once, and what that still does not buy
///
/// **Asking once prevents a second answer; it does not freeze the first one.** A buffer checked the
/// instant it arrives is checked while the driver still has `k+1..len` callbacks to run, and every
/// one of those is an opportunity to write through whatever the returned reference points at — a
/// `Cell`, a `RefCell`, an arena the driver reuses, any interior mutability at all. The schedules
/// are then built out of the *whole* table at once, so a buffer that passed at cut 2 and was
/// rewritten while cut 3 was being answered is lexed in its rewritten form, and the divergence that
/// follows is reported against the lexer.
///
/// So the table is checked again once the driver will not be called again. That closes the window
/// the driver's own **callbacks** open, and it closes nothing else. The second pass is not a moment
/// at which "these bytes are a prefix of the source" is a statement about all of them at the same
/// time: the pass itself runs caller code at every step (`Source::as_slice`, `Source::slice`, the
/// slice's `PartialEq`, and the destructor of the `got` value it drops *after* a successful
/// comparison), and the schedules then lex those same references through more of it. A driver that
/// retained a handle — a `Cell`, a shared or atomic cell, an arena — can still write through it at
/// any of those points.
///
/// What the kit does about the part it cannot close is validate at the two moments where a stale
/// buffer would otherwise cost something:
///
/// - **before anything is blamed on the lexer** — both the divergence [`assert_refill_eq`] reports
///   and the non-termination refusal [`refill_leg`] raises against its budget — so a buffer that
///   changed wins the diagnosis and the refusal is the driver's, which is the verdict the fact
///   supports; and
/// - **after the last schedule has run** ([`check_refill`]), so a rewrite that produced no
///   divergence cannot leave a green earned over bytes the oracle never lexed.
///
/// Both are the same one comparison, and each pass costs one slice comparison per exercised cut —
/// Θ(n²) bytes over an input of n units, the order this tier already lexes at, and the first of the
/// two runs only on a path that is about to panic anyway.
///
/// The residue is a buffer that is rewritten and put back before the next check sees it, and no
/// amount of re-checking closes that one. It is stated as a requirement on the driver instead —
/// see [`RefillDriver`] — for the reason the semantic-prefix obligation is: the kit says what it
/// has not established rather than checking something weaker and calling it the same thing.
fn resolve_buffers<'inp, L, D>(
  idx: usize,
  src: &'inp L::Source,
  driver: &D,
) -> (Vec<Option<&'inp L::Source>>, InputCoverage)
where
  L: Lexer<'inp, Offset = usize>,
  D: RefillDriver<'inp, L::Source>,
{
  let len = src.len();
  let mut buffers: Vec<Option<&'inp L::Source>> = vec![None; len];
  let mut admissible = 0usize;
  let mut exercised = 0usize;
  let mut relocated = 0usize;

  for (k, slot) in buffers.iter_mut().enumerate() {
    // A cut that is not a source-unit boundary is not a buffer anybody can hold — `str[..k]` does
    // not exist mid-code-point — so it is not a cut. [`check_partial`] skips the same positions.
    if !src.is_boundary(k) {
      continue;
    }
    admissible += 1;
    let Some(buf) = driver.buffer(idx, src, k) else {
      continue;
    };
    assert_supplied_prefix::<L>(idx, src, k, buf, BufferCheck::Handed);
    // Sound only where `&Self` addresses the bytes; see `RefillCoverage::relocated` for why the
    // count is `None` rather than zero everywhere else.
    if !core::ptr::addr_eq(core::ptr::from_ref(buf), core::ptr::from_ref(src)) {
      relocated += 1;
    }
    *slot = Some(buf);
    exercised += 1;
  }

  // The driver has now been asked everything it will be asked, so this is the first point at which
  // every buffer can be checked *at the same time*. See the header: a check the moment a reference
  // arrives is a check with the rest of the callbacks still to come.
  for (k, buf) in buffers.iter().enumerate() {
    if let Some(buf) = *buf {
      assert_supplied_prefix::<L>(idx, src, k, buf, BufferCheck::Settled);
    }
  }

  assert!(
    admissible == 0 || exercised > 0,
    "tokora conformance [input #{idx} refill-coverage] the RefillDriver admitted none of the \
     {admissible} cut positions this source offers, so every leg of every schedule runs over the \
     whole source and no lexer state ever crosses a change of buffer. This input certified \
     nothing, and the kit refuses rather than report a pass it did not earn — it is not a verdict \
     on the lexer, which has not been convicted of anything. Widen the cut rule, or take this \
     input out of the refill corpus — and if the driver keys its storage by corpus position, check \
     it was built from this Harness's inputs, in this Harness's order."
  );

  let relocated = <L::Source as Source<usize>>::REFERENT_IS_BYTES.then_some(relocated);
  (
    buffers,
    InputCoverage {
      exercised,
      admissible,
      relocated,
      // Filled in by `check_refill`: this function resolves the table and drives no schedule.
      schedules: 0,
      terminal: 0,
    },
  )
}

/// Which of a buffer's validations is speaking, and the sentence that says what its failing means.
///
/// The comparison is one comparison — a second implementation of it would be a second place for it
/// to be wrong — so what the passes differ in is the diagnosis, and only that.
#[derive(Clone, Copy)]
enum BufferCheck {
  /// The moment the driver handed the reference over.
  Handed,
  /// After the driver has answered every cut of this input and will not be asked again.
  Settled,
  /// On the way to reporting a divergence against the lexer, before it is reported.
  Diverged,
  /// After every schedule of this input has been driven.
  Lexed,
}

impl BufferCheck {
  /// What a failure at this pass tells the reader, appended to the shared refusal.
  const fn diagnosis(self) -> &'static str {
    match self {
      Self::Handed => "",
      Self::Settled => {
        " The buffer was a correct prefix when it was handed over and is not one now: the kit \
         validates each buffer as it arrives and again once the driver has answered every cut, \
         because being asked once stops a driver giving a second answer and does not stop it \
         writing through the reference it already gave. Something the driver can still reach — a \
         `Cell`, a `RefCell`, an arena it reuses — rewrote this buffer while a later cut was \
         being answered, and every schedule is built out of all of them at once."
      }
      Self::Diverged => {
        " The kit was about to report this schedule against the lexer — its committed items \
         diverged from the complete-input parse, or a leg over it would not stop. It is not the \
         lexer's: the buffer it was handed passed both of the validations that precede a run and \
         is not a prefix of the source any more, so the leg lexed bytes the oracle never saw. \
         Being asked once stops a driver giving a second answer, and the settled pass freezes \
         only what the driver's own callbacks can still write — a `Source` impl, a slice's \
         destructor or equality, and any handle the driver retained are all reached again while \
         the schedules lex. What went wrong is a fact about these bytes, so it is reported as one."
      }
      Self::Lexed => {
        " Every schedule of this input has now run, and the buffer they lexed is not a prefix of \
         the source any more. It passed as it arrived and passed again once the driver had \
         answered every cut, so what rewrote it did so while the schedules were running — \
         through the driver's own `Source` impl, through a slice's destructor or equality, or \
         through a handle it retained. Nothing diverged, which is the reason this check exists: \
         a pass earned over bytes the oracle never lexed is the one outcome no later comparison \
         can take back. Hand back buffers that do not change for the duration of the run."
      }
    }
  }
}

/// Re-validates every buffer one schedule lexed, on the way to a verdict that would otherwise be
/// the lexer's.
///
/// The source length is every schedule's last leg and is the source itself, so there is nothing to
/// ask about it. A repeated cut — the zero-growth schedule's `[k, k, len]` — is asked twice, which
/// is not a redundancy over a mutable buffer: the second answer is about a later moment.
fn revalidate_lexed_buffers<'inp, L>(
  idx: usize,
  src: &'inp L::Source,
  buffers: &[Option<&'inp L::Source>],
  schedule: &[usize],
) where
  L: Lexer<'inp, Offset = usize>,
{
  for &k in schedule {
    if let Some(Some(buf)) = buffers.get(k).copied() {
      assert_supplied_prefix::<L>(idx, src, k, buf, BufferCheck::Diverged);
    }
  }
}

/// Refuses a supplied buffer that is not exactly the first `k` units of the source.
///
/// This is the kit declining to draw a verdict, in [`refuse_non_reflexive`]'s posture and for the
/// same reason: everything downstream would be a comparison against bytes the oracle never lexed,
/// so reporting the divergence it produces would convict the lexer of the driver's mistake.
///
/// Called at each of [`BufferCheck`]'s moments — see [`resolve_buffers`] for why one is not enough
/// — with `when` carrying the only thing that differs between them.
fn assert_supplied_prefix<'inp, L>(
  idx: usize,
  src: &'inp L::Source,
  k: usize,
  buf: &'inp L::Source,
  when: BufferCheck,
) where
  L: Lexer<'inp, Offset = usize>,
{
  let when = when.diagnosis();
  let got_len = <L::Source as Source<usize>>::len(buf);
  assert!(
    got_len == k,
    "tokora conformance [input #{idx} refill-buffer] the RefillDriver returned a buffer of \
     {got_len} units for cut k={k}. A buffer for cut k is the first k units of the source and \
     nothing else — the kit refuses it rather than lex it, because a leg over the wrong bytes \
     makes every comparison after it meaningless. This is not a verdict on the lexer.{when}"
  );
  let want: <L::Source as Source<usize>>::Slice<'inp> = src
    .slice(..k)
    .expect("the kit asks only at positions `Source::is_boundary` admitted");
  let got: <L::Source as Source<usize>>::Slice<'inp> = buf.as_slice();
  assert!(
    got == want,
    "tokora conformance [input #{idx} refill-buffer] the RefillDriver returned a buffer for cut \
     k={k} whose contents differ from the source: expected {want:?}, got {got:?}. A refill \
     appends; it never rewrites what has already arrived. The kit refuses it rather than lex it — \
     this is not a verdict on the lexer.{when}"
  );
}

/// How a leg stopped, and therefore what the schedule it belongs to may conclude from it.
///
/// A schedule ends where its last leg ended, so [`refill_schedule`] hands back the same two
/// answers: reaching the sealed final buffer is [`Refillable`](LegEnd::Refillable) — every stop
/// along the way was one a refill follows — and a leg that goes [`Terminal`](LegEnd::Terminal)
/// ends the schedule where it stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LegEnd {
  /// The buffer ran out, or a frontier item was withheld. Both are stops a refill follows, so the
  /// schedule goes on to its next buffer carrying the pair this leg handed back.
  Refillable,
  /// A **terminal** item: a lexer error the lexer's own [`Lexer::check`] rejects. The input layer
  /// emits it, latches its poison boundary and never refills — the document ends there — so there
  /// is no next buffer for a state to cross into, and no refill for this tier to certify.
  Terminal,
}

/// Drives one refill schedule end to end and asserts the committed items against the oracle,
/// unless a leg ends the document first.
///
/// The pair starts where a driver's does — the initial state of a lexer over the **first** buffer,
/// at offset zero — and is threaded through the legs by value. That the initial pair is spelled
/// `with_state` + `bump(0)` rather than [`Lexer::new`] is check 2's convention, and the contract
/// already requires the two to agree.
///
/// # A terminal leg is not compared, and the return value is what says so
///
/// The oracle is the complete-input lex of the whole source, and a terminal stop is exactly the
/// event that keeps a refilling driver from ever reaching the end of that input: the layer emits,
/// latches, and does not refill. So the items a schedule holds when a leg goes terminal are the
/// prefix of a **truncated** document, and the complete-input parse is not what they are supposed
/// to equal. The schedule stops there and returns [`LegEnd::Terminal`]; [`check_refill`] counts it
/// as a schedule that certified nothing, and that count is what the caller is told.
fn refill_schedule<'inp, L>(
  idx: usize,
  src: &'inp L::Source,
  reference: &[Item<'inp, L>],
  buffers: &[Option<&'inp L::Source>],
  schedule: &[usize],
  budget: usize,
  positions: Positions,
) -> LegEnd
where
  L: Lexer<'inp, Offset = usize>,
  L::Token: PartialEq,
  <L::Token as Token<'inp>>::Error: PartialEq,
{
  let len = src.len();
  assert!(
    schedule.last() == Some(&len),
    "tokora conformance: a refill schedule ends at the source length — its last buffer is the \
     whole source, sealed, and that is what the oracle comparison is against"
  );
  let mut carried = (
    Subject::<L>::new(
      refill_buffer::<L>(src, buffers, len, schedule[0]),
      positions,
    )
    .initial_state(),
    0usize,
  );
  let mut committed: Vec<Item<'inp, L>> = Vec::new();

  for (leg, &k) in schedule.iter().enumerate() {
    // The resume the contract specifies, and the one `InputRef::resume_from` performs: a lexer
    // built from the carried state and bumped to the carried offset. The only thing this tier
    // varies is the source it is built over.
    let lexer = Subject::<L>::new(refill_buffer::<L>(src, buffers, len, k), positions)
      .resume(carried.0.clone(), carried.1);
    let (items, next, end) =
      refill_leg::<L>(idx, src, buffers, schedule, leg, lexer, carried, budget);
    if end == LegEnd::Terminal {
      return LegEnd::Terminal;
    }
    committed.extend(items);
    carried = next;
  }

  assert_refill_eq::<L>(idx, src, buffers, schedule, reference, &committed);
  LegEnd::Refillable
}

/// The buffer a leg lexes at `k`: what the [`RefillDriver`] handed over for that cut, and `src`
/// **itself** once `k` reaches its length.
///
/// The identity at the last leg is [`check_partial`]'s: the final leg lexes the value the oracle
/// lexed rather than a copy that merely equals it, so an exotic [`Source`] whose prefix at its own
/// length is not itself cannot make the last comparison mean something else. It is also why the
/// driver is never asked about the source length — there is one right answer and the kit already
/// holds it.
fn refill_buffer<'inp, L>(
  src: &'inp L::Source,
  buffers: &[Option<&'inp L::Source>],
  len: usize,
  k: usize,
) -> &'inp L::Source
where
  L: Lexer<'inp, Offset = usize>,
{
  if k == len {
    return src;
  }
  buffers[k].expect(
    "tokora conformance: a refill schedule is built only out of cuts the RefillDriver supplied a \
     buffer for",
  )
}

/// One buffer of a refill schedule: resume from the carried pair, commit what a partial driver
/// may commit, and hand back the pair the next buffer resumes from — or the fact that there is no
/// next buffer.
///
/// # Terminal first, on the arm the layer asks it on
///
/// `InputRef::classify` ranks a freshly lexed item, and its first question on the **error** arm is
/// the crate's terminal predicate: does [`Lexer::check`] still say `Ok`? A failing check is a limit
/// trip, and a trip is terminal — the layer emits the item, latches its poison boundary, and no
/// later input clears it. The scan stops and the document ends there.
///
/// This leg asks the same question in the same place, and the ordering is the whole of it. Applying
/// the frontier holdback to *every* error withholds a terminal one, restores the pre-trip pair and
/// re-lexes the tripping bytes on the grown buffer — a refill that production never performs, over
/// a state that in production never crossed the buffer. Terminality does not merely change which
/// items a driver commits: it stops the state from crossing at all.
///
/// The question is asked only where the layer asks it. A token is never terminal — the backend
/// reports a trip as an error item on the tripping token — so the token path calls no `check`, and
/// a lexer that never trips pays one `check` per lexer error and nothing else.
///
/// # The two pairs a leg can end on
///
/// - **A withheld item.** The lexer produced something *non-terminal* whose effective read frontier
///   reaches the non-final buffer end, so the layer would surface [`Incomplete`]
///   and commit nothing more. The leg stops there and hands back the pair after its **last
///   committed** item — the incoming pair, when it committed none. Rolling back to it is what
///   makes the tier sound rather than strict: the withheld item's bytes are re-lexed on the
///   grown buffer, which is what the driver would do.
/// - **Exhaustion.** Nothing was withheld and the lexer ran out of bytes, so the pair is the
///   lexer's own post-exhaustion position and the state there. **This is the case the tier
///   exists for**: the position covers bytes the lexer *skipped* without emitting an item, so a
///   driver resuming there resumes inside whatever the lexer was in the middle of.
///
/// The position is the end of the span the lexer left at `None`, as [`Watched`] read and checked
/// it: at or past the last committed end, inside the buffer, and one the buffer slices. A span
/// that is none of those is reported as the check 4 violation it is, here, against this leg, and
/// the pair is never built from a read the wrapper did not check.
///
/// A third answer, [`LegEnd::Terminal`], is not a pair at all: it is the leg reporting that the
/// document ended inside it, and the pair it returns beside it is never resumed from.
#[allow(clippy::too_many_arguments)]
fn refill_leg<'inp, L>(
  idx: usize,
  src: &'inp L::Source,
  buffers: &[Option<&'inp L::Source>],
  schedule: &[usize],
  leg: usize,
  mut lexer: Watched<'inp, L>,
  entry: (L::State, usize),
  budget: usize,
) -> (Vec<Item<'inp, L>>, (L::State, usize), LegEnd)
where
  L: Lexer<'inp, Offset = usize>,
{
  let k = schedule[leg];
  // The driver states the end of the stream on the last chunk, and it is the last chunk that makes
  // the holdback inert — the same seal a `Partial` input gets from `Input::seal`. Derived here
  // rather than passed so that the cut and the seal are read off the same schedule.
  let is_final = leg == schedule.len() - 1;
  let src_len = <L::Source as Source<usize>>::len(src);
  let buf = refill_buffer::<L>(src, buffers, src_len, k);
  let len = buf.len();

  let mut committed: Vec<Item<'inp, L>> = Vec::new();
  let mut carry = entry;

  loop {
    if committed.len() > budget {
      // The same question `assert_refill_eq` asks before its verdict, asked before this one: this
      // refusal names the lexer too, and a buffer that grew under the leg is a reason for it that
      // is not the lexer's. `k == src.len()` is the source itself and has nothing to answer for.
      if k < src_len {
        assert_supplied_prefix::<L>(idx, src, k, buf, BufferCheck::Diverged);
      }
      panic!(
        "tokora conformance [input #{idx} refill-equivalence] refills {schedule:?}, leg {leg} over a buffer of {len} units: produced more than the budget of {budget} items without exhausting; the lexer may not terminate or re-lexes without progress"
      );
    }
    // Checked against this leg's buffer and the pair it resumed from before anything here reads
    // it: the terminal probe, the holdback, the comparison with the oracle.
    let next = match lexer.lex() {
      Ok(next) => next,
      Err(violation) => {
        // Before the lexer is blamed, the buffers it lexed are asked whether they are still the
        // prefixes they were, so a rewritten one keeps its own diagnosis. See `resolve_buffers`.
        revalidate_lexed_buffers::<L>(idx, src, buffers, schedule);
        violation.report(idx, format_args!("refills {schedule:?}, leg {leg}"))
      }
    };
    let Some(item) = next else { break };
    // TERMINAL FIRST — `InputRef::classify`'s ordering, on `classify`'s own arm. A failing
    // `Lexer::check` is a limit trip, the layer emits it and latches, and no refill follows. See
    // the header: withholding it instead re-lexes the tripping bytes on a buffer production never
    // reaches. `is_err` gates the question the way the layer's two arms do — `lex` read `check()`
    // after this lexer error and there is no `check` on the token path — and it is asked before
    // the holdback, whether or not `is_final`, because a sealed buffer does not make a trip any
    // less terminal.
    if item.item.is_err() && lexer.verdict().is_err() {
      return (committed, carry, LegEnd::Terminal);
    }
    if !is_final {
      // Read and checked together, and a violation is reported against this leg once the buffers
      // it lexed are asked whether they are still the prefixes they were, as for `lex` above.
      let frontier = match lexer.frontier() {
        Ok(frontier) => frontier,
        Err(violation) => {
          revalidate_lexed_buffers::<L>(idx, src, buffers, schedule);
          violation.report(idx, format_args!("refills {schedule:?}, leg {leg}"))
        }
      };
      if withheld_at_frontier::<L>(frontier, &item.span, len) {
        // The driver never sees this item, so neither does the oracle comparison.
        return (committed, carry, LegEnd::Refillable);
      }
    }
    carry = (item.state.clone(), item.end);
    committed.push(item);
  }

  // The pair the next buffer resumes from: the end of the span the lexer left at `None`, which
  // the wrapper checked lies at or past the last committed end and inside this buffer, and the
  // state there. The end is the checked read, not a later one.
  let at = lexer.end_of_input().map_or(carry.1, |span| *span.end_ref());
  let state = lexer.into_state();
  (committed, (state, at), LegEnd::Refillable)
}

/// Whether a partial driver would **withhold** this item: its effective read frontier
/// (`max(span.end, `[`read_frontier`](Lexer::read_frontier)`)`) reaches the non-final buffer end,
/// so the decision consulted the end and later bytes could still change it.
///
/// `frontier` is the value [`Watched::frontier`] read and held to check 7 for this item, which
/// [`refill_leg`] hands in, so the holdback never acts on a read that was not checked.
///
/// # Why the kit models this instead of asking the layer
///
/// `InputRef::withhold_at_frontier` is the authority and this is its statement, applied to a
/// lexer the kit drives itself. It has to be: an `Input` is built at offset `0` and derives its
/// own resume pair, so there is no way to put a carried `(state, offset)` through the layer — the
/// wall this whole tier exists because of. The consequence of the two drifting apart is bounded
/// in one direction: this predicate deciding to withhold *less* than the layer does would make
/// the tier stricter than the driver, which is what the corpus of conforming in-tree fixtures is
/// there to falsify.
///
/// A **terminal** condition outranks this holdback, and it is ranked *before* this predicate is
/// consulted rather than inside it — in [`refill_leg`], where the layer's own ordering puts it.
/// This answers one question, the layer's rule 1, and it answers it only for an item that already
/// survived the terminal probe.
///
/// Terminality must be re-ranked here, even though re-ranking it seems to change only which items
/// a driver commits and not whether the state that crossed the buffer was right: a terminal stop
/// means **no state crosses the buffer at all**, because the layer emits, latches and never
/// refills. Withholding a terminal error and re-driving it on the grown buffer is a transition
/// production does not have.
fn withheld_at_frontier<'inp, L>(frontier: ReadFrontier<usize>, span: &L::Span, len: usize) -> bool
where
  L: Lexer<'inp, Offset = usize>,
{
  let end = *span.end_ref();
  let reported = match frontier {
    // No probe beyond the item's own span end — the terminator probe AT `span.end` included.
    ReadFrontier::SpanEnd => end,
    ReadFrontier::ReadTo(at) => at,
    // "I cannot bound what I probed", read as "end of input was observable", so every item is
    // withheld while the buffer is open — and every leg then resumes from where it entered.
    ReadFrontier::Unbounded => len,
    // Deliberately NO wildcard, exactly as the layer's own match has none: `ReadFrontier` is
    // `#[non_exhaustive]` for downstream wrappers, but this crate defines it, so a future variant
    // must break the build here and be given an answer rather than inherit one silently.
  };
  reported.max(end) >= len
}

/// Asserts the items a refill schedule committed equal the complete-input parse, tagged
/// `refill-equivalence`.
///
/// The comparison is `diverge` over `Item::compare` — the same ranked search `assert_run_eq`,
/// `check_resume` and both partial-tier asserts read their answer from, and the same
/// `refuse_decided` guard in front of the verdict. Nothing about equality is decided here.
///
/// # The buffers are re-validated between the comparison and the verdict
///
/// Not before it: `Item::compare` is caller code too, so a check in front of the comparison leaves
/// the comparison itself inside the window. A divergence in hand, the cuts this schedule lexed are
/// asked once more whether they are still prefixes of the source, and a buffer that is not takes
/// the verdict — `refill-buffer` against the driver instead of `refill-equivalence` against the
/// lexer. [`refill_leg`] does the same in front of its budget refusal, which names the lexer too.
/// See [`resolve_buffers`] for the window this closes and the one it does not.
fn assert_refill_eq<'inp, L>(
  idx: usize,
  src: &'inp L::Source,
  buffers: &[Option<&'inp L::Source>],
  schedule: &[usize],
  expected: &[Item<'inp, L>],
  got: &[Item<'inp, L>],
) where
  L: Lexer<'inp, Offset = usize>,
  L::Token: PartialEq,
  <L::Token as Token<'inp>>::Error: PartialEq,
{
  match diverge(expected, got, expected.len() != got.len(), |a, b| {
    a.compare(b)
  }) {
    None => {}
    Some(Divergence::At(i, decided)) => {
      revalidate_lexed_buffers::<L>(idx, src, buffers, schedule);
      let at = format!("refills {schedule:?}, position {i}");
      refuse_decided(
        idx,
        "refill-equivalence",
        &at,
        &decided,
        &expected[i].describe(),
        &got[i].describe(),
      );
      panic!(
        "tokora conformance [input #{idx} refill-equivalence] {at}: the item a refilling driver committed diverges from the complete-input parse of the same bytes: expected {}, got {}. The state that produced it was captured at the end of a SHORTER buffer, so this is what the lexer forgot at end of input — that it was inside a comment, a string, or a multi-byte prefix — surfacing on the buffer that grew.",
        expected[i].describe(),
        got[i].describe()
      );
    }
    Some(Divergence::Count) => panic!(
      "tokora conformance [input #{idx} refill-equivalence] refills {schedule:?}: refilling committed {} items, the complete-input parse of the same bytes has {}. A resume that lands in the wrong mode either invents items out of bytes the lexer was still skipping, or swallows the ones it should have produced.",
      got.len(),
      expected.len()
    ),
  }
}

/// Check 6: gap-free tiling — first span starts at 0, consecutive spans abut, the last
/// ends at the source end.
fn check_lossless<'inp, L>(idx: usize, src: &'inp L::Source, reference: &[Item<'inp, L>])
where
  L: Lexer<'inp>,
{
  let zero = L::Offset::default();
  check_lossless_from::<L>(idx, src, &zero, reference);
}

/// Check 6 starting from `origin` (`0` for [`Harness::run`], `at` for [`Harness::run_from`]).
fn check_lossless_from<'inp, L>(
  idx: usize,
  src: &'inp L::Source,
  origin: &L::Offset,
  reference: &[Item<'inp, L>],
) where
  L: Lexer<'inp>,
{
  let src_len = src.len();

  // Every comparison below is an `L::Offset` equality, and `Lexer::Offset` is bounded `Ord` — a
  // TOTAL promise, and one nothing checks. So they are drawn through `compare_by` exactly as the
  // item comparisons are: an offset that will not equal itself is a fact about the caller's `Ord`
  // impl, and reporting it as a tiling defect names the wrong culprit.
  let Some(first) = reference.first() else {
    // An empty stream is gap-free tiling when `origin` already stands at `src_len`; a non-empty
    // suffix with no tokens leaves it untiled.
    if let Comparison::Differs(decided) = compare_by(Decided::OFFSET, origin, &src_len) {
      refuse_component(
        idx,
        "lossless",
        "source length",
        "endpoint",
        &decided,
        &format!("{origin:?}"),
        &format!("{src_len:?}"),
      );
      panic!(
        "tokora conformance [input #{idx} lossless] the lexer produced no items from {origin:?} to the source end (length {src_len:?}); lossless tiling requires covering the whole source"
      );
    }
    return;
  };

  let first_start = first.span.start_ref();
  if let Comparison::Differs(decided) = compare_by(Decided::OFFSET, origin, first_start) {
    refuse_component(
      idx,
      "lossless",
      "position 0",
      "endpoint",
      &decided,
      &format!("{origin:?}"),
      &format!("{first_start:?}"),
    );
    panic!(
      "tokora conformance [input #{idx} lossless] position 0: first span {:?} does not start at {origin:?}",
      first.span
    );
  }

  let mut prev_end = first.span.end_ref().clone();
  for (i, item) in reference.iter().enumerate().skip(1) {
    let start = item.span.start_ref().clone();
    if let Comparison::Differs(decided) = compare_by(Decided::OFFSET, &prev_end, &start) {
      let at = format!("position {i}");
      refuse_component(
        idx,
        "lossless",
        &at,
        "endpoint",
        &decided,
        &format!("{prev_end:?}"),
        &format!("{start:?}"),
      );
      panic!(
        "tokora conformance [input #{idx} lossless] position {i}: gap or overlap — previous span ended at {prev_end:?} but this span {:?} starts at {start:?}",
        item.span
      );
    }
    prev_end = item.span.end_ref().clone();
  }

  if let Comparison::Differs(decided) = compare_by(Decided::OFFSET, &src_len, &prev_end) {
    refuse_component(
      idx,
      "lossless",
      "source end",
      "endpoint",
      &decided,
      &format!("{src_len:?}"),
      &format!("{prev_end:?}"),
    );
    panic!(
      "tokora conformance [input #{idx} lossless] the last span ends at {prev_end:?} but the source ends at {src_len:?}; lossless tiling must reach the source end"
    );
  }
}

/// One integration schedule's observation of the input layer: the **committed token** stream it
/// drained and the **lexer errors** the layer raised underneath it, both as [`StreamItem`]s and
/// both compared by value.
///
/// Two vectors rather than one interleaved log, and that is a fact about the input layer rather
/// than a weaker claim. The layer emits a refusal the moment it *lexes* the region — a
/// `peek` that fills the cache past the drain position reports the errors it finds there
/// immediately, so a peek-and-stop caller never loses them (see the input layer's
/// `emit_lexer_error_deduped`). The interleaving is therefore schedule-dependent **by design**:
/// on `"a?b"` the straight drain records `token, error, token` and `peek-heavy` records
/// `error, token, token`, and both are conforming. What is *not* schedule-dependent is either
/// sequence taken on its own — the dedup watermark makes the recorded refusals strictly
/// increasing in span end under every schedule, and a restore rewinds the watermark and the log
/// together. Comparing the interleaving would red a conforming lexer, which is the failure
/// direction this module refuses to trade for reach.
struct Observed<'inp, L>
where
  L: Lexer<'inp>,
{
  /// The committed tokens `next()` handed back, in drain order.
  ///
  /// Bounded by the drain loop's own `budget` guard, as it always was.
  tokens: Vec<StreamItem<'inp, L>>,
  /// The lexer errors the layer raised, in the order it raised them.
  ///
  /// Bounded by [`LexTally`] and by nothing else, which is the tier's own rule rather than an
  /// omission: no drain loop counts this vector, and it grows at one site — the layer's refusal,
  /// which the layer reaches only by *lexing* the region it refuses. Every push therefore charges
  /// an attempt to the tally first, so the length is at most the tier's attempt ceiling, and the
  /// tally is the boundary because it is the one counter a checkpoint restore cannot refund.
  errors: Vec<StreamItem<'inp, L>>,
}

/// Builds a fresh `Input` session over `src`, hands its [`InputRef`] to `f`, and returns `f`'s
/// value beside the lexer errors the layer raised while it ran.
///
/// The errors come back from the emitter rather than from `f` because `f` cannot see them: the
/// layer commits or refuses on its own, and a refusal is reported to the emitter and leaves no
/// trace in what `next()` hands back. That is the whole reason [`Silent`](crate::emitter::Silent)
/// was the wrong choice here — a discarded arm is not an arm a schedule comparison can check.
fn drive<'inp, L, R>(
  src: &'inp L::Source,
  tally: &Rc<LexTally>,
  f: impl FnOnce(&mut InputRef<'inp, '_, Bud<'inp, L>, RecordingCtx<'inp, Bud<'inp, L>>, ()>) -> R,
) -> (R, Vec<StreamItem<'inp, Bud<'inp, L>>>)
where
  L: Lexer<'inp>,
{
  let log: StreamLog<'inp, Bud<'inp, L>> = Rc::new(RefCell::new(Vec::new()));
  let context = crate::input::InputContext::new(
    ItemRecorder {
      log: Rc::clone(&log),
    },
    DefaultCache::<'inp, Bud<'inp, L>>::default(),
  );
  let state = seeded::<L>(src, tally);
  let mut input =
    Input::<'inp, Bud<'inp, L>, RecordingCtx<'inp, Bud<'inp, L>>, ()>::with_state_and_context(
      src, state, context,
    );
  let out = {
    let mut input_ref = input.as_ref();
    f(&mut input_ref)
  };
  let errors = core::mem::take(&mut *log.borrow_mut());
  (out, errors)
}

/// One integration schedule, run: [`drive`] with a drain that collects the committed tokens, both
/// arms returned together.
fn observe<'inp, L>(
  src: &'inp L::Source,
  tally: &Rc<LexTally>,
  f: impl FnOnce(
    &mut InputRef<'inp, '_, Bud<'inp, L>, RecordingCtx<'inp, Bud<'inp, L>>, ()>,
  ) -> Vec<StreamItem<'inp, Bud<'inp, L>>>,
) -> Observed<'inp, Bud<'inp, L>>
where
  L: Lexer<'inp>,
{
  let (tokens, errors) = drive::<L, _>(src, tally, f);
  Observed { tokens, errors }
}

/// Drives `next()` to exhaustion, collecting the committed token stream — **the tokens
/// themselves**, never a projection of them.
///
/// This collected `(kind, span)` until 0.11.0, on streams whose `L::Token` values `next()` had
/// just handed over: the kind is a projection, so a payload could move between two schedules of
/// the same input while the kind, the span and the item count all held still, and the tier that
/// exists to compare the committed stream reported them equal. That is #269's defect at the one
/// tier #269 did not reach — see [`StreamItem::compare`] for the argument, which is unchanged.
/// Retention is free here: `next()` yields the token owned, [`Token`] is bounded `Clone`, and the
/// pair being replaced was itself built by cloning the span.
fn drain_all<'inp, L>(
  input_ref: &mut InputRef<'inp, '_, L, RecordingCtx<'inp, L>, ()>,
  budget: usize,
) -> Vec<StreamItem<'inp, L>>
where
  L: Lexer<'inp>,
{
  let mut out = Vec::new();
  loop {
    if out.len() > budget {
      panic!("tokora conformance integration: next() exceeded the budget of {budget} tokens");
    }
    match input_ref.next().expect(NEVER_ERRS) {
      Some(spanned) => {
        let (span, tok) = spanned.into_components();
        out.push(StreamItem::Token(tok, span));
      }
      None => break,
    }
  }
  out
}

/// The `expect` every integration drain carries. [`ItemRecorder`] answers `Ok` on every door, and
/// its [`PartialProbe`] error has no constructor a [`Complete`](crate::input::Complete) input can
/// reach — see [`RecordingCtx`].
const NEVER_ERRS: &str = "the conformance kit's recording emitter never returns Err";

/// The index of the first raw item the input layer takes for a limit trip: a lexer error after
/// which `Lexer::check` fails, read the way `InputRef::classify` reads it. `None` when the run
/// has none.
///
/// A fresh lexer replays the reference, which replay identity has already pinned, and lexes no
/// further than its `len` items.
fn first_trip<'inp, L>(idx: usize, mut lexer: Watched<'inp, L>, len: usize) -> Option<usize>
where
  L: Lexer<'inp>,
{
  for at in 0..len {
    let item = lexer.lex().unwrap_or_else(|violation| {
      violation.report(idx, format_args!("integration limit-trip probe"))
    })?;
    if item.item.is_err() && lexer.verdict().is_err() {
      return Some(at);
    }
  }
  None
}

/// Integration tier: the committed stream from each named schedule must equal the
/// straight-lex stream, and the straight stream must equal the raw-lex items.
///
/// **Both arms, both compared by value.** A committed token contributes the token itself and a
/// raised refusal contributes its payload, which is the module header's rule for every tier —
/// and until 0.11.0 this tier kept neither. It reduced each token to `(kind, span)` and ran under
/// [`Silent`], so the token arm was compared through a projection and the error arm was not
/// compared at all. See [`drain_all`] for the first half and [`ItemRecorder`] for the second.
///
/// The two arms are compared as two sequences rather than as one interleaved stream. That is
/// [`Observed`]'s statement and it is a property of the input layer: a `peek` reports the
/// refusals it finds while filling the cache immediately, so where an error sits *between* two
/// tokens is schedule-dependent on a conforming lexer, while each sequence on its own is not.
///
/// The arms also differ in **what they can be compared against**. The token stream is checked
/// both against the raw lexer and across the schedules; the error stream is checked across the
/// schedules only, because the layer deduplicates a refusal per region and the raw lexer does
/// not, so the two sequences are legitimately different lengths. The cross-check that would have
/// asserted otherwise was written, run, and removed by a positive cell.
fn check_integration<'inp, L>(
  idx: usize,
  src: &'inp L::Source,
  subject: &Subject<'inp, L>,
  reference: &[Item<'inp, L>],
  budget: usize,
) where
  L: Lexer<'inp>,
  // The same two `run` already asks for, reached through `StreamItem::compare` — this tier adds
  // no obligation of its own. Retaining the values costs no bound at all: [`Token`] is bounded
  // `Clone` and [`Token::Error`] is bounded `Clone`, both by the trait.
  L::Token: PartialEq,
  <L::Token as Token<'inp>>::Error: PartialEq,
{
  use hybrid_arraydeque::typenum::U3;

  // ONE tally for all five schedules on this input, and it is the bound. Each `out.len() > budget`
  // guard here, and each fixed `for _ in 0..n` prefix consume, is keyed on `next()` — a loop that
  // can spin inside one call without ever appending to the vector the guard measures — and the
  // instance ceiling inside `Budgeted` restarts on the fresh lexer every `next()` builds. That the
  // trait-tier checks above happen to reject such a lexer before this tier is reached is an
  // argument about check ORDER, not a bound. See `LexTally`.
  //
  // Sized for five schedules; the per-drain multiple carries the re-lexing their restores and peek
  // refills cost.
  //
  // Wrapping is invisible to the comparison: `Bud<'inp, L>` carries L's `Token`, `Span` and error
  // type, so the streams collected here are the same type as `raw_tokens` below.
  let units = src.slice(..).map(|s| s.len()).unwrap_or(0);
  let tally = LexTally::with_positions(
    idx,
    "integration",
    units,
    lex_attempt_ceiling(5, budget),
    instance_ceiling(budget),
    subject.positions(),
  );

  // The straight-lex reference: `next()` to exhaustion, no backtracking.
  tally.set_session(SessionCtx::Integration("straight"));
  let straight = observe::<L>(src, &tally, |ir| drain_all::<Bud<'inp, L>>(ir, budget));

  // Cross-check: the input layer's committed TOKEN stream must equal the raw-lex tokens.
  //
  // The token arm only, and the error arm is left out on purpose rather than forgotten. Raw
  // `lex()` errors and the refusals the layer raises are not the same sequence and are not
  // supposed to be: the layer reports each refused *region* exactly once, keyed on the error
  // span's end against a high-water mark (`emit_lexer_error_deduped`), so a lexer that errors
  // eighty times over one span raises one. The `Lexer` contract no longer admits that lexer, but
  // the kit's own tests still drive one here, the in-tree `RepeatErrLexer`, exempt from the
  // position check so that this tier's guards are reached, and asking for equality would red it.
  // What the dedup does NOT vary with is the schedule, which is where the error arm is compared
  // below.
  //
  // And only up to the first limit trip. The layer takes a lexer error after which `Lexer::check`
  // fails for a trip, latches its poison boundary and lexes nothing past it, while a raw lexer may
  // go on: the bundled logos adapter stops, and nothing obliges a hand-written one to. A lexer
  // whose depth limit trips on an opener and recovers on the closer yields the closer raw, and the
  // layer never does. The trait tier still checked the whole raw run.
  let raw_end = first_trip::<L>(idx, subject.fresh(), reference.len()).unwrap_or(reference.len());
  let raw_tokens: Vec<StreamItem<'inp, Bud<'inp, L>>> = reference[..raw_end]
    .iter()
    .filter_map(|it| {
      it.item
        .as_ref()
        .ok()
        .map(|tok| StreamItem::Token(tok.clone(), it.span.clone()))
    })
    .collect();
  assert_stream_eq::<Bud<'inp, L>>(
    idx,
    "raw-lex-vs-next",
    COMMITTED,
    &raw_tokens,
    &straight.tokens,
  );

  // peek-heavy: fill the cache before every consume; the drain path re-serves cached
  // tokens and re-lexes past the window.
  tally.set_session(SessionCtx::Integration("peek-heavy"));
  let peek_heavy = observe::<L>(src, &tally, |ir| {
    let mut out = Vec::new();
    loop {
      if out.len() > budget {
        panic!("tokora conformance [input #{idx} integration/peek-heavy] exceeded budget");
      }
      let _ = ir.peek::<U3>().expect(NEVER_ERRS);
      match ir.next().expect(NEVER_ERRS) {
        Some(spanned) => {
          let (span, tok) = spanned.into_components();
          out.push(StreamItem::Token(tok, span));
        }
        None => break,
      }
    }
    out
  });
  assert_observed_eq::<Bud<'inp, L>>(idx, "peek-heavy", &straight, &peek_heavy);

  // save-early-restore-late: save at 0, consume a prefix, abandon it, then drain the
  // whole stream — which must re-lex the rewound prefix identically.
  //
  // EVERY restoring schedule saves at position 0, and the two arms are aligned by that rather
  // than by a shared rewind. The abandoned prefix's tokens are dropped by never being collected;
  // its errors are dropped by `ItemRecorder::rewind`, which truncates to the log length the save
  // captured — zero here, because nothing has been raised yet. A schedule that saved MID-stream
  // would keep the errors before its save and start its token vector empty, and the two arms
  // would no longer describe the same suffix; such a schedule owes the drain loop the same
  // rewind, and this is the note that says so.
  tally.set_session(SessionCtx::Integration("save-early-restore-late"));
  let save_early = observe::<L>(src, &tally, |ir| {
    let ckp = ir.save();
    for _ in 0..3 {
      if ir.next().expect(NEVER_ERRS).is_none() {
        break;
      }
    }
    ir.restore(ckp);
    drain_all::<Bud<'inp, L>>(ir, budget)
  });
  assert_observed_eq::<Bud<'inp, L>>(idx, "save-early-restore-late", &straight, &save_early);

  // drain-then-restore-across-cache: fill the cache, drain it and lex past it, then
  // restore to a save that predates the cache — the post-save cache is dropped and the
  // region re-lexes on demand.
  tally.set_session(SessionCtx::Integration("drain-then-restore-across-cache"));
  let across_cache = observe::<L>(src, &tally, |ir| {
    let ckp = ir.save();
    let _ = ir.peek::<U3>().expect(NEVER_ERRS);
    for _ in 0..4 {
      if ir.next().expect(NEVER_ERRS).is_none() {
        break;
      }
    }
    ir.restore(ckp);
    drain_all::<Bud<'inp, L>>(ir, budget)
  });
  assert_observed_eq::<Bud<'inp, L>>(
    idx,
    "drain-then-restore-across-cache",
    &straight,
    &across_cache,
  );

  // nested-savepoints: outer save, consume, inner save, consume, restore inner (LIFO),
  // consume, restore outer, drain. Exercises nested last-in-first-out restores.
  tally.set_session(SessionCtx::Integration("nested-savepoints"));
  let nested = observe::<L>(src, &tally, |ir| {
    let outer = ir.save();
    let _ = ir.next().expect(NEVER_ERRS);
    let inner = ir.save();
    let _ = ir.next().expect(NEVER_ERRS);
    ir.restore(inner);
    let _ = ir.next().expect(NEVER_ERRS);
    ir.restore(outer);
    drain_all::<Bud<'inp, L>>(ir, budget)
  });
  assert_observed_eq::<Bud<'inp, L>>(idx, "nested-savepoints", &straight, &nested);
}

/// Which arm of a committed stream a divergence was found on, in the two places the report names
/// it: the noun the verdict uses, and the position label the refusal is asked at.
///
/// The arm is carried rather than inferred because both arms hold the same [`StreamItem`] type —
/// each sequence is homogeneous, so the value cannot say which sequence it came from, and a
/// verdict that called a raised refusal a "committed token" would be describing the wrong half of
/// the layer's behavior.
#[derive(Clone, Copy)]
struct Arm {
  /// The stream's noun, as in "committed token stream diverges".
  noun: &'static str,
  /// What a position on this arm is called, so a `non-reflexive-payload` refusal names the arm
  /// the failed comparison was drawn from.
  at: &'static str,
}

/// The tokens `next()` handed back.
const COMMITTED: Arm = Arm {
  noun: "committed token",
  at: "position",
};

/// The lexer errors the input layer raised underneath the drain.
const RAISED: Arm = Arm {
  noun: "raised lexer-error",
  at: "error position",
};

/// Asserts two schedules observed the input layer identically — the same committed tokens and the
/// same raised lexer errors, both by value.
///
/// # The two arms are ONE verdict, and the ranking runs across them
///
/// As two `assert` calls in a fixed order, the second could not be reached until the first had
/// returned — so an inconclusive divergence on the committed arm would withhold a conclusive one
/// on the raised-error arm, the withholding defect one level above the position/count ordering
/// [`diverge`] repairs. Both arms carry the same tag and describe one schedule's one
/// observation of the layer; the header splits them into two sequences for a documented reason
/// about *where* an error sits, not because they are two laws. So [`Ranking`] composes here too,
/// over whole [`Divergence`]s rather than over components, and the committed arm is still run and
/// still reported first whenever it settles anything conclusively.
fn assert_observed_eq<'inp, L>(
  idx: usize,
  sched: &str,
  expected: &Observed<'inp, L>,
  got: &Observed<'inp, L>,
) where
  L: Lexer<'inp>,
  L::Token: PartialEq,
  <L::Token as Token<'inp>>::Error: PartialEq,
{
  let mut ranking = Ranking::new();
  for (arm, expected_arm, got_arm) in [
    (COMMITTED, &expected.tokens, &got.tokens),
    (RAISED, &expected.errors, &got.errors),
  ] {
    let found = diverge(
      expected_arm,
      got_arm,
      expected_arm.len() != got_arm.len(),
      |a, b| a.compare(b),
    );
    if let Some(((arm, e, g), divergence)) = ranking.settle((arm, expected_arm, got_arm), found) {
      report_stream_divergence::<L>(idx, sched, arm, e, g, &divergence);
    }
  }
  if let Some(((arm, e, g), divergence)) = ranking.refusal() {
    report_stream_divergence::<L>(idx, sched, arm, e, g, &divergence);
  }
}

/// Asserts one item stream matches another, with position context — the single-arm form, for the
/// raw-lex cross-check that has no second arm to be ranked against.
fn assert_stream_eq<'inp, L>(
  idx: usize,
  sched: &str,
  arm: Arm,
  expected: &[StreamItem<'inp, L>],
  got: &[StreamItem<'inp, L>],
) where
  L: Lexer<'inp>,
  L::Token: PartialEq,
  <L::Token as Token<'inp>>::Error: PartialEq,
{
  if let Some(divergence) = diverge(expected, got, expected.len() != got.len(), |a, b| {
    a.compare(b)
  }) {
    report_stream_divergence::<L>(idx, sched, arm, expected, got, &divergence);
  }
}

/// Reports one arm's [`Divergence`], with position context. Never returns.
///
/// The comparison behind it is [`StreamItem::compare`] — the same component-aware,
/// reflexivity-aware path the partial tier draws its verdicts from, and the reason this tier has
/// no comparison of its own. It replaced a local `(kind, span)` one, which was both a projection
/// of the item (#269 at this tier) and a second implementation of a rule that already existed:
/// the two could drift, and the older one already had, since it could not see the arm at all.
///
/// Reporting is separated from comparing because [`assert_observed_eq`] ranks the two arms
/// against each other before either of them may speak — see its own docs.
fn report_stream_divergence<'inp, L>(
  idx: usize,
  sched: &str,
  arm: Arm,
  expected: &[StreamItem<'inp, L>],
  got: &[StreamItem<'inp, L>],
  divergence: &Divergence,
) -> !
where
  L: Lexer<'inp>,
  L::Token: PartialEq,
  <L::Token as Token<'inp>>::Error: PartialEq,
{
  match divergence {
    Divergence::At(i, decided) => {
      let i = *i;
      // `Token::Kind` is bounded `Eq`, `Lexer::Span` is bounded `Ord` and the two payloads are
      // bounded only `PartialEq`, so a refusal here is drawn from whichever of those decided it —
      // exactly as it is at every other comparison this kit draws a verdict from. Guarding some
      // and not the rest is the defect relocated, and this one costs a call on a path already
      // panicking.
      let op = format!("integration/{sched}");
      let at = format!("{} {i}", arm.at);
      refuse_decided(
        idx,
        &op,
        &at,
        decided,
        &expected[i].describe(),
        &got[i].describe(),
      );
      panic!(
        "tokora conformance [input #{idx} integration/{sched}] {} {i}: {} stream diverges: expected {}, got {}",
        arm.at,
        arm.noun,
        expected[i].describe(),
        got[i].describe()
      );
    }
    Divergence::Count => panic!(
      "tokora conformance [input #{idx} integration/{sched}] {} stream length differs: straight-lex has {}, schedule has {}",
      arm.noun,
      expected.len(),
      got.len()
    ),
  }
}

#[cfg(test)]
mod tests;
