-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.LineComposition

/-!
# Expansion at a pair of character occurrences

The class attached to a source cluster can differ from the class consulted in Table 6.
The quantities in a table entry are eighths of the selected character size.
-/

namespace Jlreq.Occurrence

open Jlreq.LineComposition Jlreq.Appendix

/-- Table 6 uses the permission to start a line under either break mechanism.
The class already accounts for the role and surrounding construct. -/
def expansionClass (level : Level) (policy : Iteration) (c key : Nat) (hiragana : Bool) : Nat :=
  if level = .veryStrict then c
  else if c = 9 ∧ key = 0x3005 ∧ (level = .veryLoose ∨ policy ≠ .prohibited) then 19
  else if c = 10 then 16
  else if c = 11 then (if hiragana then 15 else 16)
  else c

/-- The sign changes class only at the gap following a grouped numeral. -/
def percentClass (level : Level) (before after key : Nat) : Nat :=
  if before = 24 ∧ after = 13 ∧ (level = .veryLoose ∨ level = .loose) ∧
      (key = 0x25 ∨ key = 0xFF05) then 19 else after

/-- The expansion rule at a boundary eligible for Table 6.
Word spaces and the interior of a single complex have separate rules.
Each key is the original scalar, or zero for a cluster without a single scalar.
The caller supplies the two script tests for cl-11. -/
def occurrenceExpansion (level : Level) (policy : Iteration) (family quantity western : Bool)
    (before after x y : Nat) (leftHira rightHira : Bool) : Adjustment :=
  let a := expansionClass level policy before x leftHira
  let b := percentClass level a (expansionClass level policy after y rightHira) y
  if a = 8 ∧ b = 8 ∧ markKind family x y then .blank
  else if a = 27 ∧ b = 13 ∧ (quantity = true ∨ 0x30 ≤ x ∧ x < 0x3A) then .blank
  else if a = 27 ∧ b = 27 ∧ western then .residual
  else expansion a b

/-- U+3005 uses the ideograph row exactly when it may lead a line.
A reference mark at the same code point keeps its own row. -/
theorem iteration_expansion (level : Level) (policy : Iteration) (key : Nat) :
    (expansionClass level policy 9 key false = 19 ↔
      level ≠ .veryStrict ∧ key = 0x3005 ∧ (level = .veryLoose ∨ policy ≠ .prohibited)) ∧
    expansionClass level policy 20 key false = 20 ∧
    occurrenceExpansion level policy false false false 9 8 key 0x2014 false false =
      (if level ≠ .veryStrict ∧ key = 0x3005 ∧ (level = .veryLoose ∨ policy ≠ .prohibited)
       then .move 0 2 3 false else .residual) := by
  by_cases same : key = 0x3005 <;> cases level <;> cases policy <;>
    simp [occurrenceExpansion, expansionClass, percentClass, same, show expansion 19 8 = .move 0 2 3 false by decide,
      show expansion 9 8 = .residual by decide]

/-- The newspaper list permits the mark even under the default iteration answer. -/
private theorem iteration_expansion_witness :
    (expansionClass Level.veryLoose Iteration.prohibited 9 0x3005 false = 19 ↔
      Level.veryLoose ≠ .veryStrict ∧ 0x3005 = 0x3005 ∧ (Level.veryLoose = .veryLoose ∨ Iteration.prohibited ≠ .prohibited)) ∧
    expansionClass Level.veryLoose Iteration.prohibited 20 0x3005 false = 20 ∧
    occurrenceExpansion Level.veryLoose Iteration.prohibited false false false 9 8 0x3005 0x2014 false false =
      (if Level.veryLoose ≠ .veryStrict ∧ 0x3005 = 0x3005 ∧ (Level.veryLoose = .veryLoose ∨ Iteration.prohibited ≠ .prohibited)
       then .move 0 2 3 false else .residual) :=
  iteration_expansion Level.veryLoose Iteration.prohibited 0x3005

/-- A permitted prolonged sound mark selects the katakana row and column.
The preceding full stop and following dash distinguish both changes. -/
theorem sound_expansion (level : Level) (policy : Iteration) (key : Nat) :
    expansionClass level policy 10 key false = (if level = .veryStrict then 10 else 16) ∧
    occurrenceExpansion level policy false false false 10 8 key 0x2014 false false =
      (if level = .veryStrict then .residual else .move 0 2 3 false) ∧
    occurrenceExpansion level policy false false false 6 10 0x3002 key false false =
      (if level = .veryStrict then .blank else .residual) := by
  cases level <;> exact ⟨rfl, rfl, rfl⟩

