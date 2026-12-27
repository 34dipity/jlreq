# Changelog

All notable user-facing changes are documented here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and this project follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
Detailed pre-release development chronology is archived in [DEVELOPMENT-HISTORY.md](DEVELOPMENT-HISTORY.md).

## [Unreleased]

These are the completed 0.1.0 release-candidate notes.
The publication date is deliberately unset.
No crate upload, tag, or GitHub Release has occurred.

### Added

- Three census kinds, so that the census sees the classes of difference the engines were once found to differ in only by hand, and `engines/census-all.sh` requires all fourteen kinds and at least 328,013 requests.
  `magnitude` sets every ordered class pair at the edges of the integer contract — a line at the largest measure exactly and one unit past it, the pair's own positions past the largest number a response holds, the pair at the largest em every amount JLReq states is whole in and at an odd one as large, at an em of one unit, on the largest measure and on a measure of one unit, under the largest widow minimum — and adds the paragraphs of the most lines, the widest clusters and a block axis past the edge, a warichu's sublines and emphasis dots that tell an exact block origin from a clamped one, and annotations beside a base past the edge that tell an exact inline position from a clamped one; the 2,400-line paragraph two engines once set on one line is among them.
  `construct-breaks` states each of the allowed, mandatory and discretionary break kinds between every ordered class pair set inside every construct — a tate-chu-yoko run, a formula, a warichu, each kind of ruby inside a run and between runs, a jidori, a script, a reference mark, emphasis dots, and a construct nested in another — at every kinsoku level, the breaks a formula answers beside a math symbol or operator, and the direct adjacency of those two token classes; no census had stated a break inside a construct before, which is how the Racket engine composed every request [construct-break-refusal](docs/decisions/construct-break-refusal.md) refuses, and no census had reached the token-to-token spacing [formula-math-token-adjacency](docs/decisions/formula-math-token-adjacency.md) settles.
  `relaxation` is the scripts the relaxation sweeps of [line-break-relaxation-reach](docs/decisions/line-break-relaxation-reach.md) were run with, made a census every run asks: sixty-five characters and constructs §C.3's lists reach, beside each other at every level under both mechanisms and every answer a side makes relevant, the identical pairs of clusters, and every side at a warichu's brackets.
  The kinds found three things the decisions had left unstated or stated loosely, which the pages below now state precisely enough to correct an engine from, and each engine is corrected from them under "Fixed".
  Every census row of the summary, and of each engine's README, records zero differences among the three engines.
- The published suite carries `kinsoku.relaxation_mechanism`'s two answers at the boundary before a prolonged sound mark as well as after the iteration mark.
  `C.2-note-2/prolonged-mark-after-a-prefixed-abbreviation/reclassify` and `C.2-note-2/prolonged-mark-after-a-prefixed-abbreviation/matrix` set `日№ー`, three full-em characters offered a break after `日` and after `№` on a measure of two ems: `日` / `№ー` under `reclassify`, which asks Table 2 at `(cl-12, cl-16)`, and `日№` / `ー` under `matrix`, which lifts the prohibition beside the mark.
  Both join milestone M3 of both reference engines, which answer them already, and the suite grows from 139 cases to 141; [policy-answers-without-a-case](docs/decisions/policy-answers-without-a-case.md) no longer lists `№ー` as an input the suite does not carry.
  The conformance half of the behavior lock gains the two cases as two new items; no item of either half moved.

- The conformance protocol answers a request that states a break strictly inside an indivisible construct with a `refusal` response, `{"refusal": {"code": "input.break-inside-construct", "range": [o, o]}}`, in place of a layout, where the sample engine used to exit with status 2 and end the run.
  `o` is the least offset among the refused breaks, and the refusal is given only after every other check of the request, so a request that is invalid in any other way still ends the run.
  `protocol.schema.json` gains the `refusal` definition with a one-code vocabulary, the runner validates it, and [conformance](docs/design/conformance.md) states it under "Response model".
  The protocol version is unchanged: every request an engine answered before is answered as before, and the requests the refusal answers could never appear in a suite or a census, because the engine's exit ended the run.

- Pages and columns.
  `jlreq_core::flow` cuts a run of composed lines into regions along the block axis and `jlreq::TextLayout::flow` does it in the facade's own units, so a consumer paginates without writing a search.
  A region is a bounded piece of the block axis and nothing more — where the regions go, side by side or one after another, is the consumer's,
  which makes columns and pages one feature.
  The plan states the extent a region offers, the extents of any leading regions that differ, the gap between two lines of one region, how few lines of a paragraph may be left at a foot or a head, and a cap on the region count;
  `TextLayout::flow_breaking_before` states where a 改ページ falls.
  What a plan cannot do is reported rather than dropped: `layout.region-overfull` for a line taller than its region,
  `layout.regions-exhausted` with `Flow::placed` for a cap that ran out.

  This resolves ADR 0027's pagination exclusion, whose own sentence — that the line metadata
  was "deliberately sufficient for a consumer to implement column flow by re-laying per
  region" — was true of the scan and false of the choice. An orphan at the foot of one region
  and a widow at the head of the next are avoidable only by leaving an **earlier** region
  short, which is a search over the whole run and not a fill.

  [ADR 0034](docs/adr/0034-the-block-axis-is-a-search-with-no-specification.md) publishes the
  cost function in full and records the thing the exclusion did not say: JLReq states nothing
  it could be derived from, because §2 (the 基本版面) and §4 (headings, notes, illustrations,
  tables) are out of this library's scope. The reference engines therefore do **not**
  implement it and the conformance protocol does not carry it — three transcriptions of one
  invented function agreeing would look exactly like the three-engine agreement that is
  evidence everywhere else here, which makes it worse than no check. What holds the block
  axis instead is stated: `jlreq_core::verify::inspect_flow` checks every structural claim a
  caller may make about a `Flow`, an exhaustive oracle written from that ADR rather than from
  the implementation re-derives the optimum over every arrangement of runs up to nine lines,
  and a seventh fuzz target flows arbitrary runs under arbitrary plans.
- Three test files added this cycle could not survive packaging, and `just package` is what said so.
  `scripts/verify-crates.sh` extracts each `.crate` archive and runs its whole suite, and a published crate carries its own tests and nothing above its own root: two tests read `docs/error-codes.md` and `spec/derived/*.tsv` from the workspace, and one `#[path]` reached into a sibling crate's `tests/`.
  The first two now say plainly that their subject is absent from an archive and that a different gate — `xtask repository`,
  `xtask derive --check` — fails in the only place the check could be lost.
  The third is a file written twice, because a shared one has nowhere to live: a workspace member holding it would itself have to be published to be a path dev-dependency of a published crate.
  `xtask repository` holds the two copies byte-identical, which is the answer `xtask examples` already gives for a documentation example that appears in two places.
- The facade fuzz target now holds the engine to answering as a fresh one would, after whatever it was asked before — a refusal on a resource limit, a document it could not build, a layout it produced.
  A partial result left behind by a refusal shows there and nowhere else, and it is now checked over generated inputs rather than over one.
- `unsafe_code` is forbidden across the workspace.
  There was none, and nothing said so; a `deny` would be switched off one module at a time by whoever adds the first block.
  This is also the answer to the standalone sanitizer run that was never wired up: `cargo fuzz` already builds every target with AddressSanitizer over the whole stack including the facade's dependencies, `just miri` interprets the core and the SFNT readers, and what a `-Zsanitizer` pass over the test suite could add is undefined behavior in code this line makes impossible to write.
- A budget for the ways this library can abort.
  `Cargo.toml`'s lint table forbids the panics a reader can see — `unwrap`, `expect`, `panic!`, `unreachable!` — and none of the ways `a[i]` and `&s[a..b]` reach the same place.
  `just panics` counts those, per file,
  against `docs/panic-sites.toml`: 212 sites across 27 files today, and the 213th fails the build.
  `clippy::indexing_slicing` is deliberately not enabled, because every site in the layout core is bounded by construction and rewriting one as `.get(i)` with a fallback would replace a loud failure with a quiet one — a default value where a cluster belongs is a wrong layout no diagnostic reports.
  A count may fall freely; a rise names the file.
- A performance gate that can actually gate.
  `crates/jlreq/tests/workload.rs` holds the work a layout costs — every break pair the search weighed, every shaping run, every boundary Table 1 answered — taken from the decision trace, which makes each figure a function of the input and the code and of nothing else: the same on every machine, in debug and in release.
  `examples/benchmark.rs` measures medians and is deliberately not a gate, because a median on a loaded runner either fails constantly or is tuned until it never fails, and neither notices the change that makes the search weigh ten times as many arrangements while the wall clock stays inside the noise.
- `target/` says what it is.
  This workspace uses it as a general scratch root — dune builds into `target/dune`, censuses into `target/census`, fuzz corpora into `target/fuzz-corpus` — and several recipes create those with `mkdir -p` before any cargo command runs.
  Cargo writes `CACHEDIR.TAG` only when it creates `target/` itself and never adds it afterwards,
  so this repository's thirteen-gigabyte build directory carried no tag and every tool that honors the convention was walking it as if it were source.
  Measured on one such tool:
  184.04s without the tag against 2.45s with it, identical output.
  `_target-dir` now writes both the directory and the tag, and every recipe that creates a `target/` subdirectory depends on it.
- The policy sweep is fifty-six times faster and asks one more question than it did.
  It was one test that composed a corpus of four hundred and twenty documents once per answer of every question, in sequence, whether or not the first document had already told the answers apart: forty-five seconds of a forty-six-second test suite, which mutation testing then paid again for each of thirteen hundred mutants.
  It is now one test per question — a test is the unit the harness runs in parallel, and running twenty-three independent corpus walks one after another left seventeen of this machine's eighteen cores idle — and each walk stops at the first document that tells two answers apart.
  Nothing about what the sweep asks changed; `jlreq-core`'s whole suite went from 50s to 3.8s.

  Splitting it found a hole the single test could not show: `spacing.inseparable_kind`,
  the twenty-third question, was in no `ask!` call at all, so a file whose subject is "every
  typed policy choice" had been sweeping twenty-two of them. `every_published_question_is_swept`
  now holds the list against `Style::answers`, and the corpus gained the one coordinate
  §E.2 note 4's two readings part at, so the question is heard rather than merely asked.
- `just mutants` sizes itself to the machine.
  It ran four jobs wherever it ran, which is two thirds of a developer machine idle and an oversubscribed two-core CI runner.
  Measured on fifty-three facade mutants: 224s at four jobs, 158s at eight, 165s at ten, 231s at sixteen — flat across a broad middle, sharp once the jobs exceed the cores — so it now runs half the cores, never fewer than one, in the Justfile and in the smoke script alike.
  The same measurement settled the test tool it had been choosing on one ground only:
  `nextest` took 315s against `cargo`'s 158s for an identical verdict, because mutation testing makes the build dominate each scenario and nextest's per-test process wins only when a long suite dominates instead.

  One change was measured and **not** made, and is recorded because the measurement that
  suggested it was true and the conclusion was wrong. The first execution of a freshly
  linked binary costs about two seconds on this platform that the second costs none of, and
  mutation testing relinks and runs every test binary once per mutant — so collapsing the
  core's eight test targets into one module tree looked like it would save most of the
  suite. End to end it was 2.4× *slower* on the same shard, because eight targets compile
  in parallel and one does not, and because most mutants fail at compile and never launch
  a binary at all. The component measurement was right and the model built on it was not;
  the targets stay as they are.
- `adjustment.expansion_order` chooses something.
  It was a public enum with two variants that no line of any of the three engines read: a caller could set it, have it accepted,
  have it read back by `Style::answers`, and get an identical layout.
  `crates/jlreq-core/tests/style_sensitivity.rs` found that on its own — sweep the parameter rather than trust the one value a fixture picked — and `docs/decisions/expansion-ladder-scope.md` recorded it as a defect in the derivation rather than a reading, blocked on "a coordinate that tells the two answers apart".

  The coordinate was there the whole time. §3.8.4 step (d)'s own Note and §E.2 note 11 are
  the only two sentences in JLReq that discuss a fourth-order expansion opportunity between
  two consecutive Western characters (cl-27): one says JIS X 4051 leaves it to the layout
  processing system, the other says what deciding *yes* looks like. What was missing was
  the question being *addressed* to it — the same sentence
  `docs/conformance-deferrals.toml` had written under `E.2#4` before
  `spacing.inseparable_kind` gave note 4's alternative a policy-selectable home. A rule
  that requires no single output but permits two is not outside the suite; it is the reason
  the policy space exists, and `E.2#11` is now an owned rule rather than a
  `[[non-observable]]` classification. The inventory is 101 of 106.

  `jis`, which every published profile answers, is Table 6's own blank cell, so nothing
  that composed before composes differently. `implementation` opens the residual stage at
  that one coordinate, proportionally to the character size, which is note 11's own
  sentence. The reading is published as
  [western-character-fourth-order-expansion](docs/decisions/western-character-fourth-order-expansion.md),
  `E.2-note-11/two-western-characters/{table-six-leaves-the-space-closed,fourth-order-opportunity-opens}`
  publish the pair, and the suite now names twenty-two of the twenty-three inventoried
  questions.
