# Complete font state in replay identities

Status: Proposed.

## Context

A replay can reproduce a layout only when its font selection and rendering inputs agree.
Matching face bytes alone misses primary selection, fallback order, registration order, selected variation axes, and synthetic styling.
The existing difference-reporting API returns references to expected faces, so it cannot explain extra faces when the expected library is empty.

## Decision

Capture selection and rendering state on each face record in `jlreq.replay/1`.
Interpret absent fields in legacy records as the original registration-order defaults with no selected axes or synthesis.
Validate primary cardinality, fallback ranks, variation tags, and numeric ranges while reading.

Use `Bundle::matches_fonts` as the complete identity predicate, including empty libraries and extra registrations.
Keep `mismatched_faces` as an explanation of differences against captured registrations.
Keep deliberate replay against a different supplied library available to callers.
Do not invent a synthetic expected face to report an empty-library difference.

## Consequences

The format carries enough state to detect a changed font environment without embedding font bytes.
New records are more explicit, and earlier readers that reject unknown fields will reject them.
The current reader retains legacy record support.
The [regression tests](../../crates/jlreq/tests/replay.rs) cover ordering, priority, cardinality, duplicate registrations, malformed state, and legacy records.
