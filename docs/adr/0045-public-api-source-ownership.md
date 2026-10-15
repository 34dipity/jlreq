<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# ADR-0045: Public API source ownership

- Status: proposed
- Date: 2026-10-14
- Extends the compatibility enforcement in [ADR 0012](0012-outcome-and-detail-compatibility.md).

## Context

The public API contract applies to the library that Cargo builds.
A fixed `src/lib.rs` or module filename can remain as a passing decoy after a library path or native module declaration selects another source.
Allowlist, sealed-trait, and Style answer checks must inspect the same actual modules.

## Decision

The [source resolver](../../xtask/src/api/source.rs) obtains the two exact workspace packages and their library targets from locked, offline Cargo metadata.
It checks workspace identity, manifest ownership, workspace membership, and library identity and cardinality before reading the reported source paths.
Native Rust module declarations resolve ordinary files, `mod.rs` files, explicit path files, and inline bodies.
The three API checks share the resulting source cache for one gate invocation.
The checked source tree must remain stable during that invocation.

Missing or ambiguous default files, non-public module edges, duplicate paths, unsupported conditional or macro attributes, and re-export-only module edges produce errors.
The documentation-only `docsrs` feature attribute remains admitted.
These restrictions define the supported inspection domain; they do not prohibit such Rust features in unrelated implementation modules.

The [Kani harness](../../xtask/src/api/source/kani_laws.rs) imports the production default-file decision and checks its four existence states, including refusal of missing and ambiguous sources.
Native compiled fixtures establish source selection for redirected roots and modules while retaining the old decoys.
They also exercise inline byte ranges, UTF-8, BOM, shebang, raw strings, and nested module placement.
Actual source changes must fail the corresponding API contract and restoration must pass.

## Alternatives

Banning library and module path overrides would avoid a legitimate Rust source layout rather than inspect it.
Reading every Rust file would mix unrelated private and obsolete sources with the public module graph.
Separate resolvers for each API check could disagree about which implementation owns a contract.

## Consequences

The compatibility gate follows the actual declared library and module graph without adding a dependency.
Cargo metadata, filesystem operations, native parsing, and parser byte spans remain explicit external trust boundaries supported by compiled fixtures.
The Kani proof covers the default-file decision, not the complete resolver or the existing API item readers.
Macro expansion, arbitrary conditional module graphs, and complete Rust API semantics remain outside this source resolver's guarantee.
