<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# ADR-0046: Construct ordinal precedence

- Status: proposed
- Date: 2026-10-14
- Extends occurrence classification in [ADR 0008](0008-classification-is-a-function-of-an-occurrence.md).

## Context

Validated constructs retain declaration order and their original ordinals.
Legal overlapping annotations can assign different structural classes to the same occurrence.
Selecting a different class changes spacing even when every annotation is still painted.
The existing Rust public composition behavior gives vertical tate-chu-yoko (縦中横, TCY) priority, then selects the first covering annotation in declaration order.
The OCaml implementation independently follows that behavior.
This is the project's compatibility rule for resolving overlap; it is not an additional ordering rule attributed to JLReq.

## Decision

Preserve the existing class precedence across the reference engines.
A covering vertical TCY construct supplies the TCY class independently of annotation declaration order.
Otherwise, the first covering Ruby, emphasis, script, or reference-mark construct supplies its structural class.
Mono and group Ruby use cl-22, jukugo Ruby uses cl-23, emphasis and scripts use cl-21, and reference marks use cl-20.
Construct ordinals refer to the original declaration sequence, including constructs that do not supply an annotation class.
An absent owner differs from owner zero, and an equal or later owner does not replace the selected owner.
Horizontal TCY does not group, transform, or reclassify ordinary characters.
When no annotation supplies a class, retain ordinary occurrence classification and the existing formula handling.
Class ownership does not remove any valid annotation or change its attribution.
Each line's attachment array follows ascending original construct ordinal, retaining the existing producer order within one construct.

The [Rust class selector](../../crates/jlreq-core/src/pipeline/ruby.rs) and [declaration lookup](../../crates/jlreq-core/src/paragraph.rs) establish the preserved behavior.
The [Rust attachment producer](../../crates/jlreq-core/src/pipeline/placement.rs) emits annotations after collecting overlapping construct ordinals in ascending order.
The [OCaml selector](../../engines/ocaml/lib/construct.ml) is a separate implementation of the same policy.
Each repaired reference must prove its own pure selection rule and connect that rule to its actual class producer and consumer.
Source checks must retain original ordinals, actual coverage, mode-dependent TCY admission, and the fields that consume the selected class.
Finite native cases must cover reversed annotation order, unrelated construct prefixes, multiple annotations, and TCY overlap.
Attachment-order repairs must preserve every placement field and retain relative order among attachments of the same construct.
Proofs of scalar selection do not establish complete coverage traversal or placement geometry.

## Alternatives

Choosing the last annotation changes existing results for the same declaration sequence.
Giving one annotation family unconditional priority discards caller ordering between families.
Using an index within a filtered annotation list disconnects priority from the original construct ordinal.
Concatenating attachment families gives their implementation phases precedence over the original construct order.
Painting only the selected annotation would change the attachment contract instead of resolving class ownership.

## Consequences

Independent implementations retain the same deterministic observable precedence without sharing layout algorithms.
Reference fixes retain every annotation in the output while correcting the class used by spacing.
The [native Racket regression](../../engines/racket/tests/test-annotation-priority.rkt) records the overlapping-annotation and horizontal-TCY counterexamples.
Native producer bindings and checked constructor domains remain part of the implementation refinement boundary.
Complete structural traversal, classification tables, and annotation geometry retain their separate assurance obligations.
