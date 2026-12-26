<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Haskell source proofs

Run `mise x -- just haskell-proof` from the repository root.
`just local-check` and the manual release check require the proof with GHC 9.14.2 and Lean 4.34.1.
No additional Haskell package or Lean dependency is downloaded by this gate.

`mise x -- cargo run --quiet -p xtask -- haskell-proof --priority-controls` provides a focused annotation-control preflight.
It checks four changes to the annotation rules.
Use `mise x -- cargo run --quiet -p xtask -- haskell-proof --tcy-controls` to check the two margin inputs and a reversed allocation.
Both commands check the full theorem inventory before the mutation and after restoring the source.
The full gate also checks the other mutations and historical refinements.
Unknown or combined arguments fail before preparation.

The native GHC frontend loads the production application entrypoint and checks its ten-module source graph.
It reads the renamed production classifier in `Model`, scalar helpers in `Constructs` and `Normalize`, and validation helpers in `Protocol`, checks binding identities, and admits only their restricted expression forms.
The classifier covers all nine `Construct` constructors and both `WritingMode` constructors without reading payloads.
The scalar helper covers every defined `Integer` position, cursor, and field width.

The kernel checks the classifier specification, payload erasure, exact clamping of the scalar difference, nonnegative gap, and invariance under a common shift of position and cursor.
The extent residual is proved exact, nonnegative, and the least nonnegative addition that reaches the target, with the completed extent equal to the maximum of target and measured extent.
The reserved End gap is nonnegative and the least solution of its alignment fixed point for all integer inputs.
For nonnegative inner and outer field widths, the reserved Center gap satisfies its alignment fixed point with the actual truncating integer division.
It preserves the ordinary gap when that gap already meets the reserve, and otherwise selects the least solution.
The Center contract deliberately does not claim a globally least solution when preserving the ordinary gap.
The adjacent-position checker is proved by induction equivalent to inequality at every adjacent pair of a fully defined finite `Integer` list.
For a sorted list this condition is equivalent to `List.Nodup`.
The composed distinct-position checker is equivalent to input `List.Nodup` under the explicit sortedness and permutation contracts of its sorter.
Native extraction checks that production uses the standard `Data.List.sort` and reads the request's actual tab positions.
The implementation of standard sorting remains trusted rather than translated into Lean.
The middle-dot helpers preserve the complete trim amount, and split a nonnegative surplus into nonnegative sides differing by at most one unit.
The centered block offset uses signed truncating division for every integer depth difference, with a residual imbalance between minus one and one.
The cluster-key classifier covers all three `Frame` constructors, both membership values, and every integer scalar count.
It admits every proportional key, a single scalar, or a listed two-scalar key.
The caller checks bind both trims to the same nonnegative surplus and connect the key classifier to the effective frame, native `Text.length`, and `Map.member` over the same source slice and actual Appendix A listings.
The ruby boundary predicate is proved exact for every native `Int` class pair, interpreted as integers without arithmetic overflow.
Its slot selector returns zero precisely for cl-27/cl-27 and cl-24/cl-24 pairs, and otherwise preserves the supplied integer weight.
Native extraction checks that standard `zipWith` pairs the class sequence with its immediate tail and that production maps the ordinary `Spec.classify` binding over the selected shaped clusters using `TextRole`, effective frame and size, and the actual source slice.
This connection excludes role and construct overrides from the protected-word decision; it does not prove the complete classification tables or allocation traversal.
The annotation transform covers both writing modes and all three frames, rotating only vertical proportional annotations.
Its production connection checks the actual `Attachment` cluster, paragraph mode, and standard `fromMaybe` precedence of the cluster frame over the shaped-text default.
Ruby, script, reference-mark, and phonetic attachment placement share this path, while repeated emphasis symbols retain their separate upright path.
These are checks of producer identities and expression forms, not proofs of the complete producer traversals.
The shared Lean axiom audit checks every generated declaration and the exact theorem inventory in [audit.tsv](audit.tsv).
The gate checks 42 named declarations.
Its actual-source negative controls cover a false classifier branch, removed clamps, zeroed reservation or centering helpers, inverted adjacent equality, omitted sorting, duplicated trim sides, and an incorrect key length, followed by restored proofs.
They also alter a protected Western class, assign a nonzero protected slot, and remove clockwise annotation rotation.
Two further obligations compare the extracted prepared-source slice and compatibility wrapper with the historical encode, drop, take, and decode composition.
The cache is a native private single-field `ByteString` newtype with no exported constructor, record selector, or separate text copy.
Native resolved bindings and types identify its encoding, decoding, slicing, and `Int` subtraction operations.
The Lean contract quantifies arbitrary text, byte, and offset domains and the same arbitrary operations on both sides.
It therefore preserves native subtraction behavior without treating bounded `Int` subtraction as mathematical integer subtraction.
The admitted domain contains defined arguments for which the standard primitive composition is defined.
This equivalence does not prove Unicode decoding validity, absence of bottom or exceptions, resource bounds, or a runtime complexity improvement.
The native caller checks connect the shared cache outside the cluster loops to the actual shaped owner, key-validation callback, tab predicate, and returned atom text.
The actual cluster producers and ranges must retain their native bindings.
These connections reject unused prepared calls paired with constant atom text, an unrelated tab predicate, or an unused key-validation traversal.
The same cache composition also serves the Core shaped-pair check, ruby base spacing, and ruby reading classification.
The Core bridge checks the actual returned `any` predicate, standard `zip` with the immediate text tail, mapped prepared slices of actual clusters, and the returned Appendix A boundary-key membership expression.
The ruby bridge binds the base cache outside the run loop and each reading cache inside its actual Ruby branch but outside the run callback.
It checks the supplied and received cache identities, the selected run and cluster owners, and the classifier's actual consumed slice with ordinary role and effective metrics.
Only local definitions referenced from actual returned expressions and guards contribute to these dependency checks, so an unused correct class map cannot replace the actual internal weights.
These additional source links reuse the two cache equivalence theorems and do not prove the complete pair search, classification, allocation traversal, or performance improvement.
Mutations that take the end offset as a width or drop at the end offset must reach and fail the prepared-source equivalence theorem.
The gate also temporarily restores the exact historical `sourceSlice` body, extracts and proves that body, then restores and proves the current wrapper.
Each extracted-implementation negative control must fail within its named theorem, after successful native extraction.
It also requires native rejections of changed constructor domains, payload patterns, unsupported expressions, and local operator shadowing.
The cost-sharing check compares the desugared bodies of `lineCost` and `layoutValidated` with the [Core source before sharing](LineCostBefore.hs).
The Rust gate pins the SHA-256 digest of the archived file.
Before GHC parses the archive, [`pairContext`](Main.hs) applies the reviewed changes in memory.
They cover pair handling, refusal guards, [vertical script rotation](../../../docs/adr/rotate-vertical-script-complexes.md), [the space under a reading](../../../docs/readings/ruby-overhang-permission.md), and [the space after a subline](../../../docs/readings/sentence-final-one-em-realization.md).
Each replacement must match exactly one archived line.
The Rust test checks the entire measurement section after replacing the rotation guard, the list of gaps, and the rule for an ideographic space at a line head once.
Only the normalization binding, the extra argument and the function signature may differ after alignment.
The historical cost must bind a unique outer nonrecursive `allAtoms = Normalize.normalize req` for its actual request.
Native capture-safe substitution promotes only that binder into the second parameter, retaining the entire remaining cost expression.
The actual layout must supply its unique outer normalization of the same request to its sole complete cost call.
Removing only that extra argument and restoring the historical typed callee must recover the complete historical layout expression.
Outside `layoutValidated`, `lineCost`, and its signature, every source byte must match the aligned archive, including imports, types, and other helpers.
The bridge Core-lints the typed programs and reconstructed expressions and compares types and native de Bruijn alpha equality.
The pinned GHC comparator retains casts, recurrence structure, multiplicities, and ticks, but uses System FC coercion proof irrelevance for coercion arguments under their typed application context.
It is not a byte equality claim about coercion proofs or a verification of GHC.
Two kernel theorems establish pointwise equality of the defined pure old let and supplied-producer forms and lift it through an arbitrary unchanged context by function extensionality and congruence.
Their source connection requires every preceding native check; a generic theorem without the complete body and caller comparison is insufficient.
The gate admits a renamed cache parameter and rejects changed request ownership, an eager force, selected-list substitutions, a changed penalty, discarded cost, changed tie selection, and a modified unchanged helper.
The gate rejects changes to the display formula range, presence check, and penalty classes.
Three controls restore the archived rotation guard, list of gaps, and rule for a space at a line head.
GHC must detect each change outside the cost calculation.
The gate restores the source after each of 95 native checks and 21 mutations that must fail a proof.
These refactoring obligations do not establish the correctness of the owned cost algorithms, complete layout semantics, termination, exception behavior, or a performance bound.
The source digest includes production modules, embedded specification inputs, compiler entrypoints, the frontend, the theorem template, the inventory, the audit, and the Rust gate.
Source changes during a run fail the gate.

