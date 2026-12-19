# Rule observations

`just conform` checks the [rule cases](rule-cases.tsv) before sending the [published suite](../../crates/jlreq-conformance/suite.ndjson) to the Rust engine.
The runner checks each complete response by ID.
The runner also validates each original case and rejects `false` in place of each JSON value in turn.
The check includes entire objects, arrays, and metadata.
The [coverage decision](../adr/credit-rules-only-for-checked-outcomes.md) explains why matching IDs alone can't establish coverage.

Each tab-separated row specifies an ID, the applicable rules, the permitted observation, and the request conditions.
The defaults are one full-em cluster per Unicode scalar, a square size of 1,000 units, an advance of 1,000 units and the `jlreq-2020` profile.
An explicit cluster list replaces the entire default list.
All ranges count UTF-8 bytes from zero.

Each `end@width` records the exclusive end of a line and its inline extent.
Append `x` and the block extent when the extent differs from one em.
Append `+` and the inline origin when the origin differs from zero.
For example, `6@2000,9@1000` breaks at byte offset 6 and ends at offset 9.
Source ranges and cluster indices must form a contiguous partition.

In the orientation sequence, `I` means identity, `R` means clockwise rotation, and `T` means tate-chu-yoko.
Omission means identity throughout.
The `advance`, `inline` and `block` lists give index and value pairs for deviations from the input advance, adjacent placement, and the line baseline.
The `attach` list gives the mark, if present, followed by inline position, block position, and inline size.
The request fixes the [script transform](../adr/rotate-vertical-script-complexes.md).
In a vertical line, a full-em base with a full-em superscript turns as a unit.
A tate-chu-yoko span around the entire base keeps even a proportional superscript upright.
The two examples share a base of `ｍ` and a superscript of `２`.
For a [tate-chu-yoko cell](geometry.md#constructs-that-are-not-plain-body-text), the advance runs across the column.
The cell spans one em along the line.
A two-unit dot on a four-unit cell starts at 1 even when the advance is 2.
Center the script on the same span and round the offset toward zero.
If two members share a cell, each still has its own byte range and size.
An emphasis run over both members yields two dots, even when the dots share a center.
A script can cover either member.
For [emphasis dots](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#composition_of_emphasis_dots), halve each dimension of the base.
The integer layout rounds each fraction up.
A base of 5 by 3 units takes a dot of 3 by 2.
The `trim` list records the cluster index, side, and amount.
`<` marks the preceding space and `>` marks the following space.
The `warn` list records diagnostic codes and ranges.
A refusal replaces the line list with its code and range.

For `日？日` at 1,000 units per em, the first two clusters occupy 2,000 units.
The [sentence-ending space](../decisions/sentence-final-one-em-realization.md) fits at 3,000 and disappears at 2,999.
For `亜。` at 1,700 units, [D.1](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#legend_of_tables_4_5_6) permits Table 3 to remove 500 units.
Table 4 retains the half em and reports an overfull line.

The [passage classifications](passage-roles.tsv) cover each line range in the [bilingual index](../../spec/derived/passages.tsv).
A parent names the opening line of the enclosing note, item, or table.
The English and Japanese columns divide a paragraph into adjacent spans by Unicode scalar count.
Each number gives the exclusive end after stripping tags and collapsing whitespace.
A change to the snapshot requires a fresh review of the spans.

The [rule domains](rule-domains.tsv) name the source line, input condition, observable field, and a competing value for each testable rule.
Each row names a paragraph by its anchor and cites a complete span in each language.
For example, section 3.1.6 cites the instruction to omit the space after a mark at the line end.
The English span covers scalar offsets 120 through 159 and the Japanese span covers 43 through 65.
The anchor distinguishes identical wording under different levels of line breaking in C.3.
Each rule requires a particular request field and group of tests.
For example, the condition for section 3.1.2 names the source with its punctuation.
Checking the size alone would also admit a line without punctuation.
The output must give the closing bracket's advance.
The start of the first line stays at byte zero even if the bracket takes the wrong width.
The [measurements](../../crates/jlreq-conformance/tests/products/measurements.tsv) give both writing modes at the stated measure and one unit on either side.
A response may name a different field when the input changes which line or refusal exists.
The published cases also check all other fields in the original response.

`just conform` checks each of the 606 fields and values from the stated case and its rule.
For example, a line one unit shorter moves an end-aligned pair one unit toward the start.
In the warichu case in section 3.4.1, a narrower line forces a break at byte 3.
The first line then has no fourth character, so the check reads the break offset.
`just conform-documents` compares the complete replies for all six pairs of engines and checks each selected value independently.
Both `just conform-documents` and `just census-all` reject identical executable files under different names before running a pair.

A missing paragraph setting means the default in `Paragraph::builder`.
For example, omitting `writing_mode` gives the same request as stating `horizontal-tb`.
Reordering object fields leaves the request unchanged.
Two IDs for the same request earn no credit.
Rules can share an input if their readings of the same field agree.

Run `just conform-exhaustive` to check all the declared inputs.
For example, `just conform-exhaustive 'D.2#3'` repeats the six readings for D.2 note 3 and the table checks.
The complete run also checks every answer to the 23 style questions in combination.
The construct checks vary range order, overlap, size, and measured width.
The page checks compare each choice of mandatory breaks with an independent search over line and column boundaries.
Each product covers its stated inputs.
The [proof catalogue](../../proofs/lean/README.md) states which conclusions extend beyond a finite product.

For sections 3.1.10 and 3.2.6, the digit and the unit symbol `k` trade places.
Their sizes vary independently from 8 to 16 units.
Each pair meets both writing modes and 14 line widths from 8 to 21 units.
Each digit can have a numeral role, a unit role, or no role.
The checks cover half-em and proportional frames, start and justified alignment, all three reduction tables, and both tie policies.
The grouped numeral setting can depend on width or role.

For section 3.1.6 and C.2 note 4, eight marks appear between two ideographs.
Each mark can end a sentence, fall inside one, or have no role.
The checks vary the space in the source, the breaks on both sides, the writing mode, and both medial settings.
Mark sizes run from 4 to 12 units and line widths from 1 to 41.
After a break, a full space in the source keeps its bytes even when it takes no room.

For sections 3.2.3 through 3.2.5, each run repeats `A`, `4`, `Ａ`, or `４` one to three times.
Each member advances independently by 0 to 8 units.
The [centering rule](../adr/0030-a-construct-is-centered-in-its-line.md) applies to the whole group in vertical writing.
Both modes meet all three frames, with and without a tate-chu-yoko declaration.
Sizes run from 4 to 12 units.
Line widths lie at one em and one unit on either side.

For sections 3.3.9, 3.7.1 and 3.9.2, `just conform-marks` checks 9,543,240 cells.
Each base has a size from 1 to 5 units and an advance from 0 to 6.
It carries a dot, a superscript, a subscript, or a reference mark.
Shaped marks have sizes from 1 to 3 and advances from 0 to 4.
Each base and shaped mark has one of three frames and may override it with any of the three.
Both modes and widths 1 to 7 cover the two declaration orders for tate-chu-yoko and its absence.
The checks include the source bytes, the line box, the two orientations, and the overflow warning.

For sections 3.3.4, 3.3.5, 3.3.7, and F.1, each of two bases takes one or two kana.
Their sizes vary independently from 1 to 4 units.
Base sizes run from 8 to 12 and line widths from 8 to 25.
The pair meets all three kinds of break and the case with no break.
Both modes cover mono and jukugo ruby, both alignments, both jukugo methods, and both values of `adjustment.remainder`.
The checks compare the bytes of each base and reading, the occupied bands, and every position before and after a break.

For proportional ruby, Kani checks the classes of `c`, `m`, `日`, and `本` in both writing modes.
A separate proof checks the order of both characters and each argument to the classifier.
The pair `cm` has no internal slot with either a unit or a quantity label.
The pair `日本` without a label has one slot with weight 2.
The source check binds the [slot calculation](../../crates/jlreq-core/src/pipeline/ruby.rs) to `class_of`.
The Rust test also runs each pair with both labels and without a label.
The proofs cover the stated pairs at 500 units per em under `Style::jlreq_2020()`.

For [section 3.3.6](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#positioning_of_groupruby_with_respect_to_base_characters), a group of two to four ideographs takes one to eight kana.
Body sizes run from 4 to 10 units and reading sizes from 1 to 6.
Each pair meets line widths from 1 to 49 in both modes.
Both alignments meet both values of `adjustment.remainder`.
The balanced method gives each gap twice the space of one edge before rounding.
The flush method divides the space between cells and [starts a single kana at the head](../decisions/group-ruby-flush-single-character.md).
The checks compute each coordinate from its ordinal and reflect the result when the last site receives the first extra unit.
Each interior boundary must reject all three kinds of explicit break.

For sections 3.4.2 and 3.7.2, two to four ideographs each advance by 0 to 3 units.
Each interior boundary can carry any of the three kinds of break or none.
With no breaks the warichu chooses the closest widths in the [required order](geometry.md#margins-of-a-warichu-or-furiwake).
With at least one break the furiwake starts a subline at every declared position.
The gap between sublines is 0 or 1 unit.
Both modes cover subline sizes 1 to 3, body sizes 3 to 5, and line widths 1 to 10.
The checks compare the source ranges, cell positions, advances, and both dimensions of the line.

For sections 3.5.1 through 3.5.3, two ideographs advance independently from 0 to 8 units.
A mandatory break can separate the pair.
Widths run from 0 to 17 units and first-line indents from −1 to 18.
Every length also takes the two largest signed 32-bit values.
Both modes meet all four alignments.
The checks cover [indentation and alignment](geometry.md#first-lines-and-alignment), the order of refusals, and the source range of each overrun.

For sections 3.6.1 through 3.6.3, a tab precedes two letters from `B` and `C`.
Each letter advances by 0 to 3 units.
The [anchor](../decisions/specified-character-tab-alignment.md) can be the start, center, end, or the first occurrence of either letter.
The prefix spans 0 to 8 units and the first stop lies 1 to 9 units from the line head.
A second stop can lie 1 to 3 units farther on.
Both writing modes meet each line width from 13 to 15 units.
The [break before the tab](../decisions/tab-line-correspondence.md) lets the field start again at the first stop when the line runs out of stops or a break reduces the overrun.

For [section 3.7.3](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#jidori_processing), one to seven copies of `甲`, `A`, `0`, or `…` form a jidori run.
Each interior character can also be a word space or an ideographic space.
The [English reading](../decisions/jidori-inserted-space-locale-split.md) opens both sides of each space.
With an em of 8 units, five cells give `甲　甲` advances of 16, 16, and 8.
Opening only the first boundary would give 24, 8, and 8.
A [solid run](../decisions/jidori-room-and-solid-boundaries.md) leaves any surplus after its last character.
Both writing modes and both values of `adjustment.remainder` meet em sizes 4 to 12 and cell counts 0 to 8, 65,534, and 65,535.
The line width differs by at most one unit from the greater of the natural and declared lengths.
The checks cover refusals, source ranges, positions, advances, and overruns.

[Section 3.8.4](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#procedures_for_intercharacter_space_expansion) gives four stages.
In `just conform-expansion`, the run `AB C` precedes a pair drawn from `あ`, `ア`, and `日`.
Reversing all six characters puts the pair first.
Both modes cover em sizes from 1 to 12 units, word spaces from 0 to 7 units, and surplus widths from 0 to 24 units.
The [first three stages](../decisions/expansion-ladder-scope.md) open the word space, the mixed boundary, and the Japanese pair in order.
The last stage shares the rest across eligible gaps.
The [choice for two Western letters](../decisions/western-character-fourth-order-expansion.md), the three ceilings, the three reduction tables, and both values of `adjustment.remainder` give 36 policies.
All 3,110,400 lines have checks on the source break, the six positions and advances, and the line width.

The [Rust operation index](public-operations.tsv) links each public name and member to a contract test.
The check follows public type aliases and matches explicit type names in paths, constructors, and field access.
For a receiver whose type Rust infers, the check matches the member name.
Review the receiver type when assigning a test to an operation.
Run `just api` to check the links and `just ci` to run the tests.
