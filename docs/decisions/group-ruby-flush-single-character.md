<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Start a single flush ruby character at the base origin

## Context

Section 3.3.6 describes flush spacing for a shorter group reading.
A single character has no interior gap.

## Decision

### The reading

Place the single ruby character at the start of its base.
Leave all surplus after it in logical order.

## Alternatives

Centering would add a leading offset that the flush method never assigns.

## Consequences

No interior site can receive extra space.
Horizontal and vertical drawing use the same logical position.

## Confirmation

Check a one-character reading on a wider base in both modes.
Revisit the offset if JLReq or Japanese Industrial Standards (JIS) X 4051 gives an explicit single-character example.

[Full reading](../readings/group-ruby-flush-single-character.md)
