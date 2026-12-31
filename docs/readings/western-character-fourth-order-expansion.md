<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Reading: whether the space between two Western characters (cl-27) is an expansion site

- Applies to: `jlreq_core::pipeline::adjustment::boundary_expansion_site` (§E.2 note 11's coordinate, read under `Style::expansion_order`)
- Standing: `Unstated`
- JLReq: §3.8.4 item (d) and its Note, §E.2#11, Table 6

## The silence

§3.8.4 states the expansion ladder as four steps.
Step (d) is the residual one:

> In addition to the adaptation in the manner of (a), (b) and (c), in cases where such
> processing is not possible, spacing is added equally with proportional character size,
> with the exception of places which require the inseparable character rule (bunrikinshi).

Its own Note then says that JIS X 4051 adds something to it, and names the one coordinate that addition is about:

> JIS X 4051 provides a definition in addition to (d). This says that it depends on each
> layout processing system whether inter-character spacing should be added equally. This
> includes the spacing between Western characters (cl-27).

§E.2 note 11 states the same coordinate from the table's side:

> There is an alternative way to give a fourth order opportunity for inter-character spacing
> expansion with respect to the corresponding character size, between two consecutive
> Western characters (cl-27).

Table 6's own cl-27-against-cl-27 cell is blank.
`spec/captured/table6.en.tsv`'s reconciliation note records that the blank is the source PDF's own fill color and not a placeholder: note 11 sits *on* a white cell and offers its fourth order "only as a deviation from the table's own default reading".
So the document states a default and an alternative at one coordinate, and the sentence that permits choosing between them is step (d)'s own Note — 処理系定義, a matter for the layout processing system.

What it does not say is which one a conforming engine sets.
Both sentences are in the document; neither withdraws the other.

## The reading

> **Both readings are selectable.** `adjustment.expansion_order` is the published policy
> question — `jis` for the table's own blank cell and `implementation` for note 11's
> alternative — and the conformance suite carries both at the coordinate where they part.

The two answers `spec/derived/questions.tsv` already inventories for `adjustment.expansion_order` are exactly these two sentences, and they are given exactly these two behaviors:

- `jis`, the answer all five published profiles select, rests on "In JIS X 4051, the following processing order is defined" — the sentence that introduces steps (a) to (d) together with the table those steps read.
  Under it Table 6's blank cell stands, and the space between two consecutive Western characters is not an expansion site at any stage.
- `implementation` rests on "it depends on each layout processing system whether inter-character spacing should be added equally".
  Choosing it is the processing system exercising that discretion, and what it then does is the thing §E.2 note 11 describes in so many words: a *fourth order* opportunity, expanded *equally with respect to the corresponding character size*. That is the residual stage this implementation already has — `ExpansionSite { bounded: None, residual: true }`, distributed in proportion to each site's own character size after stages one to three are exhausted — so the answer adds a site to a mechanism rather than a mechanism.

Nothing else moves.
The answer is read at one coordinate, the one both sentences name, and `jis` leaves every layout exactly where it was.

## Why

A test that checks only the selected value of `adjustment.expansion_order` could pass even if the choice had no effect on the layout.
The [coverage ledger](../rule-coverage.toml) links `E.2#11` to a pair of cases with the same input text and measure.

In `E.2-note-11/two-western-characters/table-six-leaves-the-space-closed`, the first line contains `日AB日`.
The first letter starts at 2000 units and advances by 1000 units.
The second starts at 3000 units, so the gap is zero.

In `E.2-note-11/two-western-characters/fourth-order-opportunity-opens`, the first letter starts at 1834 units.
The second starts at 3167 units.
The advance of `A` stays at 1000 units.
The gap increases to 333 units while the line width stays at 6000 units.

The [expansion rule](../../crates/jlreq-core/src/pipeline/adjustment.rs) keeps the choice local to the boundary between two Western characters.
The [expansion ladder](expansion-ladder-scope.md) governs how the other sites share the remaining space.

## What would change it

Revisit the [decision](../decisions/western-character-fourth-order-expansion.md) if §3.8.4, Appendix E.2 note 11, or Table 6 specifies a single treatment of the cl-27 pair.
If the note applies to another class pair, add a distinguishing input and compare the engines on both pairs.
