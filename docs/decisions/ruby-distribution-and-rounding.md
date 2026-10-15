<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Reading: how a ruby run distributes its surplus, and how the odd unit rounds

- Applies to: the ruby placement round in [`pipeline`](../../crates/jlreq-core/src/pipeline.rs), and the same round in [`engines/ocaml/lib/pipeline.ml`](../../engines/ocaml/lib/pipeline.ml)
- Standing: `Unstated`
- JLReq: §3.3.5, §3.3.6, §3.3.8, §F.2, §F.3
- Observed by: `just census ruby` (37,030 requests), in the variants that set a reading at two fifths of the base character's em; the two-step distribution was reached again by the third engine's convergence on the same census

## The silence

Six questions, all about what happens to the space a reading and its base characters do not share exactly.

**§3.3.6 is stated over a plural that a run of one does not have.** Both of its methods are stated over

> inter-character spacing between each adjacent base character

and the end gaps that go with it.
A run over a *single* base character has no adjacent base character, so neither method has an argument, and §3.3.6 does not say which section takes over.

**§3.3.6's `1 : 2 : … : 2 : 1` does not say what its two outer units are.** The ratio puts one unit before the first base character and one after the last.
Whether those two units are spacing inserted on the line, or the same quantity §3.3.8 would have let the reading spend as an overhang over the neighbor, is not stated — and the two produce different lines wherever §3.3.8's permission is available.

**§3.3.5 and §3.3.8 rule 1 are silent about two roundings.** A reading wider than its base character has to be centered on it, and the difference is often odd.
Which way the odd unit falls is not stated.
Neither is whether the space that a reading's overflow forces open at the two boundaries follows `adjustment.remainder` — the same question, asked of a different quantity.

**§F.3's formula refers to its own result.** It states the total as

> Total inter-character spacing = (the sum of the length of those ruby characters forced
> out from the corresponding base character) - (the sum of the length of those ruby
> characters which overhang other base characters) - (the sum of the length of those ruby
> characters which overhang other non-base characters).

The second and third terms are geometric facts about a compound whose base characters have *already been pushed apart by the total being computed*. An engine cannot evaluate the right-hand side in the order it is written, because two of its three terms are not known until the left-hand side is.

**§F.3's two distribution steps do not say what half of an odd assignment is.** Once the total exists, the section spends it in two sentences:

> Distribute the amount of space across those base characters accompanied by more than two
> ruby characters in accordance with the number of ruby characters (or the length of ruby
> characters when set solid).

> For each base character, expand the preceding and succeeding inter-character spacing
> equally by half of the assigned space.

An assignment to base characters, then a halving onto each one's two boundaries.
In 1/720-em integer units ([ADR 0005](../adr/0005-integer-layout-units.md)) neither division comes out exact in general, and the section names no remainder rule for either.
It also does not say whether the two steps have to be taken in that order at all.
A direct division of the total over the boundaries is not defined by the section either, and how it compares with the two steps depends on the rule it rounds by: [`proofs/lean/Jlreq/Ruby.lean`](../../proofs/lean/Jlreq/Ruby.lean) compares them under two.
Under `directGaps`, which weighs each boundary by half of each base character beside it and gives the units left over one each from the end `adjustment.remainder` names, as the first step does, `twoStep_eq_direct_of_even` proves the two ways the same arithmetic wherever every assignment is even, and only away from the line edges.
At a line edge they differ even then: `twoStep_ne_direct_at_edge` proves that, where every assignment is even, the two steps can open a boundary otherwise than its exact share in a direct division that follows §F.3's rule for the edges, a share that is whole there.
Under the largest remainders, which give the units left over to the boundaries whose exact shares have the largest fractional parts, they differ away from the edges too, where every assignment is even (`twoStep_ne_largestRemainder_of_even`).
An odd assignment does not make them differ: `twoStep_eq_direct_single` proves them the same over every compound of one base character, whatever the parity of its assignment, and `twoStep_eq_direct_with_odd` and `twoStep_eq_largestRemainder_with_odd` exhibit a compound of two base characters, one of them assigned an odd amount, where the two steps and the one division agree.

**§F.3's two special cases contradict each other at a base character that is at both line edges.** The section closes with them:

