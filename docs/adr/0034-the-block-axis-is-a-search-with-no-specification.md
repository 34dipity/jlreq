<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# ADR-0034: the block axis is a search, and it answers no sentence of JLReq

- Status: accepted
- Date: 2026-09-15
- Resolves the pagination deferral in [ADR 0027](0027-the-layout-is-the-editor-surface.md); applies [ADR 0015](0015-the-crate-graph-and-the-inline-line-seam.md) to the other axis; declines to apply [ADR 0024](0024-independent-reference-engines.md) to it, and says why.

## Context

ADR 0027 excluded pagination and column flow with two sentences: block-axis partitioning is break selection, which ADR 0015 places in the core, and no core capability existed.
It also observed that the line metadata it was adding — paragraph ordinals, per-line extents — was "deliberately sufficient for a consumer to implement column flow by re-laying per region."

That observation is true of the easy half and false of the hard one.
Filling a region until the next line does not fit is a scan a consumer writes in five lines.
What a scan cannot do is *choose*: an orphan left at the foot of one region and a widow stranded at the head of the next are avoidable only by leaving an **earlier** region short, which means weighing one against the other across the whole run.
That is a shortest path over the places a break may fall — the same problem the inline axis already solves, one dimension apart.

There is a second thing the exclusion did not say, and it is the harder one.
**JLReq states nothing this search could be derived from.** §2 specifies the 基本版面 (kihon-hanmen) and §4 the placement of headings, notes, illustrations and tables on one; `xtask/src/inventory.rs` scopes the rule inventory to §3 and Appendices B through F precisely because this library answers for neither, and "a rule nothing can answer for could never gain the conformance case ADR 0013 requires of every inventoried rule."
A cost function for page breaks is therefore not a reading of a silence in JLReq.
It is this project's own invention, in a place JLReq does not reach.

## Decision

**1. The capability is built, in the core, and every number in it is the caller's.** `jlreq_core::flow` cuts a run of lines into regions under a `RegionPlan`.
The plan states the block extent a region offers, the extents of any leading regions that differ, what stands between two lines of one region, how few lines of a paragraph may be left at a foot or a head, and a cap on the region count.
A `FlowLine` states a line's source range, the block extent it consumes, the paragraph it belongs to, and whether it must begin a region.
None of that is derived from a specification; all of it is supplied, which is [ADR 0002](0002-caller-supplied-metrics.md) unchanged.
`jlreq::TextLayout::flow` is the same thing in the physical units the facade's boundary uses.

A region is a bounded piece of the block axis and nothing more.
Where the regions then go —
side by side as columns, one after another as pages — is the consumer's, which is what makes columns and pages one feature rather than two.

**2. The cost function is published here, in full, because nothing else states it.** For a region holding lines `[a, b)` at ordinal `r`:

- it consumes the sum of those lines' own extents plus one line gap between each pair, never one before the first;
- it is offered `extents[r]`, or the plan's uniform extent once that list runs out;
- unless it is the run's last region, it is charged the **square** of the slack it leaves,
  which is the shape the inline axis already charges a line that did not fill its measure:
  two half-empty regions are worse than one full and one empty, and the square says so;
- the last region is charged nothing, because a page that ends is how a document ends;
- if it consumes more than it was offered and holds more than one line, the arrangement is not considered at all — some other arrangement holds those lines.
  If it holds exactly one,
  it is charged `OVERFULL_PENALTY` and reported as `layout.region-overfull`, because [ADR 0010](0010-prohibition-is-not-a-penalty-value.md) applies here too;
- the break that ends it is charged `BREAK_PENALTY` once for an orphan and once for a widow.
  Both are statements about a paragraph and not about a region, so neither depends on where the region began: an orphan is fewer than `orphan` lines of the paragraph's own head standing before the break, a widow fewer than `widow` of its own tail standing after it.
  A break falling between two paragraphs is charged nothing, which is where a break belongs.
- a line that must begin a region is a wall: no arrangement spans it, at any cost.

**3. The reference engines do not implement it, and the protocol does not carry it.** This is the load-bearing half of the decision.
ADR 0024 built `engines/ocaml/` and `engines/racket/` to extend double entry from transcription to behavior — to catch "a rule this project believes it implements correctly … but whose behavior was never actually derived from JLReq or from the machine-readable `spec/` tables."
Each engine is built from `spec/` and the public protocol contract only, and is barred from reading `crates/jlreq-core/src/`.

An engine cannot derive the paragraph above from `spec/`, because `spec/` does not contain it.
The only way a second engine could answer a block-axis request identically is for someone to hand it this cost function — and three transcriptions of one invented function agreeing is not evidence about anything.
It would look exactly like the three-engine agreement that *is* evidence everywhere else in this repository, which makes it worse than no check: a reader would take it for the same kind of fact.

So the block axis gets no census kind, and the protocol stays at what it carries today.
(The census has since grown an eleventh kind, `policy`, for a different reason: it asks every answer JLReq itself permits, which is a question `spec/` does answer.)

**4. What holds the block axis instead is stated, and is not weaker for being different.**

- `jlreq_core::verify::inspect_flow` checks every structural claim a caller may make about a `Flow`: that the regions partition the placed range, that none is empty, that each one's stated extent is what its own lines and gaps come to, that none overflows with room to break, that none spans a forced break, that each was offered what the plan offers at its ordinal, and that `placed` is what the regions actually cover.
  It runs on every flow the tests and the fuzz target produce.
- An **exhaustive oracle** re-derives the optimum.
  The block axis has one candidate per line boundary and no legality question to ask first, so the whole arrangement space is the power set of the interior boundaries — enumerable outright for runs of up to nine lines.
  The oracle in `crates/jlreq-core/tests/region_flow.rs` is written from the paragraph above rather than from `region.rs`, so the two can disagree, and it is run over every shape the cost function distinguishes against every plan shape.
  This is the same mechanism the inline search is already held to by `oracle_chosen`, and it is the honest one for a dynamic program: a DP's optimality is a mathematical claim about a stated objective, which a second language re-implements rather than re-derives.
- A fuzz target flows arbitrary runs under arbitrary plans and asserts the invariants.

## Consequences

A consumer paginates without writing a search.
`jlreq::RegionPlan` and `jlreq::TextLayout::flow` add five public types and one method to the facade; the core adds six and one function.
The census, the conformance suite and the two reference engines are untouched, and this ADR is the reason they are.

The cost function is now a published contract.
Changing a penalty changes which arrangement a caller gets, and the oracle test will not notice — it reads the same page this ADR does.
So a change to the numbers above is a change to this ADR, and to the oracle, in one commit;
that is the discipline that replaces the one three engines would have supplied.

What is still not here: anything §2 or §4 states.
This library does not design a kihon-hanmen, does not place a heading, a note, an illustration or a table, and does not decide *when* a 改ページ or a 改段 falls — a caller states that, through `TextLayout::flow_breaking_before`.
Those remain out of scope for the reason `xtask/src/inventory.rs` gives, and this ADR does not widen it.
