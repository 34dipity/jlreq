# The 0.1.0 API spine

This is the human-readable contract for the two public Rust libraries.
The exact facade and core exports, together with all 23 core Style mappings, are frozen in [`docs/public-api.toml`](../public-api.toml) and checked in both directions by `xtask api`.
The gate resolves the actual Cargo library roots and native public module declarations for its allowlist, sealed-trait, and Style answer checks ([ADR 0045](../adr/0045-public-api-source-ownership.md)).
Unsupported or ambiguous source ownership returns an error.

## Facade: text and fonts in, drawable glyphs out

The normal path is intentionally one call:

```rust,no_run
# fn main() { let _ = layout as fn(Vec<u8>) -> Result<(), jlreq::LayoutError>; }
# fn layout(font_bytes: Vec<u8>) -> Result<(), jlreq::LayoutError> {
let mut fonts = jlreq::FontLibrary::new();
fonts.register_font(font_bytes)?;
let line_extent = jlreq::LineExtent::try_new(240.0)?;
let font_size = jlreq::FontSize::try_new(16.0)?;
let options = jlreq::LayoutOptions::new(line_extent, font_size);
let layout = jlreq::layout("日本語組版", &fonts, options)?;

for glyph in layout.glyphs() {
    if let Some(font) = layout.font(glyph.font_id()) {
        let _draw = (
            font.bytes(),
            font.face_index(),
            glyph.glyph_id(),
            glyph.draw_origin(),
            glyph.font_size_26_6().units(),
            glyph.variations(),
            font.synthesis(),
            glyph.transform(),
        );
    }
}
# Ok(())
# }
```

`LineExtent::try_new` and `FontSize::try_new` validate and quantize the two required lengths.
`LayoutOptions::new` takes one of each, so a call that swaps them doesn't compile.
Consuming `with_*` setters cover writing mode, alignment, core `Style`, language,
base direction, line gap, tab width, explicit `TabStop`s, first-line indent, `Widow` policy, OpenType features and variations, and `ResourceLimits`; every field also has a same-named getter, and the collections have replacing `with_*s` forms whose empty iterator clears them.
Value types follow one convention — `with_*` setters, bare-name getters — everywhere: `LayoutOptions`, `SpanStyle`, `ParagraphStyle`, and `ResourceLimits` alike.
`LayoutEngine` exposes the same plain-text and typed-document calls with reusable internals.

`Alignment`, `RubyKind`, `RubyRun`, `ScriptPosition`, `TabAlignment`, `Widow`, and `WritingMode` are the types of `jlreq-core`, and [both crates share them](../adr/define-shared-types-in-the-core.md).
Each of the six enums has a closed set of variants.
Renderers can match every variant without a fallback arm.
`TabStop` belongs to `jlreq`, because its position takes the same quantized `f32` units as every other public length.
`TabAlignment::Character` aligns a character such as a decimal point at the stop.
Explicit stops replace the evenly spaced ladder derived from the tab width.

`FontLibrary` registers owned memory fonts and TTC indices, family/style metadata, a primary face, and ordered fallback.
When no family is supplied, one is derived from the font's own `name` table (typographic family preferred), so `register_font` plus a span family request works; a span family that matches nothing keeps the fallback result and reports a `font.unknown-family` diagnostic.
`FontId` equality and hashing identify the exact registration, and lookups reject an equal-numbered ID from another registration.
Its numeric slot makes result equality deterministic across libraries without weakening ID equality.
Each `FontResource` also exposes em-relative design metrics (ascent, descent, line gap, x-height, cap height, underline geometry) for renderer-side decoration; composition never depends on them.
The optional `system-fonts` feature is the only OS discovery surface.
It matches weight, width, and slant and records selected default axes plus synthetic bold/skew in `FontResource`.
HarfRust, Fontique, ICU4X, and unicode-bidi types are private.

## Typed authored content

`DocumentBuilder` adds non-overlapping `SpanStyle` ranges, mandatory, discretionary (penalized, still legality-checked), and prohibited breaks, and all nine inline structure families.
A span asserts semantic roles — including decimal point, digit-group separator,
and sentence-medial/-terminator dividing marks, with `TextRole::Plain` suppressing the conservative inference entirely — and a `MetricsFrame` overriding the per-character virtual-body heuristic, reaching the half-em body and scripts the heuristic does not recognize.
Ruby can be mono, group, or jukugo, with automatic or explicit `RubyRun` association.
The builder shapes annotation strings for ruby, emphasis, reference marks, and scripts; callers never manufacture low-level annotation clusters.
Each annotation association inherits the font families, face style, language, OpenType features, and variation overrides of its first base character.
Ruby scales resolve against that base's effective inline and block sizes, including span scaling; reference marks and scripts use half those sizes.
Explicit ruby runs inherit independently, automatic mono ruby follows its corresponding base clusters, and a group reading inherits its first base.
Emphasis follows each individual base and reuses prepared marks for the same style and size.
`ScriptPosition` is honored in placement: superscripts share the annotation side with ruby, subscripts mirror to the opposite block side, and the line reserves space on whichever sides it uses.

