<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# What the arithmetic proofs cover

[ADR 0038](../adr/0038-the-lean-theorem-layer.md) separates theorems about integers and lists from claims about programs.
The [theorem catalog](../../proofs/lean/THEOREMS.toml) records the propositions.
The [Lean package](../../proofs/lean/README.md) explains how the audit checks their witnesses and assumptions.

## Check the inputs to a pruning decision

The Rust threshold check compares an `i64` width and a `u64` overrun with an independent difference in `i128`.
The [line-break cost reading](../readings/line-break-cost.md) gives the complete pruning argument, which requires each measured width to meet or exceed the lower bound.
The [Kani search proofs](../../crates/jlreq-core/src/pipeline/search/kani_laws.rs) check the Rust function `WidthStep::minimum` over all four signed inputs.
An independent calculation in `i128` checks both the amount and the cases that prevent pruning.
A second check adds the terminal body, gap, and indent to an admitted prefix without overflow.
It checks that the last gap covers its own reduction.
The cost check constructs one admitted step, spends its full reduction, and compares the accumulated costs.
The threshold check covers every signed width and measure, including differences outside the signed range.

The [Lean theorem](../../proofs/lean/Jlreq/Search.lean) `Jlreq.Search.earlier_starts_lose` treats any number of interior steps.
It splits the earlier line into extra steps and the steps shared with the current start.
For an accepted index, the cumulative prices leave room for the line end.
The differences of the clamped prefixes recover the exact natural advances and reductions.
Removing an eligible head takes away its advance and its reduction together.
Its contribution to the lower bound was already zero.
The proof applies the reductions and hanging to the visible steps and the last cluster.
It derives the bound and the strict cost comparison for the earlier start.
The generic theorem `Jlreq.Wire.prune_scan` still needs a valid bound for each price in its input.

The [source checks](../../xtask/src/lean/search.rs) compare the model and selected Rust expressions with the forms the proof covers.
They check the index, the lookup, the measured width, and the reduction at the line end.
They leave the correspondence between shaped text, table entries, and the inputs of the models to review and finite tests.
The [search tests](../../crates/jlreq-core/src/pipeline/tests/search.rs) check widths for earlier starts at the same end.
They also check that the pruned and exhaustive searches choose the same breaks.

The [Kani reservation tests](../../crates/jlreq-core/src/pipeline/jidori/kani_laws.rs) account for both parities and all three influences on the tail.
They compare a proposed advance with completing alternatives.
Later narrowing, line traversal, and placement require separate checks under [ADR 0039](../adr/0039-complementary-verification.md).

## Resolve the reference engine calls

[ADR 0041](../adr/0041-haskell-native-source-proof-fragments.md) uses GHC to resolve names and inspect the actual Haskell entry point.
A test that changes a permitted expression must reach the relevant theorem.
A failure to parse or compile the program leaves the negative control unresolved.

[ADR 0042](../adr/0042-reference-tab-source-proofs.md) uses typed OCaml expressions and expanded Racket modules.
An absent Racket value and the integer zero take different paths.
The translator must preserve the distinction even when both paths produce the same width.
The checks cover the supported expressions and their callers.
They leave recursive traversal and the completeness of input maps open.

## Check centered growth

[ADR 0048](../adr/0048-checked-native-refinements-for-scalar-layout-models.md) compares the original target and origin floor at both field parities.
The integer model can combine the two terminal exclusions into a single nonnegative total.
The Rust comparison keeps both components.
A native check must match the original and expanded origins and ends, including any saturation.
An unbounded result about the model alone leaves the native comparison open.

## Preserve the weighted allocation bound

The [allocator](../../crates/jlreq-core/src/pipeline/adjustment.rs) starts with the capacity sum and a denominator from normalized weights.
[ADR 0050](../adr/0050-source-derived-native-sum-refinement.md) derives each sum from the active initializer.
Changing the input slice must affect the generated claim.

[ADR 0051](../adr/0051-source-derived-ceiling-comparison-refinement.md) checks the inclusive comparison of two saturating products.
Equality and saturation at both limits distinguish operators that would agree on small positive values.

[ADR 0052](../adr/0052-source-derived-weighted-level-transition.md) derives the following relations from the incoming invariant.
Here `p` and `q` identify the current numerator and denominator.

```text
fullCapacity rooms p q ≤ target
(levelStep target rooms p q).1 + fullCapacity rooms p q = target
(levelStep target rooms p q).1 ≤ target
levelBelow target rooms (levelStep target rooms p q).1 (levelStep target rooms p q).2
```

The proof must derive the first inequality even at a zero denominator.
Taking the inequality as an input would remove the obligation that connects the current state to the next comparison.
An input with both open and full rooms exercises the transition and preservation of a full classification.
