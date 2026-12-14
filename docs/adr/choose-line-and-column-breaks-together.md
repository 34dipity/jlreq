---
date: 2026-12-14
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->



# Choose line and column breaks together

## Context

An illustration can reduce a line's measure under [JLReq §4.3.3](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#id448).
A paragraph composed to the full measure can cross the illustration.
Moving a line across a column boundary changes its cost.

## Decision

Let the composition pipeline read the region model.
Keep the model independent of the pipeline.
Share candidate measurement, costs, and placement with continuous composition.
Compare the [line score](../decisions/line-break-cost.md), then region penalties and squared slack, then the sequence of cuts.
Cache paths only at equivalent continuation states.
Include the source position, line count, column and side, free space, references, and pending objects as applicable.
Keep competing prefixes if cost limits can reverse their order.
Count transitions toward the composition limit.

## Alternatives

A second pass over fixed lines can leave a better break unexplored.
A table indexed by byte offset alone merges paths with different available measures.

## Consequences

Search can reach the budget earlier.
Refuse the entire request if the budget runs out.

## Confirmation

Compare small exhaustive instances, including ties, forced breaks, and insufficient budgets.