/-- The ordinary strict level allows the mark. -/
private theorem sound_expansion_witness :
    expansionClass Level.strict Iteration.prohibited 10 0x30FC false = (if Level.strict = .veryStrict then 10 else 16) ∧
    occurrenceExpansion Level.strict Iteration.prohibited false false false 10 8 0x30FC 0x2014 false false =
      (if Level.strict = .veryStrict then .residual else .move 0 2 3 false) ∧
    occurrenceExpansion Level.strict Iteration.prohibited false false false 6 10 0x3002 0x30FC false false =
      (if Level.strict = .veryStrict then .blank else .residual) :=
  sound_expansion Level.strict Iteration.prohibited 0x30FC

/-- The small kana uses its own script under every level that permits it to start a line.
The selected row allows expansion by a quarter em before a dash. -/
theorem kana_expansion (level : Level) (policy : Iteration) (key : Nat) (hiragana : Bool) :
    expansionClass level policy 11 key hiragana =
      (if level = .veryStrict then 11 else if hiragana then 15 else 16) ∧
    occurrenceExpansion level policy false false false 11 8 key 0x2014 hiragana false =
      (if level = .veryStrict then .residual else .move 0 2 3 false) ∧
    occurrenceExpansion level policy false false false 6 11 0x3002 key false hiragana =
      (if level = .veryStrict then .blank else .residual) := by
  cases level <;> cases hiragana <;> exact ⟨rfl, rfl, rfl⟩

/-- The small hiragana uses cl-15. -/
private theorem kana_expansion_witness :
    expansionClass Level.loose Iteration.permitted 11 0x3041 true =
      (if Level.loose = .veryStrict then 11 else if true then 15 else 16) ∧
    occurrenceExpansion Level.loose Iteration.permitted false false false 11 8 0x3041 0x2014 true false =
      (if Level.loose = .veryStrict then .residual else .move 0 2 3 false) ∧
    occurrenceExpansion Level.loose Iteration.permitted false false false 6 11 0x3002 0x3041 false true =
      (if Level.loose = .veryStrict then .blank else .residual) :=
  kana_expansion Level.loose Iteration.permitted 0x3041 true

/-- A pair of cl-08 marks opens by up to one quarter em at the third stage exactly when its kinds differ.
The family option joins the three parts of a vertical repeat mark. -/
theorem mark_expansion (level : Level) (policy : Iteration) (family : Bool) (x y : Nat) :
    occurrenceExpansion level policy family false false 8 8 x y false false =
      (if (x ≠ 0 ∧ x = y) ∨ (family ∧ x ∈ [0x3033, 0x3034, 0x3035] ∧ y ∈ [0x3033, 0x3034, 0x3035])
       then .blank else .move 0 2 3 false) := by
  cases level <;>
    simp [occurrenceExpansion, expansionClass, percentClass, markKind,
      show expansion 8 8 = .move 0 2 3 false by decide] <;> grind

/-- The upper and lower halves have different keys and a common family. -/
private theorem mark_expansion_witness :
    occurrenceExpansion Level.strict Iteration.prohibited true false false 8 8 0x3033 0x3035 false false =
      (if (0x3033 ≠ 0 ∧ 0x3033 = 0x3035) ∨ (true ∧ 0x3033 ∈ [0x3033, 0x3034, 0x3035] ∧ 0x3035 ∈ [0x3033, 0x3034, 0x3035])
       then .blank else .move 0 2 3 false) :=
  mark_expansion Level.strict Iteration.prohibited true 0x3033 0x3035

/-- Only an ordinary Western character can expand before a postfix.
The raw scalar and the quantity role decide the two independent exclusions. -/
theorem postfix_expansion (level : Level) (policy : Iteration) (quantity : Bool) (x y : Nat) :
    occurrenceExpansion level policy false quantity false 27 13 x y false false =
      (if quantity = false ∧ (x < 0x30 ∨ 0x39 < x) then .move 0 2 3 false else .blank) := by
  cases level <;> cases quantity <;>
    simp [occurrenceExpansion, expansionClass, percentClass,
      show expansion 27 13 = .move 0 2 3 false by decide] <;> grind

/-- ASCII zero excludes the opportunity even without a quantity role. -/
private theorem postfix_expansion_witness :
    occurrenceExpansion Level.loose Iteration.prohibited false false false 27 13 0x30 0xFF05 false false =
      (if false = false ∧ (0x30 < 0x30 ∨ 0x39 < 0x30) then .move 0 2 3 false else .blank) :=
  postfix_expansion Level.loose Iteration.prohibited false 0x30 0xFF05