For tate-chu-yoko, GHC checks that the margin uses the line body depth and the raw advances of the selected members.
Lean proves that the left and right margins use all the free space and differ by at most one unit.
The right margin gets the extra unit when the free space is odd.
The margin theorem covers every nonnegative integer surplus.

The TCY fragment extracts both recursive equations of the private `tateChuYokoExtent` helper over the actual native `Normalize.Atom` type and builtin `Integer` result.
Its empty result is zero, and its recursive result compares the current member's effective block size with the complete strict tail.
Three inductive kernel theorems establish nonnegativity, an upper bound for every member, and the least nonnegative upper bound.
For the positive block sizes admitted by the protocol, the group therefore consumes its member maximum without a paragraph-size floor.

The native bridge checks the effective size and frame fields of the actual returned `Atom`, including the current cluster's overrides and shaped-text defaults.
Native metadata fixes both `Size` fields as builtin `Integer` values in inline-then-block order, and the actual protocol constructor consumes those two wire fields in that order through the standard applicative operations.
The structural filter consumes the actual request's writing mode through the extracted `offLineConstruct` classifier, with only its existing Jidori exception.
The outer selector preserves complete index-and-construct pairs from that filtered membership list.
The member span tests that actual index against the current atoms, and stripping ownership updates only `atomConstructs`, preserving every effective metric field.
The actual `renderStructure` TCY branch consumes those incoming members in the returned width field.
Native constructor metadata fixes the complete ten-field `Piece` order, so the consumed render tuple's width remains the actual `pieceWidth` selector read by the authenticated unchanged Core body.
Wrong axes, dropped overrides, partial members, default-only widths, unused correct aggregates, changed mode or membership producers, forged indices, and swapped width-and-height fields are source refusals.
Replacing the actual recursive maximum with minimum must instead translate successfully and fail the named member-bound theorem before restoration passes.
These obligations concern defined finite member lists and the consumed width; they do not prove arbitrary-length structural selection, complete TCY geometry, complete search correctness, termination, or resource behavior.

