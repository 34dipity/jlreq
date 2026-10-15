<!--
SPDX-FileCopyrightText: 2026 jlreq contributors
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Independent Haskell reference engine

This engine implements the language-independent NDJSON protocol using a pure Haskell layout core and a strict UTF-8 process adapter.
Its implementation is derived from `spec/`, the public protocol, and the published readings under `docs/decisions/`.
It does not import, execute, or translate another engine's algorithms.

GHC 9.14.1 and Cabal 3.16.1.0 are the pinned toolchain.
Every dependency ships with that compiler, so the repository's direct GHC commands need no package download.
Run `just haskell-build`, `just haskell-test`, and `just haskell-gate` from the repository root.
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
[The source proof gate](proof/README.md) establishes the checked construct classifier and integer tab-gap contracts through native GHC AST extraction and Lean kernel proofs.
The full census, mutation campaign, and wider source-bound proof obligations remain separate verification work.
The full census must also regenerate `docs/generated/conformance-summary.md` before the summary includes this engine.
Local compiler and conformance results do not establish hosted CI or cross-platform success.
