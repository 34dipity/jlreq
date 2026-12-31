<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Reading: what `flush` does for a group-ruby run of exactly one ruby character

[Section 3.3.6](../../spec/snapshot/index.html) describes two ways to position a group ruby reading shorter than its base.
The `flush` method aligns the first and last characters with the corresponding edges of the base and divides the remaining space among the gaps.

## The silence

A single character has no interior gap.
When the base is wider than the character, the same character can't align with both edges.

## The reading

The [reading plan](../../crates/jlreq-core/src/pipeline/ruby.rs) assigns no leading space under `flush`.
Only interior gaps receive a share of the surplus.
With one character, the surplus stays after the reading in logical order.
Horizontal and vertical composition use the same logical start.

## Why

When the base and the reading have equal lengths, `jis` and `flush` give the same start position.
When the reading is shorter, centering it under `flush` would introduce the leading space that distinguishes `jis`.
The [decision](../decisions/group-ruby-flush-single-character.md) preserves the leading alignment even when the final character has no separate position.

## What would change it

Revisit the offset if JLReq or Japanese Industrial Standards (JIS) X 4051 specifies where to put the surplus for a single character.

The [paragraph case](../../crates/jlreq-conformance/suite.ndjson) `3.3.6/group-ruby-single-character-flush-start-aligned` checks the position of the reading.
The [public API test](../../crates/jlreq-core/tests/public_api.rs) `single_character_group_ruby_flush_stays_at_the_base_start` compares both methods.
