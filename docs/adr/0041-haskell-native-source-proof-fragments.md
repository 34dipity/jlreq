<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# ADR-0041: Haskell native source proof fragments

- Status: proposed
- Date: 2026-10-13

## Context

The independent Haskell engine classifies structural constructs, computes a scalar tab gap, and completes a remeasured Jidori extent inside its layout implementation.
Compiler checks and finite examples do not establish these deterministic properties for every admitted input.
A detached implementation in a proof language would leave the connection to production unchecked.
The engine must remain independent of other engines' implementation algorithms.

## Decision

The [native frontend](../../engines/haskell/proof/Main.hs) uses the pinned compiler's bundled GHC API to load the actual application entrypoint and inspect renamed production ASTs.
The [Rust gate](../../xtask/src/haskell_proof.rs) owns orchestration, isolated source snapshots, source identities, negative controls, and expected proof inventories.
The classifier fragment permits exhaustive constructor patterns that ignore payloads, Boolean constructors, and the standard writing-mode equality operation.
The arithmetic fragment permits builtin `Integer`, the standard zero literal and subtraction operations, and the standard `max` clamp.
It checks the three-argument tab gap and the two-argument extent residual from their respective production bindings.
The reservation helpers additionally admit standard integer addition, doubling, comparison, truncating division by two, conditionals, a nonrecursive expression binding, and calls to the extracted tab gap.
Their generated Lean expressions come directly from renamed AST nodes and resolved argument identities.
The End contract establishes the least nonnegative alignment fixed point.
The Center contract establishes a fixed point for nonnegative field widths, preserves the ordinary gap when it meets the reserve, and proves minimality only for the remaining branch.
The residual proof establishes the least nonnegative extent completion after measurement; it does not establish that the recursive measurement itself preserves every tab stop.
The classifier binding now belongs to `Model`, so normalization and spacing share one actual construct classification.
The recursive list fragment admits the builtin empty, singleton, and cons patterns, standard integer equality and Boolean conjunction, and recursion on the strict list tail only.
Induction connects the extracted adjacent-position checker to adjacent inequality for all fully defined finite integer lists.
Sortedness makes this condition equivalent to absence of duplicates.
The composed production checker resolves to standard `Data.List.sort`, whose sortedness and permutation contracts are explicit premises of the input-uniqueness theorem.
The native frontend checks the actual request-tab-position mapping rather than accepting an arbitrary replacement input.
The trim fragment proves conservation and balanced nonnegative trimming, and the block-centering fragment proves exact signed truncating division and a residual imbalance of at most one unit.
The key fragment covers the actual stock-derived `Frame` equality, integer scalar count, and Boolean Appendix A membership.
The native caller check connects its arguments to the effective frame, `Text.length`, and `Map.member` over one shared source slice and the actual listings binding.
Western ruby retains the supplied spacing inside pairs of ordinary cl-27 or cl-24 clusters, following the dated snapshot's note n112 and item id208 while retaining the word-space adjustment permitted by id207.
The native ruby predicate uses builtin `Int` equality against representable class literals, so its integer interpretation introduces no overflow arithmetic.
The extracted slot selector preserves its supplied weight except at those protected pairs, where its weight is zero.
Native caller checks bind the class sequence to standard `map`, immediate-tail `zipWith`, actual shaped clusters, and `Spec.classify` with `TextRole` before construct or role overrides.
This reading protects ordinary class boundaries without introducing a linguistic word tokenizer.
The annotation fragment proves all six mode/frame combinations and checks the actual attachment cluster's frame override precedence and the paragraph writing mode.
The shared shaped-annotation path rotates vertical proportional ruby, scripts, and reference marks, while decorative emphasis dots remain upright.
The TCY fragment extracts the private recursive member-extent helper over actual `Atom` values and builtin `Integer` results.
Induction proves nonnegativity, an upper bound for every member's effective block size, and the least nonnegative upper bound.
Positive protocol sizes therefore give the member maximum without a paragraph-size floor.
The native bridge connects effective metric overrides, the actual request's mode-dependent structural admission, complete index-and-construct pairs, the selected member span, and the returned render width.
Native constructor field order keeps that width connected to the `pieceWidth` accessor consumed by the authenticated unchanged Core body.
These connections do not prove the complete structural selection traversal or TCY placement geometry.
The annotation-class fragment retains the three Ruby kinds within the nine construct families and proves the private first-eligible selection over defined finite lists.
Its scalar assembly gives vertical TCY priority, then the first eligible annotation, then the existing ordinary and formula fallback ([ADR 0046](0046-construct-class-precedence.md)).
The coverage fragment extracts the owned range-containment comparisons over native `Int` fields without arithmetic and checks each construct's actual range projection.
The native bridge connects the original request declarations, their zero-based enumeration, the actual cluster range and coverage filter, the returned membership pairs, and the consumed Atom class field.
The ordinary classifier and formula fallback receive the actual mode, style, role, text, frame, and size producers.
These fragments do not establish the complete specification classifiers, coverage traversal, annotation placement, or whole-engine behavior.
The source-slice fragment admits a private, immutable single-field `PreparedSource` newtype containing the source's encoded bytes.
Native extraction checks the actual encode, decode, take, drop, and native `Int` subtraction bindings, the compatibility wrapper, and the source and cluster-range identities in validation, normalization, adjacent-pair, and Ruby callers.
Adjacent-pair validation shares one prepared source across the actual neighboring cluster slices.
Ruby spacing shares its base source outside the run loop, and annotation placement shares each reading source outside its run map.
The native checks connect those caches to the ordinary classifier and its consumed slot-weight decisions rather than accepting unused correct expressions.
The kernel proves that preparing the same source once and slicing those bytes produces the legacy composition, and that the compatibility wrapper preserves that composition.
The model quantifies over the same primitive operations and offset domain on both sides, so it does not replace native wrapping subtraction with mathematical integer subtraction.
The standard text and byte-string primitives remain trusted; this equivalence does not prove their Unicode correctness, exception behavior, or cost.
The actual constructor declarations, resolved bindings, production source paths, compiler recipe, Cabal settings, and existing literal embedder are checked before proof.
Unsupported syntax, changed reflection, preprocessing options, and compiler plugins fail closed.

