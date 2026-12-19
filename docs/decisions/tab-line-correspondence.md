<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Count tab stops between mandatory breaks

## Context

A line can pass every remaining stop before reaching its next tab.
Section 3.6.3 leaves the fallback width and the counting interval open.

## Decision

Take stops in position order inside the measure.
End the line at a tab with no reachable stop, subject to construct restrictions.
At the line head keep the tab and give it one em.

The [source check](../../xtask/src/lean/clauses.rs) uses the published wording.

```text
§3.6.1's count of stops is enforced between mandatory breaks, and a surplus is allowed.
"The same number" is read as a floor and not as an equality.
```

## Alternatives

Requiring exact counts would reject text that uses only part of a reusable stop set.

## Consequences

An unused stop still has to lie inside the measure.
A tab inside a stacked lane follows that lane's geometry.

## Confirmation

Compare a spare stop, a missing stop, and a stop on the measure.
Revisit the fallback if §3.6.3 gives a width.

[Full reading](../readings/tab-line-correspondence.md)
