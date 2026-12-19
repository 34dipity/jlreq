<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Reading: what each of §C.3's levels relaxes, what none of them does, and which tables a reclassified character is read at

- Applies to: the line-breaking round in [`pipeline`](../../crates/jlreq-core/src/pipeline.rs), and the same round in [`engines/ocaml/lib/pipeline.ml`](../../engines/ocaml/lib/pipeline.ml) and [`engines/racket/kinsoku.rkt`](../../engines/racket/kinsoku.rkt)
- Standing: `Adjudicated` for the reach of the reclassification, which narrows the `reclassify` answer to `kinsoku.relaxation_mechanism` — a question whose permission is `contradictory` — makes it the whole of what the loose and strict lists' entry for U+3005 does under that answer, and departs from §E.2 notes 1 to 3 at one coordinate;
  `Adjudicated` for the prohibitions common to every level, which §C.3 states for cl-01 and cl-02 and this reading holds for a warichu's own brackets (cl-28, cl-29) as well;
  `Adjudicated` for what an entry that names a character reaches, which the Japanese text of §C.3 names as a member of a class;
  `Unstated` for the relaxation of an identical pair, which no sentence states, and for what makes two occurrences one character.
  The rest of what a level relaxes is §C.3's own list, read as written.
- JLReq: §C.3, §C.2 notes 1 to 3, 5, 10 and 12, §B.2 notes 14 to 16, §E.2 notes 1 to 3, §3.1.7, §3.1.8, §3.1.10, §3.4.2, Appendix A's opening note, §A.20 to §A.23, §A.28, §A.29, Table 2, Table 6
- Observed by: `just census break`, which asks every class pair at all four levels with one representative character per class;
  cases `C.3/kinsoku-level-very-loose`, `C.3/kinsoku-level-loose`, `C.3/kinsoku-level-strict` and `B.2-note-14/permitted-iteration-mark-reclassifies`, `B.2-note-15/prolonged-mark-reclassifies-as-katakana`, `B.2-note-16/small-kana-reclassifies-by-script`;
  cases `C.2-note-1/iteration-mark-before-a-question-mark/reclassify` and `C.2-note-1/iteration-mark-before-a-question-mark/matrix`, which carry both answers at U+3005, `C.2-note-2/prolonged-mark-after-a-prefixed-abbreviation/reclassify` and `C.2-note-2/prolonged-mark-after-a-prefixed-abbreviation/matrix`, which carry both answers before a prolonged sound mark, and `3.1.8/warichu-opening-bracket-ends-no-line-at-very-loose` and `3.1.7/warichu-closing-bracket-begins-no-line-at-very-loose`, which carry the common prohibitions at a warichu's brackets.
  The `break` census's representatives cannot reach a grouped numeral (cl-24) or a unit symbol (cl-25), two different inseparable characters, the ideographic iteration mark, a character a list names standing in another class, a Wide or Narrow form, a cluster of more than one code point, a construct beside a listed class, or the boundary just inside a warichu's bracket at any level but the default; those coordinates are named below with the input that reproduces each, and several of them are where the reference engines parted.
  `just census relaxation` reaches them: it is the two sweeps the last section describes, made a census every run asks, and this page claims the engines agree only where it looks.

## The silence

§C.3 opens with the prohibitions no level relaxes:

> Note that breaking a line after opening brackets (cl-01) and before closing brackets (cl-02), full stops (cl-06) or commas (cl-07) is prohibited at all levels. Likewise, those rules common to all levels are not listed below.

and then gives each level one sentence and a list:

> Breaking a line is allowed before or after the following character classes (or characters) even though Table 2 prohibits it.

Very loose lists hyphens (cl-03), dividing punctuation marks (cl-04), middle dots (cl-05), "inseparable characters (cl-08) of the same kind", iteration marks (cl-09), the prolonged sound mark (cl-10), small kana (cl-11), prefixed abbreviations (cl-12) and postfixed abbreviations (cl-13).
Loose lists hyphens, KATAKANA MIDDLE DOT, a pair of HORIZONTAL ELLIPSIS and a pair of TWO DOT LEADER, IDEOGRAPHIC ITERATION MARK, the prolonged sound mark, small kana and PERCENT SIGN.
Strict lists IDEOGRAPHIC ITERATION MARK, the prolonged sound mark and small kana.
Very strict relaxes nothing, and applies "no alternate rule explained in §C.2 Notes".

Six things are left open.

- **Whether a list is the whole of what its level relaxes.** Between two ordinary characters, the newspaper level's nine entries cover almost every `not` cell of Table 2 that the common prohibitions leave, and it is tempting to read the list as a description of "everything else".
  It does not cover all of them: `(cl-24, cl-24)`, `(cl-25, cl-25)`, `(cl-25, cl-27)`, `(cl-27, cl-24)`, `(cl-27, cl-25)` and `(cl-27, cl-27)` are `not` in Table 2 and name no listed class.
- **Whether "before or after the following classes" looks at what stands on the other side.** A reference mark (cl-20) is the clearest case: Table 2's cl-20 column is `not` almost throughout, because §3.1.10 says that "line breaks are not allowed before the reference mark".
- **Whether the common prohibitions reach a warichu's own brackets.** The four §C.3 names are a bracket's and a punctuation mark's, and none of them is a warichu's.
  §3.1.8 states the line-end prohibition for both kinds of opening bracket in one sentence — "No line should end with opening brackets (cl-01) or warichu opening brackets (cl-28)" — and §3.1.7 ends its list of what may not begin a line with "warichu closing brackets (cl-29)", after the closing brackets (cl-02) it begins with.
  §3.1.10 also lists the two boundaries, "After warichu opening brackets (cl-28), which open warichu, or before warichu closing brackets (cl-29), which close warichu", among its unbreakable sequences and beside the boundary before a reference mark, which a level does relax.
  Nothing says whether a level that lists the character on the other side of one of those two boundaries — a hyphen at the head of the note, a question mark at its end, a prolonged sound mark under `matrix`, an identical pair at very loose — breaks there.
