---
date: 2026-09-01
status: accepted
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Define defaults for furiwake and font registration

## Context

Callers often have no internal furiwake breaks or explicit family name.
A numeric font slot can recur in different libraries.

## Decision

Balance shaped clusters across furiwake columns, assigning extra clusters to earlier columns first.
Any internal caller break disables synthesis.
Read an empty family from the font, preferring name ID 16 to ID 1.
Match `FontId` by registration identity and share it across clones.

## Alternatives

Requiring manual splits and family names duplicates information.
Comparing slots alone can resolve a font from another registration.

## Consequences

Too few clusters still produce a core error.
Unknown families produce `font.unknown-family`.
Cache and layout comparison use the slot for deterministic results.

## Confirmation

Check explicit splits, malformed fonts, and two libraries with the same slot.
Revisit synthesis if a script requires a different balance rule.
