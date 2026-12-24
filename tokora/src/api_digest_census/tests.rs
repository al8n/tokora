use super::*;

/// The tree, read once per test.
fn tree() -> (Vec<(String, String)>, BTreeMap<String, Vec<String>>) {
  let files = source_files();
  let traits = declared_traits(&files);
  (files, traits)
}

/// Runs the census over `files` and returns the refusal it must raise.
fn red(files: &[(String, String)], traits: &BTreeMap<String, Vec<String>>) -> String {
  red_against(files, traits, PENDING)
}

/// [`red`], with a list of the digests the census does not check.
fn red_against(
  files: &[(String, String)],
  traits: &BTreeMap<String, Vec<String>>,
  pending: &[(&str, &str)],
) -> String {
  let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
    census_against(files, traits, pending)
  }));
  let payload = caught.expect_err("the census must red on this tree");
  payload
    .downcast_ref::<String>()
    .cloned()
    .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_string()))
    .expect("a census refusal carries its message")
}

/// Rewrites `file`'s text, refusing a patch that does not apply: a plant that changed nothing
/// would red for the wrong reason, or pass for one.
fn patch(files: &[(String, String)], file: &str, from: &str, to: &str) -> Vec<(String, String)> {
  let mut out = files.to_vec();
  let entry = out
    .iter_mut()
    .find(|(name, _)| name == file)
    .unwrap_or_else(|| panic!("no `{file}` in the tree"));
  assert_eq!(
    entry.1.matches(from).count(),
    1,
    "the plant must have exactly one site in `{file}`:\n  {from}"
  );
  entry.1 = entry.1.replace(from, to);
  out
}

/// API_DIGEST_CENSUS — the shipped chapters' annotated digests quote the items they name.
///
/// The two counts are the check on the check. A filtered run that matches nothing exits `ok`, and
/// so does a census whose readers found no digest at all; pinning both numbers means a run that
/// covered less than it claims reds instead of passing quietly.
#[test]
#[cfg_attr(
  miri,
  ignore = "not a Miri subject: no UB for Miri to find; see the module doc"
)]
fn the_guide_digests_agree_with_the_items_they_quote() {
  let (files, traits) = tree();
  let (checked, discovered) = census(&files, &traits);
  assert_eq!(
    checked, 17,
    "the census checks seventeen annotated digests: `Lexer` and `Emitter` in two chapters each, and \
     `Context`, `ParseInput`, `PrattHandler`, `PrattPower`, `PrattToken`, `Syntax`, `AstNode`, \
     `Span`, `ErrorNode`, `Language`, `Delimiter`, `Source` and `Slice`. Update the count in the same commit as the annotation \
     that moved it."
  );
  assert_eq!(
    discovered, 15,
    "structural discovery finds 15 fences that re-declare a `pub trait` and are compiled by \
     nothing, and each is annotated. The other two annotated digests quote members without their \
     header (`Lexer` in `arch_parsing_engine.md`, `PrattHandler` in `ref_pratt.md`), which no \
     structural rule can attribute. A change to this number is a digest arriving or leaving."
  );
}