- The policy census asks a justified line.
  It had two shapes — a wide line where a difference is a spacing amount, and a one-cluster line where it is a break — and both align at the start, so no census ever ran the adjustment ladder under an answer no profile selects.
  Three of the twenty-three questions were being asked at every class pair and could not have answered differently anywhere.
  The third shape is step (d)'s own regime, six ems against a natural four, and it takes the `policy` census to 49,197 requests with all three engines still at zero differences.
- Every document in the policy sweep offers its break opportunities.
  They declared none, so the composer set one line per document and reported it overfull; one line is the last line, and the last line is never justified.
  Nothing about a line end, a line head or the expansion ladder had anywhere to be asked, and `KNOWN_SILENT` recorded that as eight questions the corpus "could not tell apart".
  Five of them — `spacing.line_end_punctuation`,
  `spacing.line_end_full_stop_comma`, `kinsoku.iteration_mark_at_line_head`,
  `adjustment.japanese_latin_expansion_ceiling` and `adjustment.expansion_order` — now speak.
- Each reference engine's milestone files are held to their own headers.
  Every `M*.ids` opens by saying how many cases it names and how many the nine partition between them,
  and nothing compared either sentence to the lines below it: `M1.ids` said twenty and listed twenty-nine, and all eighteen files said the nine partitioned a hundred and eight cases after the suite had grown past that.
- The census is a required CI job.
  Fourteen generators, 328,013 requests, all three engines compared pairwise, and the committed summary held to what the run produced — the only gate in this repository that can see two engines disagree about a request no published case states, and the thing that found four of this cycle's defects and nothing else did — ran on demand and on nothing else.
  It needs both foreign toolchains and the Rust one in one runner, so it is its own `census` job rather than a step of `conform-ocaml` or `conform-racket`.
- A job of the CI workflow can no longer report without being required.
  Branch protection references one status context, `ci-required`, whose `needs` list is hand-written; a job left out of it runs, reports, and blocks nothing, and nobody reading the workflow would see the difference.
  `just repository` now holds the two lists equal in both directions.
- `just repository` now holds every figure a sentence spells out to the figure a generated file states.
  The request counts written as digits were already checked; the counts written as words — how many places JLReq permits more than one reading, how many of them the published suite answers, how many censuses there are — were checked by nobody, and all three had drifted.
  One release's notes said the suite named seventeen of twenty-two and twenty-one of twenty-three two hundred lines apart; `xtask/src/policy.rs` called its own table twenty-two questions in seven places after a twenty-third was added to it;
  both reference engines' style tests opened by saying twenty-two; and seven files still said ten censuses after the eleventh was written.
  The check reads a wrapped sentence as one sentence, so a claim split across two lines is still one claim, and it runs in both directions: a fragment no file states at all is a violation too, because a figure whose sentence was quietly reworded is a figure nothing holds.
- `xtask examples` now refuses a Rust fence in any tracked Markdown file it does not compile.
  The source list was hand-maintained, and a hand-maintained list of files stops being complete the day someone documents something in a new one; an example nobody compiles is a promise, in the project's own voice, that code which may no longer build does.
- `jlreq::replay::shrink`: the reported layout, reduced to the part that was reported.
  A bundle makes a disagreement reproducible; it does not make it small, and what arrives attached to an issue is a chapter with the misbehaving sentence somewhere in it under a style stating forty things of which two matter.
  `cargo fuzz tmin` shrinks bytes, which is right for a parser and wrong here — a bundle it breaks tells a maintainer nothing — so these are domain reductions: drop a construct, drop a span, delete a run of text and move every range after it, send one composition policy answer back to the profile's.
  The predicate is the caller's, every candidate is built through `DocumentBuilder` so an unbuildable one is simply not a candidate, and the result is always a bundle that can be written out and handed back.
- `jlreq::replay`: one file that composes the same layout again.
  `write` puts a `Document`,
  a `LayoutOptions` and the identity of every registered face into `jlreq.replay/1`, `read` takes them back, and `Bundle::replay` composes the layout.
  It is the artifact a layout disagreement should be reported with — the issue template now asks for it first — because the conformance protocol begins at shaped clusters and can carry none of "this text, in this font, at this measure".
  Geometry is written as the 26.6 integer the crate holds rather than the decimal a caller passed, every composition policy is written by its own `spec/derived/questions.tsv` name, and the SHA-256 of each face is recorded so `Bundle::mismatched_faces` can tell a reader whether they supplied the same fonts instead of quietly composing with different ones.
  Font bytes are not embedded — most faces cannot be redistributed — and neither is the `TextLayout`, which is a function of everything the bundle does carry.
  This resolves ADR 0027's Serde exclusion, and `ARCHITECTURE.md`'s sentence about serialization is rewritten rather than reinterpreted; the ADR records why a `serde` feature is declined on its own terms rather than deferred again.
- `Style::answers` and `StyleBuilder::answer`: a composition policy written down and read back in the specification's own vocabulary, one `(question, answer)` pair for each of the twenty-three questions `spec/derived/questions.tsv` inventories.
  `xtask api` holds both tables against that inventory in both directions, so the three copies of those names —
  the core's, the conformance protocol reader's, and the replay format's — cannot drift.
- `jlreq`, a high-level MSRV 1.88 Rust facade that turns UTF-8 text and in-memory TTF/OTF/TTC data into renderer-independent visual-order glyph placements.
- `FontLibrary`, one-shot `layout`, reusable `LayoutEngine`, typed `LayoutOptions` with the JLReq composition-policy profiles (`Style::jlreq_2020` and the four published alternatives, re-exported at the crate root), explicit family/style/fallback configuration, family names derived from the font's own `name` table, OpenType features and variations, and an opt-in `system-fonts` feature.
- Grapheme and variation-sequence fallback, UAX #9 bidi, HarfRust shaping, UAX #14 line opportunities, paragraph preservation, tabs with explicit `TabStop`s and all four alignments including decimal-point `Character` stops, first-line indents, `Widow` policy, horizontal/vertical physical placement, Latin rotation, and tate-chu-yoko.
- `DocumentBuilder` spans, per-range `ParagraphStyle` overrides (measure, alignment,
  policy, indent, widow, tab stops), mandatory/discretionary/prohibited break controls,
  mono/group/jukugo ruby, emphasis, warichu with automatically balanced furiwake sublines, jidori, reference marks, position-honoring superscript/subscript scripts, and formulae; annotation strings are shaped automatically, span roles cover decimal points,
  digit-group separators, and dividing marks with suppressible inference, and `MetricsFrame` asserts the virtual body.
  Finished documents read everything back.
- `TextLayout`, `TextLine`, and `GlyphPlacement` with provenance-checked sparse-ID font lookup, original UTF-8 ranges, per-glyph construct attribution, line and paragraph metadata, draw origins, resolved sizes and variations, em-relative `FontMetrics`, 26.6 geometry, transforms, bidi levels, and whitespace/annotation-preserving cell bounds.
- Affinity-exact hit testing and carets at wraps, paragraph breaks, bidi boundaries, and empty lines; visual and line-to-line caret motion; grapheme, dictionary-backed word,
  and sentence segmentation; visually contiguous selection rectangles that do not bridge unselected bidi runs, plus a filled per-line variant.
- `FontSynthesis` and renderer-visible system-font default axes, synthetic emboldening,
  and skew state.
- Typed high-level errors carrying stable codes, messages, and ranges, positioned missing-glyph and unknown-family diagnostics, configurable limits for input/font bytes,
  fonts, paragraphs, runs, glyphs, constructs, and core operations, and atomic failure with engine reuse.
- Seven trace families for the decisions nothing could explain: `RUBY` (`ruby.plan`,
  `ruby.overhang`), `CLASSIFY` (`classify.cluster`), `TABS` (`tab.stop`), `WIDOW` (`widow.pass`), `ORNAMENT` (`ornament.emphasis`, `ornament.reference-mark`,
  `ornament.script`), `JIDORI` (`jidori.run`) and `TRIM` (`trim.frame`).
  The ruby census is the largest of the ten and the readings published about ruby are the densest in `docs/decisions/`, yet no event said anything about a reading at all; a classification that turned on a published reading was settled in silence; §3.5.4's two arrangements were a choice nothing recorded.
  Each family carries a golden scenario, so a family that stops firing is a failing test rather than a quiet gap.
- `just verify`, which asks every soundness invariant of every layout this workspace can build: all hundred-and-nineteen published conformance cases, every recorded trace scenario, and the facade's geometry, construct and matrix corpora.
  The suite cases had never been verified at all — the runner compares JSON and never holds a `Layout` — so they are now composed in process by `crates/jlreq-conformance/tests/suite_soundness.rs`, which also checks each committed expectation against the engine as a value rather than as a process exit.
- Two soundness invariants for the one place this library subtracts from a number its caller supplied: `trim-names-no-cluster-on-the-line` and `trim-is-not-stated-by-section-3-1-2`.
  `xtask conform` held published cases to §3.1.2; these hold every layout to it.
- A witness for every published error and diagnostic code.
  `docs/error-codes.md` and the string literals were already held to each other in both directions; nothing asserted that any input *reaches* a code.
  Seventy-seven codes now name the smallest input that produces them, which also makes the two test files the worked catalogue of what each code means.
  Two codes carry a written exemption rather than a witness — more than `u32::MAX` registered faces, and the opt-in system-font query — and the exemption list is held in both directions so a stale excuse fails as loudly as a missing witness.
- Runnable teaching examples for every documented capability, and a repository gate that compiles and executes the README and guide examples against a fixture font.
- `jlreq-conformance`, the binary-only protocol-v1 runner and sample engine, plus independent OCaml and Racket engines and generated three-way censuses.
- Thirteen conformance cases for the policy space the suite was not carrying.
  It named thirteen of the questions `spec/derived/questions.tsv` inventories and used one of the five published presets, against its own rule that every reading must be carried with *all* of its answers; these took it to seventeen and to all five presets, and the later work in this cycle took the suite to naming twenty-two of the twenty-three policy questions.
  `docs/decisions/policy-answers-without-a-case.md` names the ones that remain and says which kind of gap each is.

- `Line::trims`, `Trim` and `TrimSide` on the core, and `TextLine::trims` on the facade:
  every conditional space the composer took out of a caller's own advance, naming the cluster, the amount, the side it came off and the specification sentence that states it.
  The published suite carries the §3.1.2 frame pair `3.1.2/punctuation-between-ideographs/{half-em,full-em}-frame`, which declares one text on each frame and requires the two expectations to be identical apart from `trims`.
- Reproducible specification generation, API/semver controls, coverage, mutation, fuzz,
  CodeQL, dependency/license, isolated offline package, SBOM, checksum, and provenance gates.
- `just miri`, which interprets the core and the SFNT readers — run over this tree, 124 library tests, no undefined behavior reported; `just wasm-run`, which runs the whole core suite inside a WebAssembly sandbox rather than only compiling for it; four fuzz-corpus recipes (`fuzz-cmin`, `fuzz-coverage`, `fuzz-replay`, `fuzz-tmin`); and a coverage threshold for `xtask` itself, which is thirty thousand lines of gate and was the one handwritten crate nothing measured.
- `crates/jlreq/tests/work_counters.rs`, a deterministic work-counter gate.
  The benchmark measures wall time, which cannot fail a build; the recorded traces pin reasoning, but only on paragraphs small enough to read.
  This counts trace events per family on a paragraph large enough for an algorithmic change to show up in, and additionally requires vertical composition to cost exactly what horizontal costs — the two are one algorithm on two axes.
- The documentation-example gate now reads six files rather than three, compiles eighteen fences rather than fifteen, and understands rustdoc's hidden `#` lines, so a design document's examples are held to the same standard as the README's.

### Changed

Pull requests and merge groups run `just ci` on Linux with the Haskell conformance gate.
`just local-check` and manual release verification also require OCaml, Racket, the full census, formal proofs, and mutation testing.
`just census-haskell <kind>` now checks answers by request ID and reports missing, duplicate, unexpected, or differing responses.

