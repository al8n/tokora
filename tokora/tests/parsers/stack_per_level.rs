//! Today's `stack_per_level` over the next layer: the bytes of native stack that one level of a
//! recursive grammar takes, through a repetition, through a separated one and written out. The
//! figures are printed and not judged, but where [`per_level`] can stand behind none.

use core::cell::RefCell;

use crate::support::*;

thread_local! {
  /// One stack-pointer sample per nesting level, innermost last.
  static MARKS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

/// Records the address of a local of the CALLING frame, which is what makes the samples
/// measure the caller's stack position rather than this helper's.
fn mark(anchor: &u8) {
  MARKS.with(|m| m.borrow_mut().push(anchor as *const u8 as usize));
}

fn take_marks() -> Vec<usize> {
  MARKS.with(|m| core::mem::take(&mut *m.borrow_mut()))
}

/// This build's reason that the address of a local is **not** a position on a native stack, if it
/// has one — see [`crate::common::native_stack`], which both address-differencing probes now share.
///
/// The reading needs a native stack, and this file cannot tell a fake one from a real one on its
/// own: allocations handed out monotonically with a constant stride pass [`per_level`]'s ordering
/// check and its nonzero check alike, and the harness would then print allocation spacing as bytes
/// per nesting level. So the question is settled before the samples are read, and settled by the
/// **absence of a positive statement** rather than the absence of a signal: reading
/// `TOKORA_SANITIZER`, which nothing but `ci/sanitizer.sh` exports, would let a direct
/// `RUSTFLAGS=-Zsanitizer=address cargo test` print a fake stack's spacing as a frame size.
fn relocation_reason() -> Option<String> {
  crate::common::native_stack::measurement_refusal_here()
}

/// Says — on the process's **real** stderr — that no figure was produced and why.
fn announce_skipped(why: &str) {
  crate::common::native_stack::announce_skipped("stack_per_level", why);
}

/// The per-level cost, taken as the median of the consecutive differences so that one
/// irregular level (the outermost, the innermost) does not set the number.
///
/// # What this refuses to answer
///
/// Differencing two addresses is only a frame size on a **contiguous native stack**, and
/// nothing in the type system says the samples came from one. Each way they might not be is
/// rejected rather than reported, and the order of the checks is load-bearing:
///
/// - **The build relocates frames, or cannot be shown not to.** [`relocation_reason`] first,
///   before anything is read out of the samples, because a fake stack can produce samples that
///   pass every check below.
/// - **A delta is zero.** Every level here is a real recursive call, so a zero means the
///   samples are not measuring what the caller thinks. This is checked BEFORE direction: under a
///   strict `>` / `<`, a repeated address would fail the ordering check first and the zero-delta
///   assertion could not fire at all — a dedicated refusal path with no reachable input is not a
///   refusal path.
/// - **The addresses are not a chain at all.** Checked after, and non-strictly, so it rejects
///   exactly the shape the zero check does not: samples that go both ways. An interpreter that
///   gives each frame's locals its own virtual allocation produces addresses with no relation
///   to frame size; this catches the unordered case, and the refusal above catches the ordered
///   one.
///
/// [`usize::abs_diff`] rather than `saturating_sub` makes an upward-growing stack a *supported*
/// layout instead of a silent `0 B` for every level.
///
/// `per_level_with` takes the relocation reason as an argument so every refusal here has a
/// positive control in [`refusals`]; [`per_level`] is the same function against the real
/// environment.
fn per_level(marks: &[usize]) -> usize {
  per_level_with(relocation_reason(), marks)
}

fn per_level_with(relocated: Option<String>, marks: &[usize]) -> usize {
  assert!(
    relocated.is_none(),
    "refusing to read frame sizes out of these samples — {}",
    relocated.unwrap_or_default()
  );
  assert!(
    marks.len() >= 2,
    "need at least two levels to difference, got {}",
    marks.len()
  );

  let mut deltas: Vec<usize> = marks.windows(2).map(|w| w[0].abs_diff(w[1])).collect();
  assert!(
    deltas.iter().all(|&d| d != 0),
    "a nesting level cost zero bytes of stack, which no real call does; the samples are not a \
     frame chain: {marks:?}"
  );

  let descending = marks.windows(2).all(|w| w[0] >= w[1]);
  let ascending = marks.windows(2).all(|w| w[0] <= w[1]);
  assert!(
    descending || ascending,
    "stack samples are not monotone in one direction, so consecutive differences are not frame \
     sizes: {marks:?}"
  );

  deltas.sort_unstable();
  deltas[deltas.len() / 2]
}

// ── error type ────────────────────────────────────────────────────────────────

#[derive(Debug)]
struct NestError;

impl From<()> for NestError {
  fn from(_: ()) -> Self {
    NestError
  }
}

impl<'a, T, Kind: Clone, S, Lang: ?Sized> From<UnexpectedToken<'a, T, Kind, S, Lang>>
  for NestError
{
  fn from(_: UnexpectedToken<'a, T, Kind, S, Lang>) -> Self {
    NestError
  }
}

impl<S, Lang: ?Sized> From<FullContainer<S, Lang>> for NestError {
  fn from(_: FullContainer<S, Lang>) -> Self {
    NestError
  }
}

impl From<UnexpectedEot<usize, (), TokenKind>> for NestError {
  fn from(_: UnexpectedEot<usize, (), TokenKind>) -> Self {
    NestError
  }
}

impl<D, S, Lang: ?Sized> From<Unclosed<D, S, Lang>> for NestError {
  fn from(_: Unclosed<D, S, Lang>) -> Self {
    NestError
  }
}

impl<'a, Kind: Clone, O, At: Position, Lang: ?Sized> From<MissingSeparator<'a, Kind, O, At, Lang>>
  for NestError
{
  fn from(_: MissingSeparator<'a, Kind, O, At, Lang>) -> Self {
    NestError
  }
}

impl<'a, T, K: Clone, S, At: Edge, Lang: ?Sized> From<UnexpectedSeparator<'a, T, K, S, At, Lang>>
  for NestError
{
  fn from(_: UnexpectedSeparator<'a, T, K, S, At, Lang>) -> Self {
    NestError
  }
}

impl<O, Lang: ?Sized> From<MissingSyntax<O, Lang>> for NestError {
  fn from(_: MissingSyntax<O, Lang>) -> Self {
    NestError
  }
}

fn more_children<'inp, Ctx: AnyCx<'inp>>(
  peeked: &mut Ahead<'_, 'inp, Ctx>,
) -> PResult<'inp, Action, Ctx> {
  Ok(if peeked.next()? == Some(TokenKind::LBracket) {
    Action::Continue
  } else {
    Action::Stop
  })
}

