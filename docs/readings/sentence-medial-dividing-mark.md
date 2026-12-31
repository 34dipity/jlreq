<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Reading: what §3.1.6's third Note leaves open about a sentence-medial dividing mark

The [policy decision](../decisions/sentence-medial-dividing-mark.md) concerns the third note in §3.1.6.
JLReq states the choice between solid spacing and a quarter em.
The note leaves six details unstated.

## The silence

§3.1.6's third Note, quoted from `spec/snapshot/index.html`'s own anchor `positioning-of-dividing-punctuation-marks-question-mark-and-exclamation-mark-and-hyphens` (the published text's own unbalanced parenthesis, "mark see Figure 74)", carried verbatim):

> There are some cases where dividing punctuation marks (cl-04) are used in the middle of a
> sentence, not at the end. In those cases, either add no spacing or a quarter em spacing
> before and after the dividing punctuation mark see Figure 74).

That sentence states a class (cl-04), a role distinction (medial versus the main body's sentence-final case), and two named answers.
It does not state:

1. **Whose em the quarter em is a fraction of.** "Before and after the dividing punctuation mark" names two positions, not two owners, and Appendix B's own referent vocabulary (`be`/`af`) is a statement about owners, not positions.
2. **Whether the Note's own withdrawal reaches a coordinate Table 1 already answers.** Ten Table 1 cells already carry a cl-04 term (listed in "The reading" below); the Note's words "add no spacing" do not say whether they mean "at every coordinate this mark touches" or "at the coordinate this Note is otherwise silent about."
3. **If the Note's withdrawal does reach an already-answered coordinate, whether the quarter-em answer replaces that term, adds to it, or takes whichever is larger.**
4. **Whether the main body's sentence-final exception for a following closing bracket (cl-02) carries over to the medial case.** The main body states it for one case only; the Note is silent for the other.
5. **What happens at a line head or a line end.** The Note's own two positions presuppose a character on each side; it says nothing about a mark that has no such neighbor because a line boundary sits there instead.
6. **What reduction stage and what citation a synthesized space carries**, since Table 1 states none to read at the coordinates this Note actually governs.

## The reading

### Whose em to use

Use the size of the dividing mark on each side.
At the boundary before the mark, the mark is the trailing character.
At the next boundary, the mark is the preceding character.
The two positions use different referents under [ADR 0014](../adr/0014-the-conditional-space-is-the-unit-of-spacing.md), but both take their dimensions from the mark.

### Existing table terms

The [boundary calculation](../../crates/jlreq-core/src/pipeline/ruby.rs) checks whether the cell in Table 1 has any terms.
The table already provides space in the following cells.

| coordinate | owner (by `trailing` flag) | term |
| --- | --- | --- |
| (4,1) cl-04 → opening bracket | the bracket (`af`) | half em |
| (4,5) cl-04 → middle dot | the middle dot (`af`) | quarter em |
| (4,21) cl-04 → ornamented char | **the mark itself** (`be`) | quarter em |
| (4,24) cl-04 → grouped numeral | **the mark itself** (`be`) | quarter em |
| (4,25) cl-04 → unit symbol | **the mark itself** (`be`) | quarter em |
| (4,27) cl-04 → Western char | **the mark itself** (`be`) | quarter em |
| (2,4) closing bracket → cl-04 | the bracket (`be`) | half em |
| (5,4) middle dot → cl-04 | the middle dot (`be`) | quarter em |
| (6,4) full stop → cl-04 | the full stop (`be`) | half em |
| (7,4) comma → cl-04 | the comma (`be`) | half em |

Six entries reserve space for a neighbor, such as the half em for a bracket.
The other four entries already give the mark its quarter em.
Preserving all ten cells avoids replacing a neighbor's contribution or counting the mark twice.

### Closing brackets

The exception before a closing bracket belongs to the [sentence-final rule](sentence-final-one-em-realization.md).
It applies to the one em after a terminator.
A medial mark followed by a closing bracket has an empty cell at `(4, 2)`, so it retains the medial choice.

### Line edges

A line boundary provides no neighboring character.
The note gives no basis for carrying a medial quarter em across a break.

### Reduction and evidence

Table 1 gives no term for a blank cell, so Appendix D supplies no stage for reducing the extra space.
The [coverage ledger](../rule-coverage.toml) links §3.1.6 to `3.1.6/sentence-medial-role-opens-quarter-em-on-both-sides`.
The [case](../../crates/jlreq-conformance/suite.ndjson) uses `日？日` with a full em of 1000 units.
The mark starts at 1250 units and the last character starts at 2500 units.
The [public API test](../../crates/jlreq-core/tests/public_api.rs) `sentence_medial_dividing_mark_choice_requires_the_declared_role` checks the solid and quarter em choices and changes the role to a sentence terminator.

## Why

Using the neighbors' sizes could produce different amounts on the two sides of one mark.
Using the mark's size keeps the quarter em equal on both sides.

An alternative would add a quarter em wherever the table gives no term for the mark itself.
It would change `(4, 1)` and `(4, 5)` even though the bracket and the middle dot already supply terms.
ADR 0014 treats each cell as a unit with its own evidence and prohibition flag.
The current reading preserves the answer that Table 1 already gives at each boundary.

## What would change it

Revisit the choice of em if the note explicitly identifies a neighboring character as the referent.
If Figure 74 shows extra space beside a bracket or middle dot, determine whether the extra space replaces or supplements the existing term.
An explicit exception before a closing bracket or at a line boundary would also change the scope of the rule.
