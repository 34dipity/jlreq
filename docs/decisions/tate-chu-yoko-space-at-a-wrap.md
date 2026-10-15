<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Reading: which of §3.2.5's amounts survive a line break beside a tate-chu-yoko run

- Applies to: the cl-30 placement round and the line-end round in [`pipeline`](../../crates/jlreq-core/src/pipeline.rs), and the same rounds in [`engines/ocaml/lib/pipeline.ml`](../../engines/ocaml/lib/pipeline.ml) and [`engines/racket/compose.rkt`](../../engines/racket/compose.rkt)
- Standing: `Unstated`
- JLReq: §3.2.5, §3.1.5, §3.1.9, §B.2 note 2, §B.2 note 6, Table 1
- Observed by: `just census tate-chu-yoko`, its `break` shapes, which set a run between two characters on a measure of one em with every boundary offered;
  case `3.2.5/tate-chu-yoko-full-stop-at-line-end-keeps-half-em` for the full stop §3.2.5 names at a line end

## The silence

§3.2.5 states the spacing beside a tate-chu-yoko run in four amounts, and [tate-chu-yoko-spacing-sources](tate-chu-yoko-spacing-sources.md) reads that prose as the whole of it:

> In principle, when tate-chu-yoko is set after a comma (cl-07) or closing bracket (cl-02), or before an opening bracket (cl-01), half em spacing is added.
> In addition, when tate-chu-yoko is set after a full stop (cl-06) in the middle of a line, half em spacing is added.
> When a full stop (cl-06) is set at the end of a line, half em spacing is inserted after it, in principle.

Every one of those amounts is stated about two characters that stand next to each other, and a line may end between them.
The section qualifies one amount with the line — "in the middle of a line", for the full stop — and says nothing about the others when a line ends between the run and its neighbor.
Table 1 does not answer for the run either: its `(cl-30, line-end)` cell is blank, and the tate-chu-yoko reading has already set Table 1's cl-30 row aside in favor of the section's prose.

## The reading

**The half em §3.2.5 adds after a run and before an opening bracket belongs to the run, and stays at the end of the run's line when the line ends between the two.** It is half of the *bracket's* em, as the prose and Table 1's `(cl-30, cl-01)` `1/2 af` both measure it, and it is set after the run on the line the run ends.
The bracket starts the next line as any opening bracket does, under §3.1.5 and `spacing.line_head_opening_bracket`.

**Every amount §3.2.5 adds *before* a run is withdrawn when the line ends between the character and the run, and Table 1's line-end column answers for that character instead.** A comma, a closing bracket or a full stop that ends the line takes what §3.1.9, §B.2 note 2 and §B.2 note 6 state for it at a line end — so a closing bracket under `spacing.line_end_punctuation = solid` takes nothing — and the run starts the next line with nothing before it.

## Why

**§3.2.5's four amounts have two different subjects, and a line break separates them.** The amounts *before* a run are stated about the character that precedes it: a comma, a closing bracket, a full stop.
Each of those three classes has a rule of its own for exactly the position a line break leaves it in — §3.1.9's "closing brackets (cl-02), commas (cl-07) or full stops (cl-06) at the line end", with §B.2 notes 2 and 6 naming the answers — and a rule stated for a position is the more specific statement there.
§3.2.5 itself confirms the direction for the full stop, which it qualifies twice: half an em before a run "in the middle of a line", and half an em "at the end of a line", which is §3.1.9's own amount.

The amount *after* a run is the other kind.
Nothing in §3.1 or Appendix B states a line-end rule for a tate-chu-yoko run — Table 1's `(cl-30, line-end)` cell is blank, and the tate-chu-yoko reading does not let Table 1's cl-30 cells overrule the section's prose — so no more specific statement displaces §3.2.5's half em, and it stays where the prose put it: after the run.
Withdrawing it would need a sentence saying that a run at the end of a line sets nothing after it, and JLReq has no such sentence.

**The bracket cannot take the amount with it.** The next line begins with the bracket, and §3.1.5 is the section that states what stands before an opening bracket beginning a line; §3.2.5's half em is not one of its patterns.
Moving the amount to the next line would add a fourth pattern to §3.1.5 that only a preceding run could select.

This is the narrowest reading the section supports, and the one with the fewest statements added to it: each of the four amounts is kept or withdrawn by whether a more specific sentence addresses the position the line break leaves it in.

## What would change it

A sentence in §3.2.5 qualifying the opening-bracket amount by "in the middle of a line", as the full-stop amount already is, would withdraw it at a line break and settle this reading the other way.
A line-end rule for a tate-chu-yoko run, in §3.1.9 or in a note to Table 1's cl-30 row, would do the same.
Either would be a case in the tate-chu-yoko group whose two readings differ by half an em in the extent of the line that ends after the run.
