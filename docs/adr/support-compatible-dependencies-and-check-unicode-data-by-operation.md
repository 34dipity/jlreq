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

The [stable constructors](https://github.com/unicode-org/icu4x/blob/031d9e89f6a3fd26a14491e090729d46094328fd/components/segmenter/tests/spec_test.rs#L412-L421) in ICU4X 2.3.0 and 2.4.0 use Unicode 17.0.0 for graphemes, words, and sentences.
[Line breaking](https://github.com/unicode-org/icu4x/blob/a14f2dad852be26bad277ae704abf27a15cbfed1/components/segmenter/src/line.rs#L158) uses Unicode 15.1.0.

## Alternatives

Exact requirements keep the direct versions fixed but can block a compatible update.

## Consequences

A compatible update can change line breaks even when the Unicode version stays the same.
ICU4X 2.3.0 reports a break before `%` after the Thai letters U+0E44, U+0E17, and U+0E22.
ICU4X 2.4.0 [keeps the sign with the Thai text](https://github.com/unicode-org/icu4x/blob/031d9e89f6a3fd26a14491e090729d46094328fd/components/segmenter/tests/testdata/LineBreakLstm.txt#L81).
Keep the same lock file to reproduce a layout.

## Confirmation

Run `just dependency-versions` with system fonts.
Reconsider the ranges when a test needs a later release.
