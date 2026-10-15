# Source-derived ceiling comparison refinement

Status: Accepted.

## Context

The weighted allocator classifies a site through `WeightedLevel::holds_ceiling`.
Its Rust predicate compares two saturating i128 products, while the mathematical distribution model compares unbounded integer products.
The initial sum refinements alone do not establish that this classification is exact.

## Decision

Translate the actual predicate into a typed Boolean expression with distinct capacity, weight, numerator, and denominator roles.
The supported fragment contains widening from i64 and i32, i32 maximum and literals, i128 saturating multiplication, and inclusive or strict comparison.
Check the unique inherent implementation, exact method signature, field types, unconditional source path, and primitive name bindings.
Refuse unsupported syntax rather than substituting the intended expression.

`Jlreq.NativeLevel` evaluates the generated expression with the existing signed i128 saturation model.
Its independent expected predicate uses unbounded products and an inclusive comparison.
The refinement admits the full signed i64 capacity and numerator ranges, signed i32 weight range, and signed i128 denominator range.
No denominator positivity or small capacity restriction is required by this leaf theorem.

The right product remains strictly below i128 MAX and at least i128 MIN on this domain.
Clamping the left product therefore preserves its inclusive comparison with the right product, even when the left product overflows in either direction.
The theorem establishes equality of the actual Boolean result and the mathematical predicate on every admitted input.

Extend the existing source-derived gate to compile the production core, generate the comparison claim from its AST, audit the new model, and reject a source change during verification.
Keep the initial sum models and their established contracts unchanged.

## Trust and boundaries

Rust parsing, the restricted translator, compiler name and type resolution, and standard scalar operation semantics are explicit trusted components.
The Lean kernel verifies model arithmetic and the generated claim; it does not prove the Rust compiler or translator correct.
Corpus replay and fuzzing check the translator's supported, altered, rejected, and round-trip cases.

The production numerator field is i128, but this theorem requires its value to remain within signed i64.
Preservation of that range by `for_weights` and validity of callers remain separate proof obligations.
This conditional leaf refinement does not establish the entire classification fold, convergence, division, remainder distribution, or writeback.
The allocator is not complete until those connections and their input contracts are established.

## Validation

Require equality-boundary, upper-saturation, and lower-saturation witnesses in the scoped model audit.
The saturation witnesses also check that the mathematical left products exceed the machine bounds.
Changing the actual Rust comparison from `<=` to `<` must remain compiler accepted and produce a distinct supported expression.
The generated claim must then fail against the same inclusive mathematical contract.
Restore the production expression and rerun the positive gate on the current source identity.
Replay the reviewed comparison corpus and require printing and reparsing to preserve translation and rejection.
