<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Reading: Western word spaces at line edges

- Applies to: line and warichu-subline geometry
- Standing: `Unstated`
- JLReq: §3.2.2, §B.2 note 13, §D.2 note 4, §3.1.5, §3.1.9

## Contract

A Western word space is U+0020 on the proportional frame with no role or role `text`.
A structural role prevents this treatment.

At a line head or end its advance is zero.
At the head, the Table 1 boundary after it is also zero, but an opening bracket after it is the first visible line item and receives §3.1.5's selected pattern.
At the end, the preceding Table 1 boundary remains unchanged because the authored space is still the line's last cluster.

Neither adjustment ladder uses a boundary beside the collapsed space.
Pattern ②'s half em is a line-head indent, not that removed boundary.
The same rules apply at warichu subline edges.

## Basis

JLReq requires no visible space for cl-26 at these edges and no reduction opportunity for that space.
Invisible author whitespace must not disable an explicit line-head bracket policy.
