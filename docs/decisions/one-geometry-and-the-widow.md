<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Use normalized widths throughout widow correction

## Context

A full-em punctuation frame may contain space that §3.1.2 assigns to a boundary.
A second pass for a short last line must measure the same text.

## Decision

Use normalized advances for fitting and ruby overhang.
Apply the trim for the effective class.
Retry a short last line with the requested threshold only after composing the ordinary solution.

## Alternatives

Accepting any retry that meets the threshold could remove a line or force content beyond the measure.

## Consequences

Use the retry only if it meets the threshold within the measure and preserves the line count.
Otherwise keep the first result and report `layout.widow`.

## Confirmation

Compare equivalent frames and a paragraph whose threshold would remove a line.
Revisit the restriction if §3.5.4 permits a different remedy.

[Full reading](../readings/one-geometry-and-the-widow.md)
