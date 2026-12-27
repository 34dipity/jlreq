<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Stable error and diagnostic codes

Match on the stable code when handling an error.
Use `message()` to display the explanation from `InputError`, `StyleError`, `ComposeError`, `PageError`, or `Diagnostic`.
The wording can change.
`just repository` verifies this list against the code.

## High-level font and option errors

| Code | Meaning |
| --- | --- |
| `font.invalid` | Font bytes or the selected TTC face index are invalid. |
| `font.none-registered` | Layout was requested without a registered face. |
| `font.unknown-id` | Primary or fallback configuration names an unregistered font ID. |
| `font.system-family-not-found` | Opt-in system discovery found no face for the requested family. |
| `option.column-gap` | The gap between columns must be nonnegative and representable. |
| `option.first-line-indent` | The first line indent must be nonnegative and representable. |
| `option.font-size` | The font size must be positive and representable. |
| `option.furiwake-line-gap` | The line gap in a furiwake must be nonnegative and representable. |
| `option.glyph-scale` | Each `GlyphScale` factor must be greater than zero and at most one. |
| `option.illustration-block` | The block extent of an illustration must be positive and representable. |
| `option.illustration-gap` | The gap between an illustration and the surrounding text must be nonnegative and representable. |
| `option.illustration-inline` | The inline extent of an illustration must be positive and representable. |
| `option.label-gap` | The gap between a page label and the grid must be nonnegative and representable. |
| `option.language` | A language tag needs 1 to 63 ASCII letters, digits, or hyphens. |
| `option.line-extent` | The available line length must be positive and representable. |
| `option.line-gap` | The gap between lines must be nonnegative and representable. |
| `option.page-format` | The grid exceeds the coordinate range, the note edge conflicts with the writing mode, or region flow would discard page boundaries. |
| `option.parallel-clearance` | The gap between parallel notes and the body must be nonnegative and representable. |
| `option.parallel-note-gap` | The gap between parallel notes must be nonnegative and representable. |
| `option.point` | Both coordinates of a point must be finite and representable. |
| `option.region-extent` | The block extent of each region must be positive and representable. |
| `option.ruby-scale` | Each ruby scale factor must be greater than zero and at most one. |
| `option.synthetic-skew` | A synthetic skew must stay below 90 degrees in either direction after rounding. |
| `option.tab-stop` | A tab stop needs a positive position within the supported range. |
| `option.tab-width` | The tab interval must be positive. |
| `option.table-caption` | Each caption line needs a positive depth within the supported range. |
| `option.table-gap` | The gap after the anchor line of a table must be nonnegative and representable. |
| `option.table-header` | Each table header row needs a positive depth within the supported range. |
| `option.table-inline` | The inline extent of a table must be positive and representable. |
| `option.table-rows` | A table needs at least one data row, and each row needs a positive depth within the supported range. |
| `option.tag` | A four-byte OpenType tag starts with visible ASCII characters and permits only trailing space padding. |
| `option.variation` | A variation coordinate exceeds the supported range or has no finite value. |
| `bidi.invalid-state` | Native bidi data or a completed line does not cover the requested UTF-8 source range. |
| `shaping.buffer-reservation` | The shaper rejected the run or ran out of room before or during shaping, regardless of the configured resource limits. |
| `shaping.emphasis-size` | The reserved base-relative emphasis size has no matching native outline shape. |

## High-level document errors

