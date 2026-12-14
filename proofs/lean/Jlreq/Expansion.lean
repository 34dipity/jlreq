-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Distribute

/-!
# Proportional expansion in JLReq §3.8.4

The Japanese and Latin boundary at stage two can grow to one third of an em.
The caller selects the size associated with the spacing in Table 1.
The weighted reduction vectors also exercise expansion from zero adjustments.
The test checks explicit ceilings and omits ceilings that exceed or equal the request.
The syntax check projects the third-em numerator and the operators that select each stage.
-/

namespace Jlreq.Expansion

/-- Resolve 240 units of a 720-unit em using the quotient and the nonzero remainder. -/
def third (size : Nat) : Nat :=
  size * 240 / 720 + if size * 240 % 720 = 0 then 0 else 1

/-- Every admitted size fits the native product and result widths.
The result is the least whole unit at or above one third of the size. -/
theorem third_ceiling (size : Nat) (admitted : size ≤ 2147483647) :
    size * 240 ≤ 18446744073709551615 ∧ third size ≤ 715827883 ∧
      size ≤ third size * 3 ∧ third size * 3 < size + 3 := by
  unfold third
  split <;> omega

/-- Adding two to the size before division would overflow at the native maximum. -/
private theorem third_ceiling_witness :
    2147483647 * 240 ≤ 18446744073709551615 ∧ third 2147483647 ≤ 715827883 ∧
      2147483647 ≤ third 2147483647 * 3 ∧ third 2147483647 * 3 < 2147483647 + 3 :=
  third_ceiling 2147483647 (by decide)

open Jlreq.Distribute

/-- Stage four revisits the explicit sites and the sites of stages two and three. -/
def residual (explicit : Bool) (stage : Option Nat) : Bool :=
  explicit || stage.any (fun n => decide (2 ≤ n ∧ n ≤ 3))

/-- A bounded word space needs its own residual permission. -/
theorem residual_scope (explicit : Bool) (stage : Option Nat) :
    residual explicit stage = true ↔ explicit = true ∨ stage = some 2 ∨ stage = some 3 := by
  cases stage <;> cases explicit <;> simp [residual] <;> omega

/-- The first bounded stage by itself does not reenter the residual pass. -/
private theorem residual_scope_witness :
    residual false (some 1) = true ↔ false = true ∨ some 1 = some 2 ∨ some 1 = some 3 :=
  residual_scope false (some 1)

/-- Give each stage up to its capacity in the declared order. -/
def stages (need : Nat) : List Nat → List Nat
  | [] => []
  | cap :: rest => min need cap :: stages (need - min need cap) rest

/-- Every prefix takes exactly what the available sites can hold up to the requested amount. -/
theorem stage_budget (need : Nat) (capacities : List Nat) :
    (stages need capacities).sum = min need capacities.sum ∧
    (stages need capacities).length = capacities.length ∧
    ∀ count : Nat, ((stages need capacities).take count).sum = min need (capacities.take count).sum := by
  induction capacities generalizing need with
  | nil => simp [stages]
  | cons cap rest ih =>
    obtain ⟨total, size, partialSum⟩ := ih (need - min need cap)
    simp only [stages, List.sum_cons, List.length_cons, total, size]
    refine ⟨by omega, True.intro, ?_⟩
    intro count
    cases count with
    | zero => simp
    | succ n =>
      simp only [List.take_succ_cons, List.sum_cons, partialSum]
      omega

/-- A six-unit need fills the first stage and takes one from the second. -/
private theorem stage_budget_witness :
    (stages 6 [5, 8, 2]).sum = 6 ∧ (stages 6 [5, 8, 2]).length = 3 ∧
    ∀ count : Nat, ((stages 6 [5, 8, 2]).take count).sum = min 6 ([5, 8, 2].take count).sum :=
  stage_budget 6 [5, 8, 2]

/-- A site with no effective ceiling can use the whole requested amount as its ceiling. -/
def limit (amount : Int) (site : Site) : Site :=
  ⟨site.weight, min site.ceiling (max amount 0)⟩

/-- Truncation at the request preserves the total that all sites can receive. -/
private theorem target (amount : Int) (sites : List Site) :
    min (max amount 0) ((sites.map (limit amount)).map fun s => max s.ceiling 0).sum =
      min (max amount 0) (sites.map fun s => max s.ceiling 0).sum := by
  induction sites with
  | nil => rfl
  | cons s rest ih =>
    simp only [List.map_cons, List.sum_cons, limit]
    have nonneg (xs : List Site) : 0 ≤ (xs.map fun x => max x.ceiling 0).sum := by
      induction xs with
      | nil => simp
      | cons a b h => simp only [List.map_cons, List.sum_cons]; omega
    have first := nonneg rest
    have := nonneg (rest.map (limit amount))
    omega

