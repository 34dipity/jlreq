<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# ADR-0042: Native reference tab reservation proofs

- Status: proposed
- Date: 2026-10-13

## Context

Jidori reserves room that a resolved tab can absorb.
Parity in a centered field affects the least possible remaining alignment advance.
Examples alone do not establish the reservation equation or its minimum for every admitted integer input.
The independent OCaml and Racket implementations need a connection from their actual production source to the claimed arithmetic property.
The same boundary must connect construct precedence and attachment ordering to the observable contract in [ADR-0046](0046-construct-class-precedence.md).

## Decision

The [reference proof gate](../../xtask/src/reference_tab_proof.rs) snapshots the production dependency graph, build configuration, frontends, proof template, and kernel audit.
Native Compiler-libs typed trees resolve OCaml operators, constructors, call arguments, and the actual integer clamp.
The native Racket reader and expander resolve bindings after the closed typed module and caller have been checked.
Both frontends admit only their restricted scalar expression fragments and reject unknown shapes.
Their extracted expressions become the production definitions in the Lean obligation file.

The OCaml caller establishes nonnegative `i32`-bounded arguments on a checked 63-bit integer target.
Separate kernel obligations establish the clamp and domain bounds and show that every extracted intermediate fits native `int`.
Racket's exact integer arithmetic admits the nonnegative input domain directly.
The kernel proves completion, nonnegativity, the required-extent bound, preservation of sufficient ordinary gaps, and the least remaining advance when reservation is needed.
The full kernel statements and permitted axioms are frozen in the audit inventory.

The OCaml fragment also includes the four production Ruby protection, slot-weight, outer-fallback, and annotation-orientation helpers.
Native typed constructor and type identities fix the mode, frame, and transform domains.
The frontend checks the actual ordinary-text classifier inputs, adjacent class-pair indices, protected arrays at allocation and emitted-slot sites, cluster-frame override precedence, and attachment mode and transform fields.
These are source connections rather than a kernel proof of the entire producer traversal.
The four additional kernel statements hold for every defined native integer and finite enum input because their extracted expressions only compare representable constants, select zero or an unchanged weight, and combine Booleans.
They do not assert that the complete classifier reaches class 24 for a particular source string or style.

