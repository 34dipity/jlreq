<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Infer the role of dividing punctuation

## Context

Section 3.1.6 distinguishes sentence-final and medial occurrences without giving a machine-readable signal.

## Decision

Inspect the text from the end of the mark to the next Unicode sentence boundary or text end.
Treat the mark as medial if that interval contains an alphanumeric character or another dividing mark.
Otherwise treat it as a terminator.

## Alternatives

Using only the next scalar could mistake a closing quote for evidence that the sentence continues.

## Consequences

Explicit `TextRole::SentenceTerminator` and `TextRole::SentenceMedial` override inference.
`TextRole::Plain` leaves the boundary to Table 1.

## Confirmation

Compare a closing quote with continuing text and test each explicit role.
Revisit inference if JLReq specifies a signal.

[Full reading](../readings/sentence-terminator-inference.md)
