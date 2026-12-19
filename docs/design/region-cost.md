<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Compare partitions of a run of lines

[ADR 0034](../adr/0034-the-block-axis-is-a-search-with-no-specification.md) defines a policy for already composed lines.
The [independent test](../../crates/jlreq-core/tests/region_flow.rs) enumerates short partitions and scores each candidate without calling the [search](../../crates/jlreq-core/src/region.rs).

## Measure a candidate

Sum the block extents of the lines in `[a, b)`.
Add one gap between neighbors.
Region `r` offers `extents[r]` if the plan supplies it.
Later regions use the uniform extent.

Reject a partition that crosses a mandatory start or exceeds the region limit.
Reject an overfull region with more than one line.
Charge a single overfull line 1,000,000,000,000 units and report `layout.region-overfull`.

## Compare valid cuts

Add the square of each nonfinal region’s unused extent to the score.
An overfull region has zero unused extent.
A final region has no charge for unused space.

At a discretionary cut inside a paragraph, count the consecutive lines of the paragraph before and after the cut.
Charge 1,000,000,000 units if the first count falls below `orphan`.
Add another 1,000,000,000 if the second falls below `widow`.
A mandatory cut or a cut between paragraphs incurs neither charge.

For example, two nonfinal regions with unused extents of 3 and 3 cost 18 units before break penalties.
Extents of 0 and 6 cost 36 units.
The search prefers the first partition if all other costs match.