| Code | Meaning |
| --- | --- |
| `document.incomplete-page` | The page plan omits a measured line or paragraph. |
| `document.page-coordinate-overflow` | A placed cell exceeds the page coordinate range. |
| `document.invalid-anchor` | A reference must name a body paragraph and the start of a cluster in it. |
| `document.requires-pages` | A document with anchored objects or labels requires a page grid. |
| `document.missing-parallel-area` | A parallel note requires a page format that reserves space for parallel notes. |
| `document.invalid-page-labels` | A list of page numbers for moving or hiding labels contains zero or a duplicate. |
| `document.invalid-block-id` | A block needs a nonempty name. |
| `document.duplicate-block-id` | Two blocks share a name. |
| `document.invalid-block-range` | A named range must cover one complete nonempty paragraph. |
| `document.invalid-span-range` | A span range is empty, out of bounds, or not on UTF-8 boundaries. |
| `document.overlapping-spans` | Two span styles overlap. |
| `document.invalid-paragraph-style-range` | A paragraph-style range is empty, out of bounds, or not on UTF-8 boundaries. |
| `document.overlapping-paragraph-styles` | Two paragraph styles overlap. |
| `document.paragraph-style-splits-paragraph` | A paragraph-style range cuts a paragraph instead of containing it. |
| `document.invalid-break` | An authored break offset is out of bounds or splits UTF-8, or a mandatory break splits one grapheme cluster. |
| `document.conflicting-break` | The same offset is both mandatory and prohibited. |
| `document.invalid-construct-range` | A typed structure has an invalid source range. |
| `document.empty-ruby-annotation` | The annotation or one of its readings is empty. |
| `document.ruby-reading-count` | The number of readings differs from the number of base graphemes. |
| `document.invalid-ruby-run` | A ruby run has an invalid range, or the boundary between two readings splits a grapheme. |
| `document.group-ruby-run-count` | Explicit group ruby does not contain exactly one association. |
| `document.incomplete-ruby-runs` | Explicit ruby associations do not cover both base and annotation. |
| `document.empty-reference-mark` | A reference-mark annotation is empty. |
| `document.empty-script-annotation` | A subscript or superscript annotation is empty. |
| `document.invalid-furiwake-columns` | Furiwake requests fewer than two columns. |
| `document.invalid-jidori-cells` | Jidori requests zero cells. |
| `document.construct-crosses-paragraph` | One structure crosses a mandatory paragraph boundary. |
| `document.span-splits-grapheme` | A styled span endpoint splits an extended grapheme. |
| `document.mono-ruby-cluster-count` | Automatic mono ruby cannot map its base and annotation clusters one-to-one. |

## High-level resource errors

| Code | Meaning |
| --- | --- |
| `limit.input-bytes` | UTF-8 input exceeds the configured byte maximum. |
| `limit.fonts` | Registered faces exceed the configured count. |
| `limit.font-bytes` | Total registered font data exceeds the configured byte maximum. |
| `limit.paragraphs` | The input contains too many paragraphs. |
| `limit.runs` | Itemization would create too many shaping runs. |
| `limit.glyphs` | Shaping would produce too many glyphs. |
| `limit.constructs` | The typed document has too many inline structures. |
| `limit.core-operations` | Core composition exceeds the facade's operation budget. |

## Replay bundle errors

| Code | Meaning |
| --- | --- |
| `replay.unknown-format` | The first line must name `jlreq.replay/1` or `jlreq.replay/2`. |
| `replay.malformed-record` | A record is not the shape its keyword requires. |
| `replay.unknown-field` | A record names a field this format version has no meaning for. |

## Input errors