- The unpublished facade API groups related parameters in `FontFaceOptions`, `LayoutContext`, and `RubyOptions`.
  Font registration, traced layout, and explicit ruby construction use these types; untraced layout and the ruby convenience methods retain their call shapes.
  Examples and documentation use the same signatures.

- `jlreq_core::Diagnostic::jlreq` returns `Option<&'static str>`, and the two diagnostics of the block axis, `layout.region-overfull` and `layout.regions-exhausted`, answer `None` where they answered `"3.5"`.
  [ADR 0034](docs/adr/0034-the-block-axis-is-a-search-with-no-specification.md) records that cutting lines into regions answers no sentence of JLReq, and §3.5, "Paragraph Adjustment Rules", states nothing about a region either; the facade already reported both with no address, and now forwards the core's answer instead of replacing it.
  A diagnostic with no address renders without the ` (JLReq …)` suffix.
  Every diagnostic a composition reports still cites a rule, so nothing the conformance protocol carries can be `null`.

- The line-break cost is measured in the paragraph's em, and a line past the measure outranks every other cost at every magnitude.
  [line-break-cost](docs/decisions/line-break-cost.md) states the function exactly enough to implement from, and it now states it this way:
  a line costs a pair, how far it runs past the measure in the paragraph's own unit and everything else, and two arrangements compare by the first before the second;
  a shortfall is counted in parts, 720 to the paragraph's em, rounded half up and capped at a thousand ems, and squared, a non-last line's square weighing 100, or 200 under `even-texture`, and the last line's 1;
  the discretionary, warichu, formula and widow charges keep the exchange rates they had at a thousand units to the em, as 5,184,000, 51,840,000 per cluster, 5,184,000,000 or 10,368,000,000, and 51,840,000,000 per cluster;
  every sum and product stops at 2^62 − 1, so every term fits the 63-bit integers every reference engine has, and reaching a break candidate is a flag rather than a cost.
  Before, every constant was a number of the caller's units, so the same paragraph broke one way at a thousand units to the em and another at sixty-four thousand, or at the facade's 26.6 units of another font size;
  a non-last line short by 3,163 units cost more than a line one unit past the measure, so a paragraph could be set overfull to avoid a loose line, and a widow minimum could be bought by running the last line past the measure, which [one-geometry-and-the-widow](docs/decisions/one-geometry-and-the-widow.md) says §3.5.4 cannot ask for;
  and an overrun was capped at a million units, so clusters each wider than the measure were piled onto one line whose reported width was a third of what it held.
  The argument is §2.4.2, which designs the line length in the character size, and §3.8.1, which makes every line's fitting the line length a necessity and a loose line only a matter of texture; [adjustment-preference](docs/decisions/adjustment-preference.md), [widow-threshold](docs/decisions/widow-threshold.md) and [stacked-structure-geometry](docs/decisions/stacked-structure-geometry.md) are restated against the new cost, and the first no longer argues from a ranking of cost components the code stopped having.
  The record defines the answer as the search's own comparison at each break candidate, read back from the end of the text: the admissible arrangement of least cost, ties going to the earliest last-line start, is what that comes to wherever no sum reaches the ceiling, and where one does the search keeps the cheaper way to each candidate, which a comparison of whole arrangements would no longer see.
  Every engine already searched that way, so this moved no answer.

  Six conformance cases pin it, 119 becoming 125: `3.8.1/line-break-cost/a-loose-line-is-taken-over-an-overrun`, `3.8.1/line-break-cost/no-looseness-buys-an-overrun`, `3.8.1/line-break-cost/an-overrun-counts-in-full`, the pair `3.8.1/line-break-cost/unit-independence/a-thousand-units-to-the-em` and `3.8.1/line-break-cost/unit-independence/sixty-four-thousand-units-to-the-em`, and `3.5.4/widow-is-never-bought-with-an-overrun`.
  Each is in milestone M1, or for the last M9, of both reference engines.
  Both reference engines compute this cost, each corrected from the decision record alone, and answer all six.
  The Racket engine now also counts a last line's clusters toward a widow minimum, where it had counted a tate-chu-yoko run or a furiwake as one character.
  No existing case's expected answer moved: the sample engine answers all 119 of them as it did.

  The trace says the same thing in the new terms, and that moved every behavior-lock item that records a search.
  `jlreq_core::trace::SearchCost` is the pair; `Fact::SearchCandidate` gains `shortfall`, its badness and charges are `u64`, and its `edge_cost` and `total_cost`, `Fact::SearchBoundStop::best_cost` and `Fact::LineChosen::edge_cost` are `SearchCost`, rendered `(overrun,rest)`; `search.chosen` reports the cost the search charged the line rather than a difference of two running totals.
  The pruning bound now compares overruns, so the search weighs fewer pairs: `workload.txt`'s `prose.mixed-direction` weighs 813 rather than 820 and `spans.one-per-character` 1,496 rather than 1,533.
  Behavior lock, conformance half: every one of the 119 existing items moved, and every one of them only in its trace, the search's lines rendering the new cost; blessed again with the traces taken out, none moved, so no response, layout, diagnostic or refusal changed; the six new cases are six new items.
  Facade half: `example/core/minimal`, `example/core/vertical`, `example/facade/explain`, the seventeen `trace/core/*` items but `classification`, `trace/facade/breaks`, `constructs`, `horizontal-plain`, `ruby`, `shared-space`, `tight-measure` and `vertical-plain`, and the five `workload/*` items moved, each only in its trace for the same reason, and the same check without traces moved none; the sixteen core and seven facade trace goldens moved with them.

  [tolerance-exhaustion](docs/decisions/tolerance-exhaustion.md) is marked superseded by the line-break cost record, because the threshold it answered for belonged to an earlier composer and the search has none.

  The formula charge is decided by the cluster that begins at the break, and a cluster of more than one scalar value is neither a math symbol nor a math operator, whatever its first scalar is.
  The test is the one that sets a formula's cluster one em wide and spaces it as a math symbol: a single scalar value Appendix A lists in cl-17 or cl-18, looked up with the Wide and Narrow fold and nothing else.
  The sample and OCaml engines had read the first scalar at the break and the Racket engine the whole cluster, so the independent formula `a+`, then `=` with U+0338 over it as one cluster, then `cd+ef`, on a measure of 4,500, was broken after `a+` by two engines and before the second `+` by the third.
  All three now break before the second `+`, which is the order §3.7.4's Note gives: that break is before a math operator, and the other is before a cluster the formula sets as Western text, at the advance the caller gave it and with no quarter em beside it.
  `3.7.4/display-formula-break-before-a-two-scalar-cluster` pins it, in milestone M8 of both reference engines, 125 becoming 126.
  No existing case's expected answer moved, and the behavior lock gained that one item and moved none in either half.

- Every reduction `replay::shrink` makes is tested on its own.
  The shrinker was covered the way a caller meets it — a reported bundle in, a small one out — which is the right test for the whole and a poor one for the parts: a reduction family that stopped contributing still leaves a result smaller than what went in, and the arithmetic that moves a span, a paragraph style or a break past a deleted run of text had no case sitting at either edge of the cut.
  It matters more here than it would elsewhere, because a shrunk bundle is what a maintainer reads *instead of* the report: arithmetic that moves a range to the wrong place does not produce a wrong answer, it produces a convincing one — a repro that still satisfies the predicate while pointing at text the reporter never named.
  `crates/jlreq/tests/shrink.rs` states each case: a range ending where the cut begins stays put, one beginning where it ends moves back by the cut's width, one the cut runs through is dropped rather than clipped, an offset at either edge of the cut is kept where one strictly inside is not, each kind of break is restored as the kind it was, and paragraph-style deletion and span simplification each get the thing only they can do.
  The duplicate boundary test inside `text_deletions` went with them: `delete` has to ask whether a cut falls between characters in order to take the text apart at all, so asking beforehand was two places that had to agree about one thing, and the second was unreachable.
- A shrink under test states its budget rather than taking the default ten thousand.
  The bundle in `a_reported_layout_reduces_to_the_line_that_reported_it` reaches its fixed point in a hundred and fourteen predicate calls, so the default let a reduction that no longer converges spend ninety times the work before anything said so — long enough that a test runner called the binary hung, which names nothing.
  `shrink_within` with a stated bound turns the same failure into the assertion that was always there, `is_exhausted`, arriving by name and in a moment.

- An unannotated `？` or `！` is read as ending its sentence unless the sentence's own text still stands between it and UAX #29's next sentence boundary.
  The previous default called a mark sentence-*medial* unless it ended the span, which inverted §3.1.6: the section's main body is the sentence-final rule and the medial case is a Note that opens "there are some cases where", so ordinary prose — `本当ですか？そうです。` — got no space where JLReq states one em and the only route to a correct line was annotating every sentence.
  The oracle is `icu_segmenter::SentenceSegmenter`, which this facade already answers sentence selection with, so nothing was added to depend on.
  `TextRole::SentenceTerminator`,
  `TextRole::SentenceMedial` and `TextRole::Plain` remain the three ways to say something else, and `docs/decisions/sentence-terminator-inference.md` publishes what the inference is and what it deliberately gets wrong.
  This resolves the last of ADR 0027's four deliberate exclusions.
- `xtask repository` holds every fuzz harness to being one harness everywhere it is named:
  the file, the `[[bin]]` that builds it, its seed directory, the three `Justfile` recipes that run it, and the sentence in `CONTRIBUTING.md` that counts them.
  That sentence had been wrong.
  Its error-code check also stopped being fooled by an escaped quote, which had been inverting the parity of every string literal after one — a code in such a file was invisible to the check while the check went on reporting that the reference and the product named the same set.
- `xtask repository`'s census-figure check reads three phrasings it used to walk straight past — "the N-request census", "the N-case censuses", "all N census requests" — and reads a figure whose unit is on the next line after a wrap.
  Nine documents had kept a superseded total through a census that grew, each of them in one of those shapes.

- The dependency-free pre-shaped composition library is now `jlreq-core` (MSRV 1.85,
  `no_std + alloc`); the same low-level surface is also accessible as `jlreq::core`.
- Public-library responsibilities are separated from the conformance process contract.
  The façade requires at least Fontique 0.11.1 when you enable `system-fonts`.
  The lower bounds for HarfRust and ICU4X Segmenter are 0.16.2 and 2.3.0, respectively.
  The lower bounds for `sha2` and `unicode-bidi` are 0.11.3 and 0.3.18, respectively.
  The core uses none of them.
  Updating ICU4X Segmenter from 2.3.0 to 2.4.0 can change line breaks in Thai, Lao, and Khmer text.
- Variation settings now use deterministic 26.6 equality/hashing and merge global,
  system-selected, and span values by tag with the last layer winning.
  Paragraphs advance by actual line/annotation cells plus one line gap, including large styled spans.
- Mutation-ledger validation now runs through the cross-platform Rust `xtask`; pull-request mutation smoke is split into four deterministic shards.
  Benchmarks now cover variable font state, multi-paragraph annotations, and bidi editing queries.
- `spec/derived/terms.tsv` derives Appendix G — the specification's own glossary, 182 terms with the English name, the Japanese, the romanization and the kana — and the new `vocabulary` gate holds every Japanese term this repository writes to it.
  A coinage is declared in `docs/vocabulary.toml` with the specification address it stands for; a token one edit from a romanization, or a kanji skeleton the specification never writes bare, is a violation until somebody writes down which it is.
  `just repository` additionally holds every documented census figure to the figure the census produced, and holds each reference engine's milestone files to the claim they make about themselves — that they partition the published suite — so a case named by no milestone, which is a case neither reference engine is run against, is a violation rather than a silence.
- Release packaging produces and offline-verifies three crate archives.
  Future publication order is `jlreq-core`, registry visibility, then `jlreq` and `jlreq-conformance`.

### Fixed

Rust retains the half-em space after a single tate-chu-yoko character when the opening bracket wraps to the next line.
Haskell places the odd unit of free space on the right of a vertical tate-chu-yoko run.
The reference engines recompute tab advances after reducing the preceding space.

- Filled selection rectangles include empty paragraphs whose source position falls inside the selected half-open range.
  Horizontal and vertical layouts preserve the document-end boundary and reject invalid source ranges.

- System-font matching converts Fontique's CSS slant angle to OpenType's opposite `slnt` sign.

- Font IDs now own registration identity instead of drawing from a process-global counter, so equality and lookup cannot disagree and no identifier space can be exhausted.
  `FontId` is `Clone` rather than `Copy`, equality and hashing require exact identity, `get` returns `usize`, and lookup and accessor APIs borrow it.

- Paragraph validation rejects empty or split shaped ranges before construct-break refusal, ignores paragraph-head breaks, and counts only caller-stated furiwake splits.