The OCaml fragment includes the production attachment comparator over original construct ordinals.
Native record, field, and parameter identities connect its two inputs to `Layout.attachment.attachment_construct`.
Its extracted comparisons and constant results establish the exact comparator and its negative, zero, and positive cases for every representable native integer pair.
The caller check connects the actual returned line attachment field to the standard `List.stable_sort`, the checked comparator, and the same shifted annotations from all three actual annotation producers.
Their arguments retain the actual paragraph, line bounds, spans, and placement arrays.
Sorting and preservation of equal-key order rely on the pinned [OCaml standard-library contract](https://ocaml.org/manual/5.5/api/List.html#VALstable_sort), not a theorem about the library's implementation.
The block-shift map retains each actual annotation and changes only its block field; complete producer traversal and placement geometry remain separate obligations.

The Racket fragment adds the actual class-pair predicate and six-case annotation transform.
Native expanded identifiers connect ordinary classification to source-cluster vectors, cluster intervals, effective frames, and parent writing modes.
The reader checks a restricted adjacent-list weight producer while the expander identifies its actual predicate and distribution bindings.
Native parameter and accessor identities connect class-list producers to the actual readings and bases and connect distribution calls to those same class-list bindings.
Quoted forms cannot satisfy source connections, and native controls reject local operation, accessor, parameter, and class-list substitutions.
Collapsed base boundaries retain their own leading and trailing class-map keys.
Native constructor and field identities connect annotation transforms through Ruby, ornament, rendering, and protocol producers.
The pinned Typed Racket optimizer lowers record access to unsafe field primitives and preserves imported constructor identity in the `constructor-for` syntax property.
The frontend checks those bindings and field indices against native parsed record layouts without executing unsafe operations or disabling optimization or type checking.

The audited kernel inventory includes two character-tab leaf obligations.
The optional offset helper retains every present exact integer, including zero, and substitutes the whole field extent only for `#f`.
The optional natural-index helper selects whole exposure for an absent character or a character at or beyond the reservation boundary.
The native translator evaluates the presence alternative separately from symbolic integer comparisons, preserving Racket truthiness in the Lean `Option` refinement.
Native producer checks connect actual searches, field extents, and reservation-floor identifiers to the checked helpers and their target-subtraction or reservation consumers.
Their recursive source shapes and standard typed iteration remain a reviewed source-connection boundary, not a kernel proof of the complete search or accumulation algorithm.
Detached caller arguments and changed producers must fail native extraction, and broken fallback or exposure expressions must fail their named kernel theorems.

Four Racket leaf obligations cover annotation precedence, ordinal zero, equal ordinals, and grouping admission.
The precedence helper preserves an existing earlier or equal eligible ordinal, admits an absent owner, and retains vertical TCY ownership.
The grouping helper admits Furiwake in either mode and TCY only in vertical mode.
The native caller checks retain global declaration ordinals before filtering and connect the actual guard to Ruby mark updates and ornament class and complex replacements.
The grouping check connects the actual paragraph mode and construct kind to the returned groups and their item consumer.
The actual returned vector retains the built group lookup path; a correct lookup discarded by an empty returned vector cannot satisfy that connection.
Expanded standard setter identity and guard dominance prevent an unused correct helper call or a local no-op setter from satisfying those connections.
These scalar laws and checked producer shapes do not prove complete annotation traversal or nested layout behavior.

An additional Racket corollary uses the actual precedence helper as a strict attachment comparator over natural construct ordinals.
Native callback parameters and attached-record fields connect its argument order to the actual returned attachment list.
Sorting and equal-key stability rely on the [standard Racket sort contract](https://docs.racket-lang.org/reference/pairs.html), with the strict comparator and zero-ordinal behavior checked separately.

Seven additional Racket obligations cover the actual signed-range predicate, result-only checked admission, checked addition and subtraction, optional body envelope, reading origin, and exterior clearance.
The arithmetic frontend checks closed initialization, native bound literals, actual operators, and the raise-versus-return adapter before comparing the extracted range against independent signed 64-bit bounds.
The geometry fragment retains each checked intermediate and signed division toward zero.
Its result-only `Option` model records a defined result or refusal without proving diagnostic identity or first-error traces.
Raw span endpoints and leading placement retain their actual unvalidated semantics; boundedness requires the corresponding producer hypotheses.
Native controls reject mutable initialization, added imports, and strict computations hidden in conditional tests.
The geometry helpers remain unconsumed by production composition while the member, displayed-unit, and placement connections in [ADR-0047](0047-source-member-annotation-metrics.md) are completed.

The full audited inventory contains 35 kernel obligations, 55 native source-refusal controls plus the stale-CMT control, and 24 actual mathematical mutations.
The optional annotation, attachment, and parallel arithmetic leaf modes require their exact five-, one-, and seven-theorem inventories, actual-source mutations, restored proofs, and matching source snapshots.
They report leaf evidence without a caller claim.
The required CI entry point takes no arguments and checks the full inventory, all native consumers, and all controls.

Broken production arithmetic in each language must reach the kernel and fail the specified theorem.
Unsupported source and binding changes must fail native extraction.
Every control restores its source.
Ruby scalar and orientation mutations must likewise reach and fail their named kernel statements, while role, adjacency, frame-precedence, and emitted-index substitutions must fail native extraction.
Each arithmetic control must be followed by a passing proof, and the unsupported-source controls must also finish with a passing proof of the restored snapshot.
The final snapshot must retain the original source identity.

Compiler-libs exposes a large external AST whose future variants must be rejected by the adapter.
Its fail-closed matches use narrow warning-4 exceptions while retaining all other compiler diagnostics.
The compiler version is fixed, and unsupported-shape controls enforce rejection rather than accepting an unexamined variant.
These exceptions apply to the native adapter, not production layout code.

## Alternatives

A detached scalar model would not check changes to production expressions or resolved operators.
Finite property enumeration cannot prove the arbitrary exact-integer contract.
The restricted native extraction route keeps the runtime dependencies unchanged and reuses the required Lean kernel.

## Consequences

The local CI recipe and required Lean CI job enforce the same two-language gate.
The native frontends, source-graph checks, and restricted semantic translation remain trust boundaries rather than kernel-verified compilers.
Extending the accepted syntax or integer domains requires reviewing and extending the proof boundary.
Whole-line traversal, tab-stop selection, Ruby measurement, complete engine totality, and cross-engine equivalence remain separate obligations.
Complete classification, array-index validity, Ruby allocation, and attachment geometry remain unfinished obligations beyond the checked producer connections.
Standard OCaml array traversal, string extraction, and native operator semantics are trusted at those connections.
Standard OCaml stable sorting supplies attachment ordering and equal-key stability under the proved comparator contract.
Standard Racket typed iteration, UTF-8 extraction, record expansion, and optimizer semantics are trusted at its checked producer connections.
Standard Racket stable sorting retains equal-ordinal attachment order under the proved strict comparator contract.
These producer checks do not prove recursive traversal, map completeness, allocation, or geometry.