The builder validates byte boundaries and cross-field relationships before producing an immutable `Document`.
`layout_document` then returns a complete result or a typed error.

`DocumentBuilder::paragraph_style` applies a `ParagraphStyle` — optional overrides for line extent, alignment, JLReq policy `Style`, first-line indent, widow policy, and tab stops — to every paragraph its range fully contains, which is what makes indented body text, a narrower quotation measure, or a centered heading possible inside one document.
Styles must not overlap, and a range that cuts a paragraph is rejected at layout: half a paragraph cannot take its own measure.

A finished document reads back everything the builder accepted: `spans()`,
`paragraph_styles()`, `constructs()` (as borrowed `InlineConstruct` values whose ordinals match glyph provenance), `mandatory_breaks()`, `discretionary_breaks()`, and `prohibited_breaks()`, and `SpanStyle` exposes a getter for each of its fields.
Consumers can therefore inspect, diff, or serialize a document without a parallel data model.

## Page layout and editing

`LayoutOptions::for_pages` takes a `PageFormat`, and a `PageFormat` takes the body size and a `GridCounts` value.
The fields of a `GridCounts` name the characters per line, the lines per column, and the columns.
`PageFormat::with_line_gap` sets the distance between lines, and `PageFormat::with_column_gap` sets the distance between columns.
A `ParallelNoteArea` keeps its line gap and the gap between notes independent.
The setters `with_orphan` and `with_widow` control how many lines of a paragraph stay before and after a column break.
The [grid dimensions](../adr/derive-page-geometry-from-the-character-grid.md) exclude the gap after the last line and the last column.
The page search uses the available width at each line to choose text breaks.

Give a body paragraph a unique name with `DocumentBuilder::paragraph`.
Supply its byte range in the full source, excluding the paragraph separator.
Use `heading`, `spanning_heading`, or `inline_heading` to register a heading with its own range.
A run-in or cut-in heading shares space with the paragraph that follows it.

Use `Anchor::new` to attach a footnote, sidenote, parallel note, endnote, illustration, or table to a body cluster.
Pass the name of the body paragraph and the byte offset of the cluster within the paragraph.
Each note has its own range in the source.
For figures and tables, supply measured dimensions and keep the artwork and cell content for drawing.

In the core, each `PageLayout` lists tables, footnotes, sidenotes, and illustrations as `Registered` values.
The `index` field identifies the registration in the page plan, and `item` gives the placement.
A `RelativeIllustration` pairs its page position with the rule for placing the illustration near its reference.
A match can name every field of `Registered` and `RelativeIllustration` without `..`.

