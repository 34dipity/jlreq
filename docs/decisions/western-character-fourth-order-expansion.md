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

**The question already existed and chose nothing.** `adjustment.expansion_order` has been a public enum with two variants since the policy space was written, and no line of any of the three engines read it.
A caller could write `Style::default().expansion_order(ExpansionOrder::Implementation)`, have it accepted, have it reported back by `Style::answers`, and get an identical layout.
That is a promise the library did not keep, and [`expansion-ladder-scope`](expansion-ladder-scope.md) recorded it as a defect in the derivation rather than a reading — which it was, for as long as the question was not addressed to a coordinate.

**The coordinate was there the whole time.** §3.8.4 step (d)'s Note and §E.2 note 11 are the only two sentences in JLReq that discuss a residual, fourth-stage opportunity between two Western characters, and they are about each other: one says the processing system decides,
the other says what deciding *yes* looks like.
`docs/conformance-deferrals.toml` had already written that connection down — it is the argument its own `E.2#11` entry makes at length —
and then drew the conclusion that no case could be authored, because "no question in `spec/derived/questions.tsv` is addressed to `E.2#11`".
That was true as a statement about the derivation and false as a statement about the document.
The same sentence appears in the `E.2#4` entry, and the answer there was to give the note's alternative a policy-selectable home rather than to leave it unimplemented; `spacing.inseparable_kind` is that home, and this is the same move at the neighboring note.

**A `[[non-observable]]` classification and a policy question are not the same claim.** The classification says JLReq requires no distinguishable output.
That is right, and it is precisely why this is a policy: where the document requires nothing, the answer belongs to the caller, and `docs/decisions/README.md`'s own rule is that the suite must then carry *both* readings rather than the one this project takes.
A rule that requires no single output but permits two is not outside the suite; it is the reason the policy space exists.

**The default does not move.** Every published profile answers `jis`, which is the table's own captured cell, so no existing layout, case, golden or census request changes.
The alternative is reachable only by asking for it by name.

## What would change it

A revision of §3.8.4 that states whether step (d) opens the cl-27-against-cl-27 boundary,
or a revision of §E.2 note 11 that withdraws the alternative or states a ceiling for it,
settles this directly and makes the question a behavior rather than a policy.
A Table 6 revision that fills the cell would do the same from the other side.

If a later reading finds a *second* coordinate step (d)'s Note reaches — its wording is "whether inter-character spacing should be added equally", of which the Western-character space is given as an instance ("This includes…")
rather than as the whole — then this answer widens to that coordinate too, and the census is where the two engines would be held to widening alike.
