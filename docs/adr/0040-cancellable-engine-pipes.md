---
date: 2026-10-13
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Cancel blocked engine streams when progress stops

## Context

An engine can exit while another process still holds its pipes.
Waiting for an open pipe after killing the child can block the runner.

## Decision

Poll writing, replies, diagnostics, child status, and the watchdog on one Tokio thread.
Yield after bounded work and require every stream to finish.
Cancel pending operations on failure and enforce byte limits with checked counts.

## Alternatives

Detached blocking workers could outlive the engine and keep a pipe open.

## Consequences

The watchdog covers retained pipes.
Operating system scheduling and child cleanup can still delay completion.

## Confirmation

Exercise idle pipes, continuous diagnostics, malformed replies, and child exit in the [transport tests](../../crates/jlreq-conformance/tests/transport.rs).
Keep a second process writing to the engine's pipes through a protocol failure and a watchdog failure in the [runner's process tests](../../crates/jlreq-conformance/src/runner/process.rs).
Revisit cancellation if any stream can prevent the watchdog from running.
