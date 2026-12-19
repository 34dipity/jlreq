<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Reading: what §3.1.6's one em after a sentence-final mark is made of

- Applies to: [`pipeline`](../../crates/jlreq-core/src/pipeline.rs) (`ordinary_boundary_space_after_with_style`, `is_sentence_final_one_em`, `sets_nothing_at_a_line_head`, `effective_cluster_advance_on_line_without_ruby`)
- Standing: `Unstated` for the four silences below.
  There is no policy question here — `spec/derived/questions.tsv` inventories none at this coordinate — so what is published is one reading and the alternatives it declines, not a selectable pair.
- JLReq: §3.1.6, §3.1.6 note 1, §B.1, §3.2.2
- Measured by: `3.1.6/sentence-terminator-inserts-one-em`, `3.1.6/sentence-terminator-space-is-withdrawn-at-wrap`, `3.1.6/sentence-terminator-one-em-is-the-authors-ideographic-space`, `3.1.6/sentence-terminator-one-em-is-not-carried-to-the-next-line-head`, `3.8.3/nothing-before-the-line-head/middle-dot-after-a-line-head-one-em`, `3.8.4/nothing-before-the-line-head/no-space-opens-after-a-line-head-one-em`, and the `spacing` and `break` censuses' own `sentence-terminator` variants across every ordered class pair

## The silence

§3.1.6's main body, and the first of its Notes, quoted from `spec/snapshot/index.html`:

> Basically, add no spacing before dividing punctuation marks (cl-04) at the end of a
> sentence and add one em spacing after them (see Figure 73). However when a closing
> bracket (cl-02) follows right after the dividing punctuation mark, add no spacing after
> the dividing punctuation mark and add half em spacing after the closing bracket (see
> Figure 73).

> Note: Many implementations use full-width ideographic space (cl-14) for the one em
> spacing to be appended after dividing punctuation marks (cl-04).

and, of a mark that reaches the end of a line:

> If the line length is 13 character widths and a dividing punctuation mark (cl-04) occurs
> in the 13th character position, no spacing should be appended after it. In addition, do
> not carry over the one em space usually appended after the dividing punctuation marks to
> the line head of the next line; the line in this case should be set tentsuki.

Four things are not stated.

1. **Whether the one em is a total or a term.** Table 1 states an amount at ten coordinates a cl-04 mark touches, and Table 1 has no axis for the role: the matrix has one cl-04 row for a mark at the end of a sentence and for one in the middle of one alike.
   The main body does not say whether its one em replaces what the cell states at the same adjacency, adds to it, or takes whichever is larger.
2. **What the composer owes when the author already wrote the character.** The Note says implementations use cl-14 *for* the em.
   It does not say what an implementation should do when the stream it is handed already holds one — whether the character is the em, or a second em beside the composer's own.
3. **What "do not carry over the one em space" means when the em is that character.** A space a composer synthesizes disappears at a line boundary by not being synthesized.
   A character does not disappear by itself, and §3.1.6 says the next line is set tentsuki rather than indented by one em.
4. **Whether a role inside a stacked construct governs the outer line.** A sentence-final mark can be the last cluster inside a warichu, furiwake or tate-chu-yoko run while an ideographic space is the next cluster of the paragraph on the outer line, and JLReq does not define a scope for the protocol's occurrence role.

## The reading

**1. The one em is the whole space at that boundary, and it replaces Table 1's cell.** A sentence-final mark's own boundary is answered by §3.1.6 and by nothing else:
`ordinary_boundary_space_after_with_style` returns the mark's own inline em and never consults `table_one_space` at that boundary, and the two reference engines do the same (`ordinary_boundary_space_after` in `engines/ocaml/lib/pipeline.ml`,
`sentence-terminator-override` in `engines/racket/spacing.rkt`).
Where §3.1.6 names its own exception — a closing bracket (cl-02) right after the mark — the space is zero, and the half em §3.1.6 moves to the far side of the bracket is the half em the bracket already carries after itself, so nothing has to be added there for the section's second sentence to hold.

**2. An ideographic space (cl-14) standing right after the mark *is* that one em.** The composer adds no boundary space there.
One fact has one carrier ([ADR 0019](../adr/0019-one-fact-one-carrier.md)), and §3.1.6 states one em at that boundary, not two: a composer that charges its own em beside the author's character sets two ems at a coordinate the specification states one for.
Only the immediately following cluster counts; a second cl-08 space after it is ordinary content the author wrote.

