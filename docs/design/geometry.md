<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# The coordinate system

The only thing `jlreq` returns is coordinates, and until this document existed it never said what they meant.
Where the origin is, which way each axis grows, what point a glyph's origin names, and whether that point is a baseline were all readable from the source and stated nowhere.
Three defects lived in that silence long enough to ship — each of them a disagreement between the cells a renderer would draw into and the cells hit testing was measuring against — and none was visible to any gate, because nothing in the repository drew anything or compared one rectangle to another.

So: the statements below are the contract.
[`jlreq::verify`](../../crates/jlreq/src/verify.rs) holds every layout to them, [`crates/jlreq/tests/geometry.rs`](../../crates/jlreq/tests/geometry.rs) asks it over a corpus assembled to make them branch, the facade fuzz target asserts them on inputs nobody wrote a test for, and [`crates/jlreq/examples/render_svg.rs`](../../crates/jlreq/examples/render_svg.rs) draws a layout so a wrong reading is visible rather than merely arguable.

## Axes

Physical coordinates are the screen's: **+x is right, +y is down**. There is one origin per layout, at the start of its first line, and every number `TextLayout` returns is in that space and in signed 26.6 fixed point.

Two axes are named after the text rather than the screen, and which screen axis each one is depends on the writing mode:

| | `HorizontalTb` | `VerticalRl` |
| --- | --- | --- |
| inline axis (along a line) | +x | +y |
| block axis (line to line) | +y | **−x** |

`VerticalRl` is the only place a physical axis runs backwards: columns progress leftwards,
so a later line has a *smaller* `x`.
Nothing else in the crate is signed against the reader's expectation.

## Cells

Every rectangle this crate returns is a **layout cell** — the space the composition gave a glyph, a line, or a whole layout.
It includes advance space, whitespace, and annotation cells.
It is not the ink of an outline: a rasterizer derives ink bounds from the selected face, size, variations, and synthesis, and ink may sit inside the cell or overhang it.

- `GlyphPlacement::cell_bounds` is one glyph's virtual body (仮想ボディ).
- `TextLine::bounds` covers the line's own text cell **and every cell in the line**, so a ruby line's bounds are taller than its `block_extent`, and so are the bounds of a line holding a cell that escaped.
  It is a union, not a claim: ask it what to repaint, never whether a cell is where it should be.
- `TextLayout::bounds` is the union of the lines'.

## The corner a placement names

`GlyphPlacement::origin` is the cell's **inline-start, block-end** corner.
Concretely:

| | `HorizontalTb` | `VerticalRl` |
| --- | --- | --- |
| `origin.x` | the cell's left edge | the cell's **right** edge |
| `origin.y` | the cell's **bottom** edge | the cell's top edge |

`draw_origin` is that point plus the shaper's own offset for the glyph.
`TextLine::origin` is the same corner of the line's text cell — inline-start, block-**start** — which is not the same convention, because a line grows away from its origin along the block axis while a glyph's origin sits at the far end of its own.

