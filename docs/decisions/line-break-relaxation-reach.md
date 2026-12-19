<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Apply common prohibitions before relaxing line breaks

## Context

Appendix C.3 names both common prohibitions and exceptions for individual levels.

## Decision

Check the actual classes first.
Prohibit breaks after cl-01 or cl-28 and before cl-02, cl-29, cl-06, or cl-07.
Relax only the listed cases at the selected level.
Apply reclassification to Table 2 and use the actual class in Table 6.

## Alternatives

Reclassifying first could open a boundary that every level prohibits.

## Consequences

The `very-loose` level can separate identical characters only after the common checks.
A declared warichu bracket keeps its structural class.

## Confirmation

Test repeated brackets across levels and compare break permission with expansion.
Revisit the scope if §C.3 makes its lists illustrative.

[Full reading](../readings/line-break-relaxation-reach.md)
