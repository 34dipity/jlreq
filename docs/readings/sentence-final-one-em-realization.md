<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# One em after a sentence terminator

The [pipeline](../../crates/jlreq-core/src/pipeline/ruby.rs) applies this `Unstated` reading of §3.1.6 to a dividing punctuation mark in cl-04 with the role `sentence-terminator`.
The suite cases `3.1.6/sentence-terminator-inserts-one-em` and `3.1.6/sentence-terminator-inserts-one-em-inside-a-warichu` check the space on a line and inside a subline.

## The silence

[JLReq §3.1.6](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#positioning_of_dividing_punctuation_marks) directs the compositor to "add one em spacing" after a mark that ends a sentence.
It gives an exception for a closing bracket and calls for tentsuki at the next line head after a break at the mark.
The first note describes using a "full-width ideographic space" from cl-14 for the one em.
Table 1 gives spacing by character class and has no entry for the role of a mark in a sentence.

JLReq leaves open how the one em combines with Table 1 and what happens to an authored space at a break.
It also leaves open whether a mark in a stacked construct can govern a character on the outer line.

## The reading

Use the inline em of the mark as the entire space at the boundary.
Before a closing bracket in cl-02, leave no space and keep the usual half em after the bracket.
An ideographic space immediately after the mark supplies the one em.
Any further space keeps its own width.

At a line break after the mark, omit the one em.
If the ideographic space begins the next line, keep the source character with zero advance and [no space at the following boundary](nothing-before-the-line-head.md).

The mark and its neighbor must belong to the same stacked constructs.
A mark inside a warichu, furiwake, or vertical tate-chu-yoko governs its own subline or run.
An ideographic space on the outer line after the construct keeps its width even at a line head.

## Why

The exception for a closing bracket specifies the total gap even where Table 1 leaves the cell blank.
The note gives a way to supply the same em, so adding a second space would count it twice under [ADR 0019](../adr/0019-one-fact-one-carrier.md).
A visible space at the next line head would indent a line that §3.1.6 sets tentsuki.

A stacked construct occupies one position on the outer line.
Applying the role of an internal character to its neighbor outside the construct could erase a space from the source text.
The core checks `shares_inline_layout_context`, and the reference engines check `sameLineContext` in Haskell, `shares_inline_layout_context` in OCaml, and `same-line-context?` in Racket.
The protocol tests `wire_a_sentence_mark_affects_only_its_own_line` and `wire_an_ideographic_space_after_a_subline_keeps_its_width` check both edges and a line break in both writing modes.

## What would change it

A measured example of one em plus the opening bracket's half em in Figure 73 would support adding the Table 1 space.
A note that required a separate ideographic space beside the one em would change both the amount and the line head rule.
A rule that forbade a break between the mark and the ideographic space would keep the character off the next line entirely.
A sentence role on the entire construct could govern the outer line independently of any internal mark.
