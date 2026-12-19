<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Reading: how an amount divides in proportion to the character size, and which units `adjustment.remainder` orders

- Applies to: every division in proportion to a weight in [`pipeline`](../../crates/jlreq-core/src/pipeline.rs) but §F.3's first step — §3.8.3's reduction and §3.8.4's expansion in [`adjustment`](../../crates/jlreq-core/src/pipeline/adjustment.rs), and §3.3.6's ratio in [`placement`](../../crates/jlreq-core/src/pipeline/placement.rs) and [`ruby`](../../crates/jlreq-core/src/pipeline/ruby.rs) — and the same rounds in [`engines/ocaml/lib/pipeline.ml`](../../engines/ocaml/lib/pipeline.ml), [`engines/racket/compose.rkt`](../../engines/racket/compose.rkt) and [`engines/racket/ruby.rkt`](../../engines/racket/ruby.rkt)
- Standing: `Unstated`
- JLReq: §3.8.3, §3.8.4, §3.3.6
- Stated by: `distributeWeighted` and `proportionalShares` in [`proofs/lean/Jlreq/Distribute.lean`](../../proofs/lean/Jlreq/Distribute.lean), whose statements [`proofs/lean/THEOREMS.toml`](../../proofs/lean/THEOREMS.toml) freezes and binds to §3.8.3's `distribute_reduction_with_scratch` and §3.3.6's `proportional_shares`; no statement binds §3.8.4's `distribute_adjustment_with_scratch` yet
- Observed by: the review of those statements, which found a first model that rounded by another rule and each engine departing from this reading where the censuses do not reach

## The silence

§3.8.3 states each reduction it orders with one phrase, 文字サイズ比で均等に詰める, which the English renders as

> The quarter em spacing before or after middle dots (cl-05), in the middle of a line, is reduced equally in proportion to the character size, to a minimum of zero (solid setting).

§3.8.4 states each expansion with the same phrase, and §3.8.3's first rule says what "equally" is on a line whose spaces are of one size:

> The same width reduction is applied to all spaces on the target line at the same time.

Three things are left to the reader.

**What is spread once a space reaches its limit.** Each space is reduced "to a minimum" of its own, and the spaces of one step of the ladder reach their minimums at different amounts.
The section does not say whether what a space at its minimum can no longer take is spread over the others in proportion to their character sizes, in equal parts, or some other way.

**How a proportion rounds.** The layout is in integer units ([ADR 0005](../adr/0005-integer-layout-units.md)), and an amount divided in proportion to character sizes rarely comes out in whole units.
The section names no rounding, and the choice moves more than one odd unit.
A rule that gives each unit in turn to the space standing lowest once it takes it lets a large space run ahead of its exact share: ten units over ten spaces of size 1 and one of size 10 give the large space nine, where its proportion is five.
A rule that rounds every share down and hands the rest out by position can give a unit to a space whose exact share came out whole, while a space whose share did not stays below it.

**Which units `adjustment.remainder` orders.** The question, which [`spec/derived/questions.tsv`](../../spec/derived/questions.tsv) places at §3.8.3, asks whether the units a division leaves over go from the inline start or from the inline end.
On a line of one size those units are plain: what is left when every space has taken the same.
On a line of several sizes the section does not say which units they are.

The same three questions arise at §3.3.6's `1 : 2 : … : 2 : 1` over a group ruby's surplus.
§F.3's first step, which weights each base character by the length of its ruby, divides in proportion as well, and [ruby-distribution-and-rounding](ruby-distribution-and-rounding.md) already reads how it rounds: it hands "the units that do not divide" to the leading or the trailing characters.

## The reading

**A space's share is its exact proportional share at one level, up to its limit.** Were units divisible, every space would take its character size times one level, or its limit where that is less.
The level is the one at which the spaces take the whole amount between them, or everything their limits allow where that is less.
A space at its limit holds it, and what it cannot take is spread over the others in proportion to their sizes, because that is what the one level does.

**Every share is its exact share rounded down or up, and a share that divides is not rounded.** Each space takes its exact share rounded down.
The units that leaves over are fewer than the spaces whose share did not divide, and they go one each to such spaces.

**`adjustment.remainder` orders those units, and only those.** `leading` gives them to the spaces whose share did not divide from the inline start on, and `trailing` from the inline end on.
A space whose exact share is whole never takes one, and neither does a space at its limit.

A weight is the character size of the space's site.
The adjustment ladders count a weight that is not positive as one and the ruby distributions count it as nothing; no caller passes one.

On a line of one size this is the division §3.8.3's first rule describes: every space at one level, and the units the level leaves over one each to the spaces below their limits, in the remainder answer's order.
For §3.3.6's `1 : 2 : … : 2 : 1`, and wherever the weights are equal, it is what every engine already set.

| Amount | Character sizes | Limits | Exact shares | `leading` | `trailing` |
|---|---|---|---|---|---|
| 5 | 1, 3 | none reached | 5/4, 15/4 | 2, 3 | 1, 4 |
| 6 | 2, 1, 1 | none reached | 3, 3/2, 3/2 | 3, 2, 1 | 3, 1, 2 |
| 40 | 1, 1, 2 | 1 for the first | 1, 13, 26 | 1, 13, 26 | 1, 13, 26 |
| 41 | 1, 1, 2 | 1 for the first | 1, 40/3, 80/3 | 1, 14, 26 | 1, 13, 27 |

