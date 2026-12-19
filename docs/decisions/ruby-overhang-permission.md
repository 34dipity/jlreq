<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Limit ruby overhang by script, side, and actual spacing

## Context

Table 1 and §3.3.8 both constrain the space a reading can occupy beside its base.

## Decision

Read kana membership from the script property and apply the stated punctuation rules first.
Use an allowance only on the specified side.
Use the largest character in the reading for its full-width size.
Exclude a space measured from the ruby object's own em.

## Alternatives

A class-only test would treat the prolonged sound mark `U+30FC` as kana despite its Common script.

## Consequences

For a middle dot, combine the actual space and half a ruby character even when the dot underwent no reduction.

## Confirmation

Compare both sides of a run next to `U+30FC` and a middle dot.
Revisit the script rule if §3.3.8 names class membership alone.

[Full reading](../readings/ruby-overhang-permission.md)
