---
date: 2026-12-13
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Verify reference engines by stage

## Context

Each pull request provisions four language toolchains and repeats checks on push.
GitHub sends a separate [merge queue event](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#merge_group).

## Decision

Run one Linux `just ci` job for pull requests and merge groups.
Require Haskell alongside the Rust checks.
Keep OCaml, Racket, the full census, proofs and mutation tests in `just local-check` and manual release acceptance.
This changes the timing of [Haskell proofs](0041-haskell-native-source-proof-fragments.md) and [reference proofs](0042-reference-tab-source-proofs.md).

## Alternatives

Running every check before merge catches more regressions immediately but repeats expensive builds.
Dropping independent comparisons would leave disagreements outside the shared suite undetected.

## Consequences

A green merge check can miss a disagreement until local or release verification.
Run extended fuzzing and CodeQL manually.

## Confirmation

Reject missing or skipped checks, empty engine gates, and broken status dependencies.
Require every engine pair to agree before updating the summary.
Revisit the split if regressions escape the shared suite.
