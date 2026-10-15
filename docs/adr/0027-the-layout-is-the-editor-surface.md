<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# ADR-0027: the layout is the editor surface, and paragraphs take styles

- Status: accepted
- Date: 2026-09-01
- Builds on [ADR 0025](0025-three-product-layers.md) and [ADR 0026](0026-facade-convenience-defaults.md).

## Context

The 0.1.0 facade advertised editing — affinity-exact hit testing, carets, selection rectangles — but every consumer still had to reimplement caret motion, line navigation,
word selection, and construct-aware selection, and would get Japanese word boundaries wrong without a dictionary segmenter.
Several implemented core capabilities also had no facade path at all: `Widow`, `first_line_indent`, three of the four `TabAlignment`s,
`Break::discretionary`, four `ClusterRole`s, `Frame::HalfEm`, and `ScriptPosition` — the last a frozen public export that was stored and then discarded, so superscripts and subscripts produced byte-identical layouts.
Finally, every paragraph in a document shared one `LayoutOptions`: no indented body, no narrower quotation, no centered heading.

## Decision

1. **`ParagraphStyle`.** `DocumentBuilder::paragraph_style(range, style)` overrides line extent, alignment, policy `Style`, first-line indent, widow policy, and tab stops for every paragraph the range fully contains.
   Styles must not overlap; a range that cuts a paragraph is rejected at layout (`document.paragraph-style-splits-paragraph`), because half a paragraph cannot take its own measure.
   `LayoutOptions` carries the document-wide defaults for the previously unreachable knobs, and `TabStop`/`TabAlignment`/`Widow` join the facade as quantized-`f32` mirrors of the core types — the same idiom as `Alignment` and `WritingMode`, chosen over re-export because the core's caller units are the facade's private 26.6 representation.
2. **Editing primitives live on `TextLayout`.** Visual caret motion, line-to-line motion,
   grapheme boundaries, and dictionary-backed word and sentence segmentation are methods of the layout, implemented over the same physical geometry and the same ICU4X services the layout itself used.
   Segmenter types stay private (ADR 0025); results are plain offsets, ranges, and the existing `HitTest`.
   Lines expose their index, paragraph ordinal, and first/last-in-paragraph flags, and every glyph reports the ordinal of the construct it belongs to, resolved against `Document::construct`.
3. **`ScriptPosition` becomes real in the core, compatibly.** `ConstructKind::Script` (private) gains a position; `Construct::script` keeps today's superscript-side meaning and `Construct::script_at` declares a side.
   Subscripts mirror to the opposite block side and the line reserves space independently per side it uses.
   Every existing construction path lowers to the superscript side, and the protocol cannot express a position, so the censuses observe no change.

## Deliberate exclusions

- ~~**Serde derives.**~~ **Resolved, and not by adding them.** The sentence this was waiting on has been rewritten rather than reinterpreted: `ARCHITECTURE.md` now says the facade serializes a document in exactly one format, `jlreq.replay/1`, and says what that format is for.
  The need behind the exclusion was never a trait implementation — it was a reporter who cannot hand over a layout, only describe one — and `jlreq::replay` answers that need directly, carrying the document, the options and every face's identity, and composing the layout again through `Bundle::replay`.

  A `serde` feature is declined on its own terms rather than deferred again. Deriving
  `Deserialize` on `Document` would let a deserializer construct one `DocumentBuilder` would
  have refused — overlapping spans, a ruby run that covers half its base — so the derive
  would have to be hand-written to be correct, at which point it is this format with a
  second syntax and a second set of names to keep in step. Deriving `Serialize` alone would
  publish this crate's private field layout as a public format. Callers who want a document
  inside their own `serde` graph still have the complete read-back surface the original
  exclusion named, and now also have one canonical encoding to agree on.
- ~~**Pagination and column flow.**~~ **Resolved.** The capability is built:
  [ADR 0034](0034-the-block-axis-is-a-search-with-no-specification.md) puts the block-axis search in the core beside the inline one, and `jlreq::TextLayout::flow` cuts a finished layout into pages or columns.
  The line metadata this ADR added really was sufficient for a consumer to *scan* — fill until the next line does not fit — but not to *choose*, and choosing is the half that matters: an orphan at the foot of one region and a widow at the head of the next are avoidable only by leaving an earlier region short.
  ADR 0034 also records the thing this exclusion did not say — that JLReq states nothing the search could be derived from, §2 and §4 being out of this library's scope — and what stands in for the three-engine agreement that consequently cannot apply to it.
- ~~**Anisotropic cluster sizes (長体/平体).**~~ **Resolved.** The contract change this was waiting on was designed on its own terms by [ADR 0033](0033-one-character-size-is-two-numbers.md), which gave a placed glyph two ems and told a renderer to set the face at one and scale the inline axis by the ratio.
  `SpanStyle::with_scale` offers that channel on an ordinary span, and `GlyphScale` states in its own documentation what this is not: the vendored specification names neither shape,
  so nothing here is a reading of JLReq and nothing downstream needed a new rule — the advance narrows with the em, the cell is the composer's advance, and Appendix B's amounts are already taken "with respect to the corresponding character size".
- ~~**Changing the sentence-terminator inference default.**~~ **Resolved.** The reading it was entangled with has been written:
  [sentence-final-one-em-realization](../decisions/sentence-final-one-em-realization.md) settles that §3.1.6's one em is the whole space at the boundary, that an ideographic space (cl-14) standing right after the mark *is* that em rather than a second one, and that the character is not set at the head of the next line — which is §3.1.6's own tentsuki sentence read through its own first Note.
  With the mechanism stated, the default moved: a mark ends its sentence unless the sentence's own text still stands between it and UAX #29's next sentence boundary, asked of the segmenter this facade already answers sentence selection with ([sentence-terminator-inference](../decisions/sentence-terminator-inference.md)).
  `TextRole::SentenceTerminator`, `TextRole::SentenceMedial` and `TextRole::Plain` remain the three ways for an author to say something else.

## Consequences

An editor builds on the layout without a parallel Unicode stack, and Japanese word selection is correct by default.
Documents express real book structure — headings,
indents, quotations, widow control, decimal-point tab alignment — through one builder.
The facade surface grows by five public types and roughly thirty methods, all frozen in `docs/public-api.toml` and exercised by the integration suite, the documentation-example gate, and the widened fuzz targets.