- A collapsed Western word space no longer disables the selected line-head opening-bracket pattern.

- An allowed or discretionary break that §3.7.4 answers beside a math token no longer bypasses ordinary kinsoku in the Racket engine.
  A formula supplies a candidate inside its construct, but §C.3 still forbids it from ending a line after an opening bracket or beginning one with a closing bracket, full stop or comma; Rust and OCaml already kept that order, and a mandatory break remains explicit in all three engines.
  [construct-break-refusal](docs/decisions/construct-break-refusal.md) now distinguishes those two questions explicitly.

- Cluster roles no longer escape their occurrence's inline layout context.
  A sentence terminator inside a warichu, furiwake or vertical tate-chu-yoko run no longer collapses an ideographic space that follows the whole block on the outer line, while a mark and space on the same subline or run still realize §3.1.6's one em together.
  The Racket engine also now applies §3.2.2's line-edge collapse only to proportional U+0020 with no role or the `text` role, matching the Rust and OCaml engines; a role-tagged U+0020 remains authored structural content.
  [sentence-final-one-em-realization](docs/decisions/sentence-final-one-em-realization.md) and [line-edge-word-space](docs/decisions/line-edge-word-space.md) publish both scopes.

- `first_line_indent` is now the same non-negative extent at every public boundary.
  The Rust layout APIs already rejected negative values, and the core also rejected an indent at least as wide as the line, while the conformance schema, OCaml engine and Racket engine admitted one or both and could set the first character before the line origin or leave no first-line measure.
  [nothing-before-the-line-head](docs/decisions/nothing-before-the-line-head.md) now states the input contract, the protocol validator enforces the cross-field bound, and all three engines reject the invalid range instead of treating it as layout geometry.
- Pattern ②'s half-em line-head indent is explicitly the opening bracket's own inline em rounded up.
  All three engines already agreed on ⌊(*e* + 1) / 2⌋, but only the pattern ③ reading and tests stated how an odd em is divided; the shared rule and an odd-em black-box case now keep the two patterns from drifting.
- The Racket reference engine now recognizes both English spellings by which Appendix A names the proportional frame.
  The five cl-25 cells for `/` and `1` through `4` say `proportional`, while 834 other cells say `proportionally-spaced`; treating only the latter as a frame left a proportional `1` declared `unit-symbol` in cl-27 instead of cl-25.
  At strict, `1%` with both clusters carrying that role consequently stayed together by §C.2 note 11 in Racket while Rust and OCaml broke at the `(cl-25, cl-13)` boundary.
  Case `3.9.2/unit-symbol-role-observes-proportional-remark` grows the suite from 143 to 144 cases, and the `relaxation` census now asks all twenty cluster pairs under no role, `grouped-numeral` and `unit-symbol`, growing from 45,117 to 45,257 requests and the full census from 327,873 to 328,013 with zero differences among all three engine pairs.
  The conformance behavior lock gains the case as one new item; no existing item moves.
- Adjacent math tokens in an independent formula are now set solid unless the boundary is the explicitly stated cl-17-to-operand coordinate.
  In `a=+b`, the quarter em remains between `a` and the math symbol `=`, while the math-symbol/math-operator boundary `=+` and the math-operator/operand boundary `+b` are solid.
  The Rust and OCaml engines previously treated the quarter em as an unconditional side bearing of cl-17 and have been corrected from [formula-math-token-adjacency](docs/decisions/formula-math-token-adjacency.md); the Racket engine already read §3.7.4 as a class pair and gains the same regression test.
  Case `3.7.4/adjacent-math-symbol-and-operator-are-solid` grows the suite from 141 to 142 cases and adds one conformance behavior-lock item without moving an existing item.
  Twelve `construct-breaks` requests now retain the same token adjacency across every kinsoku level and break kind, growing that kind from 102,336 to 102,348 requests and the fourteen-kind census from 327,861 to 327,873; all three engine pairs agree on every request.
- The `construct-breaks` census now asks mandatory and discretionary breaks at every kinsoku level, not only at `strict`, so its coverage is the full product the refusal reading states rather than a sampling that could hide an engine's level-sensitive answer.
  Its response canonicalizer is now explicitly held to its response-shape-agnostic contract: it canonicalizes arbitrary protocol JSON, including an in-band `refusal`, and the expanded census exercises that path for every refused break kind and level.
  The change doubles that kind's break-kind/level coverage; together with the token-adjacency rows above, it now has 102,348 requests and the fourteen-kind census has 327,873, with every engine pair agreeing at every request.
- A `RubyScale` or `GlyphScale` now resolves its held rational proportion to the nearest whole 26.6 subpixel, with a tie going to the larger length and a positive size remaining at least one subpixel.
  A 1,025-subpixel em at half scale is now 513 instead of 512, and at third scale is 342 instead of 341; exact products and products nearer the smaller integer are unchanged.
  [em-fraction-rounding](docs/decisions/em-fraction-rounding.md) now publishes both conversions, `resolve_720th` computes the exact integer product without saturation, and a Kani harness proves the rounding rule and `1 <= resolved <= base` over every scale and base the public API accepts.
  The facade behavior lock adds `rounding/em-scale-resolution` to pin the resulting 513- and 342-subpixel placements; no existing item and no conformance case changes, because the protocol already carries integer sizes rather than em fractions.
- Decision traces now cite the rule that actually states each recorded decision.
  `search.refused-candidate` cites Appendix C, which governs whether a character boundary may break, instead of §3.1.9's line-end spacing; `search.chosen` carries no address because choosing the least-cost path is engine bookkeeping rather than a JLReq rule; and expansion events cite §3.8.4 instead of the reduction procedure in §3.8.3.
  A table covering every core trace kind now holds its address or deliberate absence, so another valid but unrelated specification address cannot pass merely because it exists.
  The twenty-three core and facade trace goldens moved only in those suffixes, as did the 136 conformance and thirty-one facade behavior-lock items that record those traces; no layout, diagnostic or refusal changed.
- A line's proportional space reduction and expansion now keep one exact weighted level after any site reaches its limit, round only non-integral shares, and apply `adjustment.remainder` only among those shares.
  Forty units over sites of weights 1, 1 and 2 with the first limited to one are now adjusted by 1, 13 and 26 units instead of 1, 15 and 24, and six units over weights 2, 1 and 1 are now adjusted from the leading end by 3, 2 and 1 instead of 4, 1 and 1.
  All 3,780 distributions generated from the proved Lean model now agree with the Rust implementation, including mixed weights, reached limits, non-positive weights and both remainder directions.
  The OCaml and Racket engines now use the same common-level rule for reduction, expansion and proportional ruby shares; OCaml computes a product's quotient and remainder without overflowing its 64-bit integer, while Racket computes the exact product with its unbounded integers.
  All 145 conformance cases pass in each engine, and all three engine pairs agree on all 328,013 requests of the fourteen-kind census.
- Proportional ruby shares now give leftover units only to positive weights whose exact share is non-integral.
  One unit over weights −1, 1 and 1 now gives the leading positive weight one unit instead of giving it to the non-positive weight, and six units over weights 2, 1 and 1 now preserve the first weight's exact share of three.
  All 3,376 distributions generated from the proved Lean model now agree with the Rust implementation under both remainder directions.
- Phonetic jukugo expansion now performs its proportional weight sum, products and remainder in `i128`, so public inputs cannot lose most of their expansion to an intermediate `i64` saturation.
  Three qualifying runs each `i32::MAX` units wide can now divide a total of three times that width exactly, giving each run `i32::MAX` units under either remainder direction.
  OCaml computes the same quotient and remainder without forming the wide product, and Racket computes it with unbounded exact integers; both retain §F.3's positional remainder rather than applying the common-level rule of ordinary proportional shares.
- `layout.overfull` is decided by a line's exact width, and not by the extent the layout reports once that extent is held in the `i32` range.
  A line one unit wider than a measure of 2,147,483,647 reported an extent equal to the measure and no diagnostic; three clusters of 2,147,483,647 units on one line did the same.
  Both are reported now, and nothing else a layout reports moved: every number is still its exact value clamped to the range, and no conformance case, trace scenario, workload shape or fuzz seed reaches a width past it, so no behavior-lock item moved.
  [integer-contract-edges](docs/decisions/integer-contract-edges.md) states it, with the rest of what a layout reports at those edges — every number clamped from its own exact value, and every amount JLReq states in ems rounded up, ⌈*E* × *u* / 720⌉, which is what the Rust and OCaml engines already did and the Racket engine did not — and says where the reading stops: a single cluster's step or a single construct's own extent past the range, which no case or census asks.
  The integer contract of [conformance](docs/design/conformance.md) states both rules as its own.
  The OCaml engine is corrected from the reading: `place_line` in `engines/ocaml/lib/pipeline.ml` returns the line's exact width and exact depth beside the line, `compose` decides `layout.overfull` by that width, where it had compared the clamped extent, and every block coordinate of a line is computed from the line's exact block origin, the exact sum of the exact depths before it, and clamped on its own, where the engine had added a warichu's offset to a clamped origin and a clamped depth to the next line's origin.
  So a warichu taller than its line, on a line whose exact block origin is 2,147,483,648, sets its first subline at 1,073,742,325 where it was one unit short, and a vertical line after one whose cluster and emphasis dots are 3,221,225,471 deep stands at −2,147,483,648 where it stood at −2,147,483,647; the `magnitude` census asks both now, and the Rust engine is corrected to them below.
  The Racket engine is corrected from the reading too.
  `engines/racket/protocol.rkt` writes every number of a line, a placement, an attachment and a trim clamped to the range from the exact value `compose.rkt` computes, where it wrote the exact value past the range: a line of an ideograph of 2,147,482,647 units, `〈` and `〜` on a measure of 2,147,483,647 reports an extent of 2,147,483,647 where it reported 2,147,484,147.
  `em-amount` in `engines/racket/spacing.rkt` resolves every amount in ems rounded up, where each was rounded down: Table 1's terms and the amounts §3.1.6 and §3.7.4 state in its place, Appendix D's floors against each term's own em, the ceilings of Appendix E and §3.8.4, the quarter and half em of a Western word space, and the half em of the full-em frame, whose odd surplus unit stands after a middle dot.
  The half of a ruby character §3.3.8 lets a reading reach beside a middle dot and the half-size mark §3.3.9 sets over each base character are halves of an em too, and are rounded up with the rest: an emphasis mark over a base character of 999 units is 500 units square where it was 499, and a reading of 667-unit characters reaches 584 units over a middle dot's side where it reached 583; no census asks either at an odd size.
  So at an em of seven units `「亜」。` on the full-em frame is set at 0, 4, 11 and 15 where it was set at 0, 3, 10 and 13, and at an em of one unit a full-em bracket keeps its advance of one where the whole of it was trimmed.
- Every block coordinate the Rust engine reports is its line's exact block origin with its exact offset in the line, clamped once, and every line's origin is the exact sum of the exact block extents before it, as [integer-contract-edges](docs/decisions/integer-contract-edges.md) states, and now states in so many words.
  The engine had added each line's clamped `block_extent` into the next line's origin, and set a warichu's, a furiwake's and a tate-chu-yoko run's members and a line's annotations from the line's clamped origin.
  So two lines of an ideograph 1,073,741,824 units tall and a warichu of two notes 1,073,741,823 units tall on the third line, whose exact origin is 2^31, set the first subline at 1,073,742,325 where it was set at 1,073,742,324, and in vertical writing the line after one whose ideograph of 2,147,483,647 units and emphasis dot are 3,221,225,471 units across stands at −2,147,483,648 where it stood at −2,147,483,647.
  `Composer::place` sums the exact block extents `place_attachments` answers into each line's origin and hands the line that origin unclamped; `place_line` places the body, and `place_attachments` each annotation, as offsets from the line's origin, and `place_attachments` sets each block coordinate to the exact origin with its offset and the room the line's annotations take, clamped once.
  The `magnitude` census gains four fixed paragraphs that ask it, `block-origin-warichu`, `block-origin-warichu-vertical`, `block-extent-emphasis-vertical` and `block-extent-emphasis-warichu`, and grows by four requests; the uniform lines of `block-axis-past-the-edge` could not show it, since nothing on them stands back inside the range.
  The OCaml and Racket engines already answered all four as the Rust engine now does, and `crates/jlreq-core/tests/integer_contract_edges.rs` holds the two shapes in both writing modes.
  No conformance case, trace scenario, workload shape or fuzz seed reaches a block origin past the range, so no behavior-lock item and no suite expectation moved.
  The page also says what it holds an engine to along the block axis, that an attachment's block coordinate is held as every other is, that the half-size emphasis mark's block half is rounded up as its inline half is, that the facade's ruby size stays truncated as [em-fraction-rounding](docs/decisions/em-fraction-rounding.md) and ADR 0033 record, and why a ceiling is rounded up although it can then be passed by less than one unit; [frame-normalization](docs/decisions/frame-normalization.md) reports a line's frame diagnostics in the order of the clusters in the text, and it and [stacked-structure-geometry](docs/decisions/stacked-structure-geometry.md) record the engines' corrections as made.