/-- The optional fourth stage for two Western characters leaves the default pair rigid. -/
theorem western_expansion (level : Level) (policy : Iteration) (western : Bool) (x y : Nat) :
    occurrenceExpansion level policy false false western 27 27 x y false false =
      (if western then .residual else .blank) := by
  cases level <;> cases western <;> rfl

/-- The implementation option opens a gap between two Latin letters. -/
private theorem western_expansion_witness :
    occurrenceExpansion Level.strict Iteration.prohibited false false true 27 27 65 66 false false =
      (if true then .residual else .blank) :=
  western_expansion Level.strict Iteration.prohibited true 65 66

/-- The natural space, reduction, and expansion at a grouped numeral followed by cl-13.
The natural space counts eighths of a layout unit before rounding.
E.1 excludes the book convention from the second expansion stage. -/
def groupedSpacing (level : Level) (order : Ladder) (key left right : Nat) :
    Nat × Adjustment × Adjustment :=
  let after := percentClass level 24 13 key
  let pair := components (interiorSpace order 24 after) left right
  let upper := occurrenceExpansion level .prohibited false false false 24 13 49 key false false
  (pair.1 + pair.2, reduction order 24 after, if order = .book then .blank else upper)

/-- The break permission opens the gap only for U+0025 and U+FF05.
The sign supplies the em for all three reduction tables. -/
theorem grouped_sign (level : Level) (matrix : Bool) (x key left right : Nat) :
    (percentClass level 24 13 key = 19 ↔
      occurrenceBreak level matrix false false false 24 13 x key false = true ∧
        (key = 0x25 ∨ key = 0xFF05)) ∧
    groupedSpacing level .jlreq key left right =
      (if (level = .loose ∨ level = .veryLoose) ∧ (key = 0x25 ∨ key = 0xFF05) then
        (right * 2, .move 2 1 6 false, .move 2 4 2 false) else (0, .blank, .blank)) ∧
    groupedSpacing level .jis key left right =
      (if (level = .loose ∨ level = .veryLoose) ∧ (key = 0x25 ∨ key = 0xFF05) then
        (right * 2, .move 2 1 4 false, .move 2 4 2 false) else (0, .blank, .blank)) ∧
    groupedSpacing level .book key left right =
      (if (level = .loose ∨ level = .veryLoose) ∧ (key = 0x25 ∨ key = 0xFF05) then
        (right * 2, .fixed 2, .blank) else (0, .blank, .blank)) := by
  rw [grouped_postfix]
  constructor
  · cases level <;> simp [percentClass] <;> grind
  · by_cases sign : key = 0x25 ∨ key = 0xFF05 <;> cases level <;>
      simp [groupedSpacing, occurrenceExpansion, expansionClass, percentClass, sign,
        show expansion 24 19 = .move 2 4 2 false by decide,
        show expansion 24 13 = .blank by decide,
        interiorSpace, show tableOne 24 19 = .following 2 false by decide,
        show tableOne 24 13 = .solid false by decide, components] <;>
      exact ⟨rfl, rfl, rfl⟩

/-- A smaller sign changes the space even at the same numeral. -/
private theorem grouped_sign_witness :
    (percentClass Level.loose 24 13 0xFF05 = 19 ↔
      occurrenceBreak Level.loose true false false false 24 13 49 0xFF05 false = true ∧
        (0xFF05 = 0x25 ∨ 0xFF05 = 0xFF05)) ∧
    groupedSpacing Level.loose .jlreq 0xFF05 1000 503 =
      (if (Level.loose = .loose ∨ Level.loose = .veryLoose) ∧ (0xFF05 = 0x25 ∨ 0xFF05 = 0xFF05) then
        (503 * 2, .move 2 1 6 false, .move 2 4 2 false) else (0, .blank, .blank)) ∧
    groupedSpacing Level.loose .jis 0xFF05 1000 503 =
      (if (Level.loose = .loose ∨ Level.loose = .veryLoose) ∧ (0xFF05 = 0x25 ∨ 0xFF05 = 0xFF05) then
        (503 * 2, .move 2 1 4 false, .move 2 4 2 false) else (0, .blank, .blank)) ∧
    groupedSpacing Level.loose .book 0xFF05 1000 503 =
      (if (Level.loose = .loose ∨ Level.loose = .veryLoose) ∧ (0xFF05 = 0x25 ∨ 0xFF05 = 0xFF05) then
        (503 * 2, .fixed 2, .blank) else (0, .blank, .blank)) :=
  grouped_sign Level.loose true 49 0xFF05 1000 503

end Jlreq.Occurrence
