# Architecture

This document describes the prepared 0.1.0 implementation and the boundaries enforced by the repository gates.

## Three product layers

```text
UTF-8 + explicit font bytes
            │
            ▼
 jlreq (MSRV 1.88)
 graphemes · fallback · bidi · shaping · line opportunities
            │ validated pre-shaped clusters and constructs
            ▼
 jlreq-core (MSRV 1.85, no_std + alloc, no dependencies)
 JLReq classification · kinsoku · spacing · adjustment · composition
            │
            ▼
 TextLayout: visual-order glyphs + owned fonts + diagnostics
            │
            ▼
 caller renderer / PDF writer / game engine

 jlreq-conformance ── checks engines with both protocols.
```

The layers have different users and different compatibility surfaces:

1. `jlreq` is the high-level facade.
   It accepts text and font resources, hides Fontique,
   HarfRust, ICU4X, and unicode-bidi types, and returns renderer-independent physical glyph placement.
2. `jlreq-core` is the deterministic composition engine for callers that already own shaping and Unicode preprocessing.
   Its former public items and result model remain available under their new crate path and through `jlreq::core`.
3. `jlreq-conformance` is binary-only.
   It checks engines through NDJSON messages.
   Neither library depends on the runner.

`xtask`, `fuzz/`, and the independent implementations under `engines/` are repository tooling rather than products.

## High-level processing order

The facade performs these steps in a fixed order:

1. Split paragraphs while preserving every original UTF-8 byte range, including CRLF and Unicode paragraph separators.
2. Itemize extended graphemes and script, then choose the first fallback face that covers the whole grapheme or variation sequence.
3. Resolve paragraph bidi with UAX #9.
4. Shape font/script/direction runs with HarfRust and map glyph clusters back to source ranges.
5. Merge UAX #14 opportunities, mandatory breaks, tabs, and explicitly prohibited breaks.
6. Lower typed inline structures and ask `jlreq-core` to apply kinsoku, punctuation spacing, line adjustment, and exact composition.
7. Reorder each completed line visually and convert logical placement into horizontal or vertical physical coordinates.

Automatic semantic classification is deliberately conservative: obvious decimal points,
digit separators, and sentence punctuation may be classified, but units, quantities,
formulae, ruby, and other authored meaning require `DocumentBuilder`.

`layout` constructs a fresh engine for one call.
`LayoutEngine` reuses the shaper's buffer and the core's scratch allocation, and it holds no font.
Each `FontResource` of a `FontLibrary` keeps its parsed face, so every engine shares the shaper's tables of that face.
Working storage is never part of an answer, so the two paths are bit-identical and an engine remains reusable after a typed failure.

## Font and shaping boundary

`FontLibrary` owns immutable font bytes and registers a TTF/OTF face or an indexed TTC face with family and style metadata.
Its primary face is both the first candidate and the source of `.notdef`; an explicit fallback order controls all later candidates.
Fallback is performed on a complete extended grapheme.
If no face covers it, the grapheme and source range remain present, a primary `.notdef` is shaped, and a positioned `font.missing-glyph` diagnostic is returned.

Fontique-backed OS discovery is behind the disabled-by-default `system-fonts` feature.
Layout is cross-platform deterministic when the same explicit bytes, face indices, text, and options are supplied.
An OS collection may change or choose a different face and is therefore outside that guarantee.
System queries receive requested weight, width, and slant.
The selected face's variable-axis settings and required synthetic emboldening/skew are copied into `FontResource`, so the completed layout remains sufficient to reproduce that selection without consulting Fontique again.
A synthetic skew is held only strictly inside a right angle either way once quantized to 26.6 degrees, changes no composition, and a match asking for any other skew is refused rather than registered ([synthetic-skew](docs/decisions/synthetic-skew.md)).

OpenType feature tags and variation coordinates are facade values.
No upstream crate type crosses the public API.
Variation coordinates are quantized 26.6 values with `Eq` and `Hash`.
Global settings, system-selected defaults, and span settings are overlaid by tag in that order, with later values winning; the same resolved shared slice drives HarfRust and is exposed on each glyph.

