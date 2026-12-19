-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.CenterGrowth

/-!
# Prefix support for a terminal centered field

These integer theorems describe independently supplied prefix and suffix amounts.
Source refinements must establish effective prefix transmission, fixed targets and exclusions, legal allocation, and preservation of earlier selectors.
The arithmetic alone does not establish those renderer properties.
-/

namespace Jlreq.CenterPrefix

open Jlreq.CenterGrowth

/-- The total expansion needed when the shifted floor determines the end. -/
def budget (width floor excluded measure : Int) : Int :=
  measure - floor - width - excluded

/-- The origin after the prefix shifts the floor and the suffix expands the content. -/
def origin (width floor stop prefixAmount suffix : Int) : Int :=
  max (floor + prefixAmount) (target width stop suffix)

/-- The end after both physical expansion amounts, including the terminal exclusions. -/
def renderedEnd (width floor excluded stop prefixAmount suffix : Int) : Int :=
  origin width floor stop prefixAmount suffix + width + suffix + excluded

/-- The floor budget is the original deficit plus the original natural gap. -/
theorem budget_eq_deficit_add_gap (width floor excluded stop measure : Int) :
    budget width floor excluded measure =
      measure - naturalEnd width stop excluded + (stop - width / 2 - floor) := by
  unfold budget naturalEnd
  omega

/-- Insufficient suffix expansion cannot overshoot while the total stays within the floor budget. -/
theorem bounded_total_does_not_overshoot (width floor excluded stop measure prefixAmount suffix : Int)
    (_valid : admitted width floor excluded stop measure)
    (_suffixNonnegative : 0 ≤ suffix)
    (_suffixShort : suffix < response width floor excluded stop measure)
    (_prefixNonnegative : 0 ≤ prefixAmount)
    (_within : prefixAmount + suffix ≤ budget width floor excluded measure) :
    renderedEnd width floor excluded stop prefixAmount suffix ≤ measure := by
  unfold admitted naturalEnd at _valid
  unfold response naturalEnd at _suffixShort
  unfold renderedEnd origin target budget at *
  omega

/-- Filling the floor budget with insufficient suffix expansion strictly selects the floor and reaches the measure. -/
theorem full_total_reaches (width floor excluded stop measure prefixAmount suffix : Int)
    (_valid : admitted width floor excluded stop measure)
    (_suffixNonnegative : 0 ≤ suffix)
    (_suffixShort : suffix < response width floor excluded stop measure)
    (_prefixNonnegative : 0 ≤ prefixAmount)
    (_full : prefixAmount + suffix = budget width floor excluded measure) :
    target width stop suffix < floor + prefixAmount ∧
      renderedEnd width floor excluded stop prefixAmount suffix = measure := by
  unfold admitted naturalEnd at _valid
  unfold response naturalEnd at _suffixShort
  unfold renderedEnd origin target budget at *
  omega

/-- Sufficient combined capacity supplies a positive legal prefix and reaches the measure using the full suffix capacity. -/
theorem sufficient_capacity_reaches (width floor excluded stop measure prefixCapacity suffixCapacity : Int)
    (valid : admitted width floor excluded stop measure)
    (_prefixNonnegative : 0 ≤ prefixCapacity)
    (suffixNonnegative : 0 ≤ suffixCapacity)
    (suffixShort : suffixCapacity < response width floor excluded stop measure)
    (_capacity : budget width floor excluded measure ≤ prefixCapacity + suffixCapacity) :
    0 < budget width floor excluded measure - suffixCapacity ∧
      budget width floor excluded measure - suffixCapacity ≤ prefixCapacity ∧
      target width stop suffixCapacity < floor + (budget width floor excluded measure - suffixCapacity) ∧
      renderedEnd width floor excluded stop
        (budget width floor excluded measure - suffixCapacity) suffixCapacity = measure := by
  have prefixPositive : 0 < budget width floor excluded measure - suffixCapacity := by
    unfold response naturalEnd at suffixShort
    unfold budget
    omega
  have reaches := full_total_reaches width floor excluded stop measure
    (budget width floor excluded measure - suffixCapacity) suffixCapacity valid
    suffixNonnegative suffixShort (by omega) (by omega)
  omega

