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

/-- A malformed scalar anywhere invalidates the entire message. -/
def decode (bytes : ByteArray) : Option (List Char) :=
  bytes.utf8Decode?.map Array.toList

/-- Every accepted line encodes exactly the characters returned, including U+FFFD. -/
theorem decode_exact (bytes : ByteArray) (chars : List Char) :
    decode bytes = some chars ↔ chars.utf8Encode = bytes := by
  constructor
  · intro h
    obtain ⟨decoded, ok, rfl⟩ := Option.map_eq_some_iff.mp h
    have valid := ByteArray.isSome_utf8Decode?_iff.mp (by rw [ok]; rfl)
    obtain ⟨cs, rfl⟩ := valid
    simp at ok
    subst decoded
    simp
  · rintro rfl
    simp [decode]

/-- Starting the malformed suffix after complete scalars preserves the rejection. -/
theorem invalid_suffix (prior : List Char) (tail : ByteArray)
    (invalid : ¬ tail.IsValidUTF8) : decode (prior.utf8Encode ++ tail) = none := by
  have bad : ¬ (prior.utf8Encode ++ tail).IsValidUTF8 := by
    induction prior with
    | nil => simpa
    | cons c cs ih =>
      rw [List.utf8Encode_cons, ByteArray.append_assoc,
        ByteArray.isValidUTF8_utf8Encode_singleton_append_iff]
      exact ih
  cases result : decode (prior.utf8Encode ++ tail) with
  | none => rfl
  | some chars => exact (bad ⟨chars, ((decode_exact _ _).mp result).symm⟩).elim

/-- U+FFFD itself has a valid encoding. -/
private theorem decode_exact_witness :
    decode [Char.ofNat 65533].utf8Encode = some [Char.ofNat 65533] ↔
      [Char.ofNat 65533].utf8Encode = [Char.ofNat 65533].utf8Encode :=
  decode_exact [Char.ofNat 65533].utf8Encode [Char.ofNat 65533]

/-- A byte of 255 inside a quoted identifier invalidates the entire line. -/
private theorem invalid_suffix_witness :
    decode ("{\"id\":\"".toList.utf8Encode ++ [255, 34, 125].toByteArray) = none :=
  invalid_suffix "{\"id\":\"".toList [255, 34, 125].toByteArray
    (by rw [← ByteArray.validateUTF8_eq_true_iff]; decide)

end Jlreq.Wire