- Every annotation the Rust engine sets — a ruby reading, an emphasis mark, a script, a reference mark — stands at its base's exact inline position with its offset from the base, clamped once, and every base it is centered on or distributed over is measured between exact positions, as [integer-contract-edges](docs/decisions/integer-contract-edges.md) now states.
  The page had exempted an attachment's inline position beside a base past the range, with no argument for it, and the exemption protected only the engines that set annotations from the positions their bases reported; it is gone.
  The engine had set each annotation from its base's clamped position and measured a base past the range, between two clamped positions, as nothing wide.
  So of four ideographs the first of which is 2,147,483,647 units wide, mono ruby `にほ` over the second and the third sets both reading characters at 2,147,483,647 where it set them at 2,147,483,397, and after an ideograph of 2,147,482,847 units and `の`, a three-character reading over the next ideograph starts at 2,147,483,597 where it started at 2,147,482,897.
  `place_line` keeps each cluster's exact inline position beside the one it reports, in `PlacedBody`, and `place_attachments` measures every base and sets every annotation from those exact positions.
  The `magnitude` census gains seven fixed paragraphs that ask it, one each for mono, group and jukugo ruby, a reading wider than its base, emphasis dots, a script and a reference mark, and grows to 5,838 requests, the census at that point to 276,693; the Racket engine answered all seven as the Rust engine now does, and `crates/jlreq-core/tests/integer_contract_edges.rs` holds the mono ruby, a reference mark and the reading that stands back inside the range.
  No conformance case, trace scenario, workload shape or fuzz seed sets an annotation beside a base past the range, so no behavior-lock item and no suite expectation moved.
  The OCaml engine is corrected from the page too: `place_line` in `engines/ocaml/lib/pipeline.ml` keeps each cluster's exact inline position beside the one it reports, and `ruby_attachments`, `emphasis_attachments` and `ornamented_attachments` set every annotation from those, where it had set an emphasis mark, a script, a reference mark and a reading anchored to a base past the range from the position the base reported.
  So the reading hanging back over `の` above starts at 2,147,483,597 where the OCaml engine started it at 2,147,483,397, and a reference mark three half-em characters wide over a base at 2,147,484,647 is reported at 2,147,483,647 where its first character was set at 2,147,482,897; the OCaml engine now answers all seven paragraphs as the other two do, where it differed at four.
- [frame-normalization](docs/decisions/frame-normalization.md) states `layout.frame-contradicts-advance` precisely — which classes, which frame, the half em rounded up, one report per such cluster before the line's own `layout.overfull` — because only the Rust engine reported it, and the `magnitude` census's em of one unit is the first request that asked the others.
  The OCaml engine is corrected from the section: `frame_contradicts_advance` in `engines/ocaml/lib/pipeline.ml` names a cluster of the five classes on the full-em frame whose advance is at most its half em, rounded up, which is exactly a cluster `frame_trim` takes nothing from, and `compose` reports each such cluster of a line, in the line's order, before the line's own `layout.overfull`.
  With both corrections the OCaml engine answers every `magnitude` request as the Rust engine does, where it differed at 1,364; no suite expectation and no behavior-lock item moved, since the suite asks neither edge and nothing under `crates/` changed.
  The Racket engine is corrected from the section as well: `frame-contradicts?` in `engines/racket/compose.rkt` names the same clusters, each recorded against the advance the caller supplied as its trim is, and every line reports its own before its `layout.overfull`, where the engine never reported the diagnostic.
  With the corrections above the Racket engine answers every `magnitude` request as the Rust engine does, where it differed at 1,703; no suite expectation and no behavior-lock item moved.
  Case `3.1.2/full-em-frame-without-room-for-space-is-reported` now pins the ordinary-scale boundary directly: a full-em opening bracket with a 100-unit advance at an em of 1,000 keeps that advance and reports one warning over its own byte range.
  The case grows the suite from 142 to 143 and adds one conformance behavior-lock item without moving an existing item.
- [stacked-structure-geometry](docs/decisions/stacked-structure-geometry.md) states how a warichu's part on a line is measured — its interior, where it divides, each subline's length with nothing after the character that ends it, and the part's advance — because the Racket engine counted the space after a subline's last character into the part, where the `construct-breaks` and `relaxation` censuses first put a closing bracket, a full stop or a Western word space there.
  The Racket engine is corrected from the page.
  `subline-measure` in `engines/racket/compose.rkt` measures a subline with nothing after the cluster that ends it and nothing for a Western word space at either of its edges, and `balanced-split` in `engines/racket/structure.rkt` takes a division whose second subline is no longer than the first before one whose second is longer, then the one whose lengths differ least, then the earliest, where it had weighed a longer second subline at twice its excess and so preferred it to a first subline longer by more.
  A boundary between two clusters of one warichu's part, its brackets included, is on neither the line nor either ladder, a part that ends a line takes nothing after it, and a cluster declared `warichu-bracket` is a bracket of its note only at the note's own first or last position.
  So `日` and a warichu over `」日` broken inside it make a first line an em and a half wide where it was two ems, `前（字。）後` and, on a measure of two ems, `前（字 ）後` put the closing bracket at 3,000 where they put it at 3,500 and 2,250, and `前（あいう、え）後` divides into `あいう` and `、え` where it divided into `あい` and `う、え`.
  The same measure settles the disagreement [line-edge-word-space](docs/decisions/line-edge-word-space.md) recorded at a subline's end: a closing bracket before a Western word space that ends a subline keeps its half em in the Racket engine too.
  The Racket engine now answers every `construct-breaks` and `relaxation` request as the Rust engine does, where it differed at 1,024 and at 14; no suite expectation and no behavior-lock item moved.

- [construct-break-refusal](docs/decisions/construct-break-refusal.md) is explicit about every construct and every kinsoku level, precisely enough for an engine to be corrected from the page alone.
  It states the refused set as a row for each of the nine constructs, a ruby's row asked of its runs; says that what a ruby answers between two runs, or a formula beside a math token, it answers for itself alone; defines §3.7.4's math token as one cluster whose text is one scalar value Appendix A lists in cl-17 or cl-18, by its own listings or, when it has none, its Wide or Narrow folding; and argues that no level of §C.3 reaches any of it, since a level lifts only what Table 2 prohibits and a construct's interior is not that.
  It also records where each engine stood: the Racket engine composed every such request, and at very loose broke between two occurrences of one character in a formula; the OCaml engine asked the scalar beside a boundary rather than the cluster.
- The Rust engine no longer divides an indivisible construct at the end of a ruby nested inside it.
  It subtracted a ruby's run boundaries from the depth of every construct around the boundary, so `日本` under a jidori of four cells, with a mono ruby of its own over each character and a mandatory break at 3, was set on two lines, and a mono ruby over the first digit of a tate-chu-yoko run let the run divide after it; both are refused now.
  The builder refuses a break inside a construct after every other check it makes rather than before the furiwake and tab-stop checks, and names the least refused offset rather than the first in the order the caller stated them, so a request with a second defect reports that defect.
- The published suite holds the refusal.
  `C.2-note-13/break-inside-a-tate-chu-yoko-run-is-refused` and `C.2-note-13/break-inside-a-horizontal-tate-chu-yoko-run-is-refused` state a break inside `12` set as a tate-chu-yoko run in `第12回`, vertically and horizontally, and join milestone M5 of both reference engines.
  `3.7.4/break-beside-no-math-token-is-refused` states breaks at 4, 2 and 3 in the formula `x=abc`, of which the one beside `=` is answered and the least refused is 3; `3.7.4/break-beside-no-math-token-is-refused-at-very-loose` states one between the two `x` of `y=xx` at very loose, the break the Racket engine took; `3.7.3/break-at-a-ruby-run-boundary-inside-a-jidori-is-refused` is the jidori above.
  The three join M8, and all five expect the `refusal` response.
  The suite grows from 134 cases to 139, and no other case's expected answer moved.
  The OCaml and Racket engines fail the five new cases until they are corrected from the reading, the OCaml engine because it refuses by exiting and the Racket engine because it composes; the censuses still find no difference, since none of them states a refused break.
  The OCaml engine is corrected from the reading and passes all five.
  `build` in `engines/ocaml/lib/paragraph.ml` decides the refusal after every other check it makes and names the least refused offset, and `Protocol.answer` writes it as the `refusal` response and goes on to the next request.
  A formula's math token is now the cluster's, one scalar value Appendix A lists in cl-17 or cl-18, which is the test that already set a formula's cluster one em wide: `a`, then `=` with U+0338 as one cluster, then `b`, under a formula with a break at 1, and a formula with a break after a proportional `b+`, are refused where the engine had accepted them and composed them without taking the break.
  A stated break that splits a cluster, which the OCaml engine had accepted and composed as though it were not stated, now ends the run, as the reading says every defect but the refused break does.
  The Racket engine is corrected from the reading too and passes all five, where it had composed every such request.
  `engines/racket/refusal.rkt` refuses a break by each construct's own row and names the least refused offset, `compose.rkt` asks it after every other check the engine makes and before it composes a line, and `protocol.rkt` writes it as the `refusal` response and goes on to the next request.
  A formula's math token is asked by one test, `math-token-class`, which already set a formula's cluster one em wide and charged a break on an independent formula line, and §3.6.3's cut before a tab sign asks the same refusal: the cut is now made beside a math token inside a formula that a ruby or an ornament stands over, where the engine had asked the class the construct gave the token and withheld the cut.
  Six defects the Racket engine had composed now end the run, as the reading says every defect but the refused break does: a break that splits a cluster, two breaks at one offset, constructs that cross and a furiwake whose splits do not match its columns, which `model.rkt` now refuses, and a tab stop outside the line or a stretch holding more tab signs than stops, which `tabs.rkt` refused in a function nothing had called.

- Under `kinsoku.relaxation_mechanism = reclassify`, the loose and strict levels' entry for the ideographic iteration mark (U+3005) is §C.2 note 1's reclassification and nothing more, as the entries for a prolonged sound mark and a small kana already were.
  With `kinsoku.iteration_mark_at_line_head` answering `permitted` or `replaced`, the Rust engine had relaxed both boundaries beside the mark on top of reading it as an ideograph, so at strict, the default level, a line could begin with `？`, `：`, `・`, `‐`, `ゝ` or a reference mark after `々`, and `№々` could be broken.
  Table 2's cl-19 cells now decide each of those, and `日々？`, offered a break after `日` and after `々` on a measure of two ems, is set `日` / `々？` where it was set `日々` / `？`.
  `matrix` still relaxes both boundaries, and very loose still relaxes the mark as an iteration mark (cl-09) under either answer.
  [line-break-relaxation-reach](docs/decisions/line-break-relaxation-reach.md), which had recorded the point as a disagreement between the engines, publishes the reading, argued from note 1's own "see the cells for ideographic characters (cl-19)", from strict's list being exactly the three things §C.2 notes 1 to 3 reclassify, and from very strict being defined as the level that applies none of them.
- No level breaks a line just inside a warichu's brackets, after its opening bracket (cl-28) or before its closing bracket (cl-29), which the Rust engine did wherever the level relaxed the character on the other side.
  `前（（注）後` at very loose, with a warichu over `（（注）`, ended a line with the warichu's opening bracket, by the identical-pair relaxation, and `前（注？）後` began one with the warichu's closing bracket, because very loose lists the question mark.
  Both boundaries are now among the prohibitions §C.3 holds at every level, beside the four it names: §3.4.2 introduces cl-28 and cl-29 as the brackets that enclose the note, §A.28 and §A.29 list only characters §A.1 and §A.2 list as cl-01 and cl-02, and §3.1.8 and §3.1.7 state their line-end and line-head prohibitions in the sentences that state cl-01's and cl-02's.
  [line-break-relaxation-reach](docs/decisions/line-break-relaxation-reach.md), which had recorded this as a disagreement too, publishes the reading; the boundaries outside the note, before its opening bracket and after its closing one, still break where a level relaxes the character beside them.
