<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Which sites can expand before a centered tab

A centered field can exhaust every site after its tab.
[ADR 0049](../adr/0049-effective-prefix-capacity-for-terminal-center-tabs.md) lets the preceding field contribute only when the original stop remains valid.

## Keep the selected stop

Let the incoming cursor be 700 and the selected stop be 1,000.
The selector requires the cursor to remain below the stop.
The entire prefix can grow by at most 299 units.
If one stage uses 180 units, later stages together have at most 119.
The available sites and the origin floor can lower that limit further.

## Find the start of the eligible field

With no earlier line tab, the field begins at the line origin.
An unresolved tab starts a new field after its fixed fallback advance.
An attained start target, a character marker, or an origin fixed at the tab floor can also establish a boundary.

An earlier end or center target with a positive gap gives no linear response for the prefix.
In that case the existing tab response stands.
A valid paragraph can still end short of the requested measure.

## Distribute the space

Use only the tail boundary of a consumed unit and exclude the terminal boundary.
Apply Table 6 weights within disjoint prefix and suffix groups.
Preserve every earlier exclusion and charge the prefix quota across all stages.
The [arithmetic proof](reference-proof-boundaries.md) covers the scalar response.
Site discovery and allocation still require checks on the composed line.