> In a special case where a jukugo-ruby character complex is at the line-head and the base character and the ruby character at the line-head are supposed to be aligned, expand only the succeeding inter-character spacing of the base character by all of the assigned space.

and with the same case at the line end, which expands the preceding spacing instead.
A compound whose only base character starts its line and ends it is in both cases at once, and they put that character's one assignment on opposite sides of it.
The section does not say which of the two holds there, or whether either does.

## The reading

**A run over one base character whose reading is longer is set by §3.3.5 and not by §3.3.6.** The reading is centered on the base character and hangs over both neighbors as far as §3.3.8 allows.
`ruby.group_distribution` selects nothing for such a run — `flush` and `jis` alike — which is observable because the two answers *do* differ, at the same ratio, for a run over two.

**A group run's leading and trailing shares are spacing on the line and never an overhang.** For a run over two or more base characters, the outer units of §3.3.6's ratio are inserted even where §3.3.8's own permission would have let the reading go over the neighbor instead.
A mono run's two shares are the opposite: always an overhang, as far as the permission goes,
and spacing only for what is left.

**§3.3.5's centering takes the lower half of an odd difference, and the space its overflow forces takes `adjustment.remainder`.** A reading 1665 units wide on a 1000-unit base character opens 333 units before that base character and 332 after — the remainder answer's own order — while the reading itself starts 332 back from it rather than 333.
One is a center and the other is two adjustment sites, and they round differently on purpose.

**§F.3's total is the least total the compound fits at.** The answer is the smallest value at which every ruby character has somewhere to go — a ruby character's em into the base character beside it, and §3.3.8's own allowance outside the compound — which the engine finds by bisection rather than by evaluating the formula forwards.

**The total is assigned to the base characters first and halved onto their boundaries second, and each step rounds under `adjustment.remainder`.** The steps are taken in the order §F.3 states them and are not collapsed into one division over the boundaries.
Step one weights each qualifying base character by the length its ruby run has when set solid, and hands the units that do not divide to the leading or the trailing characters by the remainder answer's own order; step two halves each assignment and gives the odd unit to that base character's leading or trailing boundary by the same answer.
Whether the result differs from a direct division over the boundaries, and where, is not settled by which assignments are odd, and depends on the rule that division rounds by.
Against `directGaps` the result can agree where an assignment is odd (`twoStep_eq_direct_with_odd`, and `twoStep_eq_direct_single` over every compound of one base character) and differ at a boundary beside an even assignment (`twoStep_differs_beside_even`).
Against a division by the largest remainders it can agree where `directGaps` differs (`twoStep_eq_largestRemainder_beside_even`), and differ at a boundary between two even assignments where `directGaps` agrees (`twoStep_differs_largestRemainder_beside_even`).

§F.3's own two special cases stand above both steps: a compound at the line head whose first base character is aligned with its reading takes that character's whole assignment *after* it, and one at the line end takes it *before*, rather than half on each side.

**A base character at both line edges takes neither special case, and halves its assignment.** Where a compound's only base character starts its line and ends it, the second step applies to it as it does away from both edges: half of its assignment before it and half after, with the odd unit on the side `adjustment.remainder` names.

## Why

**§3.3.6 with no adjacent base character is not a degenerate case of §3.3.6; it is §3.3.5.** A method stated over a set of inter-character boundaries has nothing to distribute when the set is empty, and reading it as "distribute nothing, then apply the end gaps" would give the two methods the same answer — which is what makes the alternative reading detectable: under it, `ruby.group_distribution` would select at a run of one and produce two identical layouts,
which is a policy question that answers nothing.
§3.3.5 is the section that already governs a reading against its own base character, and a run of one is exactly that shape.

**The outer units are not the same quantity as the overhang, because the ratio placed them.** §3.3.6's ratio is a *distribution*: it says how a known surplus is divided among a known set of sites, and its first and last sites are inside the run's own extent.
§3.3.8's permission is about a surplus that has nowhere to go inside the run at all.
Spending a distributed unit as an overhang would take a quantity the ratio assigned to a site and place it somewhere the ratio does not reach, and would make `1 : 2 : … : 2 : 1` a ratio over a set whose membership depends on what happens to stand beside the compound.
The mono case is the opposite because §3.3.5 assigns nothing: what a mono run has is surplus, and surplus is what §3.3.8 is about.

