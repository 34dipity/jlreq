<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Reading: whether §F.2's "first choice" orders the arrangement or ranks arrangements

- Applies to: the phonetic jukugo-ruby round (`ruby.jukugo_layout = phonetic`) in [`pipeline`](../../crates/jlreq-core/src/pipeline.rs), and the same round in [`engines/ocaml/lib/pipeline.ml`](../../engines/ocaml/lib/pipeline.ml) and [`engines/racket/ruby.rkt`](../../engines/racket/ruby.rkt)
- Standing: `Unstated`
- JLReq: §F (its opening paragraph, which assumes katatsuki throughout), §F.2, §F.3, §3.3.7, §3.3.8
- Observed by: `just census ruby`, its jukugo variants under the `phonetic` answer;
  case `F.2/following-overhang-precedes-expansion`, and `phonetic_jukugo_follows_runs_before_expanding_eligible_base_gaps` in [`crates/jlreq-core/tests/public_api.rs`](../../crates/jlreq-core/tests/public_api.rs) for the backward fallback no case reaches

## The silence

§F.2 states how a jukugo compound's readings are arranged before anything on the line is moved:

> Let a run of ruby text for a given base character overhang either or both of the adjacent base characters up to a maximum of one em in the ruby character size.
> The first choice should be the succeeding base character.
> […]
> In cases where there is no possible arrangement of ruby characters that follows the first choice, let them overhang the preceding base characters as in the following illustrations.

and extends the same rule to the characters outside the compound:

> The same principle applies here as to the choice of the adjacent (base or non-base) character to be the succeeding one in priority.

"First choice" has two readings, and they are different algorithms.
It may be an **order**: each run is placed forward first and goes backward only for what forward cannot take.
Or it may be a **preference** among complete arrangements: of all the arrangements that fit, take the one that favors the succeeding characters most, by some measure.
The section states no measure, no tie rule, and nothing about which run gives way when a later run needs the room an earlier one took.
"Either or both" says a run *may* overhang both sides and does not say when it does.

## The reading

**§F.2's first choice is an order of placement, applied run by run.**

- Each run's reading starts at the head of its own base characters, in the katatsuki geometry §F assumes, so that all of its excess goes forward.
- Forward reaches over the succeeding base character by at most one em of the ruby characters, or, for the last run, over the character after the compound by as much as §3.3.8 allows ([ruby-overhang-permission](ruby-overhang-permission.md)).
  What forward cannot take goes backward, by the same two limits on the other side.
  A run whose excess fits forward overhangs nothing behind it.
- A run is pushed later by the end of the reading before it.
- A run is pulled earlier only as far as the runs after it need, each of them standing as late as its own limits allow, to fit before the compound's end.
- Only when no arrangement meets those limits is the compound opened up, by §F.3's total ([ruby-distribution-and-rounding](ruby-distribution-and-rounding.md)).

## Why

**The section conditions the second choice on the first being impossible.** "In cases where there is no possible arrangement of ruby characters that follows the first choice" is a statement about whether an arrangement *exists*, not about how good it is.
A condition of that shape describes an order of trial: take the succeeding side, and take the preceding side where the succeeding side cannot hold the reading.
A ranking would have been stated as a comparison, and it would have needed a measure the section never gives.

**Figure 320's own example is an order.** Three base characters carry three, two and one ruby characters, and the section describes the result as letting the first run's third character overhang the second base character "by letting the second ruby character for the second base character overhang the third base character".
The later run moving forward is what makes room for the earlier one; nothing moves backward, because nothing has to.

**A run that fits forward has no reason to reach back.** "Either or both" is what the limits permit, and the first choice picks within it: a run that overhangs both sides while forward room is left would be an arrangement that follows the first choice only in part, which the section's wording does not contemplate.

**Pulling back as little as possible is the least departure from the first choice.** Figure 322 shows readings over the preceding characters "since there is no arrangement of ruby characters to take the succeeding ones".
A run moved back further than the runs after it need would give up succeeding room it could have kept, which is the opposite of what a first choice means.

**The order needs no tie rule and the ranking would.** Two complete arrangements that favor the succeeding side equally under some measure would need a rule to choose between them, and JLReq has none to offer.
The order produces one arrangement from the text alone.

## What would change it

A figure in §F.2 showing a run that overhangs its preceding character while forward room is left, or a sentence stating what an arrangement should maximize, would make the first choice a ranking.
The concrete evidence would be a case in the Appendix F group whose compound fits two ways — one with every run as far forward as it goes, one with a run moved back to let a later run stand forward — carrying both as `disagreements`.
