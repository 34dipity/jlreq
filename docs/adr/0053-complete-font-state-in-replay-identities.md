---
status: proposed
---

# Include font selection and rendering state in replay identity

## Context

The same face bytes can produce different layouts when priority, fallback order, variation axes, or synthesis change.

The [proposal for one replay format](write-one-replay-format-for-every-document.md) replaces the defaults for missing face settings.

## Decision

Store face state in `jlreq.replay/1`.
Use registration order and the original rendering defaults for legacy entries.
Validate ranks, primary selection, tags, and ranges.
Use `Bundle::matches_fonts` for complete identity and `mismatched_faces` for explanations.

## Alternatives

Comparing just face bytes would miss registrations that affect selection.

## Consequences

An empty library can differ from one with extra registrations even when no expected face exists to report.
Callers can still choose a different library for replay.

## Confirmation

Run the [replay cases](../../crates/jlreq/tests/replay.rs) with malformed and legacy data.
Revisit identity when a new font option can change layout.
