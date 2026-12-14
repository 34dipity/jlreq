-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Contract.Basic

/-!
# The kihon-hanmen in JLReq §2.4.2

An axis contains an integral number of cells with one gap between adjacent cells.
A line is a solid run of square character cells.
The physical axes follow the writing mode after calculation of the logical extents.
-/

namespace Jlreq.PageGrid

/-- Extent along either logical axis of a grid. -/
def span (body count gap : Nat) : Nat :=
  body * count + gap * (count - 1)

/-- The last cell ends exactly where the grid ends. -/
theorem interior_gaps (body gap n : Nat) :
    span body (n + 1) gap = n * (body + gap) + body := by
  simp only [span, Nat.add_sub_cancel, Nat.mul_add, Nat.mul_one]
  rw [Nat.mul_comm body n, Nat.mul_comm gap n]
  omega

/-- Two columns, each 19 eight-point cells wide, have one gap. -/
private theorem interior_gaps_witness :
    span 152 (1 + 1) 16 = 1 * (152 + 16) + 152 :=
  interior_gaps 152 16 1

/-- Resolve the products and their sum separately at the native upper bound. -/
def checkedSpan (body count gap limit : Nat) : Option Nat :=
  if body * count ≤ limit then
    if gap * (count - 1) ≤ limit then
      if body * count + gap * (count - 1) ≤ limit then
        some (body * count + gap * (count - 1))
      else none
    else none
  else none

/-- For positive counts, checking each operation rejects exactly the oversized extents. -/
theorem checked_span (body count gap limit : Nat) (positive : 0 < count) :
    checkedSpan body count gap limit = some (span body count gap) ↔
      span body count gap ≤ limit := by
  obtain ⟨n, rfl⟩ := Nat.exists_eq_succ_of_ne_zero (Nat.ne_of_gt positive)
  unfold span
  unfold checkedSpan
  generalize body * n.succ = cells' at *
  generalize gap * (n.succ - 1) = spaces at *
  by_cases fits : cells' + spaces ≤ limit
  · have left : cells' ≤ limit := by omega
    have right : spaces ≤ limit := by omega
    simp [fits, left, right]
  · simp [fits]

/-- Both column bodies fit within 319 units, but the intervening gap does not. -/
private theorem checked_span_witness :
    checkedSpan 152 2 16 319 = some (span 152 2 16) ↔ span 152 2 16 ≤ 319 :=
  checked_span 152 2 16 319 (by decide)

/-- Physical width and height in the caller's unit. -/
def dimensions (vertical : Bool) (em chars lines columns lineGap columnGap : Nat) :
    Nat × Nat :=
  let inline := span (span em chars 0) columns columnGap
  let block := span em lines lineGap
  if vertical then (block, inline) else (inline, block)

/-- The two coordinates exchange their roles without changing either measure. -/
theorem axis_exchange (em chars lines columns lineGap columnGap : Nat) :
    dimensions true em chars lines columns lineGap columnGap =
      (dimensions false em chars lines columns lineGap columnGap).swap := by
  rfl

/-- A nonsquare two-column grid distinguishes the axes. -/
private theorem axis_exchange_witness :
    dimensions true 8 19 40 2 4 16 = (dimensions false 8 19 40 2 4 16).swap :=
  axis_exchange 8 19 40 2 4 16

/-- The single-column and multiple-column examples in both writing modes. -/
theorem examples (vertical : Bool) :
    (if vertical then dimensions true 9 52 18 1 8 0 = (298, 468) ∧
      dimensions true 9 25 21 2 6 18 = (309, 468)
    else dimensions false 9 35 28 1 8 0 = (315, 468) ∧
      dimensions false 8 19 40 2 4 16 = (320, 476)) := by
  cases vertical <;> decide

/-- Horizontal examples in points. -/
private theorem examples_witness :
    dimensions false 9 35 28 1 8 0 = (315, 468) ∧
      dimensions false 8 19 40 2 4 16 = (320, 476) :=
  examples false

end Jlreq.PageGrid