/-- Insufficient combined capacity leaves every legal allocation strictly short. -/
theorem insufficient_capacity_is_short (width floor excluded stop measure prefixCapacity suffixCapacity prefixAmount suffix : Int)
    (_valid : admitted width floor excluded stop measure)
    (_prefixCapacityNonnegative : 0 ≤ prefixCapacity)
    (_suffixCapacityNonnegative : 0 ≤ suffixCapacity)
    (_suffixCapacityShort : suffixCapacity < response width floor excluded stop measure)
    (_capacityShort : prefixCapacity + suffixCapacity < budget width floor excluded measure)
    (_prefixNonnegative : 0 ≤ prefixAmount) (_prefixBound : prefixAmount ≤ prefixCapacity)
    (_suffixNonnegative : 0 ≤ suffix) (_suffixBound : suffix ≤ suffixCapacity) :
    renderedEnd width floor excluded stop prefixAmount suffix < measure := by
  unfold admitted naturalEnd at _valid
  unfold response naturalEnd at _suffixCapacityShort
  unfold renderedEnd origin target budget at *
  omega

/-- The largest integer prefix that leaves the cursor strictly before the stop. -/
def selectorLimit (cursor stop : Int) : Int := stop - cursor - 1

/-- The integer capacity ending one unit before the stop preserves its strict selector. -/
theorem strict_selector_preserved (cursor stop prefixCapacity prefixAmount : Int)
    (_capacity : prefixCapacity ≤ selectorLimit cursor stop)
    (_nonnegative : 0 ≤ prefixAmount) (_within : prefixAmount ≤ prefixCapacity) :
    cursor + prefixAmount < stop := by
  unfold selectorLimit at _capacity
  omega

/-- Bounded legal expansion fits native components and keeps its end within the measure. -/
theorem native_ranges (width floor excluded stop measure cursor prefixAmount suffix : Int)
    (valid : admitted width floor excluded stop measure)
    (_bounded : measure ≤ 2147483647)
    (_cursorNonnegative : 0 ≤ cursor) (_cursorBeforeFloor : cursor ≤ floor)
    (suffixNonnegative : 0 ≤ suffix)
    (suffixShort : suffix < response width floor excluded stop measure)
    (prefixNonnegative : 0 ≤ prefixAmount)
    (within : prefixAmount + suffix ≤ budget width floor excluded measure) :
    (0 ≤ prefixAmount ∧ prefixAmount ≤ 2147483647) ∧
      (0 ≤ suffix ∧ suffix ≤ 2147483647) ∧
      (0 ≤ cursor + prefixAmount ∧ cursor + prefixAmount ≤ 2147483647) ∧
      (0 ≤ floor + prefixAmount ∧ floor + prefixAmount ≤ 2147483647) ∧
      (0 ≤ width + suffix ∧ width + suffix ≤ 2147483647) ∧
      (-2147483648 ≤ target width stop suffix ∧ target width stop suffix ≤ 2147483647) ∧
      (0 ≤ origin width floor stop prefixAmount suffix ∧ origin width floor stop prefixAmount suffix ≤ 2147483647) ∧
      (0 ≤ renderedEnd width floor excluded stop prefixAmount suffix ∧
        renderedEnd width floor excluded stop prefixAmount suffix ≤ measure) := by
  have endBound := bounded_total_does_not_overshoot width floor excluded stop measure
    prefixAmount suffix valid suffixNonnegative suffixShort prefixNonnegative within
  unfold admitted naturalEnd at valid
  unfold budget at within
  unfold renderedEnd origin target at *
  omega

