<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Keep the half em after tate-chu-yoko at a wrap

## Context

A run followed by an opening bracket can end the line before that bracket.
Section 3.2.5 gives the space without assigning it to a line.

## Decision

Keep half of the bracket's em after the run on the first line.
Start the bracket on the next line under §3.1.5.
When the break falls before a run, withdraw the preceding run-specific amount and apply the actual line-end rule.

## Alternatives

Moving the half em to the next line would make it compete with the selected bracket indent.

## Consequences

The amount uses the bracket's size even though the run keeps it.
A run starting a new line has no preceding space.

## Confirmation

Test a wrap on each side of the run.
Revisit the split if §3.2.5 limits the amount to line interiors.

[Full reading](../readings/tate-chu-yoko-space-at-a-wrap.md)
