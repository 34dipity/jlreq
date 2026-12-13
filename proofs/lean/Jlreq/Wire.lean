-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

/-!
# Conformance stream framing

RFC 8259 section 2 defines the four whitespace bytes.
The conformance protocol skips lines made up entirely of those bytes.
-/

namespace Jlreq.Wire

/-- Test each byte before ignoring a line. -/
def blank (bytes : List UInt8) : Bool :=
  bytes.all fun b => b == 32 || b == 9 || b == 10 || b == 13

/-- Any byte outside the RFC alphabet prevents skipping the line. -/
theorem blank_exact (bytes : List UInt8) :
    blank bytes = true ↔ bytes ⊆ [32, 9, 10, 13] := by
  simp [blank, List.all_eq_true, or_assoc]
  constructor
  · intro h x hx
    simpa using h x hx
  · intro h x hx
    simpa using h hx

/-- The result survives a split even inside a multibyte scalar. -/
theorem blank_append (left right : List UInt8) :
    blank (left ++ right) = (blank left && blank right) := by
  simp [blank]

/-- The whitespace alphabet contains a tab. -/
private theorem blank_exact_witness :
    blank [9] = true ↔ [9] ⊆ ([32, 9, 10, 13] : List UInt8) :=
  blank_exact [9]

/-- Split the UTF-8 encoding of U+3000 after its first byte. -/
private theorem blank_append_witness :
    blank ([227] ++ [128, 128]) = (blank [227] && blank [128, 128]) :=
  blank_append [227] [128, 128]

end Jlreq.Wire
