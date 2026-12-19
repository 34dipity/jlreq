<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Take medial quarter-em spacing from the mark

## Context

The third note in §3.1.6 leaves the referent of the quarter em open when neighboring characters differ in size.

## Decision

Use the mark's own inline em on either side.
Supply a rigid quarter em at an interior boundary only when Table 1 gives no terms.
Preserve existing terms and decline the line-edge override.

## Alternatives

Replacing a table contribution would discard its original referent.
Using the neighbor's em would make unequal sides for a single mark.

## Consequences

The medial rule can apply before a closing bracket.
The sentence-final exception doesn't transfer to the medial case.

## Confirmation

Compare mixed sizes, existing terms, and a line edge.
Revisit ownership if §3.1.6 identifies another referent.

[Full reading](../readings/sentence-medial-dividing-mark.md)
