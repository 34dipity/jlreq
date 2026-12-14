-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

/-!
# Jidori spacing at ruby boundaries

JLReq §3.7.3 keeps an unbreakable sequence solid.
Figure 85 places the base of a group reading inside one unbreakable object.
The base runs are disjoint and ordered by source byte offset.
-/

namespace Jlreq.Jidori

/-- Test the first run whose end lies strictly after the boundary. -/
def crosses (runs : List (Nat × Nat)) (offset : Nat) : Bool :=
  (runs.dropWhile (fun r => decide (r.2 ≤ offset))).head?.any (fun r => decide (r.1 < offset))

/-- The partition search recognizes every strict interior and no endpoint. -/
theorem crosses_iff (runs : List (Nat × Nat)) (offset : Nat)
    (ordered : runs.Pairwise (fun a b => a.2 ≤ b.1)) :
    crosses runs offset = true ↔ ∃ r ∈ runs, r.1 < offset ∧ offset < r.2 := by
  induction runs with
  | nil => simp [crosses]
  | cons r rest ih =>
    obtain ⟨before, tail⟩ := List.pairwise_cons.mp ordered
    simp only [List.mem_cons, or_and_right, exists_or, exists_eq_left]
    by_cases ends : r.2 ≤ offset
    · simpa [crosses, ends, Nat.not_lt.mpr ends] using ih tail
    · have later : ¬ ∃ t ∈ rest, t.1 < offset ∧ offset < t.2 := by
        rintro ⟨t, member, starts, _⟩
        exact ends (Nat.le_trans (before t member) (Nat.le_of_lt starts))
      simp [crosses, ends, Nat.lt_of_not_ge ends, later]

/-- Apply the run test after the break rules have admitted a candidate. -/
def allows (runs : List (Nat × Nat)) (offset : Nat) (legal : Bool) : Bool :=
  legal && !crosses runs offset

/-- An eligible boundary lies outside every open base interval. -/
theorem solid_boundaries (runs : List (Nat × Nat)) (offset : Nat) (legal : Bool)
    (ordered : runs.Pairwise (fun a b => a.2 ≤ b.1)) :
    allows runs offset legal = true ↔ legal = true ∧ runs.all (fun r => decide (offset ≤ r.1 ∨ r.2 ≤ offset)) = true := by
  rw [allows, Bool.and_eq_true, Bool.not_eq_true', ← Bool.not_eq_true, crosses_iff runs offset ordered]
  simp only [List.all_eq_true, decide_eq_true_eq]
  apply and_congr_right
  intro _
  constructor
  · intro h r member
    by_cases start : offset ≤ r.1
    · exact Or.inl start
    · exact Or.inr (Nat.le_of_not_gt (fun stop => h ⟨r, member, Nat.lt_of_not_ge start, stop⟩))
  · rintro h ⟨r, member, start, stop⟩
    have outside := h r member
    omega

/-- The first run contains the boundary between two three-byte ideographs. -/
private theorem crosses_iff_witness :
    crosses [(0, 6), (6, 9)] 3 = true ↔
      ∃ r ∈ ([(0, 6), (6, 9)] : List (Nat × Nat)), r.1 < 3 ∧ 3 < r.2 :=
  crosses_iff [(0, 6), (6, 9)] 3 (by decide)

/-- A legal boundary between the runs remains available. -/
private theorem solid_boundaries_witness :
    allows [(0, 6), (6, 9)] 6 true = true ↔ true = true ∧
      ([(0, 6), (6, 9)] : List (Nat × Nat)).all (fun r => decide (6 ≤ r.1 ∨ r.2 ≤ 6)) = true :=
  solid_boundaries [(0, 6), (6, 9)] 6 true (by decide)

end Jlreq.Jidori
