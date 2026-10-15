<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# ADR-0011: the axes are types, and direction is data

- Status: accepted and implemented.
- Date: 2026-08-05

## Context

An integer does not identify its axis or whether it is a position or a length.
Naming conventions cannot prevent an inline value from entering block geometry or two positions from being added.

Writing direction is real input data.
The specification contains direction-dependent rules, while its remaining horizontal and vertical statements are mappings of the same logical axes.

## Decision

`Axis` is sealed, with `Inline` and `Block` as its only implementations.
`Offset<A>` is a position and `Extent<A>` is a signed length.
Their operations accept only the same axis, and only an offset and an extent can produce another offset.

Exact internal arithmetic uses `WideOffset<A>` and `WideExtent<A>`.
Keeping their `i64` representation private prevents exact coordinates, exact lengths and axes from becoming interchangeable before the single narrowing boundary.

Public constructors and accessors accept caller units because the library neither owns nor converts those units.
Inside product code, `docs/scalar-sites.toml` accounts for every use of that raw channel outside `axis.rs`, and the `scalar-site` and `raw-geometry-scalar` lints reject additions.

`WritingMode` remains an ordinary input value.
`docs/direction-sites.toml` accounts for every branch that names one of its variants, and the inventory gate holds its rule entries to the direction-dependent rules in `spec/derived/rules.tsv`.

## Consequences

Cross-axis arithmetic and position-plus-position arithmetic are compile errors.
An unavoidable raw conversion or direction branch requires an explicit gate change.
Renderers map the two logical axes to physical coordinates outside the core.
