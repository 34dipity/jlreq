# Resolve a key with more than one class

## Context

One Appendix A key can occur in more than one class after filtering by frame, role, and mode.

## Decision

For the low-class policy, take the lowest surviving class that needs no undeclared construct.
If every class implies a construct, take the lowest survivor.
Report `Standing::Unstated` for the tie.

## Alternatives

Choosing the lowest number unconditionally could imply a construct the caller never supplied.

## Consequences

The class remains deterministic and the caller can see where the source leaves a choice.

## Confirmation

Test a key that survives in ordinary and construct classes.
Revisit the default if §3.9.2 gives a binding priority.

[Full reading](../readings/ambiguous-context.md)
