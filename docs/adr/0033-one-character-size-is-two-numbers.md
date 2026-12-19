---
date: 2026-09-07
status: accepted
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Keep inline and block sizes for ruby

## Context

JLReq §3.3.3 permits ruby with half the base em on the block axis and one third on the inline axis.

## Decision

Shape at the block size in `GlyphPlacement::font_size`.
Scale inline advances and offsets by `inline_size / font_size`.
Use the declared ruby scale for an occurrence before the document policy.

## Alternatives

A single font size would force equal proportions.
Scaling the screen x axis would condense the wrong direction in vertical text.

## Consequences

Renderers must use both sizes.
Resolve each axis to a positive 26.6 subpixel value with [nearest rounding](../decisions/em-fraction-rounding.md).

## Confirmation

Compose two ruby scales in one document in both writing modes.
Revisit scaling if a font supplies independent metrics for condensed ruby.
