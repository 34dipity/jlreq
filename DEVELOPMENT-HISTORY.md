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