The Lean theorem layer states the reading as `distributeWeighted`, and freezes what characterizes it: every share lies within a unit of its exact share at any level at which the exact shares take the amount, a space the answer reaches first is rounded down only if no space after it is rounded up, and no other list of shares of the same length and sum has both properties.
It freezes as well that a share falls at most a unit when the amount grows.
`proportionalShares`, the ruby's division with no limit, is frozen as the same division with the whole total as the limit of a positive weight's share and nothing as the limit of any other.
§3.8.4's expansion is read the same way, but no statement binds `distribute_adjustment_with_scratch` yet; when one does, a site it gives no limit fits the model only as a site whose limit is at least the amount.

**The engines are corrected at the coordinates where they depart from it.** Before this reading each engine rounded every share down and handed the units left over by position to spaces whatever their exact share.
The Rust reduction, expansion and `proportional_shares`, OCaml's shared `apportion`, and Racket's shared `weighted-shares` now compute the one weighted level and hand a unit only to a share that does not divide.
They formerly divided six units over the sizes 2, 1, 1 as 4, 1, 1, a whole unit past the first space's exact share of 3 while the third stayed below its 3/2, and the proportional ruby helpers could give a unit to a share that divided or to a weight that was not positive.
The Rust and OCaml reductions formerly spread what a space at its limit could not take by count, so forty units over the sizes 1, 1, 2 with the first limited to 1 were 1, 15, 24 where the sizes ask for 1, 13, 26; the Racket engine already spread it by weight but rounded leftovers by position.
OCaml obtains the exact quotient and remainder of a product by binary addition of divided values, so an intermediate product wider than its `int64` never needs to exist; Racket uses its unbounded exact integers directly.
No census request reaches those coordinates: before the corrections every engine pair still reported zero differences despite the known disagreement.
After the corrections every engine pair again agrees in the [generated census summary](../generated/conformance-summary.md).
The vectors `proofs/lean/vectors/distribute_reduction_with_scratch.tsv` and `proofs/lean/vectors/proportional_shares.tsv` hold the Rust engine's §3.8.3 reduction and `proportional_shares` to the models, and both functions now answer every row as the model does.

**§F.3's first step keeps the reading [ruby-distribution-and-rounding](ruby-distribution-and-rounding.md) gives it.** That reading hands the units the step leaves over to the leading or the trailing qualifying characters whatever their share, as `apportion_phonetic_expansion` does.
The Rust implementation carries the weight sum, each product and the remainder in `i128`, OCaml divides the product through binary addition of quotient-and-remainder pairs, and Racket uses unbounded exact integers, so every value the public inputs can state is divided before any result is narrowed.
The two readings can differ only where a qualifying character's share divides while units are left over: two units over ruby lengths of 2, 1 and 1 are assigned 2, 0 and 0 by that reading and would be 1, 1 and 0 by this one.
Bringing the step under this reading is a change to that record and to every statement frozen against it, taken together, and this record makes neither.

## Why

**"In proportion to the character size" is a statement about each space, and rounding is the least departure from it that whole units allow.** A share rounded down or up is as near its exact share as a whole number of units can be, and a share further off than that is in proportion to nothing the section states.
The divisor rule a first model of this reading stated keeps a larger space's share growing ahead of its exact share, as the ten units above show.
Rounding down and handing the rest out by position without regard to what divides gives a space a unit its exact share never asked for, and takes it from a space whose share did.

**A limit ends one space's share; it does not end the proportion.** §3.8.3 names the minimum as where the reduction of that space stops, and says nothing that would let the other spaces stop being reduced in proportion to their sizes.
Spreading what a limited space leaves by count would give two spaces of different sizes equal parts of it, and the line would be reduced in proportion only until its first space stopped.

**`adjustment.remainder` has something to order only if some units are indivisible.** Under the divisor rule the answer would decide only exact ties between two spaces' standings, which between spaces of different sizes almost never occur, so the policy question would answer nothing on a line of mixed sizes.
Under this reading it orders exactly the units the exact shares do not account for, on every line, which is what the question asks: where indivisible units go.
It is the same answer, applied to the same kind of unit, that [jidori-room-and-solid-boundaries](jidori-room-and-solid-boundaries.md) gives a jidori's odd units, so one policy answer has one meaning across the adjustment, the jidori and the group ruby.
§F.3's first step is the one division in proportion where the answer still orders the units by position alone, as its own record reads it.

**What gives way is growth with the amount.** No rounding that keeps every share within a unit of its exact share and orders the units by position can also promise that a space never takes less when the amount grows.
Over the sizes 3, 1, 3 from the leading end, two units give 1, 1, 0 and three units give 2, 0, 1.
What survives is a unit: no exact share falls when the amount grows, so no share falls by more than one unit, which the theorem layer freezes as `distributeWeighted_monotone_within_one`.
Each step of a line's reduction or expansion divides once, by the amount its own measure asks, and a group ruby's surplus is divided once, so within this record no page shows the same spaces at two amounts, while the proportion and the remainder answer's order show on every line.
A search that reads the shares at several amounts, as §F.3's least total reads those of its first step, can rely on no more than that unit, and has to show of the predicate it searches whatever more it needs.
Where every space is of one size, the division does grow with the amount.

## What would change it

A revision of §3.8.3 or §3.8.4 that states a rounding for "in proportion to the character size", or that says how the other spaces share what a space at its minimum cannot take, settles the first two questions.
JIS X 4051, whose order of processing §3.8.4 sets out, settles them as well if it states either.
A note attaching `adjustment.remainder` to particular units settles the third.

The concrete evidence would be a conformance case on a line of two character sizes whose reduction does not divide, carrying both answers of `adjustment.remainder`, and one whose reduction reaches a space's minimum with spaces of two sizes left.
Neither exists yet, and the reading is observable in both: the first in which space takes the unit, the second in how many units each of the other spaces gives back.
