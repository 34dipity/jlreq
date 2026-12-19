<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Finding: two policy questions the published suite did not carry, and why each one

- Applies to: `spec/derived/questions.tsv`, `crates/jlreq-conformance/suite.ndjson`,
  `jlreq_core::style`
- Standing: `Adjudicated` — the suite's own rule stands, and these two are named now rather than quietly missing
- JLReq: §C.3, §C.2#1, §3.8.4, §B.2#6, §C.2#10, §3.8.2

## The rule this is measured against

[`docs/decisions/README.md`](README.md) says the conformance suite must carry every reading here with *all* of its answers, not only the one this project takes.
`spec/derived/questions.tsv` inventories twenty-three places JLReq permits more than one, and for a long time the suite named thirteen of them and used one of the five published presets.

It now names **twenty-three** of the twenty-three policy questions and uses **all five presets**.
Adding presets and answers has found a defect every time.
`spacing.line_end_full_stop_comma = jis`: the Racket engine read it as "solid after a full stop *and* a comma", where §B.2 note 6 states in so many words that JIS X 4051 keeps a half em after the full stop and sets only the comma solid.
`adjustment.preference = even-texture`: the Racket engine did not read the question at all, so it answered every paragraph as `least-adjustment`.
Neither was reachable by the census, because every census kind that existed then composed under `jlreq-2020`; the `policy` census this cycle added is the one that asks other answers at scale.

None remains, and the two that stood here last are the clearer stories.

## Resolved: `adjustment.expansion_order` chose nothing, and now chooses

This page said the enum was public, that `Policy::with` accepted it, and that **no line of `jlreq-core` read it** — a knob that turned and did nothing, which `crates/jlreq-core/tests/style_sensitivity.rs` found on its own and [expansion-ladder-scope](expansion-ladder-scope.md) called what it was: a defect in the derivation rather than a reading.
The conclusion drawn from it, here and in `docs/conformance-deferrals.toml`, was that a case could not be written until "a coordinate exists that tells them apart".

The coordinate existed.
§3.8.4 step (d)'s own Note and §E.2 note 11 are the only two sentences in JLReq that discuss a fourth-order opportunity between two consecutive Western characters (cl-27), and they are about each other: one says the layout processing system decides, the other says what deciding *yes* looks like.
What was missing was the question being *addressed* to that coordinate — the identical sentence the `E.2#4` entry made before `spacing.inseparable_kind` gave note 4's alternative a policy-selectable home.
[western-character-fourth-order-expansion](western-character-fourth-order-expansion.md) is the reading, `E.2-note-11/two-western-characters/{table-six-leaves-the-space-closed,
fourth-order-opportunity-opens}` publish the pair, and the three engines agree across the whole census. Every profile answers `jis`, which is Table 6's own blank cell, so nothing that was composed before composes differently now.

## Resolved: `kinsoku.relaxation_mechanism` had inputs and no case, and now has one

§C.3 relaxes the ideographic iteration mark (U+3005), a prolonged sound mark (cl-10) and a small kana (cl-11) at a line head, and `Question::RELAXATION_MECHANISM` asks *how*: `reclassify` treats the character as the class §C.2 notes 1 to 3 give it — an ideograph (cl-19) for the mark, the kana of its own script (cl-15 or cl-16) for the other two — and `matrix` relaxes the prohibition on either side of the character where it stands.
`questions.tsv` records the permission as `contradictory`, which is the document stating one rule twice in ways that are not equivalent.

This page said for a long time that the two answers were the same answer: that both make the same boundary legal, and that every coordinate of all six generated tables is identical for cl-10 against cl-16, cl-11 against cl-15, and cl-11 against cl-16.
Neither half holds, and the answers part on both sides of the character.
Before it, Table 2's cl-10 and cl-11 columns state `not` almost throughout, which is the line-head prohibition both answers lift, and the cl-15 and cl-16 columns are blank almost throughout — except after a prefixed abbreviation (cl-12), which is `not` before a kana as well, for a reason that has nothing to do with the kana.
`reclassify` asks Table 2 at `(cl-12, cl-16)` and keeps `№ー` together; `matrix` lifts the prohibition at the boundary because a cl-10 or cl-11 stands on it, and breaks.
After it, Table 2's rows for the old and the new class are identical, `not` before a closing bracket, a hyphen, a dividing punctuation mark, a middle dot, a full stop, a comma, an iteration mark, a prolonged sound mark, a small kana, a reference mark and a warichu's closing bracket; `reclassify` asks those cells and keeps `ー？` together at `loose` and at `strict`, and `matrix` breaks it, because it relaxes the boundary on either side of the character.
Table 6 differs in eight columns and one row as well, which no answer to this question reaches, because the product reads Table 6 at the class a character has.
[line-break-relaxation-reach](line-break-relaxation-reach.md) is the reading all of this rests on.

