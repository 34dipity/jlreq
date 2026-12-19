# Use a grouped numeral frame only where it distinguishes membership

## Context

Appendix A.24 describes widths for characters used in grouped numerals.
Another listing may describe the same measured occurrence outside a group.

## Decision

Choose cl-24 from a matching frame if no ordinary listing survives.
If one survives, use the [ambiguity rule](ambiguous-context.md).
Preserve the explicit treatment of half-width European numerals in Japanese text under §3.2.6.

## Alternatives

Treating every width match as membership would displace valid punctuation or space classes.

## Consequences

A quarter-em frame can rule out ordinary half-width punctuation.
Mark an inferred result with `Standing::Unstated`.

## Confirmation

Vary the frame on a shared key and inspect both class and standing.
Revisit the test if §3.9.2 supplies a membership condition.

[Full reading](../readings/grouped-numeral-qualification.md)
