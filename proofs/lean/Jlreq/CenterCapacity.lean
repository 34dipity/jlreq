-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.CenterPrefix
import Jlreq.NativeCenter

/-!
# Capacity of the two regions around a centered tab

The input lists contain capacities after projecting each boundary into one region.
Each projected capacity is nonnegative, including zero for an excluded boundary.
The proof uses no bound on the number of boundaries or the sum of their capacities.
It does not assume that an allocator can spend an arbitrary amount at a single boundary.
-/

namespace Jlreq.CenterCapacity

open Jlreq.NativeCenter Jlreq.CenterGrowth

/-- A left fold with saturation after every site. -/
def total (sites : List Nat) : Int :=
  sites.foldl (fun sum (site : Nat) => clamp64 (sum + site)) 0

/-- The minimum spacing when the suffix alone can fill the line. -/
def preferred (f : Frame) : Int :=
  response f.width (floorOf f) (excluded f) f.stop f.measure

/-- The physical expansion needed when the tab has closed. -/
def closed (f : Frame) : Int :=
  CenterPrefix.budget f.width (floorOf f) (excluded f) f.measure

/-- The last admissible shift of the incoming cursor. -/
def quota (f : Frame) : Int := CenterPrefix.selectorLimit f.cursor f.stop

/-- The two amounts assigned by the native plan with an effective prefix. -/
def allocation (f : Frame) (pre post : List Nat) : Int × Int :=
  let spacing := (choose f).getD 0
  let suffix := total post
  let need := f.measure - naturalEnd f.width f.stop (excluded f)
  if need ≤ 0 ∨ suffix ≥ spacing then (0, spacing) else
    let cap := min (total pre) (quota f)
    let required := clamp64 (need + (f.stop - f.width / 2 - floorOf f))
    (min (clamp64 (required - suffix)) cap, suffix)

/-- The mathematical plan uses the exact sums and the unbounded floor budget. -/
def requested (f : Frame) (pre post : List Nat) : Int × Int :=
  if preferred f ≤ post.sum then (0, preferred f)
  else (min (closed f - post.sum) (min (pre.sum : Int) (quota f)), post.sum)

/-- Either the suffix can fill the measure or the two regions together can close the tab. -/
def sufficient (f : Frame) (pre post : List Nat) : Prop :=
  preferred f ≤ post.sum ∨ closed f ≤ min (pre.sum : Int) (quota f) + (post.sum : Int)

/-- The resulting line end for the two physical expansion amounts. -/
def finish (f : Frame) (amounts : Int × Int) : Int :=
  CenterPrefix.renderedEnd f.width (floorOf f) (excluded f) f.stop amounts.1 amounts.2

/-- An incomplete line has the maximum working width.
A reduction or an actual overrun uses the final width.
A fitting expansion keeps the original shortfall for the cost. -/
def fitting (complete : Bool) (need available natural actual : Int) : Int :=
  if !complete then 9223372036854775807
  else if need < 0 ∨ actual > available then actual else natural

/-- Saturation commutes with appending any number of nonnegative increments. -/
private theorem fold_from (sites : List Nat) (start : Int) (lo : 0 ≤ start)
    (hi : start ≤ 9223372036854775807) :
    sites.foldl (fun sum (site : Nat) => clamp64 (sum + site)) start =
      min 9223372036854775807 (start + sites.sum) := by
  induction sites generalizing start with
  | nil => simp only [List.foldl_nil, List.sum_nil]; omega
  | cons n rest ih =>
    simp only [List.foldl_cons, List.sum_cons]
    rw [ih _ (by unfold clamp64; omega) (by unfold clamp64; omega)]
    unfold clamp64
    omega

/-- The aggregate matches the exact capacity up to the signed working limit. -/
theorem fold_exact (sites : List Nat) : total sites = min 9223372036854775807 (sites.sum : Int) := by
  simpa only [total, Int.zero_add] using fold_from sites 0 (by decide) (by decide)

/-- The least suffix spacing fits inside the closed budget, which fits the measure. -/
private theorem limits (f : Frame) (valid : eligible f) :
    1 ≤ preferred f ∧ preferred f ≤ closed f ∧ closed f ≤ 2147483647 ∧
    quota f ≤ 2147483647 ∧ naturalEnd f.width f.stop (excluded f) < f.measure := by
  unfold eligible admitted floorOf excluded naturalEnd at valid
  unfold preferred closed quota CenterPrefix.selectorLimit CenterPrefix.budget response
  unfold naturalEnd floorOf excluded
  omega

