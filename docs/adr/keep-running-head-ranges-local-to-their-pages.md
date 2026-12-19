---
date: 2026-12-15
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->


# Keep running head ranges local to their pages

## Context

[JLReq §2.6](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#running_heads_and_page_numbers) permits shortened running heads.
A printed page number may have no occurrence in the source.

## Decision

Let the document supply running head text, label size, and numbering choices.
After pagination, shape each visible label as a separate line with the document fonts.
Keep each line, its text, and its diagnostics on its page.
Use the same page coordinates and retained font resources as the body.
Apply the same call limits to shaping and search.
Reject a label that needs another line or overlaps its counterpart.

## Alternatives

Inserting generated words in a source paragraph changes byte offsets and can change its page break.

## Consequences

A selection in the main text excludes labels.
The byte ranges on a label refer to its text.
Measured documents can provide the corresponding box directly.

## Confirmation

Compare the body with and without labels.
Check the first character on both axes, blank pages, and replay with the same fonts.
