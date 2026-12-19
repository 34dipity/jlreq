<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# How ruby on a wrapped line reached the preceding line

The original two-line example in [ADR 0031](../adr/0031-a-line-reserves-annotation-space-on-the-wrong-side.md) used a 1,000-unit body and a 500-unit annotation.
The first line occupied `0..1000`.
The next line began at 1,000 and reserved 1,500 units.

The composer drew the second body at `1000..2000` and its ruby at `500..1000`.
The ruby missed its own base and covered half of the previous line.
Checking only the base could never detect the overlap.

## Reproduce the change in line ownership

With three clusters in the narrow fixture the ruby occupied `-512..0` on the first line.
Adding a fourth cluster moved the construct to the next line.
Its ruby then occupied `512..1024` inside the previous body at `0..1024`.

The [core test](../../crates/jlreq-core/tests/annotation_box.rs) now places the leading annotation inside the line.
In the 1,000-unit example the annotation starts at 1,000 and the body starts at 1,500.
The [construct matrix](../../crates/jlreq/tests/construct_matrix.rs) checks the effect of wrapping in both writing modes.

## Keep lane restarts with the construct

A separate failure occurred when visual reordering split a furiwake.
A backward step intended to start a lane reached a cell outside the construct.
The [reordering test](../../crates/jlreq/tests/construct_geometry.rs) checks the lanes together.
[ADR 0043](../adr/0043-line-bidi-levels-and-lane-ownership.md) describes the distinction between nested geometry and the public attribution of a cell.
