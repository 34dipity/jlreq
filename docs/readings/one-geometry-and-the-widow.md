<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Reading: every measurement composition makes is made in one geometry

- Applies to: `jlreq_core::Frame`, `jlreq_core::Trim`, `spec::full_em_trim_weights`, `pipeline::adjustment::frame_trim`, `pipeline::adjustment::cluster_own_advance`, `pipeline::ruby::ruby_neighbor_overhang_allowance`, and the same round of [`engines/ocaml/lib/pipeline.ml`](../../engines/ocaml/lib/pipeline.ml) and [`engines/racket/compose.rkt`](../../engines/racket/compose.rkt)
- Standing: `Unstated`
- JLReq: §3.1.2, §3.3.8, §3.5.4; [ADR 0017](../adr/0017-normalized-line-geometry.md)
- Observed by: `just census ruby`, `constructs`, `tabs`, `widow` — the four that parted when [ADR 0017](../adr/0017-normalized-line-geometry.md)'s trimming half was first implemented

## The silence

[ADR 0017](../adr/0017-normalized-line-geometry.md) decides that "composition works in one geometry, and it is the specification's": §3.1.2's five punctuation classes occupy half an em and every conditional space is explicit at a boundary.
What it does not say is **which measurements that sentence governs**, and the answer is not obvious from the outside,
because before the decision had a behavior every one of them agreed anyway.
A caller's full-em bracket and its normalized half were the same number to any code that had never subtracted.

Three measurements parted the moment one did:

1. a ruby overhang budget's bound on the neighbor it hangs over (§3.3.8);
2. the width of a structure's own member — a warichu's bracket, a furiwake's column (§3.4.2, §3.7.2);
3. the floor a line can shrink to, which the break search reads before it chooses (§3.8.3).

And a fourth question, which only became reachable once the five classes stopped being an em wide: whether §3.5.4's widow minimum may be bought with a line that leaves the measure.

## The reading

**1. Every measurement is made in the normalized geometry.** A character's width, wherever composition asks for it, is the width §3.1.2 gives that character — not the advance a caller's font reported, which is that width plus a conditional space the boundary is about to spend again.
`cluster_own_advance` is the one function that answers it, and the structure widths, the shrink floor and the overhang bound all read it.

**2. A ruby overhang is bounded by the character it hangs over, in that geometry.** §3.3.8:

> When the adjacent character is one of the closing brackets (cl-02), full stop (cl-06) or
> comma (cl-07) after the ruby object, or one of the opening brackets (cl-01) before the ruby
> object, the ruby text may overhang the adjacent base character up to the full-width size of
> a ruby character. **Note that the overhang must not go beyond the closing brackets (cl-02),
> the full stop (cl-06), the comma (cl-07) or the opening brackets (cl-01) themselves.**

"The bracket itself" is the character, and §3.1.2 says the character is half an em.
The section states the *space* beside it as a separate thing a reading may also hang over —

> The ruby character may overhang the base characters and overhang the half em spacing which
> is **added** after closing brackets (cl-02), full stops (cl-06) or commas (cl-07) …

— which is only a coherent sentence in the geometry ADR 0017 decides.
A geometry in which the space is inside the character has no second thing for §3.3.8 to name.

**3. The trim follows the class that governs the boundary, not the code point.** A bracket inside a ruby run, an emphasis run, a superscript or a reference mark is reclassified to that construct's own class (cl-20 through cl-23), and Table 1 spends nothing at its boundaries.
Taking §3.1.2's half em out of an advance whose boundary will not put it back would throw half an em of the caller's measurement away, so a cluster is trimmed only where the class it is composed under is one of the five §3.1.2 names.

**4. §3.5.4's widow is bought by shortening the line before it, never by removing a line and never by leaving the measure.** The section states an intent:

> The intent of widow adjustment of paragraphs is to avoid that the last line of a paragraph
> contains less than a given number of characters.

and its own figures buy a short last line off by shortening the line above.
So the paragraph is arranged first without the minimum; where the last line falls short it is arranged again *with* it, and the second arrangement is taken only where it satisfies the minimum **and has the same number of lines**. Taking a line away is not shortening the one before the last.
Where nothing can, the first arrangement stands and `layout.widow` says so.

## Why

**Because one geometry is the whole of ADR 0017.** A decision that half the composer believes is not a geometry; it is two, and the census is what says so.
Implemented as a subtraction in one place and nowhere else, ADR 0017 left the three engines disagreeing at 464 ruby requests, 546 construct requests and 546 tab requests — every one of them a coordinate where one engine had asked how wide a character was and got the caller's answer while another got the specification's.

**Because §3.3.8's own two sentences require the separation.** The section would have nothing to say about "the half em spacing which is added after closing brackets" if that half em were part of the bracket.
It names the character and the space as two things a reading may hang over, with two different bounds, and only the normalized geometry has two things there.

**Because a page that does not fit is worse than a short last line.** §3.5.4 says *intent* and *avoid*; the measure is the 基本版面's own 行長, a design parameter the page is built from.
Costing a widow above an overfull line — which is what a single search pass with the shortfall in its demerits did — composed a paragraph whose minimum no arrangement could reach **past its own measure**, and then reported `layout.overfull` about the result.
That is the one answer §3.5.4 cannot be asking for.

**Because the constants cannot express it.** A single scalar cost cannot rank "fits" above "widow" above "loose" for every paragraph: an overfull charge large enough to outrank a widow inverts the ordering between two arrangements that both overrun.
`engines/racket/compose.rkt` had already measured that and written it down, in a comment that went with the overfull charge it described when the engine was corrected from [line-break-cost](line-break-cost.md): "splitting one line that overruns by `a + b` into two that overrun by `a` and by `b` costs one more charge and saves `2 * weight * a * b` of overrun".
Two passes state the rule directly instead of encoding it in the gaps between three magnitudes.

[line-break-cost](line-break-cost.md) has since stopped encoding "fits" in a magnitude at all: a cost is a pair whose first component is how far the lines run past the measure, compared before anything else, so neither search can trade the measure for a widow or for anything else, and a case holds it (`3.5.4/widow-is-never-bought-with-an-overrun`).
The two passes remain what keeps the line count, which no ordering of the terms can express.

## What would change it

A sentence in a later JLReq revision stating what a ruby overhang is measured against where the neighbor's advance and its character width differ, or stating whether widow adjustment may change a paragraph's line count.
§3.3.8's Note and §3.5.4's figures are the nearest the document comes, and this reading is what they say read together with §3.1.2.

Evidence that a caller needs the opposite of reading 4 — a composition that would rather overflow than leave a widow — would be a typed alternative beside it rather than a replacement, the way every other JLReq alternative is.
Nothing in the corpus witnesses one.
