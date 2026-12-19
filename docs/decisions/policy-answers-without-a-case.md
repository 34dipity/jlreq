<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Require a distinguishing case for each policy answer

## Context

A named policy can remain untested when a fixture gives the same result under every answer.

## Decision

Record a request whose observation changes with the selected answer.
Check the published suite and the policy comparisons.
Preserve explicit examples for `adjustment.expansion_order` and `kinsoku.relaxation_mechanism`.

## Alternatives

Counting question names alone would accept an answer that an engine never reads.
A search without a difference can't establish equivalence.

## Consequences

A newly exposed distinction can require both a case and an implementation change.
The full reading gives the inputs that distinguish each pair.

## Confirmation

Switch each policy on the same input and check the predicted result.
Revisit a claim of equivalence when a new observation becomes available.

[Full reading](../readings/policy-answers-without-a-case.md)
