# Changelog

The changelog follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

Version 0.1.0 introduces two Rust libraries and a command-line tool.
Use the [source checkout](docs/guide.md#work-from-source) until publication.

### Added

`jlreq` lays out Japanese and mixed-script UTF-8 text using fonts you provide.
It returns glyphs in visual order, physical coordinates, source ranges, and the font resources for drawing.
Use Rust 1.88 or later and enable `system-fonts` for optional font discovery.

`DocumentBuilder` lets you add ruby, emphasis marks, and tab stops to horizontal or vertical text.
Use `PageFormat` for page composition or `TextLayout::flow` to divide continuous text into regions.
Editors can query caret positions and selection rectangles.

`jlreq-core` accepts shaped clusters, integer advances, and break opportunities.
It applies Japanese line breaking and spacing rules without external dependencies.
The library supports `no_std` with `alloc` on Rust 1.85 or later.

`jlreq-conformance` checks layout engines through two NDJSON protocols.
Use `jlreq.conformance.paragraph/1` for a paragraph and `jlreq.conformance.document/1` for a document.
The [runner](crates/jlreq-conformance/README.md) requires Rust 1.85 or later and includes a sample engine.

Use `DocumentTrace` to inspect font selection and line breaks.
Save the input with `jlreq::replay::write` and supply the original fonts to reproduce the layout.
The [error reference](docs/error-codes.md) explains failures and diagnostics.

### Fixed

The line search keeps viable candidates when a cluster advance reaches the integer limit.
The [geometry tests](crates/jlreq/tests/geometry.rs) cover vertical text, tab stops, and reuse of the layout engine.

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
