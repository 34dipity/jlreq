# Roadmap

The 0.1.0 Rust feature set is defined by the [public API contract](docs/design/api-spine.md) and remains unpublished.
Finish the documented Rust workflows and their functional regressions before expanding formal assurance.
Functional acceptance covers shaping and fallback, bidirectional and vertical composition, authored constructs, paragraph policies, editing geometry, region flow, and reproducible replay.
Keep existing verification gates in force while closing user-visible defects.
Source-bound proof expansion follows functional completion.
Extending the independent engines remains secondary to the Rust product.
Reference comparisons support that work by exposing counterexamples and protecting Rust regressions.
Current conformance coverage, engine milestones, and census results are generated in [`docs/generated/`](docs/generated/).
Publication follows [`docs/RELEASING.md`](docs/RELEASING.md).

The implemented workstream identifiers remain stable because the conformance ledger uses them.

## M0 — Classification and specification data

## M1 — Line feasibility and adjustment

## M2 — Mojikumi spacing

## M3 — Whole-paragraph composition

## M4 — Inline constructs and Appendix F

## M5 — Vertical composition

## Permanent non-goals

The library does not rasterize, own a renderer, expose a general layout service, or infer author semantics that `DocumentBuilder` can state explicitly.