**Two roundings, because they are two different quantities.** A center is a geometric fact about one object against one other, and a center that consulted a paragraph-level style setting would make the same reading sit in two places depending on an answer that has nothing to do with it.
The space an overflow forces is an *adjustment site*: it is space added to the line, of the kind `adjustment.remainder` exists to order.
Giving the two the same rule would either make centering style-dependent or make an adjustment site ignore the setting that governs every other adjustment site — and the first of those is the one an engine notices, because §3.3.5's centering is asked of every mono ruby on every line.

**"The least total it fits at" is the only forward reading of §F.3.** The formula's terms are functions of the layout, so the equation is a fixed point rather than an evaluation order, and a fixed point is what bisection finds.
Taking the *least* such total is what §F.2's own subject — how far a reading may reach into the base characters beside it —
already implies: a larger total would push base characters apart further than any ruby character needed.
At a ruby em that divides the base character exactly, the least total and a forward reading of the formula are the same number, which is why half the suite's own §F cases cannot tell them apart, and why the `ruby` census sets some of its readings at two fifths of the base character's em instead of at §3.3.3's half.

**Two steps are two steps, and the section wrote them in an order.** §F.3 could have said that the total is divided over the boundaries the compound opens, and instead it names an intermediate quantity — "the assigned space", per base character — and then spends it.
That intermediate is what the section's own line-head and line-end cases are stated about: they say what happens to *the assigned space* of one base character when the compound meets an edge, which is a sentence that has no subject unless the assignment exists as a step of its own.
Collapsing the two divisions would make those cases unstatable, and the one division can open the boundaries otherwise than the two steps do: at a line edge where every assignment is even (`twoStep_ne_direct_at_edge`), and away from the edges at a boundary beside an even assignment, or between two, depending on the rule it rounds by (`twoStep_differs_beside_even`, `twoStep_differs_largestRemainder_beside_even`).
It does not differ at every compound where an assignment is odd, as `twoStep_eq_direct_single` and `twoStep_eq_direct_with_odd` show, so what collapsing the steps changes is not tied to the character an odd unit was assigned to.

Both steps take `adjustment.remainder` for the same reason §3.3.5's overflow does: they are adjustment sites, opened on a line, of exactly the kind that answer already orders.
Using it twice is not two roundings of one quantity — the first orders base characters against each other, the second orders one character's two boundaries — and a site that ignored the answer at the second step would report a compound whose two halves fell in an order nothing in the policy space explains.

**Two special cases that cannot both hold leave the step they stand above.** Each case exists so that a compound at an edge of the line keeps its base character and its reading aligned at that edge.
A base character whose reading is longer cannot be aligned with it at both ends, so neither case can be applied at a base character that is at both edges without undoing what the other is for, and nothing in §F.3 ranks the line head above the line end or the line end above the line head.
Halving is what §F.3's second step does wherever no special case applies.
It also splits the assignment as the reading above splits the space a mono reading's overflow forces open, and a compound of one base character has a mono reading's shape: evenly, with the odd unit on the side `adjustment.remainder` names.

## What would change it

A revision of §3.3.6 that states what its methods do for a run of one settles the first reading.
A revision that says whether the ratio's outer units may be spent outside the run settles the second.
A statement of the rounding in §3.3.5, or a note attaching `adjustment.remainder` to the centering as well as to the adjustment sites, settles the third; the concrete evidence would be a conformance case at an odd difference carrying both roundings as `disagreements`.

For §F.3, a revision that states the total as a fixed point — or that states an evaluation order for the three terms — settles the fourth.
Until then, any engine that reads the formula forwards will agree with this one at every ruby em that tiles the base characters and disagree at every one that does not, which is a difference a conformance case at a two-fifths em would make visible in a single line.

For the fifth, a remainder rule in §F.3 — for the assignment, for the halving, or for both — settles it, and a sentence saying whether the two steps may be composed settles the rest of it.
The two ways spend the same total, so where they differ they differ at two boundaries at least, and in every compound away from the line edges that `proofs/lean/Jlreq/Ruby.lean` exhibits, by one 1/720-em unit at each — invisible in every built-in case, and visible in the `ruby` census at the same ruby ems that make the fourth reading observable: the ones that do not tile the base characters.

For the sixth, a sentence in §F.3 saying which of its two special cases holds at a base character that is at both line edges settles it.
