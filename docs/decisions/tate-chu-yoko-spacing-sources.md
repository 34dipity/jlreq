<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Use the four stated spaces beside tate-chu-yoko

## Context

Section 3.2.5 gives four amounts while Table 1 has six more cells around cl-30.

## Decision

Set natural spacing from the four amounts in §3.2.5.
Apply the reduction floors and stages only to space the line actually has.
Keep Table 6 expansion independent of the original amount.

## Alternatives

Adding the extra cells would introduce spaces absent from the prose.
Reducing an absent amount could create a negative gap.

## Consequences

A solid boundary can still expand.
A boundary touching a line tab participates in neither process.

## Confirmation

Check a middle dot beside a run under compression and expansion.
Revisit the source priority if JLReq explicitly combines the two sets of amounts.

[Full reading](../readings/tate-chu-yoko-spacing-sources.md)
