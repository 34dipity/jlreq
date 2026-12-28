<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Reading: what the line-break search minimizes, in what unit, and which arrangement it takes among equals

- Applies to: `pipeline::cost` (every operation and constant of a line's cost), `arith` (the bounded sums and products the cost is made of), `pipeline::placement::widow_penalty`, `pipeline::special::warichu_break_penalty`, `pipeline::special::formula_break_penalty`, `Composer::search`, `Composer::buy_off_a_widow`, `pipeline::search::search_candidate_precedes`, `pipeline::search::fast_minimum_width` and `pipeline::search::search_lower_bound_exceeds` in [`crates/jlreq-core/src/`](../../crates/jlreq-core/src/), `jlreq_core::trace::SearchCost`, and the same round of [`engines/ocaml/lib/pipeline.ml`](../../engines/ocaml/lib/pipeline.ml), [`engines/racket/cost.rkt`](../../engines/racket/cost.rkt) and [`engines/racket/compose.rkt`](../../engines/racket/compose.rkt)
- Standing: `Unstated`
- JLReq: §3.8.1, §3.8.2 (silence); §2.4.2 for the unit a line's miss is measured in; the charges read §3.4.3, §3.5.4 and §3.7.4; the pruning floor reads the line heads [nothing-before-the-line-head](nothing-before-the-line-head.md) states

## The silence

§3.8.1 says what a line is and what must happen to it, and stops short of the question a line breaker has to answer:

> Within a paragraph, lines are created by separating character sequences at places where line breaking is not prohibited.

Table 2 and §C.3 say which places those are.
§3.8.1 goes on to say that every line but the last is set flush at both ends and the last at its head only:

> Except for the end of the last line of a paragraph, it is necessary to set the head and end of each line at predicable, aligned positions.
> For the last line of the paragraph, it is still necessary to set the head at the aligned position, however the line end need not aligned to the other alignment position.

Its Japanese text is plainer about what that asks of a line: 段落末尾の1行の行長に満たない行以外の行は，指定された行長にし — every line but a short last one is made the specified line length.
Its Note adds that even the last line is brought back to the line length by reduction when it is "a little bit longer than the line length".
§3.8.2 prefers reduction to expansion ([adjustment-preference](adjustment-preference.md) records that relation and holds it fixed).

Nothing in JLReq says which of the arrangements those sentences permit is to be taken: how bad a loose line is, how a loose line weighs against one that runs past the measure, what a discretionary break or an unevenly cut warichu costs, how the lines of one arrangement add up, or which of two equally good arrangements wins.
Nor does it say in what unit a line's miss is counted, although §2.4.2 says in what unit the measure itself is designed:

> Line length should be multiples of the character size (see Figure 33).

(1行の行長は，文字サイズの整数倍に設定する.)
The same section adds that "all line lengths except that of the last line of the paragraph should, in principle, be the same".

[adjustment-preference](adjustment-preference.md) publishes the one policy question this silence carries.
This page publishes the rest, and publishes it as integer arithmetic.
Two implementations that order every case in the suite the same way can still choose differently on an input the suite never tried, and the only statement of the objective that cannot drift from the code is the arithmetic the code does.
It is written to be implemented from: an implementation that follows it and never reads the Rust source chooses the same lines, at every magnitude a request can state.

## The reading

### What is searched

A paragraph's **candidates** are numbered from 0 in increasing byte offset:

- candidate 0 is the head of the paragraph, offset 0;
- then every break opportunity of the validated paragraph — the caller's own, plus one at each tab sign of the line the caller stated no break at ([tab-line-correspondence](tab-line-correspondence.md)) — except one that falls strictly inside a furiwake;
- the last candidate, numbered *N*, is always the end of the text, and it is always **mandatory**, whatever kind the caller gave it.

An **arrangement** is an increasing sequence of candidates from 0 to *N*, and each consecutive pair (*s*, *e*) of it is one line, holding the clusters between the two offsets.
An arrangement is **admissible** when every candidate in it other than 0 may end a line — it is mandatory, or Table 2 and §C.3 permit a break there at the style's kinsoku level (`break_is_legal`) — and no line spans a mandatory candidate: for a line (*s*, *e*) there is no mandatory candidate strictly between *s* and *e*.
The arrangement that breaks at every mandatory candidate and nowhere else is always admissible, so there is always an answer.

The arrangement composed is the one **the search** below reads back from *N*.
Wherever no sum the search forms reaches the ceiling, that is the admissible arrangement of least **cost**, and among arrangements of least cost the one the tie rule names; where a sum reaches the ceiling, the search's own comparison decides, as *The search, and the tie* states.
There is no tolerance: no line is excluded for being too loose or too tight, and every line of every admissible arrangement is weighed.
This replaces [tolerance-exhaustion](tolerance-exhaustion.md), which answered for an earlier composer's threshold and now applies to nothing.

### The width a line is costed at

A line's cost reads its geometry through one width, *W*, compared with *M*, the paragraph's `line_extent`.
*W* is the width the line has once the reduction it can make is spent, before anything is expanded, and it is found in three steps.
What each step adds up is composition's own, specified by JLReq and by the other readings here; what this reading fixes is how they combine.

1. **The natural width** (`measure_line`): the line-head indent — the paragraph's first-line indent on the first line only, and half an em more or less for the first visible opening bracket as [line-head-opening-bracket](line-head-opening-bracket.md) states, never below zero ([nothing-before-the-line-head](nothing-before-the-line-head.md)) — plus any separation a ruby at the head needs, plus each cluster's advance on the line with the Table 1 space after it, where the last cluster takes its line-end space instead, a Western word space at the line head or the line end sets nothing, and neither does the one em a sentence-final mark carries at the line head; each tab sign of the line is resolved to its stop.
   A line that keeps a tab sign with no stop left **cannot be measured**.
2. **Reduction** (`width_after_available_reduction`): where the natural width exceeds *M*, the line gives back the lesser of the excess and its capacity — the sum of what every reduction site on the line can give, all of §3.8.3's stages at once and the line-end site included, and nothing at the boundary after a line-head cluster that sets nothing ([nothing-before-the-line-head](nothing-before-the-line-head.md)).
   A site keeps [the part of its space that a reading stands over](ruby-overhang-permission.md).
3. **Hanging**: where the width is still greater than *M*, `adjustment.hanging_punctuation` is `hanging`, and the line's last cluster is a full stop or a comma (cl-06, cl-07), the lesser of the remaining excess and that cluster's body advance hangs, and is subtracted.

Expansion never enters *W*.
A line short of the measure is charged its whole shortfall whatever its alignment will later do with it, and the paragraph's alignment takes no part in the cost at all.

*W* is an exact integer in the paragraph's own length unit, the unit its `line_extent` and its cluster advances are stated in.
Within the default composition limits — 65,536 clusters, each adding an advance and a space below 2^31 — no width reaches 2^49, so an implementation whose integers hold 63 bits computes every width exactly.
The search reads *W* whole, and so does `layout.overfull`; only the extent a layout reports for the line is clamped to the `i32` range ([integer-contract-edges](integer-contract-edges.md)).

The only thing about a line's position that its width reads is whether it is the paragraph's first line, and the first line is the one that starts at candidate 0.
A line's cost is therefore a function of its two candidates alone, and the search is an ordinary shortest path over the candidates.

### The ruler: the paragraph's em

A line's shortfall is measured against the paragraph's em, *E*: the inline extent of the paragraph's own character size — `size.inline` in the protocol, `ShapedText::size().inline()` in the core, and in the facade the font size in its 26.6 fixed point, so 1,024 at 16 px.
A cluster or construct set at another size — a warichu, a ruby's annotation, a smaller parenthetical, a cluster the caller gave a size of its own — does not change *E*.
*E* is at least 1 and at most 2^31 − 1, as every size is.

### The cost of one line

A line's cost is a **pair** of non-negative integers, (*v*, *r*): how far it runs past the measure, and everything else.

Let *C* be **the ceiling**, 2^62 − 1 = 4,611,686,018,427,387,903.

**The overrun** *v* is counted in the paragraph's own unit, exactly, and is not scaled:

```text
W ≤ M                        →  v = 0
W > M                        →  v = min(W − M, C)
the line cannot be measured  →  v = C
```

**The shortfall** *s* is counted in **parts**, 720 to *E*, rounded to the nearest part with a half rounded up, and a shortfall of more than a thousand ems counts as a thousand ems:

```text
W ≥ M                        →  s = 0
W < M                        →  m = min(M − W, 1,000 × E)
                                s = ⌊(1,440 × m + E) / (2 × E)⌋
the line cannot be measured  →  s = 0
```

The floor is of a non-negative quotient, so floor and truncation agree; *s* is at most 720,000.
A line that cannot be measured has no *W* to fall short with: its shortfall is zero, its *v* is the ceiling already, and its *r* is its charges.

**The badness** *b* weighs the square of the shortfall by where the line stands.
Write *last* for "*e* is the final candidate *N*":

```text
last                                →  b = s²
not last, least-adjustment          →  b = 100 × s²
not last, even-texture              →  b = 200 × s²
```

A line that fits exactly has a badness of zero under every branch, and so do a line past the measure and a line that cannot be measured, whose shortfall is zero: what such a line costs is its *v* and its charges.
`least-adjustment` and `even-texture` are the two answers of `adjustment.preference`, and the weight of a non-last line is the whole of the difference between them.

**The charges** are each zero unless their condition holds:

- **Discretionary**: 5,184,000 when *e* is a break the caller declared discretionary.
- **Warichu**: for each warichu whose byte range strictly contains *e*'s offset, 51,840,000 × |*b* − *a*|, where *b* is the number of the warichu's clusters before the break and *a* the number after it.
  A break inside nested warichu pays once for each of them.
- **Formula**: when *e*'s offset lies strictly inside a formula construct that spans the whole of the paragraph's source — §3.7.4's independent formula line — the charge is decided by the character immediately after the break, asked in this order: 0 if it is a math symbol (cl-17), 5,184,000,000 if it is a math operator (cl-18), and 10,368,000,000 otherwise.
  A formula that does not span the whole paragraph charges nothing.
  The character after the break is **the cluster that begins at *e*'s offset**, as a character is a cluster in [widow-threshold](widow-threshold.md), and never a scalar value read out of the source there.
  That cluster is a math symbol when its source text is exactly one scalar value and Appendix A lists that scalar in cl-17, and a math operator when it lists it in cl-18.
  The scalar is looked up as classification looks up a key ([ADR 0008](../adr/0008-classification-is-a-function-of-an-occurrence.md)): as it stands where Appendix A lists it under any class, and otherwise through its Wide or Narrow compatibility decomposition, so U+FF1D FULLWIDTH EQUALS SIGN, which Appendix A lists nowhere, is the cl-17 U+003D, and no other folding applies.
  A cluster of two or more scalar values is neither, whatever its first scalar is: Appendix A lists no sequence in cl-17 or cl-18, so keying the cluster's whole text answers the same.
  `=` followed by U+0338 COMBINING LONG SOLIDUS OVERLAY, given as one cluster, is charged 10,368,000,000 as a break before neither class, although its first scalar is the cl-17 `=` (`3.7.4/display-formula-break-before-a-two-scalar-cluster`).
  This is the same test that decides whether §3.7.4 sets the cluster one em wide and spaces it as a math symbol, so the Note ranks a break before a cluster by what the cluster is set as.
- **Widow**: only in the second of the two searches below, and only on the last line: 51,840,000,000 × max(0, *k* − *n*), where *k* is the paragraph's minimum and *n* the number of the paragraph's clusters on the line.

The first three are charges on the break at *e*, and the final candidate is the end of the text, which is mandatory whatever kind the caller gave it and which no construct contains strictly, so the last line pays none of them; the widow charge is the only one it can pay.
*r* is the badness plus the four charges, each addition bounded by the ceiling as every sum below is.

Each charge is what a non-last line under `least-adjustment` costs when it is short by a stated amount, and that is how each was chosen:

| Constant | Value | A non-last `least-adjustment` line short by |
| --- | ---: | --- |
| Parts of the em a shortfall is counted in | 720 | |
| Largest shortfall counted | 1,000 ems | |
| Weight of a non-last line's square | 100, or 200 under `even-texture` | |
| Weight of the last line's square | 1 | |
| Discretionary break | 5,184,000 | √0.1 em, about 0.316 em |
| Warichu imbalance, per cluster | 51,840,000 | 1 em |
| Formula break before a math operator | 5,184,000,000 | 10 ems |
| Formula break before neither class | 10,368,000,000 | √200 ems, about 14.1 |
| Widow shortfall, per cluster | 51,840,000,000 | √1,000 ems, about 31.6 |
| The ceiling *C* | 4,611,686,018,427,387,903 | |

### How an arrangement adds up, and how two compare

An arrangement's cost is the pair (*V*, *R*): *V* the sum of its lines' *v*, and *R* the sum of their *r*.
Every sum and every product in this page is **bounded by the ceiling**: *x* ⊕ *y* = min(*x* + *y*, *C*), and *x* ⊗ *y* = min(*x* × *y*, *C*).
Every term is non-negative, so a component of a sum is min(exact total, *C*) whatever order its terms are added in.

Two costs compare **by *V* first, and by *R* only where the *V* are equal.** No value of *R* makes up for a larger *V*: an arrangement that runs past the measure by one unit less wins however loose its lines are, however many of them there are, and whatever it is charged.

### Integers, exactly

Every quantity above is exact in a signed 63-bit integer, so OCaml's `int`, Rust's `u64` and `i64` and Racket's exact integers compute the same numbers:

- 1,440 × *m* + *E* is at most 1,440 × 1,000 × (2^31 − 1) + 2^31, below 2^52, and 2 × *E* is below 2^32;
- *s*² is at most 518,400,000,000, and the weighted badness at most 103,680,000,000,000, below 2^47;
- the discretionary and formula charges are constants below 2^34, and the widow charge is at most 65,535 × 51,840,000,000 = 3,397,334,400,000,000, below 2^52, because a widow minimum is at most 65,535;
- the warichu charge, the overrun and every sum are bounded by *C* by definition.

An implementation whose native addition or multiplication can overflow tests before it operates: *x* ⊕ *y* is *C* when *x* > *C* − *y*, and *x* ⊗ *y* is *C* when *y* ≠ 0 and *x* > ⌊*C* / *y*⌋.
An implementation with unbounded integers applies the min.

Whether a candidate is **reached** is not a cost.
A candidate is reached when some admissible line ends at it from a reached start; candidate 0 is reached, and a candidate that may not end a line is never reached.
No sum, whatever its size, stands for "unreached": a cost whose components stopped at *C* is a reached candidate's cost, compared like any other.
The final candidate is always reached, because the arrangement of the mandatory candidates alone is admissible, so there is no fallback for the search to take.

### The search, and the tie

The search takes the candidates in increasing order and keeps, for each reached candidate *e*, a **kept cost** *K*(*e*) = (*V*(*e*), *R*(*e*)) and one **predecessor**.
Candidate 0 is reached, with *K*(0) = (0, 0) and no predecessor.
For every other candidate *e* that may end a line, the **contenders** are every reached *s* below *e* with no mandatory candidate strictly between the two; *e* is reached when it has a contender, and then its predecessor is the contender *s* that minimizes the triple

> (*V*(*s*) ⊕ *v*(*s*, *e*), *R*(*s*) ⊕ *r*(*s*, *e*), *s*)

lexicographically — the overrun first, then the rest, then the start's candidate number, the smaller winning in each — and *K*(*e*) is that triple's first two components.
The composed arrangement is read back from *N*: the last line starts at *N*'s predecessor, the line before it at that candidate's predecessor, and so on back to candidate 0.
**This search is the definition of the answer.** An implementation composes the lines it reads back, however it computes them.

Because no two contenders for one *e* share a start, the choice does not depend on the order the starts are tried in.
The Rust search tries them from *e* − 1 downward and replaces the kept triple only with a strictly smaller one (`search_candidate_precedes`); an engine that tries them upward and replaces the kept cost only with a strictly smaller cost keeps the same start.

**Wherever no sum reaches the ceiling, the search's answer is a statement about whole arrangements.** Every ⊕ is then ordinary addition, an arrangement's cost is the sum of its lines' costs, and a prefix of an arrangement of least cost is a prefix of least cost to its own last candidate.
The search then composes the admissible arrangement of least cost, and among admissible arrangements of equal cost it follows **the tie rule**: the one whose last line starts at the earliest candidate wins; among those, the one whose second-to-last line starts earliest; and so on back to the head.
That rule is about where lines start, not about how many there are, although it does mean that a paragraph whose one-line arrangement is among the cheapest is set on one line: no last line starts earlier than candidate 0.

**Where a sum reaches the ceiling, the two statements part, and the search is the one that holds.** ⊕ stops cancelling at *C*: two prefixes that reach one candidate at different costs can each continue to the same total *C*, so a comparison of whole arrangements would see them as equal and pass the choice to the tie rule, where the search has already kept the cheaper prefix at that candidate.
Schematically, with small numbers standing for a paragraph's own: take a candidate *a* reached at *K*(*a*) = (0, *C* − 10), two candidates *b* < *c* after it with *c* mandatory, and lines *a* → *b*, *b* → *c*, *a* → *c* and *c* → *N* whose *v* are 0 and whose *r* are 1, 1, 5 and 100.
The search reaches *c* at (0, *C* − 8) through *b* rather than at (0, *C* − 5) from *a*, and sets *a* | *b* | *c* | *N*; every arrangement through *a* totals (0, *C*), and the tie rule among whole arrangements would take *a* | *c* | *N* for its earlier second-to-last start.
Such a paragraph is within the default limits: under `even-texture`, with an em of 1 on a measure of 2,000, a line of one one-unit cluster costs 103,680,000,000,000, and some 44,500 of them between mandatory breaks bring *R* to the ceiling.
An implementation that enumerates arrangements and compares their totals departs from this page there.

### The widow, in two searches

A paragraph that states no minimum is searched once.
A paragraph that states a minimum of *k* clusters is searched once with the widow charge at zero everywhere, and if the last line of that arrangement holds at least *k* clusters, it stands.
Otherwise the paragraph is searched a second time with the widow charge in force.
The second arrangement is taken only when it has **the same number of lines** as the first and its last line holds at least *k* clusters; in every other case the first arrangement stands, and `layout.widow` reports it.
[one-geometry-and-the-widow](one-geometry-and-the-widow.md) argues the two searches, and [widow-threshold](widow-threshold.md) the proportional shape of the charge.
The charge is in *R*, so the second search never takes an arrangement that runs further past the measure than the first did.

### Pruning is not part of the reading

The reading is the search run in full: for every candidate, every contender is weighed.
An implementation may skip a contender it can prove would not be kept — one whose triple is certain to be greater than the triple kept for the same candidate — and may skip no other; the predecessor it keeps for every candidate must be the one the full search keeps, ties included, and so must the lines it reads back.
An implementation that weighs every contender needs nothing from the rest of this section.

A tate-chu-yoko run can fit two clusters into one em.
A tab can advance less than its measured width.
The Rust search uses the bound only for paragraphs without constructs or line tabs.

For a start *c* and an end *e*, compute the lower bound *F* as a sum over the clusters in the line.
Exclude the last cluster from the sum.
A Western word space in class cl-26 contributes zero wherever it occurs.
A [sentence space](sentence-final-one-em-realization.md) can disappear at a line head.
Count its one em as zero in the bound.

For each remaining cluster, let *a* be its own advance after the [frame trim](../adr/0017-normalized-line-geometry.md).
Classes cl-01, cl-02, cl-05, cl-06 and cl-07 can use a full-em frame.
Trimming the frame leaves the smaller of the given advance and half an em.
Let *n* be its natural advance including the space after it, as stored after clamping.
Let *r* be the total reduction available at the boundary after the cluster.
Add the smaller of *a* and *n* − *r* to the sum.

Use zero for the whole paragraph if a step has a negative advance or reduction or if *r* exceeds *n*.
Use zero also if a natural prefix exceeds `i64::MAX - 3 * i32::MAX`.
The reserve leaves room for the last body, the last space, and the indent.
The optional sentence space only adds width when the result fits the line measure.
The two other prefix sums fit because neither the reduction nor the contribution exceeds *n*.

The line head may omit a cluster and its boundary together.
Omission removes both *n* and *r* at a step that already contributes zero.
The indent stays [nonnegative](nothing-before-the-line-head.md).
At the line end, reduction can remove at most the space set there.
Hanging can give back at most the body of the last mark.
A terminal Western word space contributes neither amount.
The reduced width *W* covers the sum.
Moving *c* earlier keeps the existing contributions and can add only nonnegative amounts.

An example outside the [integer contract](integer-contract-edges.md) explains why the bound uses the stored advance.
Consider `日A` at 1,000 units per em under Table 3, with an advance of `i32::MAX` for `日` and zero for `A`.
Clamping leaves no room for the 250 units of space, but the reduction index still offers 125 units.
Counting the full body could exclude a winning start.
The search counts at most `i32::MAX - 125` for the step.

The Rust search applies the bound after weighing a start at a fixed end.
In a paragraph with no constructs and no tab sign of the line, after weighing a start *s* for an end *e* it takes *F* = F(*s*, *e*), which is a floor of the line from *s* and, because F(*c*, *e*) ≥ F(*s*, *e*) for every *c* below *s*, of every line from a start below it.
If *F* > *M* and min(*F* − *M*, *C*) is **strictly greater** than *V*(*e*), the overrun of *K*(*e*) as kept so far, it tries no start below *s* (`search_lower_bound_exceeds`).
The argument that nothing it skips could have been kept has three parts: every line from a start below *s* is at least *F* wide, by the floor above; a line's *v* never falls as its width grows; and every *V*(*s*) and every *r* is non-negative, so the cost through a start below *s* is at least (min(*F* − *M*, *C*), 0), whose overrun is greater than the kept one.
The comparison has to be strict, because a start below *s* whose overrun equals the kept one could still be kept on the rest, or tie on it and be kept for its smaller candidate number.
`pipeline::tests::search::the_pruned_search_keeps_what_the_exhaustive_search_keeps` holds the pruned search to one that weighs every contender, candidate by candidate, over six thousand generated paragraphs built to meet the line heads that once fell below the floor, `no_line_is_narrower_than_the_floor_the_search_prunes_on` holds every span of those line heads to the floor directly, and `indexed_search_matches_the_quadratic_oracle_across_profiles_and_directions` compares the search with a quadratic oracle.

For a time the floor was not F alone.
Two line heads set a line narrower than F — a first line whose opening bracket `pattern-3` pulled before its origin under a first-line indent below half the bracket's em, and, under Table 3, a line opening at a Western word space whose reduction gave back the half em before an opening bracket or the quarter em before a middle dot that the line never set — and this page counted an allowance for each, which the Rust search held per candidate.
[nothing-before-the-line-head](nothing-before-the-line-head.md) found both to be a character set before its line's origin and withdrew them, and every allowance became zero.
The one em a sentence-final mark carries had been counted at its own advance although a line opening at it sets nothing, so the floor was not a floor there either; it counts zero now, as the word space does.
The paragraph `「亜以宇` at 1,000 to the em under `pattern-3` with no first-line indent — `「` on the proportional frame with an advance of 100, then clusters of 100, 1,100 and 100, on a measure of 1,000, with an allowed break after the second and the third cluster — is the one that exposed the first: set with its bracket at −500 it was 900 wide on one line, and the Rust search, pruning on F alone, had set it on two.
With its bracket at the origin it is 1,400 wide and is set `「亜` | `以` | `宇`, the second line past the measure by the 100 that `以` alone is, by the pruned and the full search alike.

Pruning is visible in two places, and neither is a line.
The trace's `search.bound-stop` event (`Categories::SEARCH_CANDIDATES`) says where the search stopped extending, and the work charged against `CompositionLimits::max_search_transitions` counts only the pairs actually weighed.
A search that does not prune composes the same lines, spends more of that budget doing it, and so can refuse with `compose.transition-limit` a paragraph this one composes.
The budget is a resource bound on an implementation and not part of this reading.

### What the numbers imply

**Reduction is free and expansion is paid.** A line that reaches the measure by reduction costs nothing, and a line that has to be opened up costs the square of what it lacks, so §3.8.2's preference falls out of the function rather than standing beside it as a second rule.

**No looseness buys an overrun, at any magnitude.** Two ideographs of 6,000 and 4,010 on a measure of 10,000 with a break between them are set on two lines, the first short by four ems, rather than on one line ten units past the measure (`3.8.1/line-break-cost/a-loose-line-is-taken-over-an-overrun`).
Four ideographs of 1,000,000,001 on a measure of 2,000,000,000 are set on four lines, each short by a million ems, rather than on two lines each two units past it (`3.8.1/line-break-cost/no-looseness-buys-an-overrun`).
No threshold stands between the two: the ordering holds for every shortfall and every number of lines.

**Among arrangements that must run past the measure, the one that runs least far wins, however far that is.** The overrun is counted in full, so a cluster wider than the measure takes a line of its own and no line takes a second cluster past the measure: three ideographs of 2,147,483,647 on a measure of 1,000 are set one to a line (`3.8.1/line-break-cost/an-overrun-counts-in-full`), each line reporting its whole width.

**A widow is never bought with an overrun.** Clusters of 500, 1,500 and 600 on a measure of 2,000 with a minimum of two on the last line are set 500 1,500 | 600 and reported by `layout.widow`, because the only two-line arrangement whose last line holds two clusters runs a hundred units past the measure (`3.5.4/widow-is-never-bought-with-an-overrun`).

**The unit a request is stated in changes no break.** Multiply every length of a paragraph — its em, its measure, its indent, its tab stops and every advance — by a whole factor *k*, and every width composition resolves exactly is multiplied by *k*.
Every *v* and every *V* is then multiplied by *k*, which orders them as before; every *s*, a function of the ratio of the shortfall to *E*, is unchanged, and so is every *r*.
So every triple the search compares orders as it did, the same predecessors are kept, and the same lines are composed: `3.8.1/line-break-cost/unit-independence/a-thousand-units-to-the-em` and `3.8.1/line-break-cost/unit-independence/sixty-four-thousand-units-to-the-em` are one paragraph at two scales, set alike.
The unit can still change a break through a width that is not resolved exactly: a quantity JLReq states in ems is resolved to the caller's unit rounded up ([ADR 0007](../adr/0007-two-scalars-and-the-fixed-point-unit.md), [integer-contract-edges](integer-contract-edges.md)), and a third of an em is 334 units at 1,000 to the em but 1,000 at 3,000.
That is a property of the widths and not of this page.

**Past a thousand ems, a shortfall is a count.** A line more than a thousand ems short of the measure costs what it would cost a thousand ems short, so among such lines the size of the miss no longer tells them apart, and only how many there are does.
An overrun has no such cap below the ceiling.

**The charges have exchange rates.** Under `least-adjustment` a discretionary break costs about what a non-last line short by 0.316 em does (227 parts cost 5,152,900 and 228 cost 5,198,400), one cluster of warichu imbalance what a line short by one em does, and a last line's shortfall a hundredth of what the same shortfall costs a line that is not last.
Under `even-texture` a non-last line's square counts twice as much, so each charge is what a non-last line short by 1/√2 of that amount costs — one cluster of warichu imbalance what a line short by about 0.71 em does — and a last line's shortfall counts a two-hundredth.

### A worked example

Three ideographs, which Table 1 sets solid and Tables 3 to 5 cannot reduce, so each line's width is the sum of its advances: *a* = 718, *b* = 2, *c* = 619, at 720 to the em on a measure of 720, with an allowed break after *a* and after *b*, profile `jlreq-2020`.
At 720 to the em a shortfall's count in parts is the shortfall itself, so the rounding never enters.
The candidates are 0, 1 (after *a*), 2 (after *b*) and 3 (the end).

| Line | Clusters | *W* | *M* − *W* | *v* | *s* | *r*, `least-adjustment` | *r*, `even-texture` |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 0 → 1 | *a* | 718 | 2 | 0 | 2 | 400 | 800 |
| 0 → 2 | *a b* | 720 | 0 | 0 | 0 | 0 | 0 |
| 1 → 2 | *b* | 2 | 718 | 0 | 718 | 51,552,400 | 103,104,800 |
| 0 → 3, last | *a b c* | 1,339 | −619 | 619 | 0 | 0 | 0 |
| 1 → 3, last | *b c* | 621 | 99 | 0 | 99 | 9,801 | 9,801 |
| 2 → 3, last | *c* | 619 | 101 | 0 | 101 | 10,201 | 10,201 |

Under `least-adjustment`, *K*(1) = (0, 400) and *K*(2) = (0, 0) by way of 0.
Candidate 3 is reached from 2 at (0, 10,201), from 1 at (0, 400 + 9,801) = (0, 10,201), and from 0 at (619, 0).
The one-line arrangement has the smallest *R* and loses, because it is the only one with an overrun.
The other two tie, and the smaller start wins: the paragraph is set **a | b c**.

Under `even-texture`, *K*(1) = (0, 800), so candidate 3 costs (0, 10,201) from 2 and (0, 10,601) from 1: **a b | c**.

Three variations move one term each:

- Declare the break after *a* discretionary, under `least-adjustment`: the line 0 → 1 costs (0, 5,184,400), candidate 3 costs (0, 5,194,201) from 1 against (0, 10,201) from 2, and the paragraph is set **a b | c**.
- State a minimum of two clusters, under `even-texture`: the first search sets **a b | c**, whose last line holds one cluster.
  In the second the line 2 → 3 costs (0, 10,201 + 51,840,000,000), and 1 → 3 still costs (0, 9,801), so candidate 3 costs (0, 10,601) from 1.
  That arrangement has two lines, like the first, and its last line holds two clusters, so it is taken: **a | b c**.
- Multiply every length by 25, to 18,000 to the em: every *M* − *W* is 25 times as large, every *s* is the same, the overrun of 0 → 3 is 15,475, and every paragraph above is set as it was.

The published pair `3.8.2/adjustment-preference/least-adjustment` and `even-texture` (clusters of 11,900, 1 and 500 on 12,000, at 1,000 to the em) is the same computation with the rounding in it.
The first cluster alone is 100 short, which is 72 parts exactly; the first two are 99 short, which is 71.28 and counts 71; the last two are 11,499 short, which counts 8,279; the last alone is 11,500 short, which is 8,280 exactly.
Under `least-adjustment` that is 518,400 + 68,541,841 = 69,060,241 against 504,100 + 68,558,400 = 69,062,500, and the break goes after the first cluster; under `even-texture` it is 1,036,800 + 68,541,841 = 69,578,641 against 1,008,200 + 68,558,400 = 69,566,600, and the break goes after the second.

Every number in this example is what the Rust composer's `search.candidate` trace events report for these paragraphs — shortfall, badness, charge, line cost and running total, pair by pair — and it sets each paragraph as stated.
The first paragraph in protocol form, set as *a* | *b c*, and as *a b* | *c* with `even-texture` in place of `least-adjustment`:

```json
{"protocol":"jlreq.conformance.paragraph/1","spec":"jlreq-2020-08-11+unicode-17.0.0","id":"line-break-cost/tie","request":{"source":"亜以宇","size":{"inline":720,"block":720},"frame":"full-em","clusters":[{"range":[0,3],"advance":718},{"range":[3,6],"advance":2},{"range":[6,9],"advance":619}],"line_extent":720,"breaks":[{"offset":3,"kind":"allowed"},{"offset":6,"kind":"allowed"}],"alignment":"start","style":{"profile":"jlreq-2020","adjustment.preference":"least-adjustment"}}}
```

### Correcting an engine from this page

An engine that computed the cost this page stated before its unit was fixed, or a cost of its own, reaches this one by these changes, the first six of which the cases named above observe:

1. A line's cost is the pair (*v*, *r*), compared by *v* first; no constant added to a single number takes its place, because no constant outweighs every number of loose lines.
2. The overrun is not squared, weighted, surcharged or capped below *C*: it is *W* − *M* in the paragraph's own unit.
3. The shortfall is counted in parts, 720 to the paragraph's em, rounded half up, capped at a thousand ems, and squared; it is never squared in the caller's unit, and a line that cannot be measured falls short by nothing.
4. A non-last line's square is multiplied by 100, or 200 under `even-texture`, and the last line's by 1; nothing is divided.
5. The charges are 5,184,000; 51,840,000 per cluster of imbalance; 0, 5,184,000,000 or 10,368,000,000; and 51,840,000,000 per cluster short of the widow minimum, proportional and never flat.
   The warichu charge counts clusters, not advances, adds nothing for which half is the longer, and is paid once for each warichu that strictly contains the break; the formula charge is decided for every break inside an independent formula line by the cluster after the break, which is a math symbol or a math operator only when it is a single scalar value Appendix A lists in that class, looked up with the Wide and Narrow fold and nothing else.
6. Every sum and product stops at *C* = 2^62 − 1, and reaching a candidate is a flag, not a cost.
7. The lines are read back through the predecessor each candidate kept by the triple, and are never chosen by comparing whole arrangements' totals, which part from the search where a sum reaches the ceiling.

For a stop based on width, show that every skipped line meets the bound.
The resulting overrun must exceed the smallest overrun so far.

### The engines

The OCaml engine restates this page term for term in `engines/ocaml/lib/pipeline.ml`: `line_cost` is the pair, built from `line_overrun`, `shortfall_parts`, `line_badness`, `widow_penalty`, `warichu_break_penalty` and `formula_break_penalty`, and `search` keeps a node for a candidate only once it is reached.
It computes the cost in its native 63-bit `int`, whose `max_int` is *C*, with `Num.cadd` and `Num.cmul` as the bounded sum and product.
Until it was corrected from this page it restated the version before this one: constants in the caller's unit, an overrun as a squared and surcharged term of the same single number, and 64-bit sums with a large finite number standing for "unreached", which a long enough paragraph of wide lines reached.
The Racket engine restates it term for term in `engines/racket/cost.rkt`: `line-overrun`, `shortfall-parts`, `line-badness`, `warichu-charge`, `formula-charge` and `widow-charge` are the terms, `cost` is the pair and `cost<?` its comparison.
`bounded+` and `bounded*` in `engines/racket/arith.rkt` are the bounded sum and product, the min applied to Racket's exact integers, and `line-cost` and `choose-breaks` in `engines/racket/compose.rkt` read each term off the line and keep no cost at all for a candidate not yet reached.
Until it was corrected from this page it stated numbers of its own: an uncapped squared overrun with a surcharge of 1,000, the square of the shortfall capped at 10⁹ instead of the shortfall at a thousand ems, a flat widow charge of 10¹⁵, a formula charge only before a math operator, a warichu charge weighted by advance with a surcharge where the second half was the longer, and a finite number standing for "unreached".
It also counted a last line's characters in its own items rather than in clusters, so a tate-chu-yoko run or a furiwake counted as one character toward the widow minimum.

Neither reference engine prunes: `search` in `engines/ocaml/lib/pipeline.ml` and `choose-breaks` in `engines/racket/compose.rkt` weigh every contender for every candidate, which is the search this page defines, so the floor asks nothing of them.

## Why

**The ruler is the one the measure is designed in.** §2.4.2 sets the line length as a whole number of the character size and wants every line but the last to be that length, so a line's miss is a length on a measure whose unit is the paragraph's em.
Measuring it there makes the cost a statement about the page rather than about the number a caller happened to state its lengths in.
Before this, every constant was a number of the caller's units, so the same paragraph broke one way at a thousand units to the em and another at sixty-four thousand: a discretionary break was worth the looseness of a line about a third of an em short at the first scale and a two-hundredth of an em short at the second.
Every line of a paragraph is set to the same measure, so they share one ruler; a ruler taken from the characters on each line would count the same gap differently depending on what stood beside it, and would let an arrangement become cheaper by moving a large character onto a loose line.

**The ruler is divided into 720 parts because that is the resolution every quantity JLReq states is exact in.** [ADR 0007](../adr/0007-two-scalars-and-the-fixed-point-unit.md) chose 720 so that the halves, thirds, quarters, fifths and eighths JLReq names, and both of its ruby scales, are whole numbers of parts; a line short by any of those is counted without rounding.
A 720th of an em is about four thousandths of a millimeter at nine points, far below anything a reader sees, so the rounding separates no two arrangements a reader could tell apart, and it is stated so that every engine rounds the same way.

**An overrun outranks everything else because §3.8.1 makes fitting a necessity and looseness a matter of degree.** §3.8.1's 必要がある is its strong form: every line but a short last one is made the specified line length, and even the last line is brought back within it.
A line past the measure has failed that, and the failure is on the page — text standing outside the 基本版面, into the margin or the next column.
A loose line has not failed it: §3.8.3's expansion sets it flush, which §3.8.2 permits whenever reduction cannot, and what it costs is texture, more or less of it.
A failure the reader sees is not a larger amount of a degradation, so no amount of degradation can be worth one, and the only integer statement of that is a comparison that looks at the overrun first.
A single number cannot say it.
The version before this one added a surcharge of ten million to an overrun, which a non-last line short by 3,163 units already exceeded, so a paragraph could be set past its measure to avoid a loose line, and a widow minimum could be bought by running the last line past the measure — the one answer [one-geometry-and-the-widow](one-geometry-and-the-widow.md) says §3.5.4 cannot be asking for.
Any finite surcharge fails the same way for enough loose lines.

**The overrun is counted as it stands, because how much text stands past the measure is what the failure consists of.** A square would prefer two lines each past the measure by half to one line past it by the whole, and a count of overfull lines would prefer one line past by a thousand ems to two lines past by one each; neither is a fact about how much of the page is spoiled.
Counted linearly, spreading an overrun over more lines neither helps nor hurts, and the rest of the cost decides between the two.
It is not capped, because a cap makes one line past the measure by any amount cost less than two lines past it by a little, and the search would then pile every cluster that cannot fit onto a single line: the version before this one set three clusters each wider than the measure on one line, and that line reported a width two thirds short of what it held.
It is not scaled to the em, because it is compared only with other overruns of the same paragraph, in the same unit, and scaling would add a rounding that could make a real overrun count as none.

**The rest keeps its shape and its exchange rates.** The square makes one very loose line cost more than the same looseness spread over several, so slack is shared out.
The last line counts less because §3.8.1 lets its end fall short of the alignment position, which is what a last line is for.
§3.8.1 fixes that direction and states no rate: a hundredth is jlreq's own constant, kept from before this page fixed the unit, and [adjustment-preference](adjustment-preference.md) publishes the one alternative to it.
The non-last line is multiplied by a hundred rather than the last divided by it, so the cost has one rounding, the shortfall's, and no other.
The discretionary charge is paid even where the line it produces is perfect, because a discretionary break is by the caller's own declaration one that "carries a cost when taken" (`DocumentBuilder::discretionary_break`): it discourages a break without prohibiting it.
The warichu charge is §3.4.3's balance ([stacked-structure-geometry](stacked-structure-geometry.md)), the formula charges are §3.7.4's Note's order among the places a formula may break ([construct-break-refusal](construct-break-refusal.md)), and the widow charge is [widow-threshold](widow-threshold.md)'s third reading.
Each keeps the exchange rate it had at a thousand units to the em, the unit the conformance suite states lengths in, so what changed is the unit and the overrun and nothing else.

**The Note ranks a break by the character after it as the formula sets that character, and the character is the cluster.** §3.7.4 states three things of one pair of classes: that a math symbol and a math operator are one em wide, that an independent formula line opens a quarter em beside a math symbol, and, in its Note, that the first priority of a break is before the math symbols and the next before the math operators.
It says which characters those are by pointing elsewhere — 等号類（cl-17）及び演算記号（cl-18）にどのような記号が含まれるかは，§3.9で解説する — and Appendix A enumerates both classes one scalar value at a time, with no sequence among them.
The ideal it describes is a formula whose relations and operators are set as such and whose line turns before a relation where it can, so the break that comes first is the one before a character set as a relation, with its em and its quarter ems.
Every engine sets a cluster as a math symbol only when the cluster is a single scalar Appendix A lists in cl-17: a cluster of `=` and U+0338 is set at the advance the caller gave it, with no quarter em beside it, as the Western character [ADR 0018](../adr/0018-an-item-is-one-occurrence.md) says a proportional cluster of several code points is.
Ranking the break before that cluster by its first scalar would call it a relation for the one purpose of breaking before it, and would turn the line first before a character the same formula does not set as one.
A caller who means ≠ reaches the whole of §3.7.4's ideal with U+2260, which Appendix A lists in cl-17 and which is then set as a relation in its width, its spacing and its break alike.
[widow-threshold](widow-threshold.md) reads "a character" as a cluster because nothing in composition counts by code point anywhere else, and the same holds here: the Note's "before the math symbols" is a statement about the character after the break, and the unit composition knows a character in is the cluster.
The fold is classification's own and no more, so the Note and the width agree about U+FF1D as well as about `=`.
Reading the cluster after the break is also what the charge has always asked of a single-scalar cluster, so the change it makes is confined to clusters of more than one scalar value, where the Rust and OCaml engines had read the first scalar and the Racket engine the whole cluster.

**The shortfall is capped at a thousand ems, and the sums at 2^62 − 1, so that every engine's native integers compute the same numbers.** A thousand ems is about twenty times the longest line §2.4.2 recommends (52 characters in vertical writing), so no measure a page is designed with reaches it.
2^62 − 1 is the largest integer OCaml's native `int` holds, and every term below it fits in 63 bits, so the three engines need no wider arithmetic and no two of them can wrap at different points.
The version before this one required 128-bit sums, which two of the three engines did not have: they added in 64 bits and let a finite number stand for "unreached", and a paragraph of 2,400 wide lines reached it and was set on one line.
Within the default limits the widths of all of a paragraph's lines add up to less than 2^50, so *V* reaches the ceiling only through a line that cannot be measured, whose overrun is the ceiling itself; *R* reaches it only in a paragraph of tens of thousands of lines each hundreds of ems short, or charged as heavily.
Where either is reached, the search's comparison decides, as *The search, and the tie* states.

**Where a sum reaches the ceiling, the search's comparison is the definition, because it is the one that still sees what the lines cost.** Two prefixes that reach one candidate are followed by the same choice of lines after it, so the one whose exact cost is less is the better start for every arrangement through that candidate.
Wherever the cost kept for a candidate has no component at the ceiling, the bounded comparison that kept it agrees with the exact one, and no prefix it was kept over costs less, exactly.
A comparison of whole arrangements made after their totals have reached the ceiling sees none of that, and hands the choice to the tie rule, which knows where lines start and nothing of what they cost: in the example under *The search, and the tie* it would take the prefix that reaches *c* at three more than the one the search keeps, and follow it with the same last line.
The ideal the cost stands for is the arrangement whose lines cost least, and of the two statements only the search goes on choosing by cost as far as the bounded sums can see.

**The tie rule is the one three implementations arrived at together.** [adjustment-preference](adjustment-preference.md) tells how a different rule — the earliest *first* break among equals — once chose differently from the other two on a tie nothing had exercised.
Stating the rule as the triple compared, rather than as the order a loop runs in, is what lets two searches that run in opposite directions keep the same start.

**Pruning is an optimization, and an optimization cannot be a reading.** If the bound were part of the answer, an implementation would have to reproduce the Rust bound to reproduce the lines, and a better bound would be a different reading.
Defining the answer by the search run in full makes every sound bound equally correct and makes an unsound one a defect.

**A floor is a floor of the widths the readings define, not of the characters.** A floor that ranks arrangements by a width no engine sets discards the arrangement this page ranks first, which is what the Rust search did while two line heads set a line narrower than its clusters.
Whether those heads were the ideal ones was their readings' question, and [nothing-before-the-line-head](nothing-before-the-line-head.md) answered it: both set a character before the line's origin, and neither is set now.
An exact boundary can give back at most its own space.
The bound then counts the trimmed advance unless the cluster can disappear at a line head.

## What would change it

A revision of JLReq that states a paragraph-level objective, or states what any one of these terms should cost, would replace the part it states.
A classification that keyed a cluster by its base character — composing `=` and U+0338 to U+2260, or folding a variation selector away — would change which clusters the formula charge counts as math symbols, and would change their width and spacing with them, because the charge asks the same test.
A sentence that lets a line run past the line length in some circumstance other than hanging punctuation would reopen the ordering of overrun before everything else.
A rule that lowers the measured width must preserve the inequality or revise the bound.

A constant becoming the caller's choice would be a new policy question, recorded in `spec/derived/questions.tsv` and carried by a conformance case for each of its answers, as `adjustment.preference` is.

Changing a constant here is a change of behavior, not of prose.
The layouts it moves move in every engine that restates the function, and this page changes in the same commit.

Evidence that publishers or other implementations weigh these terms differently would not change the reading on its own; it belongs in a `disagreements` entry on a conformance case, which is what that field is for.
