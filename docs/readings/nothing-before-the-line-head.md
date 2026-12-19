<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Reading: nothing before the line head

- Applies to: line measurement, adjustment and placement
- Standing: `Unstated`
- JLReq: §3.1.5, §3.1.6, §3.8.1–§3.8.4, §B.2 note 13, §D.2 note 4

## Contract

These clusters set no width at a line head:

- a Western word space as defined by [line-edge-word-space](line-edge-word-space.md);
- the ideographic space carried after a cl-04 cluster whose role is `sentence-terminator`.

Their following Table 1 boundary supplies no reduction or expansion site.
An opening bracket after a collapsed Western word space still receives [§3.1.5's line-head pattern](line-head-opening-bracket.md).
The sentence-final space has no such exception because §3.1.6 explicitly requires tentsuki.

Pattern ③ clamps its first-line indent at zero.
A line that still cannot fit is overfull; adjustment never moves content before the line origin.