Call `DocumentBuilder::endnote` with a name, a source range, and an `Endnote::new(anchor)` value.
Place the note after the paragraph it cites and include the note number and space in the text.
The initial font size of the note sets the cell size for its hanging indent.
For a 387-point line with 9-point body text and 7-point notes, the default first line fits 53 characters.
Use `with_first_line_characters(52)` for the shorter line in [JLReq §4.2.4](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#processing_of_endnotes_in_vertical_writing_mode_or_horizontal_writing_mode).
Use `with_single_cell_indent` to add one cell of indent on later lines and `with_line_gap` to choose the space between lines.

Call `DocumentBuilder::sidenote` with a name, a source range, and an anchor for a vertical page.
The note starts at the left of the lowest column on the odd page of the spread.
Overflow precedes local notes on the next spread.
Before an explicit page break, the notes follow the last body line and any remaining space follows the notes.

For [parallel notes](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#processing_of_headnote_footnote_and_sidenote), pass a `ParallelNoteArea` to `PageFormat::with_parallel_area`.
Choose `Head` or `Foot` for vertical text and `Right` or `ForeEdge` for horizontal text.
Pass a font size smaller than the body font size and a character count per line to `ParallelNoteArea::try_new`.
The area adds space to the page while preserving the body line length.
Call `DocumentBuilder::parallel_note` with a name, a source range, and an anchor.
Notes follow their references in reading order and can span pages.
In vertical text, a note can start on the facing page when you call `ParallelNoteArea::by_spread`.

`TextLayout::endnotes`, `TextLayout::footnotes`, `TextLayout::parallel_notes`, and `TextLayout::sidenotes` return separate lists of fragments in reading order.
Each fragment gives its page, column, and range of lines.
Follow `previous` and `next` within the same list when a note spans columns or pages.

`DocumentBuilder::page_labels` accepts a `PageLabels` value.
Count pages from one, including blank pages, when calling `omit_running_heads_on`, `omit_page_numbers_on`, or `with_bottom_center_numbers_on`.
Read the visible labels with `Page::running_head` and `Page::page_number`.

A layout with pages is a `TextLayout`, like continuous text.
Iterate over `lines_in_source_order()` to visit text by source offset even when a footnote moves to another page.
Use `caret_page` to locate a caret by byte offset and affinity.
Pass the page number to `hit_test_on_page` or `selection_rects_on_page` to disambiguate coordinates that recur on different pages.

`replay::write` saves the grid, labels, and references in `jlreq.replay/1`.
A block with `sidenote-of` and `offset` identifies the body cluster that refers to a vertical sidenote.
A block with `parallel-of` and `offset` identifies a parallel note.
The page options include `parallel-edge`, `parallel-cell`, and `parallel-characters`.
The writer saves the gaps within and between notes as `parallel-line-gap` and `parallel-note-gap`.
The optional `parallel-clearance` sets the distance from the body.
Use `parallel-adjustment=spread` to place notes across facing pages.
A block record with `endnote-of` and `offset` cites an earlier body paragraph.
Optional `first-line-characters` and `continuation-indent` count note cells.
The `line-gap` field uses the same 26.6 fixed-point units as the page grid.
For continuous text, the writer records `line-extent` in place of the grid.
The reader rejects a report that supplies both.

## Renderer-facing results

`TextLayout` owns:

- the original UTF-8 source;
- physical `TextLine` values in reading order;
- `GlyphPlacement` values in visual draw order;
- every referenced `FontResource`; and
- positioned, stable-code diagnostics.

A glyph exposes font ID, glyph ID, source byte range, optional annotation attribution,
origin, draw origin, advance, offset, resolved size and variation axes, cell bounds, transform, and bidi level.
Each length answers twice: the plain name returns an `f32`, and the same name with the suffix `_26_6` returns the exact fixed-point value.
Compare exact values when a test compares two layouts, and use the `f32` values for drawing.
A line exposes source range, physical origin and extents, writing mode, cell bounds, and its visual glyph slice.
The layout itself reports its `writing_mode()` (defined even when there are no lines) and retains the exact `options()` it was produced with, so an editor can re-lay content out without keeping its own copy.
`TextLayout::font` is the required ID lookup because retained font identifiers may be sparse.

For an annotation glyph, `source_range()` is the actual document-base span that its producer placed the reading against.
`AnnotationSource::range()` separately indexes the annotation stream, and its construct ordinal still selects the whole declared construct.
The core exposes the same document-base provenance through the additive `Attachment::base_range()` getter.
The protocol wire fields retain their existing meanings.

`hit_test`, `caret_rect`, and `selection_rects` are defined over the same physical geometry and support both writing modes and bidi.
Tabs retain their composed editing cells even when they produce no drawable glyph.
They never require the renderer to infer logical ordering from glyph order.
`caret_rect` requires `Affinity`; hit-test results can therefore round-trip exactly at wraps, paragraph breaks, and bidi boundaries.
Selection rectangles are split at visually unselected runs; `selection_rects_filled` returns the per-line editor form instead, extended to the line edge wherever the selection continues.

The layout is also the editor toolkit.
Every line carries its `index()`,
`paragraph_index()`, and first/last-in-paragraph flags; `line_index_at` maps a byte offset to its line (a blank paragraph's empty line holds its own start).
Caret motion is built in: `next_visual_caret`/`prev_visual_caret` walk the reading surface (bidi-correct,
crossing lines), and `caret_previous_line`/`caret_next_line` keep the inline position while changing lines.
Text motion uses the same segmentation the layout itself uses —
`next_grapheme_boundary`/`prev_grapheme_boundary`, and dictionary-backed `word_range_at` and `sentence_range_at`, so double-click selection is correct for Japanese without a consumer-side segmenter (segmenter types stay private; results are plain offsets and ranges).
Every glyph reports `construct()`, the document ordinal of the typed structure it belongs to — base and annotation glyphs alike — so "select the whole ruby" is one lookup against `Document::construct`.

`cell_bounds` and line/layout `bounds` are layout-cell boundaries, not outline ink boundaries.
They preserve whitespace and annotation cells.
Renderers derive ink bounds from font outlines when needed.

## Errors, diagnostics, and atomicity

`LayoutError` distinguishes invalid font data or TTC index, missing fonts, invalid options, invalid typed document data, font-library misuse (`InvalidFontRequest`), resource exhaustion, core input failure, and core composition failure.
`LayoutError::code()` identifies the failure, and `range()` returns the affected bytes when known.
`message()` explains each error that wraps a core input, style, or composition failure.
`std::error::Error::source` returns the original error for each of the three variants.
A page placement error names the rejected placement or anchor.
A layout call can report a resource limit directly with the configured limit and observed count.
Diagnostics in a layout or region flow keep the explanation from the core.
Use the code for program decisions because the wording can change.

Invalid fonts, options, ranges, and resource limits return no `TextLayout`.
The core-operation budget is shared across every nonempty paragraph in one layout call and restarts for the next call.
Missing glyphs and overfull or widow conditions that still permit a complete answer are diagnostics.
Failures do not poison `LayoutEngine`; the next call is independent.

All public float values are checked for finiteness and range and quantized to 26.6 fixed point before processing.
Equivalent quantized inputs are intentionally equivalent.
`FontVariation` consequently implements `Eq` and `Hash`; global, system, and span values are overlaid per tag with the span layer last.

## Core: pre-shaped exact composition

`jlreq-core` is reachable directly and as `jlreq::core`.
The core types that the functions of `jlreq` take or return, such as `Style`, `WritingMode`, and `InlineExtent`, are also exported at its root, so they need no module path.
The core accepts caller-shaped UTF-8 clusters, integer advances, break opportunities, paragraph policy, and typed constructs.
Its `ShapedText`, `ParagraphBuilder`, `Style`, `CompositionLimits`, `Composer`,
`Layout`, placements, diagnostics, and typed errors retain the existing public behavior under the new crate path.

A composed `Line` also carries `trims`: every conditional space the composer took out of a caller's own advance, as a `Trim` naming the cluster, the amount, the `TrimSide` it came off and the rule address that states it.
Composition works in the geometry §3.1.2 states rather than in the one the caller declared, so a caller that supplies one em for a comma and one that supplies a half em reach identical placements — and `trims` is what distinguishes them ([ADR 0017](../adr/0017-normalized-line-geometry.md),
[geometry.md](geometry.md)).

The core is dependency-free, `no_std + alloc`, MSRV 1.85, and contains no font I/O,
Unicode line segmenter, bidi implementation, rasterizer, or drawing backend.
Its result uses logical integer geometry; the facade maps that result to physical 26.6 glyph geometry.

## Crate graph

Each crate may declare the ordinary dependencies its row names as normal, development, or build dependencies.
The only additional development-only edge is `xtask` to `quote`, for native AST printing in the reviewed parser corpus ([ADR 0044](../adr/0044-development-only-ast-printing.md)).
That edge is refused in normal and build tables, and no other unnamed development dependency is admitted.
`xtask purity` holds every manifest declaration to its dependency scope, and this table to the ordinary graph rows it enforces.
A row names what a crate declares and not what those crates bring with them; the whole resolved graph is `cargo deny`'s to hold ([`deny.toml`](../../deny.toml)).

| Crate | May depend on |
|---|---|
| `jlreq-core` | nothing |
| `jlreq` | `font-test-data`, `fontique`, `harfrust`, `icu_segmenter`, `jlreq-core`, `rwml-fonts`, `sha2`, `unicode-bidi` |
| `jlreq-conformance` | `harfrust`, `icu_segmenter`, `jlreq-core`, `serde_json`, `sha2`, `tokio` |
| `xtask` | `proc-macro2`, `sha2`, `syn` |

`xtask` is repository tooling rather than a product, and it has a row so that the program holding the graph is held by it.
`syn` and `proc-macro2` read Rust, and `sha2` hashes repository artifacts.
The test-only `quote::ToTokens` import preserves native AST roundtrip equality without entering the production dependency row.
`tokio` supplies the conformance runner's cancellable process I/O ([ADR 0040](../adr/0040-cancellable-engine-pipes.md)).

The `jlreq-conformance` row lists dependencies for both binaries and their tests.
Within `jlreq-conformance`, only the sample engine converts document requests into `jlreq-core` types.
The runner reads messages with `serde_json`.
`xtask purity` rejects a reference to `jlreq-core` in the protocol or runner.

## Compatibility

Both libraries begin at 0.1.0.
Throughout 0.1.x, the libraries keep the exported names in `docs/public-api.toml` and the meanings of stable error and diagnostic codes.
`Style::default()` keeps the JLReq 2020 interpretation.
Explicit font bytes and options continue to produce deterministic output.
`jlreq-core` requires Rust 1.85 or later and `jlreq` requires Rust 1.88 or later.

Each conformance protocol has its own version, independent of the specification identifier.

Before first publication the semver gate is network-free.
Later 0.1.x candidates run `cargo-semver-checks` in patch mode for both `jlreq-core` and `jlreq` against the latest normal non-yanked registry release.
