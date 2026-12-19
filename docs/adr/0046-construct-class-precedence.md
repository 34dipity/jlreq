---
date: 2026-10-14
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Preserve original construct order when choosing a class

## Context

Overlapping annotations can assign different structural classes to one occurrence.

## Decision

A covering vertical tate-chu-yoko takes precedence.
Otherwise choose the earliest covering annotation in declaration order.
Use cl-22 for mono and group ruby, cl-23 for jukugo ruby, cl-21 for emphasis and scripts, and cl-20 for reference marks.
Keep original ordinals across filtering.

## Alternatives

Taking the last update would make traversal order decide the result.

## Consequences

Ordinal zero differs from an absent assignment.
Order attachments by original construct ordinal and preserve their order within each construct.

## Confirmation

Reverse overlapping declarations and test a covering vertical construct.
Revisit precedence if the specification defines an explicit priority for overlapping annotations.
