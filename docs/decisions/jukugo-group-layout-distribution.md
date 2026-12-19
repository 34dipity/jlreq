<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Use weighted spacing for grouped jukugo ruby

## Context

Section 3.3.7 permits group treatment of a compound when one base needs at least three ruby characters.

## Decision

When the jukugo policy selects `group`, distribute the compound reading with the `jis` weights.
Keep the separate group-ruby distribution choice for ordinary group ruby.

## Alternatives

Inheriting `flush` from the ordinary setting would make an unrelated policy change the compound.

## Consequences

Changing the ordinary distribution can move a group reading while leaving the compound unchanged.

## Confirmation

Compose the same compound with both ordinary settings.
Revisit the separation if §3.3.7 explicitly delegates distribution to the ordinary group policy.

[Full reading](../readings/jukugo-group-layout-distribution.md)
