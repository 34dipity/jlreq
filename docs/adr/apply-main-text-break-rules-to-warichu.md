---
date: 2026-12-14
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Apply main text break rules to warichu

## Context

[JLReq 3.4.2](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#character_size_for_inline_cutting_notes_and_line_gaps) applies the main text rules when the note fits on one line.
[Balancing alone](../decisions/stacked-structure-geometry.md) can place small kana at a prohibited line head.

## Decision

Consider the supplied divisions when present.
Otherwise consider cluster boundaries outside indivisible units.

Prefer a permitted break.
Apply the same preference within each part of a longer note as a project rule.
Prefer a second line no longer than the first.
Break ties by the smallest length difference and then the earliest position.
Preserve the balance rule if no candidate permits a break.

## Alternatives

Leaving an indivisible word on one line changes the geometry of existing notes.

## Consequences

Measurement and placement must share the paragraph style.
[Figures 148 and 149](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#handling_an_inline_cutting_note_when_it_straddles_two_kihonhanmen_lines) show the order of the parts.
Reconsider the fallback if JLReq specifies how to divide an unbreakable note.

## Confirmation

Use four equal widths with small kana in positions two and three.
Under `very-strict`, split after the third character.
Under `strict`, split after the second.