- The published suite names all twenty-three policy questions, and holds both readings above.
  `C.2-note-1/iteration-mark-before-a-question-mark/reclassify` and `C.2-note-1/iteration-mark-before-a-question-mark/matrix` carry `kinsoku.relaxation_mechanism`'s two answers at `日々？`, and join milestone M3 of both reference engines; `3.1.8/warichu-opening-bracket-ends-no-line-at-very-loose` and `3.1.7/warichu-closing-bracket-begins-no-line-at-very-loose` set `前（（注）後` and `前（注？）後` on a measure of 3,500 with a break offered before the note and one just inside its bracket, `前` / `（（注）後` and `前` / `（注？）後`, where the Rust engine had broken inside the note, and join M8.
  The suite grows from 130 cases to 134, and no other case's expected answer moved.
  [policy-answers-without-a-case](docs/decisions/policy-answers-without-a-case.md) records the question as resolved, and corrects its own account of where the two answers part: after a prolonged sound mark or a small kana as well as before one, so `ー？` at loose or strict is one line under `reclassify` and two under `matrix`.
  The OCaml engine is corrected from the reading: `common_prohibition` in `engines/ocaml/lib/pipeline.ml` states the six common prohibitions, cl-28 and cl-29 among them, and `break_is_legal` asks it before any level's list, and `c_3_relaxes_boundary` relaxes the boundaries beside U+3005 at loose and strict under `matrix` alone.
  It passes all 134 cases, where it failed the reclassify case and the two warichu cases, all eleven censuses agree with the Rust engine at every request, and its own tests hold both readings and fail with either rule reverted.
- The Racket reference engine relaxes what each of §C.3's levels lists and nothing else, and answers the three groups of coordinates [line-break-relaxation-reach](docs/decisions/line-break-relaxation-reach.md) settled against it.
  At very loose it relaxed every prohibition but the common ones, so two different grouped numerals (`12`), two different unit symbols (`℧Ω`), a unit symbol beside a Western character (`℧a`, `a℧`), a Western character before a grouped numeral (`a1`) and U+3033 before U+3035 under `spacing.inseparable_kind = member` were broken; they now stay together, and two occurrences of one character (`11`, `℧℧`, `aa`) still break.
  For the same reason a grouped numeral before a Western character under `kinsoku.grouped_numeral_before_western = unbreakable`, and a boundary at a formula's edge that §3.7.4 does not open between two classes the list does not name, now stay together at very loose, as they do at every other level.
  It exempted every class a construct gives from every level, so a boundary Table 2 prohibits beside a reference mark, an ornamented or ruby character complex, or a warichu's bracket at the note's outer edge never broke where the level relaxes the character on the other side; `・日` with a reference mark over `日` at loose, `日‐` with ruby over `日` at loose and `№（字字）後` before the warichu at very loose now break.
  The two boundaries just inside a warichu's brackets, which the exemption had held, are among the six common prohibitions `common-prohibition?` in `engines/racket/kinsoku.rkt` states.
  No suite expectation moved and no case was added: the engine passes all 134 cases, all eleven censuses still find no difference from the Rust engine, and its own tests hold each rule and fail with it reverted.
- An entry of §C.3's loose or strict list that names a character — the middle dot U+30FB, the two pairs of leaders, the ideographic iteration mark U+3005 and the percent sign — relaxes that character only where it has, on the line, the class the list names it in, and §C.2 note 1 asks U+3005 as an ideograph only where it is an iteration mark (cl-09).
  The Rust engine relaxed each by its code point, so a character a construct had classed as a reference mark or as an ornamented or ruby character complex was relaxed as though it were bare, and U+3005 under a construct was asked as an ideograph.
  `日々` with a reference mark over `々` broke at loose, strict and very loose wherever `kinsoku.iteration_mark_at_line_head` lets the mark lead, and set the reference mark at a line head; `々？` with emphasis dots over `々` broke under `kinsoku.relaxation_mechanism = matrix` at loose and strict; `日・`, `日％` and `日%` with a reference mark over the second character, and `・？` or `№・` with any construct over the dot, broke at loose.
  None of them breaks now, and neither do `……` and `‥‥` with a reference mark over the second character at loose, or `〳〵` with one over `〵` at very loose under `spacing.inseparable_kind = mark-family`, which the Rust engine relaxed by their code points.
  U+FF65 HALFWIDTH KATAKANA MIDDLE DOT is the loose list's middle dot, as U+FF05 was always its percent sign, so `日･` and `･？` now break at loose.
  [line-break-relaxation-reach](docs/decisions/line-break-relaxation-reach.md) argues it from the Japanese text of the lists, which names each such entry as a member of its class — 中点類（cl-05）の中点 and its three siblings — and from Appendix A's opening note on compatibility counterparts.
- At very loose, two occurrences are the same character for the identical-pair relaxation when their clusters hold the same text, code point for code point, whatever class either has; no Wide or Narrow form is read as its counterpart and nothing is normalized.
  The Rust engine compared single code points, so two clusters of `e` and U+0301, or of `1` and U+FE0F, stayed together at very loose; they now break, as two U+00E9 always did.
  A fullwidth form beside its Latin counterpart, `ＡA` or `１1`, and U+00E9 beside `e` with U+0301, stay together, as they did.
  [line-break-relaxation-reach](docs/decisions/line-break-relaxation-reach.md) had left the definition unstated and claimed the engines agreed where they did not; it now states it, argues it from Appendix A's note on why the counterparts are encoded apart, lists every coordinate where the engines differed, and says what its sweeps covered.
  No suite expectation moved and no case was added, and no behavior-lock item moved; the Rust engine's own tests hold both readings.
  The OCaml engine, which had answered every one of these coordinates as the Rust engine did, is corrected from the reading the same way: `c_3_relaxes_boundary` in `engines/ocaml/lib/pipeline.ml` asks each named character's class and takes the identical pair from the two clusters' text, and `reclassified_break_class` reclassifies U+3005 only from cl-09; its own tests hold both readings and fail with either rule reverted.
  The Racket engine is corrected from the reading at the coordinates where it differed from the other two: `same-character?` compares the two clusters' text rather than the keys its classification folds, so `ＡA`, `AＡ`, `１1` and `1１` stay together at very loose; `relaxed?` asks the class of U+30FB, U+3005 and the percent sign as it already asked the leaders'; and `reclassified` asks U+3005 as an ideograph only where it is cl-09.
  Its tests hold both readings and fail with each rule reverted, and it answers every coordinate the reading moved as the Rust engine does.
- No rule a line head answers sets a character before the line's origin any more, which every engine did at three line heads with no diagnostic.
  Under Table 3, the reduction table of the default profile, a line that opens at a Western word space took back the half em before an opening bracket, or the quarter em before a middle dot, that the space had taken with it: `A 「ああ` with a mandatory break after `A` on a measure 100 short of its second line's 2,500 set the bracket at −100 and reported a line exactly the measure wide.
  The one em a sentence-final `？` carries to a line head did the same under Tables 3 and 4 before a middle dot, and justification opened the boundary after it, so a line that §3.1.6 sets tentsuki began 1,375 units in.
  Under `spacing.line_head_opening_bracket = pattern-3` a first-line indent below half the em of an opening bracket at the paragraph's head set the bracket before the origin, half an em before it with no indent at all.
  [nothing-before-the-line-head](docs/decisions/nothing-before-the-line-head.md) publishes the reading, argued from §3.8.1, §3.8.2 and the terminology's line head, 字下げ and 天付き: the boundary after a line-head Western word space or a line-head one em is the line head, where neither Appendix D nor Appendix E offers anything, and pattern ③'s first-line indent is max(0, *I* − *h*).
  A line that cannot give back enough is set as wide as it is and `layout.overfull` reports it, and the search breaks elsewhere wherever the caller allowed it.
  [line-edge-word-space](docs/decisions/line-edge-word-space.md), [sentence-final-one-em-realization](docs/decisions/sentence-final-one-em-realization.md), [line-head-opening-bracket](docs/decisions/line-head-opening-bracket.md) and [tate-chu-yoko-spacing-sources](docs/decisions/tate-chu-yoko-spacing-sources.md) now say the same.
- Reduction beside a tate-chu-yoko run cannot take back space that §3.2.5 never set, while expansion may still open the boundary opportunities Table 6 states.
  A cl-30 run before a middle dot under Table 3 had been shifted a quarter em into the dot in all three engines; the gap now stays at zero and an overfull line reports its actual extent.
  A tab sign of the line is §3.6's spacing mechanism rather than a character adjacency, so neither Table 1 nor either adjustment ladder now contributes a separate site at either boundary touching it; justification therefore keeps the target string at its exact stop.
  A U+0009 stacked off the outer line inside a vertical tate-chu-yoko, warichu or furiwake retains its ordinary adjacency, while one inside a jidori remains a line tab and the jidori still occupies exactly its declared cells.
  [tate-chu-yoko-spacing-sources](docs/decisions/tate-chu-yoko-spacing-sources.md) publishes the shared reading, and the Rust, OCaml and Racket tests hold its reduction, expansion and tab-stop consequences.
- The Rust search measures a line that opens with a sentence-final mark's one em as it sets it.
  Its prefix index counted the em's width at the line head, so `日日？　日日日` with a line-head em after `？` was costed one em too wide and could be set on more lines than the arrangement of least cost; the OCaml and Racket engines measure each line as they set it and never did.
  Its pruning floor counted the em too, and now counts it at zero as it counts a Western word space.
  With the two line heads above withdrawn no line is narrower than its clusters' own advances, so the floor is those advances again and the allowances [line-break-cost](docs/decisions/line-break-cost.md) had stated for them, and the index that held them, are gone.
  `no_line_is_narrower_than_the_floor_the_search_prunes_on` holds every span of those line heads to the floor, and the pruned search is still held to the full one over six thousand generated paragraphs, now with sentence-final ems among them.
- Suite: 127 cases become 130.
  `3.8.1/line-break-cost/pruning-keeps-a-first-line-narrower-than-its-clusters` is replaced in milestone M1 by `3.1.5/nothing-before-the-line-head/pattern-3-under-a-first-line-indent-below-half-an-em`, because its paragraph no longer has a first line narrower than its clusters: `「亜以宇` is now set `「亜` | `以` | `宇`, and the pruning it witnessed is held by the unit tests above.
  The new case sets `「日日` under `pattern-3` with a first-line indent of 250 with the bracket at 0, where it had been at −250.
  `3.8.3/nothing-before-the-line-head/opening-bracket-after-a-line-head-word-space` (the paragraph above, overfull at 2,500 with the bracket at 0) and `3.8.3/nothing-before-the-line-head/middle-dot-after-a-line-head-one-em` (`日？　・日日` under Table 4, the dot at 0 where it had been at −75) join milestone M2, and `3.8.4/nothing-before-the-line-head/no-space-opens-after-a-line-head-one-em` (`日日？　日日日日`, three lines, the second opening its 900 after the ideographs only) joins M3.
  No other case's expected answer moved.
  The OCaml engine is corrected from the reading: `sets_nothing_at_line_head` in `engines/ocaml/lib/pipeline.ml` names the two clusters once, the reduction and expansion sites collect nothing at the boundary after either at a line head, and `line_head_indent` sets pattern 3's first-line indent at max(0, *I* − *h*).
  It passes all 130 cases, all eleven censuses agree with the Rust engine at every request, and its own tests hold each of the three line heads and fail with its rule reverted.
  The Racket engine is corrected from the reading in turn: `sets-nothing-at-line-head?` in `engines/racket/compose.rkt` names the two clusters once, `reduction-sites` and `expansion-sites` collect nothing at the boundary after either at a line head, and `head-contributions` in `engines/racket/spacing.rkt` sets pattern 3's first-line indent at max(0, *I* − *h*).
  Its half em under pattern 2 is the same *h*, half the bracket's em rounded up, where it had been rounded down, so a bracket of an odd em stands one unit further in; no case or census asks an odd em there.
  It passes all 130 cases, and its own tests hold each of the three line heads, and patterns 2 and 3 at an odd em.
  All eleven censuses agree with the Rust engine at every request, the 48 it had differed at included: the 46 `pattern-3-break` requests of cl-01 and cl-28 in the `policy` census, and `cl-24+cl-01` and `cl-26+cl-01` `rotated-break` in the `vertical` census.
  The Racket change moves no behavior-lock item and no suite expectation.
- Behavior lock, conformance half: the replaced case's item is gone, the four new cases are four new items, and `suite/3.1.6/sentence-terminator-one-em-is-not-carried-to-the-next-line-head` moved in its trace alone — the search now costs its second line `　日` at the 1,000 it is set at, a last line 1,000 short, (0, 518,400), where it had costed it at 2,000, and no longer stops weighing at the paragraph's head on a floor that counted the em; its answer did not move.
  Facade half: `example/facade/policy/book_2020` moved: the book profile's pattern 3 with no first-line indent had set the example's opening `「` 8 px before its line and spread the 8 px over the line's boundaries, and it now stands at the origin with the line exactly its measure and nothing opened; the lines break where they did.
  No other item moved.