/// `node := '[' node* ']'` as a repetition between brackets. Returns the nodes of the subtree.
fn combinator_node<'inp, Ctx: TestCx<'inp, NestError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, usize, Ctx> {
  let anchor = 0u8;
  mark(&anchor);

  let children: Vec<usize> = combinator_node::<Ctx>
    .repeated_while(more_children::<Ctx>)
    .delimited_by_brackets()
    .collect()
    .parse_input(inp)?;

  Ok(1 + children.iter().sum::<usize>())
}

/// `node := '[' node (',' node)* ']'` as a separated repetition. The documents have one child a
/// level, so the three doors are compared level for level.
fn separated_node<'inp, Ctx: TestCx<'inp, NestError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, usize, Ctx> {
  let anchor = 0u8;
  mark(&anchor);

  let children: Vec<usize> = separated_node::<Ctx>
    .separated_by_comma_while(more_children::<Ctx>)
    .delimited_by_brackets()
    .collect()
    .parse_input(inp)?;

  Ok(1 + children.iter().sum::<usize>())
}

/// The same grammar written out, entered behind the opening bracket.
fn hand_written_body<'inp, Ctx: TestCx<'inp, NestError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, usize, Ctx> {
  let anchor = 0u8;
  mark(&anchor);

  let mut nodes = 1;
  loop {
    match inp.next()? {
      None => return Err(NestError.into()),
      Some(tok) => match tok.into_data() {
        Token::RBracket => return Ok(nodes),
        Token::LBracket => nodes += hand_written_body(inp)?,
        _ => return Err(NestError.into()),
      },
    }
  }
}

fn hand_written_node<'inp, Ctx: TestCx<'inp, NestError>>(
  inp: &mut Input<'inp, Ctx>,
) -> PResult<'inp, usize, Ctx> {
  match inp.next()? {
    Some(tok) if matches!(tok.data(), Token::LBracket) => hand_written_body(inp),
    _ => Err(NestError.into()),
  }
}