A tate-chu-yoko run is set upright inside vertical text, and that is all it changes.
Its members follow the paragraph's axes and the same corner rule as the other cells on their line.
Only the orientation differs.
`CoordinateTransform::TateChuYoko` keeps each member upright.
`glyph.advance().x()` gives its horizontal advance.
Along the inline axis the whole run stands at **one** position and occupies one em of it, however many members it holds.
Across the column each member gets its own advance and they sit side by side, and the line's block extent is `max(em, members × advance)` — a run wider than the em widens its line, which is intended.
The run then stands centered in whatever that comes to;
see [Constructs that are not plain body text](#constructs-that-are-not-plain-body-text).

Mapping a member's coordinates from its *own* orientation instead of the paragraph's put the run at an `x` equal to its position down the column — clear of the column entirely —
until `docs/adr/0029` settled that the paragraph decides the axes.

## The one thing `draw_origin` is not

**It is not the baseline.** A rasterizer that places an outline there puts every glyph one descent too far along the block axis — about a tenth of an em for a typical Japanese face,
which is small enough to look like hinting and wrong enough to misalign every underline.

The baseline is one em-relative descent from the cell's block-end edge, and `FontMetrics::descent` is negative, which is exactly the correction:

```rust
use jlreq::{FontLibrary, FontSize, LayoutOptions, LineExtent};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let font_path = std::env::args()
        .nth(1)
        .ok_or("pass a font file, e.g. NotoSansJP-Regular.otf")?;
    let mut fonts = FontLibrary::new();
    fonts.register_font(std::fs::read(font_path)?)?;
    let options = LayoutOptions::new(LineExtent::try_new(240.0)?, FontSize::try_new(16.0)?);
    let layout = jlreq::layout("日本語組版", &fonts, options)?;

    for glyph in layout.glyphs() {
        let cell = glyph.cell_bounds();
        let descent = layout
            .font(glyph.font_id())
            .and_then(jlreq::FontResource::metrics)
            .map_or(0.0, |metrics| metrics.descent());
        let baseline_y = cell.y() + cell.height() + descent * glyph.font_size();

        // The baseline is inside the cell, not at either edge: a rasterizer that draws at `cell.y()` is one whole em out and one that draws at the block-end edge is one descent out.
        assert!(baseline_y > cell.y() && baseline_y < cell.y() + cell.height());
    }
    Ok(())
}
```

`FontMetrics` exists for this.
`render_svg` uses exactly this expression, and SVG's `<text>` places its own baseline at the point it is given, so if the expression were wrong the example's glyphs would sit off their own drawn cells.

## One character size is two numbers

`GlyphPlacement::font_size` is the size the face is **set** at — the block-axis em.
`GlyphPlacement::inline_size` is the em across the inline axis.
They are equal for every glyph unless a [`RubyScale`](../adr/0033-one-character-size-is-two-numbers.md) said otherwise, and where they differ the glyph is *condensed*: JLReq §3.3.3 gives 三分ルビ a block extent of half the base em and an inline extent of a third, which is a narrowed reading rather than a smaller one, and no single scalar states it.

A reading is not the only thing that condenses.
`SpanStyle::with_scale` puts the same two numbers on ordinary text, which is how a caller states the two shapes the trade calls 長体 and 平体 — a character narrowed against its declared size, or flattened against it.
JLReq names neither, and `GlyphScale` says so: this is the channel, not a rule.

A renderer sets the face at `font_size` and scales the inline axis by the ratio:

```rust,ignore
let condense = glyph.inline_size() / glyph.font_size(); // 1.0 unless the ruby is condensed
```

The axis is the text's, not the screen's: it narrows a cell's **width** in horizontal writing and its **height** in vertical.
The cell already follows it — a cell's inline extent is the composer's advance, and the advance is condensed with the em — so `cell_bounds` needs no correction; only the outline does.

`docs/adr/0007` made the core's size anisotropic for this reason and `docs/adr/0033` carried it into this contract.

## What a line reports

`TextLine::inline_extent` is the length the measure was met at, **excluding hanging punctuation** — JLReq's ぶら下げ, where a full stop or comma is allowed past the measure.
The hung glyph is still placed and still has a cell, so `bounds` covers it and `inline_extent` does not.
A renderer painting a line background wants `bounds`; a caller asking whether the measure was met wants `inline_extent`.

A line may also hold more than its measure without hanging anything, when nothing in the adjustment ladder can give the remainder back.
That is not silent: it is the `layout.overfull` diagnostic.

`TextLine::block_extent` is the line's own text **plus the room reserved for its annotations** — ruby, emphasis dots, a reference mark, a superscript, a subscript.
The next line begins where that extent ends.

Where inside the line each of those sits is the part worth stating.
**A line's box holds everything the line draws**, in this order from the line's own origin:

| from | to | what |
| --- | --- | --- |
| `block_origin` | `+ room` | the annotation — ruby, emphasis dots, a reference mark, a superscript |
| `+ room` | `+ room + text` | the line's own characters |
| `+ room + text` | `+ block_extent` | the mirrored side — a subscript |

`room` is the largest block size among the annotations on that side of that line, so an annotation smaller than the room is drawn against the text rather than against the line's edge and annotations of mixed size finish together where the text begins.
In vertical composition every step runs the other way along the block axis, which is the ordinary axis mapping rather than a second rule.

The reading is published as [annotation-inside-the-line-box](../decisions/annotation-inside-the-line-box.md), because §3.3 fixes the *side* an annotation is on and states no box at all.
[ADR 0031](../adr/0031-a-line-reserves-annotation-space-on-the-wrong-side.md) records what this replaced: the room used to be reserved after the text while the annotation was drawn before the origin, which closes only while consecutive lines carry equal annotation extent —
so a bare line followed by an annotated one had the annotation drawn over its characters, and the first line's annotation fell outside the layout's own bounds.
`verify::inspect` reports either as `annotation-overlaps-another-line`, `jlreq_core::verify` states the box itself as `attachment-escapes-its-line`, and [`crates/jlreq-core/tests/annotation_box.rs`](../../crates/jlreq-core/tests/annotation_box.rs) composes the arrangement no conformance case had.

## The geometry a line is stated in is the specification's

A caller declares what its supplied advance covers, and for the five classes §3.1.2 names —
commas (cl-07), full stops (cl-06), opening brackets (cl-01), closing brackets (cl-02) and middle dots (cl-05) — the two answers describe one geometry from opposite directions.
The character advance "is half-width (half em)", and a given amount "will be inserted before or after the symbols, which makes them appear as if they were intrinsically full-width (one em)".
A font that reports one em for the comma has already put that amount inside the advance; a caller that reports a half em has not.

**Composition works in the geometry the specification states**, so a `Frame::FullEm` advance on one of those five classes is normalized by subtracting the amount §3.1.2 puts beside the character, split across the sides that section puts it on: after a comma, a full stop and a closing bracket; before an opening bracket; a quarter on each side of a middle dot.
Nothing assumes an em the caller did not supply ([ADR 0002](../adr/0002-caller-supplied-metrics.md)) — the amount is the advance in hand less the half em, so an advance at or below that half yields nothing to take.

Every unit taken is reported.
`TextLine::trims` names the cluster, the amount, the side and the sentence that took it, so a renderer wanting the cell the caller declared reconstructs it and a reader auditing a line can see that the composer subtracted rather than guess it.
Where the declaration and the advance cannot both be true — the ideographic frame over an advance too small to hold the space — the layout is still produced from the advance supplied and `layout.frame-contradicts-advance` says so.

Two consequences are worth stating because they are the ones that move geometry elsewhere:

- **A ruby overhang budget measures its neighbor here.** §3.3.8 gives two permissions with two bounds — over the *character*, "the overhang must not go beyond the … itself", and separately over "the half em spacing which is **added** after" it, compressed to whatever line adjustment left.
  They are two things only in this geometry; in an un-normalized full-em advance they are one, and an engine that measures the first against the supplied em grants the second by accident.
- **A trim follows the governing class, not the code point.** A comma inside a ruby base, an emphasis run, a superscript or a tate-chu-yoko run is classified to that construct's own class, and none of those is one of the five §3.1.2 names, so nothing is taken from it.

[ADR 0017](../adr/0017-normalized-line-geometry.md) decides this and [one-geometry-and-the-widow](../decisions/one-geometry-and-the-widow.md) publishes the reading.
[frame-normalization](../decisions/frame-normalization.md) records what the behavior replaced.

### The two sides of a final middle dot

The [frame decision](../decisions/frame-normalization.md) fixes the starting geometry.
The [English edition](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#sotd) governs the [reviewed passages](passage-roles.tsv).
The English parenthesis at snapshot line 23779 gives Table 4 a reducible half em after a comma.
The paragraph assigns the comma to stage five of Table 3 and stage three of Table 5.
The [Table 4 cell](../../spec/captured/table4.en.tsv) gives the pair only the following dot's quarter em.
The Japanese paragraph confirms the cell.
The Table 3 reading assigns each side its own reduction stage.

Set two marks on half-em frames with eight units per em and align them at the start.
Each body occupies four units.
The positions count units from the start of the line.

Set `。・` to a measure of 15 under Table 3.
One unit of pressure removes both quarters around the final dot at stage three.
Removing only one unit would give an extent of 15.
The dot starts at 8 and the line ends at 12.
The half em after the full stop survives, as D.2 note 2 requires.
Lines 3121 and 6572 conflate interior and final full stops or repeat the comma class.
Section 3.1.9 and the D.2 cells distinguish the full stop from the comma.
At a measure of 8 under Table 3, `、・` loses the comma's half em too.
The dot starts at 4 and the line fits.
Table 4 at a measure of 10 places the dot at 6.
An extra half em after the comma would move the dot to 10 before reduction.

Table 5 keeps a quarter em after the comma and both quarters around the dot.
At a measure of 13, the dot starts at 8 and the line overflows by one unit.
Now reduce the second em to four units and set its body to two.
The comma contributes four units and the dot contributes one unit on each side.
At a measure of 10, the comma can give back two units.
The result places the dot at 7 and ends at 10.
Charging either quarter at the comma's size would change the result.

A vertical `、・` with an explicit digit group separator suppresses only the comma's space.
The dot keeps both quarters until Table 3 removes them together.
Lines 3068 and 3105 differ across languages on numeric roles and writing mode.
The [published cases](rule-cases.tsv) name the role on each cluster.
The [pair test](../../crates/jlreq-core/tests/line_end_reduction.rs) covers both modes and all combinations of the separator and decimal point roles.

## Equal reductions of Western word spaces

The [English version](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#sotd) governs the two lists in [section 3.8.3](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#procedures_for_intercharacter_space_reduction).
At lines 6529 and 6591 the Japanese text ties reductions to character size.
Both English lists assign equal amounts to Western word spaces.
The English steps for middle dots inside a line explicitly call for proportional reductions.
For the first step only, the [distribution rule](../decisions/proportional-distribution-remainder.md) takes a weight of one for each space.
A space stops shrinking at a quarter of its own em.

One space can't distinguish the readings.
In `A B C`, give each letter an advance of 12 units.
The spaces measure 8 and 24 units at em sizes of 24 and 72.
A measure of 64 requires four units of reduction.
Taking two from each space puts `B` at 18 and `C` at 52.
A proportional split takes one and three, placing `B` at 19 and `C` at 52.
The [published case](rule-cases.tsv) checks the position of each letter because the line extent alone agrees.

## Half-em digits beside Japanese text

The note after Figure 103 in [section 3.2.6](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#handling_of_western_text_in_japanese_text_using_proportional_western_fonts) assigns half-width digits in Japanese text to cl-24.
Both languages distinguish proportional digits in cl-27.
Appendix A also lists digits under cl-19 without a width.
The specific note takes precedence over the unqualified listing.

At eight units per em, Table 1 adds two units between `日` and a half-em `4`.
Reading both as cl-19 would give a width of 12.
The expected width is 14 in either order.
A [digit with no role](../decisions/ambiguous-context.md) keeps the same class under the default [width policy](../decisions/grouped-numeral-qualification.md).
Appendix A.25 lists only digits 1 through 4 as possible unit symbols.
An explicit role selects cl-25 for those digits.
For example, a half-em `0` in `0k` stays in cl-24 even when the caller marks both as unit symbols.
The tie-break can choose only among classes that match the frame.

The English note on Figure 84 at snapshot line 3725 says the digit follows the unit.
The Japanese note and the printed pair `4k` put the digit first.
The example permits a break, as Table 2 does for cl-24 before cl-25.
Tables 1 and 2 decide the space and break for each order and each digit class.
At a measure of 9, a half-em `4` and a four-unit `k` in cl-25 need two lines.
Table 3 permits a one-unit reduction for a proportional `4` of the same width.
The pair then fits on one line.

## Short readings of a compound

[Section 3.3.7](../../spec/snapshot/index.html#positioning_of_jukugoruby_with_respect_to_base_characters) applies the mono-ruby rule if each reading has at most two characters.
[Appendix F](../../spec/snapshot/index.html#positioning_of_jukugoruby) assumes vertical katatsuki.
The examples show top alignment in a vertical column.
[Section 3.3.5](../../spec/snapshot/index.html#positioning_of_monoruby_with_respect_to_base_characters) centers a single reading in horizontal text.
The choice of jukugo layout leaves that rule in force.

Give each character of `地図` four units and each character of `ちず` two.
The horizontal readings start at 1 and 5.
Vertical katatsuki puts them at 0 and 4.
A run across two or more base clusters falls outside the single-base condition.

## Margins of a warichu or furiwake

[Section 3.4.2](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#character_size_for_inline_cutting_notes_and_line_gaps) compares the lengths of the two sublines.
The Japanese text at snapshot line 5484 refers to the midpoint of the string.
With advances 3, 1, and 1, two characters on the first subline give widths 4 and 1.
Splitting after one gives widths 3 and 2.
The English reading selects the closest widths with the longer subline first.

[Section 3.7.2](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#furiwake_processing) aligns the center of the furiwake with the center of the main text.
The English text at line 6124 also recommends one block per line.
The Japanese text requires each block to stay together.
A mandatory break between two blocks gives each a line even when both fit.
Breaks inside either block divide its sublines only.

[ADR 0030](../adr/0030-a-construct-is-centered-in-its-line.md) centers both constructs in the line.
The specification leaves a choice when the two margins differ by one unit.
Subtract the depth of the sublines and gaps from the depth of the line.
Halve the difference and round toward zero at the physical top or left, as for tate-chu-yoko.
The other margin takes the rest.
In a line of depth 3, two vertical sublines of depth 1 start at −1 and −2.
Two sublines of depth 2 start at 1 and −1.
The first extends one unit past the right edge.

## First lines and alignment

[Section 3.5.1](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#line_head_indent_at_the_beginning_of_paragraphs) describes indented paragraph starts.
[Section 3.5.2](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#line_head_indent_and_line_end_indent) measures the head indent from the start of the column.
At snapshot line 5661 the English edition also measures the end indent from the head.
The Japanese edition measures the end indent from the end.
The paragraph contract offers only a first-line head indent.
An end indent has no separate input or observable result.

[Section 3.5.3](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#single_line_alignment_processing) describes alignment when the content falls short of the measure.
The Japanese wording at line 5696 includes an exact fit.
Both readings leave zero space to distribute at an exact fit.
An overfull line also has no free space.
The profile keeps the start in place and reports the overrun.
With a measure of 1, end alignment by subtraction would start a 2-unit cell at −1.
A 3-unit cell would start at −1 under centering.
Both start at 0.
Centering leaves an odd spare unit at the end.
The [paragraph alignment test](../../crates/jlreq-core/tests/paragraph_alignment.rs) also checks the line after a forced break.

## The step between two cells is not an advance

Two of the three defects lived here, so it is stated rather than left to be inferred.

A cell's advance is what the composer **charged** it.
The distance to the next cell is a different number, and the composer is the authority on it:

- A conditional space at a class boundary is billed to the boundary, so each side's advance holds part of it and the next cluster legitimately begins *inside* the preceding advance.
  `漢`+`A` places one quarter em; deriving positions by summing advances places it twice.
- The room that a reading needs after a cluster is part of that cluster's advance.
  A mono base that stands alone between the tabs and the edges of its line reports only its own advance.
  A tab before such a base reports no advance once the reading has moved the base past the stop.
  The step to the next cell holds the whole room in both cases.
- The two halves of a tate-chu-yoko run share **one** inline coordinate and differ only in block, so the step between them is zero.
  Advancing anyway spends an em the line never had.
- A warichu or furiwake lane restarts at the construct's own inline origin.
  That step is backwards and it is real: the lanes stand side by side, so the cursor takes it.
  Clamping it at zero laid the lanes end to end and carried the error into every cell after them.
  Everywhere *else* a backwards step is visual reordering rather than a restart — the composer's coordinate is logical and the cells are walked in visual order — and there the cursor holds its place.

  The cursor can only take a restart while the two cells are still next to each other in the walk, which is why **the visual reordering runs over units rather than over cells**: a run of cells with one bidi unit owner is one unit on the line, takes one bidi level, and has its own cells expanded in logical order inside it.
  Reordering them one by one separated the lanes on a right-to-left line and put the second one past the measure, which is [ADR 0031](../adr/0031-a-line-reserves-annotation-space-on-the-wrong-side.md)'s second defect.
  A line holding no construct is one unit per cell.
  [The order a line is drawn in](#the-order-a-line-is-drawn-in) states the units, the level each takes, and the rule that orders them.

The `draw.cell` trace family records all three numbers — the composer's coordinate, the advance it charged, and the step actually taken — for every cell, precisely so that a disagreement among them is visible in a diff rather than only on screen.
`draw.line` then states the line's composed extent beside the coordinate its last cell reached.

## The order a line is drawn in

`visual_order` in `crates/jlreq/src/engine/result.rs` is the order the facade walks a line's cells in, and so the order their glyphs are drawn in: rule L2 of the Unicode Bidirectional Algorithm, run over units rather than over cells.
`proofs/lean/Jlreq/Bidi.lean` states what follows as definitions, and every theorem about them that [`THEOREMS.toml`](../../proofs/lean/THEOREMS.toml) freezes cites this section.

**Rule L2**

The workspace [lock file](../../Cargo.lock) selects `unicode-bidi` 0.3.18.
`unicode-bidi` uses [Unicode Standard Annex #9, revision 50](https://www.unicode.org/reports/tr9/tr9-50.html) for Unicode 16.0.0.
The [version policy](../adr/support-compatible-dependencies-and-check-unicode-data-by-operation.md) distinguishes bidirectional text from the Unicode tables in the core.
Its rule [L2](https://www.unicode.org/reports/tr9/tr9-50.html#L2) reads:

> From the highest level found in the text to the lowest odd level on each line, including intermediate levels not actually present in the text, reverse any contiguous sequence of characters that are at that level or higher.

A pass runs at every level from the highest down to the lowest odd one, whether a character has that level or not, and a line whose characters all have one even level takes no pass.
`BidiInfo::reorder_visual` runs this rule, and no other rule of the algorithm, over the levels it is given, one for each unit.

**What rule L2 is given.** Paragraph analysis first supplies the levels used for shaping.
After composition, rule L1 resets each completed line's separators and both the whitespace and isolate formatting characters that precede those separators or trail the line to the paragraph level.
Retained explicit formatting controls use the line's preceding level as the native implementation specifies.
A cell takes its first cluster's reset level, and every glyph reports its own reset cluster level for caret and hit-test queries.
The facade gives the native operation line-sized views of the existing paragraph analysis rather than copying or analyzing the whole paragraph for each line.
[ADR 0043](../adr/0043-line-bidi-levels-and-lane-ownership.md) records the checked source and range boundary.

**The units.** Public glyph attribution remains the innermost construct, the one of smallest span that `covering_construct` picks.
The private geometry owner is the outermost covering warichu, furiwake, or vertical tate-chu-yoko and is used only for lane restarts.
The bidi unit owner is the widest covering structural span, independently of that attribution and geometry owner.
The candidates are lane spans, tate-chu-yoko, jidori and formula ranges, and the actual base spans of ruby, reference-mark and script attachments.
A completed formula line keeps its cells together even where the formula permits breaks next to operators.
Ruby uses the span its producer actually placed: a mono or separate jukugo run, a whole grouped reading, or a phonetic run.
These choices use the validated core's structure and actual placement; absence of a line-break opportunity alone does not make arbitrary text a bidi object.
A maximal run of consecutive cells with one bidi unit owner is one unit, and every other cell is a unit of its own.
Emphasis alone introduces no unit, so its text undergoes the same internal L2 reversals as plain text.
Wherever rule L2 puts a unit, its cells are walked in logical order, so a run of one construct stays together in the walk however the line is reordered, which is what a lane restart needs.

**Nested structures remain whole.** Inner attribution does not split the outer structural span's bidi unit.
The lane owner still governs cursor restarts independently, so an atomic group containing a lane preserves that lane's geometry.
Each attachment names its actual paragraph-base span through the core's `base_range()` provenance, which the facade translates to document bytes.
Its displacement maps the logical start of that span to its visual start, including separately reordered ruby runs.
The minima of logical and visual base coordinates can come from different placements.
Annotation glyphs report that actual base span as their document `source_range()`.
Attachments with the same construct and actual base span form one reading for L1 and internal L2.
Its complete annotation range is the union of checked cluster ranges, so an internal space is not mistaken for a line tail.
Core placement gaps stay with their annotation cells during reordering.
Repeated emphasis marks remain separate readings, one per placement.
Annotation text is an inline stream and introduces no layout paragraph of its own.
Paragraph separators remain admitted control characters in the native SDK's single-paragraph inference context, including under `BaseDirection::Auto`.
This is the existing annotation domain, not a multiline-annotation API.

**The level a unit takes.** A unit takes the level of its first cell in logical order.
Cells hold the native `Level` type, which cannot carry a rejected embedding level.
The Lean model retains its raw-byte input domain and maps rejected levels to level 0 before the vector bridge constructs native inputs.
Taking the first cell's level is this facade's choice and not the algorithm's.
UAX #9 [treats an inline object](https://www.unicode.org/reports/tr9/tr9-50.html#Bidirectional_Character_Types) as U+FFFC OBJECT REPLACEMENT CHARACTER, whose bidirectional class is Other Neutral, so the text around the object resolves its level.
The two agree when every cell of a construct has one level, and differ when its cells have different levels: the unit then takes its first cell's, whatever the text around it is.

## Constructs that are not plain body text

[ADR 0030](../adr/0030-a-construct-is-centered-in-its-line.md) fixes the center of each construct.
The composer measures the whole line before placing its members.

- **Warichu** fits two sublines into one em.
  The `jlreq` crate halves each character size, advance, and offset before composition.
- **Furiwake** places sublines side by side, each as deep as its deepest member.
  Gaps count only between sublines.
- **Tate-chu-yoko** centers the group across the column.
  The sum of the advances can exceed one em.
  In that case the line grows to fit the whole group.

In `VerticalRl` the first warichu subline lies on the right.
Each subline follows source order.
The [reading order test](../../crates/jlreq/tests/geometry.rs) checks four characters.
With only two characters, each subline holds just one.

Exact coordinates are in [`crates/jlreq/tests/construct_geometry.rs`](../../crates/jlreq/tests/construct_geometry.rs);
[`crates/jlreq/tests/construct_matrix.rs`](../../crates/jlreq/tests/construct_matrix.rs) sweeps every construct the builder offers at every length from one cluster to five in both writing modes and pins the set of unsound combinations exactly.
That sweep is what found two of the three defects: each construct had been tested at exactly one length, and for tate-chu-yoko that length was the one where its displacement cancels.
Its list is empty: the twenty-four annotation combinations ADR 0031 recorded are corrected, and the shape is kept so that a regression arrives as a row naming the construct, the length and the writing mode.

## Where each statement is enforced

| statement | held by |
| --- | --- |
| lines partition the source, separators excepted | `verify::inspect` — `coverage-*`, `lines-do-not-meet` |
| lines never overlap and never reverse direction | `verify::inspect` — `lines-overlap`, `block-progression-reverses` |
| a cell stays inside its line on the block axis | `verify::inspect` — `cell-escapes-its-line` |
| an **interior** cell stays inside the measure (inline axis) — a run at the line's end is ぶら下げ, a run at its start is excused only alongside one at its end ([ADR 0032](../adr/0032-a-forced-break-leaves-a-line-that-under-reports-itself.md)) | `verify::inspect` — `cell-escapes-the-measure-silently` |
| an annotation stands beside its base, not over it | `verify::inspect` — `annotation-overlaps-its-base` |
| an annotation stands on no other line's text | `verify::inspect` — `annotation-overlaps-another-line` |
| an annotation stays inside the room its own line reserved | `jlreq_core::verify::inspect` — `attachment-escapes-its-line` ([the reading](../decisions/annotation-inside-the-line-box.md)) |
| a caret stands on some line | `verify::inspect` — `caret-stands-on-no-line` |
| a click in a cell **no other cell holds** answers with that cell's bytes — cells are em boxes over proportional advances, so where two of them share a point the owner is `better_hit`'s tie-break, not a geometric fact ([ADR 0032](../adr/0032-a-forced-break-leaves-a-line-that-under-reports-itself.md)) | `verify::inspect` — `hit-test-misses-its-own-cell` |
| `origin` is the cell's inline-start, block-end corner | a unit test, because both sides are derived from the same fields and a check with no possible witness is a guess |
| the exact coordinates of a known layout | `crates/jlreq/tests/geometry.rs` |
| every step the facade took | the `draw.cell` and `draw.line` goldens |
| the baseline conversion | `examples/render_svg.rs`, by looking at it |
