---
date: 2026-12-17
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Space `%` and `％` after grouped numerals

## Context

In `1％` the engines leave no space before the sign even when the [break policy](../decisions/line-break-relaxation-reach.md) permits a line break before it.
[Appendix C.2, note 9](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#id598) assigns that sign to cl-19.

## Decision

At `loose` and `very-loose`, use cl-19 for U+0025 or U+FF05 in cl-13 immediately after cl-24 when spacing that pair.
[Appendix E.2, note 8](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#id665) names both the permission and the affected gap.
Use the sign’s size for the default quarter em and apply the corresponding reduction and expansion rules.
Keep the original class at the following gap.

## Alternatives

Changing only Table 6 would preserve natural widths.
[Appendix E.1](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#id655) requires the initial quarter em even under Table 5.

## Consequences

The wider pair may move to another line.
Revisit if JLReq extends the change to the following gap.

## Confirmation

For a 1000-unit em, check 250 units before each sign, 125 after full reduction, and 500 at the second stage.
Require 250 under Table 5 and zero before ℃.
