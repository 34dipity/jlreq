<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Native reference layout fragment proofs

`mise x -- just reference-tab-proof` checks both independent reference engines.
The required Lean CI job runs the same command with OCaml 5.5.0, Racket 9.3, and the repository's pinned Lean kernel.
A missing compiler, unsupported source shape, failed control, or changed source identity fails the gate.

The [OCaml frontend](../../engines/ocaml/proof/frontend.ml) reads the native typed production module and resolves its operators and constructors through Compiler-libs.
It checks the application, protocol, pipeline, and reservation dependency chain, the sole production reservation call, and the actual `Num.clamp_i32` implementation.
The call supplies nonnegative values no greater than `i32::MAX` on a checked 63-bit native `int` target.
The generated intermediate expressions must remain within that native integer range.

The [Racket frontend](../../engines/racket/proof/frontend.rkt) checks the closed typed production module, its four exposure alternatives, native expanded bindings, and the actual caller.
Its parsed external syntax is reduced to a closed typed expression domain before translation.
The production helper uses exact integers with nonnegative required extent and ordinary gap.

The [Rust gate](../../xtask/src/reference_tab_proof.rs) inserts the extracted production expressions into [ReferenceTabs.lean](ReferenceTabs.lean).
The required inventory contains thirty-five declarations with full statements and axioms recorded in [audit.tsv](audit.tsv), with witnesses where the audited theorem requires one.
The reservation is nonnegative and bounded by the required extent, preserves an ordinary gap that already suffices, and completes the larger of the required extent and that gap.
When the ordinary gap is insufficient, it minimizes the remaining alignment advance over all completing integer candidates.
The clamp, argument domains, intermediate bounds, and native integer refinement have separate obligations.

Four OCaml-only obligations additionally check Western Ruby pair protection, protected slot weights, outer fallback, and annotation orientation.
Their native helper expressions use integer comparisons, Boolean operations, zero, and unchanged weights, so the refinement covers every native integer without additional arithmetic overflow assumptions.
The frontend checks the exact writing-mode, frame, and transform constructor domains and their resolved type identities.
It connects ordinary `Text` classification to the actual cluster text, effective frame, writing mode, and three style flags, then checks consecutive classification indices and the protected arrays used by weight and emitted-slot producers.
It checks that a cluster frame override takes precedence and that Ruby and ornament attachments carry the mode and transform produced from that effective frame.
The scalar class-pair theorem includes classes 24 and 27 without asserting that a particular text or style reaches either class in the complete classifier.

Two Racket obligations check the actual Western Ruby class-pair predicate for every exact integer and annotation orientation for all six mode/frame combinations.
The native expander connects ordinary classification to the actual source interval, cluster frame override, parent mode, and ordinary text role.
Checked vector origins and record layouts connect reading and base classifications to their actual source clusters.
Collapsed base edges retrieve the same classification through the actual start and end keys.
The native reader checks the restricted adjacent-list weight producer, and expanded bindings identify its actual predicate and distribution calls.
The class-list producers must use the actual reading and base parameters, the standard map operation, and the compiler-bound annotation accessor.
Distribution calls must consume those same producer bindings and the actual flush parameter.
Ruby and ornament constructors retain the transform belonging to the same annotation range through rendered attachments and protocol serialization.

Two further Racket obligations check character-aligned tabs for every admitted optional integer input.
An absent character uses the whole field extent, while every present offset, including zero, is retained.
An absent character or a character at or beyond the reservation boundary exposes the whole tail; an earlier character leaves it unaffected.
The translator distinguishes `#f` from truthy exact integers before constructing the Lean `Option` cases.
Native bindings connect the actual field search and whole-extent fold to target subtraction, and connect the paragraph search and the same reservation floor to the exposure consumed by reservation.
Checked recursive producer shapes preserve the actual paragraph, field boundary, and cluster source intervals.

Four Racket obligations check annotation replacement for every optional natural declaration ordinal and grouping admission for both writing modes and all nine construct kinds.
An actual vertical TCY item keeps its class, and another item admits an annotation only when no annotation owns it or the candidate has a strictly earlier original declaration ordinal.
Zero is a present owner and equal ordinals do not replace it.
Furiwake groups in both modes, while TCY groups only vertically.
Native loop bindings connect the original construct list, zero-based counter, and increment to the Ruby and ornament records before filtering.
The actual standard hash setter stores the same Ruby mark at the same item key, and a false priority result excludes that update and the ornament constructor that replaces both class and complex.
The grouping predicate consumes the actual paragraph mode and construct iterator and feeds the returned grouping list used by item construction.
Its restricted consumer shape and native bindings connect the actual returned vector to the built list and its standard group lookup.
These connections preserve the existing declaration-order compatibility contract recorded in [ADR 0046](../../docs/adr/0046-construct-class-precedence.md).

A further Racket corollary checks the strict natural ordinal comparator obtained from the same helper with a false TCY flag.
Its callback supplies the actual after ordinal as the present previous owner and the actual before ordinal as the candidate.
Equal ordinals compare false, including zero, so the standard stable sort preserves their existing order.
The returned line consumes that sort over its actual shifted annotation list.
The shifted list's exact source declaration is bound to the actual native consumer by the pinned expander's source positions and hygienic identifiers.
The actual line enters the returned walk accumulator, whose completion test, original break-list input, tail advancement, and final reversal retain the same bindings.

