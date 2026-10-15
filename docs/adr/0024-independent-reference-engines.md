# ADR-0024: independent reference engines

- Status: accepted
- Date: 2026-08-23

## Context

A conformance protocol implemented only by its Rust product cannot expose assumptions copied from that product.
Independent implementations can compare behavior derived from JLReq and the public protocol instead.

## Decision

Each directory under `engines/` contains a non-product implementation described by `engine.toml`.
Reference engines may use `spec/`, the protocol schema, and [the protocol design](../design/conformance.md).
They may not derive behavior from `crates/jlreq-core/src/`, its generated Rust modules, or the generators that write them.

Engine discovery, toolchain gates, transcription selection, milestones, and census participation are derived from manifests.
[The generated engine inventory](../generated/engines.md) is the current record.

Each engine embeds its selected captured-table transcription.
The generated inventory records which transcription it reads and which second transcription it cross-checks.

Milestone gates run the cumulative suite named by each engine's `milestones/CURRENT`.
The census compares every engine pair and holds [its generated summary](../generated/conformance-summary.md) to the run.
Disagreements are resolved from JLReq and recorded under `docs/decisions/`, never by copying another engine or voting.

## Consequences

Reference engines add CI toolchains but no Cargo dependencies or stable public API.
Their completeness, census counts, and current milestones are generated facts rather than ADR text.
