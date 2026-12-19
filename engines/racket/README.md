<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Racket reference engine

This is an independent implementation of the [conformance protocol](../../docs/design/conformance.md), outside the Cargo workspace and product surface.
Its manifest, transcription, milestone, and gate facts are reflected in the [generated engine inventory](../../docs/generated/engines.md).

Run commands from the repository root.

```sh
just build-engine-racket
just test-engine-racket
just conform-racket
just racket-gate
just racket-milestone 3
just census-racket spacing
```

The engine is an argument-free NDJSON process.
It embeds specification tables at build time, reads stdin, writes one response per request to stdout, and uses stderr only for fatal protocol or startup errors.

The implementation may use only `spec/` and the public protocol sources listed in [ADR 0024](../../docs/adr/0024-independent-reference-engines.md).
Behavioral disagreements are resolved from JLReq and recorded under [`docs/decisions/`](../../docs/decisions/).