/// API_DIGEST_CENSUS — the census reds on each drift the parent branch fixed by hand.
///
/// Every plant is a **historical** defect, reverted in place, one error at a time. A synthetic
/// mutation proves the mutation; these prove the census would have caught what the tree actually
/// shipped. The control on the control is the first line: the unmutated tree passes, so a red
/// below is the plant and not the harness.
#[test]
#[cfg_attr(
  miri,
  ignore = "not a Miri subject: no UB for Miri to find; see the module doc"
)]
fn the_census_reds_on_the_drift_it_claims() {
  let (files, traits) = tree();
  census(&files, &traits);

  // ── A return type that hardcodes the offset of a text. ────────────────────────────────────
  let planted = patch(
    &files,
    "guide/arch_parsing_engine.md",
    ") -> Scan<KindOf<'inp, Self>, Self::Offset>;",
    ") -> Scan<KindOf<'inp, Self>, usize>;",
  );
  let message = red(&planted, &traits);
  assert!(
    message.contains("guide/arch_parsing_engine.md:")
      && message.contains("`Lexer::scan` returns `Scan<KindOf<'inp, Self>, Self::Offset>`")
      && message.contains("the digest writes `Scan<KindOf<'inp, Self>, usize>`"),
    "the return-type arm must name the chapter, the member and both spellings:\n{message}"
  );

  // The same error in the other chapter, which is where a reader building a lexer meets it.
  let planted = patch(
    &files,
    "guide/recipe_custom_lexer.md",
    ") -> Scan<KindOf<'inp, Self>, Self::Offset>;",
    ") -> Scan<KindOf<'inp, Self>, usize>;",
  );
  let message = red(&planted, &traits);
  assert!(
    message.contains("guide/recipe_custom_lexer.md:") && message.contains("`Lexer::scan` returns"),
    "the return-type arm must fire in the recipe chapter too:\n{message}"
  );

  // ── A body in a list of trait signatures asserts a default. ──────────────────────────────
  let planted = patch(
    &files,
    "guide/arch_parsing_engine.md",
    "fn token(kind: KindOf<'inp, Self>, text: SliceOf<'inp, Self>) -> Self::Token;",
    "fn token(kind: KindOf<'inp, Self>, text: SliceOf<'inp, Self>) -> Self::Token { … }",
  );
  let message = red(&planted, &traits);
  assert!(
    message.contains("guide/arch_parsing_engine.md:")
      && message.contains("`Lexer::token` with a body, which asserts it is defaulted")
      && message.contains("declares it **required**"),
    "the defaultedness arm must say which half is wrong, on its own:\n{message}"
  );

  // And both halves at once, both reported.
  let planted = patch(
    &files,
    "guide/recipe_custom_lexer.md",
    "fn token(kind: KindOf<'inp, Self>, text: SliceOf<'inp, Self>) -> Self::Token;",
    "fn token(kind: KindOf<'inp, Self>, text: SliceOf<'inp, Self>) -> Token { … }",
  );
  let message = red(&planted, &traits);
  assert!(
    message.contains("2 finding(s)")
      && message.contains("asserts it is defaulted")
      && message.contains("the digest writes `Token`"),
    "a line with two errors must be reported as two:\n{message}"
  );

  // ── `Syntax`'s associated-type bounds, dropped. ───────────────────────────────────────────
  for member in ["COMPONENTS", "REQUIRED"] {
    let real = if member == "COMPONENTS" {
      (
        "type COMPONENTS: ArraySize + Debug + Eq + Hash;   // type-level count (typenum, via hybrid-arraydeque)",
        "type COMPONENTS: ArraySize;   // type-level count (typenum, via hybrid-arraydeque)",
      )
    } else {
      (
        "type REQUIRED:   ArraySize + Debug + Eq + Hash;   // type-level count of the required subset",
        "type REQUIRED:   ArraySize;   // type-level count of the required subset",
      )
    };
    let planted = patch(&files, "guide/ref_types_syntax.md", real.0, real.1);
    let message = red(&planted, &traits);
    assert!(
      message.contains("guide/ref_types_syntax.md:")
        && message.contains(&format!("bounds `Syntax::{member}`"))
        && message.contains("\"Debug\"")
        && message.contains("\"Eq\"")
        && message.contains("\"Hash\""),
      "the bound arm must name the chapter, the member and every bound dropped:\n{message}"
    );
  }

  // ── The completeness half. ────────────────────────────────────────────────────────────────
  //
  // `arch_atomic_emitter.md` names all the members of `Emitter`; drop one and the census must say
  // which, because a digest that reads as the whole surface is the one a reader trusts to be
  // whole.
  let planted = patch(
    &files,
    "guide/arch_atomic_emitter.md",
    "    fn bind(&mut self, src: &'inp L::Source) { … }\n",
    "",
  );
  let message = red(&planted, &traits);
  assert!(
    message.contains("guide/arch_atomic_emitter.md:")
      && message.contains("says it is complete and does not name [\"bind\"]"),
    "the completeness arm must name the member the digest dropped:\n{message}"
  );

  // ── A digest of `next` says so. ───────────────────────────────────────────────────────────
  //
  // Without its hint a digest is read against the trait of the same name outside `next/`.
  let planted = patch(
    &files,
    "guide/recipe_custom_lexer.md",
    "<!-- api-digest: Lexer @ next/lexer/mod.rs; complete -->",
    "<!-- api-digest: Lexer; complete -->",
  );
  let message = red(&planted, &traits);
  assert!(
    message.contains("guide/recipe_custom_lexer.md:")
      && message.contains("names `scan`, which `trait Lexer`")
      && message.contains("does not declare"),
    "a digest of `next` without its hint must be read against the other trait:\n{message}"
  );

  // And a hint that points nowhere pins nothing.
  let planted = patch(
    &files,
    "guide/recipe_custom_lexer.md",
    "<!-- api-digest: Lexer @ next/lexer/mod.rs; complete -->",
    "<!-- api-digest: Lexer @ next/lexer/gone.rs; complete -->",
  );
  let message = red(&planted, &traits);
  assert!(
    message.contains("no `trait Lexer` in `src/` under `next/lexer/gone.rs`"),
    "a hint that points nowhere must refuse:\n{message}"
  );

  // ── And the refusals, which are what make it a gate rather than a survey. ──────────────────

  // A digest the census cannot parse is refused, never skipped.
  let planted = patch(
    &files,
    "guide/recipe_custom_lexer.md",
    "fn token(kind: KindOf<'inp, Self>, text: SliceOf<'inp, Self>) -> Self::Token;",
    "fn token(kind: KindOf<'inp, Self>, text)",
  );
  let message = red(&planted, &traits);
  assert!(
    message.contains("annotated but will not parse as Rust"),
    "an unparseable digest must refuse:\n{message}"
  );

  // A member with no declaration behind it.
  let planted = patch(
    &files,
    "guide/recipe_custom_lexer.md",
    "    // The user's span.\n",
    "    fn rewind_to(&mut self, n: usize);\n    // The user's span.\n",
  );
  let message = red(&planted, &traits);
  assert!(
    message.contains("names `rewind_to`, which `trait Lexer`")
      && message.contains("does not declare"),
    "a member the trait does not declare must red:\n{message}"
  );

  // An alias that fires nowhere: a shorthand nothing uses is a claim about absent text.
  let planted = patch(
    &files,
    "guide/recipe_custom_lexer.md",
    "<!-- api-digest: Lexer @ next/lexer/mod.rs; complete -->",
    "<!-- api-digest: Lexer @ next/lexer/mod.rs; complete; alias NotWritten = usize -->",
  );
  let message = red(&planted, &traits);
  assert!(
    message.contains("the digest never writes `NotWritten`"),
    "a dead alias must refuse:\n{message}"
  );

  // A clause the grammar does not have is refused rather than read as no opinion.
  let planted = patch(
    &files,
    "guide/ref_types_syntax.md",
    "<!-- api-digest: Syntax; complete -->",
    "<!-- api-digest: Syntax; complete; roughly -->",
  );
  let message = red(&planted, &traits);
  assert!(
    message.contains("`roughly` is not a clause this census has"),
    "an unknown clause must refuse:\n{message}"
  );

  // A digest that arrives with no annotation and no `PENDING` entry: of a trait that only
  // `next/` declares.
  let planted = patch(
    &files,
    "guide/ref_types_syntax.md",
    "```text\ntrait Language: Sized",
    "```text\ntrait Memory {\n}\ntrait Language: Sized",
  );
  let message = red(&planted, &traits);
  assert!(
    message.contains("re-declare a public trait in a fence nothing compiles")
      && message.contains("Memory"),
    "an unannotated digest must red rather than be quietly uncovered:\n{message}"
  );

  // A `PENDING` entry matching nothing hides the next digest that would have matched it.
  let message = red_against(&files, &traits, &[("guide/ref_pratt.md", "__Gone")]);
  assert!(
    message.contains("are listed in `PENDING` and no such digest was found")
      && message.contains("__Gone"),
    "a stale pending entry must red:\n{message}"
  );

  // A trait with members a macro writes: the census compares the members a digest names, and
  // refuses a digest that claims to name all of them.
  let planted = patch(
    &files,
    "guide/arch_parsing_engine.md",
    "fn parse_input(&mut self,",
    "fn parse_input(&self,",
  );
  let message = red(&planted, &traits);
  assert!(
    message.contains("guide/arch_parsing_engine.md:")
      && message.contains("`ParseInput::parse_input` takes `&mut self`"),
    "a digest of a trait with macro-written members is still read:\n{message}"
  );
  let planted = patch(
    &files,
    "guide/arch_parsing_engine.md",
    "<!-- api-digest: ParseInput @ next/parse/mod.rs -->",
    "<!-- api-digest: ParseInput @ next/parse/mod.rs; complete -->",
  );
  let message = red(&planted, &traits);
  assert!(
    message.contains("a macro invocation"),
    "a complete digest of such a trait cannot be checked, and is refused:\n{message}"
  );

  // The handler's excerpt has no header: its annotation alone attributes it.
  let planted = patch(
    &files,
    "guide/ref_pratt.md",
    "fn on_operand(",
    "fn on_atom(",
  );
  let message = red(&planted, &traits);
  assert!(
    message.contains("names `on_atom`, which `trait PrattHandler`")
      && message.contains("does not name [\"on_operand\"]"),
    "a renamed member must red both ways:\n{message}"
  );

  // An annotated fence the compiler builds: the doctest would gate a shadow copy, and the
  // annotation would read as protection nothing provides.
  let planted = patch(
    &files,
    "guide/ref_types_syntax.md",
    "<!-- api-digest: Syntax; complete -->\n```text",
    "<!-- api-digest: Syntax; complete -->\n```rust",
  );
  let message = red(&planted, &traits);
  assert!(
    message.contains("this fence is annotated and the compiler builds it"),
    "an annotated compiled fence must refuse:\n{message}"
  );
}

