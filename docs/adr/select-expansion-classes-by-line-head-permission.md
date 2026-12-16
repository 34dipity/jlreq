---
date: 2026-12-17
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Select expansion classes by line head permission

## Context

The [existing reading](../decisions/line-break-relaxation-reach.md) leaves permitted marks in their original Table 6 classes.
In `ー—日` that sends all 250 spare units to the second gap.

## Decision

Apply [Appendix E.2, notes 1–3](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#notes_a5) to both sides of each [expansion boundary](0021-table-6s-expansion-belongs-to-the-boundary.md).
Use the configured permission under either break mechanism at every adjustable boundary.
Keep the original classes at the strictest level.
Otherwise use katakana for prolonged sound marks and the corresponding script for small kana.
Treat U+3005 in cl-09 as cl-19 when permitted, replaced, or covered by the newspaper list.

## Alternatives

Applying the change only at actual line starts preserves interior spacing.
Both texts condition the rule on permission, which also covers interior marks.

## Consequences

Justification can change earlier break choices.
Preserve source classes and Table 2 behavior.
Revisit if JLReq restricts the rule to actual starts.

## Confirmation

Require both gaps to receive 125 units under each mechanism.
Check prohibited cases and the script classes in all engines and Lean.
