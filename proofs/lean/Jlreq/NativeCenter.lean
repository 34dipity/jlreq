-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.CenterGrowth

/-!
# Centered tab arithmetic at the native widths

The working coordinate saturates at 64 bits.
The stored advance saturates at 32 bits.
The floor includes both the pressure and the reservation.
The two trailing contributions count towards the line end but do not affect the center.
-/

namespace Jlreq.NativeCenter

open Jlreq.CenterGrowth

/-- The inputs to one centered field, in logical line order. -/
structure Frame where
  /-- Inline cursor before the tab. -/
  cursor : Int
  /-- Space charged to the tab by adjacent content. -/
  charge : Int
  /-- Minimum tab advance. -/
  reservation : Int
  /-- Field content before expansion. -/
  width : Int
  /-- Selected center stop. -/
  stop : Int
  /-- Reserved space after the last member. -/
  trailing : Int
  /-- Other terminal spacing outside the anchor. -/
  meaning : Int
  /-- Available line extent. -/
  measure : Int

/-- The least possible origin at the selected stop. -/
def floorOf (f : Frame) : Int := f.cursor + f.charge + f.reservation

/-- Both contributions excluded from the anchor. -/
def excluded (f : Frame) : Int := f.trailing + f.meaning

/-- Attainment, a positive shortfall, and a representable measure. -/
def eligible (f : Frame) : Prop :=
  0 ≤ f.cursor ∧ 0 ≤ f.charge ∧ 0 ≤ f.reservation ∧ 0 ≤ f.trailing ∧
    0 ≤ f.meaning ∧ f.measure ≤ 2147483647 ∧
    admitted f.width (floorOf f) (excluded f) f.stop f.measure

/-- The source constructor rejects negative content and negative tab distance. -/
def makeGrowth (width gap : Int) : Option (Int × Int) :=
  if width < 0 ∨ gap < 0 then none else
    let half := width.tdiv 2
    some (clamp64 (width - clamp64 (half + half)), gap)

/-- The physical spacing requested from the allocator. -/
def spacing (parity gap need : Int) : Int :=
  if need ≤ 0 then need else
    let preceding := clamp64 (need - 1)
    let extra := min (clamp64 (preceding + parity)) gap
    clamp64 (need + extra)

/-- The offset subtracted from the position of a center stop. -/
def centerOffset (width : Int) : Int := width.tdiv 2

/-- The tab distance including its reserved advance. -/
def tabAdvance (cursor target reservation : Int) : Int :=
  clamp32 (clamp32 (max (clamp64 (clamp64 (target - reservation) - cursor)) 0) + reservation)

/-- The renderer charges pressure before resolving the tab. -/
def pressuredAdvance (cursor target reservation charge : Int) : Int :=
  tabAdvance (clamp64 (cursor + charge)) target reservation

/-- One source unit advances by its body, pressure, and tail in order. -/
def advance (cursor body charge tail : Int) : Int :=
  clamp64 (clamp64 (clamp64 (cursor + body) + charge) + tail)

/-- The inverse receives the natural tab distance and the remaining deficit. -/
def choose (f : Frame) : Option Int :=
  let natural := clamp64 (f.stop - centerOffset f.width)
  let floor := advance f.cursor f.reservation f.charge 0
  let need := f.measure - naturalEnd f.width f.stop (excluded f)
  (makeGrowth f.width (clamp64 (natural - floor))).map fun p => spacing p.1 p.2 need

/-- Resolve the stop again after distributing the physical spacing. -/
def fieldStart (f : Frame) (amount : Int) : Int :=
  let target := clamp64 (f.stop - centerOffset (clamp64 (f.width + amount)))
  let body := pressuredAdvance f.cursor target f.reservation f.charge
  advance f.cursor body f.charge 0

/-- The end includes both terminal contributions exactly once. -/
def fieldEnd (f : Frame) (amount : Int) : Int :=
  advance (fieldStart f amount) (clamp32 (clamp64 (f.width + amount))) f.meaning f.trailing

/-- The two widths are identical on small nonnegative values. -/
private theorem wide (n : Int) (_lo : -4294967296 ≤ n) (_hi : n ≤ 8589934592) :
    clamp64 n = n := by
  unfold clamp64
  omega

/-- A representable advance survives its conversion. -/
private theorem narrow (n : Int) (_lo : 0 ≤ n) (_hi : n ≤ 2147483647) :
    clamp32 n = n := by
  unfold clamp32
  omega

/-- The checked inverse retains the parity of the field and both branches of the minimum. -/
theorem inverse_exact (f : Frame) (valid : eligible f) :
    choose f = some (response f.width (floorOf f) (excluded f) f.stop f.measure) := by
  unfold eligible admitted floorOf excluded naturalEnd at valid
  have ok : 0 ≤ f.width := by omega
  unfold choose centerOffset makeGrowth advance
  simp only [Int.tdiv_eq_ediv_of_nonneg ok]
  rw [wide (f.stop - _) (by omega) (by omega)]
  rw [wide (f.cursor + f.reservation) (by omega) (by omega)]
  rw [wide (f.cursor + f.reservation + f.charge) (by omega) (by omega)]
  rw [wide (_ + 0) (by omega) (by omega)]
  rw [wide (_ - _) (by omega) (by omega)]
  rw [ite_eq_right (by omega)]
  simp only [Option.map_some, spacing]
  unfold response naturalEnd floorOf excluded
  rw [ite_eq_right (by omega)]
  simp only [clamp64]
  congr 1
  omega

