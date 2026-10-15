# Source-derived weighted level transition

Status: Accepted.

## Context

The source-derived ceiling comparison requires the live numerator to remain within signed i64.
The initial sums do not prove this invariant for later iterations.
The allocator's actual classification fold and settled-state construction must therefore connect to a checked transition contract.
Assuming that the next full-capacity total is below the target would assume the property the transition needs to establish.

## Decision

Expose a small checked interface to the existing mathematical weighted-level invariant without changing its definitions or existing public theorem statements.
`levelBelow` wraps the invariant, `levelStep` wraps its transition, and `fullCapacity` names the total capacity classified as full.
Keep the existing private mathematical implementation behind those interfaces.

Freeze the transition-bound contract with target, rooms, positive weights, current numerator and denominator, and `levelBelow` as its hypotheses.
Its conclusion is the conjunction of the following four facts.

- `fullCapacity rooms p q ≤ target`.
- `(levelStep target rooms p q).1 + fullCapacity rooms p q = target`.
- `(levelStep target rooms p q).1 ≤ target`.
- `levelBelow target rooms (levelStep target rooms p q).1 (levelStep target rooms p q).2`.

This contract must derive the full-capacity bound from the current invariant, including zero denominator.
It must not add that bound as a hypothesis.
Separately expose preservation of a room's full classification, with that room and its prior full classification as ordinary theorem parameters.

Translate the actual zipped fold, accumulator bindings, classification call, saturating arithmetic, and `settled` fields into typed expressions.
The generated claim must evaluate those expressions and establish equality with the independent transition contract.
Check the actual method, source context, argument and field roles, native types, supported attributes, and local bindings.
Unknown or ambiguous syntax must fail closed.

## Trust and boundaries

The source connection will retain the Rust parser, restricted translator, compiler resolution, and standard scalar and iterator semantics as explicit trusted components.
The Lean kernel checks the shared invariant and generated arithmetic refinement.
Native slice lengths, scalar ranges, matching input lengths, non-negative capacities, and live-state hypotheses must be explicit.
The connection must establish that saturating additions and subtraction preserve the mathematical transition on its admitted domain.

The initial target, construction of matching caller inputs, full-loop iteration and early break, rounding, remainder distribution, and writeback remain separate obligations until connected.
Negative capacities do not preserve the desired numerator bound and must not be admitted implicitly.
The capacity domain must retain non-negative i64 values because production expansion can exceed i32 MAX.

## Validation

Require nonempty witnesses with both full and open rooms, and the zero-denominator boundary.
Preserve the canonical audit rows of existing exported distribution theorems.
Replay accepted, semantically altered, and refused source fragments and require token round trips to preserve their translations.
A supported mutation of the actual accumulator or state update must compile and translate, then fail the unchanged generated transition contract.
Restore the production source exactly before positive verification.
Keep known test-runner failures visible without changing leak deadlines or failure policy.
