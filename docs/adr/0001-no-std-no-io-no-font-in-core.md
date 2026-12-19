---
date: 2026-08-05
status: accepted
---

# Keep the composition core independent of fonts and I/O

## Context

Renderers already manage fonts and device resources.
A font dependency would prevent composition on targets without an operating system.

## Decision

Keep `jlreq-core` dependency-free with `no_std` and `alloc`.
Pass UTF-8 ranges and integer metrics to the core.
The `jlreq` crate handles Unicode processing, font selection, and shaping.

## Alternatives

Loading fonts inside the core would simplify one call but require platform resources for every layout.

## Consequences

Callers must supply complete shaped input.
The same input works in a renderer and in an isolated test.

## Confirmation

Run `just purity` and `just no-std`.
Revisit the boundary if a rule needs information absent from measured input.
