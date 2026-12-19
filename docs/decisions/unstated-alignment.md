<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Justify a paragraph when alignment is absent

## Context

The paragraph schema lists four alignment values but supplies no default.
A missing field leaves the intended treatment of a short nonfinal line open.

## Decision

Justify lines to the measure except for a short last line.
Keep an explicit `start` request as a distinct choice.

## Alternatives

Treating omission as `start` would leave earlier lines short even when Table 6 provides a legal expansion site.

## Consequences

A widow correction can shorten the penultimate line.
With no alignment field, the composer can open that line back to the measure.

## Confirmation

Compare omitted and explicit `start` alignment on the same widow case.
Revisit the default if the protocol schema specifies one.

[Full reading](../readings/unstated-alignment.md)
