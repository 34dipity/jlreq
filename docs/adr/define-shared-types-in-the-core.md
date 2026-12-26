---
date: 2026-12-26
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Define each shared type once, in the core

## Context

The façade repeated seven types of `jlreq-core`, such as `Alignment` and `WritingMode`.
Each copy needed a conversion, and a program that uses both crates had two names for one idea.

## Decision

A type that both crates expose has one definition in `jlreq-core`, and the façade re-exports it.
Close an enum when another crate must handle each of its values.
`docs/public-api.toml` lists the closed enums, and a closed enum without data publishes its values as `ALL`.
A façade type remains when its unit differs, as with `TabStop`.

## Alternatives

`#[non_exhaustive]` keeps an addition compatible.
The replay writer and every renderer would then need a result for a value that doesn't exist.

## Consequences

A new value needs a breaking release, as [ADR 0012](0012-outcome-and-detail-compatibility.md) requires for a new outcome.
The core documents the vocabulary of both crates.

## Confirmation

Run the test `the_facade_shares_the_vocabulary_of_the_core`.
Reconsider a closed enum when a later edition of JLReq adds a value.