/// API_DIGEST_CENSUS — the negative control: the census is indifferent to how a digest is
/// *written*, and reds only on what it *says*.
///
/// A check that fights the house style makes the documentation worse, so each rewrite below
/// changes the text without changing the claim, and every one must stay green. A plant that reds
/// for the wrong reason is worse than no plant; these are what tell the two apart.
#[test]
#[cfg_attr(
  miri,
  ignore = "not a Miri subject: no UB for Miri to find; see the module doc"
)]
fn the_census_is_green_on_a_digest_rewritten_without_changing_its_meaning() {
  let (files, traits) = tree();

  // Re-aligned: the column padding the chapter uses to make a signature list scannable.
  let rewrapped = patch(
    &files,
    "guide/recipe_custom_lexer.md",
    "    type Scratch: Default;                        // what may be lost without changing an answer",
    "    type Scratch: Default; // what may be lost without changing an answer",
  );
  census(&rewrapped, &traits);

  // A comment added to a line that had none, and one taken away.
  let recommented = patch(
    &files,
    "guide/recipe_custom_lexer.md",
    "-> Self::Span { … }",
    "-> Self::Span { … } // the one with a body",
  );
  census(&recommented, &traits);
  let uncommented = patch(
    &files,
    "guide/recipe_custom_lexer.md",
    "    // The token of a scan that left none aside.\n",
    "\n",
  );
  census(&uncommented, &traits);

  // Reordered: the census does not read declaration order, because prose order should serve the
  // reader.
  let reordered = patch(
    &files,
    "guide/arch_atomic_emitter.md",
    "    fn mark(&mut self) -> Self::Mark;\n    fn rewind(&mut self, to: &L::Offset, mark: Self::Mark);\n",
    "    fn rewind(&mut self, to: &L::Offset, mark: Self::Mark);\n    fn mark(&mut self) -> Self::Mark;\n",
  );
  census(&reordered, &traits);

  // A parameter renamed: a digest names arguments for the reader, and the trait's own spelling
  // is not a claim the chapter has to reproduce.
  let renamed = patch(
    &files,
    "guide/recipe_custom_lexer.md",
    "fn span(src: &'inp Self::Source, start: Self::Offset, end: Self::Offset) -> Self::Span",
    "fn span(source: &'inp Self::Source, from: Self::Offset, to: Self::Offset) -> Self::Span",
  );
  census(&renamed, &traits);

  // A type written by its full in-scope path where the digest had the short one.
  let requalified = patch(
    &files,
    "guide/ref_types_syntax.md",
    "type Component: Display + Debug + Clone + PartialEq + Eq + Hash;",
    "type Component: core::fmt::Display + core::fmt::Debug + Clone + PartialEq + Eq + core::hash::Hash;",
  );
  census(&requalified, &traits);

  // A bound list closed out to the real one where the digest had left it open with `…`.
  let spelled_out = patch(
    &files,
    "guide/recipe_custom_lexer.md",
    "type Offset: …;",
    "type Offset: Default + core::fmt::Debug + Ord + Clone + core::hash::Hash;",
  );
  census(&spelled_out, &traits);
}