// ── the measurement ───────────────────────────────────────────────────────────

/// `[[[…]]]`, `depth` deep, with a token behind it for the decision's look.
fn nested(depth: usize) -> String {
  "[".repeat(depth) + &"]".repeat(depth) + "+"
}

#[test]
#[cfg_attr(
  miri,
  ignore = "a stack-pointer probe needs a contiguous native stack; Miri models frame locals as \
            separate virtual allocations, so the deltas are allocation spacing rather than frame \
            sizes"
)]
fn per_nesting_level_stack_cost() {
  const DEPTH: usize = 12;
  let src = nested(DEPTH);

  take_marks();
  let nodes: usize = run::<NestError, _>(combinator_node, &src).expect("a well-formed document");
  let combinator_marks = take_marks();
  let separated: usize = run::<NestError, _>(separated_node, &src).expect("a well-formed document");
  let separated_marks = take_marks();
  let hand: usize = run::<NestError, _>(hand_written_node, &src).expect("a well-formed document");
  let hand_marks = take_marks();

  assert_eq!((nodes, separated, hand), (DEPTH, DEPTH, DEPTH));
  assert_eq!(
    (
      combinator_marks.len(),
      separated_marks.len(),
      hand_marks.len()
    ),
    (DEPTH, DEPTH, DEPTH)
  );

  if let Some(why) = relocation_reason() {
    announce_skipped(&why);
    return;
  }

  let combinator_cost = per_level(&combinator_marks);
  let separated_cost = per_level(&separated_marks);
  let hand_cost = per_level(&hand_marks);
  println!(
    "per nesting level: combinator {combinator_cost} B, separated {separated_cost} B, \
     hand-written {hand_cost} B, ratios {:.1}x / {:.1}x",
    combinator_cost as f64 / hand_cost.max(1) as f64,
    separated_cost as f64 / hand_cost.max(1) as f64
  );
}

/// As deep as the default lets a grammar go, a parse on a thread of 2 MiB stops and does not run
/// out of stack.
#[test]
fn the_default_levels_are_refused_within_a_2mib_thread() {
  fn deep<'inp, Ctx: TestCx<'inp, NestError>>(
    inp: &mut Input<'inp, Ctx>,
  ) -> PResult<'inp, usize, Ctx> {
    inp.descend(deep)
  }
  std::thread::Builder::new()
    .stack_size(2 * 1024 * 1024)
    .spawn(|| {
      let mut inp = Input::<Cx<'_, NestError>>::new("", Fatal);
      let levels = inp.limits().levels;
      let out = deep(&mut inp);
      assert!(
        matches!(&out, Err(Failure::Halt(halt @ Halt::Depth { .. })) if halt.limit() == u32::try_from(levels).ok()),
        "{out:?}"
      );
    })
    .expect("a thread")
    .join()
    .expect("a stop, not an overflow");
}

/// A positive control for every way [`per_level_with`] refuses, plus the two layouts it is
/// supposed to accept.
///
/// Without these the refusals are unfalsifiable: differencing with `saturating_sub` prints `0 B`
/// for every layout it does not model, and an assertion no input can reach is no assertion.
mod refusals {
  use super::per_level_with;
  use crate::common::native_stack::{
    ANNOUNCE, FrameReuseArm, OPT_IN, StackEvidence, announce_arm, asan_fake_stack_enabled,
    asan_fake_stack_enabled_from, fake_stack_default, fake_stack_default_for, frame_reuse_arm,
    frames_reused, instrumentation_refusal, measurement_refusal, with_evidence_here,
  };

  /// Innermost frame at the lowest address — the common layout.
  #[test]
  fn accepts_descending() {
    assert_eq!(per_level_with(None, &[9000, 8000, 7000, 6000]), 1000);
  }

  /// An upward-growing stack is SUPPORTED, not merely detected: the same magnitude comes back.
  #[test]
  fn accepts_ascending() {
    assert_eq!(per_level_with(None, &[6000, 7000, 8000, 9000]), 1000);
  }

  /// Irregular levels do not set the number; the median does.
  #[test]
  fn median_ignores_one_irregular_level() {
    assert_eq!(per_level_with(None, &[9000, 8000, 7000, 500]), 1000);
  }

