<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Why a line reported 1,024 units for a span of 1,664

The original [geometry case](../../crates/jlreq/tests/geometry.rs) used horizontal text at size `8.0` with a measure of `16.0`.
The input was `"\u{fffd}\u{fffd}Zc !\u{fffd}"`.

Without a declared break the first line covered bytes `0..10` and measured 2,485 units.
The second covered `10..13` and measured 512.
Both matched their cells.

## Break at byte 8

The first line still matched its span of 1,845 units.
The next line held three 512-unit cells and a gap of 128 units.
The cells occupied `-128..384`, `384..896`, and `1024..1536`.
The line reported exactly the measure of 1,024 units.
Centering the same text preserved the error.

The composer gave the leading space zero advance but offered its original width for reduction.
The cursor could move behind the line origin.
[ADR 0032](../adr/0032-a-forced-break-leaves-a-line-that-under-reports-itself.md) removes the same capacity from the reduction pass and its search index.
The corrected example spans three lines.
The diagnostic `layout.overfull` identifies the line that the declared break made too long.

## Check hit testing independently

Two cells can overlap when punctuation extends past the line end or a proportional advance spans less than one em.
Test whether a cell center returns its own bytes only when no other cell intersects the interior.
A shared point exercises the tie rule.
The [geometry checks](invariants.md) also test whether another line captures a point that belongs to a single cell.