- `layout.widow` cites §3.5.4, widow adjustment of paragraphs, where it cited §3.1.9, which states the space after a closing bracket, a full stop or a comma at the line end and nothing about how many characters a last line holds.
  The address is what the conformance protocol carries as a diagnostic's `jlreq`, and the suite had written the wrong one into the expectation of `3.5.4/widow-is-never-bought-with-an-overrun`, from which both reference engines had copied it; the trace's `widow.pass` cited §3.5.4 for the same decision the whole time.
  [widow-threshold](docs/decisions/widow-threshold.md) adds question 5, which states the diagnostic exactly and argues the address from §3.5.4's first sentence and ADR 0013.
  That case's expected diagnostic is now `{"code": "layout.widow", "jlreq": "3.5.4", "range": [6, 9], "severity": "warning"}`, no other expectation moved, and the suite still has 127 cases.
  The OCaml engine is corrected from the reading: its `layout.widow` cites `3.5.4`, it passes that case and every other case of the suite, and its own tests hold the whole diagnostic, a warning over the last line's range citing §3.5.4.
  The Racket engine is corrected from the reading in turn: its `layout.widow` cites `3.5.4`, it passes that case and every other case of the suite, and the widow census still finds no response it answers differently from the Rust engine, now with every one of its widow diagnostics citing §3.5.4.
  Its own tests hold the whole diagnostic, on a paragraph of two lines whose minimum no arrangement of two lines can meet and on a paragraph of one line short of its minimum, which the reading's question 2 says has a widow and which no conformance case carries yet.
  The Racket change moves no behavior-lock item and no suite expectation.
- The class of mistake is closed rather than the one address fixed.
  Every diagnostic code the core reports is now declared once, with the one address it cites, and no site that raises a diagnostic states an address of its own.
  `docs/error-codes.md` publishes that address in a JLReq column of the diagnostics table, `crates/jlreq-core/tests/trace_addresses.rs` holds every core diagnostic to that column and to a word the heading `spec/derived/rules.tsv` gives the cited section must contain, as it already held the trace's construct events, and `crates/jlreq/tests/error_reachability.rs` holds what the facade reports to the same column.
  A code that test's own list of headings does not name fails it, and `xtask repository` now also reads `crates/jlreq-core/src/layout.rs`, where the codes are declared, so a new code cannot reach the source without reaching the table.
  Behavior lock, conformance half: `suite/3.5.4/widow-is-never-bought-with-an-overrun` moved, by the address in its response and in the diagnostic's rendering, and nothing else did.
  Facade half: `seed/region_flow/four-lines.bin` and `seed/region_flow/overfull.bin` moved, because the block-axis diagnostics they record no longer cite §3.5 (see the entry under Changed); with that address put back neither moves, so the address is the whole of their change.
- The line-break search no longer skips the arrangement of least cost where a line's head is narrower than the characters on it.
  After weighing a start for a line end, the search stops weighing earlier starts once a floor on their width runs further past the measure than the best arrangement found so far, and that floor was the sum of the own advances of the line's clusters but the last, which left out two heads that set a line narrower than that.
  Under `spacing.line_head_opening_bracket = pattern-3`, a first-line indent below half the em of an opening bracket at the paragraph's head puts the first line's head indent below zero; and under Table 3, a line that starts with a Western word space leaves the half em before an opening bracket, or the quarter em before a middle dot, for reduction to take although the line never set it.
  The paragraph `「亜以宇` under `pattern-3` with no first-line indent, `「` on the proportional frame at 100 and the rest at 100, 1,100 and 100 on a measure of 1,000, fits on one line 900 wide and was set as `「亜以` | `宇`, 200 and 900 short.
  [line-break-cost](docs/decisions/line-break-cost.md) now states the floor a search may prune on: each start's own-advance floor less its allowance, the amount the pulled first line and the line-head word space take below it, with why nothing skipped on it could have been kept.
  The search prunes on that floor and `Fact::SearchBoundStop::minimum_width` reports it; the OCaml and Racket engines weigh every contender and already answered as the full search does.
  A test-only switch runs the search without pruning, and a unit test holds the pruned search to it candidate by candidate over that paragraph and six thousand generated ones mixing narrow and enlarged brackets, line-head word spaces, middle dots, every profile, bracket pattern and reduction table, hanging and both preferences; the generated paragraphs alone fail it at either head without its allowance.
  `3.8.1/line-break-cost/pruning-keeps-a-first-line-narrower-than-its-clusters` pins the paragraph above, in milestone M1 of both reference engines, 126 becoming 127, and no existing case's expected answer moved.
  Behavior lock, conformance half: the new case is one new item, and no existing item moved; facade half: no item moved, so no locked request, trace or work count prunes differently.
  The eleven-kind census of the time, run again, records zero differences among the three engines over every one of its requests, as before.
- The conformance runner no longer blames an engine for a panic of its own.
  Its no-progress watchdog judges an engine by one activity mark, which the runner moves after every request it writes and every response it reads, and a runner thread that panicked while holding that mark poisoned the lock around it.
  From then on the writer and the reader silently stopped moving the mark, and the watchdog read a mark it could not lock as a whole timeout old, so `run` stopped at once with `engine made no stdin/stdout progress for N second(s)` about an engine that may well have been answering.
  Every reader and every writer of the mark now stops the run on a poisoned lock with a typed failure of its own, and `run` exits with status 2 and `runner fault: a runner thread panicked while holding the watchdog's activity mark, so the engine's progress can no longer be judged`.
  The exit status is the one it was and only the message is new; `docs/design/conformance.md` and the runner's README now count a fault in the runner itself among the causes of status 2.
  A unit test poisons the mark and holds the writer's, the reader's and the watchdog's reading of it to that failure.
  No behavior-lock item and no suite expectation changed, because the protocol carries neither the watchdog nor the runner's own messages.
- A proportion stated for a ruby size or a glyph scale is held as its nearest 720th of the em, as `RubyScale::try_new` always said, and a tie takes the larger.
  `RubyScale::try_new` and `GlyphScale::try_new` truncated the `f32` product of the proportion and 720 instead, so every proportion whose product ended in a half or more was held one 720th small.
  A third written as `0.3333333` was 239 units of 1/720 em rather than the 240 of `RubyScale::THIRD`, and `0.99999994`, the largest `f32` below one, narrowed by a 720th a character `GlyphScale::NONE` leaves alone.
  The rule is now `max(1, floor(720 × v + 1/2))` on the exact value `v` of the `f32`, published as the reading [em-fraction-rounding](docs/decisions/em-fraction-rounding.md), which argues it and the tie from §3.3.3.
  It is taken on the exact value and not on the rounded `f32` product, which lands on a half the exact value lies below at 404 of the `f32` values from above zero to one: `0.5534722` is 398.4999990 units and is held as 398, where rounding its `f32` product would give 399.
  The ties are the sixteen odd thirty-seconds, and 1/32 is now 23 units rather than 22.
  A Kani harness in `crates/jlreq/src/units/kani_laws.rs` proves the rule for every `f32` above zero and at most one, and that a tie and a corrected product are among the inputs it is proved for.
  The conformance protocol carries no stated proportion, so no suite case, milestone or reference engine changes, and the behavior lock was re-blessed with `JLREQ_BLESS=1` without either lock file changing: no locked item states a proportion whose 720th moved, since its one ruby scale is the constant `RubyScale::THIRD` and the replay bundles state their scales in 1/720 em units already.
- A positive length that rounds to no subpixel is refused where it is passed.
  `LayoutOptions::try_new`, and every other constructor or setter taking a length that must be positive — the line extent, the font size of a document or of a span, a tab stop, a region's extent — refused zero and below and accepted every value above zero, including the ones below half a 26.6 subpixel, `1/128` of a unit, from the smallest subnormal `f32` up to `0.0078124995`.
  Such a length was held as `0`, read back as `0.0` from the getter, and failed only at layout time, as the core's `input.invalid-size` or as a line extent error, far from the option that caused it.
  It is now `LayoutError::InvalidOption` naming that option, with the message the same check already gave for zero; `1/128` itself rounds up to one subpixel and is accepted, and nothing the behavior lock holds changed.
  Kani found it, and `just kani`, a required CI job from now on, keeps it found: a harness in `crates/jlreq/src/units/kani_laws.rs` proves for every `f32` that an accepted positive length is at least one subpixel and that exactly the values from `1/128` to the 26.6 ceiling are accepted, and `xtask kani` holds Kani's report to every assertion and cover the harness states.
- A system font match whose synthetic skew no renderer can draw is refused where it is registered.
  `FontLibrary::register_system_family` (the `system-fonts` feature) quantized the skew angle fontique asks the renderer to apply to 26.6 degrees with no check, and fontique reports that angle through an `i8`, so anything from −128 to 127 degrees could reach `FontSynthesis::skew` — a right angle, whose shear has no value, or an angle past one, which a renderer draws as a different slant (`100` as `-80`) — and only fontique's choice of `i8` kept out a non-finite angle, or one of `2^26` or more, which the conversion would have held as an unrelated value.
  The angle held, the nearest 1/64 degree, must now be strictly inside a right angle either way: a reported angle is accepted exactly when its magnitude is below `90 - 1/128`, the largest held angle is `89.984375` degrees, and one below half a sixty-fourth is held as no skew.
  Any other skew refuses the match with `LayoutError::InvalidOption` naming the new `OptionKind::SyntheticSkew`, under the existing `layout.invalid-option` code — the refusal a variation value from the same match already gets — rather than clamping it or dropping it and registering a face drawn other than the match described.
  fontique 0.11 asks for `14` degrees for every italic or oblique it synthesizes for this library's requests, which is held as before, so no match this library could register before is refused now.
  [docs/decisions/synthetic-skew.md](docs/decisions/synthetic-skew.md) publishes the reading: JLReq composes on the character frame (§2.1.2) and never asks for a slanted face, so a skew changes no advance, space or break, and the domain is where the renderer's shear exists.
  The conformance protocol carries no font and the behavior lock leaves out the host-dependent `system_fonts` example, so no suite expectation and no lock item changed, and no reference engine has anything to correct.
  `kani_laws::a_held_skew_is_strictly_inside_a_right_angle` proves for every `f32` that exactly those angles are accepted and that each is held strictly inside a right angle, which also closes the one caller of the 26.6 conversion no check guarded.
- An eleventh census kind, `policy`, and the two defects it found on its first run.
  The other ten compose under `jlreq-2020`, so nothing they ask reaches an answer no profile selects — which is exactly where the two Racket defects found by hand this cycle lived.
  `policy` asks every ordered class pair under every permitted answer the profile does not already give, set, broken and justified: 49,197 requests, and the whole cross product rather than a sample, because a question that changes nothing anywhere is as cheap to ask at five hundred coordinates as at one and a question that changes something at exactly one coordinate is the case a sample misses.

  It found that the Racket engine returned a different optimum from the other two whenever
  two arrangements cost the same. Two of the three relax a backward search over nodes and
  state the tie rule as "the earliest start that reaches a break at equal cost wins"; the
  third searched forward over suffixes and took the earliest *first* break, which is a
  different rule. Under `spacing.line_head_opening_bracket = pattern-2` a closing bracket
  followed by an opening one on a measure of one em is an exact tie, and it split a
  paragraph that fits on one line. Its search is now the same shape as the other two, and
  `docs/decisions/adjustment-preference.md` states the rule for all three: the arrangement
  whose last line begins earliest, which is the one with fewer lines.

  The census, eleven kinds at the time, found zero differences among
  the three implementations.
- The Racket engine never read `adjustment.preference`, so it answered every paragraph as `least-adjustment` while the other two honored `even-texture`.
  Nothing could see it: no conformance case named the question and no census kind selects anything but `jlreq-2020`.
  It now reads it, and seven new cases name the three questions that had none.

  Those three had been recorded in `docs/decisions/policy-answers-without-a-case.md` as "a
  behavior and no input found" after a generated sweep turned up nothing. The sweep was
  wrong three different ways, and the page now records each: two of the questions were asked
  at coordinates their answers never reach (a grouped numeral is cl-24 only on the half-em
  frame with the role stated), the Japanese/Latin ceiling needs a **second** expansion site
  on the line before `half-em` and `third-em` can differ at all — §3.8.4 step (d)'s own
  "a，b，cに加え" hands the remainder straight back to the boundary step (b) just capped —
  and `adjustment.preference` cannot be swept for, because doubling every non-last square
  scales two arrangements equally and the two answers only order them differently across a
  charge the doubling does not scale. The decision trace is what turned the second one from
  a sweep into a derivation.

  The suite now names twenty-two of the twenty-three inventoried policy questions.
  The one that remained, `kinsoku.relaxation_mechanism`, had an input its two answers set differently and no case; the iteration-mark cases at the head of this section now name it, and [policy-answers-without-a-case](docs/decisions/policy-answers-without-a-case.md) records how.
  The enum that selected no behavior was given one later in this cycle, under `adjustment.expansion_order` above.
