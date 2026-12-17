<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# The Lean theorem layer

This package states what the layout's arithmetic and algorithms are, as definitions in Lean 4, and proves theorems about those definitions that hold for every input with no bound on it.
[ADR 0038](../../docs/adr/0038-the-lean-theorem-layer.md) says why the layer exists beside the Kani proofs and how it is shaped.
Models connect to Rust through fixed-input vectors and explicitly checked native refinements.
A vector test evaluates the proved definition over fixed inputs and requires the Rust function to answer row for row.

## What is proved

[`THEOREMS.toml`](THEOREMS.toml) lists every theorem the library exports, with the statement it proves, both as the source writes it and as the kernel holds it, the model it is about, the part of JLReq or of this repository's contract it formalizes, the witness that shows it is not vacuous, and the Rust function and vectors it is tied to.
It is the list; this section says what the theorems amount to.

`Jlreq.Contract.halfRoundedUp` is `half_rounded_up` in `crates/jlreq-core/src/pipeline/ruby.rs`, which halves a length with the odd unit rounded away from zero: `value / 2 + value % 2`, where Rust's `/` and `%` truncate toward zero.
Lean spells those two `Int.tdiv` and `Int.tmod`; Lean's own `/` and `%` on `Int` are Euclidean and would be another function.

- `halfRoundedUp_ceil`: on a length that is not negative, the result is the ceiling of half, the half-em rounding §3.3.8 asks of a ruby character's size.
- `halfRoundedUp_i32`: on every `i32`, the result stays within 2^30 of zero, so the `saturating_add` of the Rust function never saturates and the model, which adds without a bound, computes exactly what the function computes on every input it can be given.

`Jlreq.CenterGrowth` models expansion of a naturally attained terminal Center field above its nonnegative origin floor.
Its integer theorems establish exact completion, strict shortfall for every smaller nonnegative amount, fitting content and exact native clamps.
The [native refinement decision](../../docs/adr/0048-checked-native-refinements-for-scalar-layout-models.md) names the separate source-domain, floor, gap, inverse, target and terminal-end obligations.
The initial refinement covers nonnegative pretab frames; cancelling wide pressure at negative pretab coordinates and complete rendered-unit allocation retain separate obligations.

`Jlreq.CenterPrefix` models a moving prefix floor when legal suffix capacity is insufficient for the preferred Center response.
It proves capacity-dependent completion or shortfall, no overshoot, the strict selector quota and native ranges.
The [effective prefix decision](../../docs/adr/0049-effective-prefix-capacity-for-terminal-center-tabs.md) records the separate observer, allocation and renderer refinements.
Its general integer theorems do not establish those source connections by themselves.

`Jlreq.NativeSum` connects the actual allocator's initial capacity total through a typed expression generated from its Rust AST.
It proves exact summation and absence of intermediate i128 overflow for every signed i64 slice on targets with at most 64-bit usize.
The initial denominator has a separate source connection for every signed i32 weight, with normalization to at least one.
Its theorems prove exact accumulation, native bounds and that the denominator is zero exactly on empty input.
`just native-sum` checks the compiler-selected source, generates the expression, and checks its conservation theorem.
The [source refinement decision](../../docs/adr/0050-source-derived-native-sum-refinement.md) names the translator and standard iterator trust boundary and the remaining weighted allocator obligations.