- **What an entry that names a character reaches.** Loose names four characters where very loose names classes — KATAKANA MIDDLE DOT, the two pairs of leaders, IDEOGRAPHIC ITERATION MARK and PERCENT SIGN — strict names the iteration mark again, and the English gives each by its name alone.
  A character can stand on the line in a class other than the one that holds it in Appendix A: a construct gives each of its characters the class of a reference mark (cl-20), an ornamented character complex (cl-21) or a ruby character complex (cl-22, cl-23), and Appendix A lists U+30FB under unit symbols (cl-25) as well as under middle dots.
  Nothing in the English says whether the entry still reaches the character there, or whether §C.2 note 1, which restates the entry for U+3005, asks a 々 a construct has classed as an ideograph.
- **What "of the same kind" reaches.** [inseparable-character-kind](inseparable-character-kind.md) answers it for cl-08.
  Nothing says whether two occurrences of one character of some *other* class are "of the same kind" for this level, nor what makes two occurrences one character: a fullwidth form beside its Latin counterpart, or two clusters that each hold a letter and a combining mark.
- **Which tables a reclassified character is read at, and what else the entry does.** The same reclassification is stated three times, once per appendix: §B.2 notes 14 to 16 for Table 1, §C.2 notes 1 to 3 for Table 2 and §E.2 notes 1 to 3 for Table 6, each with the instruction to "see the cells for" the new class.
  `kinsoku.relaxation_mechanism` chooses between that reading and §C.3's own "even though Table 2 prohibits it", and neither the notes nor the addendum says how far the first reaches.
  Nor does either say whether, once a caller has taken the notes' reading, an entry of §C.3's lists that names exactly what a note reclassifies — U+3005 at loose and strict, which note 1 names under the same condition — still relaxes the boundaries beside the character on its own account.

## The reading

**The common prohibitions are asked first, of the class each character has.** No level breaks a line after an opening bracket (cl-01) or a warichu's opening bracket (cl-28), or before a closing bracket (cl-02), a warichu's closing bracket (cl-29), a full stop (cl-06) or a comma (cl-07), and no reclassification is applied before asking.
Because they are asked before any level's list, no relaxation reaches these six boundaries from the other side: a level that lists the character beside one of them does not break there, as it does not break after `（` in `（‐` at loose.
The class is the one the character has on the line: a bracket declared `warichu-bracket` is cl-28 or cl-29 where [warichu-bracket-listing](warichu-bracket-listing.md) says it is, and a bracket inside the note keeps its own class, cl-01 or cl-02.
So `前（（注）後`, with a warichu over `（（注）` whose outer brackets are declared `warichu-bracket`, does not end a line after the warichu's opening bracket at very loose, although the two `（` are an identical pair; `前（注？）後`, set the same way, does not begin a line with the warichu's closing bracket at very loose, although that level lists the question mark; and `前（ー注）後` does not end a line after the warichu's opening bracket under `matrix` at any level.
Each of those is set as though the boundary had never been offered.

**A level relaxes what its list names and nothing else, on either side of the boundary, whatever stands on the other side.**

- Very loose: a boundary with a cl-03, cl-04, cl-05, cl-09, cl-12 or cl-13 on either side — U+3005 among the cl-09 characters, whatever `kinsoku.iteration_mark_at_line_head` and `kinsoku.relaxation_mechanism` answer; a cl-10 or cl-11 on either side, through `kinsoku.relaxation_mechanism` as below; and two characters that are both cl-08 and of the same kind under `spacing.inseparable_kind`.
- Loose: a cl-03 on either side; U+30FB KATAKANA MIDDLE DOT, where it is cl-05, on either side; U+2026 followed by U+2026, and U+2025 followed by U+2025, where both are cl-08; U+0025 PERCENT SIGN or its fullwidth form U+FF05, where it is cl-13, on either side; and U+3005 IDEOGRAPHIC ITERATION MARK where it is cl-09, unless `kinsoku.iteration_mark_at_line_head` answers `prohibited`, a cl-10 and a cl-11, all three through the mechanism.
- Strict: U+3005 on the same conditions, a cl-10 and a cl-11, all three through the mechanism.
- Very strict: nothing, and no reclassification either.

*Through the mechanism* means: under `matrix`, the boundary on either side of the character is relaxed; under `reclassify`, no boundary is relaxed on the character's account, and Table 2 is asked at the class §C.2 notes 1 to 3 give it, on both sides of it, as the paragraph on the reclassification below says.

**An entry that names a character reaches it only where the character has, on the line, the class the entry names it in.** Each of the four character entries — KATAKANA MIDDLE DOT, the two pairs of leaders, IDEOGRAPHIC ITERATION MARK and PERCENT SIGN — names a member of a class the very-loose list names whole, and the Japanese text names each as that class's member: 中点類（cl-05）の中点, 分離禁止文字（cl-08）の三点リーダ and 二点リーダ, 繰返し記号（cl-09）の繰返し記号, and 後置省略記号（cl-13）のパーセント.
So U+30FB is relaxed where it is cl-05, a pair of U+2026 or of U+2025 where both are cl-08, U+3005 where it is cl-09, and the percent sign where it is cl-13, and "inseparable characters (cl-08) of the same kind" reaches two characters that are both cl-08.
The class is the one the character has on the line, as it is for the common prohibitions: where a construct gives the character the class of the construct's own characters — a reference mark (cl-20), an ornamented character complex (cl-21), a ruby character complex (cl-22, cl-23) — or the frame or role the caller declared puts it in another class Appendix A lists it in, such as U+30FB as a unit symbol (cl-25), the entry does not reach it, and Table 2 is asked at the class it has.
The character is the one Appendix A lists, read as the classification reads an occurrence: its Wide or Narrow compatibility form is the same entry, so U+FF05 FULLWIDTH PERCENT SIGN is the percent sign, as this page always said, and U+FF65 HALFWIDTH KATAKANA MIDDLE DOT is the middle dot.
§C.2 notes 1 to 3 reach the occurrences the entries they restate reach, under either mechanism: note 1 asks U+3005 as an ideograph only where it is cl-09 on the line, as notes 2 and 3 ask only a cl-10 and a cl-11 as kana.
So `日々` with a `reference-mark` construct over `々`, two full-em characters offered one break on a measure of one em, is an ideograph followed by a reference mark at every level and under every answer to `kinsoku.relaxation_mechanism` and `kinsoku.iteration_mark_at_line_head`, and no level breaks it: Table 2's `(cl-19, cl-20)` is `not`, and no list names cl-19 or cl-20.
`々？` with `emphasis-dots`, `script` or mono `ruby` over `々` stays together under `matrix` at loose and strict, as `日？` does, and `日・` and `日％` with a `reference-mark` construct over the second character stay together at loose.

