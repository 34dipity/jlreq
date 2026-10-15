<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# ADR-0044: Development-only AST printing

- Status: proposed
- Date: 2026-10-14
- Extends the tooling dependency scopes enforced by [ADR 0015](0015-the-crate-graph-and-the-inline-line-seam.md).

## Context

The [Rust source corpus replay](../../xtask/tests/rust_source.rs) imports the production reader, compares its AST with the native parser, and prints and reparses that AST.
Native structural equality after printing is part of its [assurance contract](../design/rust-source-parser.md).
The test needs a direct `quote::ToTokens` import.
The ordinary tooling graph admits only `proc-macro2`, `sha2`, and `syn`, and a name-only manifest scan loses the distinction between normal, development, and build declarations.

## Decision

Keep the ordinary `xtask` dependency row unchanged.
Permit `quote` only in its development dependency tables, including target-specific tables and named subtables.
Keep every other unnamed dependency refused and keep every other crate's development-only additions empty.
Retain each declaration's dependency kind so an admitted development declaration cannot hide a forbidden normal or build declaration of the same name.
The [purity gate](../../xtask/src/purity.rs) checks the actual declarations against those scopes.

The actual scope decision receives the declaration kind and its ordinary and development-only membership flags.
Its [native Kani harness](../../xtask/src/purity/kani_laws.rs) covers every kind and flag combination.
The complete manifest scan, Cargo package resolution, standard string operations, and the native AST parser and printer remain external or separately unfinished assurance boundaries.

## Rejected alternatives

Adding `quote` to the ordinary graph would admit it in production and build scripts without a consumer that requires it.
Ignoring development dependencies would stop enforcing the graph over tests.
Removing AST roundtrip equality would discard the property that required the printer.
A new TOML dependency is unnecessary for the repository manifests' maintained format and would widen the tooling graph beyond this decision.

## Consequences

The existing AST roundtrip remains executable while product and build dependency direction stays unchanged.
The manifest scanner carries dependency scope as well as name.
Native policy controls must reject scope broadening, an unnamed development addition, and a forbidden declaration concealed by an allowed declaration of the same name.
The resolved graph remains subject to `cargo deny`; this declaration policy does not replace its license, source, or version checks.
