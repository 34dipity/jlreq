---
date: 2026-12-16
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Exclude the interior of character pairs from layout boundaries

## Context

The [Appendix A listing](../../spec/derived/appendix-a.tsv) includes U+02E5 followed by U+02E9.
Haskell rejected adjacent measurements of both characters even without a break.
The [Rust boundary test](../../crates/jlreq-core/src/normalize.rs) accepts the measurements and excludes the interior byte offset.

## Decision

Follow the [partition rule](0018-an-item-is-one-occurrence.md).
Keep both measurements and exclude the interior offset from breaks, construct endpoints, and ruby associations.
Apply the same test to annotations.

Apply the boundary change independently to the authenticated comparison input for the [line cost proof](0041-haskell-native-source-proof-fragments.md).
Preserve the archived source and its digest.
Compare the complete adjusted layout and unchanged cost context after reversing the sharing transformation.

## Alternatives

Rejecting the entire paragraph simplifies boundary checks but loses valid proportional measurements.
Replacing the archived source loses the independent record of the sharing change.

## Consequences

The Haskell reader must track a flag for each adjacent pair.
Revisit the test if Appendix A introduces longer keys.

## Confirmation

Check a complete pair and a break inside it in both protocols.
Reject changes to neighbor selection, the boundary filter, and the line cost context.
