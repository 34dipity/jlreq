# Resolve unlisted characters from their frame

## Context

Section 3.9.2 leaves open the class of a character missing from the lists.

## Decision

Preserve `Classified::Unlisted` at classification.
Under the frame-based policy, resolve a proportional occurrence to cl-27 and other frames to cl-19.
Report `Standing::Unstated` for the inferred class.

## Alternatives

Always selecting cl-19 would treat an unlisted proportional character as an ideograph.

## Consequences

Callers can distinguish an explicit listing from a fallback even when both produce the same class.

## Confirmation

Resolve the same unlisted key on two frames.
Revisit the fallback if Appendix A adds a listing or §3.9.2 defines a default.

[Full reading](../readings/unlisted-code-point.md)