One OCaml obligation checks the actual attachment comparator over all integers, including its negative, zero, and positive results.
Native record type and field identities connect both operands to their actual attachment construct ordinals.
The final line record consumes the standard stable sort with that comparator and the actual shifted Ruby, ornament, and structure attachments.
The sort preserves the original order within one construct under the pinned standard library contract.

Seven Racket obligations check the actual signed 64-bit admission predicate, result-only checked addition and subtraction, and three fixed-parallel annotation geometry helpers.
The [arithmetic frontend](../../engines/racket/proof/parallel-frontend.rkt) binds the actual literal bounds, predicate arguments, exception branch, returned result, and checked operation identities.
Its independent signed 64-bit specification does not derive its bounds from those extracted literals.
Checked operations admit arbitrary exact integer operands and refuse only an out-of-range computed result.
The envelope checks each new member's endpoint before extending an optional envelope, including a valid zero-width member.
Centered placement preserves truncation toward zero and checks width, surplus, and final origin separately.
Clearance checks both subtractions on each side before clipping an exterior deficit to zero.
The source translation sequences the checked intermediates and propagates refusal before later computation rather than checking only the final mathematical answer.
Its result-only `Option` abstraction does not distinguish exception identities or diagnostic messages.
The raw span type does not validate existing endpoints, and leading placement returns the supplied low endpoint unchanged.
Bounded output claims therefore require separate actual producer admission hypotheses.
These private helpers remain unconnected to the candidate parallel context and its placement consumers until that implementation refinement is completed.

`mise x -- cargo run -p xtask -- reference-tab-proof --annotation-leaf` checks exactly the five Racket helper obligations and their three actual helper mutations before caller integration.
`mise x -- cargo run -p xtask -- reference-tab-proof --attachment-leaf` checks exactly the OCaml comparator obligation and its actual direction mutation before caller integration.
`mise x -- cargo run -p xtask -- reference-tab-proof --parallel-leaf` checks exactly seven arithmetic and geometry obligations and eight actual helper mutations before caller integration.
These preflights bind actual source, model, native frontend, translator, template, and audit identities before and after verification, and make no caller claim.
The command without arguments remains the complete required gate with every caller check, source refusal, and mutation.

Actual helper mutations change the doubling factor or comparison boundary in each language.
Each must fail its named arithmetic theorem after successful native extraction; a parser or tool failure does not count as a detected mutation.
Four further OCaml helper mutations must fail the named Ruby or annotation theorem after successful native extraction.
Two Racket helper mutations must fail their named predicate and orientation theorems after successful native extraction.
Unsupported binding shadowing, exposure expansion, and caller-domain changes must fail native extraction.
Ruby controls also reject substituted text roles, nonadjacent class inputs, discarded frame overrides, and mismatched emitted-slot indices.
Racket controls additionally reject wrong collapsed edges, discarded attachment transforms, substituted parent modes, and substituted protocol transform values.
Local substitutions of standard operations, record accessors, source parameters, or class-list bindings must also fail native extraction.
Character controls reject detached arguments and changed extent or search producers, while actual fallback and exposure mutations must fail their named kernel statements.
Annotation controls reject detached ordinals, substituted iterators, ignored guards, shadowed setters, and a forced vertical mode.
Attachment controls reject a correct unused sort, detached producer inputs, and a substituted ordinal field, while a reversed comparator must fail its named kernel statement.
Racket controls also reject discarded recursive results, an unconditional completion branch, detached break lists, and unchanged remaining ranges.
Arithmetic controls reject added initializer effects or imports and a computed span condition whose discarded evaluation could refuse.
Actual bound drift, a bypassed result guard, changed arithmetic, and changed geometry must instead reach and fail their named kernel statements.
The restored source must pass again, and the final source identity must match the initial snapshot.

The native frontends and restricted semantic translations remain reviewed trust boundaries.
The kernel does not verify these translators or either compiler.
OCaml standard array traversal, string extraction, and native operator semantics remain explicit trust boundaries for the checked producer connections.
Racket's standard typed iteration, UTF-8 extraction, record expansion, and optimizer remain trust boundaries at those connections.
The frontend checks actual optimized field indices against native parsed record layouts and uses hygienic constructor identities, including the compiler's `constructor-for` property for imported constructors.
It compares the native unsafe accessor bindings as syntax and never invokes them itself.
These proofs cover the scalar helpers on defined admitted inputs, rather than recursive layout traversal, stop selection, Ruby measurement, or equivalence of complete engines.
Classification-table behavior, array-index validity, complete Ruby allocation, and attachment geometry remain separate unfinished obligations.
Regression cases and bounded properties exercise those wider interactions without claiming universal refinement.
The character helper obligations do not prove the complete field search, checked accumulation, stop selection, or line traversal.
The annotation obligations do not prove complete construct traversal, grouped-tail annotation exposure, Ruby allocation, or attachment painting and geometry.
The attachment comparator theorem does not prove the standard sort implementation, permutation, stability, allocation, or termination over arbitrary lists.
The parallel arithmetic obligations do not prove source member selection, body projection, source-to-display index joins, candidate context traversal, line adjustment, or the final attachment consumer.
Standard exact-integer operations, pair operations, exception construction, diagnostic formatting, allocation, and the pinned expander remain explicit boundaries of the arithmetic refinement.
Racket's [standard stable sort](https://docs.racket-lang.org/reference/pairs.html#%28def._%28%28quote._~23~25kernel%29._sort%29%29) preserves equal-key order under the checked strict comparator.
[ADR 0042](../../docs/adr/0042-reference-tab-source-proofs.md) records the boundary.
