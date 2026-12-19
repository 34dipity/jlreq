<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Count the sentence-final space once

## Context

Section 3.1.6 calls for one em after a sentence-final dividing mark.
The input can already contain an ideographic space.

## Decision

Replace the normal boundary amount with the mark's inline em.
Count an immediate cl-14 space in the same inline context as that em.
Collapse the carried space at the next line head.

## Alternatives

Adding the em to the table amount or to a supplied space would duplicate the gap.

## Consequences

A role on an internal cluster can't consume a space outside its construct.
Text that starts the following line stays flush.

## Confirmation

Compare an explicit space with an implicit one before and after wrapping.
Revisit replacement if a normative example shows additive spacing.

[Full reading](../readings/sentence-final-one-em-realization.md)
