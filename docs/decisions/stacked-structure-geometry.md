<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Balance warichu within the available breaks

## Context

Section 3.4.2 asks for a permitted division and balanced sublines.
The permitted positions can prevent an even split.

## Decision

Use caller opportunities where present and consider cluster boundaries when none exist.
Prefer a balanced split among the legal choices.
Keep external spacing on the containing structure and internal spacing within each subline.

## Alternatives

Making balance mandatory could reject every split the caller permits.

## Consequences

The last character of a subline carries only its own body.
The line spacing passes can't use the seam between stacked sublines.

## Confirmation

Compare a restricted asymmetric split with a run that declares no break.
Revisit the candidates if §3.4.2 requires a particular table of opportunities.

[Full reading](../readings/stacked-structure-geometry.md)
