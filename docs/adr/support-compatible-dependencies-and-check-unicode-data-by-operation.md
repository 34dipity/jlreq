---
date: 2026-12-27
status: proposed
---

<!-- SPDX-FileCopyrightText: 2026 jlreq contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Support compatible dependencies and check Unicode data by operation

## Context

[Cargo](https://doc.rust-lang.org/cargo/reference/resolver.html#semver-compatibility) can reject exact requirements for two compatible releases.
`icu_segmenter = "=2.3.0"` blocks a consumer on 2.4.0.

## Decision

Declare [compatible ranges](https://doc.rust-lang.org/cargo/reference/specifying-dependencies.html#default-requirements) and keep workspace lock files.
Test the direct lower bounds in a separate crate.

The Unicode part of `SPECIFICATION` names the [core tables](../../spec/PROVENANCE.toml).

[`unicode-bidi` 0.3.18](https://github.com/servo/unicode-bidi/blob/v0.3.18/src/char_data/tables.rs#L8) uses Unicode 16.0.0.

[HarfRust 0.16.2](https://github.com/harfbuzz/harfrust/blob/bc38b4e8f1e42a67b063e23151346edcabdb0a91/harfrust/src/unicode/ucd_table.rs#L7) uses Unicode 18.0.0.

ICU4X 2.3.0 uses Unicode 17.0.0 for [graphemes](https://github.com/unicode-org/icu4x/blob/a14f2dad852be26bad277ae704abf27a15cbfed1/components/segmenter/src/grapheme.rs#L90), [words](https://github.com/unicode-org/icu4x/blob/a14f2dad852be26bad277ae704abf27a15cbfed1/components/segmenter/src/word.rs#L158), and [sentences](https://github.com/unicode-org/icu4x/blob/a14f2dad852be26bad277ae704abf27a15cbfed1/components/segmenter/src/sentence.rs#L108).
[Line breaking](https://github.com/unicode-org/icu4x/blob/a14f2dad852be26bad277ae704abf27a15cbfed1/components/segmenter/src/line.rs#L158) uses Unicode 15.1.0.

## Alternatives

Exact requirements keep the direct versions fixed but can block a compatible update.

## Consequences

A data update can change layout.
[ICU4X tests](https://github.com/unicode-org/icu4x/blob/031d9e89f6a3fd26a14491e090729d46094328fd/components/segmenter/tests/spec_test.rs#L412-L421) distinguish stable and experimental constructors in 2.4.0.

## Confirmation

Run `just dependency-versions` with system fonts.
Reconsider the ranges when a test needs a later release.
