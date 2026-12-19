<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Identify European numerals by their character keys

## Context

Appendix C.2 note 11 refers to a European numeral within cl-27.
The caller may provide no numeric role.

## Decision

Recognize the ten keys from `U+0030` through `U+0039` on the occurrence itself.
Use the same set that Appendices A.19, A.24, and A.27 call European numerals.

## Alternatives

A role test would miss an ordinary digit and could admit a different character with the same role.

## Consequences

Changing the role alone can't change whether a cl-27 key belongs to the set.

## Confirmation

Compare an unmarked ASCII digit with a nondigit in the same role.
Revisit the set if a later note includes other keys.

[Full reading](../readings/european-numeral-by-code-point.md)
