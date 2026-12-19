-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Ruby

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

/-- Freeze a separate distribution for every group on the same serial base. -/
def allocations (widths : List Nat) (base count : Nat) (rem : Remainder)
    (dist : Ruby.Distribution) : List (List Nat) :=
  widths.map fun width => Ruby.groupShares (width - base) count rem dist

/-- All frozen leading shares move the base forward. -/
def leads (widths : List Nat) (base count : Nat) (rem : Remainder)
    (dist : Ruby.Distribution) : Nat :=
  ((allocations widths base count rem dist).map (fun xs => xs.headD 0)).sum

/-- A reading that opens its base moves back by its own leading share. -/
def origin (before after : List Nat) (width base count : Nat) (rem : Remainder)
    (dist : Ruby.Distribution) : Nat :=
  leads (before ++ width :: after) base count rem dist -
    (Ruby.groupShares (width - base) count rem dist).headD 0

/-- The other readings move the origin by exactly their leading shares, even at equal widths. -/
theorem reading_origin (before after : List Nat) (width base count : Nat) (rem : Remainder)
    (dist : Ruby.Distribution) :
    origin before after width base count rem dist = leads (before ++ after) base count rem dist := by
  simp [origin, leads, allocations, List.sum_append]
  omega

/-- Each reading spends its own excess over an adjustable base in full. -/
theorem independent_shares (widths : List Nat) (base count : Nat) (rem : Remainder)
    (dist : Ruby.Distribution) (multiple : 2 ≤ count) :
    (allocations widths base count rem dist).map List.sum = widths.map (fun width => width - base) := by
  simp only [allocations, List.map_map]
  apply List.map_congr_left
  intro width _
  exact Ruby.groupShares_sum _ _ _ _ (Or.inl multiple)

/-- A shorter and a longer reading accompany the odd surplus of 501. -/
private theorem reading_origin_witness :
    origin [1000] [3000] 2501 2000 2 .leading .jis = leads ([1000] ++ [3000]) 2000 2 .leading .jis :=
  reading_origin [1000] [3000] 2501 2000 2 .leading .jis

/-- Equal readings have separate allocations even when their values agree. -/
private theorem independent_shares_witness :
    (allocations [2501, 2501] 2000 2 .leading .jis).map List.sum =
      [2501, 2501].map (fun width => width - 2000) :=
  independent_shares [2501, 2501] 2000 2 .leading .jis (by decide)

/-- A fixed terminal unit shares its reserved space with each overhanging reading.
Coordinates refer to the same origin in an unsaturated line. -/
def envelope (body floor : Nat) (ends : List Nat) : Nat :=
  ends.foldl (fun cursor stop => cursor + (stop - cursor)) (max body floor)

/-- The final cursor is the least bound enclosing the body, the reservation and all readings.
A reading that already fits adds no extra space. -/
theorem terminal_extent (body floor : Nat) (ends : List Nat) (bound : Nat) :
    envelope body floor ends ≤ bound ↔
      body ≤ bound ∧ floor ≤ bound ∧ ends.all (fun stop => decide (stop ≤ bound)) = true := by
  induction ends generalizing body with
  | nil => simp [envelope, Nat.max_le]
  | cons stop rest ih =>
    have step : envelope body floor (stop :: rest) = envelope (max body stop) floor rest := by
      simp only [envelope, List.foldl_cons]
      congr 1
      omega
    rw [step, ih]
    simp only [Nat.max_le, List.all_cons, Bool.and_eq_true, decide_eq_true_eq, and_assoc, and_left_comm]

/-- A 5000-unit reading ends beyond a 6000-unit reservation at the centered tab. -/
private theorem terminal_extent_witness :
    envelope 4500 6000 [5250, 6500] ≤ 6500 ↔ 4500 ≤ 6500 ∧ 6000 ≤ 6500 ∧
      [5250, 6500].all (fun stop => decide (stop ≤ 6500)) = true :=
  terminal_extent 4500 6000 [5250, 6500] 6500

/-- Keep an attainable tab displacement and replace a shorter one with exterior clearance.
The third component carries the displacement into the next field. -/
def clearTab (shift gap need : Nat) : Nat × Nat × Nat :=
  let room := gap - shift
  let moved := shift + max room need - gap
  if room < need then (0, need, moved) else (room, 0, moved)

