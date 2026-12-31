# Pre-0.1 development history

This archival log preserves the detailed implementation chronology written before the 0.1.0 release candidate.
User-facing release notes now live in [CHANGELOG.md](CHANGELOG.md).

**It is a record of what was written at the time, and it is not corrected.** Paths, counts and spellings here are the ones each entry was written with, and some of them have since moved: `crates/jlreq-conform/` became `crates/jlreq-conformance/` at the crate unification,
and the construct §3.7.2 calls *furiwake* (振分け) is spelled `furawake` throughout, which is the misspelling `xtask::vocabulary` and `docs/vocabulary.toml` were later written to make impossible.
Correcting a word here would make the record false; the gate exempts this file for that reason and for no other.

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Fixed

- §3.8.3's ladder no longer reaches the seam where a warichu's two sublines meet, which closes [#26](https://github.com/P4suta/jlreq/issues/26) — the first coordinate at which two reference engines disagreed with *each other* rather than one lagging the other two,
  and the one the entry below left out of the census on purpose.
  `crates/jlreq-core/src/pipeline.rs` offered `reduction_sites` every interior boundary of a stacked structure, the seam included, so a line carrying `※〈〉あ※` at a three-em measure divided its 250 units of arrears over the one boundary it was composed from and one inside the block that carries nothing: it gave back 125, ended 125 units over its measure, and reported `layout.overfull` about a line it could have made fit.
  The expansion ladder already stopped at the block, and the reduction ladder now asks the same question.
  `docs/decisions/stacked-structure-geometry.md` publishes the reading the OCaml and Racket engines already had: the seam is the block's like every other boundary inside it, because what makes a boundary the line's is that the line was composed from it and at the seam no engine places anything — the character that ends a subline reports its body alone.
  No public API changed, and no other engine did.
- The Racket reference engine now lays a furawake's columns out from the advances the structure was composed from and reads the boundary after the block against the block's own last character, which closes [#27](https://github.com/P4suta/jlreq/issues/27).
  `engines/racket/compose.rkt` made one item of a furawake and measured each of its columns from bare cluster advances, so a member standing before a Table 1 amount inside its column — `cl-02` then `cl-01`, half of the member's own em — reported 1000 where the same engine placed the next member 1000 units on and charged the line 1500 for the step; and it gave that one item the class of its *first* cluster, so the boundary after the block was answered at the wrong end of it and the amount missing from the column reappeared beside the structure.
  The two mistakes cancel in the line's own width wherever the two amounts are equal, which is why the shape had to be swept over every class pair to be seen.
  A furawake's members are now items of their own for the purpose Table 1 is asked at, and the `item` struct carries a `trailing` edge — the occurrence a boundary *after* the item is read against — which is the item itself for everything one character wide and the block's last character for a furawake.
  A tate-chu-yoko run carries none: §3.2.5 makes it cl-30 at both of its edges.
  No public API and no other engine changed.
- Both readings above are reached at every class pair now.
  `engines/ocaml/probe/census.ml` adds three `constructs` variants —
  `warichu-pair-inside-reduced`, the sixth shape the entry below deliberately withheld, and `furawake-pair-inside` with its vertical mirror — so the `constructs` census is 20,102 requests and all ten censuses are at zero differences across the three engines over 122,199.
  Against the previous engines the same census reports 15 differing responses for the Rust one and 434 for the Racket one.
- The Racket reference engine now answers the two coordinates inside a warichu block that the other two engines already agreed on, which closes [#23](https://github.com/P4suta/jlreq/issues/23) and [#24](https://github.com/P4suta/jlreq/issues/24).
  `engines/racket/compose.rkt` reported a line's `block_extent` as the sum of the note's own subline heights where that was larger than the paragraph's own block size, so a note set at the paragraph's em rather than at §3.4.2's half one made the line twice as deep as the paragraph set it; and it reported a member's advance as its bare body, so a member standing before a Table 1 amount inside its own subline — `cl-02` then `cl-01`, half of the note's own em — reported 500 where the same engine placed the next member 750 units on.
  Both are one reading:
  `docs/decisions/stacked-structure-geometry.md` now states what a block does on the block axis (its sublines run *beside* the line, so their depth is not a depth the line reports) and what Table 1 does inside one (a note's text is ordinary text, so the boundary between two characters of one subline carries the ordinary amount, and a member's advance is the step that reaches the member after it).
  The same reading closes §3.8.3's half of it: a boundary the line was not composed from is not one the line may take space back from, so the reduction ladder no longer reaches inside a block — the expansion ladder already did not.
  No public API and no other engine changed.
  `engines/ocaml/probe/census.ml` reaches both shapes at every class pair now: five further `constructs` variants (`warichu-full-size` and its vertical mirror, `warichu-pair-inside`,
  `warichu-pair-inside-row` and `warichu-pair-inside-justified`) and two further `tabs` variants (a sign inside a note set at the paragraph's own em, at a stop the line reaches and at one it has passed) — so the `constructs` census is 18,515 requests, `tabs` is 31,211, and all ten censuses are at zero differences across the three engines over 120,612.
  A sixth `constructs` variant is deliberately absent: a line that has to *give space back* beside a note whose two sublines meet at a Table 1 amount is a coordinate the Rust and OCaml engines do not yet agree on themselves — the Rust engine divides the line's arrears over that in-block boundary and lays nothing down there, the OCaml engine does not offer it at all — and a census asks the settled question.
- The Racket reference engine now reads §3.6.3's tab round the way `docs/decisions/tab-line-correspondence.md` publishes it, which closes [#19](https://github.com/P4suta/jlreq/issues/19) and lifts the census exclusion the entry below records.
  `engines/racket/compose.rkt` gave a tab sign standing inside a warichu or a furawake one em of the paragraph's own size instead of the advance it was shaped with —
  which moves the block's own geometry and the whole line with it — and reached that branch only for a sign *strictly* inside the structure, so a sign that opened one still fell through to §3.6.3's cut and ended the line before a sign that is not a sign of the line.
  A new `line-sign?` decides the question once, off the geometry rather than off a list of constructs: a sign a stacking structure contains, its first character included, takes no stop, keeps the advance it was shaped with, ends no string a stop aligns, and offers the line no boundary.
  A sign inside a jidori or an emphasis run is unaffected — those set their characters along the line, one position each.
  No public API and no other engine changed.
  `engines/ocaml/probe/census.ml` covers the shape again at nine further variants — a sign inside a warichu and inside a furawake, a sign that opens either, and a sign of the line standing after such a structure, whose stop has to be measured from a walk in which the whole block is one step — so the `tabs` census is 30,153 requests and all ten censuses are at zero differences across the three engines over 116,909.
- §3.6.3's tab round now gives one answer to "is this a sign of the line" instead of two.
  A tab sign standing inside a structure that stacks its text off the line — a tate-chu-yoko run, which runs across it, or a warichu's and a furawake's sublines, which run beside it — is not a sign of the line: it takes no stop, sets the advance it was shaped with, and never chooses §3.6.3's cut, the structure's *first* character included.
  Two coordinates where `crates/jlreq-core/src/pipeline.rs` contradicted itself are closed by this, both found by the independent OCaml and Racket engines and filed as [#12](https://github.com/P4suta/jlreq/issues/12) and [#13](https://github.com/P4suta/jlreq/issues/13).
  A sign that *opened* a tate-chu-yoko run ended the line — which only §3.6.3's fourth case does, and only to a sign of the line —
  and was then set as a member of the run on the next line; `validate_breaks` in `crates/jlreq-core/src/paragraph.rs` no longer offers §3.6.3's cut there.
  Inside a warichu or a furawake, `apply_tabs` stepped a tab cursor once per character of the block while the line set the block at one position, so the *next* sign's advance was measured from a cursor that was not where the sign stood; the tab cursor and the placement cursor are now one walk, in which a structure is one step, and a line the engine measures wider than it sets — and therefore reduces when it need not — is no longer possible at these shapes.
  The reading is published in `docs/decisions/tab-line-correspondence.md`, argued from §3.6.3 and from the geometry §3.2.5, §3.4.2 and §3.7.2 give those structures rather than from what any engine answered.
  No public API changed.
  All ten censuses stay at zero differences across the three engines over 112,148 requests, the `tabs` census now covering a sign that opens a tate-chu-yoko run at 1,058 further requests; a sign inside a warichu stays out of it because the Racket engine has not reached the published reading ([#19](https://github.com/P4suta/jlreq/issues/19)).

### Changed

- Renamed the project from `kumihan` to `jlreq`, while the workspace is still unreleased at `0.0.0` and every package still declares `publish = false`: the crates `kumihan` → `jlreq`, `kumihan-conformance` → `jlreq-conformance` and `kumihan-fuzz` → `jlreq-fuzz`,
  the binaries `kumihan-conformance` → `jlreq-conformance` and `kumihan-sample-engine` → `jlreq-sample-engine`, the conformance protocol identifier `kumihan.conformance/1` → `jlreq.conformance/1` (version `1` unchanged — no message or field changed), the SPDX copyright `2026 kumihan contributors` → `2026 jlreq contributors`, and the repository and documentation URLs.
  `SPECIFICATION` (`jlreq-2020-08-11+unicode-17.0.0`), `Style::jlreq_2020` and the `jlreq-2020` profile are JLReq revision identifiers and are unchanged.
  The copyright line is an input the generation ledger hashes, so all ten `spec/derived/*.tsv` files, all ten `crates/jlreq-core/src/generated/*.rs` modules and `data/manifest.toml` were regenerated by `just derive` and `just generate`.
  Recorded in [ADR 0023](docs/adr/0023-the-project-is-named-jlreq.md), which amends [ADR 0022](docs/adr/0022-unified-public-crate-and-process-conformance.md) in name only —
  its crate topology is unchanged.
  The entries below this one keep the names they were written with: this changelog records the reasoning as it was reasoned, and citations of retired code (`crates/jlreq-conform/src/kumihan.rs`, the `Kumihan` type) stay accurate by staying as they were.
- Updated security support, issue forms, mutation reporting, current decision ownership,
  and CI wording to describe the 1.0 repository rather than its retired crate graph.
- Replaced the pre-1.0 multi-crate facade with the dependency-free `no_std + alloc` `kumihan` library and its single validated paragraph composition pipeline.
- Added all nine inline constructs, horizontal and vertical placement, optimal paragraph breaking, integrated tabs, diagnostics, and all 22 typed JLReq 2020 Style choices.
- Added the binary-only `kumihan-conformance` CLI, versioned NDJSON protocol, JSON Schema,
  sample engine, and 88 black-box cases covering all 100 observable inventoried rules.
- Removed the eight unpublished legacy crates and their compatibility-only controls.

### Added

- Restored the §3.3.6 single-character `flush` group-ruby reading as an explicit protocol-v1 black-box case, bringing the built-in suite to 89 cases.
- Added a repository gate for broken local Markdown links, publishable-package checks in CI,
  crate-specific package READMEs, and ADR 0022 for the unified 1.0 product boundary.
- Workspace bootstrap: crate skeletons, quality gates, and the day-one architectural decision records.
  No layout logic yet.
- Fourteen further decision records (0007 through 0020) and the three design notes they were argued from: the API spine, the specification-data generation pipeline, and the conformance suite format.
- `jlreq-unit`, the quantity and item vocabulary every later layer speaks through.
  Two kinds of length that never mix — a stated fraction of the ideographic em (全角, zenkaku) in a 1/720 fixed-point unit, and a caller-supplied advance — inline and block axes with no conversion between them, and the item, run, and seam types.
  No `core::ops` trait is implemented for any of them, so a bare `+` on a length is a compile error rather than a lint finding.
- `jlreq-spec`, the specification-reference vocabulary: the address grammar JLReq's own numbering is written in, the provenance an answer carries, and a policy space that refuses a self-contradictory policy at construction rather than at every entry point.
- Eight design gates beside `purity` — `ops`, `placeholder`, `api`, `spec-links`,
  `direction`, `generate-check`, `attest`, and `conform` — run together as `just design` in the loop and as one CI job.
  Each reports which of its checks had no data to run over instead of reporting a pass, so a gate awaiting the generated tables never states that a check it could not run held.
- The control files those gates read — `docs/api-frozen.toml`, `docs/direction-sites.toml` and `docs/scalar-sites.toml` — each guarded by `CODEOWNERS`, which is what makes them controls rather than documentation.
- The vendored specification: the W3C published rendering of JLReq at `spec/snapshot/index.html`, the three Unicode Character Database extracts it is read against, and `spec/PROVENANCE.toml` recording where each was retrieved and its SHA-256.
  `just attest` verifies the files on disk against those digests, so every table below names the bytes it was read from rather than a URL that may since have moved.
- Stage 1 of the specification-data pipeline, `just derive`: a `std`-only scanner that reads the bilingual snapshot into eight tab-separated files under `spec/derived/` —
  Appendix A, the class list, the ideograph predicate, the compatibility folding, the two kana scripts, the document skeleton, the rule inventory and the appendix notes.
  Each derived file states the digest of every source it was read from *and* of the modules that read it, because a semantic column is the reader's reading of the document rather than a column of it.
  `just derive-check` fails when rereading the snapshot would change a byte.
- The rule inventory ADR 0013 addresses: 106 rules generated into `jlreq-spec`, numbered from the document's own rendered numbering and never from an anchor slug, which is off by one for the appendix legends.
  `spec-links`, `direction` and `conform` now close over that data instead of reporting that they had none to close over.
- `jlreq-class`, complete for M0: Appendix A's 1133 keys as 1686 listings, 473 of them named by more than one class — the measurement ADR 0008 turns on, since it is why no total function from a code point to a class exists to write.
  Classification takes an occurrence;
  a key is an ordered code-point sequence matched longest-first, because 25 of Appendix A's rows key on a pair; and `Text::new` refuses a stream this crate could not answer for rather than guessing at it.
  `Text`, `classify`, `resolve`, `members`, `usage` and the thirty class names of §3.9.2 are implemented to `docs/design/api-spine.md`.
- `crates/jlreq-conform/cases.schema.json`, the conformance case format contract.
  The suite is written milestone by milestone; the format it validates against is fixed now, so the cases and the implementation can be authored independently.
- `docs/decisions/`, with the first three readings this project publishes where JLReq is silent: an unlisted code point, an ambiguous context, and the compatibility ideographs.
  Each carries a standing other than `Normative`, so an answer resting on one says so.
- `spec/derived/questions.tsv`, the policy space as data: the twenty-one places JLReq permits more than one answer, each with the address that permits it, the sentence it rests on quoted from the rendering it names, the answers, and the one `Policy::JLREQ` selects.
  A `permission` column records *why* an alternative is permitted — fourteen `stated`, six `silent`, one `contradictory` — because that is the distinction ADR 0009 exists for and the one prose loses first: only `stated` is a permission JLReq grants, and the column is what stops the others being laundered into it.
  The reading is a table in `xtask/src/policy.rs` and the derivation refuses to emit a row whose quoted sentence is not verbatim in the section or note it addresses, so a revision that resolves a question fails the build with the row named.
  `docs/api-frozen.toml` states the size of every one of the twenty-one answer sets and the `api` gate holds the derived counts and the published `Question` constants to it in both directions.
  Stage 2, which turns the file into `jlreq_spec::QUESTIONS`, is still to come: `Question::ALL` remains empty.
- `spec/derived/defects.tsv`, the twelve recorded defects of the published document, each with the measurement that must still find it.
  Being derived rather than transcribed is a claim with teeth: twelve sentences in a constant printed into a file would be an attestation wearing a derivation's header, so every defect carries a detector over the rendering, the row's `evidence` is composed from what that detector measured down to the line numbers, and a defect fixed upstream fails `derive` and prints the review procedure.
  `attest` holds the file's identifiers against its own list — two lists, because the gate that checks the file is not the program that writes it.
- The Appendix A conformance cases: 30 files, 391 cases, 27 inventoried rules.
  Every case is a published artifact rather than an internal test (ADR 0006), so each names the specification address it turns on, states its input as an occurrence with a declared frame and role, and records both readings under `permitted` wherever JLReq decides nothing.
  `jlreq-conform` gains the reader, the `Compose` trait, `run`, `run_file` and `Report`, and a `Kumihan` implementation that answers the classification question and reports the other two as not attempted — which is the non-obligation ADR 0006 is built on, measured rather than described.
- `docs/conformance-deferrals.toml`, the coverage ledger, guarded by `CODEOWNERS`.
  The rule inventory is generated whole and the suite is written milestone by milestone, so "every rule has a case" has a remainder that is nothing but the schedule.
  An inventoried rule is now in exactly one of three states — covered, deferred to a named milestone with a reason, or uncovered, which fails — and `conform` prints the census on every run: 27 covered, 79 deferred (M1 37, M2 16, M3 1, M4 23, M5 2), 0 neither.
  A `[[deferred]]` entry expires by itself, because the moment a case covers the rule the entry is a violation; and an `[[owned]]` entry is held to the opposite invariant, so a case cannot credit a rule to nobody.
  `spec-links` subtracts the same file, which is the same debt seen from the citation side.
- `docs/decisions/grouped-numeral-qualification.md`, the fourth published reading: whether the width or the job §A.24's Remarks cell names is what reaches cl-24.
  The cell states both, §3.9.2 scopes the class by the job alone, and an occurrence with the width and not the job — a quarter-em comma between two hiragana — is described by neither and excluded by neither.
- The `jlreq` facade re-exports the three layers that exist, so a caller depends on one crate and names one path for a type wherever it lives.
- Appendices B through E's six matrices — Table 1 (spacing), Table 2 (line-breaking), Tables 3 through 5 (reduction priority: JLReq's own, JIS X 4051's, and book practice's) and Table 6 (expansion) — transcribed independently from the English and Japanese PDF renderings into `spec/captured/table1.en.tsv` through `table6.ja.tsv`, the one CAPTURED (attested) category ADR 0009 carves out for data W3C publishes only as PDF.
  `xtask attest` cross-checks the two locales cell for cell, requires every cell's provenance (source PDF, table number, row and column label, legend token), and holds the transcription against the cross-table invariants `docs/design/generation.md` derives from prose that *is* machine-readable: 4,932 cells double-entered across the six tables, 841 of 961 in Table 1, 3, 4 and 5's 31 × 31 grid and 784 of 900 in Table 2 and 6's 30 × 30.
  One invariant retired on measurement rather than kept unchecked: cl-28 and cl-29 were assumed to track cl-01 and cl-02 except for scattered per-cell exceptions, and the landed data holds roughly 311 unnoted disagreements across the six tables — a class-level license §3.9.2's own prose states once for the pair, not a per-cell footnote, so the invariant is removed and the measurement is recorded in its place.
- Stage 2 of the policy-space derivation.
  `spec/derived/questions.tsv` now carries, for each of twenty-two places JLReq permits more than one answer — one more than at M0:
  `spacing.line_end_full_stop_comma`, §B.2 note 6's own preferred/JIS split for full stops and commas at the line end, distinct from §B.2 note 2's closing-bracket question beside it —
  every answer's own sentence and citing rule, whether JLReq calls one preferred, the answer each of the five presets selects, and the exclusions between answers.
  `xtask generate` turns the file into `crates/jlreq-spec/src/generated/policy.rs`, closing `jlreq_spec::QUESTIONS` and `Question::ALL`, both empty since M0.
  `Policy::BOOK`, `MAGAZINE`, `NEWSPAPER` and `JIS_READING` are no longer four names for one empty answer set; each now diverges from `Policy::JLREQ` at exactly its documented questions and nowhere else.
- `jlreq-spacing`, the mojikumi (文字組み) evaluator ADR 0014 specifies:
  `ConditionalSpace`, `Boundary` and `evaluate::boundary`, which answer one adjacency of two character classes against everything Table 1, Table 2 and Appendix D/E's reduction and expansion ladders state about it.
  The atom is the conditional space per referent (`be`/`af`) and not the table cell, so a note like §B.2#3's middle-dot pair — two quarter-em contributions from two different characters' ems, at two different reduction priorities in Appendix D — is two `ConditionalSpace` values on one `Boundary` rather than one number.
  §3.1.3's vertical-writing withdrawal of the conditional space around an ideographic comma used as a digit separator and a katakana middle dot used as a decimal point is the crate's one direction-conditional site, registered in `docs/direction-sites.toml`.
  §3.7.4's math-formula spacing (cl-17, cl-18) is out of scope: neither class appears in any of the six matrices by the specification's own axis, so the crate answers "no table constrains this" rather than the quarter-em §3.7.4 states in prose.
  Kinsoku relaxation and line breaking proper stay `jlreq-line`'s, the next milestone.
- `jlreq-class` applies §C.2's three reclassification notes, dormant since M0-b published `RECLASSIFICATIONS` empty pending the policy space: note 1 moves `々` alone into cl-19 under `kinsoku.iteration_mark_at_line_head = permitted`; note 2 moves every prolonged sound mark (cl-10) into katakana (cl-16), and note 3 moves every small kana (cl-11) into hiragana or katakana by its own Unicode script, both under `kinsoku.relaxation_mechanism = reclassify` —
  `Policy::JLREQ`'s own default for both.
  `Subject::ClassInScript` is the new variant note 3 needed: one subject class with two destinations picked by the member's own script, which no existing `Subject` shape could state.
- The mutation-testing gate, baseline only: `.github/workflows/mutants.yml` runs `cargo-mutants` weekly and on demand over the four crates with logic to mutate today (`jlreq-unit`, `jlreq-spec`, `jlreq-class`, `jlreq-spacing`), and `just mutants` runs the same thing locally.
  Neither `check` nor `ci` runs it yet: it is a report, not a kill-everything threshold, until the next milestone's independently-authored cases give kinsoku and line adjustment the discipline classification already has.
- `jlreq-line` fills §C.2 notes 6 through 8 and 13's same-run break refusal:
  `feasible::same_run_refusal` reads a caller-declared `jlreq_unit::Runs` overlay directly,
  refusing a break inside one ornamented complex (cl-21), one simple-ruby complex (cl-22),
  one tate-chu-yoko run (cl-30), and one jukugo-ruby base-and-ruby group (cl-23, at the level `jlreq_unit::Construct::group` carries below the run), and permitting one between two different runs or two different groups.
  An occurrence with no declared group is this pass's own adjudication — permitted, absent positive evidence of shared indivisibility —
  recorded as a published reading in `docs/decisions/jukugo-ruby-unset-group.md`.
  Scope limit: reachable today only through the public `Feasible::compute`, called directly with a real overlay; `crate::compose::compose` still composes plain text, passing `Runs::none()` unconditionally.
- `jlreq_spacing::Boundary::expansion_rule() -> Option<RuleId>`, the citation Table 6's own row states for a boundary's expansion opportunity, carried independently of `Boundary::expansion` because `Expansion` is a kind and not a record (ADR 0010): `None` when no Table 6 row exists at this coordinate, `Some` when one does — including when what the row states is `Expansion::None`, a note's own denial of an opportunity rather than the table's silence about the coordinate.
  `rules_fired` reports it too, in a new sixth slot;
  an earlier revision of that function advanced its running index past every write except the delegation's, which the new slot would have silently overwritten at a boundary carrying both a delegation and two conditional spaces — the fix and its own regression test (`rules_fired_reports_two_spaces_a_delegation_and_an_expansion_without_clobbering_ any_of_them`) land together.
  `crates/jlreq-conform`'s `CaseExpansion` and `ExpectExpansion` carry the identical citation as `rule: Option<String>`, and `check_expansion` compares it under its own semantics: silent when the expectation states no `rule`, passed over — never failed — when the expectation states one and the answer publishes none, and a real disagreement only when both sides publish different addresses at the same coordinate — the identical right `check_class`'s own doc already grants a classification answer's whole provenance chain, now extended to one field of a boundary answer instead.
  `docs/adr/0021-table-6s-expansion-belongs-to-the-boundary.md` records the decision as an amendment to its own original text rather than a new ADR, because the carrier this amendment gives the citation is the identical boundary-level carrier that ADR's own Decision already gave the amount.
  Two further citation surfaces stay out of this round's scope, and unwired for two different reasons rather than one: `ExpectBoundary.rules` already has an answer to compare against — `CaseBoundary.rules` is populated from `jlreq::rules_fired` — but `check_boundary` never reads either side's `rules` field, so only the comparison itself is missing there; `ExpectSpace.rule` has no answer-side value to compare against yet at all, because `CaseSpace` carries no `rule` field for `check_spaces` to read.
  `docs/conformance-deferrals.toml`'s `B.2#13`, `B.2#17` and `3.1.6` entries already name these same two holes as their blocker, unchanged by this round.
- Three `E.2.json` cases closing over §E.2 notes 8 and 9's boundary coordinates now that `Boundary::expansion_rule` publishes their citation:
  `E.2/grouped-numeral-percent/the-main-clause-denies-expansion` and `E.2/grouped-numeral-degree-celsius/the-alternative-is-scoped-to-the-percent-sign-alone` read the cl-24-against-cl-13 coordinate at the two fixtures `A.13/grouped-numeral-percent/line-break` and `A.13/grouped-numeral-degree-celsius/
  line-break` already use for the breakability question, each answering `expansion: {
  kind: "none", rule: "E.2#8" }` from Table 6's own `(24, 13)` cell; `E.2/grouped-numeral-
  then-western-character/the-alternative-is-an-unfilled-policy-slot` reads the
  cl-24-against-cl-27 coordinate and answers the identical shape citing `E.2#9`. All three
  are `standing: "normative"`, because `spec/derived/questions.tsv` addresses no question to
  either note, and all three carry a `forbidden` entry naming the ceiling a reading of the
  note's own alternative clause alone — without checking Table 6's captured cell or, for
  the percent-sign case, this workspace's own reclassification path — would wrongly publish.
  The percent-sign case's own alternative rung does not ship: drafted as a three-rung ladder
  mirroring `A.13/percent-sign/kinsoku-loose-reclassification`'s own classify-side one, it
  was cut once checking whether this workspace could produce a cl-19 reading here found two
  independent reasons it cannot on any policy — `crates/jlreq-class/src/classify.rs`'s own
  `RECLASSIFICATIONS` table carries no percent-sign entry, and independently,
  `crates/jlreq-spacing/src/evaluate.rs`'s own `class_of` resolves every item's class under
  a hardcoded `Policy::JLREQ` rather than the `policy` parameter `boundary()` itself
  receives, confirmed directly by a scratch probe (`boundary(adjacency, Policy::MAGAZINE)`
  over the fixture, run and removed before commit) that still answers `Expansion::None`
  citing `E.2#8`. `A.13/percent-sign/kinsoku-loose-reclassification`'s own second and third
  rungs publish the identical, now-verified-unreachable reading on the classify side, where
  the reference suite's own single-declared-policy run never exercises a non-default rung
  and so never caught it — this round's own cases do not repeat the claim. `crates/jlreq-
  conform/tests/suite.rs`'s `appendix_e_2` count rises from `[4 attempted, 0 not attempted]`
  to `[7 attempted, 0 not attempted]`.
- `Question::LINE_HEAD_OPENING_BRACKET` reads a policy for the first time anywhere in this workspace: `jlreq_spacing::evaluate::boundary`'s new `line_head_opening_bracket_space`,
  called from `spaces_of` outside the per-term loop for the identical structural reason `sentence_medial_dividing_mark_spaces` already is, synthesizes a half em at Table 1's `(0,
  1)` coordinate — the line head before an opening bracket, cl-01 — when the question answers `pattern-2`, and answers nothing under `pattern-1`, `pattern-3` or no override at all. §B.2 note 17's own parenthetical names §3.1.5 by section title as the place its "conditional half em spacing" alternative is laid out ("see § 3.1.5 Positioning of Opening Brackets at Line Head including methods of positioning of opening brackets at the beginning of paragraphs"), which is what identifies the amount: Figure 71 pattern ②'s own wrapped-line-head half, 折返し行頭の字下げは二分アキ, is that alternative, and patterns ① and ③ are both the note's own preferred zero. No built-in preset answers `pattern-2` (`Policy::BOOK` answers `pattern-3`, every other preset `pattern-1`), so no existing test or case can regress; the half em is reachable only through an explicit `Policy::with` override.
  `docs/decisions/line-head-opening-bracket.md` records the three things this synthesis had to adjudicate rather than read verbatim — the referent (`Referent::Trailing`, the bracket being this boundary's only possible neighbor), the reduction (`Reduction::Rigid`, stated directly rather than routed through Appendix D's own reduction tables, whose `(0, 1)` row is checked directly against the generated data and found to be the tables' own total-29-by-29-grid boilerplate — the same generic citation 833 to 834 of each table's 841 rows carry — not a stated schedule for a term Table 1 itself never states), and the citation (`RuleId::POSITIONING_OF_OPENING_BRACKETS_AT_LINE_HEAD`, not `RuleId::B_2_NOTE_17`, because a scratch probe run and discarded before this round's own gate battery confirmed the latter already reaches `rules_fired` through `boundary`'s own `placement` provenance regardless of this synthesis, while the former had zero readers anywhere in this workspace before this round — checked directly, its only two occurrences were its own generated constant and its own row of `spec/derived/rules.tsv`).
  `docs/conformance-deferrals.toml`'s `3.1.5` and `B.2#17` entries are rewritten to state precisely what is now reachable — the wrapped line head's own two distinguishable answers, and both paired addresses now firing in `rules_fired` at that one coordinate — and what still is not: the paragraph-first-line half (改行行頭) of Figure 71, entirely unread by `jlreq-line`; the citation itself, still unassertable through `crates/jlreq-conform/src/run.rs`'s own comparison surface at either granularity —
  `check_boundary` never reads an expectation's `rules` field (a fact restated more precisely than before: as of round 13 `check_boundary` also compares `expansion`'s own conditional `rule`, which cannot stand in here because §E.1 states Table 6 carries no line-edge cells at all), and `check_spaces` never reads a space expectation's own `rule` field either, because the answer side, `CaseSpace`, carries no `rule` field to compare it against at all; and the same single-declared-policy limit `3.1.6`'s own entry already states for its own alternative-keyed entries — `Kumihan::default()` declares `Policy::JLREQ`, whose own answer here is `pattern-1`,
  so a `pattern-2`-keyed reading is a statement to an implementation that declares that alternative, not a coordinate `cargo nextest`'s own default run exercises.
  Both rules stay `[[deferred]]`; nothing moves to `[[owned]]` this round (ADR 0006).
  `crates/jlreq-line/src/ lib.rs`'s own "Slots" section gains a third entry for the paragraph-first-line half: wiring it would compose correctly for patterns 1 and 2 (whose first-line indents are the ordinary one em plus the wrapped line head's own answer, zero and a half em respectively) but not for pattern 3, whose own half-em first line replaces the ordinary indent rather than adding to it, which `Paragraph::with_first_line_indent`'s purely additive `InlineExtent` cannot express — stated plainly rather than buried, since `Policy::BOOK` answers `pattern-3` and is this project's own default book preset.
- `ExpectBoundary::rules` is compared for the first time: `crates/jlreq-conform/src/run.rs`'s new `check_rules`, called from `check_boundary` whenever a case declares the field, reads it as a *subset* of `CaseBoundary::rules` — every address the case names must appear somewhere among the ones the answer published, never their equality and never their order, and a declared address met by an empty answered list is passed over rather than failed, the identical third state `check_expansion`'s own conditional `rule` field already gave one provenance comparison.
  The asymmetry is argued rather than assumed:
  `jlreq_spacing::evaluate::rules_fired`'s own fixed 6-slot array repeats the identical fallback address in its first two slots and orders every slot by internal layout rather than by anything the specification states, so holding a case to that order or to that repetition would be exactly the "reproduce our chain of specification addresses" demand ADR 0006 exists to keep the suite from making of a foreign implementation.
  `check_class`'s own doc, which argues that classification provenance is *not* compared, is amended to name this second exception and answer its own three grounds for it directly — the first now discriminates *for* the boundary comparison (three `docs/conformance-deferrals.toml` entries name `check_boundary`'s own prior gap directly and a fourth, `D.2#4`, names the same absence one layer further upstream, in `rules_fired` itself, a gap this round does not close; zero name classification provenance), the second is answered by the subset semantics being materially weaker than the exact-sequence reproduction the second ground actually rejects, and the third by scale: the twelve pre-existing boundary-level `rules` declarations (five in `A.16.json`, seven in `A.22.json`) were individually re-verified this round before the comparison went live, against `ExpectClass::rules`'s own 413, unaudited.
  All twelve are `declined` today — every one sits on a boundary where at least one neighbor is covered by a ruby construct `jlreq-inline` (M4) does not yet exist to answer, confirmed against `crates/jlreq-conform/tests/suite.rs`'s own committed census (`A.16`'s `[25 attempted, 1 not attempted]`, `A.22`'s `[1 attempted, 11 not attempted]`) rather than assumed — so this round changes nothing observable for any of them; none needed correcting.
  `crates/jlreq-conform/cases.schema.json`'s own `boundary.rules` gains the description it was the only field of `boundary`'s eight to be missing.
  `docs/conformance-deferrals.toml`'s `3.1.5` and `B.2#17` entries are rewritten to state what a case can now positively assert under the default policy — `rules: ["B.2#17"]` at cl-01's line-head boundary, checked on every `cargo nextest` run, since `rules_fired` puts that citation into its own placement slot regardless of `spacing.line_head_opening_bracket`'s own answer — while keeping `check_spaces`'s own unread `ExpectSpace::rule` (and `CaseSpace`'s own missing `rule` field) stated as still open, a published API-surface change and a round of its own.
  `B.2#13`'s entry is rewritten the identical way — its own placement citation,
  unconditionally read regardless of Table 1's empty terms at cl-26's line-head and line-end coordinates, is now assertable too — but `D.2#4`'s is not: that note's own citation lives only in a reduction table's per-term loop, which never runs where no term exists, so `rules_fired` never puts it in any slot at all and this round's comparison has nothing there to reach.
  Coverage stays at 67/106; no rule moves from `[[deferred]]` to `[[owned]]`.
- `crates/jlreq-conform/cases/3.1.5.json` (new) and `crates/jlreq-conform/cases/B.2.json` (one case appended) are the independent case phase task #42 (round 15) and task #44 (round 16) were both forbidden from writing, ADR 0006's own discipline: derived from §3.1.5's and §B.2 note 17's own words and from the generated tables before this round's own suite run, not from what the evaluator was already known to answer.
  `3.1.5`'s own three cases pin Figure 71's own wrapped-line-head pattern and its own scope to opening brackets (cl-01) at a line head, neither a different class nor an interior boundary;
  `B.2/opening-bracket-at-line-head/the-preferred-zero-and-the-retained-half-em` pins the note's own amount.
  Both rules' `{}` entries assert `spaces: []` together with `rules:
  ["B.2#17"]` at the line-head boundary before cl-01 — the round's own load-bearing measurement, since an empty `spaces` alone is the identical answer any blank cell gives.
  Reading both locales of the note's own alternative settles the one open discriminator: the English's "not to remove a conditional half em spacing accompanying the characters" reads as retaining cl-01's own class-level half em (`spec/captured/table1.en.tsv`'s own cl-01 column carries a trailing `1/2 af` at essentially every `before` class) rather than synthesizing an unrelated one, while the Japanese states only a plain amount with no verb of retention at all — a locale framing difference this round records rather than resolves.
  Whether the retained half em is reducible does not follow from that reading alone, and is where this round corrects round 15's own ground rather than its answer — though not, on a second pass, all the way to the categorical claim first drafted for it: Appendix D's own preamble scopes the whole reduction mechanism to an opportunity "between two adjacent characters" (`spec/derived/rules.tsv`'s row for rule `D`), but a line end has the identical single-neighbor structure and Appendix D genuinely does reduce real terms there (§D.1's own legend; `3.1.9`'s and `B.2#2`'s own cases), so "only one real neighbor" cannot itself be the exclusion.
  What actually holds, confirmed rather than assumed, is narrower and purely empirical: the line-head row specifically, not line edges in general, is uniformly rigid across Tables 3, 4 and 5 — `xtask/src/attest.rs`'s own `no_reduction_at_the_line_head` invariant, a `Check::Whole` run over the full transcription, reports zero violations there (`docs/design/generation.md`'s own cross-table invariant 4).
  `Reduction::Rigid` is consequently still the corrected answer, agreeing with round 15's own value while replacing the narrower ground that round's own doc gave (an absent-term row being the tables' total-grid boilerplate, true of the one cell but not the reason the amount cannot move).
  `docs/decisions/line-head-opening-bracket.md` is left untouched, per ADR 0006's own separation of phases; the corrected ground is recorded in the new cases and in `docs/conformance-deferrals.toml` instead.
  Both rules move from `[[deferred]]` to `[[owned]]`; coverage rises to 69/106, 37 deferred, 0 uncovered.
  `B.2#13`'s own entry is read again rather than moved: its note states one unified fact about the suppression of the cl-26 item's own supplied advance at four positions, a fact no crate in this workspace computes at any milestone — `jlreq-spacing` only ever produces an inter-character `ConditionalSpace` between two neighbors, never a change to an item's own advance (`cases.schema.json`'s own `item.advance`, ADR 0002) — so the entry's own `milestone` moves from `M2` to `M4`, the same label its warichu half already carried,
  rather than being repaired in place; no case is authored for it this round.
  `crates/jlreq-conform/tests/suite.rs` gains `section_3_1_5 => "3.1.5" [3 attempted, 0 not attempted]` and bumps `appendix_b_2` to `[7 attempted, 0 not attempted]`.
