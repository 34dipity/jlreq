-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Contract.Basic

/-!
# Line search at one candidate endpoint

The components of a rank are the accumulated overrun, the remaining cost and the predecessor index.
The order and the two passes implementing the preference in §3.5.4 are project choices.
Every candidate in the list belongs to the current mandatory partition.
-/

namespace Jlreq.Search

/-- Rust derives the first two comparisons from the order of the fields in SearchCost. -/
def precedes (a b : Nat × Nat × Nat) : Bool :=
  decide (a.1 < b.1 ∨ (a.1 = b.1 ∧
    (a.2.1 < b.2.1 ∨ (a.2.1 = b.2.1 ∧ a.2.2 < b.2.2))))

/-- The predecessor closest to the beginning wins an exact cost tie. -/
theorem tie (overrun rest a b : Nat) :
    precedes (overrun, rest, a) (overrun, rest, b) = true ↔ a < b := by
  simp [precedes]

/-- An earlier break wins even when the search examines it last. -/
private theorem tie_witness :
    precedes (0, 518400, 1) (0, 518400, 2) = true ↔ 1 < 2 :=
  tie 0 518400 1 2

/-- Scan a nonempty list of reachable predecessors in visit order. -/
def best (head : Nat × Nat × Nat) (tail : List (Nat × Nat × Nat)) : Nat × Nat × Nat :=
  tail.foldl (fun old c => if precedes c old then c else old) head

/-- The selected rank occurs in the input and no input rank improves it. -/
theorem minimum (head : Nat × Nat × Nat) (tail : List (Nat × Nat × Nat)) :
    best head tail ∈ head :: tail ∧
      (head :: tail).all (fun c => !precedes c (best head tail)) = true := by
  induction tail generalizing head with
  | nil => simp [best, precedes]
  | cons c rest ih =>
    let next := if precedes c head then c else head
    have step : best head (c :: rest) = best next rest := rfl
    rw [step]
    have result := ih next
    simp only [List.mem_cons, List.all_cons, Bool.and_eq_true, Bool.not_eq_true'] at result ⊢
    obtain ⟨member, unbeaten, others⟩ := result
    refine ⟨?_, ?_, ?_, others⟩
    · rcases member with eq | mem
      · rw [eq]
        unfold next
        split <;> simp
      · exact Or.inr (Or.inr mem)
    all_goals
      generalize best next rest = winner at unbeaten ⊢
      unfold next at unbeaten
      split at unbeaten
      all_goals
        rename_i compared
        simp only [precedes, decide_eq_true_eq, decide_eq_false_iff_not] at compared unbeaten ⊢
        omega

/-- A shorter last line can lose to an earlier predecessor while an overrun loses to both. -/
private theorem minimum_witness :
    best (1, 0, 3) [(0, 1, 2), (0, 1, 1)] ∈ [(1, 0, 3), (0, 1, 2), (0, 1, 1)] ∧
      [(1, 0, 3), (0, 1, 2), (0, 1, 1)].all
        (fun c => !precedes c (best (1, 0, 3) [(0, 1, 2), (0, 1, 1)])) = true :=
  minimum (1, 0, 3) [(0, 1, 2), (0, 1, 1)]

/-- Only a strict excess can stop the remaining scan. -/
def stop (width available best : Nat) : Bool :=
  decide (width > available ∧ min (width - available) (2 ^ 62 - 1) > best)

/-- Every extension respecting the width floor loses even after the cost reaches its ceiling. -/
theorem pruning (low width available prefixCost bestCost : Nat)
    (floor : low ≤ width) (pruned : stop low available bestCost = true) :
    bestCost < min (prefixCost + (width - available)) (2 ^ 62 - 1) := by
  simp only [stop, decide_eq_true_eq] at pruned
  omega

/-- Reject an edge with at least one unit of overrun against a fitting line. -/
private theorem pruning_witness : 0 < min (1 + (2002 - 2000)) (2 ^ 62 - 1) :=
  pruning 2001 2002 2000 1 0 (by decide) (by decide)

/-- Adopt a second arrangement only when its line count agrees and it satisfies the minimum. -/
def replace (natural bought minimum last : Nat) : Bool :=
  decide (bought = natural ∧ last ≥ minimum)

/-- A failed second pass keeps the natural breaks and the short-line diagnostic. -/
theorem same_lines (natural bought minimum last : Nat) :
    replace natural bought minimum last = false ↔ bought ≠ natural ∨ last < minimum := by
  simp only [replace, decide_eq_false_iff_not]
  omega

/-- Two clusters on the last line cannot meet a request for three. -/
private theorem same_lines_witness :
    replace 3 3 3 2 = false ↔ 3 ≠ 3 ∨ 2 < 3 :=
  same_lines 3 3 3 2

end Jlreq.Search