  #[test]
  #[should_panic(expected = "need at least two levels to difference, got 1")]
  fn refuses_undersized() {
    per_level_with(None, &[9000]);
  }

  /// The check that could not fire before the reorder: strict monotonicity rejected a repeated
  /// address first, so the zero-delta refusal had no reachable input.
  #[test]
  #[should_panic(expected = "cost zero bytes of stack")]
  fn refuses_zero_delta() {
    per_level_with(None, &[9000, 8000, 8000, 7000]);
  }

  /// …including when the repeat is the only pair, which is the shape a probe that samples one
  /// frame twice produces.
  #[test]
  #[should_panic(expected = "cost zero bytes of stack")]
  fn refuses_all_zero_deltas() {
    per_level_with(None, &[9000, 9000, 9000]);
  }

  #[test]
  #[should_panic(expected = "not monotone in one direction")]
  fn refuses_reversed() {
    per_level_with(None, &[9000, 8000, 8500, 7000]);
  }

  #[test]
  #[should_panic(expected = "refusing to read frame sizes out of these samples")]
  fn refuses_relocated_frames() {
    // Samples that would otherwise pass every check — a fake stack can look exactly like this.
    per_level_with(
      measurement_refusal(StackEvidence {
        compiler_sanitizers: Some("address"),
        ..StackEvidence::native()
      }),
      &[9000, 8000, 7000, 6000],
    );
  }

