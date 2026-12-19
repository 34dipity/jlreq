<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Collapse Western word spaces at line edges

## Context

A proportional `U+0020` without a structural role can occur at either edge of a line.

## Decision

Give an ordinary word space zero advance at the head or end.
At the head remove the following Table 1 space.
At the end preserve the preceding Table 1 boundary.
Exclude adjacent sites from expansion and reduction.

## Alternatives

Restoring the original advance for reduction would let the cursor spend the same space twice.

## Consequences

A following opening bracket still receives its own §3.1.5 indent.
The same policy applies at warichu subline edges.

## Confirmation

Compare the two edges and a space with a structural role.
Revisit the treatment if a new role requires visible edge space.

[Full reading](../readings/line-edge-word-space.md)
