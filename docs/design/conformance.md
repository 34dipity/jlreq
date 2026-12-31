# Language-independent conformance protocol

`jlreq-conformance` sends each request to an external engine over NDJSON.
Each engine receives the same requests regardless of its implementation language.

## Validation and comparison

The [request reader](../../crates/jlreq-conformance/src/validation.rs) checks fields in a fixed order and builds [protocol values](../../crates/jlreq-conformance/src/protocol/mod.rs).
It checks that the recorded page dimensions match the requested character grid.
The [runner](../../crates/jlreq-conformance/src/runner/compare.rs) compares the reply with the recorded result.
The [sample engine](../../crates/jlreq-conformance/src/sample_engine.rs) converts valid inputs into layout types.
The runner can [check the grid](../adr/validate-document-requests-independently-of-the-sample-engine.md) even if a constructor in the sample engine rejects a valid input.

## Versioning

Set `protocol` to the [name and version for the request](../adr/name-the-conformance-protocols-after-their-requests.md).
Use `jlreq.conformance.paragraph/1` for [one paragraph](../../crates/jlreq-conformance/protocol.schema.json) and `jlreq.conformance.document/1` for a [measured document](../../crates/jlreq-conformance/document.schema.json).
Each protocol has its own version.
Both use the same layout specification in `spec`.
When migrating a prerelease fixture, choose the protocol by the request body and update the matching response.

```json
{
  "protocol": "jlreq.conformance.paragraph/1",
  "spec": "jlreq-2020-08-11+unicode-17.0.0",
  "id": "quick-start/two-lines",
  "request": {
    "source": "日本",
    "size": {"inline": 1000, "block": 1000},
    "frame": "full-em",
    "clusters": [
      {"range": [0, 3], "advance": 1000},
      {"range": [3, 6], "advance": 1000}
    ],
    "line_extent": 1000,
    "breaks": [{"offset": 3, "kind": "allowed"}],
    "writing_mode": "horizontal-tb",
    "style": "jlreq-2020"
  }
}
```

