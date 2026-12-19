<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Align a tab to the first matching cluster

## Context

Section 3.6.2 names a specified character but leaves repeated and absent occurrences open.

## Decision

Search in source order up to the next line tab or line end.
Use the start of the first cluster containing the requested Unicode scalar.
If absent, align the end of the field.

## Alternatives

Treating offset zero as missing would move a match at the start of the field.

## Consequences

An empty field has the same start and end.
A marker outside a jidori range uses the whole reserved width.

## Confirmation

Compare a match at zero, a later duplicate, and an absent marker in both modes.
Revisit the search order if the specification names a different occurrence.

[Full reading](../readings/specified-character-tab-alignment.md)