Everything Table 2 prohibits outside those lists stays prohibited.
Two different grouped numerals `(cl-24, cl-24)`, two different unit symbols `(cl-25, cl-25)`, a unit symbol against a Western character on either side, `(cl-25, cl-27)` or `(cl-27, cl-25)`, a Western character before a grouped numeral `(cl-27, cl-24)`, and two different Western characters `(cl-27, cl-27)` do not break at any level.
U+3033 followed by U+3035 under `spacing.inseparable_kind = member` is one unit at very loose as it is everywhere else, because §C.2 note 5 pairs them and `member` makes them two kinds.
A grouped numeral before a Western character stays together at very loose where `kinsoku.grouped_numeral_before_western` answers `unbreakable`, as it does at every other level: §C.2 note 10 leaves `(cl-24, cl-27)` to that question, and no list names either class, so `1a`, the `1` declared `grouped-numeral` on the half-em frame and the `a` on the proportional frame, is one unit under that answer.
The class on the other side of a relaxed boundary is not consulted: after a middle dot, a line may break before a reference mark at the levels that list the middle dot.
The same holds for every class a construct gives its characters — an ornamented character complex (cl-21), a ruby character complex (cl-22, cl-23) and a warichu's brackets at the note's outer edges, before its opening bracket (cl-28) and after its closing one (cl-29), as well as a reference mark (cl-20) — and for the identical pair below, which is relaxed whatever class either occurrence has.
The two boundaries just inside a warichu's brackets are not of that kind: they are common prohibitions, and the first paragraph holds them before any list is read.

**At very loose, a boundary between two occurrences of the same character is relaxed, whatever their class.** Two identical Western characters (cl-27) may be separated there, and so may two identical grouped numerals (cl-24) or two identical unit symbols (cl-25); two *different* ones may not.
Two occurrences are the same character when the text of the two clusters is identical, code point for code point: the whole of each cluster, however many code points it holds, compared as the caller supplied it, with no Wide or Narrow form read as its counterpart and no normalization.
So `aa`, `11` and `℧℧` are identical pairs, and so are two clusters that each hold `e` and U+0301 COMBINING ACUTE ACCENT, and two that each hold `1` and U+FE0F VARIATION SELECTOR-16.
`ＡA`, `AＡ` and `１1` — a fullwidth form beside its Latin counterpart, in either order, whatever role and frame each is declared with — are two characters, and so are U+00E9 and a cluster of `e` and U+0301, which only a normalization the caller owns would make one.
This is the product's answer and is not stated by §C.3; see "Why".
It does not reach a common prohibition: the warichu's opening bracket and the ordinary one after it in `前（（注）後` are identical, and the line does not end between them.

**`kinsoku.iteration_mark_at_line_head` governs the iteration mark at loose and strict.** Its default, `prohibited` — §B.2 note 14's "follow the principle by applying some sort of line adjustment" — keeps a line from breaking before U+3005 at those levels even though both lists name it, and under that answer the mark is neither reclassified nor relaxed there.
At very loose the mark is relaxed as a member of cl-09, whatever either question answers.

**The reclassification changes the class Table 2 is asked at, and under `reclassify` it is the whole of what the entry does.** Under `reclassify`, at every level but very strict, a prolonged sound mark (cl-10) is asked as katakana (cl-16), a small kana (cl-11) as hiragana (cl-15) or katakana (cl-16) by its own script, and U+3005 that is cl-09 on the line, wherever `kinsoku.iteration_mark_at_line_head` does not answer `prohibited`, as an ideograph (cl-19).
Table 2 is asked at that class on both sides of the character, and at loose and strict the list relaxes neither boundary on the character's account: the entry for U+3005 in those two lists is §C.2 note 1, as the entries for cl-10 and cl-11 are notes 2 and 3.
Under `matrix` a cl-10 or cl-11 keeps its class, U+3005 is asked as an ideograph on the same condition as under `reclassify`, and the list lifts the prohibition at the boundary on either side of the character instead, so Table 2 is never asked beside it and the class it would be asked at changes nothing.

The two answers are observably different on both sides of the character, at loose and at strict.
Before it, Table 2's cl-15, cl-16 and cl-19 columns are blank except after an opening bracket, a warichu's opening bracket and a prefixed abbreviation (cl-12); the first two are common prohibitions, and the third is `not` for a reason that has nothing to do with the character after it.
So `№ー` offered one break on a measure of one em, and `№々` under `kinsoku.iteration_mark_at_line_head = permitted`, stay on one line under `reclassify` and break under `matrix`.
After it, Table 2's cl-15, cl-16 and cl-19 rows are the cl-10, cl-11 and cl-09 rows, `not` before a character of cl-02 to cl-07, cl-09 to cl-11, cl-20 and cl-29.
Under `reclassify` the character therefore ends a line only where the character after it may begin one after a kana or a kanji: before a hyphen (cl-03) and U+30FB at loose, which that list relaxes on their own account, before a cl-10 or cl-11, which the same answer reclassifies, before U+3005 on the same condition, and before any character of a class Table 2 leaves blank there.
It does not end one before a dividing punctuation mark (cl-04), a middle dot (cl-05) other than U+30FB at loose, an iteration mark (cl-09) other than U+3005, a reference mark (cl-20), or, at strict, a hyphen or U+30FB; under `matrix` it does.
`日々？`, three full-em characters offered a break after `日` and after `々` on a measure of two ems under `kinsoku.iteration_mark_at_line_head = permitted` at strict, is set `日` / `々？` under `reclassify` — the mark begins the line, which is what the entry is for — and `日々` / `？` under `matrix`.
`ー？` and `ァ？` part the same way: one line under `reclassify` on a measure of one em, and two under `matrix`.