/-- Exact share scaled by a positive denominator. -/
private def quota (p q : Int) (s : Site) : Int :=
  min (max s.ceiling 0 * q) (p * max s.weight 1)

/-- No scaled share exceeds the sum of all scaled shares. -/
private theorem component_le (p q : Int) (hp : 0 ≤ p) (hq : 0 < q)
    (sites : List Site) (site : Site) (member : site ∈ sites) :
    quota p q site ≤ (sites.map (quota p q)).sum := by
  have nonneg (x : Site) : 0 ≤ quota p q x :=
    Int.le_min.mpr ⟨Int.mul_nonneg (by omega) (by omega), Int.mul_nonneg hp (by omega)⟩
  have all (xs : List Site) : 0 ≤ (xs.map (quota p q)).sum := by
    induction xs with
    | nil => simp
    | cons a b h => simp only [List.map_cons, List.sum_cons]; exact Int.add_nonneg (nonneg a) h
  induction sites with
  | nil => simp at member
  | cons a rest ih =>
    simp only [List.map_cons, List.sum_cons]
    rcases List.mem_cons.mp member with rfl | later
    · have := all rest
      omega
    · have first := nonneg a
      have := ih later
      omega

/-- Truncating an ineffective ceiling keeps each scaled quota at a conserving level. -/
private theorem same (amount p q : Int) (positive : 0 < q) (site : Site)
    (fits : quota p q site ≤ max amount 0 * q) :
    quota p q (limit amount site) = quota p q site := by
  by_cases h : site.ceiling ≤ max amount 0
  · simp [limit, Int.min_eq_left h]
  · have larger : max amount 0 ≤ site.ceiling := by omega
    have room := Int.mul_le_mul_of_nonneg_right larger (Int.le_of_lt positive)
    have cap : 0 ≤ site.ceiling := by omega
    have available : 0 ≤ max amount 0 := by omega
    simp only [quota, limit, Int.min_eq_right larger, Int.max_eq_left cap, Int.max_eq_left available] at *
    omega

/-- Replacing every ceiling above the request with that request preserves all shares.
This includes the order of rounding equal fractional shares. -/
theorem cap_invariant (rem : Remainder) (amount : Int) (sites : List Site) :
    distributeWeighted rem amount (sites.map (limit amount)) = distributeWeighted rem amount sites := by
  obtain ⟨p, q, hp, hq, exactSum, within⟩ := distributeWeighted_proportional rem amount sites
  have each (s : Site) (mem : s ∈ sites) : quota p q (limit amount s) = quota p q s := by
    apply same amount p q hq
    have bound := component_le p q hp hq sites s mem
    unfold quota at bound
    rw [exactSum] at bound
    exact Int.le_trans bound (Int.mul_le_mul_of_nonneg_right (by omega) (by omega))
  have shifted (i : Nat) (inside : i < sites.length) :
      quota p q ((sites.map (limit amount)).getD i ⟨1, 0⟩) = quota p q (sites.getD i ⟨1, 0⟩) := by
    rw [List.getD_eq_getElem?_getD, List.getElem?_map, List.getElem?_eq_getElem inside,
        List.getD_eq_getElem?_getD, List.getElem?_eq_getElem inside]
    exact each _ (List.getElem_mem inside)
  have len := distributeWeighted_length rem amount sites
  symm
  apply distributeWeighted_unique rem amount (sites.map (limit amount)) _ _ _ p q hp hq
  · change ((sites.map (limit amount)).map (quota p q)).sum = _
    rw [target, List.map_map]
    have agree : sites.map (quota p q ∘ limit amount) = sites.map (quota p q) :=
      List.map_congr_left each
    rw [agree]
    exact exactSum
  · intro i hi
    change (_ - 1) * q < quota p q _ ∧ quota p q _ < (_ + 1) * q
    rw [shifted i (by omega)]
    exact within i
  · intro i hi j hj order short
    change _ * q < quota p q _ at short
    change _ * q ≤ quota p q _
    rw [shifted i (by omega)] at short
    rw [shifted j (by omega)]
    exact distributeWeighted_order rem amount sites p q hp hq exactSum i j order short
  · rw [len, List.length_map]
  · rw [target, distributeWeighted_sum]

/-- The first space has one unit of room and the other two share forty by weight. -/
private theorem cap_invariant_witness :
    distributeWeighted .trailing 41 ([⟨1, 1⟩, ⟨1, 80⟩, ⟨2, 80⟩].map (limit 41)) =
      distributeWeighted .trailing 41 [⟨1, 1⟩, ⟨1, 80⟩, ⟨2, 80⟩] :=
  cap_invariant .trailing 41 [⟨1, 1⟩, ⟨1, 80⟩, ⟨2, 80⟩]

end Jlreq.Expansion
