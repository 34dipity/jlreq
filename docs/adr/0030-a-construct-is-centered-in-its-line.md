---
date: 2026-09-06
status: accepted
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Center constructs in the containing line

## Context

A two-lane annotation or upright group can occupy a different block extent from the surrounding characters.

## Decision

Compute the line extent before placement.
Center warichu, furiwake, and tate-chu-yoko within that extent.
Scale warichu in the shaping layer and treat a backward step within a construct as a lane restart.

## Alternatives

Centering on the paragraph em displaces a construct when another item increases the line extent.

## Consequences

All constructs share a block origin calculation.
The drawing layer must distinguish lane restarts from visual reordering.

## Confirmation

Compare the [construct geometry cases](../../crates/jlreq/tests/construct_geometry.rs) in both writing modes with §3.2.5 and §3.4.
Revisit centering if a construct specifies another alignment.