Nothing at the iteration mark could tell the two answers apart until now: the product relaxed the boundaries beside U+3005 under both of them.
[line-break-relaxation-reach](line-break-relaxation-reach.md) now reads the entry for U+3005 at `loose` and `strict` as §C.2 note 1 under `reclassify`, as the entries for cl-10 and cl-11 are notes 2 and 3, and the mark parts the two answers the way they do.
`C.2-note-1/iteration-mark-before-a-question-mark/reclassify` and `C.2-note-1/iteration-mark-before-a-question-mark/matrix` carry both: `日々？`, three full-em characters offered a break after `日` and after `々` on a measure of two ems under `kinsoku.iteration_mark_at_line_head = permitted`, is set `日` / `々？` under `reclassify` and `日々` / `？` under `matrix`.

The coordinate where the answers part *before* a prolonged sound mark or a small kana is `№ー`, and the suite carries it now: `C.2-note-2/prolonged-mark-after-a-prefixed-abbreviation/reclassify` and `C.2-note-2/prolonged-mark-after-a-prefixed-abbreviation/matrix` set `日№ー`, three full-em characters offered a break after `日` and after `№` on a measure of two ems, as `日` / `№ー` under `reclassify` and `日№` / `ー` under `matrix`, and all three reference engines answer both alike.
`№ァ` and `№ぁ` answer the same way, and at `loose` as at `strict`; at `very-loose` both answers break, because that level lists cl-12, and `very-strict` relaxes nothing and excludes `reclassify`.
The `relaxation` census asks all of them at every level.
The gap this question was is the same kind as the three below — an input nobody had written down — and not the kind this section used to claim.

## The three that were here, and the inputs that were missing

`adjustment.preference`, `adjustment.japanese_latin_expansion_ceiling` and `kinsoku.grouped_numeral_before_western` were listed here as "a behavior and no input found", after a generated sweep of candidate paragraphs turned up nothing.
That sweep was wrong three different ways, and each one is worth recording, because "the search found nothing" is the easiest wrong answer to accept in this repository.

| question | why the sweep missed it | the input that works |
| --- | --- | --- |
| `kinsoku.grouped_numeral_before_western` | it asked at the wrong coordinates: a grouped numeral is cl-24 only on the half-em frame with the role stated, and a Western character cl-27 only on the proportional one. The sweep used an ideograph and an ASCII letter on the full-em frame, which is a coordinate the answer never reaches | `C.2-note-10/grouped-numeral-before-western/{breakable,unbreakable}` — `1A` on a measure of half an em, with the one boundary offered: one answer wraps, the other keeps them together and overruns |
| `adjustment.japanese_latin_expansion_ceiling` | the same coordinate error, and then a second one. With one expansion site on the line, §3.8.4 step (d) hands the remainder straight back to the boundary step (b) just capped — "a，b，cに加え" — so `half-em` and `third-em` reach the same total and only `rigid`, which takes the boundary out of the expansion entirely, differs. The line needs a **second** site for the two ceilings to distribute differently | `3.8.4/japanese-latin-expansion-ceiling/{half-em,third-em,rigid}` — `※"※※"` with a mandatory break, one Japanese/Latin boundary and one ordinary step-(c) boundary on the same non-last line |
| `adjustment.preference` | it searched for a difference the doubling alone can never produce. Doubling every non-last line's square scales two arrangements equally; the two answers can only order them differently across a term the doubling does **not** scale — a discretionary break, a widow, the last line's own square. The input has to be engineered against that arithmetic rather than swept for | `3.8.2/adjustment-preference/{least-adjustment,even-texture}` — three clusters of 11900, 1 and 500 on a measure of 12000 at 1000 to the em, where the two arrangements' non-last shortfalls, counted in parts, 720 to the em, square to values 143 apart and their last lines' to values 16,559 apart ([line-break-cost](line-break-cost.md)) |

The decision trace is what turned the second one from a sweep into a derivation: `expand.site` reported `cap: Some(84)` under `third-em` and `expand.residual` then reported `sites: 1,
amount: 66` at the same boundary, which says in two lines why the two ceilings could not be told apart and exactly what the input was missing.

Writing the cases immediately found a second Racket defect of the same shape as the first:
`line-cost` never read `adjustment.preference`, so that engine answered every paragraph as `least-adjustment`.
Two engines out of three had the question; nothing could see the third,
because nothing had ever asked.

## What would change this

For §1, an implementation of the two expansion orders, at which point the case is ordinary.
For §2, a revision of §C.2 note 1 that let a level's entry for U+3005 relax the boundaries beside the mark on top of the reclassification would move `C.2-note-1/iteration-mark-before-a-question-mark/reclassify` to `matrix`'s answer, and a revision of JLReq that gave `(cl-12, cl-15)` and `(cl-12, cl-16)` a blank cell would remove the coordinate `№ー` stands on and move `C.2-note-2/prolonged-mark-after-a-prefixed-abbreviation/reclassify` to `matrix`'s answer.
