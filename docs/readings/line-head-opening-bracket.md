<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Reading: line-head opening brackets

- Applies to: `spacing.line_head_opening_bracket`
- Standing: `Unstated` for integer geometry
- JLReq: §3.1.5, §B.2 note 17

## Contract

Let *I* be the ordinary line indent and *h* be half the bracket's inline em, rounded up.
The bracket is the first visible line item, including when one collapsed Western word space precedes it.

- Pattern ① uses *I*.
- Pattern ② uses *I* + *h*.
- Pattern ③ uses max(0, *I* − *h*) on the first line and zero on wrapped lines.

The synthesized half em belongs to the bracket, is rigid, and cites §3.1.5.
No pattern places a bracket before the line origin.
