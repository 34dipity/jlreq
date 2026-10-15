# Reading: what `adjustment.preference` weighs, and which arrangement a tie goes to

- Applies to: `style::AdjustmentPreference`, `pipeline::cost::line_badness`
- Standing: `Unstated`
- JLReq: §3.8.2, §3.1.12, §C.3 (silence)

## The silence

JLReq states no paragraph-level objective.
One relation among the costs of a line is nonetheless normative, and every reading below holds it fixed.
§3.8.2:

> Normally line adjustment by inter-character spacing reduction is preferred.
> Only when there is no spacing that can be reduced is line adjustment by inter-character spacing expansion applied.

§3.1.12's worked example applies exactly that to a choice between two candidate breaks: an opening bracket at the line end is ideally avoided by reclaiming a full em so the next line's own first character moves up (追い込み, pull-up), and only because that reduction is impossible is the bracket pushed down and the line expanded instead (追い出し, push-down).
Reduction is preferred over expansion, absolutely, with no condition either sentence attaches to it.

Where the specification is silent is how much expansion weighs against everything else a paragraph can trade it for: against the last line, whose end §3.8.1 lets fall short, and against a break the caller declared discretionary or a short last line §3.5.4 asks to avoid.
Of two paragraphs — one that opens up its justified lines a little more and leaves a longer last line, one that keeps them tighter and leaves the last line shorter — JLReq does not say which is better.
The nearest thing it offers is §C.3's closing paragraph:

> the very strict rule is for the best appearance at the line head, while the strict rule is best to avoid inter-character spacing adjustment

which is guidance on choosing one of §C.3's own four kinsoku strictness *levels*, not a rule for ranking two already-composed candidate paragraphs against one another.

## The reading

`Question::ADJUSTMENT_PREFERENCE` (`adjustment.preference`, rule address §C.3) publishes two answers, and they differ in one number: the weight [line-break-cost](line-break-cost.md) puts on the square of a non-last line's shortfall, where the last line's square counts once.

- **`least-adjustment`** — `Policy::JLREQ`'s own default value: a non-last line's square counts 100 times.
  It minimizes the paragraph's total expansion, measured as the sum of squares with the last line at a hundredth.
  §3.8.1 fixes the direction of that trade — a line that must be flush weighs more than one that need not be — and states no rate: the hundredth is jlreq's own constant.
- **`even-texture`**: a non-last line's square counts 200 times.
  The lines that are set flush — the paragraph's texture — are kept tighter at the expense of the last line, whose end may fall short, and at the expense of the charges: under it a discretionary break or a widow costs half as much, measured in the looseness of a justified line.

Both answers keep §3.8.2's relation, because under either a line that reaches the measure by reduction costs nothing and a line that has to be opened up costs the square of what it lacks.
Both keep [line-break-cost](line-break-cost.md)'s ordering of an overrun before everything else, because the weight applies to a shortfall and an overrun is compared first.
Every answer carries `Standing::Unstated`, because the weighting is jlreq's own construction over a silence and not the specification's.

`docs/decisions/README.md`'s own rule is that the conformance suite carries every reading here with *all* of its readings, not only the one this project takes.
That rule is met: `3.8.2/adjustment-preference/least-adjustment` and `3.8.2/adjustment-preference/even-texture` publish both answers, and the two compose visibly differently.

This paragraph replaced two earlier ones, and what they said is worth keeping because the correction is the interesting part.
The first said no case set `adjustment.preference` and stated that as a requirement not yet met.
The second said the reason was now measured — that a generated sweep of candidate paragraphs had found no input at which the two answers compose differently — and offered that as a statement about the search rather than a proof.

The search was wrong, and wrong in a way no wider sweep would have fixed.
Doubling **every** non-last square scales two arrangements equally, so the two answers can order them differently only across a term the doubling does not scale — a discretionary break, a widow, the last line's own square.
An input has to be engineered against that arithmetic.
The published pair is three clusters of 11,900, 1 and 500 at 1,000 to the em on a measure of 12,000.
Counted in parts, 720 to the em, breaking after the first cluster leaves a non-last line 72 parts short and a last line 8,279 short; breaking after the second leaves 71 and 8,280.
The non-last squares differ by 143 and the last lines' by 16,559, and a hundred times 143 is less than 16,559 while two hundred times it is more, so `least-adjustment` breaks after the first cluster and `even-texture` after the second.
(Before [line-break-cost](line-break-cost.md) measured a shortfall in the em, the same pair was costed in the caller's unit, where the two differences were 199 and 230; this page said 201 and 220.)
Writing the pair immediately found that the Racket engine had never read the question at all.

## The tie, and which arrangement wins it

Two arrangements can cost exactly the same, and JLReq says nothing about which to take.
**The one whose last line begins earliest wins**; among those, the one whose second-to-last line begins earliest, and so on back to the head.
A paragraph whose one-line arrangement is among the cheapest is one line, because no last line begins earlier than the head of the paragraph.

[line-break-cost](line-break-cost.md) states the rule as the triple the search compares at each candidate — the overrun, the rest of the cost, and the start's candidate number — so that it does not depend on the order in which an implementation tries the starts.
The Rust search tries them from the nearest downward and keeps a start only for a strictly smaller triple; the OCaml engine tries them upward and keeps a start only for a strictly smaller cost.
Both keep the earliest start among those that reach a candidate at its least cost.
The rule about whole arrangements above is what that search comes to wherever no sum reaches the page's ceiling; where one does, the search's own comparison is the definition, and the page says why.

This was not free.
Two of the three engines searched backward over nodes and stated that rule; the third searched forward over suffixes and stated "the earliest first break among equals", which is a *different* rule — the two agree on which arrangements are optimal and disagree about which optimum to return.
Nothing saw it for as long as the census composed only under `jlreq-2020`, because no tie arose there.
Under `spacing.line_head_opening_bracket = pattern-2` a closing bracket followed by an opening one on a measure of one em is an exact tie — one line holding both, or two lines each filling the measure — and the third engine took the two.
Its search is now the same shape as the other two, which is the only way a tie rule can be the same rule.

## Why

Publishing two named answers, rather than picking one silently inside the cost function, is the same choice `docs/decisions/README.md` states for every reading in this directory: a library that quietly filled the silence would publish invention as requirement.

Two answers rather than one is what the silence leaves room for once §3.8.2's own relation is held fixed.
What remains free is a single exchange rate — how much a justified line's looseness weighs against the ragged last line and against the charges — and the two answers are named for what each visibly minimizes.
§3.8.1 says which way that rate points, a flush line weighing more than a line that need not be flush, and not how far.
`least-adjustment` takes jlreq's own constant for it, a flush line's square at a hundred times the last line's, and minimizes the adjustment the paragraph makes in total.
`even-texture` doubles it, so that the lines a reader sees set to the measure are opened up as little as possible, and a shorter last line, a discretionary break or a widow is accepted sooner to keep them even.
Neither answer can reorder reduction and expansion, and neither can buy an overrun, so nothing either answer decides touches what §3.8.1 and §3.8.2 already decided.

## What would change it

`Question::ADJUSTMENT_PREFERENCE` already exists, with both choices published and `least-adjustment` as `Policy::JLREQ`'s own default, so this is not a placeholder waiting on a policy question to be added.
What would change the reading is a revision of JLReq that states a paragraph-level objective, or that says how a justified line's looseness weighs against the last line — the specification deciding what it leaves open today.

Evidence that publishers or other implementations systematically weigh them differently would not change the reading on its own — it would be recorded as a `disagreements` entry on one of the two cases, which is what that field is for.
