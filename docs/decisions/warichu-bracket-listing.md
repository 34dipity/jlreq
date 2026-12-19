<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Limit warichu bracket roles to listed characters

## Context

Appendix A gives inline cutting notes their own bracket classes.
A caller can also use other brackets around a note.

## Decision

Use `warichu-bracket` to narrow a key to cl-28 or cl-29 only when the corresponding listing exists.
Leave an ordinary opening or closing class in place otherwise.

## Alternatives

Promoting every marked character would extend the Appendix A inventories without a source.

## Consequences

`U+0028` can select cl-28.
`U+300C` keeps its ordinary class without a diagnostic merely for the role.

## Confirmation

Compare the two keys with identical declarations.
Revisit the restriction if Appendix A.28 or A.29 makes its list open.

[Full reading](../readings/warichu-bracket-listing.md)
