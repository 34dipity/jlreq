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
Reserve the space under each reading before reducing a line.

## Alternatives

A class-only test would treat the prolonged sound mark `U+30FC` as kana despite its Common script.
A reduction that ignores the reading would set it over a mark.

## Consequences

For a middle dot, combine the actual space and half a ruby character even when the dot underwent no reduction.
Other spaces absorb the reduction or the line reports `layout.overfull`.

## Confirmation

Compare both sides of a run next to `U+30FC` and a middle dot.
Compare each reduced line with the same line behind a tab.
Revisit the script rule if §3.3.8 names class membership alone.
Revisit spacing if JLReq permits readings to cover punctuation after reduction.

[Full reading](../readings/ruby-overhang-permission.md)