/// API_DIGEST_CENSUS — the readers themselves, over inputs that are wrong in each way a fence can
/// be wrong. The real chapters cannot exercise a fence that does not exist in them.
#[test]
#[cfg_attr(
  miri,
  ignore = "not a Miri subject: no UB for Miri to find; see the module doc"
)]
fn the_fence_reader_sees_what_the_renderers_see() {
  // Indented under a list item, and behind a doc-comment prefix: both were missed on this exact
  // file set before, and a reader anchored to the start of the line sees neither.
  let indented = "- a bullet, and under it:\n\n  ```text\n  trait Indented {}\n  ```\n";
  let found = fences("x.md", indented);
  assert_eq!(found.len(), 1, "an indented fence is a fence");
  assert_eq!(found[0].body, ["trait Indented {}"]);

  let in_doc = "/// prose\n///\n/// ```text\n/// trait InDoc {}\n/// ```\npub struct S;\n";
  let found = fences("x.rs", in_doc);
  assert_eq!(found.len(), 1, "a fence behind `/// ` is a fence");
  assert_eq!(found[0].body, ["trait InDoc {}"]);

  // The annotation reaches across blank lines and no further: a paragraph between the comment
  // and the fence means the comment belongs to something else.
  let attached = "<!-- api-digest: A -->\n\n```text\ntrait A {}\n```\n";
  assert!(fences("x.md", attached)[0].annotation.is_some());
  let detached = "<!-- api-digest: A -->\n\nprose\n\n```text\ntrait A {}\n```\n";
  assert!(fences("x.md", detached)[0].annotation.is_none());

  // An opener with no closer is a line that looks like a fence, not a fence.
  assert!(fences("x.md", "```text\ntrait A {}\n").is_empty());

  // What the compiler builds, and what it does not.
  let compiled =
    |info: &str| fences("x.md", &format!("```{info}\ntrait A {{}}\n```\n"))[0].compiled();
  assert!(compiled("rust"));
  assert!(compiled("rust,compile_fail,E0277"));
  assert!(!compiled("text"));
  assert!(!compiled("rust,ignore"));
  assert!(!compiled("ignore"));
}

/// API_DIGEST_CENSUS — the spelling normalizer tolerates one equivalence and nothing else.
#[test]
#[cfg_attr(
  miri,
  ignore = "not a Miri subject: no UB for Miri to find; see the module doc"
)]
fn a_type_spelling_drops_only_its_module_path() {
  let spelling = |src: &str| spell(&syn::parse_str::<syn::Type>(src).expect("a type"));

  assert_eq!(
    spelling("super::Source<Self::Offset>"),
    spelling("Source<Self::Offset>")
  );
  assert_eq!(spelling("core::fmt::Debug"), spelling("Debug"));
  assert_eq!(
    spelling("crate::error::ErrorNode<S>"),
    spelling("ErrorNode<S>")
  );
  // `Self` is not a module, so an associated type keeps its qualifier.
  assert_ne!(spelling("Self::Offset"), spelling("Offset"));
  assert_ne!(
    spelling("ReadFrontier<usize>"),
    spelling("ReadFrontier<Self::Offset>")
  );
  // A generic argument is not a path prefix.
  assert_eq!(spelling("Vec<u8>"), spelling("Vec<u8>"));
  assert_ne!(spelling("Vec<u8>"), spelling("Vec<u16>"));
}