The line-cost sharing refinement preserves an authenticated [historical Core source](../../engines/haskell/proof/LineCostBefore.hs) and compares it with the actual implementation through the pinned compiler's desugared Core.
The native bridge lifts only the unique nonrecursive `allAtoms = normalize req` binding into an added parameter and compares the complete cost body with the actual new function under alpha equivalence.
The actual returned candidate-cost call must supply the layout's full Atom sequence from the same request while preserving its selected sequence, geometry, end offset, break kind, and widow flag.
Undoing only that checked additional argument must preserve the complete layout body, including refusals, candidates, tie ordering, and widow retry behavior.
The remaining Core context must retain its authenticated declarations and bodies, so an unchanged helper name cannot conceal changed behavior.
Fresh typechecking and Core lint check the old, new, and transformed terms before comparison.
The comparison preserves types, multiplicity, casts, recursive groups, literals, case alternatives, and ticks.
Pinned System FC equality treats coercion proof arguments as irrelevant within the checked typed context.
The corresponding kernel contracts establish pointwise let-to-parameter equivalence for defined pure producer and body values, then lift that equality through the unchanged layout context by function extensionality and congruence.
The owned normalization, cost, and layout algorithms remain authenticated source context rather than external implementations or solver stubs.
This contract proves the stated refactoring's result equivalence; it does not prove search optimality, the complete cost algorithm, partial-value behavior, allocation bounds, or a performance improvement.

The frontend emits the admitted AST shape, and the gate inserts that shape into an independent Lean specification and evaluator.
The existing Lean pin, kernel replay, and axiom audit check the generated declarations without importing another engine's algorithm.
The interpretation preserves case selection, payload non-observation, Boolean equality, unbounded integer subtraction, and maximum within this admitted fragment.
The GHC frontend and this restricted semantic translation remain reviewed trust boundaries, not kernel-verified compilers.
The cost-sharing bridge additionally trusts the pinned GHC desugaring, capture-safe Core substitution, Core lint, alpha comparator, and typed System FC semantics.
The named theorem inventory freezes the full kernel-reported statements and axioms.
It contains forty-one declarations, including witnesses for the admitted premises.
Broken production branches must reach proof and fail the intended theorem; parser or tool errors cannot satisfy those negative controls.

## Alternatives

SBV can prove symbolic Haskell arithmetic but is not installed in the compiler-only package set.
Using it here would require a pinned proof dependency and a production abstraction that supports symbolic control flow.
The restricted native AST route reuses the installed compiler and existing Lean kernel while making the translation boundary explicit.
Exhaustive finite tests suffice to exercise the classifier's finite tags but do not themselves prove payload non-observation or arbitrary integer arithmetic.
GADT equality witnesses alone would not establish Haskell totality or absence of bottom.

## Consequences

The required Lean CI job and the local `haskell-proof` recipe enforce the same source-bound gate.
The engine's runtime dependencies remain unchanged.
Extending the admitted syntax or constructor domains requires changing and reviewing the translator and the corresponding proof obligations.
The guarantee applies to defined values of the checked classifiers, scalar helpers, and finite adjacent-position list checker.
The standard sorting, list mapping and pairing, optional-value selection, text-length, and map-membership contracts remain trusted external boundaries.
Standard finite-list existential testing and optional-value fallback remain trusted operations in the annotation-class assembly.
Native producer and call-graph checks establish source connection; they do not prove Unicode primitive correctness, Appendix A producer completeness, or the complete validation traversal.
The prepared-source equivalence covers the admitted expression composition rather than whole-engine totality or allocation complexity.
The cost-sharing refinement authenticates the complete affected source context but does not establish that the layout or cost algorithms meet every specification obligation.
The Western predicate and weight proofs do not establish the complete classification table implementation, ruby allocation traversal, or geometric conservation of every attachment list.
The TCY maximum proof covers defined finite member lists; its source connections do not establish whole-engine geometry, search correctness, or resource behavior.
Nearest-stop selection, layout-list traversal, recursive Jidori measurement, whole-engine totality, and layout equivalence remain unfinished obligations rather than consequences of these proofs.
