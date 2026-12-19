<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Measure a member inside a parallel construct

A parallel group can move the line cursor once for all its members.
Later members can still have visible text and annotations.
[ADR 0047](../adr/0047-source-member-annotation-metrics.md) distinguishes the width of that text from the charge to the line.

## Locate a reading

Consider a body 1,000 units wide and a reading 500 units wide.
Centering the reading leaves 250 units on each side.
If the first member took the entire group charge, the next member can contribute zero to the cursor.
Using zero as its body width would turn the reading into a 500-unit overhang.

The [measurement code](../../crates/jlreq-core/src/pipeline/adjustment.rs) uses the shaped advance after frame trimming.
A math token inside a formula uses its inline em.
A turned member projects its block em onto the enclosing inline axis.

## Distinguish two kinds of tabs

A tab that controls the line has no visible body.
An annotation on that tab still has a base at the tab position.
Keep the zero-width interval so the annotation survives placement.

A tab inside a parallel unit follows the [member rule](../decisions/tab-line-correspondence.md).
Its body survives even when the containing unit absorbs the cursor charge.
Selection of the structural class follows [ADR 0046](../adr/0046-construct-class-precedence.md) independently of the charge.
