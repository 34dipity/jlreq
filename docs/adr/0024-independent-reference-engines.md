---
date: 2026-08-23
status: accepted
---

# Compare independent implementations of the protocol

## Context

A second engine that copies Rust decisions can repeat the same mistake.

## Decision

Describe each reference engine in `engine.toml`.
Derive answers from specification data, schema, and [protocol rules](../design/conformance.md).
Keep Rust implementation code and generated Rust modules out of the reference inputs.

## Alternatives

Sharing a layout evaluator reduces maintenance but removes an independent check of disputed interpretations.

## Consequences

Compare all engine pairs and check the request identifiers.
Resolve differences from JLReq and publish the reasoning in [the readings](../decisions/README.md).

## Confirmation

Run `just engines-check` and `just census-all`.
Review the independence boundary if two engines start sharing decision logic.
