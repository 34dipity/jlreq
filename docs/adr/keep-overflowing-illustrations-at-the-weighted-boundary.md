---
date: 2026-12-14
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->


# Keep overflowing illustrations at the weighted boundary

## Context

[JLReq §4.3.5](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#basic_ideas_about_illustration_positioning_in_JISX4051) describes relative placement after the line containing a reference.
Figures 276–279 move text in opposite directions on either side of the boundary.

## Decision

Measure the part inside the column after reserving the line gap.
Keep a fitting illustration there.
On overflow, default to keeping it at the foot if the inside length is at least twice the outside length.
Move every overlapping line, including the reference line, to the following column.
Otherwise put the illustration at the head of the following column and fill the vacated space with text.
Accept explicit positive weights as described in the note to §4.3.5.

## Alternatives

A majority test keeps an illustration with three units inside and two outside.
Moving the anchor before measuring changes the result whenever the illustration displaces the anchor itself.

## Consequences

Keep the original reference position until the engine chooses a column.
Compare lengths in full precision before rounding text positions to the grid.

## Confirmation

Compare the line positions in both figures at and near the boundary.
Revisit if a caption can split from its illustration.
