---
date: 2026-12-13
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Recalculate the tab advance after reduction

## Context

A start tab positions the following field at a specified stop.
Reducing a space before the tab changes the distance to the stop.

## Decision

Use the [line cost](line-break-cost.md) to select a break.
On the chosen line, recalculate each stop from the reduced cursor and field width.
Report any remaining overrun at the resulting line extent.

## Alternatives

Reusing the initial advance can move the field away from its stop.

## Consequences

With a stop at 3000 units and a reduced cursor at 1500, the tab must advance by 1500 units.

## Confirmation

Check the position and the line diagnostic in the [worked example](../readings/tab-targets-after-reduction.md).
