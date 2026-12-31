<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Documentation

Version 0.1.0 remains unreleased.
Use the source checkout until publication, and consult the [release procedure](RELEASING.md) for the candidate state.
The `jlreq` library requires Rust 1.88.
The core and conformance runner require Rust 1.85.

The [English guide](guide.md) introduces the current API with executable examples.
The [crate guide](../crates/jlreq/README.md) describes fonts, shaping, composition, and the rendering contract.
The [Japanese guide](guide.ja.md) covers usage and editing.
The [coordinate contract](design/geometry.md) explains layout cells and drawing baselines.
Fonts, rasterization, and drawing remain the caller's responsibility.

The [geometry regression test](../crates/jlreq/tests/geometry.rs) checks the [captured layout](https://github.com/34dipity/jlreq/issues/45) and the result of reusing the same engine.
The project doesn't claim complete conformance to [Japanese Industrial Standards (JIS)](https://www.jisc.go.jp/qa/a3-1.html) X 4051.
Read the [conformance design](design/conformance.md) and [API inventory](public-api.toml) for the declared scope.

See the [architecture](../ARCHITECTURE.md), [security policy](../SECURITY.md), and [contribution guide](../CONTRIBUTING.md) for development.

## Find a rule or a diagnostic

Look up a diagnostic in the [error codes](error-codes.md).
Use the [policy summaries](decisions/README.md) to find the library's answer to a layout question.
The [detailed readings](readings/README.md) compare the source passages and the alternatives.
[Rule observations](design/rule-observations.md) explain which results the suite checks.

## Follow a design decision

The [architecture records](adr/README.md) separate accepted decisions from proposals and superseded records.
The [changelog](../CHANGELOG.md) describes changes to the public crates.

For shaping, see [buffer reservation](design/shaping-buffer-reservation.md) and [emphasis metrics](design/emphasis-metrics.md).
The repository checks use a [Rust source parser](design/rust-source-parser.md) and a [workflow reader](design/workflow-parser.md).
