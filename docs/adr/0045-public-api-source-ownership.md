---
date: 2026-10-14
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Read public API contracts from the active Cargo targets

## Context

A library can move its root while leaving a plausible copy at `src/lib.rs`.
Checking the copy would miss a public change.

## Decision

Resolve the library targets from locked offline Cargo metadata.
Check workspace membership and manifest identity, then follow the declared module paths and inline ranges with the [source resolver](../../xtask/src/api/source.rs).
Reject ambiguous declarations.

## Alternatives

A fixed list of source files is simpler but can drift from the code Cargo builds.

## Consequences

The checker follows redirected roots and modules.
Arbitrary macro expansion and conditional module graphs remain outside its scope.

## Confirmation

Run `just api` and redirect a test module while leaving the previous file intact.
Revisit resolution if the public graph starts relying on unsupported syntax.
