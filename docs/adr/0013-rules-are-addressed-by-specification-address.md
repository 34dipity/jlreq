---
date: 2026-08-05
status: accepted
---

# Address rules by their location in JLReq

## Context

Readers need to trace a result to a passage or table cell even when code moves.

## Decision

Use one canonical section, note, or cell address across data, comments, and cases.
Examples include `3.1.9`, `B.2#3`, and `B.1@cl-05,cl-05`.
Generate the inventory from the pinned source.

## Alternatives

Implementation names are convenient to search but change when functions split.

## Consequences

Published cases depend on the address grammar.
An address identifies the source of a rule without proving that a test observes its effect.

## Confirmation

Run `just conform` to check the inventory and the observations in both directions.
Review the grammar if a new edition makes two passages share an address.
