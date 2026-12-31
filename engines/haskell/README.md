<!--
SPDX-FileCopyrightText: 2026 jlreq contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Independent Haskell reference engine

This engine implements the language-independent NDJSON protocol using a pure Haskell layout core and a strict UTF-8 process adapter.
It follows the [specification data](../../spec/), the [protocol](../../docs/design/conformance.md), and the [published readings](../../docs/readings/README.md).
It does not import, execute, or translate another engine's algorithms.

GHC 9.14.2 and Cabal 3.18.2.0 are the pinned toolchain.
Every dependency ships with that compiler, so the repository's direct GHC commands need no package download.
Run `just haskell-build`, `just haskell-test`, `just conform-haskell`, and `just haskell-gate` from the repository root.
The executable is `target/haskell/jlreq-engine-haskell` and takes no arguments.

`Spec.hs` embeds the English captures of Tables 1 through 6 and the derived Appendix A, Unicode folding, ideograph, and style tables at compile time.
Template Haskell registers every input as a compiler dependency.
`SpecCheck.hs` separately embeds all six Japanese captures and compares every coordinate and token.
The executable validates the complete embedded matrix domains and style domains before reading its first request.
It does not read specification files at runtime and can run from an unrelated working directory.

`Model.hs` defines the protocol domain, `Normalize.hs` interprets occurrences, `Spacing.hs` reads the captured matrices, `Constructs.hs` composes structures and annotations, and `Core.hs` searches the permitted line arrangements.
All layout calculations use exact integers, with the public integer contract applied when emitting coordinates.
`Arithmetic.hs` implements the integer contract in `docs/design/conformance.md`.

`milestones/CURRENT` records the earned cumulative milestone.
Compiler checks, independent transcription checks, boundary tests, and the cumulative conformance gate provide executable evidence.
They are not a proof of equivalence over all admitted inputs.
[The source proof gate](proof/README.md) uses GHC and Lean to check the construct classifier, integer tab gap, and tate-chu-yoko margins.
The [census results](../../docs/generated/conformance-summary.md) include all six pairs of the four engines.
Run `just census-haskell <kind>` to compare the Haskell and Rust engines on one group of requests.
Run `just census-all` for all pairs and groups.