- §3.1.6's one em after a sentence-final dividing punctuation mark is one em however it was written.
  The section's own first Note says implementations use a full-width ideographic space (cl-14) *for* that em; the composer charged its own em beside such a character and set **two**, at a coordinate the specification states one for.
  The character is now read as the em it is, and §3.1.6's own line-end rule — "do not carry over the one em space usually appended after the dividing punctuation marks to the line head of the next line;
  the line in this case should be set tentsuki" — is now a statement about that character too, so a wrap after the mark no longer indents the next line by an em.
  The reading is published as `docs/decisions/sentence-final-one-em-realization.md`, all three engines were moved by it, and `3.1.6/sentence-terminator-one-em-is-the-authors-ideographic-space` and `3.1.6/sentence-terminator-one-em-is-not-carried-to-the-next-line-head` measure both halves.
- The Racket engine had answered seven coordinates of §3.1.6 differently from the other two since the day it was written, and nothing could see it: the census stated no cluster role,
  so not one of its requests ever put a sentence-final mark against a class.
  It withheld §3.1.6's one em wherever Table 1's cell already carried a term, which the specification's own exception disproves — JLReq withdraws the em before a closing bracket (cl-02), whose cell is blank, so a rule that only spoke at blank cells would fire at exactly the coordinate the section names as the place not to.
  The `spacing` census now states both of §3.1.6's roles on every ordered class pair and the `break` census states the sentence-final one at all four kinsoku levels; and three engines answer every census request identically.
- A line no longer gives back a space it never set.
  JLReq does not set a Western word space at the line head, and the composer already returned zero for its advance, but the reduction ladder went on offering that same space's full width as room to give back.
  A line short of its measure took the width twice: the cursor stepped behind the line's own origin, the cluster after the space was placed **before** it, and the line then reported exactly the measure — so `layout.overfull` stayed silent about a line whose text ran past it.
  The expansion side had refused to expand a line-head space since it was written; the reduction side now says the same — in the ladder, in the search index, and in both independent reference engines, which had the same gap.
  The Racket engine had it in writing, restoring the space's original width before asking what could be reduced; the three-engine census is what found it, after the other two were corrected.
- `input.furiwake-empty-subline` could not be produced by any input.
  The split-count guard ran first, and a split is a break that has already been held to a cluster boundary, so "exactly one split between adjacent sublines" implied "every subline holds a character" and the second guard was dead.
  Asked in the other order both are reachable and the caller gets the better sentence first: three columns over two characters is the mistake, and a split count that does not match is its consequence.
  Found by the new reachability witness.
- Three trace events cited the wrong rule.
  A warichu and a furiwake both cited §3.3.2,
  "Choice of Base Characters to be Annotated by Ruby", and a tate-chu-yoko cited §3.2.4, the method for full-width Latin letters; the correct sections — §3.4.1, §3.7.2 and §3.2.5 —
  were what the conformance suite had been citing the whole time.
  `xtask vocabulary` held every trace address to one the specification numbers, which catches an address that resolves to nothing and not one that resolves to the wrong rule.
  `crates/jlreq-core/tests/trace_addresses.rs` is the check that does: an event naming a construct must cite a section whose own heading in `spec/derived/rules.tsv` names that construct.
- A caller's declared frame now reaches the geometry and not only the classification.
  §3.1.2 makes commas (cl-07), full stops (cl-06), opening brackets (cl-01), closing brackets (cl-02) and middle dots (cl-05) half-width and states the amount added beside each to make them "appear as if they were intrinsically full-width", so a font reporting one em has that amount **inside** the advance.
  The composer added a second one: a systematic half em at the five commonest punctuation classes in Japanese, on every input declaring the ideographic frame.
  Composition now works in the geometry §3.1.2 states —
  the amount is subtracted, split across the sides that section puts it on, and reported through `Line::trims` — so the same text declared on either frame reaches identical placements, identical trailing and identical extent.
  A frame that contradicts its own advance is now reported as `layout.frame-contradicts-advance` instead of being silently absorbed; a caller's measurement is still never rewritten to fit a declaration.
  Three consequences moved with it, each found by the three-engine census: a ruby overhang is bounded by the character it hangs over rather than by the caller's advance, which is §3.3.8's own "must not go beyond the … itself" and had no implementation in two of the three engines; §3.5.4's widow is now bought by shortening the line before it, in a second arrangement taken only where it satisfies the minimum with the same number of lines, so a paragraph no longer buys a widow off past its own measure; and a structure's members are normalized like the ordinary text they are.
  The reading is published as `docs/decisions/one-geometry-and-the-widow.md`, and all three implementations agree at every census request afterwards.
- The mutation ledger's own first paragraph is now a gate.
  `[baseline]` and `[[release_result]]` were read by nothing, so "release gates require both counts to be zero" was a sentence rather than a check, and the facade had no release result at all —
  its two equivalent-mutant exclusions sat without an audit behind them.
  Three statements are held now: every package `just mutants` runs over carries a result, every result reports no missed and no timed-out mutant, and each result's `equivalent_excluded` is the number this ledger proves for that package, which ties an audit to the exclusions it ran with.
- The facade's audit, run to satisfy it, found a real gap: `Report::is_sound -> bool with true` survived the whole suite.
  Fifteen assertions read `is_sound()` and every one read it in the true direction, so all fifteen would have passed vacuously against a broken one.
  `an_unsound_layout_says_so_in_both_directions` is the witness.
- A rendered decision trace can be read back.
  `jlreq.trace/1` was a write-only format, so a golden that moved reported itself as two differing blobs and left a reader to diff a wall of text by eye — where a reordered adjustment ladder and one different surcharge look alike.
  Both golden suites now say which families moved, how many events each gained or lost, and the first line of each that changed, before printing anything.
- `SpanStyle::with_scale` narrows or flattens a span's characters against the size they are declared at — the two shapes the trade calls 長体 and 平体.
  JLReq names neither, and `GlyphScale` states that in its own documentation: this is the two-number channel ADR 0033 built for ruby, offered on an ordinary span.
  ADR 0027 excluded it until that contract change was designed on its own terms, and it now is; nothing downstream needed a new rule,
  because the advance narrows with the em and Appendix B's amounts are already taken "with respect to the corresponding character size".
- `DocumentBuilder::ruby` with `RubyOptions::with_scale` sets one reading at a size of its own.
  `LayoutOptions::ruby_scale` answers once per document, and §3.3.3 names two sizes — the half em it calls the principle, and 三分ルビ — so a document that mixed them could not say so.
  A run that declares no size is still the policy's, which is ADR 0019's third precedence rule; ADR 0033 recorded this as the next thing to do.
- `spacing.inseparable_kind` is a twenty-third published policy question, with `InseparableKind` as its typed enum.
  §E.2 note 4 opens a quarter em "between two consecutive inseparable characters (cl-08) which are of different kinds" and never defines 種類 over a six-member set whose members are visibly not alike; the two answers part at exactly six ordered pairs, and `docs/conformance-deferrals.toml` recorded that those cells could not be published until a policy-selectable home existed.
  It is asked where the partition is computed rather than at each of the two sites that turn on the word, so that §E.2 note 4's expansion and §C.3's very-loose relaxation read 種類 the same way.
- §E.1's own Table 5 exception is implemented.
  "A quarter em space by default, which is expandable … to a maximum of a half em space.
  **However if Table 5 … is adopted as the method of inter-character spacing reduction for line adjustment, this quarter em space shall not be expanded.**" No engine implemented it, and `docs/decisions/expansion-ladder-scope.md` had proposed adding a row to the policy inventory; a `shall not` is behavior rather than a policy, so it is a cap on the expansion ceiling instead.
  The cap is applied to the *resolved* ceiling, because §3.8.4 step (b)'s Japanese/Latin choice replaces the table's own ceiling rather than narrowing it — a cap on the table value alone is silently ignored at exactly the nine coordinates step (b) names.
  It also settled a question the three engines had never had to agree about: §E.1's fourth step does not level its residue over a boundary whose own ceiling is already reached.
- §3.1.4's two halves are recorded as a defect.
  The English includes the mid-line half em after a full stop and then excepts every full-stop amount, naming one space on both sides of one `except`; the Japanese scopes it by position instead — excluding the mid-line amount, including the line-end one — and is what the captured reduction tables agree with.
  `docs/conformance-deferrals.toml` had named this as work for a later round.
- The Racket reference engine read `spacing.line_end_full_stop_comma = jis` as solid after a full stop as well as after a comma.
  §B.2 note 6 states the alternative in so many words — JIS X 4051 keeps a half em after the full stop (cl-06) and sets only the comma (cl-07) solid — so the answer is a different rule for each class rather than one rule over both.
  The census never reached it because every census kind that existed then composed under `jlreq-2020`; the first conformance case to use another preset found it, and the `policy` census added later in this cycle is the one that asks other answers at scale.
- A warichu or furiwake in a bidi-reordered line no longer lays its lanes end to end and runs past the measure.
  The facade walks a line's cells in visual order with a cumulative cursor and a lane restarts *behind* its predecessor, which the cursor can only take while the two cells are still adjacent in the walk — and reordering cell by cell is free to separate them.
  The reordering now runs over **units**: a run of consecutive cells belonging to one construct is one object on the line, takes one bidi level, and has its own cells expanded in logical order inside it, which is what an atomic inline object means in the bidi algorithm.
  A line holding no construct is one unit per cell and reorders exactly as before.
  `docs/adr/0031` had concluded from two failed attempts that this needed the cursor model replaced by absolute placement; it did not, and the facade fuzz target's exemption for the shape is gone.
- A line's annotation is drawn inside the room that line reserved for it.
  The room used to be reserved after the line's text while the annotation was drawn before the line's origin,
  which is self-consistent only while consecutive lines carry equal annotation extent — the arrangement every fixture and every conformance case happened to be in.
  A bare line followed by an annotated one had the second line's ruby, emphasis dots, reference mark or superscript **drawn over the first line's characters**, with no workaround available to a caller, and the first line's own annotation fell outside `TextLayout::bounds`.
  The reading is published as `docs/decisions/annotation-inside-the-line-box.md`, all three implementations were moved by it separately, and the three-engine census agrees at every request afterwards.
  `jlreq_core::verify` gains `attachment-escapes-its-line`,
  which states it for every layout rather than for the combinations a sweep reaches.
- The construct §3.7.2 calls *furiwake* (振分け) is spelled `furiwake` everywhere.
  It had been spelled `furawake` — a romanization JLReq uses nowhere — in the public API, in five documented error codes, in the published protocol schema, in two conformance case identifiers, in a golden's file name, and in both independent reference engines, while `spec/derived/anchors.tsv` and `spec/derived/rules.tsv`, generated from the same vendored snapshot, carried `furiwake_processing` and `FURIWAKE_PROCESSING` throughout.
  The renamed public items are `DocumentBuilder::furiwake`, `InlineConstruct::Furiwake`,
  `jlreq_core::Construct::furiwake`, the `"furiwake"` kind and `furiwake.block` trace event;
  the renamed codes are `document.invalid-furiwake-columns`, `input.invalid-furiwake-columns`,
  `input.invalid-furiwake-line-gap`, `input.furiwake-split-count` and `input.furiwake-empty-subline`.
- Three surfaces that publish a construct's name published three different vocabularies.
  `jlreq_core::Construct::kind` returned `"emphasis"` where the protocol schema said `"emphasis-dots"`, and `xtask`'s retired corpus reader carried a fourth scheme entirely (`tate_chu_yoko`, `reference_marks`, `formulae`, `ornaments`).
  One construct now has one name in all of them, and `xtask vocabulary` holds them equal.
- Japanese orthography follows the specification's own: 添え字 rather than 添字, and the typed-document example sets 振分け and 字取り rather than the two-character forms.

### Security

- Malformed fonts and arbitrary text are explicit threat-model inputs.
  Finite-range checks precede deterministic 26.6 quantization, and bounded work returns no partial result.
- The conformance runner bounds messages, suites, case counts, stderr retention, inactivity,
  and child-process cleanup.

[Unreleased]: https://github.com/P4suta/jlreq/compare/v0.1.0...HEAD
