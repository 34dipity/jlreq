---
date: 2026-09-06
status: accepted
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Trace how composition reaches a result

## Context

A renderer needs positions and an app needs stable conditions.
A reader investigating a break also needs the sequence of choices.

## Decision

Keep placements in `Layout`, stable codes in `Diagnostic`, and derivation events in `Trace`.
Save events before propagating a paragraph failure.
Leave the two superlinear event families off by default in the core.

## Alternatives

Adding every event to diagnostics would freeze internal reasoning as part of the public contract.

## Consequences

People can inspect failed searches.
Recording detailed events costs memory and event formats may change.

## Confirmation

Compare layouts with tracing on and off and inspect [recorded scenarios](../design/tracing.md).
Promote an event to a diagnostic if callers need to branch on it.
