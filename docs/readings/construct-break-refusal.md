<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Construct break refusal

JLReq does not define how an engine handles a caller-stated break where no break opportunity exists.
This project refuses the request in band.

The engine first validates the complete request against every protocol and paragraph invariant.
An invalid request exits with status 2.
Clusters are nonempty, and every break, construct endpoint, and ruby-run endpoint is a shaped-cluster boundary; an Appendix A pair has no boundary between its scalars.
Breaks at offset 0 are ignored before uniqueness is checked.

For a valid request, a break at `o` is inside `[s, e)` when `s < o < e`.
A break is refused if any containing construct refuses it:

| Construct | Refused boundary |
| --- | --- |
| `tate-chu-yoko`, `script`, `reference-mark`, `jidori` | every internal boundary |
| `ruby` | a boundary inside one base run |
| `formula` | a boundary with no math token beside it |
| `emphasis-dots`, `warichu`, `furiwake` | none |

A math token is one shaped cluster containing exactly one scalar value listed by Appendix A as cl-17 or cl-18, using its Wide or Narrow folding only when the scalar has no listing.
A construct answers only for itself; another containing construct may still refuse the boundary.
Style and writing mode do not change the refused set.

A furiwake with `n` columns requires exactly `n - 1` distinct caller-stated breaks of any kind strictly inside its range.
Engine-generated cuts do not count, and every column must contain a shaped cluster.

The response is:

```json
{"refusal":{"code":"input.break-inside-construct","range":[4,4]}}
```

The range is empty at the least refused offset.
The engine returns no layout and continues with the next request.