**3. That character is not set at the head of the next line.** When it lands there — the mark ended the previous line — it takes no width and the boundary beside it takes none either, so the first character the reader sees stands at the line head.
Neither ladder reaches that boundary: reduction offers nothing there, not Table 3's or Table 4's `1/4-0` before a middle dot, and expansion opens nothing there, so the line stays tentsuki however much it gives back or opens up ([nothing-before-the-line-head](nothing-before-the-line-head.md)).
This is the same shape §3.2.2's Western word space already has in all three engines (`is_western_word_space` … `ordinal == line_start`), reached by the same reasoning from a different sentence, and the line is then tentsuki in §3.1.6's own word.

**4. The mark and its following cluster must share one inline layout context.** A role on a cluster inside warichu, furiwake or vertical tate-chu-yoko governs that construct's own subline or run and does not leak across the construct boundary to the outer line.
The following ideographic space is therefore ordinary authored content and keeps its width; a role on the whole construct would need a construct-level carrier rather than borrowing the role of an internal cluster.

## Why

**The one em is a total because §3.1.6's own exception says so (1).** JLReq bothered to state what happens when a closing bracket follows the mark.
Table 1's cl-04-against-cl-02 cell is blank — the transcription states nothing there — so a rule that let §3.1.6 speak only where Table 1 is silent would apply the one em at exactly the coordinate §3.1.6 names as the place not to.
An exception that lands on a blank cell is only meaningful if the rule it excepts was going to fire at cells that are *not* blank; the section is therefore speaking about the whole space at the boundary, not contributing a term to it.
This is not a hypothetical: Racket's engine held the narrower reading from the day it was written, and it answered seven coordinates differently from the other two engines for as long as no census stated a role.
The `spacing` census's own `sentence-terminator` variant now states one on every class in turn, and the `break` census does the same on a one-cluster line, which is what makes this reading a checked fact across three implementations rather than an argument.

The second half of the exception — the half em after the closing bracket — needs no rule of its own under [ADR 0017](../adr/0017-normalized-line-geometry.md)'s geometry.
A caller declaring the ideographic frame over a cl-02 has supplied an advance that already holds §3.1.2's half em after the bracket, and the composer reports it as a trim rather than adding a second one, so the bracket is followed by a half em whichever side of the frame question the caller is on.

**The Note says the character is used *for* the em, not beside it (2).** "Use full-width ideographic space (cl-14) for the one em spacing to be appended" names a realization of the amount the main body states.
Read any other way the Note describes implementations that set two ems where JLReq states one, which is not a reading of a Note that exists to say how implementations set what JLReq states.

**The line-head withdrawal follows from the same Note read against §3.1.6's own line-end rule (3).** "Do not carry over the one em space usually appended after the dividing punctuation marks to the line head of the next line" is a sentence about the em.
The Note says the em is usually that character.
So the sentence is about the character wherever the author wrote one, and the only way to honor "the line in this case should be set tentsuki" without deleting the author's content is to set it at no width.
This is also the direction the specification's own evidence points for question 2's alternative: if the em were a character *in addition to* a composer-synthesized space, §3.1.6 would be telling an implementation to withdraw its own space and then still indent the next line by the character it did not withdraw, which is the one outcome the sentence exists to forbid.

**A cluster role describes the occurrence on the line that sets that cluster (4).** A stacked construct is one occurrence on the outer line, while its members are occurrences on its own sublines or run.
Letting the last member's role govern the next outer-line cluster would make the construct transparent only for this rule, and would let a punctuation mark that is not the outer sentence's final character erase authored outer-line space.

## What would change it

Evidence from Figure 73 — not machine-readable from `spec/snapshot/index.html`'s captured text, and not transcribed into `spec/captured/` — that a sentence-final mark before an opening bracket (cl-01) is set with one em *plus* the half em Table 1's `(4, 1)` cell gives the bracket would move question 1 from "the section states the total" to "the section states a term", and would force the replace/add/take-the-maximum choice at the six coordinates where Table 1's cl-04 terms are owned by the neighbor rather than by the mark.

A revision of the first Note that said implementations insert the character *in addition to* the appended space, rather than *for* it, would reverse question 2 directly, and would make the line-head withdrawal in question 3 incoherent rather than merely differently answered —
which is the reason this file reads the two together rather than separately.

A second reading of question 3 becomes worth publishing if a policy question is ever added for it: an implementation could honor tentsuki by refusing the break between the mark and its own cl-14 instead, so that the character never reaches a line head at all.
That answer is rejected here because §3.1.6's own line-end rule is written for the case where the mark *is* the last character of the line — "a dividing punctuation mark occurs in the 13th character position" — so a composer that never let that happen would have nothing for the sentence to govern.

A construct-level sentence-terminator role in the public model would supply evidence that the whole stacked block, rather than one internal member, ends the outer sentence and would make that explicit carrier govern the following cluster.
