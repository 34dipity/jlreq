---
date: 2026-12-13
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Tab targets after reduction

## The silence

### Context

[JLReq §3.6.2](../../spec/snapshot/index.html#types_of_tab_settings) places the “start position of the text” at the start tab.
It leaves the order of stop selection and §3.8.3 reduction open.

## The reading

### Decision

The project uses the [line cost](line-break-cost.md) to choose breaks.
On the selected line, resolve the tab stops again after reduction.
Use the reduced cursor and the reduced field width.
Report any remaining overrun on the actual line.

## Why

### Alternatives

Freezing the initial tab advance saves a second pass but can move the target.

### Consequences

In `3.6.2/start-tab-follows-the-reduced-cursor`, a start tab targets 3,000.
Removing 500 units before the tab moves the cursor to 1,500.
The tab then spans 1,500 units.
Keeping its earlier advance would move the target to 2,500 and hide the overrun.

### Confirmation

Check the position, tab advance, line extent, and diagnostic together.

## What would change it

Revisit the order if JLReq specifies that a tab keeps its initial advance during reduction.