Tables 1, 3, 4 and 5 state the same cell for cl-09, cl-10 and cl-11 as for cl-19, cl-16 and cl-15 wherever a line without a warichu bracket reaches — they differ only in the line-head column, where `×` and a blank cell both set nothing — so reading them at either class answers the same.
**Table 6 is read at the class the character has**, and that is where this reading departs from §E.2 notes 1 to 3.
Table 6 states `residual` in the cl-09, cl-10 and cl-11 rows against an inseparable character (cl-08) and `0-1/4 stage 3` in the cl-19, cl-16 and cl-15 rows; a U+3005 that begins a line under `kinsoku.iteration_mark_at_line_head = permitted` and is followed by an em dash takes the `residual` share on a justified line, not the third-stage quarter em §E.2 note 1 points at.
Table 6 also differs from the reclassified rows in seven columns — the cl-02 to cl-07 and cl-14 characters *before* the mark — which only a reclassification of every occurrence, not just the one that begins a line, could reach.

## Why

**A list introduced by "the following" is the list.** §C.3 does not say "breaking is allowed everywhere except as follows"; it names what may break "even though Table 2 prohibits it", level by level, and the four levels differ only in their lists.
Reading the newspaper level as "everything but the common prohibitions" would make its list decorative, and it is not quite the same set: the six Table 2 prohibitions above that name no listed class are exactly where the two readings part.
The same argument decides U+3033 and U+3035: the list says "of the same kind", and under `member` those are two kinds, so the entry does not reach them and §C.2 note 5 holds.

**The sentence names the class on one side and says "before or after".** It is stated about the listed class and the break beside it, and it states no exception for the character on the other side.
§3.1.10's rule against a break before a reference mark is one of the prohibitions Table 2 records, and "even though Table 2 prohibits it" is the phrase §C.3 uses for exactly those; §C.2 notes 6, 7, 8 and 13, which make a construct's own characters indivisible, are not about cl-20 at all.
Nor are they about the boundary between any other construct and the character beside it: they hold the characters *inside* an ornamented complex, a ruby complex or a tate-chu-yoko run together, and the boundary outside one is addressed by the construct's class in Table 2 like any other.
A warichu's outer boundaries — before its opening bracket and after its closing bracket — are of that kind too; the two just inside the brackets are not, for the reason the next paragraph but one gives.

**The Japanese text names each character entry as a member of its class.** The English lists "KATAKANA MIDDLE DOT", "Between two consecutive HORIZONTAL ELLIPSIS "…"
and between two consecutive TWO DOT LEADER "‥""
, "IDEOGRAPHIC ITERATION MARK" and "PERCENT SIGN"; the Japanese lists 中点類（cl-05）の中点[・], 分離禁止文字（cl-08）の三点リーダ[…]と三点リーダ[…]の字間，及び二点リーダ[‥]と二点リーダ[‥]の字間, 繰返し記号（cl-09）の繰返し記号[々] and 後置省略記号（cl-13）のパーセント[%] — each the character *of* a class, and each class one the very-loose list names whole.
Loose keeps three of very loose's classes whole, holds four others to the members it names and drops two, and strict keeps two classes and one member, so a character entry is a class's entry narrowed to one member, and it reaches that member where the class would.
A construct's class is not a narrowing of the character's own class but a replacement of it: §A.20 to §A.23 are the characters *in* a reference mark, an ornamented character complex and a ruby character complex (合印中の文字, 親文字群中の文字), whatever those characters are, and Table 2 answers them by the construct.
Table 2 states the same cells for cl-20 to cl-23 as for cl-19 but in two places — the reference mark's column, where no class may break before it, and the `×` cells beside a warichu's brackets — so asking a construct's character at the class a note gives would change nothing except before a reference mark; an entry that relaxes the boundary itself, under `matrix` or at loose, would change more.
The ideal result decides both.
§3.1.10 keeps a line from breaking before a reference mark, and Table 2 records it in the cl-20 column: if note 1 asked the `々` of `日々` as an ideograph when a `reference-mark` construct is over it, the line would break before a character the construct has made part of a reference mark and set it at the next line's head, the one place §3.1.10 keeps a reference mark from.
The reason a level names the iteration mark is §3.1.7's note on the mark at a line head, and a `々` in a reference mark or a ruby complex is not placed by that note but by its construct's class; `kinsoku.iteration_mark_at_line_head`, which publishes §B.2 note 14's ways to set the mark there, asks about the same cl-09 mark.
Likewise a middle dot or a percent sign a construct has classed is set as the construct's character, and a leader under a reference mark is no longer half of the two-em leader the loose entry lets a line divide.
Where U+30FB is a unit symbol (cl-25), which Appendix A lists it as on the half-em frame and the caller declares with the `unit-symbol` role, it is the middle dot inside a unit — the one §3.1.3's note sets with no space of its own — and a unit is what Table 2 keeps whole at `(cl-25, cl-25)`.
The classification's own reading of a character decides the rest: Appendix A's opening note says that "while this document lists U+0028 LEFT PARENTHESIS as a member of opening brackets (cl-01), the compatibility counterpart U+FF08 FULLWIDTH LEFT PARENTHESIS is used in the Japanese context", and [ADR 0008](../adr/0008-classification-is-a-function-of-an-occurrence.md) folds exactly the Wide and Narrow forms for that reason, so the percent sign of the entry is U+FF05 as well as U+0025, and the middle dot is U+FF65 as well as U+30FB.

