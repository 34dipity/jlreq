---
date: 2026-12-17
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Rotate vertical script complexes

## Context

[Section 3.7.1](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#superscripts_and_superscripts) groups a superscript or subscript with its base.
[Note 149](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#n149) turns the complex clockwise in vertical text.
All four engines leave a full-em base and full-em script upright.

## Decision

Rotate both parts by 90 degrees in vertical text.
An explicit tate-chu-yoko span takes precedence for its base cells.
If the span contains the entire script base, keep the script upright.
Keep the caller's advances, sizes, and [script positions](select-script-positions-in-measured-documents.md).

## Alternatives

The [frame rule](0041-haskell-native-source-proof-fragments.md) keeps existing outputs but can rotate just one part.
Inferring tate-chu-yoko from length would require a cutoff the section leaves open.

## Consequences

Recorded vertical layouts can change.
Keep the [frame checks](0042-reference-tab-source-proofs.md) for ruby and reference marks.
Revisit precedence if JLReq defines partial overlaps.

## Confirmation

Check both modes, script positions, frames, and explicit tate-chu-yoko.
Compare each engine pair and reject a shared upright answer.