## Documents and results

`DocumentBuilder` validates UTF-8 ranges, non-overlapping spans, explicit break controls,
and nine typed inline structures: ruby (mono, group, and jukugo), tate-chu-yoko, emphasis dots, warichu, furiwake, jidori, reference marks, scripts, and formulae.
Annotation strings are shaped by the same font, fallback, and bidi machinery as body text.

`TextLayout` owns its source, lines, diagnostics, and every `FontResource` used by its glyphs.
Each `GlyphPlacement` has visual draw order, font and glyph IDs, original UTF-8 range, physical draw origin, advance, offset, resolved size and variations, cell bounds,
transform, and bidi level.
`TextLayout::font` resolves retained resources by ID even when the retained ID set is sparse.
Glyph, line, and layout bounds are physical cell bounds,
including whitespace and annotations, not rasterized ink bounds.

`hit_test`, affinity-required `caret_rect`, and `selection_rects` use that same geometry for horizontal, vertical, and mixed-direction text.
Hit testing chooses the nearest line region before the nearest glyph and maps empty lines to their own source position.
Selections are emitted per visually contiguous selected run, so a bidi selection never fills an intervening unselected run.
Paragraph block progression is derived from actual line cells plus one configured line gap rather than from the global font size.

`jlreq` offers two ways to divide text across regions.
`TextLayout::flow` assigns finished lines to regions that the caller supplies.
The caller sets the position of each region.
[ADR 0034](docs/adr/0034-the-block-axis-is-a-search-with-no-specification.md) explains how the search scores unused space and paragraph breaks.

With `LayoutOptions::for_pages`, `layout_document` builds a `PagePlan` before the core chooses line breaks.
The plan supplies a basic grid, heading reservations, and references to footnotes, illustrations, and tables.
A picture can narrow the lines beside it.
A footnote can reduce the number of lines that fit in a column.
`jlreq` maps the selected lines to physical pages and places running heads and page numbers outside the grid.

The facade does not rasterize, draw, or allocate GPU resources.

It does serialize a document, in exactly one format and for exactly one purpose.
`jlreq::replay` records the document, layout options, and identity of every registered face.
The [document format](docs/adr/replay-page-grids-and-document-references.md) supports continuous text and page grids.
`Bundle::replay` composes the layout again.
That is the artifact a layout disagreement is reported with, and it is the reason the format carries 26.6 integers rather than the decimals a caller passed and states every composition policy by its own `spec/derived/questions.tsv` name.
It carries no font bytes — most faces cannot be redistributed, and a bundle that embedded them would be undeliverable exactly when it was needed — and no `TextLayout`, which is a function of everything it does carry.
The crate offers no general object-serialization surface and no `serde` derives: a derive on `Document` would publish this crate's private representation as a format and would let a deserializer build a document `DocumentBuilder` would have refused.

## Numeric and resource invariants

Floating-point input is accepted only at public convenience boundaries.
NaN, infinity,
negative values where forbidden, and values outside the representable range are rejected.
Valid values are immediately rounded to signed 26.6 fixed point.
All shaping, composition,
result comparison, and physical conversion use those quantized values.

`ResourceLimits` independently bounds input bytes, font count, total font bytes,
paragraphs, shaping runs, glyphs, constructs, and core operations.
The core additionally bounds clusters, break candidates, constructs, tab stops, and charged exact-search transitions.
A limit or validation failure returns no partial layout and mutates no caller-owned object.
The working storage of the engine stays valid for its next call.

## Core module direction

The dependency-free core retains its one-way implementation pipeline:

```text
arith/axis/generated/index/limits/style
→ model/spec/normalize/construct
→ paragraph/layout
→ region/trace/verify
→ pipeline
→ public API
```

