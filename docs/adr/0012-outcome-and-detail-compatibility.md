---
date: 2026-08-05
status: accepted
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Keep observable outcomes stable as details grow

## Context

A catch-all match can hide a new outcome from an existing caller.

## Decision

Expose a total projection for each outcome that requires action.
Optional input and explanatory detail may grow while every existing projection stays stable.
Introduce a new API or breaking release for a new outcome.

## Alternatives

An extendable output enum leaves unknown cases to existing fallback branches.

## Consequences

Callers can ignore extra detail without changing their response.
Maintainers must test each projection when outputs change.

## Confirmation

Run `just api` and the projection tests.
Reconsider the API boundary when a caller must distinguish two results with the same projection.
