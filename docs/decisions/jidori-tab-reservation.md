<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Resolve line tabs before distributing jidori space

## Context

A tab depends on its line position.
Its shaped advance alone can't predict how far the cursor moves.

## Decision

Measure the run at its actual origin and resolve its line tabs.
Freeze the resulting shares and width floor in source order.
Apply the shares during final placement without adding a second jidori amount to the resolved tab.

## Alternatives

Estimating the run from unresolved tab advances could reserve the same gap twice.

## Consequences

A later change in the origin can shrink an alignment gap to zero.
The run keeps at least its declared and natural lengths.

## Confirmation

Compare a stop inside and beyond the reserved length.
Revisit the order if JLReq assigns priority between tab alignment and jidori.

[Full reading](../readings/jidori-tab-reservation.md)