Page composition reads the region model to [choose line and column breaks together](docs/adr/choose-line-and-column-breaks-together.md).
The region model computes available measures and slack without calling the composition pipeline.
Classification consumes typed policy choices from `style`, and pipeline checks may inspect layouts through `verify`.
Every declared dependency points to an earlier layer.

All core source coordinates are UTF-8 byte offsets or ranges; geometry is bounded integer caller units.
`ShapedText` validates ordered complete source coverage, cluster boundaries,
advances, sizes, and metric frames.
`ParagraphBuilder` jointly validates line extent,
breaks, nested/disjoint constructs, ruby associations, tab stops, widow policy, alignment,
and writing mode.
Composition returns a complete exact `Layout` or a typed error.
It never switches to approximate first-fit behavior.

Composition works in the geometry §3.1.2 states rather than the one the caller declared.
A `Frame::FullEm` advance on one of that section's five punctuation classes already contains the conditional space, so it is normalized by subtracting it — and every unit taken is reported by `Line::trims` with the sentence that took it, so the same text declared on either frame composes to the same placements and the two declarations are still told apart.
A frame that contradicts its own advance is reported as `layout.frame-contradicts-advance` rather than rewritten ([ADR 0017](docs/adr/0017-normalized-line-geometry.md),
[ADR 0002](docs/adr/0002-caller-supplied-metrics.md)).

The 23 JLReq 2020 policy choices remain dedicated enums under `jlreq_core::style` (also `jlreq::core::style`).
`Style::default()` remains identical to `Style::jlreq_2020()`; a future specification revision adds a dated profile instead of changing an existing one.

## Conformance and specification identity

The [protocols](docs/design/conformance.md) describe the input and observable results of composition.
Paragraph messages use `jlreq.conformance.paragraph/1`.
Document messages use `jlreq.conformance.document/1`.
Each protocol has its own version and both carry the specification identifier `jlreq-2020-08-11+unicode-17.0.0`.
Coverage and explicit classifications are held by the conformance ledger and generated checks.

## Mechanical enforcement

`just design` checks the source tree offline.
`just ci` runs the Linux merge checks, including the Haskell gate.
`just local-check` adds the OCaml and Racket gates, the full census, proofs, and mutation testing.
See [CONTRIBUTING.md](CONTRIBUTING.md) for the commands.

`dependency-versions` runs seven layout test suites in two separate crates with system fonts enabled.
`just feature-matrix` tests the five direct lower bounds and a [compatible ICU4X release](docs/adr/support-compatible-dependencies-and-check-unicode-data-by-operation.md).