/-- Native component and intermediate clamps preserve the bounded arithmetic values. -/
theorem native_clamps_exact (width floor excluded stop measure cursor prefixAmount suffix : Int)
    (valid : admitted width floor excluded stop measure)
    (bounded : measure ≤ 2147483647)
    (cursorNonnegative : 0 ≤ cursor) (cursorBeforeFloor : cursor ≤ floor)
    (suffixNonnegative : 0 ≤ suffix)
    (suffixShort : suffix < response width floor excluded stop measure)
    (prefixNonnegative : 0 ≤ prefixAmount)
    (within : prefixAmount + suffix ≤ budget width floor excluded measure) :
    clamp32 prefixAmount = prefixAmount ∧ clamp32 suffix = suffix ∧
      clamp64 (cursor + prefixAmount) = cursor + prefixAmount ∧
      clamp32 (cursor + prefixAmount) = cursor + prefixAmount ∧
      clamp64 (floor + prefixAmount) = floor + prefixAmount ∧
      clamp32 (floor + prefixAmount) = floor + prefixAmount ∧
      clamp64 (width + suffix) = width + suffix ∧
      clamp32 (width + suffix) = width + suffix ∧
      clamp64 (target width stop suffix) = target width stop suffix ∧
      clamp32 (target width stop suffix) = target width stop suffix ∧
      clamp32 (origin width floor stop prefixAmount suffix) =
        origin width floor stop prefixAmount suffix ∧
      clamp64 (origin width floor stop prefixAmount suffix + width + suffix) =
        origin width floor stop prefixAmount suffix + width + suffix ∧
      clamp64 (renderedEnd width floor excluded stop prefixAmount suffix) =
        renderedEnd width floor excluded stop prefixAmount suffix ∧
      clamp32 (renderedEnd width floor excluded stop prefixAmount suffix) =
        renderedEnd width floor excluded stop prefixAmount suffix := by
  have ranges := native_ranges width floor excluded stop measure cursor prefixAmount suffix
    valid bounded cursorNonnegative cursorBeforeFloor suffixNonnegative suffixShort
    prefixNonnegative within
  unfold admitted at valid
  unfold renderedEnd at ranges ⊢
  unfold clamp32 clamp64
  omega

/-- The floor budget identity applied to a field with a strict positive deficit. -/
private theorem budget_eq_deficit_add_gap_witness :
    budget 1000 6000 0 8999 =
      8999 - naturalEnd 1000 8000 0 + (8000 - (1000 : Int) / 2 - 6000) :=
  budget_eq_deficit_add_gap 1000 6000 0 8000 8999

/-- A nonzero bounded suffix and an incomplete prefix do not overshoot. -/
private theorem bounded_total_does_not_overshoot_witness :
    renderedEnd 1000 6000 0 8000 1000 400 ≤ 8999 :=
  bounded_total_does_not_overshoot 1000 6000 0 8000 8999 1000 400
    (by unfold admitted naturalEnd; decide) (by decide) (by decide) (by decide) (by decide)

/-- A positive prefix reaches the measure with no suffix expansion. -/
private theorem full_total_reaches_witness :
    target 1000 8000 0 < 6000 + (1999 : Int) ∧
      renderedEnd 1000 6000 0 8000 1999 0 = 8999 :=
  full_total_reaches 1000 6000 0 8000 8999 1999 0
    (by unfold admitted naturalEnd; decide) (by decide) (by decide) (by decide) (by decide)

/-- A bounded nonzero suffix combines with exactly enough prefix capacity. -/
private theorem sufficient_capacity_reaches_witness :
    0 < budget 1000 6000 0 8999 - 400 ∧
      budget 1000 6000 0 8999 - 400 ≤ 1599 ∧
      target 1000 8000 400 < 6000 + (budget 1000 6000 0 8999 - 400) ∧
      renderedEnd 1000 6000 0 8000 (budget 1000 6000 0 8999 - 400) 400 = 8999 :=
  sufficient_capacity_reaches 1000 6000 0 8000 8999 1599 400
    (by unfold admitted naturalEnd; decide) (by decide) (by decide) (by decide) (by decide)