/-- Even after the target retreats behind the cursor, the tab cannot cross the floor. -/
theorem origin_exact (f : Frame) (amount : Int) (valid : eligible f) (positive : 0 ≤ amount)
    (fits : f.width + amount + excluded f ≤ f.measure) :
    fieldStart f amount = origin f.width (floorOf f) f.stop amount := by
  unfold eligible admitted floorOf excluded naturalEnd at valid
  unfold excluded at fits
  have content : 0 ≤ f.width + amount := by omega
  unfold fieldStart pressuredAdvance advance tabAdvance centerOffset origin target floorOf
  dsimp only
  rw [wide (f.width + amount) (by omega) (by omega), Int.tdiv_eq_ediv_of_nonneg content]
  rw [wide (f.stop - _) (by omega) (by omega)]
  rw [wide (f.stop - _ - f.reservation) (by omega) (by omega)]
  rw [wide (f.cursor + f.charge) (by omega) (by omega)]
  rw [wide (_ - _) (by omega) (by omega)]
  rw [narrow (max _ _) (by omega) (by omega)]
  rw [narrow (_ + f.reservation) (by omega) (by omega)]
  rw [wide (f.cursor + _) (by omega) (by omega)]
  rw [wide (_ + f.charge) (by omega) (by omega)]
  rw [wide (_ + 0) (by omega) (by omega)]
  omega

/-- Both terminal contributions remain outside the center offset at every fitting amount. -/
theorem end_exact (f : Frame) (amount : Int) (valid : eligible f) (positive : 0 ≤ amount)
    (fits : f.width + amount + excluded f ≤ f.measure) :
    fieldEnd f amount = renderedEnd f.width (floorOf f) (excluded f) f.stop amount := by
  unfold fieldEnd advance
  rw [origin_exact f amount valid positive fits]
  unfold eligible admitted floorOf excluded naturalEnd at valid
  unfold excluded at fits
  unfold renderedEnd origin target floorOf excluded
  rw [wide (f.width + amount) (by omega) (by omega)]
  rw [narrow (f.width + amount) (by omega) (by omega)]
  rw [wide (_ + (f.width + amount)) (by omega) (by omega)]
  rw [wide (_ + f.meaning) (by omega) (by omega)]
  rw [wide (_ + f.trailing) (by omega) (by omega)]
  omega

/-- The native inverse fills the measure at the chosen spacing. -/
theorem reaches_measure (f : Frame) (valid : eligible f) :
    (choose f).map (fieldEnd f) = some f.measure := by
  have domain := valid.2.2.2.2.2.2
  obtain ⟨positive, fits⟩ := response_fits _ _ _ _ _ domain
  rw [inverse_exact f valid, Option.map_some, end_exact f _ valid (by omega) fits,
    response_reaches _ _ _ _ _ domain]

/-- No smaller nonnegative native spacing reaches the measure. -/
theorem strict_shortfall (f : Frame) (budget smaller : Int) (valid : eligible f)
    (chosen : choose f = some budget) (positive : 0 ≤ smaller) (below : smaller < budget) :
    fieldEnd f smaller < f.measure := by
  rw [inverse_exact f valid, Option.some.injEq] at chosen
  subst budget
  have domain := valid.2.2.2.2.2.2
  have fits := smaller_fits _ _ _ _ _ _ domain positive below
  rw [end_exact f smaller valid positive fits]
  exact every_smaller_is_short _ _ _ _ _ _ domain positive below

private def evenFrame : Frame := ⟨6000, 0, 0, 2000, 8000, 0, 0, 10000⟩
private def oddFrame : Frame := ⟨5800, 100, 100, 2001, 8000, 200, 100, 10300⟩
private def closedFrame : Frame := ⟨5800, 100, 100, 2000, 8000, 200, 100, 10800⟩

/-- The even field requires 1999 units for a gain of 1000. -/
private theorem inverse_exact_witness :
    choose evenFrame = some (response 2000 6000 0 8000 10000) :=
  inverse_exact evenFrame (by unfold eligible admitted; decide)

/-- An odd field still starts at 6001 units after adjustment. -/
private theorem origin_exact_witness :
    fieldStart oddFrame 1998 = origin 2001 6000 8000 1998 :=
  origin_exact oddFrame 1998 (by unfold eligible admitted; decide) (by decide) (by decide)

/-- Both trailing contributions are positive. -/
private theorem end_exact_witness :
    fieldEnd oddFrame 1998 = renderedEnd 2001 6000 300 8000 1998 :=
  end_exact oddFrame 1998 (by unfold eligible admitted; decide) (by decide) (by decide)

/-- The target passes behind the cursor in the closed case. -/
private theorem reaches_measure_witness :
    (choose closedFrame).map (fieldEnd closedFrame) = some 10800 :=
  reaches_measure closedFrame (by unfold eligible admitted; decide)

/-- Removing one physical unit leaves the line short. -/
private theorem strict_shortfall_witness : fieldEnd evenFrame 1998 < 10000 :=
  strict_shortfall evenFrame 1999 1998 (by unfold eligible admitted; decide)
    (by decide) (by decide) (by decide)

end Jlreq.NativeCenter
