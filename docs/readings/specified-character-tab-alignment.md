<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Reading: occurrence and fallback for specified-character tabs

- Applies to: `jlreq_core::TabAlignment::Character(char)` and `jlreq::TabAlignment::Character(char)`
- Standing: `Unstated`
- JLReq: §3.6.2

## The silence

[JLReq §3.6.2](../../spec/snapshot/index.html#id261) aligns the start of a specified character or sign in the target text with the tab position.
It does not choose among repeated occurrences or state what happens when the character is absent.
These choices are project compatibility behavior rather than normative JLReq requirements.

## The reading

The caller supplies one Unicode scalar, and the engine searches the following tab field in source order.
The field ends at the next tab participating in the main text line or at the line end.
The first shaped cluster containing that scalar supplies its inline start as the alignment anchor.
An occurrence at the field start has offset zero and remains a found occurrence.
If no cluster contains the scalar, the field's inline end supplies the anchor, as for `End` alignment.
An empty field has the same inline start and end.
The same contract applies in horizontal and vertical writing.

The [core API](../../crates/jlreq-core/src/paragraph.rs) specifies the first occurrence.
The [paragraph schema](../../crates/jlreq-conformance/protocol.schema.json) accepts a single scalar in a character-aligned stop.
The existing [public test](../../crates/jlreq-core/tests/public_api.rs) `jidori_tail_alignment_distinguishes_inside_and_outside_targets` gives an absent `Character('.')` the same placement as `End` for both an internal field and a field crossing the jidori boundary.
For a field crossing the jidori boundary, a first occurrence inside the range is unaffected by the trailing reservation.
An absent occurrence or a first occurrence outside the range uses the whole reservation.

## Representation boundary

Shaped clusters and their advances are caller input.
The engine anchors the containing cluster, including a cluster containing several scalars; it does not infer an advance inside that cluster.
The scalar declaration must be valid, but its absence from the field does not make the paragraph invalid.
The former `jlreq_line::TabKind::Character { at: ItemIndex }` API is retired and does not describe the current API or protocol.

## Evidence and limits

The [Racket compatibility regressions](../../engines/racket/tests/test-character-tabs.rkt) distinguish absence, a zero offset, repeated occurrences, a non-ASCII scalar, a scalar inside a cluster, the next field boundary, and jidori targets inside and outside its range.
The [reference source proof](../adr/0042-reference-tab-source-proofs.md) checks the actual fallback and tail-exposure decision helpers and their caller connections.
Those leaf proofs do not prove the complete source search, line traversal, tab-stop selection, or equivalence of the engines.

## What would change it

A specification revision that chooses a different occurrence or absence rule would require an explicit compatibility assessment.
A request to name a particular occurrence or a sequence of scalars would need a separate public input contract.
