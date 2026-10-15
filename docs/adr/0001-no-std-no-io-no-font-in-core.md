# ADR-0001: keep the composition core isolated

- Status: accepted and implemented
- Date: 2026-08-05

## Context

Composition needs shaped metrics but does not need to load fonts, perform I/O, or own a renderer.
Coupling those concerns would exclude callers that already own fonts and platform resources.

## Decision

`jlreq-core` remains dependency-free `no_std + alloc`.
It accepts UTF-8 ranges and integer metrics and performs no I/O, font access, shaping, or floating-point arithmetic.
The `jlreq` facade owns Unicode processing, font selection, and shaping.

`purity`, `no-std`, and target builds enforce the boundary.

## Consequences

Core callers must provide complete shaped input.
The core remains deterministic and usable without an operating system or font stack.
