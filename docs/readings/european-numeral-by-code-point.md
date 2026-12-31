<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# European numerals before postfixed abbreviations

[Appendix C.2, note 11](../../spec/snapshot/index.html) permits a break between a Western character in cl-27 and a postfixed abbreviation in cl-13.
The note distinguishes two exceptions.
The Western character may represent a quantity, or it may be a European numeral.

## The silence

JLReq leaves the method for identifying a numeral unstated.
The caller can identify a quantity symbol with `ClusterRole::QuantitySymbol`.
A role can distinguish the ordinary letter A from the same character used to represent a quantity.

## The reading

The [break rule](../../crates/jlreq-core/src/pipeline/placement.rs) recognizes an ASCII digit when the preceding cl-27 cluster contains exactly one character from `U+0030` through `U+0039`.
The [expansion rule](../../crates/jlreq-core/src/pipeline/adjustment.rs) applies the same exceptions to the corresponding expansion site.

## Why

Appendices A.19, A.24, and A.27 identify the same ten European numerals.
Section 3.2.6 uses the character and its frame to distinguish the relevant classes.
A caller could omit a numeric role from a digit or give it to a letter.
Reading the character key directly avoids both errors.

The [coverage ledger](../rule-coverage.toml) links `C.2#11` to `C.2-note-11/quantity-symbol-is-unbreakable`.
The [public API test](../../crates/jlreq-core/tests/public_api.rs) `table_two_note_eleven_distinguishes_text_quantity_symbols_and_digits` compares three inputs.
The same offered break splits an unmarked `A％` across two lines and keeps the pair together when the caller marks `A` as a quantity symbol.
An unmarked `5％` stays on one line.

## What would change it

Revisit the [decision](../decisions/european-numeral-by-code-point.md) if JLReq extends the set of keys or makes the exception depend on the intended meaning of the digit.