`Jlreq/Contract/Int.lean` is [the integer contract](../../docs/design/conformance.md#the-integer-contract) over the unbounded integers, with the width of a machine integer a parameter `w`, so each theorem about it covers `i32` at `w = 32` and `i64` at `w = 64` at once, and every other width besides.
Its operations are written as Rust computes them: the checked and saturating ones from the wraparound of a `w`-bit machine and its overflow flag, and the division from the magnitudes and signs of the operands.

- The bounds: `signed_bounds` says that `signedMin` and `signedMax` are the constants Rust names at 32 and 64 bits.
- The clamp: `clampSigned` lands in the range, leaves a value of the range alone, is the value of the range nearest to what it is given, is idempotent and monotone, and clamping into `w` bits and then into fewer is clamping into the fewer.
- The division: `divTrunc` and `remTrunc` make up the dividend, the remainder is smaller than the divisor and signed like the dividend, they are the only pair that does all three, and they are Lean's `Int.tdiv` and `Int.tmod`, with `-7 / 2 = -3` and `-7 % 2 = -1`.
  On a `w`-bit dividend the quotient stays in range except at the least value divided by `-1`, where it is one past the greatest, and the remainder stays in range whatever the divisor.
- The wraparound: `wrapSigned` lands in the range, is congruent to the exact result modulo `2^w`, and keeps the exact result exactly when that is in range.
- The checked operations are the exact result when it is in range and the divisor is not zero, and nothing otherwise; the checked remainder is nothing wherever the checked quotient is.
- The saturating operations are the exact result clamped into the range; operands of `w - 1` bits never saturate a sum or a difference on `w` bits, a product of two `n`-bit operands never saturates on `2n` bits, and a saturating sum of at most `2^(w-n)` values of `n` bits on `w` bits is the exact sum.
- The byte offsets: `usub` is the difference or zero, and never past the first offset.

`clamp_i32` in `crates/jlreq-core/src/pipeline/placement.rs` calls `narrow` in `crates/jlreq-core/src/axis.rs`.
The vector tests compare both functions with `clampSigned 32`.
Each function has its vectors, the same rows written twice and named for it: every `i64` within 64 of zero, each bound of `i32` and of `i64` with its neighbors, `2^32` and `2^62` on either side of zero with theirs, and values the generator draws with their bit lengths spread evenly and about half of them below zero.
The test beside each requires it to answer every row as `clampSigned 32` does, and both do.
The contract's other operations are Rust's `/` and `%` and the checked and saturating methods of its integers, which no function of the crates wraps, so their entries name no Rust function and no vectors carry them to Rust; each definition is written from the behavior Rust documents, and review holds it there.

`Jlreq.Partition` is how §3.8.1 makes a paragraph's lines, and its module documentation says what each of its theorems states.
`lines` and `byteRange` are the cut `Composer::compose` in `crates/jlreq-core/src/pipeline/composition.rs` makes at a break sequence, and the byte range each line of its `Layout` reports.
Their theorems say that the lines hold every cluster and every byte of the paragraph once and in order, for a paragraph of any length.
The test beside `compose` builds each paragraph of the vectors with a mandatory break at each of its breaks and no other break opportunity, so that the break sequence is the one cut the composer may make, and requires every line to hold the clusters and the bytes the model's line holds.
A paragraph refuses two breaks at one offset, so every break sequence the vectors hold increases strictly: of what the theorems allow, a line that holds nothing is the one case the vectors cannot carry to `compose`, and the composer never sets one.
`tiles` is `check_coverage` in `crates/jlreq-core/src/verify.rs`, the coverage check `jlreq_core::verify::inspect` makes of every layout, and the test beside it requires a fault from it exactly where the model says the lines' byte ranges do not tile the source.
`tiles_partition` says that ranges which tile the source hold its bytes once and in order, and `partition_tiles` says the converse of ranges none of which is empty, so of layouts whose every line holds a byte, `check_coverage` passes exactly those whose lines partition the source.

The theorem `Jlreq.Search.backtrack_partition` applies the byte partition to each successful recovery of a predecessor chain.
Each width counts the bytes between consecutive candidates.
The theorem covers empty input and any finite number of candidates, including candidates that the selected path skips.
It assumes that the widths describe the source intervals.

The theorem `Jlreq.Search.backtrack_offsets` covers the original indices in order.
The theorem `Jlreq.Wire.line_passes_partition` proves that the selected lines cover each offset exactly once for every finite input.
It includes both the ordinary pass and the retry for a short final line.
Both statements concern the Lean model.
The source checks bind the search and replacement decisions to Rust.
They leave decoding, candidate generation, and the mapping from offsets to text as separate obligations.

The theorem `Jlreq.Wire.line_search_attained` covers every entry, including costs at the ceiling.
Some legal sequence ends at the recorded endpoint with the same last start.
Adding the charges without a limit and capping each total once gives the recorded pair.

The theorem `Jlreq.Wire.line_search_minimum` compares each selected final rank with every legal arrangement of an arbitrary paragraph.
The `Arrangement` relation adds exact charges as each step advances to a later candidate.
A step may end at any permitted or forced candidate and may cross no forced candidate.
Both components of the selected rank must fall below the [cost ceiling](../../docs/decisions/line-break-cost.md).
The proof places no limit on the total cost of a competing arrangement.
At the ceiling the search still compares the available prefixes at each endpoint.
A comparison of complete arrangements after saturation can select a different path.

The candidates and edge charges are parameters of the theorem.
The source checks cover the recurrence, the mandatory partition, the tie rule, and the pruning predicate.
The arithmetic checks and the bounded Rust tests have their own domains.
The theorem makes no claim about all possible implementations of measurement or shaping.

`Jlreq.Bisect.bisect` is `search_phonetic_expansion` in `crates/jlreq-core/src/pipeline/ruby.rs`, the search `phonetic_jukugo_plan` runs for the total a jukugo compound is opened by, over the integers from `lo` to `hi` and of a predicate `p` that answers whether the compound fits at a total, and `Jlreq.Bisect.probes` lists every point it asks `p` about.
The module's documentation sets the model beside the Rust search question for question.
Each theorem holds of every predicate and every interval.

- `bisect_sound`: an answer lies in the interval, and `p` holds at it.
- `bisect_edge`: an answer is `lo`, or a point one unit past one at which `p` does not hold.
- `bisect_least`: on a predicate that rises over the interval, an answer is at or before every point from `lo` on at which `p` holds.
- `bisect_none`: on a predicate that rises over the interval, `none` means that `p` holds at no point of it.
- `bisect_none_ends`: over an interval that is not empty, `none` means that `p` holds at neither end.
- `probes_within`: every point the search asks about lies in the interval.
- `probes_length`: over an interval no wider than `2 ^ k`, the search asks at most `k + 2` times.
- `probes_decide`: a predicate that agrees with `p` at every point the search asks `p` about takes it to the same answer through the same points.

The test beside `search_phonetic_expansion` hands it each predicate of the vectors, with `lo` zero and `hi` the row's `maximum_expansion`, and requires it to answer as `bisect` does after asking about the points `probes` lists, in order, and then about its answer once more unless that is zero or `maximum_expansion`, whose plans it kept.
So at those inputs every total it asks its `build` about lies in the interval, as `probes_within` says of the model, and it asks at most one question more than `probes_length` counts.
The vectors hold only intervals from zero to a `maximum_expansion` that is not negative, the only ones `phonetic_jukugo_plan` can give it: over an empty interval the model asks nothing, where the Rust search, which asks about zero before it reads `maximum_expansion`, would still ask.

None of them says that the engine's total is the least the compound fits at, as the decision record reads §F.3.
That needs two premises about the engine's own predicate, which no theorem states: that it rises over `[0, maximum_expansion]`, which the rounding in `apportion_phonetic_expansion` may break, as the module's documentation shows, and that a compound which fits at any total fits at `maximum_expansion`.

`Jlreq.Bidi.visualOrder` is `visual_order` in `crates/jlreq/src/engine/result.rs`, the order the facade walks a line's cells in, and the module's documentation sets the model beside the function step by step.
`reorder` is rule L2 of UAX #9 written from the text of the rule, `units` groups a line's cells into the runs of one innermost construct, `unitLevels` gives each unit its first cell's level, and `visualCells` lays the units out in the order it is given, each in its own logical order.
Each theorem holds of every line, with no bound on its length or on its levels.

- `reorder_perm` and `reorder_swaps`: rule L2 is a permutation of the characters, under which a later character comes before an earlier one exactly when the lowest level from the one to the other is odd.
- `units_flatten`, `units_joined` and `units_nonempty`: the units laid end to end are the cells in logical order, two neighboring cells share a unit exactly when they carry one construct, and no unit is empty.
- `visualCells_perm`, `visualCells_unit`, `visualCells_together` and `visualCells_follows`: for every permutation of the units, whatever `unicode-bidi` answers, the cells laid out are a permutation of the line in which each unit is one stretch in its own order and two cells of different units come in the order their units do.
- `unitLevels_first`: each unit takes the level of its first cell, or 0 where that level is above 126.
- `visualOrder_perm`, `visualOrder_together` and `visualOrder_swaps`: the facade's order is a permutation of the cells that keeps a construct's neighboring cells next to each other, and puts a cell of a later unit before a cell of an earlier one exactly when the lowest level the units from the one to the other take is odd.
- `visualOrder_plain`: on a line with no construct, at levels UAX #9 resolves, the facade's order is rule L2 over the cells.

The vectors in `vectors/visual_order.tsv` tie these theorems to `visual_order`, and three tests beside it read every row.
The first requires `visual_order` to draw each line in the order `visualOrder` does.
The second requires `BidiInfo::reorder_visual` of `unicode-bidi`, which `visual_order` hands its units' levels to, to put units at the levels `unitLevels` gives them in the order `reorder` does, so rule L2 written from the text of UAX #9 and the crate are compared at every level from 0 to 126.
The third requires `visual_order`, given the same cells at level 1, where rule L2 reverses the order of the units, to draw them in the order `visualCells` lays the model's units out in reversed, which holds the units the function forms and how it expands them to the model apart from rule L2.
The rows are every line of a small domain of cells, lines at the edges of a cell's `u8` level, of the highest level UAX #9 resolves and of a line's length, and lines the oracle's generator draws.

`Jlreq.Distribute` spreads an amount over sites, each up to a ceiling of its own, and its module documentation sets each model beside the Rust function it is named for and says where the two part.
`cappedRoundRobin` models `weighted_shares_into` in `crates/jlreq-core/src/pipeline/adjustment.rs` when every weight is one.
`distributeWeighted` is the reading [proportional-distribution-remainder](../../docs/decisions/proportional-distribution-remainder.md) publishes of a division in proportion to the character size, which `distribute_reduction_with_scratch` in the same file is held to.
`proportionalShares` is `proportional_shares` in `crates/jlreq-core/src/pipeline/placement.rs`, which spreads a ruby's surplus in §3.3.6's ratio.
Each theorem holds of every amount and every list of sites, with no bound on either, and the uniqueness theorems say that the properties before them fix every share.

- `cappedRoundRobin_length`, `cappedRoundRobin_sum` and `cappedRoundRobin_bounds`: one share for each site, the amount handed out up to what the ceilings hold, and every share between zero and its ceiling.
- `cappedRoundRobin_fair`: a site below its ceiling holds at most a unit less than any other site.
- `cappedRoundRobin_order`: a site the remainder answer reaches first holds less than a later one only at its ceiling.
- `cappedRoundRobin_monotone`: a larger amount gives no site less.
- `cappedRoundRobin_unique`: no other list of shares has the five properties above.
- `distributeWeighted_length`, `distributeWeighted_sum` and `distributeWeighted_bounds`: as for the round robin.
- `distributeWeighted_proportional`: there is a level at which the sites' exact shares hold the amount, and every share lies within a unit of its exact share there.
- `distributeWeighted_order`: at any such level, a share below its exact share has no share the remainder answer reaches after it above its own.
- `distributeWeighted_unique`: no other list of shares of the same length and sum has the two properties above at a level at which the exact shares hold the amount.
- `distributeWeighted_monotone_within_one`: a larger amount takes no share down by more than a unit.
- `distributeWeighted_equal`: where every site has the one weight, the weighted distribution is the round robin.
- `proportionalShares_weighted`: `proportionalShares` is the weighted distribution in which a positive weight may hold the whole total and any other weight nothing.

The vectors `weighted_shares_into.tsv`, `distribute_reduction_with_scratch.tsv` and `proportional_shares.tsv` carry these theorems to the three Rust functions, over every amount on every list of a few sites with small weights and ceilings, the edges of the types the functions take, and distributions the oracle draws, each under both remainder answers.
They stay inside the domain on which the module documentation says each function computes what its model does: the positive ceilings sum to no more than `i64::MAX` for `weighted_shares_into`, every ceiling is an `i32` that is not negative for `distribute_reduction_with_scratch`, and no share passes `i32::MAX` for `proportional_shares`.
All three functions answer every row as their models do.

`Jlreq.Ruby` is the arithmetic by which a ruby run spends its space: §3.3.5's centering, the halving of an adjustment site, §3.3.6's group ratio, and §F.3's two steps over a jukugo compound, and its module documentation says what each of its theorems states and how the proofs go.
Each theorem holds for inputs of every size.
Eight of them are existential, each proved by the input it names.
`docs/decisions/ruby-distribution-and-rounding.md` once said that a direct division of the total over the boundaries is the same arithmetic as the two steps wherever every assignment is even, and differs wherever any is odd, at exactly the odd character; these theorems show where that holds and where it fails, and the record now cites them for it:

- `assign_exceeds_quota`: §F.3's first step can assign a base character a whole unit more than an exact share that is whole, which `groupShares_quota` shows the group ratio never does.
- `twoStep_ne_direct_at_edge`: at a line edge, assignments that are all even still do not make the two steps a division of the total over the boundaries that follows §F.3's edge rule.
- `twoStep_eq_direct_with_odd`: the two steps can equal one division over the boundaries where an assignment is odd, so the claim that they differ wherever one is fails; `twoStep_eq_direct_single` shows it over every compound of one base character.
- `twoStep_differs_beside_even`: they can differ from `directGaps` at a boundary beside an even assignment, so the claim that a difference lies at exactly the odd character fails of that reading of the direct division.
- `twoStep_ne_largestRemainder_of_even`: away from the line edges, even assignments that make the two steps `directGaps` do not make them `largestRemainder` over the same weights, the division by the largest remainders, so the claim that the two ways agree wherever every assignment is even depends on the rule a direct division gives the units left over.
- `twoStep_eq_largestRemainder_beside_even`: at the input of `twoStep_differs_beside_even` the two steps are the division by the largest remainders, so the difference that theorem exhibits comes from `directGaps`'s rule.
- `twoStep_differs_largestRemainder_beside_even`: they can differ from the division by the largest remainders at a boundary between two even assignments, where they are `directGaps`.
- `twoStep_eq_largestRemainder_with_odd`: they can equal the division by the largest remainders where an assignment is odd, as they can equal `directGaps`.

`twoStep_eq_direct_of_even` proves the other half of the claim, away from the line edges and of `directGaps` alone: where every assignment is even, the two steps open what `directGaps` opens.

Each model is tied to the Rust functions its entries name by those functions' vectors, which the oracle computes from the model and a test beside each function reads:

- `centerSplit`, and `groupShares` over ruby characters, to `place_ruby_span` in `crates/jlreq-core/src/pipeline/placement.rs`.
  Its test sets each span on a line of its own, over one base character as wide as the row says and again over two that are as wide together, and measures where each ruby character lands: a mono reading is centered as `centerSplit` splits the difference, whatever the remainder, and a group reading over a longer base is set in and spaced as `groupShares` opens the surplus.
  The space after the last ruby character is not one the function computes, and the test's check of it adds nothing: the spaces it measures always add up to the difference between the base and the reading, and the model's shares, with what the model leaves unapplied, do too, so that space matches exactly when the others do.
  Neither the model's last share nor the surplus `groupShares_flush_single` leaves unapplied is therefore held to the function apart from the other shares.
  `centerSplit_overreaches_leading` names `place_ruby_span` as well, because the two readings it compares are both that function's: a mono reading, and one ruby character under `jis`, whose split under `leading` is `halve .leading`.
- `halve` to `ruby_span_overhang`, the space a mono reading longer than its base character opens on either side, and to `half_rounded_up`, whose vectors carry the part `halve` puts first beside the model's half of each input that is not negative.
- `groupShares` over base characters to `base_distribution_plan`.
- `assign` to `apportion_phonetic_expansion`, and `twoStep` with `gaps` to `build_phonetic_jukugo_plan`, whose test sets the compound at the line head, at its end, at both or at neither, as each row says, and requires the plan to open the model's space at each boundary of the compound and none anywhere else.

Each file lists every input of a small domain, then the edges of the bounds within which the module's documentation says its function computes exactly, then inputs the oracle's generator draws, and it keeps within those bounds: no gap, side or position a function other than `apportion_phonetic_expansion` clamps to an `i32`.
Every function answers every row as its model does, so no disagreement is recorded.
The rows include the inputs `assign_exceeds_quota` and `twoStep_ne_direct_at_edge` name, so what those two publish of the models holds of the functions: `apportion_phonetic_expansion` assigns 2, 0 and 0 of a total of 2 over weights 2, 1 and 1, a unit more than the first base character's whole exact share, and `build_phonetic_jukugo_plan` opens 1, 2, 2, 3 and 0 over four base characters at the line end, 3 at the boundary where a direct division that follows §F.3's edge rule has an exact share of 4.

## What the proofs trust

A theorem here is as sound as the Lean 4 kernel of the release [`lean-toolchain`](lean-toolchain) pins and the three axioms of Lean's standard library: `propext`, `Classical.choice` and `Quot.sound`.
Nothing else is trusted, and three things hold that:

- `lake exe jlreq-audit` imports the built library and walks every declaration its modules make down to the axioms it rests on, and rejects any axiom outside those three.
  The check is an allowlist: `sorry` leaves `sorryAx`, and `native_decide`, `decide +native` and `bv_decide` each leave an axiom of their own, named for the proof that used it, which no fixed denylist could name.
- `leanchecker`, which ships with the toolchain, replays every declaration of the library in the kernel.
- `xtask lean` refuses in every source the words that would bring something else in: an unfinished proof, a proof that trusts compiled code, an `axiom`, code the kernel does not check, a definition it cannot unfold or see into, compiled code standing in for a definition, an option set outside [`lakefile.toml`](lakefile.toml), syntax, a notation, an instance, an attribute or an elaborator written beside the proofs, a `#` command, and code run while a source is elaborated.
  It holds the Lake file to the keys a package, its library and its executables need, so no option reaches Lean but the four its options table sets.
  It holds the canary's Lake file to the same form, but for the one option that lets a warning pass, and to the build directory the self-test has the audit read.

What a theorem states is held as well as how it is proved.
The audit prints each exported theorem's type as the kernel holds it, under `pp.all`: every instance, implicit argument, universe and constant spelled out, and no notation.
`THEOREMS.toml` freezes that type beside the statement's text, and `xtask lean` requires both, because the same text means something else under another notation or instance, and only the type shows it.
The audit also lists, for each theorem, every private theorem whose proof is that theorem applied to as many arguments as it takes, and `xtask lean` requires the witness an entry names to be one of them: the kernel has then checked that the theorem's hypotheses hold together of those arguments, so the theorem is not vacuous.
A witness discharges only the binders a statement opens with, so the audit rejects an exported theorem whose conclusion binds a hypothesis of its own: a `∀` or an arrow over a proposition anywhere past those binders, as in `P v ∧ (H v → Q v)`, whose second half nothing shows is more than vacuous.
It reads the conclusion as the kernel holds it and unfolds no definition, so `¬ P`, which claims that `P` never holds, is allowed, and a definition of the library's own that unfolds to an implication is for review to keep out of a conclusion.

The proofs rest on Lean's core library alone.
There is no Mathlib, and Batteries is added only for a need this README records with its reason; none is recorded.

The vectors are computed by compiled code, so they trust the Lean compiler as well, and a vector is therefore evidence about the Rust function rather than a proof about it.
They trust `Oracle.lean` too, which is reviewed code outside what the kernel checks, as `Audit.lean` is.
`xtask lean` requires each entry's `model` to be a public definition of the library that the entry's frozen type names, and requires the oracle to name that model where it computes the entry's vectors: after the file's name in `Oracle.lean`, directly or through the oracle's own definitions, none of which may share the model's name.
That reading is lexical, so it finds a file computed from some other expression that happens to agree with Rust, and a review is what holds the oracle to computing the file from the model and from nothing else.
What a theorem says of the model it says of the Rust function at the inputs the vectors list, and where a theorem such as `halfRoundedUp_i32` shows the model exact over the function's whole domain, the two are the same function.
A test may list lines of its vectors at which its function is known to depart from the model, with the record that says why; it then requires the function to depart at exactly those lines, and at them the theorems say nothing of the function.

The canary in [`proofs/lean-canary`](../lean-canary/Canary.lean) holds one theorem proved with `sorry`, one proved with `native_decide`, and one whose conclusion binds a hypothesis of its own, and `just lean-selftest` requires the audit to reject each, so an audit that passed everything could not pass.

## The package

| Path | What it is |
|---|---|
| `lean-toolchain` | The Lean release, which elan installs on first use. |
| `lakefile.toml` | Every option the sources are elaborated under, and the three targets, with no other key. |
| `lake-manifest.json` | Lake's record that the package requires no other package. |
| `Jlreq.lean`, `Jlreq/` | The library: the models and their theorems, with no input or output. |
| `Audit.lean` | `jlreq-audit`, the axiom audit. |
| `Oracle.lean` | `jlreq-oracle`, which writes the vectors. |
| `THEOREMS.toml` | Every exported theorem, and what ties it to the rest of the repository. |
| `vectors/` | The vectors, one tab-separated file for each Rust function, named for it. |

The build goes into `target/lean` beside Cargo's, and nothing is written here.
Every module under `Jlreq/` is imported by `Jlreq.lean` or by a module it imports, because the audit reads only what the root reaches.

## Running it

Install [elan](https://github.com/leanprover/elan); the first `lake` fetches the release `lean-toolchain` names.

| Command | What it does |
|---|---|
| `just lean` | Everything below but the canary and the writer, in order, then the Rust vector tests. |
| `just lean-audit` | Builds the package and writes the audit's report to `target/lean/audit.tsv`. |
| `just lean-vectors` | Writes the vectors into `vectors/`. |
| `just lean-vectors-check` | Writes them again under `target/lean/vectors` and requires the same bytes. |
| `just lean-selftest` | Builds the canary and requires the audit to reject each of its theorems. |

`just lean` also replays the library with `leanchecker`, and runs `cargo run -p xtask -- lean --audit target/lean/audit.tsv`, which holds `THEOREMS.toml` to the audit's report and to the sources in both directions.
The Rust tests that read the vectors use `--cfg jlreq_lean_vectors`.
The Lean and mutation recipes pass it; ordinary builds and packaged crates do not need proof vectors above their root.
`just lint` never passes it, so `just lean` runs Clippy over those tests itself, under `-D warnings`, before it runs them.

Without `lake`, the optional `just lean` and `just lean-selftest` recipes report `SKIPPED`.
`just local-check` and manual release acceptance call `just lean-gate` and `just lean-selftest-gate` directly.
Both gates fail if `lake` is missing.

## Adding a theorem

1. Write the statement with every hypothesis a binder it opens with, and a `private theorem` beside it whose proof is the theorem applied to an input its hypotheses hold of, every argument given: `halfRoundedUp_i32 0 (by omega) (by omega)`.
   That witness is what shows the theorem is not vacuous, and the audit lists it only when its proof is that application.
   A hypothesis inside the conclusion, such as the `H v` of `P v ∧ (H v → Q v)`, is one no witness applies, and the audit rejects it; state `Q` as a theorem of its own, with `H v` among its binders.
2. Add its entry to `THEOREMS.toml`, with the statement exactly as the source writes it and the definition it is about as its `model`.
   The statement is frozen there: a proof may change and what it proves may not, so a weaker statement is a new entry, reviewed as one.
3. Have the statement reviewed before the proof is written, then prove it.
   Once it builds, copy the type the audit prints for it into the entry's `type`, which `xtask lean` quotes when the two differ, and have that reviewed with the proof.
4. Where the model uses vectors, add them to `Oracle.lean` under the function's name, computed by a definition that names the model, run `just lean-vectors`, and write a `lean_vectors.rs` test beside the function that reads them with `include_str!`.
   Where the function answers some row otherwise than the model, neither is changed to hide it: the test lists the line, requires the function to depart there and nowhere else, and the departure goes to a record and to the change that corrects one of the two.
   The module beside it declares the test as `#[cfg(test)] #[cfg(jlreq_lean_vectors)] mod lean_vectors;`.

A native refinement must check the actual source functions against the theorem's model over the complete claimed source domain.
Record its admission, checked representation, arithmetic semantics and required Kani laws beside the contract.
The theorem's ranges must establish every refinement precondition for the response and each smaller candidate.
Both verifier gates remain required; a detached model theorem supplies no implementation proof.

A lemma the library does not export is `private`, and needs no entry.
The library declares no instance, so every theorem the audit lists is one a `theorem` keyword names; a type that needs one derives it with `deriving`.
Every theorem, private or not, carries a `/--` documentation comment, which `linter.missingDocs` does not ask of a theorem and `xtask lean` does.
