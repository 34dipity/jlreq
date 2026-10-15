# Source-derived native sum refinement

Status: Accepted.

## Context

The production allocator uses an i128 capacity total in `WeightedLevel::for_weights`.
The existing Lean distribution model proves conservation for arbitrary lists, but the Rust loops have no general implementation refinement.
Increasing the length of a Kani fixture does not close this connection.

The first connections are the actual `held` and initial `denominator` expressions in `crates/jlreq-core/src/pipeline/adjustment.rs`.
It widens each signed i64 capacity and sums the resulting i128 values.
On a target with at most 64-bit usize, every prefix of any such slice fits i128, including negative capacities.
This arithmetic fact does not establish the input contracts required by weighted distribution.
The denominator normalizes each signed i32 weight with `max(weight, 1)` before widening and summing.
Its total lies between the slice length and that length times i32 MAX, remains below `2^95`, and is zero precisely when the weights slice is empty.

## Decision

Translate the current initializer into a typed expression rather than substituting a hand-written mathematical total.
The supported fragment consists of an immutable i64 slice, its iterator, one map binding, dereferencing that binding or reading an i64 literal, exact widening to i128, and summation.
The weight fragment additionally admits the immutable i32 weights slice, i32 literals, scalar maximum, and widening to i128.
The source connection checks the declared i128 field and the unique initial `let mut level = Self` binding.
The translator checks the selected method, parameter types, binding context, inferred sum type, attributes, and names that could shadow the supported primitives.
Unsupported or ambiguous syntax fails the check.

`Jlreq.NativeSum` evaluates the generated expression both as mathematical integers and as a left-to-right machine sum that fails at any i128 overflow.
The generated theorem must establish equality with the original capacity total and that every intermediate accumulator fits i128.
The input domain includes every signed i64 value and every slice length at most `2^64 - 1`.
The denominator domain includes every signed i32 weight under the same native length bound.
Capacity and weight input slots remain distinct in the evaluator, so selecting another parameter cannot silently satisfy the same claim.
No positive-capacity restriction is needed for this initializer.

The gate checks Cargo's selected library entry point, the module path to adjustment, and compiler acceptance of the production core.
It generates a separate proof module for the current AST and rejects source changes during verification.
The existing Lean audit and kernel checks cover the evaluator and its theorems.
The required Lean gate also checks this source connection.

## Trust and boundaries

Rust parsing, the restricted translator, compiler name and type resolution, and the standard iterator semantics are explicit verification components.
The Lean kernel checks the generated theorem and model arithmetic; it does not verify the Rust compiler or parser.
The source connection concerns these two initial sums alone.
It does not establish the subsequent weighted classification fold, early break, zip lengths, floor division, remainder distribution, or adjustment writeback.
Those require additional source-derived expressions and refinement theorems before allocator completion can be claimed.
The same gate also checks the [conditional ceiling comparison refinement](0051-source-derived-ceiling-comparison-refinement.md), whose numerator range still requires an allocator invariant.
The [weighted level transition](0052-source-derived-weighted-level-transition.md) connects the classification fold and settled-state construction to preservation of that invariant.

## Validation

Replay accepted and rejected Rust corpus inputs through the translator and require printing and reparsing to preserve its result.
Changing the map to `i128::from(0_i64)` must produce a different supported expression and fail the same generated conservation theorem.
An unsupported arithmetic expression must be refused before proof generation.
The kernel theorem `zero_map_rejected` provides an admitted nonempty counterexample to zero substitution.
Changing the actual normalization from `max(weight, 1)` to `max(weight, 0)` must produce a different supported expression and fail the same denominator theorem.
Private kernel controls witness both zero normalization and selection of the wrong input slot.
Keep the production initializer unchanged while developing this connection.