**A warichu's brackets are brackets, and §C.3 holds a bracket at every level.** §3.4.2 introduces the two classes as brackets and nothing else: 割注を囲む括弧類（以下，割注始め括弧類（cl-28）及び割注終わり括弧類（cl-29）とよぶ）, "the brackets that enclose the warichu, called below warichu opening brackets (cl-28) and warichu closing brackets (cl-29)".
§A.28 and §A.29 list LEFT PARENTHESIS, LEFT TORTOISE SHELL BRACKET and LEFT SQUARE BRACKET and their closing partners, every one of which §A.1 and §A.2 list as cl-01 and cl-02; what sets them apart is §3.4.2's size, twice the note's characters, and its spacing, solid against the text outside the note — which is why they have classes of their own in Tables 1, 3, 4, 5 and 6.
Wherever JLReq states a line-edge prohibition, it states the warichu's bracket in the sentence that states the ordinary one: §3.1.8's whole line-end prohibition is "opening brackets (cl-01) or warichu opening brackets (cl-28)", and §3.1.7's line-head list runs from closing brackets (cl-02) to warichu closing brackets (cl-29).
§C.3's common sentence names "opening brackets (cl-01)" and "closing brackets (cl-02)" and then says "Likewise, those rules common to all levels are not listed below" — このようにすべてのレベルに共通する事項は，以下では示していない, "matters common to every level, *like these*, are not shown below" — which introduces the four it names as instances of what no level varies rather than as the whole of it.
No level's list names a warichu's bracket, and no list names anything §3.1.8 keeps from a line end: every entry of every list is a character §3.1.7 keeps from a line head or one §3.1.10 keeps with its neighbor, so §3.1.8's rule is common to every level in the only form §C.3 states anything, by being left out, and its second half is cl-28.
The one way a level could reach the boundary after cl-28 is from the other side, as "whatever stands on the other side" allows at a reference mark; but the same route would reach the boundary after cl-01 — `（‐` at loose — and §C.3 closes it there in so many words.
The ideal result says the same.
A line that ends with a warichu's opening bracket sets a bracket twice the note's size at the line end with nothing inside it, and begins the next line with the note's two sublines and no bracket before them; a line that begins with the closing bracket is the mirror.
That is the "odd appearance" §3.1.7 and §3.1.8 give as the reason for both prohibitions, in a stronger form than for cl-01 and cl-02, because the bracket spans both of the note's lines.
§3.4.3, which is where a note meets a line break, speaks only of how the note's own text is divided between the two lines — 文字列の配置順序及びそれぞれの割注の行長, the order of its strings and the length of each of its lines — and never of a bracket standing on a line without it.
The reference mark is different, and this reading still relaxes the boundary before one.
Its rule is §3.1.10's alone, and §3.1.10 calls it "a matter of style" (これは体裁上の問題による); §3.1.10's unbreakable sequences are one of the three kinds of rule §C.3 says have "several conventions", and the reference mark's is stated nowhere else.
The warichu's two boundaries are in §3.1.10 as well, but they are also §3.1.7's and §3.1.8's, as a line-head and a line-end prohibition in the sentences that state cl-02's and cl-01's, and §C.3 varies neither of those for a bracket.
Table 2 agrees in its own way: it marks `×` — "not allowed due to line breaking rules or other restrictions" — at `(cl-28, cl-02)` to `(cl-28, cl-07)` and `(cl-28, cl-09)` to `(cl-28, cl-11)`, the characters §3.1.7 keeps from a line head, because the character after the warichu's opening bracket stands at the head of the note's first line, which §C.2 notes 1 to 3 call "the head of an inline cutting note"; and it marks `(cl-01, cl-29)` the same way, because the character before the closing bracket ends the note's last line.
A level that lets a prolonged sound mark begin a line lets it stand there; under `reclassify` it is then katakana, `(cl-28, cl-16)` is `not`, and the note keeps its bracket.
Whether the line may end after the bracket is not a question about the prolonged sound mark, and `matrix` is not an answer to it.

**Under `reclassify`, the entry for U+3005 is note 1, as the entries for cl-10 and cl-11 are notes 2 and 3.** Strict's list is exactly "IDEOGRAPHIC ITERATION MARK", "Prolonged sound mark (cl-10)" and "Small kana (cl-11)" — the three things §C.2 notes 1 to 3 reclassify, in the same order, each note under the condition that the character "is allowed to appear at the line head".
Very strict, the level below it, is defined as the one where "no alternate rule explained in § C.2 Notes is applied", so the step from very strict to strict is those notes being applied, and strict's list is the list of what they apply to.
`reclassify` is the answer that reads the step that way: `kinsoku.relaxation_mechanism`'s own evidence for it is note 1's "the character shall be treated as a member of the ideographic character (cl-19) class", and note 1's parenthesis says what that means for every boundary beside the mark — "For how it behaves in combination with other character classes, see the cells for ideographic characters (cl-19)."
The product reads the entries for cl-10 and cl-11 that way under `reclassify` — `№ー` stays together, and so does `ー？` at strict — and relaxing the boundaries beside U+3005 on top of note 1 made one answer mean two things in one list of three entries.
The ideal result says the same.
The reason a level names the mark is §3.1.7's first note, that "not a small number of books adopt a less strict set of rules which allow IDEOGRAPHIC ITERATION MARK "々" … to start a line" — the mark at a line head, and nothing else.
Relaxing the boundary *after* the mark as well let a line at strict, the default level for general books, begin with a question mark, a colon, a hyphen, a hiragana iteration mark or a reference mark, every one of which §3.1.7 or §3.1.10 keeps from a line head and none of which strict relaxes; and it let the mark begin a line after a prefixed abbreviation, which §3.1.10 holds to what follows it.
Under `reclassify` each of those boundaries is decided as it is after a kanji, which is what the mark stands for: §3.1.7's note gives, as the third way, setting a line-head mark as the kanji it repeats, 家 at the line end and 家 at the next line's head for 家々.
`matrix` is §C.3's own sentence read for all three entries alike, and under it the mark relaxes both boundaries, as a prolonged sound mark and a small kana do; that is the answer a caller who asks for it has chosen.