The [bundled case](../../crates/jlreq-conformance/suite.ndjson) `quick-start/two-lines` places `日` on the first line and `本` on the second.
The response repeats `protocol`, `spec`, and `id`, replacing `request` with `response`.
Mismatch is an input/protocol error, never a conformance difference.
Each UTF-8 line carries one JSON object.
The reader skips empty lines and lines containing only [JSON whitespace](https://www.rfc-editor.org/rfc/rfc8259.html#section-2).
An ideographic space outside a JSON string makes the message invalid.
The engine checks the [UTF-8 encoding](https://www.rfc-editor.org/rfc/rfc8259.html#section-8.1) of the entire line before parsing JSON.
An encoding error on line 3 writes `jlreq: line 3: input is not UTF-8` to standard error and stops the engine with status 2.
Line numbers start at 1 and include blank lines.
Earlier responses remain on standard output.

Each engine accepts up to 1,048,576 bytes per input line and 268,435,456 bytes per stream.
Count a terminating line feed only toward the stream limit.
Count every other byte, including a carriage return, toward both limits.
Report the first limit crossed, with the stream taking priority on a tie.
Check the byte limits before decoding UTF-8, including on blank lines and a final line without a line feed.
Count up to 200,000 nonblank messages after decoding UTF-8 and before parsing JSON.
The [byte budget decision](../adr/report-the-first-byte-over-budget.md) explains how the rule applies across reads.

Check the [syntax of the complete line](../adr/check-json-syntax-before-object-keys.md) before reporting a repeated key.
The limit is 127 nested arrays and objects combined.
After `\u`, read exactly four ASCII hexadecimal digits as [RFC 8259 §7](https://www.rfc-editor.org/rfc/rfc8259.html#section-7) requires.
Accept `A` through `F` in either case.
A sign, radix prefix, or decimal separator makes the escape invalid.
Pair surrogate escapes and compare keys within each object after decoding escapes.
On line 3, report `jlreq: line 3: invalid JSON` for a syntax error.
For a repeated key in a complete text, report `jlreq: line 3: object key appears more than once`.

Read [JSON numbers](https://www.rfc-editor.org/rfc/rfc8259.html#section-6) without rounding.
After checking object keys, require a signed 64-bit integer without a decimal point or exponent.
Read `-0` as zero.
For a fraction, exponent, or value outside the range, report `jlreq: line 3: expected a protocol integer` on line 3.
Individual fields can have narrower bounds.

An engine checks the [request fields in order](../adr/report-request-errors-in-field-order.md) after validating the integers.
On the first failure, prefix the diagnostic with `jlreq: line N: ` and append one line feed.
Count blank lines in the physical line number `N`.
The input key order has no effect on the diagnostic.

For a scalar or array, report `message must be an object`.
Accept `jlreq.conformance.paragraph/1` and `jlreq.conformance.document/1` or report `unsupported protocol`.
Require `jlreq-2020-08-11+unicode-17.0.0` or report `unsupported specification`.
A missing, empty, or mistyped identifier yields `id must be a non-empty string`.

A missing body yields `request is required`.
A scalar or array in the request field yields `request must be an object`.
Report `unexpected envelope field` for a key outside `protocol`, `spec`, `id`, `request`, `expected`, and `rules`.
If the message contains only one metadata field, report `expected and rules must occur together`.

An engine accepts a complete suite case in either protocol.
Require a nonempty array of distinct nonempty rule names or report `invalid suite rules`.
The recorded response must follow the selected protocol.
Before reading blocks, compare the recorded grid with the grid computed from the page settings and writing mode.
Require a null grid for a request without a page.
If invalid page settings or an invalid writing mode prevent the calculation, check the recorded response structure before reporting request errors.
Each row must belong to its assigned page and column.
Each footnote must identify a body cluster and link adjacent fragments in both directions.
Report `invalid expected response` if a check fails.
Compute the response from `request` even when the record contains a different valid answer.

Write each response as compact UTF-8 followed by one line feed.
Order the keys of every object by the UTF-8 bytes of the decoded key.
Keep arrays in their original order.
Use the five short control escapes `\b`, `\t`, `\n`, `\f`, and `\r`.
Use four lowercase hexadecimal digits for each remaining control below U+0020.
Escape quotation marks and reverse solidus characters.
Write each remaining scalar as UTF-8.
Object order is a protocol choice.
The [JSON object model](https://www.rfc-editor.org/rfc/rfc8259.html#section-4) permits other orders.

[`protocol.schema.json`](../../crates/jlreq-conformance/protocol.schema.json) defines paragraph messages.
[`document.schema.json`](../../crates/jlreq-conformance/document.schema.json) defines document messages and references the paragraph schema for measured text and line results.
Register both files in the local schema resolver before validating a document.
The runner also checks byte boundaries, references, column partitions, and continuation links.
The sample suite and engine are in the same directory.
The CLI validates request and response bodies, closed enum vocabularies, ranges, integer bounds, UTF-8 cluster coverage, and unknown fields in addition to the envelope version.

## Measured documents

`jlreq.conformance.document/1` uses the same envelope and specification identifier.
Each response echoes the protocol of its own request.
A suite can mix paragraph and document messages.

The document lists its blocks in logical order.
Use `line_extent` for continuous composition or `page` for pagination.
The document must have exactly one of the two fields.
Choose `horizontal-tb` or `vertical-rl` in the required `writing_mode` field.
Each paragraph has a unique nonempty string `id`, the `kind` value `paragraph`, and a `text` object.
The `text` object uses the paragraph fields except for `line_extent` and `writing_mode`, which apply to the entire document.

Both protocols apply all `style` overrides to the chosen profile before checking the [exclusions](../../spec/derived/questions.tsv).
To select `very-strict` for `kinsoku.level`, set `kinsoku.grouped_numeral_before_western` to `unbreakable` and `kinsoku.relaxation_mechanism` to `matrix`.
All five profiles default to `breakable` and `reclassify`.
A conflict yields `invalid style` on the input line before reference checks or layout.

In a document, a `script` construct can also set `position` to `superscript` or `subscript`.
Omitting `position` selects `superscript`.
A superscript touches the top of a horizontal base or the right edge of a vertical base.
A subscript touches the bottom or left edge, respectively.
The two sides reserve space independently in the line box.
Only the leading band contributes to `interlinear_before` on a page.
The [script position decision](../adr/select-script-positions-in-measured-documents.md) keeps the field exclusive to document scripts.
The paragraph protocol rejects an explicit position.

Continuous composition returns a null `grid` and an empty `spreads` array.
Each entry in `lines` or `diagnostics` pairs a `block_id` with the original `line` or `diagnostic`.
Byte ranges refer to the source of the named paragraph.
The first refused paragraph yields a single `refusal` with the original code and range and the added `block_id`.
Later requests remain independent.

The page grid uses integer caller units.
The following request reproduces the horizontal two-column example in [JLReq §2.4.2](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#considerations_in_designing_the_kihonhanmen).

```json
{
  "protocol": "jlreq.conformance.document/1",
  "spec": "jlreq-2020-08-11+unicode-17.0.0",
  "id": "two-columns",
  "request": {
    "writing_mode": "horizontal-tb",
    "page": {
      "em": 8,
      "characters_per_line": 19,
      "lines_per_column": 40,
      "columns": 2,
      "line_gap": 4,
      "column_gap": 16
    },
    "blocks": []
  }
}
```

The empty document emits no lines or spreads.
The response still reports the physical dimensions and the measure of each line.

```json
{"diagnostics":[],"grid":{"height":476,"line_extent":152,"width":320},"lines":[],"spreads":[]}
```

Each paginated line adds `page`, `column`, `x`, and `y` to its block identifier and paragraph line.
The point is the top left of the first character cell in the line, relative to the top left of the grid.
Coordinates increase to the right and down.
The line retains the paragraph coordinates of its clusters and attachments.
Subtract the line's block origin before positioning the contents.
A positive `interlinear_before` reports how far the line box extends beyond the cell for ruby, emphasis dots, a superscript, or an interlinear reference mark.
An absent value means zero.
In horizontal writing, place the upper edge of the box at `y - interlinear_before`.
In vertical writing, place its right edge at `x + em + interlinear_before`.
[JLReq §4.5.1](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#line_gap_arrangement_with_ruby_and_other_objects) places the protruding part of a script outside the first or last line.
The line box includes both script bands.
Only the body counts toward the row advance.
For a line with four units of emphasis and three units of superscript, `interlinear_before` is four.

[JLReq §4.2.3](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#the_processing_of_the_reference_mark) aligns each interlinear reference mark with the inline end of its base.
If the mark would start before the line, it starts at the line edge.
[Figure 303](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#fig3_5_3) places marks beyond the leading edge of the first row.
The same paragraph in continuous layout retains the centered mark and its full enclosure.

A spread has an `index` and a `pages` array in reading order.
A page has a `number`, a `side` of `left` or `right`, and a `columns` array.
Only occupied columns appear.
Each column has an `index` and a half-open `lines` range in the logical line array.
Column and spread indices start at zero.
The first spread contains page one.
Each later spread begins on an even page.
[JLReq §2.3.2](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#major_differences_between_vertical_writing_mode_and_horizontal_writing_mode) places the recto on the left for vertical writing and on the right for horizontal writing.

The optional page settings `orphan_minimum_lines` and `widow_minimum_lines` each accept an integer from 1 through 65535 and default to 1.
Count the lines on each side of a column or page break within the paragraph.
Compare the first count with `orphan_minimum_lines` and the second with `widow_minimum_lines`.
Each short part adds the existing region penalty of 1,000,000,000 to the sum of squared unused depths.
The engine compares the paragraph costs before the region cost and breaks ties by the sequence of cuts.
The project defines the penalty.
A line reserves enough whole grid steps to clear its measured depth and the line gap.

Column balancing applies when each line occupies one grid cell and both settings have their default values.
The engine balances horizontal columns on the last page and before a forced page break as in [Figure 199](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#fig3_1_14).
With seven lines and three free columns, the first two columns receive three lines each.
The last column receives one line.
A heading fixes the preceding content and reserves at least one following line when body text remains.
A forced column break keeps the unused space before it.
Vertical columns fill in reading order.

A reference can release two or more objects on the same line.
The engine reserves footnotes at the bottom of the column before placing illustrations and then tables.
Objects of the same kind follow their reference offsets and preserve input order at a shared offset.
Carried notes reserve space before the first body line in the next column.
A refusal names the object that can't fit and replaces the entire layout.

### Running heads and page numbers

Use `page.labels` to place measured text outside the grid.
Supply an `odd_head` for a single running head or add `even_head` for a different title on facing pages.
Each head contains `text` and a positive `size` with `inline` and `block` extents.
To print consecutive numbers, supply `page_number` as the measured size of the number box.
Supply at least one of `odd_head` and `page_number`.

The example prints `章` on even pages and `節` on odd pages.
The first page has no title.
The third page has a centered number below the grid.

```json
{
  "odd_head": {"text": "節", "size": {"inline": 8, "block": 6}},
  "even_head": {"text": "章", "size": {"inline": 8, "block": 6}},
  "page_number": {"inline": 8, "block": 6},
  "number_position": "top-outer",
  "omit_heads_on": [1],
  "bottom_center_numbers_on": [3]
}
```

The project chooses defaults from [JLReq §2.6.1](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#positioning_of_running_heads_and_page_numbers) and [§2.6.2](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#principles_of_arrangement_of_running_heads_and_page_numbers).
The default `head_position` is `top-outer`.
The default `number_position` is `bottom-outer`.
Either can use `top-center` or `bottom-center`.
Horizontal labels have a default `gap` of one body em for vertical books and one and a half body ems for horizontal books.
The gap must reach one em for vertical books and exceed one em for horizontal books.
Set `inset` to `true` to move outer labels one body em inward or `false` to align them with the grid edge.
The inset applies by default in vertical books.

When the labels share an outer corner, the number sits closer to the edge.
The default `pair_spacing` of `double` leaves twice the head's block extent between the labels.
Use `one-and-half` to reduce the space to one and a half times the block extent.
Round fractional gaps up to the next whole unit.
Vertical books can place both labels along the `fore-edge` in vertical writing.
The gap defaults to the line gap and can't be smaller.
Leave four body ems between the top edge and the head and five between the number and the bottom edge.

[JLReq §2.6.3](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#ways_of_arranging_running_heads_and_page_numbers) describes exceptions for individual pages.
Use `omit_heads_on`, `omit_numbers_on`, and `bottom_center_numbers_on` with separate lists of distinct positive page numbers.
Count from one and include blank pages.
Omission takes priority over relocation.
A blank page has neither label.

The default `number_clearance` of `adjacent` follows the English recommendation.
An illustration or table fragment obscures a number if it reaches the facing grid edge and shares a positive interval with the number along that edge.
Corner contact leaves the number visible.
Choose `overlap` to require a positive area of overlap as in the Japanese text.
The engine tests the number at its intended position before reserving space for the running head.
The [placement decision](../adr/omit-page-numbers-beside-figures-and-tables.md) explains the difference.

Each visible `running_head` or `page_number` contains `text`, `size`, `writing_mode`, `x`, and `y`.
The coordinates locate the upper left corner relative to the grid and can be negative.
A label that doesn't fit yields `layout.label-does-not-fit` at the first block on the page.

### Block headings

For a centered heading, set `kind` to `heading` and add a positive `line_span` to a measured block.
The optional `break_before` implements the starts in [JLReq §4.1.4](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#fig3_1_11).
The default `auto` follows the preceding text.
Use `column` for a fresh column, `page` for a fresh page, `recto` for an odd page or `verso` for an even page.
An unused boundary already satisfies the request.
Pages skipped to reach the required parity have an empty `columns` array.
The span reserves body lines on a page grid.
Heading lines share the grid gap.
The engine centers the measured group in the reserved space and puts any indivisible unit after the group.
The group stays together across a page or column break.

At a page end, [JLReq §4.1.7](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#id367) calls for space for following text.
In a single vertical column, `even_page_end` defaults to `keep` because the following line appears on the facing page.
Use `move` for the alternative in the note to Figure 217.
The engine moves a heading that leaves no room for text in the other cases.
If the complete group fails to fit, the engine returns `layout.heading-does-not-fit` with the block identifier and source range.

Both writing modes use positive counts and a positive square em.
The two gaps must be nonnegative.
Each resulting dimension must fit a positive signed 32-bit integer.
Only adjacent lines and adjacent columns contribute gaps.
Vertical writing exchanges physical width and height.

### Headings across columns

Set `kind` to `heading` with a positive `line_span` and a `column_span` of at least two.
The line `measure` includes the spanned columns and the gaps between them.
To fix the start, supply a zero-based `first_column` along with `column_span`.
A valid span outside the page returns `layout.heading-does-not-fit`.

[JLReq §4.1.11](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#processing_of_column_spanning_heading) describes how to distribute body lines before a heading.
Before the halfway point in a column, the engine tries to start one column earlier.
At or beyond halfway it starts in the current column, subject to the last possible start on the page.
The engine fills each affected column to the same depth while lines remain.
For example, seven lines before a three-column heading fill three slots, three slots, and one slot.
The next body line starts after the heading in its first column.
The response groups lines by page and column, so a block can have rows on both sides of another block in the array.
Use `block_id` and byte ranges to recover source order.

### Headings beside body text

Use `run-in-heading` or `cut-in-heading` for a measured block immediately before a nonempty paragraph.
Both require a page grid.
Keep the heading text and its byte offsets separate from the paragraph.
Every body row in a document with either kind reports its available `measure`.
The heading and the first body row share a page, column, and line slot.

A [run-in heading](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#processing_of_runin_heading) stays on one line, even at the column foot.
Its `gap` defaults to one body em.
An explicit gap can be zero.

For a [cut-in heading](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#processing_of_cutin_heading), supply the measured title without a label or number.
Count one character per shaped cluster.
Use one line through six characters, two through twenty, and three from twenty-one.
The Japanese text includes twenty-one in the last group.
Round the count per line up and put the shorter line last.
Supply legal break opportunities at the resulting boundaries.

A single heading line spans two body lines.
Longer headings span three.
Set `compact_foot` to `true` to fit a two-line heading into the last two slots when its measured depth permits.
The indent defaults to half a body em and the internal gap to one quarter of a heading em.
To override both, give `spacing` nonnegative `indent` and `line_gap` values.
Leave at least one body em after the widest line by default.
The optional `gap` overrides the lower bound.
Round the reserved width up to a whole number of body cells.
The title must leave a positive measure for body text.

### Endnotes

A paginated document can include an `endnote` in `blocks` at the point where the note should appear.
Give the block a unique `id`, nonempty measured `text`, and an `anchor`.
The anchor names an earlier body paragraph by `block_id` and a cluster start in the paragraph by byte `offset`.
Include the note number and its following space in the measured text.

[JLReq §4.2.4](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#processing_of_endnotes_in_vertical_writing_mode_or_horizontal_writing_mode) gives two lengths for a 387-point line of 9-point text with 7-point notes.
By default, choose the whole number of cells that brings the first indent closest to two body ems.
Prefer a larger indent in a tie.
The default length in the example is 53 cells, leaving 16 points at the start.
Set `first_line_characters` to 52 to leave 23 points instead.

Align every line to the inline end of the column.
The `continuation_indent` adds one or two note cells to the first indent and defaults to two.
The nonnegative `line_gap` between note lines defaults to half the body line gap rounded up.
Reserve whole body lines and leave any surplus below the note in horizontal text or to its left in vertical text.
At the end of a column, move the surplus before the note.

Each note row gives the available `measure`.
Its `endnote` object repeats the `anchor` and reports `previous` and `next` as page and column pairs at fragment boundaries.
Use `null` for a missing link or a neighbor in the same column.
An impossible measure produces a `layout.line-does-not-fit` refusal.

### Horizontal footnotes

A paginated horizontal document can include a `notes` array.
Each footnote has a unique `id`, the `kind` value `footnote`, measured `text`, and an `anchor`.
The anchor gives the `block_id` of a body paragraph and the byte `offset` at the start of its marked cluster.
Sort by reference position and preserve input order at equal marks.

[JLReq §4.2.5](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#processing_of_footnotes_in_horizontal_writing_mode) places notes at the bottom of the column.
Fit whole footnote characters across its width and put any unused space on the left.
The project rounds a half-line gap up to a whole unit.
Reserve one extra unit before the first note and one for the separator.
Keep at least the body line gap between the text and the separator.
Carry overflow ahead of the following column's notes.

The output includes the body lines followed by their footnote lines in each column.
The `footnote` object repeats the anchor.
Its `previous` and `next` values link split fragments by page number and column index.
The first note in each column supplies the `rule` with `x`, `y`, `length`, and `thickness`.
Round the rule length down to a third of the column, with at least one unit.
Use `null` for an absent link or rule.
If a line can't fit an empty column, return `layout.footnote-does-not-fit` with its block identifier and byte range.

### Vertical sidenotes

Use `sidenote` as the `kind` of a column note in `notes` on a vertical page.
Use the same `id`, `anchor`, and measured `text` fields as for a footnote.
The anchor must identify a body cluster.

[JLReq §4.2.6](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#processing_of_sidenote_in_vertical_writing_mode) collects the marks from both pages of a spread.
Align the last note line to the left edge of the lowest column on the odd page.
Keep whole cells along the line and put any unused space at the top.
Carry excess lines to the next spread ahead of its own notes.
For instance, a mark on page 2 normally produces a note on page 3.

Before a heading with `break_before` set to `page`, `recto`, or `verso`, place the notes after the last body line on either page.
Leave any surplus after the notes.
Start overflow in the first column of the following page and finish it before applying the break.

The `sidenote` object has the same fields as `footnote`.
The separator starts at the top of the column.
Its `length` runs down the page.
The project uses the same rounding and separator allowances as for footnotes.
If a line can't fit in an empty column, return `layout.sidenote-does-not-fit` with the note identifier and byte range.

### Parallel note areas

Use `page.parallel_area` to reserve space for [parallel notes in JLReq §4.2.7](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#processing_of_headnote_footnote_and_sidenote).
Choose `head` or `foot` as the `edge` for vertical text and `right` or `fore-edge` for horizontal text.
The note cell size `em` must be positive and smaller than the body cell.
The positive count `characters_per_line` times the note cell size gives the length of a note line.

The optional `line_gap` defaults to half a note cell rounded up to a whole unit.
The `note_gap` between notes defaults to the same distance.
The `clearance` between the body and the notes defaults to two body cells.
All three distances can be zero.
The `adjustment` field defaults to `page`.
Vertical text also accepts `spread`.

The note line length and clearance increase the height of a vertical page or the width of a horizontal page.
The body columns keep their line length.
A headnote moves all columns down.
A note at the fore-edge of a left page moves them to the right.
The area occupies space even when the page has no notes.

The reader checks the area after the two paragraph line limits and before page labels.
It reports `invalid parallel note area` for any invalid field or a combined page dimension greater than 2147483647.

### Parallel note placement

Use `parallel` as the `kind` of a note in `notes`.
The note has a unique `id`, measured `text`, and an `anchor` at the start of a body cluster.
Set `text.size.inline` to the `em` of the reserved area.
The note uses the writing mode of the page.
A parallel note can share its reference with a footnote, a sidenote, or another parallel note.

The engine chooses the body breaks before placing parallel notes.
It orders the notes by paragraph and byte offset and keeps the input order at the same mark.
The first line of a note aims for the top or right edge of the reference line.
The engine inserts `note_gap` between notes and `line_gap` between lines of a note.
The first line on each page needs no preceding gap.

The project first packs as many lines as fit on the page.
When all pending lines fit, the engine uses the remaining space to align them with their references in order.
A later line can move a preceding note closer to the start of the page.
Overflow goes ahead of local notes on the following page.
If a line exceeds the full depth of the area, the response gives `layout.line-does-not-fit` with its note identifier and byte range.

With `adjustment` set to `spread`, the opening page stands alone.
On each later pair of pages, the engine keeps notes on the page of their references where possible.
It moves the fewest lines needed to fit the pair.
If the pair overflows, it fills both pages in order and carries the remaining lines to the next spread.
The response lists parallel notes after the other rows of the last column on each page.

### Recorded parallel notes

A page line with a `parallel_note` has a positive `measure` and a positive `line.block_extent`.
The attachment contains `anchor`, `previous`, and `next`.
It has no separator rule.
The line can't carry another note kind.

A parallel note can start on the even page of a spread before its reference on the facing page.
Until the reader finds the body cluster on the odd page, it keeps the page number, body block identifier, and byte offset.
The reader rejects a reference to a cluster on a later spread.

Each continuation keeps the note identifier and anchor.
Its byte range starts at the end of the preceding range.
When the page or column changes, both lines must give the address of the other line.
A parallel note can continue across intervening body lines, endnotes, footnotes, or sidenotes.
The last line must leave no pending links or references.

### Relative illustrations

The optional `illustrations` array contains objects with a unique `id`, an `anchor` and a measured `size`.
The anchor names a block and a cluster start byte as in a footnote.
Both the `inline` and `block` extents must be positive.
An optional `weight` pair gives the relative lengths inside and outside the column.
The default is `[2,1]`.

[JLReq §4.3.5](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#basic_ideas_about_illustration_positioning_in_JISX4051) measures available space after the reference line.
If an illustration fits, center it in the smallest band of whole lines that holds it.
On overflow, keep the illustration at the foot when the ratio reaches the threshold and the band is free.
Move displaced body lines to the next column, even if they contain the reference.
Keep every earlier heading, table, illustration, and footnote reference in place.
If the band intersects any of those items or the ratio falls below the threshold, move the illustration to the next column.
Fill the remaining space with body lines.

An illustration row replaces `line` with `illustration`.
It repeats the `anchor` and `size` and reports the `placement` as `after-reference`, `column-foot`, or `next-column`.
If an empty column can't hold the illustration, return `layout.illustration-does-not-fit` with its identifier and range `[0,0]`.
After input validation, check illustrations in array order.
Report the first oversize illustration before any block layout refusal.

### Text around illustrations

Use a `wrap` object to keep an illustration at one edge of a text column.
Set `side` to `inline-start` for the left or top edge and `inline-end` for the right or bottom edge.
The optional nonnegative `gap` defaults to one character cell.
The optional positive `minimum_cells` defaults to nine.
As a project policy based on [JLReq §4.3.3](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#id448), leave a strip of one quarter of the line or less empty.
Fit whole characters in the remaining measure and add any excess space to the gap.

The line containing the reference starts the reservation.
An anchor at a line break belongs to the following line.
Compare paragraph ordinals before comparing byte offsets within one paragraph.
A paragraph boundary preserves the remaining space and every active strip.
Empty paragraphs consume no space.
The engine chooses line and column breaks together, using the available space to measure each candidate.
A strip with too little space moves the text past the illustration.
A column break clears the strip.
If no column can hold a reference and its illustrations, return `layout.line-does-not-fit` for the paragraph.

The illustration row immediately precedes the reference line and reports its side as `placement`.
Each text row in the paragraph includes its available `measure`.
For example, a four-cell column with a one-cell gap, a one-cell illustration, and `minimum_cells` of two holds two characters alongside the illustration.
The first line after the reservation can hold four characters.

### Tables across columns and pages

Each entry in the optional `tables` array has an `id`, a body `anchor`, a positive `inline` extent, and a nonempty `rows` array.
The measured depth of a data row includes rules and padding.
The optional `caption` and `header` arrays use the same positive depths.
The optional `gap` between the anchor line and the table defaults to the grid line gap.

[JLReq §4.4.6](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#processing_of_dividable_tables) keeps the caption and header with the first data row.
Start a new column if the group needs more room.
A fragment never splits a row.
On failure, return `layout.table-does-not-fit` for the table identifier with range `[0,0]`.

The default `repeat_header` value of `page` repeats the header in horizontal text and on even pages in vertical text.
The first fragment always includes any supplied header.
The value `every` repeats it on all continuations.
The default `split_rule` value of `continuation` draws only the leading rule at a split.
The value `both` keeps both rules.

Each fragment has a `table` object with its `anchor`, its measured `size`, and a half-open `rows` range.
The flags `caption`, `header`, `leading_rule`, and `trailing_rule` control which parts to draw.
The `previous` and `next` values are page and column pairs or `null` at either end.

## Commands

```text
jlreq-conformance [OPTIONS] list [SUITE.ndjson]
jlreq-conformance [OPTIONS] validate [SUITE.ndjson|-]
jlreq-conformance [OPTIONS] run ENGINE [SUITE.ndjson]
```

With no suite path, `list` and `run` use the built-in suite.
`validate` reads stdin unless a path is provided.
`run` starts `ENGINE` once and concurrently writes requests, reads responses, drains stderr, and watches the child.
The defaults are a 30-second no-progress timeout, 1 MiB per message, 256 MiB per stream, and 200,000 cases; the corresponding `--timeout-seconds`, `--max-message-bytes`, `--max-suite-bytes`, and `--max-cases` options may lower or raise them.
`--verbose` prints a bounded first JSON difference.

The no-progress timeout is measured from one monotonic activity mark.
Completed request writes and validated response frames move that mark.
Partial frames and stderr output do not restart the timeout.
The watchdog remains active until input, output, diagnostics, and child status have all completed.
On failure, the runner cancels its pending pipe I/O before killing and explicitly waiting for the direct child.
Another process retaining a pipe handle does not control that I/O cleanup.
The runner preserves the original failure and the diagnostic bytes already collected within its retention limit.
A poisoned activity mark is a runner fault with exit status 2 and a message beginning `runner fault:`.
[ADR 0040](../adr/0040-cancellable-engine-pipes.md) records the platform adapters and their trust boundaries.

Exit codes are fixed:

| Code | Meaning |
| --- | --- |
| 0 | every case matched, or validation succeeded |
| 1 | one or more observable results differed |
| 2 | invalid JSON/input, protocol mismatch, process error, malformed response, or a fault in the runner itself |

Responses may arrive in any order and are associated by their unique `id`.
A duplicate, unknown, missing, or extra response is a protocol error.
A valid response whose result differs from `expected` is a conformance difference.

An engine answers every request it is sent, with a layout or with a refusal (the response model below says which), or it ends the run: a request it cannot read, or that is invalid in any way the protocol does not answer in band, stops the engine with exit status 2, and the runner exits 2 in turn.

## Request model

Requests contain original, pre-normalization data:

- `source`, default `size`, explicit default `frame`, and shaped `clusters`;
- each cluster's UTF-8 byte `range`, integer `advance`, and optional size/frame/role;
- `line_extent`;
- ordinary, mandatory, or discretionary `breaks`;
- any of the nine public `constructs`, including shaped ruby/mark/script annotations;
- `tab_stops`, a non-negative `first_line_indent` smaller than `line_extent`, `alignment`, widow minimum, and `writing_mode`; and
- either a dated Style profile or any of the 23 stable dotted settings.

The format never supplies normalized classes, rule IDs, lowering contributions,
feasibility, adjustment stages, or algorithm parameters.
An implementation is free to use a different internal model.

Construct declarations retain their original order and ordinals.
A covering vertical tate-chu-yoko (縦中横, TCY) construct supplies its class first; otherwise the first covering Ruby, emphasis, script, or reference mark supplies the annotation class.
Other construct kinds supply no annotation class, but retain their original ordinals.
Selecting the class owner does not suppress another annotation's output or change its construct attribution.
Horizontal TCY leaves ordinary grouping, transforms, and classification unchanged.
This preserves the existing composition contract ([ADR 0046](../adr/0046-construct-class-precedence.md)).

When no listing matches the declared frame, the project keeps an ordinary Appendix A listing if one exists.
For example, U+0022 has only cl-27, so vertical writing alone cannot turn it into cl-19.
A full-width Latin letter with its own cl-19 listing still takes the spacing in §3.2.4.

The project applies the [warichu bracket listing](../decisions/warichu-bracket-listing.md) before resolving Table 1 spacing.
The `warichu-bracket` role suppresses terms measured in the bracket's own em.
The adjacent character keeps its own terms.
For example, the brackets in `日〈注〉` keep cl-01 and cl-02 and their frame trims, with no extra half em at either edge.

For [ruby overhang](../decisions/ruby-overhang-permission.md), the project applies the punctuation rules of §3.3.8 before the general permission in `ruby.overhang_kana`.
Even `any` keeps the reading within the adjacent body or the space that the rule names.
The largest em in the reading run caps each side.
A reduced line leaves the part of a space that a reading stands over.
In `始、漢続、尾` with three half-em kana over `漢`, a line of 5,500 units leaves a quarter em after the first comma and nothing after the second.

The [sentence-final space](../decisions/sentence-final-one-em-realization.md) replaces the normal space at the boundary.
Tables 3 to 5 still limit how much of the gap the line can give back.
In `‼・`, Table 3 permits a quarter em before the middle dot even when the terminator supplies a full em.

A line tab offers a [break at a permitted construct boundary](../adr/tab-breaks-follow-construct-permissions.md).
On the selected line, [tab targets follow the reduced cursor](../decisions/tab-targets-after-reduction.md).
The physical extent determines whether the engine reports `layout.overfull`.

## Response model

A response is a layout or a refusal.
A layout contains only observable output:

- lines with original source ranges and logical inline/block geometry;
- cluster placements with original attribution, size/frame, local writing mode, and transform;
- construct attachments with shaped range or repeated symbol; and
- diagnostics with stable code, severity, input range, and JLReq reference.

All numbers are integers in the caller's units.
Array order is significant and stable.
Each line's attachments follow ascending original construct ordinal, with the existing annotation sequence retained within a construct ([ADR 0046](../adr/0046-construct-class-precedence.md)).

A refusal replaces both `lines` and `diagnostics`.
A break inside an indivisible construct can produce the following response.

```json
{"refusal": {"code": "input.break-inside-construct", "range": [4, 4]}}
```

`protocol.schema.json` defines the closed code vocabulary.
[`input.break-inside-construct`](../decisions/construct-break-refusal.md) names the least refused offset after the request has passed every other validation.
An invalid request ends the stream with status 2.

Both protocols accept recorded refusals for [paragraph limits](../adr/refuse-paragraphs-above-composition-limits.md).
The code is `compose.construct-limit` for excess constructs or `compose.tab-stop-limit` for excess tab stops.
An exhausted [search budget](../adr/return-search-limits-as-layout-refusals.md) uses `compose.transition-limit`.
The recorded range must start at zero and end at a nonnegative byte offset.
The reader checks the shape of the record before recomputing the answer.
A stale end offset may differ from the byte length of the current source.

## Included sample engine

`jlreq-sample-engine` supports both paragraphs and measured documents.
The runner communicates with the sample engine through the same pipes as external engines.

```powershell
cargo build -p jlreq-conformance --bins
$engine = (Resolve-Path target/debug/jlreq-sample-engine.exe).Path
cargo run -p jlreq-conformance -- run $engine
```

The package has no library target.
JSON parsing dependencies remain confined to this product and never become dependencies or features of `jlreq`.

## Published cases

The [built-in suite](../../crates/jlreq-conformance/suite.ndjson) contains paragraph and document requests.
Each record carries its own protocol identifier, a nonempty `rules` array, and an `expected` response.
The runner strips `rules` and `expected` before sending a request.

- Paragraph cases name rules from the [rule inventory](../../spec/derived/rules.tsv).
- Document layouts and refusals cite numbered sections in the [section index](../../spec/derived/anchors.tsv).
  The case ID begins with the first address.
  The [document inventory](document-cases.tsv) lists the sections, the outcome of each case, and the tests that supplied the example.
- The [resource suite](../../crates/jlreq-conformance/document-limits.ndjson) uses `document-limits` as its only rule.
  The examples cover implementation limits, including the search budget of eight million inspections.

Only paragraph cases contribute to paragraph rule coverage and the paragraph census.
Each case ID must be unique across both suites.
The [milestones](../../crates/jlreq-conformance/milestones/) partition the built-in suite.
`just conform-documents` runs the resource suite on all four engines using a release build of the Rust runner and sample engine.
The protocol tests also check transport failures, sequences of requests, and comparisons across inputs.

To run the resource suite from the repository root, pass its path to the installed runner.

```sh
jlreq-conformance run --verbose jlreq-sample-engine crates/jlreq-conformance/document-limits.ndjson
```

To check paragraph behavior inside a document, apply the [filter](../../crates/jlreq-conformance/single-paragraph-documents.jq) to the built-in suite.
The filter prefixes each paragraph ID with `paragraph/`.
The filter moves the writing mode and line extent to the document.
It creates one block named `p` and attaches the block ID to each line, diagnostic, or refusal.
It leaves the paragraph's source ranges intact.
The Bash example checks the exit status of `jaq`.
It compares the converted IDs with every paragraph ID in the original order before running the engine.

```bash
cd crates/jlreq-conformance &&
documents=$(jaq -c -f single-paragraph-documents.jq suite.ndjson) &&
jaq -se --slurpfile suite suite.ndjson '
  [$suite[] | select(.protocol == "jlreq.conformance.paragraph/1") | "paragraph/" + .id] as $ids
  | length > 0 and map(.id) == $ids
' <<< "$documents" &&
jlreq-conformance run --verbose jlreq-sample-engine - <<< "$documents"
```

## Independent reference engines

`jlreq-conformance` is a protocol, not a Rust harness: it exchanges NDJSON with whatever process is named on the command line, so the claim that it is language independent is falsifiable.
[`engines/`](../../engines/) holds independent implementations of that protocol that make the claim testable.
They are not products: each is outside the Cargo workspace, [ADR 0022](../adr/0022-unified-public-crate-and-process-conformance.md)'s public-surface gates (`purity`, `api`, `direction`, `derive`, `generate`) never see them, and none is a `jlreq` dependency in either direction.
Each engine is described by its `engine.toml`, and [the generated engine inventory](../generated/engines.md) records the discovered set, milestones, gates, and transcriptions.

They exist for two reasons:

- **the protocol claims to be language independent**, and a second implementation in a language with a different runtime, a different native integer type, and a different standard library is the only way to find out;
- **N-version cross-checking**: independent implementations answering the full built-in suite the same way is evidence the answer is right, not evidence that one implementation's mistake was copied into another.

### The runner contract

The suite runner starts an engine exactly once, with no arguments, from a working directory it never discloses: `Command::new(engine)`.
An engine therefore cannot resolve a data file at run time — every reference table it needs must be embedded in the executable at build time —
and it communicates only through stdin/stdout NDJSON, exactly as the sample engine does.
A single compiled, argument-free executable is the target shape for every language a reference engine is written in, Windows included.

### The integer contract

[JLReq §3.2.5](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#handling_of_tatechuyoko) centers the entire horizontal run in the vertical line.
The project assigns an odd spare unit to the right margin.
Divide the free space in the line body by two and round down for the left margin.
The right margin takes the remainder, so the right edges of two cells with advances of 300 and 433 in a 1000-unit line are `-567` and `-134`.

Every reference engine computes in exact integers and follows the same two-layer contract the Rust implementation does ([ARCHITECTURE.md](../../ARCHITECTURE.md#input-invariants)):

- every scalar that crosses the protocol boundary is a bounded `i32` in the caller's unit,
  matching the schema's `i32` range (`[-2147483648, 2147483647]`); a floating-point value anywhere in a response is a guaranteed conformance failure, because comparison is structural JSON equality and `1` is never `1.0`;
- a number of a response whose exact value lies outside that range is reported clamped to it, each number from its own exact value and never from another clamped one, and a line is `layout.overfull` by its exact width rather than by the extent it reports ([integer-contract-edges](../decisions/integer-contract-edges.md) says where this holds and why);
- an amount JLReq states as *u* units of 1/720 em is resolved against an em of *E* units as ⌈*E* × *u* / 720⌉, each amount on its own, and the half em of §3.1.2's full-em frame with it ([integer-contract-edges](../decisions/integer-contract-edges.md));
- intermediate sums and products stay in a wider integer — Rust's `i64`, or the closest equivalent the host language offers with the same width and the same wraparound point — combined with `checked` or `saturating` arithmetic, never with a silently wrapping operator;
- the line-breaking cost is the exception that states its own bounds: every term of it fits in 63 bits and every sum and product of it stops at 2^62 − 1, so an engine computes it in its native integers exactly as [line-break-cost](../decisions/line-break-cost.md) says, and reaching a break candidate is a flag rather than a cost;
- `/` and `%` truncate toward zero (Rust's operators; `-7 / 2` is `-3`, `-7 % 2` is `-1`), so an engine only has to reach for a truncating primitive, not build one — most host languages' native division already truncates;
- a `usize`-shaped subtraction (a byte offset minus a byte offset, a remaining-width computation) saturates at zero rather than going negative, mirroring `usize::saturating_sub`;
  this is the likeliest place to get the port wrong, because in most host languages the plain subtraction operator does not stop there and has to be routed through an explicit helper everywhere the source subtracts one offset from another.

This section is the single source for that contract.
Every reference engine states, in its own arithmetic module, that this is the section it is implementing rather than restating the reasoning locally, so the contract is amended in exactly one place.

### The independence rule

**May be read and relied on** — the public contract:

- [`protocol.schema.json`](../../crates/jlreq-conformance/protocol.schema.json), the format contract;
- this document;
- the field names and value vocabularies the sample engine puts on the wire;
- everything under `spec/` — the W3C snapshot, the derived tables, and the captured matrices — which is the *specification*, not an implementation of it;
- the published legend-token grammar for Tables 1 through 6.

**May not be read into a reference engine** — the Rust implementation:

- the layout logic under `crates/jlreq-core/src/` (`pipeline.rs` and the stages under `pipeline/` above all);
- `crates/jlreq-core/src/generated/`, and the xtask code generators that write it.

A reference engine builds its tables from `spec/derived/*.tsv` and `spec/captured/*.tsv` directly; it does not read the Rust-generated modules those files also produce.
The property that has to hold of the hand-keyed matrices is that **both transcriptions of those six PDF pages are read by something, and the agreement between them is checked rather than assumed** — so that agreement is evidence about the transcription and not an artifact of copying the same keystrokes twice ([ADR 0009](../adr/0009-generated-data-and-attested-transcription.md)).
The Rust sample engine reads `table*.en.tsv` and the OCaml engine reads `table*.ja.tsv`, which is the first half;
the Racket engine reads `table*.en.tsv` and its own unit tests build the Japanese ones and compare them cell for cell, which is the second.
With more than two engines the locales cannot all differ, and it is the property and not the count that the rule is about; each engine's README records which side it reads and how it holds the other.

Where two engines disagree, the disagreement is settled by returning to JLReq and to `spec/`,
and the resolution is recorded in `docs/decisions/`.
It is never settled by reading the other engine's source and copying its answer, and never by majority vote among the engines running at the time: a rule that is observable in the Rust engine but written down nowhere else is exactly the finding a second implementation exists to surface.

### Milestone gating

The [shared lists](../../crates/jlreq-conformance/milestones/) assign each case to one milestone.
Each reference engine records its last supported milestone in its own `milestones/CURRENT` file.
The gate runs every case through `CURRENT` and rejects an empty selection.
Each manifest names the first stage that requires the gate in `verification_stage`.
The [engine inventory](../generated/engines.md) lists the stages and milestones.

## Coverage and release status

The coverage gate requires every mechanically observable inventoried rule to have a non-empty case.
The [rule ledger](../conformance-deferrals.toml) uses addresses from [the inventory](../../spec/derived/rules.tsv) in `rule` and gives the reason for each entry in `why`.
The `rules` array of each [paragraph case](../../crates/jlreq-conformance/suite.ndjson) identifies the rules it exercises directly.
Other examples and Rust tests in `why` help readers compare the results.
They leave the coverage count unchanged.

The `milestone` key in each `owned` or `deferred` entry links the rule to a [milestone](../../ROADMAP.md).
An `editorial` or `non-observable` entry must cite [the original text](../../spec/snapshot/index.html) in `why`.
The version history preserves the names that earlier implementations used.

Editorial guidance and statements no layout result can observe carry explicit `editorial` or `non-observable` classifications with evidence; empty cases never count as coverage.
The sample engine runs in a separate process and receives the full suite from the runner.

Run `just census-haskell <kind>` to compare one group of generated requests with the Rust sample engine.
The comparator matches answers by request ID and ignores JSON object key order.
It preserves array order and compares the entire response, including refusals.
A difference, duplicate, missing or unexpected ID, malformed record, or file error fails the command.
For each difference, `target/census/<kind>.haskell.diff` identifies the request and the first field that differs.
The last request can omit the line feed.
Every response must end with a line feed.
A comparison for one engine keeps its requests and answers in `target/census/selected/<engine>/`.

`xtask census` indexes the request IDs and byte offsets in the first engine's response file.
It reads the second file in order and retrieves one matching answer at a time from the first.
Memory use depends on the IDs and the largest individual records.
Keep both files unchanged during the comparison.
The first file must support seeking.

Use a separate regular file for the difference report.
The command rejects a symbolic link at the report path or a report that refers to an input.
On Unix it compares device and inode numbers, which also identify hard links.
On other systems it also rejects a separate file with the same bytes as an input.

Choose a directory that limits access to the intended readers even if the report is readable by everyone.
Use a private directory for confidential reports.
On Unix the comparator copies the permission bits from an existing report.
The replacement can have a different user ID, group ID, or access control list.

You need permission to create a directory beside the report and to replace the report.
Write access to an existing report alone is insufficient.
In a directory with the sticky bit set, check that you can replace the existing file.

The comparator creates a separate temporary directory beside the report.
On Unix it requests mode `0700` for the directory before writing any responses.
On Windows the comparator uses the default directory permissions.
An interruption can leave an incomplete file in the temporary directory.

The comparator writes the differences inside the temporary directory.
It replaces the report only after both engines return exactly one valid envelope for every request ID.
Matching responses produce an empty report, even on a repeat run.
If the command fails to read or validate a response, the previous report stays in place.
Check the command's diagnostic before using the file.

`just local-check` and `just release-check` run `just census-all` for all fourteen kinds.
`just census-all` records the process ID in `target/census/running` before it builds the probe and the engines.
A second full census stops before it can change the report or the answers.

A comparison with one engine records its process ID in `target/census/selected/<engine>/running`.
For example, `just census-engine haskell spacing` reserves `target/census/selected/haskell/running`.
A second comparison with Haskell stops before it can change the captures or report.
The reservation leaves the other engines available.

If an interruption leaves a marker, identify the run and read the process ID in `running`.
Work in the directory that contains the marker.
For a full census, use `target/census`.
For a comparison with one engine, use `target/census/selected/<engine>`.
Run `mkdir recovering` once in that directory to reserve it for recovery.
If the command fails, leave both paths alone and use a separate checkout.
While the directory exists, a new comparison in the same scope stops before it can change the report or the answers.

After you create the directory, read `running` again and confirm that it still identifies the interrupted run.
Check that `xtask`, the build tools, the probe, all the engines, and their descendants have stopped.
A child can still write to a file after its parent exits.
If the marker has changed or a writer might still be active, leave the marker alone.
Remove the marker only after you confirm that it belongs to the interrupted run and all writers have stopped.
If the marker disappears, leave any replacement in place.
Use `rmdir recovering` to release only the directory you created.
If ownership of either path is unclear, use a separate checkout.

The build and the comparison read the same list of engines from `target/census/engines.txt`.
The command rejects identical executables and compares labels without regard to case.
For each pair of engines and each kind, `xtask census-all` counts each request ID once when any field differs.
The file `target/census/<kind>.<first>-<second>.diff` gives the first difference and both responses for each such ID.

The command prints the Git revision and writes it with the counts to `target/census/conformance-run.md`.
The command checks the revision before the build, after the build, and after the comparisons.
A `-dirty` suffix marks a checkout with local changes.
When you supply executables directly to `xtask census-all`, the revision identifies only the checkout where you ran the comparison.
Use a clean checkout and `just census-all` to refresh the published figures.
A difference fails the check after the report lists all pairs and totals.
An invalid stream or a failed engine stops the run without reporting agreement.

After collection, the command reads the published figures and compares them with the measurements.
The script `engines/census-all.sh` forwards its arguments to `xtask census-all`.
Usage errors, invalid labels, and duplicate engines now return status 1 instead of 2.
Different answers still return status 1.
Read the diagnostic to distinguish the failures.
The [committed summary](../generated/conformance-summary.md) omits the revision so unrelated commits leave the figures unchanged.

If the only failure reports a stale summary, the diagnostic names a file under `target/census/refresh.<number>/`.
The directory holds the candidate `conformance-summary.md` and the report `conformance-run.md` from the same run.
Later runs can overwrite the files directly under `target/census/`.
Check that the report names the clean revision and all six pairs agree.
Copy the candidate from the directory in the diagnostic over the committed summary.
Run `just census-all` again to verify the updated summary.