The annotation-priority fragment preserves the native `RubyKind` domain, distinguishing Mono and Group from Jukugo while erasing only constructor payloads the actual leaf patterns never inspect.
Its private leaves classify those eleven semantic constructor variants, identify TCY and Formula independently, and return native `Maybe Int` values without class arithmetic.
The actual private list recursion is proved equivalent to `List.findSome?` over the independently stated annotation specification for every defined finite list.
An explicit ignored-prefix and eligible-head theorem has a nonempty concrete witness.
The scalar assembly gives any vertical TCY priority, otherwise keeps the earliest eligible annotation, and consults the existing Formula/math fallback only when no annotation is eligible.
Ordinary and optional math classes remain supplied values; this contract does not prove the owned classification tables or the complete Formula algorithm.

Native extraction binds that assembly to the actual returned `Atom` class field and fixes all eleven native field labels, including the same-typed index and class fields.
The normalized entrypoint must consume its actual shaped clusters through standard `zipWith`.
Its membership comprehension must filter the actual request declarations in their original order, retain each complete declaration-and-index pair, and compare the actual construct range against the current cluster range.
The owned `constructRange` producer must return its actual first field for every constructor, and the owned `contains` comparisons are extracted and proved exact over native `Int` inputs interpreted as integers without arithmetic.
Native metadata fixes the start-then-end `Range` field order.
The actual assembly receives the same request mode, actual ordinary classification inputs, math result from the actual atom text, and the mapped actual covering declarations.
These source connections reject unused correct class calls, reversed or unrelated memberships, forged index pairs, swapped class fields, changed coverage producers, and substituted mode, role, or text owners.
Actual wrong Ruby-kind classification, last-eligible recursion, incorrect vertical-TCY classification, and strict instead of inclusive coverage must translate and fail their named kernel theorems before restoration passes.
The list-order connection relies on the standard enumeration, zip, mapping, comprehension, and predicate traversal semantics under defined values; it does not prove the complete normalization or attachment traversals, geometry, termination, or resource behavior.
Class selection preserves the original painting list, and the wider native and public tests remain responsible for observable layout and refusal behavior.
[ADR 0046](../../../docs/adr/0046-construct-class-precedence.md) records the existing composition contract and its compatibility basis.

The GHC frontend, restricted AST translation, pinned compiler semantics, and the standard sorting, enumeration, list-comprehension, list-mapping, predicate traversal, immediate-tail pairing, optional-value selection, text-length, map-membership, UTF-8 conversion, and byte-slicing contracts are trusted components.
The reservation fragment admits resolved standard integer addition, subtraction, doubling, comparison, maximum, truncating division by two, conditionals, and a nonrecursive local expression binding.
The translated `tabGap` call refers to the same extracted production gap definition.
The Lean kernel proves properties of the translated fragments; it does not verify GHC or the translator itself.
Defined Haskell values are the admitted domain, so these results do not establish the absence of bottom, exceptions, resource exhaustion, or nontermination throughout the engine.
Nearest-stop selection, field traversal, Jidori recursive measurement, Unicode slicing and Appendix A producer completeness, and complete layout equivalence remain separate unfinished proof obligations.
The compiler checks, engine tests, process tests, and conformance suite remain required for the wider engine contract.

[ADR 0041](../../../docs/adr/0041-haskell-native-source-proof-fragments.md) records the refinement boundary and alternatives.
