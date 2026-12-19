<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Keep opening brackets inside the line origin

## Context

Section 3.1.5 distinguishes three patterns for an opening bracket at the first visible position.

## Decision

Let `I` be the indent and `h` half the bracket's inline em rounded up.
Use `I` for pattern ① and `I + h` for pattern ②.
For pattern ③ use `max(0, I − h)` on the first line and zero on wrapped lines.

## Alternatives

Subtracting a half em unconditionally could place the bracket before the line origin.

## Consequences

The extra half em belongs to the bracket and stays rigid.
A collapsed Western word space leaves the bracket first.

## Confirmation

Test indents below and at half an em, including a wrapped line.
Revisit the floor if negative indentation becomes part of the contract.

[Full reading](../readings/line-head-opening-bracket.md)