/-- A machine sum is used exactly when a larger mathematical sum cannot change the decision. -/
theorem allocation_exact (f : Frame) (pre post : List Nat) (valid : eligible f)
    (ahead : f.cursor < f.stop) : allocation f pre post = requested f pre post := by
  obtain ⟨pos, fits, bound, selector, short⟩ := limits f valid
  have q : 0 ≤ quota f := by unfold quota CenterPrefix.selectorLimit; omega
  unfold allocation requested
  rw [inverse_exact f valid, fold_exact, fold_exact]
  simp only [Option.getD_some, ← CenterPrefix.budget_eq_deficit_add_gap]
  unfold preferred closed at *
  split <;> split
  · rfl
  · omega
  · omega
  · unfold clamp64
    apply Prod.ext <;> dsimp only <;> omega

/-- A sufficient suffix meets the measure without shifting the floor. -/
private theorem suffix_only (f : Frame) (valid : eligible f) :
    finish f (0, preferred f) = f.measure := by
  simp only [finish, CenterPrefix.renderedEnd, CenterPrefix.origin, Int.add_zero]
  exact response_reaches _ _ _ _ _ valid.2.2.2.2.2.2

/-- The plan keeps the selected stop and fills the line exactly when capacity permits. -/
theorem allocation_fits (f : Frame) (pre post : List Nat) (valid : eligible f)
    (ahead : f.cursor < f.stop) :
    f.cursor + (allocation f pre post).1 < f.stop ∧
      finish f (allocation f pre post) ≤ f.measure ∧
      (finish f (allocation f pre post) = f.measure ↔ sufficient f pre post) := by
  rw [allocation_exact f pre post valid ahead]
  unfold requested sufficient
  split
  · rw [suffix_only f valid]
    dsimp only
    omega
  · rename_i short
    let cap := min (pre.sum : Int) (quota f)
    let amount := min (closed f - post.sum) cap
    have domain := valid.2.2.2.2.2.2
    have nonneg : 0 ≤ cap := by unfold cap quota CenterPrefix.selectorLimit; omega
    have fits := (limits f valid).2.1
    have positive : 0 ≤ amount := by unfold amount; omega
    have held : amount ≤ cap := by unfold amount; omega
    have stop := CenterPrefix.strict_selector_preserved f.cursor f.stop cap amount
      (by unfold cap quota; omega) positive held
    refine ⟨stop, ?_⟩
    by_cases enough : closed f ≤ cap + post.sum
    · have full : amount + post.sum = closed f := by unfold amount; omega
      have reaches : finish f (amount, post.sum) = f.measure :=
        (CenterPrefix.full_total_reaches _ _ _ _ _ _ _ domain (by omega)
          (by unfold preferred at short; omega) positive full).2
      change finish f (amount, post.sum) ≤ f.measure ∧
        (finish f (amount, post.sum) = f.measure ↔ _)
      rw [reaches]
      unfold cap at enough
      omega
    · have below : finish f (amount, post.sum) < f.measure :=
        CenterPrefix.insufficient_capacity_is_short _ _ _ _ _ cap post.sum amount post.sum
          domain nonneg (by omega) (by unfold preferred at short; omega)
          (by unfold closed at enough; omega) positive held (by omega) (by omega)
      change finish f (amount, post.sum) ≤ f.measure ∧
        (finish f (amount, post.sum) = f.measure ↔ _)
      unfold cap at enough
      omega

/-- The fitting function implements the full branch contract of the search. -/
theorem fitting_exact (complete : Bool) (need available natural actual : Int) :
    fitting complete need available natural actual =
      if complete then if need < 0 then actual else if available < actual then actual else natural
      else 9223372036854775807 := by
  by_cases reducing : need < 0 <;> by_cases overflow : available < actual <;>
    cases complete <;> simp [fitting, reducing, overflow, gt_iff_lt]

private def frame : Frame := ⟨6000, 0, 0, 1000, 8000, 0, 0, 8999⟩

/-- The final site would overflow the native aggregate. -/
private theorem fold_exact_witness :
    total [9223372036854775806, 0, 1, 2] = min 9223372036854775807
      (([9223372036854775806, 0, 1, 2] : List Nat).sum : Int) :=
  fold_exact [9223372036854775806, 0, 1, 2]

/-- A bounded suffix leaves a nonzero prefix. -/
private theorem allocation_exact_witness :
    allocation frame [0, 1699] [300] = requested frame [0, 1699] [300] :=
  allocation_exact frame [0, 1699] [300] (by unfold eligible admitted; decide) (by decide)

/-- The selected stop remains strictly ahead at the quota. -/
private theorem allocation_fits_witness :
    frame.cursor + (allocation frame [1999] []).1 < frame.stop ∧
      finish frame (allocation frame [1999] []) ≤ frame.measure ∧
      (finish frame (allocation frame [1999] []) = frame.measure ↔ sufficient frame [1999] []) :=
  allocation_fits frame [1999] [] (by unfold eligible admitted; decide) (by decide)

/-- A resolved tab exceeds the measure despite a reduction. -/
private theorem fitting_exact_witness : fitting true (-251) 8599 8850 8600 = 8600 :=
  fitting_exact true (-251) 8599 8850 8600

end Jlreq.CenterCapacity
