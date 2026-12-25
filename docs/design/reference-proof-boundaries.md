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
The [Kani search proofs](../../crates/jlreq-core/src/pipeline/search/kani_laws.rs) assume that bound and cover every machine integer.
The Lean theorem `Jlreq.Wire.prune_scan` assumes the same bound and shows that a stopped scan keeps the winner of the full scan.
No proof covers the construction of the bound.
The [search tests](../../crates/jlreq-core/src/pipeline/tests/search.rs) measure a finite set of lines against it and compare each pruned search with the full search.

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