**The iteration-mark question is the more specific statement.** §B.2 note 14 gives three ways to treat U+3005 at a line head and the question publishes them; §C.3 names the mark in two of its lists.
Where the caller has chosen the first way — the line is adjusted rather than begun with the mark — a level that names the mark cannot undo that choice without making the question answer nothing.
At very loose the mark is relaxed as a member of cl-09, the class the list names, and not as U+3005, which that list does not name; and it is relaxed so under either answer to `kinsoku.relaxation_mechanism`, because no note reclassifies that class — ゝ, ヽ, 〃 and the rest stay cl-09 whatever a caller answers — so the entry is §C.3's own and reaches every member.
Reading U+3005 as cl-19 there would hold it before a reference mark where ゝ breaks, and a level that relaxes more would relax the one mark the stricter levels already relax less than its siblings.

**The identical pair is the part of this reading with no textual support.** The only entry §C.3 states about a *pair* is "inseparable characters (cl-08) of the same kind", and the product answers "the same kind" for any two identical characters of any class, because an identical character is certainly its own kind.
The one sentence that would have to yield is §C.2 note 12, "There is no line break opportunity between two consecutive Western characters (cl-27)", which the very-loose list does not name; a repeated character is not a Western word, which is the unit note 12's second sentence is about, and that is the strongest argument for the product's answer.
It is not a strong one, and this is the reading most likely to change.
Because the answer rests on nothing but the certainty that a character is its own kind, it reaches only where that certainty holds, and it departs from note 12 and Table 2 at as few coordinates as that allows.
The certainty is the text's: two clusters with the same code points are set as the same character, and the reader sees one character repeated.
The cluster is the unit, because it is the unit a line is made of and the unit Table 2 is asked about, so `e` with U+0301 is one character however it is encoded, and two of them in a row are a repeated character exactly as two U+00E9 are; comparing single code points would set the same letters differently by the form they were stored in.
A Wide or Narrow form is a different character here, although the classification reads it as its counterpart.
Appendix A's opening note gives the reason the counterparts are encoded apart — "because of the typographic difference among scripts with respect to base line position as well as width and glyph design, the same set of punctuation marks usually do not fit to both Latin and Japanese text" — and a fullwidth `Ａ` beside a Latin `A` is two designs at two widths, not one character repeated; that they are one member of a class is what the classification's folding says, and two members of one class are exactly what note 12 holds together.
Normalization is the caller's, as [ADR 0003](../adr/0003-layer-above-icu4x.md) and [compatibility-ideographs](compatibility-ideographs.md) record for the classification, so U+00E9 beside `e` with U+0301 is two texts until the caller makes them one.

**The notes describe a line head, and Table 2 is the table that decides where one falls.** §C.2 notes 1 to 3 and §E.2 notes 1 to 3 all begin with the condition that the character "is allowed to appear" at a line head, §B.2 notes 14 to 16 state the same condition, and a character appears at a line head by a line breaking before it — the one boundary Table 2's cell decides.
Table 1's cells agree at every coordinate a line can reach, so the question there has no observable answer.
Table 6 has no line-edge axis at all ([ADR 0021](../adr/0021-table-6s-expansion-belongs-to-the-boundary.md): its expansion belongs to a boundary, addressed by the class pair alone), and the product reads the cell by the class the character carries.
§E.2 notes 1 to 3 say otherwise for the one Table 6 coordinate a line-head mark reaches, and this reading records that departure rather than arguing it away: it is what the product answers, and it is the part of this reading a correction would move first.

## What would change it

A statement in §C.3 that a level's list is illustrative would reverse the second reading; the concrete evidence would be a case at `(cl-25, cl-27)` under `very-loose` carrying both answers.

A statement that §C.3's common prohibitions are exactly the four it names, or a level whose list named a warichu's bracket, would reverse the first reading at cl-28 and cl-29; the cases `3.1.8/warichu-opening-bracket-ends-no-line-at-very-loose` and `3.1.7/warichu-closing-bracket-begins-no-line-at-very-loose` would move, each to a line broken just inside the note.

A statement that a level's entry for U+3005 relaxes the boundaries beside the mark even where the notes' reclassification is applied — for instance a note 1 that said "in addition to" §C.3 — would reverse the reach of `reclassify` at the mark, and `C.2-note-1/iteration-mark-before-a-question-mark/reclassify` would move to `matrix`'s answer.

A statement that an entry naming a character reaches it whatever class a construct or a declared role gives it — an English list read without the Japanese text's （cl-05）の and its three siblings — would reverse the reach of the character entries: `日々` with a `reference-mark` construct over `々` would break at loose, strict and very loose under either mechanism wherever `kinsoku.iteration_mark_at_line_head` does not answer `prohibited`, as every engine did before this page settled it.

Narrowing the identical-pair relaxation to cl-08, which is what §C.3 states, would change the identical-pair reading and move the answers at `(cl-24, cl-24)`, `(cl-25, cl-25)` and `(cl-27, cl-27)`.
Reading its two sides through the Wide and Narrow folding would make `ＡA`, `AＡ` and `１1` identical pairs, and comparing single code points would hold two clusters of `e` and U+0301 together.
Applying §E.2 notes 1 to 3 to a line-head mark would change the last reading at the `(cl-09, cl-08)`, `(cl-10, cl-08)` and `(cl-11, cl-08)` rows.
Each is a change to the product rather than a new reading, and each needs a case pinned before it.

