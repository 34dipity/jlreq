<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Compare legal line breaks by overrun and cost

## Context

Section 3.8.1 leaves paragraph scoring open.

## Decision

Honor mandatory cuts and exclude prohibited boundaries.
Compare total overrun first, then other charges.
Break ties by the earliest start of the last line and repeat backward.

The [formula check](../../xtask/src/lean/clauses.rs) preserves the exact condition.

```text
When *e*'s offset lies strictly inside a formula construct that spans the whole of the paragraph's source — §3.7.4's independent formula line — the charge is decided by the character immediately after the break, asked in this order: 0 if it is a math symbol (cl-17), 5,184,000,000 if it is a math operator (cl-18), and 10,368,000,000 otherwise.
```

Inspect the cluster that begins at *e*'s offset.
Test its class only when its source text is exactly one scalar value.
A cluster of two or more scalar values is neither a symbol nor an operator.

## Alternatives

A tolerance cutoff could discard every legal arrangement.

## Consequences

Equal overruns still require comparison.

## Confirmation

Compare short paragraphs with every legal partition.
Revisit the charges if JLReq defines a numeric cost.

[Full reading](../readings/line-break-cost.md)