- `purity`: every crate declares only its ordinary or development-only [crate graph](docs/design/api-spine.md#crate-graph) dependencies; `jlreq-core` admits none, while `xtask` admits `proc-macro2`, `sha2`, and `syn` ordinarily and `quote` only for development ([ADR 0044](docs/adr/0044-development-only-ast-printing.md)).
  The core has no `std`, I/O, fonts, or floating point, and names Kani only in its `cfg(kani)` harness modules.
- `api` and `semver`: the facade and core 0.1.x exports match `docs/public-api.toml`; later patches compare both public libraries to the registry.
- `direction` and `placeholder`: core modules follow the declared graph and contain no unfinished body or lint suppression.
- `derive`, `generate`, and `attest`: specification data and generated core tables are reproducible and provenance-bound.
- `conform`: protocol schema, cases, inventory, and specification identifiers agree.
- `vocabulary`: every Japanese term is spelled as the specification spells it, and every coinage is declared ([docs/vocabulary.toml](docs/vocabulary.toml)).
- `lint` and `strict-clippy`: Clippy runs under the lint table in force with warnings denied, and then under the final regime in `xtask/strict/` without enforcing it, counting every finding by file and lint into `docs/strictness/clippy.toml`, where a count only falls.
  A setting with nothing counted against it any more has to be in force, so a lint is promoted in the change that clears its last finding ([strictness.md](docs/design/strictness.md#the-lint-tables)).
- `lints`: every tracked Rust file parses and some target compiles it, and the shapes a lint table cannot name are refused kind by kind, with the debt of each enforced kind held to `docs/strictness/lints.toml` ([strictness.md](docs/design/strictness.md)).
- `comments`: a source file in any language the repository writes carries its documentation, its SPDX header and the directives a tool reads, and no other comment, with the comments already there counted in `docs/comment-debt.toml` ([comments.md](docs/design/comments.md)).
- `panics`: the panicking indexes and slices of each file are counted in `docs/panic-sites.toml`, and a file that gains one fails.
- `coverage` and fuzzing: each handwritten product, and `xtask`, stays above its coverage floor, and the fuzz harnesses exercise all three products; `fuzz-clippy` holds the harnesses to the root lint table, which `fuzz/Cargo.toml` repeats and `xtask/tests/fuzz.rs` compares.
- `verify`, `examples`, `no-std`, `wasm`, and `wasm-run`: every layout the workspace builds is sound and the behavior lock holds, every documentation example compiles and runs, and the core builds for a bare-metal target and for the browser and passes its whole suite inside a WebAssembly sandbox.
- `kani`: every `#[kani::proof]` harness in a `cfg(kani)` `kani_laws.rs` module is proved under the pinned Kani, and its report is held to the source: every harness succeeded, every labeled assertion was reached, every cover was satisfied, and no loop ran past its bound (`xtask/src/kani.rs`).
- `lean` and `lean-selftest`: the Lean theorem layer under `proofs/lean` builds under the options its Lake file sets, every declaration rests on no axiom but Lean's three standard ones and replays in the kernel, `proofs/lean/THEOREMS.toml` is every exported theorem at the statement and the type it freezes, with a witness that applies it and the Rust test that holds the function it is about to the proved model's vectors, and the audit rejects its canary ([proofs/lean/README.md](proofs/lean/README.md), [ADR 0038](docs/adr/0038-the-lean-theorem-layer.md)).
- `package`: all three archives are extracted into isolated Cargo homes after a locked fetch, then built, tested, documented, and installed offline.
- `engines` and `engines-check`: every directory under `engines/` is an engine its `engine.toml` describes, the recipes that enumerate the engines read those manifests, and [docs/generated/engines.md](docs/generated/engines.md) is written from them.
  Each manifest names the first verification stage that requires the engine.
  The full census compares every pair of engines on each generated request.
- `facts`: every figure and transcription locale a document, data file or source comment restates is the one the tree derives, no document but `docs/generated/engines.md` holds a milestone table or a table of `spec/derived/`, every census table is the census summary, and every path an accepted ADR or design document names exists, is listed under its header's `Not built:` or `Retired:` bullet, or is one git ignores.

`mutants` tests all three Rust products in `.rust-mutants.toml` during full verification.
`committed` checks each commit after a local base under the rules in `committed.toml`.
`repository`, `reuse`, deny, CodeQL, actionlint, shellcheck, and zizmor check release state, licensing, dependency policy, links, engine recipes, verification stages, and workflows.

`xtask/tests/tasks.rs` and `xtask/tests/workflows.rs` hold the `Justfile`, the workflows and the pins to one another.
The tests reject missing recipes, empty engine gates, and broken job dependencies.
`ci-required` needs a successful Linux job.
The `required` status for branch protection needs a successful `ci-required` job.

`smt` checks source-derived cost expressions over the admitted shortfall domain with the pinned Z3.
`miri-check` interprets the selected arithmetic, region, and SFNT tests under a pinned nightly and refuses incomplete test reports.
[ADR 0039](docs/adr/0039-complementary-verification.md) states the assumptions and limits of these complementary checks.

The pre-push hook runs `just ci` on the commit being pushed, rendered into a detached worktree outside the checkout, within a time budget, and fails when the run changed the tree it judged.

No gate uploads a crate, writes a tag, creates a GitHub Release, chooses a date, or stores a credential.