The suite carries `kinsoku.relaxation_mechanism`'s two answers twice: `日々？` above, at the boundary after the iteration mark, and `日№ー`, three full-em characters offered a break after `日` and after `№` on a measure of two ems, at the boundary before a prolonged sound mark.
`日№ー` is set `日` / `№ー` under `reclassify`, because the mark is katakana there and Table 2 keeps a prefixed abbreviation with the katakana after it, and `日№` / `ー` under `matrix`, because the level lifts the prohibition beside the mark (`C.2-note-2/prolonged-mark-after-a-prefixed-abbreviation/{reclassify,matrix}`).
[policy-answers-without-a-case](policy-answers-without-a-case.md) records how the question came to be named.

**Where the reference engines disagree.** The censuses reach none of the following: the `break` census's representatives stand for a whole class, and none of them is a grouped numeral, a unit symbol, a second inseparable character, U+3005, a Wide or Narrow form or a cluster of more than one code point; the `policy` census asks the other answers of every question but builds no construct; and the census that builds constructs asks no level but the default.
Each input is one allowed break at the boundary named, on a measure too narrow for both sides of it.

Three groups were settled from §C.3's own lists, as argued above, and not by the count of engines.
At each of them the Rust and OCaml engines answered alike, and the Racket engine answered otherwise until it was corrected from this page.

- At very loose, five of the six coordinates "The silence" names as prohibited by Table 2 and listed at no level, all but `(cl-27, cl-27)`: the Rust and OCaml engines keep the pair together, and the Racket engine breaks it.
  At that level the Racket engine relaxed every prohibition but the common ones and those of the classes a construct gives (cl-20 to cl-23, cl-28 and cl-29), and held only two different Western characters together, by §C.2 note 12; that is the "everything but the common prohibitions" reading "Why" argues against.
  Each input is two characters of 500 units on the 1000-unit em and a measure of 500:
  - `(cl-24, cl-24)` — `12`, each digit declared `grouped-numeral` on the half-em frame;
  - `(cl-25, cl-25)` — `℧Ω`, each declared `unit-symbol` on the proportional frame;
  - `(cl-25, cl-27)` and `(cl-27, cl-25)` — `℧a` and `a℧` on the proportional frame, the `℧` declared `unit-symbol`;
  - `(cl-27, cl-24)` — `a1`, the `a` on the proportional frame and the `1` declared `grouped-numeral` on the half-em frame.

  The same inputs agree in all three engines at every other level, and at very loose they agree where the two characters are identical — `11`, `℧℧` and `aa` break, by the identical-pair reading above — and at two different Western characters, `ab`, which none of them breaks.
- U+3033 then U+3035 at very loose under `spacing.inseparable_kind = member`: the same split.
- A boundary Table 2 prohibits between a construct's own class and a character the level relaxes on its own account — a class or character the level lists, U+3005 at loose and strict under `matrix` where `kinsoku.iteration_mark_at_line_head` does not answer `prohibited`, U+3005 at very loose as a cl-09 character (where the construct comes first under `reclassify` and that question does not answer `prohibited`, Table 2 is asked at cl-19, which leaves the boundary blank, and all three break), a cl-10 or cl-11 under `matrix`, or at very loose the same character as the construct's own: the Rust and OCaml engines break, and the Racket engine, which exempted every class a construct gives from every level, did not.
  The construct is a reference mark (cl-20), an ornamented character complex (cl-21, which `script` and `emphasis-dots` both make), a ruby character complex (cl-22 or cl-23), or a warichu, at the boundary before its opening bracket or after its closing bracket.
  Each input is two full-em characters on a measure of one em unless it says otherwise:
  - `・日` with a `reference-mark` construct over `日`, at loose and very loose;
  - `日‐` with mono ruby over `日`, at loose;
  - `№日` with `emphasis-dots` over `日`, at very loose;
  - `日ー` with a `script` construct over `日`, under `matrix` at strict;
  - `日日` with a `reference-mark` construct over the second `日`, at very loose;
  - `№（字字）後` with a warichu over `（字字）`, its brackets declared `warichu-bracket`, a measure of two ems and the break before `（`, at very loose;
  - `前（字字）‐`, set the same way with the break after `）`, at loose.

Two more were recorded here as disagreements until the readings above settled them — the first from §C.2 note 1 and the list it restates, the second from §3.1.7, §3.1.8 and §3.4.2 — and at both the Racket engine's answer is the one the readings give.
Until the revision that settled them the Rust and OCaml engines broke at every input below, and both are corrected from this page; an engine that still does is the one to correct.

- U+3005 under `reclassify` at loose and strict, with `kinsoku.iteration_mark_at_line_head` answering `permitted` or `replaced`, at every boundary beside the mark that Table 2 prohibits for an ideograph and that the other character does not relax: no break.
  That is the boundary before the mark after a prefixed abbreviation, `№々`, and the boundary after it before a hyphen at strict (`々‐`), a dividing punctuation mark (`々？`), a cl-05 character — other than U+30FB at loose (`々：`, and `々・` at strict) — another iteration mark (`々ゝ`), or a reference mark (`々日` with a `reference-mark` construct over `日`) — each two full-em characters on a measure of one em.
  Under `matrix` every one of them breaks, and at very loose every one of them breaks under either answer.
- The boundary just inside a warichu's brackets — after its opening bracket (cl-28) or before its closing bracket (cl-29) — whatever stands on the other side: no break at any level.
  Each input is a warichu over the bracketed part, its brackets declared `warichu-bracket`, full-em characters throughout, a measure of two ems and the one break named: `前（ー字）後` and `前（字ー）後` under `matrix` at every level but very strict; `前（‐字）後` and `前（字‐）後` at loose and very loose; `前（（字）後`, `前（々字）後`, `前（字？）後` and `前（字））後` at very loose — the break after `（` where the named character follows it, and before `）` where it precedes it.
  The warichu's outer boundaries are the settled item above and still break where a level relaxes the character outside the note.

A later sweep found three more, which the readings on what an entry reaches and on the identical pair now settle, and at each of them one side's answer is the reading's; every engine is corrected from this page.

