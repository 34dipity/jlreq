<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Reading: spacing between adjacent math tokens in an independent formula

- Applies to: formula spacing in [`pipeline`](../../crates/jlreq-core/src/pipeline.rs), and the same round in [`engines/ocaml/lib/pipeline.ml`](../../engines/ocaml/lib/pipeline.ml) and [`engines/racket/spacing.rkt`](../../engines/racket/spacing.rkt)
- Standing: `Unstated`
- JLReq: §3.7.4, Appendix A, Table 1
- Observed by: case `3.7.4/adjacent-math-symbol-and-operator-are-solid` and the `formula/symbol-operator-adjacency` rows of `just census construct-breaks`

## The silence

§3.7.4 states the principal spacing method for an independent formula by naming the class on each side of a boundary.
A math symbol (cl-17) takes a quarter em beside a grouped numeral (cl-24), Western character (cl-27), or ornamented character complex (cl-21).
A math operator (cl-18) is solid beside those same three operand classes.

The section does not state the spacing between two math tokens.
In particular, it does not say whether the quarter em attributed to cl-17 also opens between a math symbol and an adjacent math operator.
Table 1 cannot answer the omission because it has no cl-17 or cl-18 axis.

## The reading

**Adjacent math tokens in an independent formula are solid.** The quarter em opens only where exactly one side is a math symbol (cl-17) and the other side is an operand in cl-21, cl-24, or cl-27.
A math operator (cl-18) is solid beside those operands, and every cl-17/cl-17, cl-17/cl-18, cl-18/cl-17, and cl-18/cl-18 boundary is also solid.

For `a=+b`, where `=` is cl-17 and `+` is cl-18, the boundary from `a` to `=` has a quarter em and the other two boundaries are solid.
The resulting inline extent at an em of 1,000 and input advances of 500 is 3,250: `a` advances 750, `=` and `+` each advance 1,000 after frame normalization, and `b` advances 500.

## Why

The paragraph states spacing as relations between a token class and an operand class, not as an amount owned unconditionally by a token.
Extending the cl-17 quarter em to every boundary on either side of the symbol would discard the three operand classes that delimit the sentence.
It would also make the unstated cl-17/cl-18 coordinate inherit a rule whose stated coordinate has a different right-hand class.

Solid is the narrow reading because it adds no new spacing coordinate.
It also preserves a formula's operator sequence as one mathematical expression while retaining the visible separation JLReq explicitly asks for between equality-like symbols and their operands.

The alternative is to treat the quarter em as an unconditional side bearing of cl-17, which is what the Rust and OCaml engines did before this reading was published.
That alternative makes `=+` acquire a quarter em solely because `=` is present, even though the sentence defining the quarter em requires the neighboring character to be cl-21, cl-24, or cl-27.
The Racket engine already applied the class-pair reading and therefore needed only a regression test.

## What would change it

A revision of §3.7.4 that explicitly assigns spacing to cl-17 beside cl-18, or that defines the quarter em as an unconditional side bearing of cl-17, would replace this reading.
A figure whose measured `=+` or equivalent token-to-token boundary visibly carries the quarter em would be evidence for the same change.
The conformance case would then change the advance of `=` and the formula's inline extent by one quarter em.
