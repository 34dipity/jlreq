---
date: 2026-12-14
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->



# Wrap body lines in whole character cells

## Context

[JLReq §4.3.3](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#id448) requires an integral character count beside an illustration.
[Figure 268](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#id449) recommends leaving a short strip empty.
The English example excludes fewer than nine characters.
The Japanese example includes nine in the exclusion.

## Decision

Keep full bands by default for horizontal text as in [§4.3.4](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#requirements_for_illustration_positioning_in_horizontal_layout).
Wrap text in nine cells on a 32-cell line.
Reserve a gap of one character by default.
Round the remaining measure down to whole cells and add any excess to the gap.
Exclude strips up to one quarter of the line.
Callers can choose the gap and the smallest usable cell count.
The thresholds adopt editorial advice as project policy.

## Alternatives

Requiring ten cells follows the Japanese example.
Placing text in every positive strip ignores the recommendation.

## Consequences

Line costs and breaks depend on the available strip at each position.

## Confirmation

Check eight, nine, and ten available cells, the quarter boundary, both writing modes, and nonintegral spacing.
