<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Classify compatibility ideographs without normalization

## Context

Appendix A.19 names ideographs without enumerating every compatibility character.

## Decision

Use `Unified_Ideograph=Yes` as the cl-19 predicate on the original scalar.
Give the twelve nondecomposing compatibility ideographs normative standing.
Send unlisted decomposing forms to the [fallback policy](unlisted-code-point.md).

## Alternatives

Canonical normalization could turn an unlisted key into a listed ideograph before classification.

## Consequences

Ordinary Japanese text can produce the same class through different routes.
The reported standing preserves the distinction.

## Confirmation

Compare `U+4E00` and `U+FA10` on proportional and full-em frames.
Revisit the predicate if Appendix A names a Unicode property.

[Full reading](../readings/compatibility-ideographs.md)
