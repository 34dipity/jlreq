---
date: 2026-12-27
status: proposed
---

<!-- SPDX-FileCopyrightText: 2026 jlreq contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Name the rejected option in each error code

## Context

A line extends in the inline direction, and a region has a limit in the block direction.
The common code `layout.invalid-option` can't distinguish the two limits.
An editor needs to identify the field to correct.

## Decision

Reserve `option.` for errors in the façade.
Assign one stable code to each `OptionKind`.
The builder and replay reader report the same kind for the same input.
Keep `layout.` for results of composition and flow.

## Alternatives

Correcting only the kinds would preserve the common code.
A client that records codes alone would still lose the field name.

## Consequences

Callers that match the common code must update their matches.
The change follows the breaking release rule in [ADR 0012](0012-outcome-and-detail-compatibility.md).
Each new kind needs a code and a rejected input.

## Confirmation

Run `just repository` and `every_published_code_is_produced_by_some_input`.
Reconsider the mapping if two fields with the same kind need different corrections.