- The identical pair's "same character", at very loose.
  Each input is two clusters of 500 units on the proportional frame, under no role and under `grouped-numeral` and `unit-symbol` alike, and a measure of 500.
  The Racket engine compared the keys its classification folds, and broke `ＡA`, `AＡ`, `１1` and `1１`, and `E` with U+0301 beside `Ｅ` with U+0301; the reading holds each together, as the Rust and OCaml engines did.
  The Rust and OCaml engines compared single code points, and held two clusters of `e` and U+0301, and two of `1` and U+FE0F, together; the reading breaks each, as the Racket engine did.
- An entry that names a character, where the character does not have the entry's class.
  At loose, `……` and `‥‥` with a `reference-mark` construct over the second character, and at very loose under `spacing.inseparable_kind = mark-family`, `〳〵`, `〴〵`, `〵〳` and `〵〴` with a `reference-mark` construct over the second character, each two full-em characters on a measure of one em: the Rust and OCaml engines relaxed the boundary by its code points and broke it, and the Racket engine, which asked both characters to be cl-08, held it, which is the reading's answer.
- U+FF65 HALFWIDTH KATAKANA MIDDLE DOT at loose, as `日･`, `･？` and `･ゝ`: the Racket engine read it as U+30FB, as its classification does, and broke each, which is the reading's answer; the Rust and OCaml engines named U+30FB alone and did not.

One last coordinate exposed a transcription-reader defect rather than another silence in the specification: at strict, `1%` on the proportional frame with both clusters declared `unit-symbol` broke in the Rust and OCaml engines and stayed together in Racket.
Appendix A lists U+0031 under cl-25 with the Remarks cell `half-width or proportional`, so the role selects cl-25 there; it does not list U+0025 under cl-25, so the same role promotes nothing and the percent sign remains cl-13.
Table 2 permits `(cl-25, cl-13)`, while Racket had recognized only the 834 Remarks cells spelled `proportionally-spaced`, left `1` in cl-27, and then correctly applied §C.2 note 11 to the wrong class pair.
The Racket reader now recognizes the common stem of both English spellings, the public case `3.9.2/unit-symbol-role-observes-proportional-remark` holds the result, and the census asks this pair and every other pair below under all three role declarations.

At some coordinates the three engines agreed and the reading moves all three, because each of them reached a character a construct had classed by its code point.
At every one of them all three engines broke, and none does now; each input is two full-em characters on a measure of one em.

- U+3005 under a `reference-mark` construct, at loose, strict and very loose wherever `kinsoku.iteration_mark_at_line_head` does not answer `prohibited`: before the mark after any character Table 2 lets a reference mark follow, `日々` among them, under either mechanism, and after it before a character Table 2 keeps from a line head after an ideograph, `々？` among them, under `matrix`.
- U+3005 under `emphasis-dots`, `script` or mono `ruby`, at loose and strict under `matrix` on the same condition: `№々`, and `々？`, `々：`, `々ゝ`, `々・` and `々･`, and `々‐` at strict.
- U+30FB, U+FF05 and U+0025 under any of the four constructs at loose, under every answer: after a prefixed abbreviation, `№・`, and before `？`, `：`, `ゝ` or `々`, `・？` among them; and under a `reference-mark` construct, after any character Table 2 lets a reference mark follow, `日・`, `日％` and `日%` among them.

**The sweeps, and the census they became.** Every request of both is one allowed break between two characters, or at a warichu's bracket, asked at every level, under both mechanisms wherever the level admits `reclassify`, and under all three answers to `kinsoku.iteration_mark_at_line_head`.
The first, under the default `spacing.inseparable_kind`, asked U+3005 and a prolonged sound mark beside fourteen characters, both sides of each of a warichu's brackets, and each construct beside those characters.
The second, under both answers to `spacing.inseparable_kind`, asked sixteen characters — U+30FB and U+FF65, U+2026, U+2025, U+3005, U+0025 and U+FF05, the three vertical kana repeat marks, U+2014, a prolonged sound mark, a small kana, a hiragana iteration mark, a hyphen and a question mark — before and after each of seventeen neighbors, bare and with a `reference-mark`, `emphasis-dots`, `script` or mono `ruby` construct over either character; twenty pairs of clusters on the proportional frame under no role, `grouped-numeral` and `unit-symbol`: identical and different letters and digits, fullwidth forms beside their counterparts in either order, precomposed and decomposed accented letters, a digit with a variation selector, and `1%`; and three full-em pairs, among them U+3000 beside U+0020.
Once each engine was corrected from this page the three answered every request of both alike.

Both were scripts outside the tree, and `just census relaxation` asks what they asked on every run.
Its sides are sixty-five: two characters of every class the sweeps asked, where a class has two it tells apart, and one of each other; U+30FB, U+FF65 and U+FF1A among the middle dots, U+2014, U+2026, U+2025 and the three vertical kana repeat marks among the inseparable characters, U+3005, U+30FC, a small kana of each script, U+0025 on both the full-em and the proportional frame and U+FF05; an ideograph under a reference mark, a script, emphasis dots and each kind of ruby; U+3005 under a reference mark, a script, emphasis dots and mono ruby; and U+30FB, U+FF05, U+0025, U+2026, U+2025, U+3035, U+30FC and U+30A1 under a reference mark, U+30FB under emphasis dots too.
Each side is set before and after every side, one allowed break between them on a measure as wide as the wider, at every level, under both mechanisms wherever the level admits `reclassify`, under all three answers to `kinsoku.iteration_mark_at_line_head` where one side holds U+3005, under both answers to `spacing.inseparable_kind` where one holds a vertical kana repeat mark, and under both answers to `kinsoku.grouped_numeral_before_western` where a grouped numeral comes first.
The census also sets the twenty pairs of clusters above on the proportional frame under no role, `grouped-numeral` and `unit-symbol`, and every side without a construct just inside and just outside each of a warichu's brackets.
All three engines answer every break it asks alike; where they part is the geometry of a warichu whose note ends with a full stop or a Western word space, which [stacked-structure-geometry](stacked-structure-geometry.md) settles.
A coordinate the census does not reach is not claimed here.
