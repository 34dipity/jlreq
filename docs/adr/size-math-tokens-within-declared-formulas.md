---
date: 2026-12-17
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Size math tokens within declared formulas

## Context

[JLReq §3.7.4](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#processing_of_math_symbols_and_math_operators) assigns one em to mathematical signs.
With an eight-unit em and a measured `=` of 17 units, the engines disagree outside a formula.

## Decision

Follow the [authored structure](../../ARCHITECTURE.md) and [body metrics](0047-source-member-annotation-metrics.md).
Use the effective inline em for a [single math token](../decisions/construct-break-refusal.md) in a formula range.
Preserve existing frame adjustments elsewhere.
A role qualifies an occurrence without defining a range.
Preserve vertical tate-chu-yoko priority.

## Alternatives

Using cl-17 or cl-18 alone covers isolated signs.
It also changes ordinary text when classification resolves an ambiguous symbol.

## Consequences

Callers must declare the formula even for one symbol.
Revisit if the protocol gives individual roles control over width.

## Confirmation

Check both protocols with and without a formula.
Vary the role and the size override.
Expect 17 units outside and eight inside.