  /// Each detector, one at a time, against an otherwise all-clear build.
  ///
  /// `StackEvidence::native()` is the all-clear, so every case below differs from a measurable
  /// build in exactly one field and the assertion names which one.
  #[test]
  fn every_detector_refuses_on_its_own() {
    let cases: [(&str, StackEvidence<'_>); 5] = [
      (
        "miri",
        StackEvidence {
          miri: true,
          ..StackEvidence::native()
        },
      ),
      (
        "the compiler reports sanitize=address",
        StackEvidence {
          compiler_sanitizers: Some("address"),
          ..StackEvidence::native()
        },
      ),
      (
        "the compiler would not report a cfg list",
        StackEvidence {
          build_flags_opaque: true,
          ..StackEvidence::native()
        },
      ),
      (
        "TOKORA_SANITIZER=thread",
        StackEvidence {
          announced_sanitizer: Some("thread"),
          ..StackEvidence::native()
        },
      ),
      (
        "frames are not reused",
        StackEvidence {
          frames_reused: false,
          ..StackEvidence::native()
        },
      ),
    ];
    for (what, e) in cases {
      assert!(
        instrumentation_refusal(e).is_some(),
        "{what} did not refuse an assertion"
      );
      assert!(
        measurement_refusal(e).is_some(),
        "{what} did not refuse a measurement"
      );
    }
    assert!(instrumentation_refusal(StackEvidence::native()).is_none());
    assert!(measurement_refusal(StackEvidence::native()).is_none());
  }

  /// **The affirmation, as a control.** An unset affirmation refuses even when nothing was
  /// detected — the case a direct `RUSTFLAGS=-Zsanitizer=address cargo test` would otherwise take
  /// straight to a printed number, because the compiler sets no signal the probe could read.
  #[test]
  fn an_unaffirmed_build_takes_no_measurement() {
    let unaffirmed = StackEvidence {
      affirmed_native: false,
      ..StackEvidence::native()
    };
    let why = measurement_refusal(unaffirmed).expect("an unaffirmed build must not be measured");
    assert!(
      why.contains(OPT_IN),
      "the refusal must name {OPT_IN}: {why}"
    );
    // …and it refuses ONLY a measurement. An assertion that would fail loudly under a sanitizer
    // must not be skipped merely because nobody set a variable.
    assert!(instrumentation_refusal(unaffirmed).is_none());
  }

  /// The affirmation is not an override: a detected sanitizer still refuses, and the refusal names
  /// the sanitizer rather than the missing variable.
  #[test]
  fn affirming_a_native_build_cannot_overrule_a_detected_sanitizer() {
    let e = StackEvidence {
      compiler_sanitizers: Some("address"),
      affirmed_native: true,
      ..StackEvidence::native()
    };
    let why = measurement_refusal(e).expect("an affirmed sanitizer build must not be measured");
    assert!(why.contains("sanitize=address"), "{why}");
    assert!(!why.contains(OPT_IN), "{why}");
  }

  /// Empty is not a sanitizer, and neither is unset: `ci/sanitizer.sh` exports a name for every
  /// leg it runs, so an empty value is a variable someone cleared rather than a leg.
  #[test]
  fn an_empty_announcement_is_not_a_sanitizer() {
    for value in [None, Some("")] {
      let e = StackEvidence {
        announced_sanitizer: value,
        ..StackEvidence::native()
      };
      assert!(
        instrumentation_refusal(e).is_none(),
        "{value:?} was read as a sanitizer"
      );
    }
  }

  /// The one detector that observes rather than asks, run against this process.
  ///
  /// # Three builds, three different things to assert
  ///
  /// [`frames_reused`] observes **relocation**, and relocation is not instrumentation. Asserting
  /// `frames_reused() == !instrumented`, with `instrumented` true for any reported or announced
  /// sanitizer, is a contradiction in two of the configurations CI actually runs:
  ///
  /// * **ThreadSanitizer** — in the matrix, next to `address` — instruments memory accesses and
  ///   leaves frames exactly where they were, so sequential calls reuse one frame and the old
  ///   assertion failed while detection and refusal were both working.
  /// * **ASan with the fake stack off**, which has to be *asked for* on Linux:
  ///   `ci/sanitizer.sh` exports `ASAN_OPTIONS` without `detect_stack_use_after_return`, and
  ///   compiler-rt defaults that flag to on for non-Android Linux — see
  ///   [`fake_stack_default`]. So the leg the sanitizer matrix actually runs relocates, and the
  ///   contradiction applies to the `address` leg only once the runtime is explicitly told not to.
  ///
  /// So the arm is chosen by [`frame_reuse_arm`], which asks the two questions that decide
  /// relocation — Miri, or ASan *with* the fake stack switched on — rather than the question that
  /// decides instrumentation:
  ///
  /// | [`FrameReuseArm`] | this build | what is asserted |
  /// |---|---|---|
  /// | `Relocating` | Miri, ASan + fake stack | the detector **fires**: frames are not reused |
  /// | `Declared` | TSan, ASan with the fake stack off | the refusal **stands without the observation**: both strictness levels still refuse with `frames_reused` forced true |
  /// | `Native` | nothing detected | the detector is **quiet**: frames are reused, so it does not refuse every native run |
  ///
  /// The middle arm asserts nothing about [`frames_reused`] in either direction. That is
  /// deliberate: what must hold under a non-relocating sanitizer is that the *declared*
  /// instrumentation carries the refusal on its own, and an ASan runtime that changed its
  /// fake-stack default would then move this build between the first two arms without inventing a
  /// failure. Nor does the first arm require a declaration — a build that relocates is exactly the
  /// build whose instrumentation may have arrived by a route `build.rs` cannot see, which is the
  /// case the observation exists for.
  ///
  /// # Which arm ran is reported, because a silent arm is how this went wrong
  ///
  /// An arm that ignores the observation is the right thing to assert and the wrong thing to
  /// reach by accident: while the fake-stack default was read as off, every CI `address` run took
  /// the middle arm on a build whose frames were in fact relocating, and passed without ever
  /// putting [`frames_reused`] to the question. Nothing in a green log distinguished that from
  /// the arm being exercised. So the arm is announced on the real stderr **before** any assertion
  /// can end the test, and `ci/sanitizer.sh` runs the `address` leg twice — fake stack off, then
  /// on — and fails the cell unless the two land in different arms.
  #[test]
  fn the_frame_reuse_detector_agrees_with_this_build() {
    let reused = frames_reused();
    let arm = frame_reuse_arm();
    // Before the assertions, so a failing leg still says which arm it was in.
    announce_arm("stack_per_level", arm);

    // Read from the raw source rather than through the gathered evidence, so the middle arm's
    // assertion covers the wiring from `build.rs` to the decision and not just the decision.
    let compiler_says = option_env!("TOKORA_BUILD_SANITIZERS");

    match arm {
      FrameReuseArm::Relocating => assert!(
        !reused,
        "this build relocates frames — Miri, or ASan with the fake stack on — and the detector did \
         not see it"
      ),

      // TSan, or ASan with the fake stack off. `frames_reused()` is right to report *reused*
      // here, so the property that has to hold is the other one: the build is refused anyway. The
      // observation is set aside for the question, which is what makes the answer a statement
      // about the declaration alone.
      FrameReuseArm::Declared => {
        let why = with_evidence_here(|e| {
          instrumentation_refusal(StackEvidence {
            frames_reused: true,
            ..e
          })
        })
        .expect(
          "a declared sanitizer build was not refused once the frame observation was set aside — \
           `pratt_limit_unit_sink`'s address witness runs on exactly this decision, and under a \
           sanitizer that does not relocate it would run against redzoned frames",
        );
        if let Some(list) = compiler_says {
          assert!(
            why.contains(&format!("sanitize={list}")),
            "the compiler reported sanitize={list} for this build and the refusal does not say \
             so: {why}"
          );
        }
      }

      FrameReuseArm::Native => assert!(
        reused,
        "nothing declares this build instrumented, yet frames are not reused — either the detector \
         refuses every native run, which is a refusal nobody would keep, or instrumentation reached \
         this process by a route build.rs cannot see"
      ),
    }
  }

  /// The arm is what the announcement says it is, and the two disagreeing is not possible.
  ///
  /// `ci/sanitizer.sh` reads the arm off a printed line; if the printed name and the branch could
  /// come apart, that gate would be pinning a label. They cannot — both come from one
  /// [`frame_reuse_arm`] call — and this pins the third leg of the triangle: that the arm agrees
  /// with the raw declaration sources it is derived from.
  #[test]
  fn the_announced_arm_is_the_arm_this_build_is_in() {
    let arm = frame_reuse_arm();
    let declared = option_env!("TOKORA_BUILD_SANITIZERS").is_some()
      || option_env!("TOKORA_BUILD_FLAGS_OPAQUE").is_some()
      || std::env::var(ANNOUNCE).is_ok_and(|v| !v.is_empty());

    match arm {
      // Miri relocates without any declaration at all, which is why this one is not `declared`.
      FrameReuseArm::Relocating => assert!(cfg!(miri) || declared, "{arm:?}"),
      FrameReuseArm::Declared => assert!(declared, "{arm:?} on a build nothing declares"),
      FrameReuseArm::Native => assert!(!declared, "{arm:?} on a build something declares"),
    }
    // Every row, not the one this host is in. Asking only about `arm` pins whichever name the
    // machine running the test happens to reach and leaves the other two free to be retargeted —
    // and the two the CI gates match on are exactly the two an ordinary host never reaches.
    let names: [(FrameReuseArm, &str); 3] = [
      (FrameReuseArm::Relocating, "relocating"),
      (FrameReuseArm::Declared, "declared"),
      (FrameReuseArm::Native, "native"),
    ];
    for (each, name) in names {
      assert_eq!(
        each.as_str(),
        name,
        "ci/sanitizer.sh and ci/stack_probe.sh match on these names"
      );
    }
  }

  /// [`asan_fake_stack_enabled_from`] against the strings it has to read, including the one
  /// `ci/sanitizer.sh` actually exports.
  ///
  /// The live wiring is exercised by the arm chosen above; this pins the parse, which is what
  /// decides which arm that is.
  ///
  /// # Every row is run against **both** platform defaults
  ///
  /// The previous table asked only what an unspecified flag means with the default hardcoded to
  /// off, so it agreed with a lookup that answered "off" for a Linux run where the fake stack was
  /// on. A row is only about the parse if it says what the parse does to a default it did not
  /// choose: the `default` column is what compiler-rt would start from, and the rows where the
  /// options do not mention the flag have to return it unchanged.
  #[test]
  fn the_fake_stack_flag_is_read_the_way_the_sanitizer_reads_it() {
    // (compiler-rt's default for the platform, ASAN_OPTIONS, the fake stack is on)
    let cases: [(bool, Option<&str>, bool); 20] = [
      // Unspecified in every spelling of unspecified: the default survives, both ways.
      (false, None, false),
      (true, None, true),
      (false, Some(""), false),
      (true, Some(""), true),
      // What `ci/sanitizer.sh` exports. It does not mention the flag, so on Linux the `address`
      // leg DOES relocate — the row this table used to get wrong.
      (false, Some("detect_odr_violation=0 detect_leaks=0"), false),
      (true, Some("detect_odr_violation=0 detect_leaks=0"), true),
      // An explicit setting overrides the default in both directions.
      (false, Some("detect_stack_use_after_return=1"), true),
      (true, Some("detect_stack_use_after_return=0"), false),
      (false, Some("detect_stack_use_after_return=true"), true),
      (true, Some("detect_stack_use_after_return=false"), false),
      (false, Some("detect_stack_use_after_return=yes"), true),
      (true, Some("detect_stack_use_after_return=no"), false),
      // Every separator the sanitizer's parser accepts.
      (
        false,
        Some("detect_leaks=0:detect_stack_use_after_return=1"),
        true,
      ),
      (
        false,
        Some("detect_stack_use_after_return=1,detect_leaks=0"),
        true,
      ),
      (
        false,
        Some("detect_leaks=0\ndetect_stack_use_after_return=1"),
        true,
      ),
      // A repeated flag takes its LAST value, as the sanitizer's own parser does.
      (
        false,
        Some("detect_stack_use_after_return=1 detect_stack_use_after_return=0"),
        false,
      ),
      (
        true,
        Some("detect_stack_use_after_return=0 detect_stack_use_after_return=1"),
        true,
      ),
      // Not a prefix match: this is a different flag name, so the default stands.
      (false, Some("detect_stack_use_after_return_2=1"), false),
      // `FlagHandler<bool>::Parse` is a case-sensitive compare against `1`/`true`/`yes` and
      // `0`/`false`/`no`; `True` is none of them, so the runtime reports `Invalid value for bool
      // option` and aborts rather than reading it as true. Watched, along with `TRUE`, `False`,
      // `bogus` and the empty value. Nothing is written, so the default stands here too.
      (true, Some("detect_stack_use_after_return=True"), true),
      (false, Some("detect_stack_use_after_return=TRUE"), false),
    ];
    for (default, options, expected) in cases {
      assert_eq!(
        asan_fake_stack_enabled_from(default, options),
        expected,
        "default={default}, ASAN_OPTIONS={options:?}"
      );
    }
  }

  /// **The fix, as a control.** An unspecified flag means the platform's default, and the platform
  /// default is compiler-rt's.
  ///
  /// [`asan_fake_stack_enabled`] returning a hardcoded `false` for an absent `ASAN_OPTIONS` is the
  /// defect this replaces: right on this repository's development host, wrong on the Linux runner
  /// the sanitizer matrix uses — so three configurations could be verified by hand, pre and post,
  /// and still leave CI classifying a relocating build as a stationary one.
  ///
  /// # The row that matters is one this host cannot be
  ///
  /// Every platform is asked, not only the one running the test. `compiler-rt/lib/asan/`
  /// `asan_flags.inc` declares the flag with the default `SANITIZER_LINUX && !SANITIZER_ANDROID`,
  /// and Rust splits Android out of `target_os`, so the table is `linux` and nothing else. Asking
  /// only about the host would make the correction and the defect indistinguishable from macOS,
  /// where both answer `false`.
  #[test]
  fn an_unspecified_flag_means_the_platform_default() {
    let table: [(&str, bool); 8] = [
      // The one the whole defect is about, and the one this host cannot evaluate for itself.
      ("linux", true),
      // `SANITIZER_ANDROID` is carved back out. Rust spells it as its own `target_os`, and the
      // sanitizer matrix's `cross` neighbours build for it.
      ("android", false),
      ("macos", false),
      ("ios", false),
      ("windows", false),
      ("freebsd", false),
      ("netbsd", false),
      ("fuchsia", false),
    ];
    for (target_os, on) in table {
      assert_eq!(
        fake_stack_default_for(target_os),
        on,
        "compiler-rt's default for target_os = {target_os:?}"
      );
    }

    assert_eq!(
      fake_stack_default(),
      fake_stack_default_for(std::env::consts::OS),
      "this build's answer must come from the table, not from a second opinion"
    );
    assert_eq!(
      asan_fake_stack_enabled(None),
      fake_stack_default(),
      "an absent ASAN_OPTIONS must mean compiler-rt's default, not `false`"
    );
    assert_eq!(
      asan_fake_stack_enabled(Some("detect_odr_violation=0 detect_leaks=0")),
      fake_stack_default(),
      "`ci/sanitizer.sh`'s own options do not mention the flag, so they do not turn it off"
    );
  }
}