| Code | Meaning |
| --- | --- |
| `input.invalid-footnote-anchor` | A footnote must refer to the start of a cluster in a body paragraph. |
| `input.invalid-illustration-anchor` | An illustration must refer to the start of a cluster in a body paragraph. |
| `input.invalid-table-anchor` | A table must refer to the start of a cluster in a body paragraph. |
| `input.invalid-region-extent` | A region, or one of a plan's stated leading regions, offers no positive block extent. |
| `input.invalid-region-gap` | The gap between two lines of a region is negative. |
| `input.invalid-region-count` | A plan is capped at no regions at all. |
| `input.invalid-line-extent` | A line extent is invalid. |
| `input.invalid-size` | A size is not positive on both axes. |
| `input.cluster-out-of-range` | A cluster is empty or outside its source. |
| `input.invalid-utf8-boundary` | A range endpoint splits a UTF-8 code point. |
| `input.negative-advance` | A shaped cluster advance is negative. |
| `input.overlapping-clusters` | Cluster coverage overlaps. |
| `input.uncovered-text` | Cluster coverage leaves source bytes uncovered. |
| `input.cluster-covers-multiple-keys` | One non-proportional cluster hides multiple JLReq keys. |
| `input.empty-construct` | A ruby or other structure has an empty base. |
| `input.ruby-without-runs` | Ruby has no base-to-annotation run. |
| `input.group-ruby-run-count` | Group ruby does not contain exactly one run. |
| `input.invalid-ruby-base-run` | Ruby base runs do not partition the declared base. |
| `input.invalid-ruby-annotation-run` | Ruby annotation runs do not partition shaped annotation. |
| `input.incomplete-ruby-runs` | Ruby runs do not cover both streams completely. |
| `input.invalid-indent` | The first-line indent leaves no positive measure. |
| `input.break-splits-cluster` | A declared break is not a shaped-cluster boundary. |
| `input.duplicate-break` | More than one break is declared at an offset. |
| `input.construct-out-of-range` | A structure is empty or outside the source. |
| `input.construct-splits-cluster` | A structure endpoint splits a cluster. |
| `input.crossing-constructs` | Structure ranges cross instead of nesting or remaining disjoint. |
| `input.break-inside-construct` | A break violates the selected structure's break model. |
| `input.mono-ruby-run-shape` | Mono ruby does not map one base cluster per run. |
| `input.ruby-run-splits-cluster` | A ruby run endpoint splits a base cluster. |
| `input.invalid-furiwake-columns` | Furiwake has no columns. |
| `input.invalid-furiwake-line-gap` | Furiwake has a negative line gap. |
| `input.furiwake-split-count` | Furiwake break declarations do not match its columns. |
| `input.furiwake-empty-subline` | A furiwake declaration creates an empty subline. |
| `input.invalid-jidori-cells` | Jidori has no cells. |
| `input.invalid-tab-stop` | A tab stop position is not positive. |
| `input.duplicate-tab-stop` | Tab stop positions are not strictly increasing. |
| `input.tab-stop-outside-line` | A tab stop is beyond the usable line extent. |
| `input.insufficient-tab-stops` | A mandatory-line partition has more line tabs than stops. |

## Style errors

| Code | Meaning |
| --- | --- |
| `style.very-strict-relaxation` | Very-strict kinsoku is combined with relaxation. |
| `style.unknown-question` | No policy question has that published name. |
| `style.unknown-answer` | That policy question has no answer by that published name. |
| `style.very-strict-grouped-numeral` | Very-strict kinsoku permits a grouped-numeral break. |

## Composition errors

| Code | Meaning |
| --- | --- |
| `compose.cluster-limit` | The paragraph exceeds the configured cluster limit. |
| `compose.break-candidate-limit` | The paragraph exceeds the break-candidate limit. |
| `compose.construct-limit` | The paragraph exceeds the structure limit. |
| `compose.tab-stop-limit` | The paragraph exceeds the tab-stop limit. |
| `compose.transition-limit` | Exact search exceeds the configured transition budget. |
| `compose.invariant` | An internal composition invariant failed. |
| `layout.label-does-not-fit` | A label must fit on one nonempty line in the page margin. |
| `layout.line-does-not-fit` | The page grid and the placement constraints leave no complete layout. |
| `layout.table-does-not-fit` | The table has invalid measurements or a required row group exceeds a whole column. |

## Layout diagnostics

Diagnostics carry a JLReq address where one exists.

| Code | JLReq | Meaning |
| --- | --- | --- |
| `layout.region-overfull` | none | A region carries a line taller than the block extent it was offered. |
| `layout.regions-exhausted` | none | A capped plan ran out of regions before the run ran out of lines. |
| `font.missing-glyph` | none | No registered face covers a complete grapheme; the primary `.notdef` preserves its range. |
| `font.unknown-family` | none | A span requested a family no registered face declares; the library fallback order was used. |
| `layout.overfull` | §3.8.1 | A complete line remains wider than its measure after permitted adjustment. |
| `layout.widow` | §3.5.4 | The complete layout cannot meet the requested final-line cluster minimum. |
| `layout.frame-contradicts-advance` | §3.1.2 | A cluster declares the ideographic frame over an advance that cannot hold the conditional space §3.1.2 puts inside one. |
