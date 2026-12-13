---
date: 2026-12-13
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Prove line composition rules independently of engine output

## Context

Four engines accepted a partly reduced final middle dot.
[JLReq 3.1.9](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#positioning_of_closing_brackets_full_stops_commas_and_middle_dots_at_line_end) restricts both sides together.

## Decision

Bind [Lean theorems](0038-the-lean-theorem-layer.md) to the [authoritative English text](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#sotd) and implementation.

Japanese D.2 note 5 confirms the line end.
Table 4 sets final dots solid under B.2 note 4 and D.1.
After commas, only the dot contributes a quarter em.
B.2 note 5 and D.2 note 3 priorities outweigh the conflicting English parenthesis.
Preserve independent bracket and comma settings.
Generalize Figure 75 by fitting one em before justification.

Limit the same-kind exception in C.3 to cl-08 pairs.
C.2 note 12 rules out the [earlier extension to repeated text](../decisions/line-break-relaxation-reach.md).

## Alternatives

Engine agreement can preserve a shared misreading.

## Consequences

Reviewers must judge the translation into logic.
The kernel checks deductions from that translation.

## Confirmation

Reject intermediate final spacing and horizontal shoulder alignment.
Check the source conditions, theorem types, and corresponding placements.
