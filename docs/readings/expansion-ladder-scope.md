<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Reading: which coordinates §3.8.4's ladder asks its ceiling at, and which its fourth step re-levels

The [expansion rules](../../crates/jlreq-core/src/pipeline/adjustment.rs) follow the reading of §3.8.4, Appendix E.1, and Appendix E.2.
JLReq leaves two aspects of the ladder unstated.
Use `just census expansion` to compare the results with the [OCaml reference engine](../../engines/ocaml/lib/pipeline.ml).

## The silence

§3.8.4 states the expansion ladder as four steps, and two of them leave a question the section does not return to.

**Step (b) names classes, not coordinates.** The step names three Japanese classes —
hiragana (cl-15), katakana (cl-16), ideographic characters (cl-19) — and three Latin ones — grouped numerals (cl-24), unit symbols (cl-25), Western characters (cl-27).
Three against three is nine ordered coordinates in each direction, eighteen in all.
§3.8.4's own Note, which is the sentence the `rigid` answer of `adjustment.japanese_latin_expansion_ceiling` rests on, names `漢字等（cl-19）など` in Japanese and expands that to all three Japanese classes in English.
Neither the step nor the Note says whether the ceiling the style answers is asked at all eighteen coordinates or at some subset of them, and `spec/derived/questions.tsv` — the file both engines read for exactly this kind of qualification — carries no scope column at all.
A question with no scope column is a question stated as if it applied everywhere.

**Step (d) names four steps and one purpose.** §E.1's own sentence for the fourth step is that it adds space

> to equalize the spacing of 1st, 2nd, 3rd and 4th steps.

Read at face value that is all four stages, step (a)'s Western word spaces included.
The sentence does not say whether a site that only step (a) could reach — a word space beside cl-26 that Table 6's own cl-26 row does not independently make residual — is one of the sites the fourth step re-levels, or whether "equalize" means only that the amounts the earlier steps already placed are brought to a common level.

## The reading

**The Japanese–Latin ceiling is asked at `(cl-19, cl-27)` and `(cl-27, cl-19)` and nowhere else.** `adjustment.japanese_latin_expansion_ceiling` — `half-em`, `third-em` or `rigid` —
is consulted at those two coordinates.
At the other sixteen stage-two coordinates Table 6's own half em stands, whatever the style answers.
The style question is therefore not a global cap on Japanese-against-Latin expansion; it is a cap on one pair of rows and columns.

**Step (d) re-levels the second and third stages' boundaries and the residual cells, and a Western word space only where Table 6's own cl-26 row makes that boundary residual too.** A first-stage site that is not independently residual is excluded from the fourth step's re-leveling.
Every other site the earlier steps opened is included, with no ceiling applied at this stage.

## Why

**A ceiling that applied at eighteen coordinates would be measured at coordinates Table 6 gives no stage-two amount to.** §3.8.4's stages are read off Table 6, and the eighteen coordinates step (b) names are not eighteen identical cells: the matrix states its own amount and its own stage for each, and the ceiling is a cap on an amount the matrix already placed.
Asking a `third-em` cap at a coordinate whose cell is not the Japanese–Latin half em is asking it of a number that came from somewhere else.
The two coordinates the ceiling is asked at are the two the Note's own example — an ideographic character against a Western character — actually names in both renderings; the other four Japanese-side and Latin-side classes appear only in the step's own enumeration, which is a statement of *which boundaries expand*, not of which of them the style question governs.

The [expansion census](../generated/conformance-summary.md) uses lines with three interior boundaries.
A line that combines a word space with a second or third stage site exposes which sites accept surplus in the fourth step.
The line must leave enough space for the fourth step to run.

**A word space is already at its own maximum when step (a) finishes.** §3.8.4's first step opens a Western word space up to a half em, which is the whole of what that site is permitted.
Handing it more in the fourth step under the heading of "equalize" would take it past the amount step (a) itself capped it at, and the fourth step states no ceiling to re-impose one.
Excluding it keeps the cap the first step stated; including it would make the first step's cap advisory, which §3.8.4 nowhere says it is.
Where Table 6's own cl-26 row makes the boundary residual, the site is in the fourth step for that reason and not as a word space.

## What would change it

A revision of §3.8.4 that names every class pair subject to the ceiling would settle the first question.
A list of the sites eligible for the fourth step in Appendix E.1 would settle the second.

## Related cases

Appendix E.1 prohibits expanding cells marked `1/4–1/2` under Table 5.
The [expansion code](../../crates/jlreq-core/src/pipeline/adjustment.rs) applies the cap after the policy for Japanese and Latin text sets the ceiling.
Applying the cap first would let a later replacement of the ceiling cancel it.
A site with no remaining capacity contributes no space in the fourth step.

Compare `E.1/quarter-em-expansion-expands-under-table-3` and `E.1/quarter-em-expansion-is-withheld-under-table-5` in the [suite](../../crates/jlreq-conformance/suite.ndjson).
The second cluster starts at 1625 units under Table 3 and 2000 units under Table 5.

For consecutive Western characters, the [coverage ledger](../rule-coverage.toml) records two cases for `E.2#11`.
The [reading of the fourth step](western-character-fourth-order-expansion.md) explains how `adjustment.expansion_order` selects between them.
