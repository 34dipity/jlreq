<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Cases that distinguish policy answers

The [policy decision](../decisions/policy-answers-without-a-case.md) requires an input that distinguishes the answers to each question.
The [suite](../../crates/jlreq-conformance/suite.ndjson) covers the [inventory](../../spec/derived/questions.tsv).
Checking a setting by name alone would miss a setting that an engine accepts and then ignores.

Early tests used one profile and missed differences in the handling of a line ending in a comma or full stop and in the cost of a line break.
The `policy` census varies the answers.
Two gaps required closer attention.

## Fourth stage expansion

The engines once returned the same positions under both answers to `adjustment.expansion_order`.
Section 3.8.4 leaves the choice to the layout system.
Appendix E.2 note 11 gives the relevant pair of consecutive Western characters.

The [coverage ledger](../rule-coverage.toml) links `E.2#11` to both answers.
The [reading](western-character-fourth-order-expansion.md) explains the change in the positions of `A` and `B` on the first line of `日AB日日`.

## Relaxing line break restrictions

Under Appendix C.3, `kinsoku.relaxation_mechanism` selects how to treat an iteration mark, a prolonged sound mark, or small kana.
A test that checks only whether a character can start a line misses restrictions from its neighbors.
With `reclassify`, the prolonged sound mark in `№ー` takes the katakana class.
Table 2 keeps the resulting pair of classes cl-12 and cl-16 together.
The `matrix` answer lifts the prohibition before the prolonged sound mark.
The [scope of the change](line-break-relaxation-reach.md) leaves the classes for Table 6 intact.

Compare `C.2-note-1/iteration-mark-before-a-question-mark/reclassify` and `C.2-note-1/iteration-mark-before-a-question-mark/matrix`.
For `日々？`, the first answer breaks after `日`, and the second breaks after `々`.

The two cases under `C.2-note-2/prolonged-mark-after-a-prefixed-abbreviation/` show the difference on the other side of a mark.
For `日№ー`, the first answer breaks after `日`, and the second breaks after `№`.
`№ァ` and `№ぁ` answer the same way, and at `loose` as at `strict`; at `very-loose` both answers break, because that level lists cl-12, and `very-strict` relaxes nothing and excludes `reclassify`.
The `relaxation` census asks all of them at every level.

## How to choose a distinguishing input

The first set of generated inputs missed three more differences.
A comparison needs to reach the applicable pair of classes and preserve the effect of each choice in the output.

| question | why the sweep missed it | the input that works |
| --- | --- | --- |
| `kinsoku.grouped_numeral_before_western` | it asked at the wrong coordinates: a grouped numeral is cl-24 only on the half-em frame with the role stated, and a Western character cl-27 only on the proportional one. The sweep used an ideograph and an ASCII letter on the full-em frame, which is a coordinate the answer never reaches | `C.2-note-10/grouped-numeral-before-western/{breakable,unbreakable}` — `1A` on a measure of half an em, with the one boundary offered: one answer wraps, the other keeps them together and overruns |
| `adjustment.japanese_latin_expansion_ceiling` | the same coordinate error, and then a second one. With one expansion site on the line, §3.8.4 step (d) hands the remainder straight back to the boundary step (b) just capped — "a，b，cに加え" — so `half-em` and `third-em` reach the same total and only `rigid`, which takes the boundary out of the expansion entirely, differs. The line needs a **second** site for the two ceilings to distribute differently | `3.8.4/japanese-latin-expansion-ceiling/{half-em,third-em,rigid}` — `※"※※"` with a mandatory break, one Japanese/Latin boundary and one ordinary step-(c) boundary on the same non-last line |
| `adjustment.preference` | it searched for a difference the doubling alone can never produce. Doubling every non-last line's square scales two arrangements equally; the two answers can only order them differently across a term the doubling does **not** scale — a discretionary break, a widow, the last line's own square. The input has to be engineered against that arithmetic rather than swept for | `3.8.2/adjustment-preference/{least-adjustment,even-texture}` — three clusters of 11900, 1 and 500 on a measure of 12000 at 1000 to the em, where the two arrangements' non-last shortfalls, counted in parts, 720 to the em, square to values 143 apart and their last lines' to values 16,559 apart ([line-break-cost](line-break-cost.md)) |

The difference appears in the second cluster of `3.8.4/japanese-latin-expansion-ceiling/`.
Its position is 1500 units under `half-em`, 1362 under `third-em`, and 1250 under `rigid`.

The `3.8.2/adjustment-preference/` cases exposed an engine that always chose the result for `least-adjustment`.
The first line contains `亜` under `least-adjustment` and `亜以` under `even-texture`.

## When to revisit the cases

Revisit the expansion pair if JLReq changes the fourth stage for consecutive Western characters.
Revisit the iteration mark pair if a revision permits the same boundary after either treatment of the mark.
