---
date: 2026-08-14
status: superseded
---

# Unify the public library and isolate process conformance

## Context

The prepublication crate graph exposed internal implementation boundaries as products.

## Decision

Put layout in one dependency-free `no_std` library and keep JSON and external processes in a separate runner.
[ADR 0025](0025-three-product-layers.md) superseded the single-library product structure.

## Alternatives

Publishing each internal crate would give consumers finer dependency choices but create independent compatibility obligations.

## Consequences

Modules could move without changing public package names.
The later split preserved a measured core and a separate conformance runner.

## Confirmation

Check the current package graph with `just purity` and `just api`.
Revisit package boundaries if a consumer needs a separate compatibility contract.
