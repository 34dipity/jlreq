---
date: 2026-10-14
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Measure annotations from each source member

## Context

A parallel group can charge its entire advance to its first member.
An annotation on another member still needs the width of its base.

## Decision

Keep the member body independent of the line charge.
Use the trimmed shaped advance, the inline em for formula symbols, and the projected block em for turned text.
A line tab has a zero-width body at its actual site.
A tab inside a consumed parallel unit keeps its member width.

## Alternatives

Reading the group charge would erase the base of every later member.

## Consequences

The [measurement examples](../design/annotation-member-metrics.md) distinguish occupied space from cursor movement.
Grouping must preserve annotation identity and placement.

## Confirmation

Compare zero-charge members, isolated tabs, and nested constructs in both modes.
Revisit projection if an accepted annotation loses its base.
