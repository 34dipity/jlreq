---
date: 2026-12-17
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Credit rules only for checked outcomes

## Context

[Rule addresses](0013-rules-are-addressed-by-specification-address.md) identify claims.
An empty request and an empty response can carry any address.
Even four engines can agree on a wrong width.

## Decision

Keep the [protocol](../design/conformance.md) stable.
Bind each check to a reviewed [passage](index-bilingual-passages-by-section-and-source-line.md) or public Rust contract.
Use the [English text](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#sotd) to resolve translation differences.
Derive applicable conditions and allowed observations independently of layout.
Require exactly one matching result per scheduled input.
Keep bounded enumeration separate from audited theorems and their Rust correspondence.

## Alternatives

Running every published case catches regressions but accepts a mislabeled case.
Pairwise comparisons reveal disagreements but can't settle them.

## Consequences

Reviewers must revisit changed passages and public operations.
Reconsider separate checks if the specification publishes executable expectations.

## Confirmation

Reject an empty case, swapped rules, a reversed boundary, a duplicate replacing a missing input, and a shared wrong answer.
Check finite domains in full and refuse incomplete proofs.