/-- Only the unsatisfied demand crosses the original target.
The observable tab advance and the exterior charge together account for the change. -/
theorem tab_clearance (shift gap need : Nat) :
    (let p := clearTab shift gap need; p.1 + p.2.1 = max (gap - shift) need ∧
      (p.2.1 = 0 ↔ need ≤ gap - shift) ∧ p.2.2 = shift + need - gap ∧
      shift + p.1 + p.2.1 = gap + p.2.2) := by
  by_cases short : gap - shift < need
  · simp [clearTab, short, Nat.max_eq_right (Nat.le_of_lt short)]
    omega
  · simp [clearTab, short, Nat.max_eq_left (Nat.le_of_not_gt short)]
    omega

/-- A 500-unit displacement cannot contain a 1000-unit overhang. -/
private theorem tab_clearance_witness :
    let p := clearTab 0 500 1000; p.1 + p.2.1 = max (500 - 0) 1000 ∧
      (p.2.1 = 0 ↔ 1000 ≤ 500 - 0) ∧ p.2.2 = 0 + 1000 - 500 ∧
      0 + p.1 + p.2.1 = 500 + p.2.2 :=
  tab_clearance 0 500 1000

/-- Measure a later, tab-free run including any spare space assigned to its end. -/
def externalStart (cursor target body reserved : Nat) (alignEnd : Bool) : Nat :=
  let field := body + (reserved - body)
  let offset := if alignEnd then field else field / 2
  cursor + (target - cursor - offset)

/-- End and center targets use the entire reservation unless the natural width is larger.
An unreachable target clamps the field origin at the cursor. -/
theorem external_alignment (cursor target body reserved : Nat) :
    (let width := max body reserved;
     externalStart cursor target body reserved true + width = max target (cursor + width) ∧
     externalStart cursor target body reserved false + width / 2 = max target (cursor + width / 2)) := by
  simp only [externalStart, Bool.false_eq_true, ↓reduceIte]
  constructor <;> omega

/-- One character in three cells occupies the last 3000 units before an end stop. -/
private theorem external_alignment_witness :
    externalStart 1000 7000 1000 3000 true + 3000 = 7000 ∧
    externalStart 1000 7000 1000 3000 false + 1500 = 7000 :=
  external_alignment 1000 7000 1000 3000

/-- A tab consumes the two exterior spaces before a run can lose length.
The repair is the missing length measured from the displaced first body. -/
def initialRepair (lead tailSpace gap : Nat) : Nat :=
  let remaining := gap - (lead + tailSpace)
  gap - (tailSpace + remaining)

/-- Only the unabsorbed displacement of the first body needs a further reservation. -/
theorem initial_floor (lead tailSpace gap : Nat) :
    initialRepair lead tailSpace gap = lead - (lead + tailSpace - gap) ∧
    (initialRepair lead tailSpace gap = 0 ↔ lead = 0 ∨ gap ≤ tailSpace) := by
  dsimp [initialRepair]
  omega

/-- A start stop at 5000 after one body leaves a gap of 4000 before clearance. -/
private theorem initial_floor_witness :
    initialRepair 1000 1000 4000 = 1000 ∧
    (initialRepair 1000 1000 4000 = 0 ↔ 1000 = 0 ∨ 4000 ≤ 1000) :=
  initial_floor 1000 1000 4000

/-- At the head of a tabbed line the actual hull determines the clearance.
Ordinary serial layout distributes the same surplus over two sites. -/
def monoLead (excess : Nat) (rem : Remainder) (tabbed : Bool) : Nat :=
  if tabbed then (Ruby.centerSplit excess).1 else (Ruby.halve rem excess).1

/-- The two choices differ by a leading unit exactly for odd serial leading allocations. -/
theorem mono_odd_unit (excess : Nat) (rem : Remainder) (tabbed : Bool) :
    monoLead excess rem tabbed = excess / 2 + 1 ↔
      tabbed = false ∧ rem = .leading ∧ excess % 2 = 1 := by
  cases rem <;> cases tabbed <;> simp [monoLead, Ruby.centerSplit, Ruby.halve] <;> omega

/-- The 1665-unit reading has a 665-unit surplus over its 1000-unit base. -/
private theorem mono_odd_unit_witness :
    monoLead 665 .leading false = 333 ↔
      false = false ∧ Remainder.leading = .leading ∧ 665 % 2 = 1 :=
  mono_odd_unit 665 .leading false

end Jlreq.Jidori