/-- Exhausting insufficient prefix and suffix capacities still leaves a short line. -/
private theorem insufficient_capacity_is_short_witness :
    renderedEnd 1000 6000 0 8000 1000 400 < 8999 :=
  insufficient_capacity_is_short 1000 6000 0 8000 8999 1000 400 1000 400
    (by unfold admitted naturalEnd; decide) (by decide) (by decide) (by decide)
    (by decide) (by decide) (by decide) (by decide) (by decide)

/-- The largest permitted integer prefix leaves the cursor exactly one unit before the stop. -/
private theorem strict_selector_preserved_witness : (6000 : Int) + 1999 < 8000 :=
  strict_selector_preserved 6000 8000 1999 1999 (by decide) (by decide) (by decide)

/-- The combined allocation reaching the measure fits every native component. -/
private theorem native_ranges_witness :
    (0 ≤ (1599 : Int) ∧ (1599 : Int) ≤ 2147483647) ∧
      (0 ≤ (400 : Int) ∧ (400 : Int) ≤ 2147483647) ∧
      (0 ≤ (6000 : Int) + 1599 ∧ (6000 : Int) + 1599 ≤ 2147483647) ∧
      (0 ≤ (6000 : Int) + 1599 ∧ (6000 : Int) + 1599 ≤ 2147483647) ∧
      (0 ≤ (1000 : Int) + 400 ∧ (1000 : Int) + 400 ≤ 2147483647) ∧
      (-2147483648 ≤ target 1000 8000 400 ∧ target 1000 8000 400 ≤ 2147483647) ∧
      (0 ≤ origin 1000 6000 8000 1599 400 ∧ origin 1000 6000 8000 1599 400 ≤ 2147483647) ∧
      (0 ≤ renderedEnd 1000 6000 0 8000 1599 400 ∧
        renderedEnd 1000 6000 0 8000 1599 400 ≤ 8999) :=
  native_ranges 1000 6000 0 8000 8999 6000 1599 400
    (by unfold admitted naturalEnd; decide) (by decide) (by decide) (by decide)
    (by decide) (by decide) (by decide) (by decide)

/-- The same allocation preserves its values under all stated native clamps. -/
private theorem native_clamps_exact_witness :
    clamp32 1599 = 1599 ∧ clamp32 400 = 400 ∧
      clamp64 ((6000 : Int) + 1599) = (6000 : Int) + 1599 ∧
      clamp32 ((6000 : Int) + 1599) = (6000 : Int) + 1599 ∧
      clamp64 ((6000 : Int) + 1599) = (6000 : Int) + 1599 ∧
      clamp32 ((6000 : Int) + 1599) = (6000 : Int) + 1599 ∧
      clamp64 ((1000 : Int) + 400) = (1000 : Int) + 400 ∧
      clamp32 ((1000 : Int) + 400) = (1000 : Int) + 400 ∧
      clamp64 (target 1000 8000 400) = target 1000 8000 400 ∧
      clamp32 (target 1000 8000 400) = target 1000 8000 400 ∧
      clamp32 (origin 1000 6000 8000 1599 400) = origin 1000 6000 8000 1599 400 ∧
      clamp64 (origin 1000 6000 8000 1599 400 + 1000 + 400) =
        origin 1000 6000 8000 1599 400 + 1000 + 400 ∧
      clamp64 (renderedEnd 1000 6000 0 8000 1599 400) =
        renderedEnd 1000 6000 0 8000 1599 400 ∧
      clamp32 (renderedEnd 1000 6000 0 8000 1599 400) =
        renderedEnd 1000 6000 0 8000 1599 400 :=
  native_clamps_exact 1000 6000 0 8000 8999 6000 1599 400
    (by unfold admitted naturalEnd; decide) (by decide) (by decide) (by decide)
    (by decide) (by decide) (by decide) (by decide)

end Jlreq.CenterPrefix
