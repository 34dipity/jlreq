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

/-- With a representable cell, OCaml can form the entire sum in signed 64-bit arithmetic.
Narrowing once and checking every operation in Rust admit the same inputs. -/
theorem native_products (body count gap : Nat) (b : body ≤ 2147483647)
    (positive : 0 < count) (c : count ≤ 2147483647) (g : gap ≤ 2147483647) :
    span body count gap ≤ 9223372036854775807 ∧
    (checkedSpan body count gap 2147483647 = some (span body count gap) ↔
      span body count gap ≤ 2147483647) := by
  refine ⟨?_, checked_span body count gap 2147483647 positive⟩
  have cells := Nat.mul_le_mul b c
  have spaces := Nat.mul_le_mul g (Nat.le_trans (Nat.sub_le count 1) c)
  exact Nat.le_trans (Nat.add_le_add cells spaces) (by decide)

/-- Even the greatest native count and greatest gap can be checked without a wide overflow. -/
private theorem native_products_witness :
    span 2147483647 2147483647 2147483647 ≤ 9223372036854775807 ∧
    (checkedSpan 2147483647 2147483647 2147483647 2147483647 =
      some (span 2147483647 2147483647 2147483647) ↔
      span 2147483647 2147483647 2147483647 ≤ 2147483647) :=
  native_products 2147483647 2147483647 2147483647 (by decide) (by decide) (by decide) (by decide)

/-- Take the end of an indexed cell and step back by one body. -/
def cellStart (body index gap : Nat) : Nat :=
  span body (index + 1) gap - body

/-- First-cell coordinates in the two directions of Figures 20 and 22. -/
def lineOrigin (vertical : Bool) (em width lines columns leading gutter column line : Nat) :
    Option (Nat × Nat) :=
  if column < columns ∧ line < lines then
    let columnStart := cellStart width column gutter
    if vertical then some (cellStart em (lines - 1 - line) leading, columnStart)
    else some (columnStart, cellStart em line leading)
  else none

/-- The entering edge and the pitch of both axes for every address inside the grid. -/
theorem leading_cell (em width lines columns leading gutter column line : Nat)
    (hc : column < columns) (hl : line < lines) :
    lineOrigin false em width lines columns leading gutter column line =
      some (column * (width + gutter), line * (em + leading)) ∧
    lineOrigin true em width lines columns leading gutter column line = some ((lines - 1 - line) * (em + leading), column * (width + gutter)) := by
  simp [lineOrigin, hc, hl, cellStart, interior_gaps]

/-- No out-of-bounds address aliases the first or last line of a column. -/
theorem outside_grid (vertical : Bool) (em width lines columns leading gutter column line : Nat) :
    lineOrigin vertical em width lines columns leading gutter column line = none ↔
      columns ≤ column ∨ lines ≤ line := by
  cases vertical <;> simp [lineOrigin] <;> omega

/-- A gutter of sixteen points precedes the second column. -/
private theorem leading_cell_witness :
    lineOrigin false 8 24 2 2 4 16 1 0 = some (40, 0) ∧
    lineOrigin true 8 24 2 2 4 16 1 0 = some (12, 40) :=
  leading_cell 8 24 2 2 4 16 1 0 (by decide) (by decide)

/-- Column zero has no third line. -/
private theorem outside_grid_witness :
    lineOrigin true 8 24 2 2 4 16 0 2 = none ↔ 2 ≤ 0 ∨ 2 ≤ 2 :=
  outside_grid true 8 24 2 2 4 16 0 2

/-- The page is one-based and the column within the page is zero-based. -/
def columnAddress (columns ordinal : Nat) : Nat × Nat :=
  (ordinal / columns + 1, ordinal % columns)

/-- Spread index and left-hand flag of a page. -/
def spreadSide (vertical : Bool) (page : Nat) : Nat × Bool :=
  (page / 2, if vertical then decide (page % 2 = 1) else decide (page % 2 = 0))

/-- Reading the page and column reconstructs every document column exactly. -/
theorem column_partition (columns ordinal : Nat) (positive : 0 < columns) :
    0 < (columnAddress columns ordinal).1 ∧ (columnAddress columns ordinal).2 < columns ∧
    columns * ((columnAddress columns ordinal).1 - 1) + (columnAddress columns ordinal).2 =
      ordinal := by
  simp only [columnAddress, Nat.add_sub_cancel]
  exact ⟨Nat.succ_pos _, Nat.mod_lt ordinal positive, Nat.div_add_mod ordinal columns⟩

/-- Recto and verso switch sides and each new spread begins on the verso. -/
theorem paired_sides (vertical : Bool) (index : Nat) :
    spreadSide vertical (2 * index + 1) = (index, vertical) ∧
    spreadSide vertical (2 * index + 2) = (index + 1, !vertical) := by
  cases vertical <;> simp [spreadSide] <;> omega

/-- The second column of page two has ordinal three. -/
private theorem column_partition_witness :
    0 < (columnAddress 2 3).1 ∧ (columnAddress 2 3).2 < 2 ∧
    2 * ((columnAddress 2 3).1 - 1) + (columnAddress 2 3).2 = 3 :=
  column_partition 2 3 (by decide)

/-- Vertical writing starts on the left of the first spread. -/
private theorem paired_sides_witness :
    spreadSide true 1 = (0, true) ∧ spreadSide true 2 = (1, false) :=
  paired_sides true 0

/-- A single vertical column can continue across the gutter at the end of a verso. -/
def headingFits (vertical moveEven : Bool) (columns ordinal lines slot reserved : Nat) : Bool :=
  let remaining := lines - slot
  if reserved != remaining then decide (reserved < remaining)
  else !moveEven && columns == 1 && vertical && ordinal % 2 == 1

/-- Subtract each heading line before halving the remaining space. -/
def headingLeading (room gap first : Nat) : List Nat → Option Nat
  | [] =>
    if first = 0 ∨ room < first then none
    else some ((room - first) - ((room - first + 1) / 2))
  | item :: rest =>
    if first = 0 ∨ room < first + gap then none
    else headingLeading (room - first - gap) gap item rest

/-- The last slot is available to a heading only under the stated exception. -/
theorem heading_boundary (vertical moveEven : Bool) (columns ordinal lines slot reserved : Nat)
    (valid : slot ≤ lines) :
    headingFits vertical moveEven columns ordinal lines slot reserved = true ↔
      slot + reserved < lines ∨ (slot + reserved = lines ∧ vertical = true ∧ columns = 1 ∧
        (ordinal + 1) % 2 = 0 ∧ moveEven = false) := by
  cases vertical <;> cases moveEven <;> by_cases exactFit : reserved = lines - slot <;>
    simp [headingFits, exactFit] <;> omega

/-- The two figures and the alternative leave no ambiguity at an exact fit. -/
theorem heading_figures (index : Nat) :
    headingFits true false 1 (index * 2) 5 2 3 = false ∧
    headingFits true false 1 (index * 2 + 1) 5 2 3 = true ∧
    headingFits true true 1 (index * 2 + 1) 5 2 3 = false ∧
    headingFits true false 1 (index * 2 + 1) 5 3 3 = false := by
  simp [headingFits] <;> omega

/-- A heading group consumes its own measures and exactly its interior gaps. -/
theorem centered_heading (room gap first : Nat) (rest : List Nat) (positive : 0 < first)
    (nonzero : rest.all (fun n => decide (0 < n)) = true)
    (fits : first + rest.sum + rest.length * gap ≤ room) :
    headingLeading room gap first rest = some ((room - (first + rest.sum + rest.length * gap)) / 2) := by
  induction rest generalizing room first with
  | nil =>
    simp at fits
    simp [headingLeading, Nat.ne_of_gt positive, Nat.not_lt_of_le fits]
    omega
  | cons item rest ih =>
    simp only [List.all_cons, Bool.and_eq_true, decide_eq_true_eq] at nonzero
    simp only [List.sum_cons, List.length_cons, Nat.add_mul, Nat.one_mul] at fits ⊢
    rw [headingLeading, ite_eq_right (by omega), ih _ _ nonzero.1 nonzero.2 (by omega)]
    congr 1
    omega

/-- Insufficient space for any part rejects the group. -/
theorem heading_oversize (room gap first : Nat) (rest : List Nat)
    (large : room < first + rest.sum + rest.length * gap) :
    headingLeading room gap first rest = none := by
  induction rest generalizing room first with
  | nil =>
    simp at large
    simp [headingLeading, large]
  | cons item rest ih =>
    simp only [List.sum_cons, List.length_cons, Nat.add_mul, Nat.one_mul] at large
    rw [headingLeading]
    split
    · rfl
    · apply ih
      omega

/-- A three-line heading at the foot of page two. -/
private theorem heading_boundary_witness :
    headingFits true false 1 1 5 2 3 = true ↔
    2 + 3 < 5 ∨ (2 + 3 = 5 ∧ true = true ∧ 1 = 1 ∧ (1 + 1) % 2 = 0 ∧ false = false) :=
  heading_boundary true false 1 1 5 2 3 (by decide)

/-- The first recto and verso. -/
private theorem heading_figures_witness :
    headingFits true false 1 0 5 2 3 = false ∧
    headingFits true false 1 1 5 2 3 = true ∧
    headingFits true true 1 1 5 2 3 = false ∧
    headingFits true false 1 1 5 3 3 = false :=
  heading_figures 0

/-- An odd remainder puts four units before the group and five after. -/
private theorem centered_heading_witness :
    headingLeading 32 4 8 [11] = some 4 :=
  centered_heading 32 4 8 [11] (by decide) (by decide) (by decide)

/-- A one-unit excess rejects the second line. -/
private theorem heading_oversize_witness :
    headingLeading 32 4 8 [21] = none :=
  heading_oversize 32 4 8 [21] (by decide)

/-- Round the first unused column up to the beginning of a page. -/
def alignPage (ordinal columns : Nat) : Nat :=
  (ordinal + columns - 1) / columns

/-- Page indices are zero-based, so recto pages have even indices. -/
def pageStart (first : Nat) (recto : Option Bool) : Nat :=
  match recto with
  | none => first
  | some oddPage =>
    if (oddPage && first % 2 == 1) || (!oddPage && first % 2 == 0) then first + 1 else first

/-- The selected page starts at or after the first unused column and less than one page later. -/
theorem first_unused_page (ordinal columns : Nat) (positive : 0 < columns) :
    ordinal ≤ alignPage ordinal columns * columns ∧
      alignPage ordinal columns * columns < ordinal + columns := by
  have total := Nat.div_add_mod (ordinal + columns - 1) columns
  have rest := Nat.mod_lt (ordinal + columns - 1) positive
  rw [Nat.mul_comm columns _] at total
  unfold alignPage
  omega

/-- A parity constraint skips exactly one page if and only if the first page has the wrong side. -/
theorem first_permitted_side (first : Nat) (recto : Bool) :
    (let page := pageStart first (some recto)
    first ≤ page ∧ page ≤ first + 1 ∧ (page + 1) % 2 = recto.toNat ∧
      (page = first ↔ (first + 1) % 2 = recto.toNat) ∧ pageStart first none = first) := by
  cases recto <;> simp [pageStart] <;> split <;> omega

/-- A second column already in use postpones a page break. -/
private theorem first_unused_page_witness :
    2 ≤ alignPage 2 3 * 3 ∧ alignPage 2 3 * 3 < 2 + 3 :=
  first_unused_page 2 3 (by decide)

/-- The unused verso becomes a blank page before a chapter on page three. -/
private theorem first_permitted_side_witness :
    let page := pageStart 1 (some true)
    1 ≤ page ∧ page ≤ 1 + 1 ∧ (page + 1) % 2 = true.toNat ∧
      (page = 1 ↔ (1 + 1) % 2 = true.toNat) ∧ pageStart 1 none = 1 :=
  first_permitted_side 1 true

/-- Count the fixed prefix and at least one body line before balancing the remaining columns. -/
def closingHeight (total columns reserved : Nat) : Nat :=
  max (alignPage total columns) (reserved + 1)

/-- This is the least height that preserves the fixed prefix and can hold every remaining line. -/
theorem closing_capacity (total columns reserved height : Nat) (positive : 0 < columns) :
    closingHeight total columns reserved ≤ height ↔
    total ≤ height * columns ∧ reserved < height := by
  obtain ⟨enough, tight⟩ := first_unused_page total columns positive
  unfold closingHeight
  have both : max (alignPage total columns) (reserved + 1) ≤ height ↔
      alignPage total columns ≤ height ∧ reserved < height := by omega
  rw [both]
  constructor
  · rintro ⟨fits, keep⟩
    exact ⟨Nat.le_trans enough (Nat.mul_le_mul_right columns fits), keep⟩
  · rintro ⟨fits, keep⟩
    refine ⟨?_, keep⟩
    apply Classical.byContradiction
    intro h
    have step : height + 1 ≤ alignPage total columns := by omega
    have large := Nat.mul_le_mul_right columns step
    rw [Nat.succ_mul] at large
    omega

/-- Division into equal columns maps every item to an in-bounds slot and recovers its index. -/
theorem closing_address (total columns reserved index : Nat) (positive : 0 < columns)
    (valid : index < total) :
    (let size := closingHeight total columns reserved
     index / size < columns ∧ index % size < size ∧
       index / size * size + index % size = index) := by
  let size := closingHeight total columns reserved
  have facts := (closing_capacity total columns reserved size positive).mp (Nat.le_refl _)
  have nonempty : 0 < size := Nat.lt_of_le_of_lt (Nat.zero_le _) facts.2
  have inside := Nat.lt_of_lt_of_le valid facts.1
  rw [Nat.mul_comm] at inside
  have cover := Nat.div_add_mod index size
  rw [Nat.mul_comm] at cover
  exact ⟨(Nat.div_lt_iff_lt_mul nonempty).mpr inside, Nat.mod_lt _ nonempty, cover⟩

/-- Equalize the first two columns and leave the two missing lines at the far right. -/
private theorem closing_capacity_witness :
    closingHeight 7 3 0 ≤ 3 ↔ 7 ≤ 3 * 3 ∧ 0 < 3 :=
  closing_capacity 7 3 0 3 (by decide)

/-- The last line of Figure 199 fits the rightmost column. -/
private theorem closing_address_witness :
    (let size := closingHeight 50 3 0
     49 / size < 3 ∧ 49 % size < size ∧ 49 / size * size + 49 % size = 49) :=
  closing_address 50 3 0 49 (by decide) (by decide)

/-- Split the column measure into whole footnote cells and the left inset. -/
def noteMeasure (available cell : Nat) : Option (Nat × Nat) :=
  if cell = 0 ∨ available < cell then none
  else some (available - available % cell, available % cell)

/-- No larger integral cell count fits the line. -/
theorem whole_footnote_cells (available cell : Nat) (positive : 0 < cell) (fits : cell ≤ available) :
    noteMeasure available cell = some (available / cell * cell, available % cell) ∧
      available / cell * cell + available % cell = available ∧
      available < (available / cell + 1) * cell := by
  have exactSum := Nat.div_add_mod available cell
  have small := Nat.mod_lt available positive
  rw [Nat.mul_comm] at exactSum
  rw [Nat.succ_mul]
  refine ⟨?_, exactSum, by omega⟩
  unfold noteMeasure
  rw [ite_eq_right (by omega)]
  have used : available - available % cell = available / cell * cell := by omega
  rw [used]

/-- A column narrower than a footnote character has no usable measure. -/
theorem no_footnote_cell (available cell : Nat) :
    noteMeasure available cell = none ↔ cell = 0 ∨ available < cell := by
  unfold noteMeasure
  split <;> simp_all

/-- The first worked example leaves five points on the left. -/
private theorem whole_footnote_cells_witness :
    noteMeasure 306 7 = some (301, 5) ∧ 301 + 5 = 306 ∧ 306 < 44 * 7 :=
  whole_footnote_cells 306 7 (by decide) (by decide)

/-- An undersized measure rejects a seven-point footnote. -/
private theorem no_footnote_cell_witness :
    noteMeasure 6 7 = none ↔ 7 = 0 ∨ 6 < 7 :=
  no_footnote_cell 6 7

/-- A half-line gap, with two further units for the separator and its extra clearance. -/
def noteCost (first : Bool) (depth : Nat) : Nat :=
  depth + (depth + 1) / 2 + if first then 2 else 0

/-- Subtract the line, its gap and the separator while checking each intermediate extent. -/
def noteRoom (first : Bool) (free depth : Nat) : Option Nat :=
  let gap := (depth + 1) / 2
  if free < depth then none
  else if free - depth < gap then none
  else if first && free - depth - gap < 2 then none
  else some (free - depth - gap - if first then 2 else 0)

/-- The number of consecutive footnote lines that fit after the body reservation. -/
def notePrefix (first : Bool) (room : Nat) : List Nat → Nat
  | [] => 0
  | d :: ds =>
    match noteRoom first room d with
    | none => 0
    | some rest => notePrefix false rest ds + 1

/-- A separator belongs only to the first line of a nonempty band. -/
def bandCost (first : Bool) : List Nat → Nat
  | [] => 0
  | d :: ds => noteCost first d + bandCost false ds

/-- Each successful subtraction leaves exactly the unoccupied part of the band. -/
theorem note_remainder (first : Bool) (free depth : Nat) :
    noteRoom first free depth =
      (if noteCost first depth ≤ free then some (free - noteCost first depth) else none) := by
  cases first <;> simp [noteCost, noteRoom, Nat.sub_sub] <;>
    repeat' first | rfl | omega | split

/-- Every prefix that fits is admitted, and every admitted prefix fits. -/
theorem maximal_note_prefix (first : Bool) (room n : Nat) (ds : List Nat) (valid : n ≤ ds.length) :
    n ≤ notePrefix first room ds ↔ bandCost first (ds.take n) ≤ room := by
  induction ds generalizing first room n with
  | nil => simp_all [notePrefix, bandCost]
  | cons d ds ih =>
    cases n with
    | zero => simp [bandCost]
    | succ k =>
      simp only [List.length_cons, Nat.succ_le_succ_iff] at valid
      rw [notePrefix, note_remainder]
      simp only [List.take_succ_cons, bandCost]
      by_cases enough : noteCost first d ≤ room
      · rw [ite_eq_left enough]
        change k + 1 ≤ notePrefix false (room - noteCost first d) ds + 1 ↔ _
        have smaller := ih false (room - noteCost first d) k valid
        omega
      · rw [ite_eq_right enough]
        change k + 1 ≤ 0 ↔ _
        omega

/-- No local line can precede a pending line when the column fills during a continuation. -/
theorem carry_first (room : Nat) (pending fresh : List Nat)
    (overflow : room < bandCost true pending) :
    (let n := notePrefix true room (pending ++ fresh)
     n < pending.length ∧ (pending ++ fresh).take n = pending.take n ∧
       (pending ++ fresh).drop n = pending.drop n ++ fresh) := by
  have enough := maximal_note_prefix true room pending.length (pending ++ fresh) (by simp)
  rw [List.take_append_length] at enough
  have short : notePrefix true room (pending ++ fresh) < pending.length := by omega
  exact ⟨short, List.take_append_of_le_length (Nat.le_of_lt short),
    List.drop_append_of_le_length (Nat.le_of_lt short)⟩

/-- A first line consumes the entire eleven-unit band. -/
private theorem note_remainder_witness :
    noteRoom true 11 6 = (if noteCost true 6 ≤ 11 then some (11 - noteCost true 6) else none) :=
  note_remainder true 11 6

/-- Three lines fit in the first column of the split-note example. -/
private theorem maximal_note_prefix_witness :
    3 ≤ notePrefix true 32 [6,6,6,6] ↔ bandCost true ([6,6,6,6].take 3) ≤ 32 :=
  maximal_note_prefix true 32 3 [6,6,6,6] (by decide)

/-- The fourth pending line waits ahead of a new mark. -/
private theorem carry_first_witness :
    (let n := notePrefix true 32 ([6,6,6,6] ++ [5])
     n < [6,6,6,6].length ∧ ([6,6,6,6] ++ [5]).take n = [6,6,6,6].take n ∧
       ([6,6,6,6] ++ [5]).drop n = [6,6,6,6].drop n ++ [5]) :=
  carry_first 32 [6,6,6,6] [5] (by decide)

/-- Checked product with the smallest native upper bound across the engines. -/
def weightedProduct (extent weight : Nat) : Option Nat :=
  if extent * weight ≤ 4611686018427387903 then some (extent * weight) else none

/-- Whether an illustration remains on the original page, including the case of an exact fit. -/
def keepsIllustration (depth room inside outside : Nat) : Bool :=
  if depth ≤ room then true
  else decide (room * outside ≥ (depth - room) * inside)

/-- The relative test counts the portion beyond the edge once, even at equality. -/
theorem illustration_ratio (a b inside outside : Nat) :
    keepsIllustration (a + b) a inside outside = true ↔ b * inside ≤ a * outside := by
  cases b with
  | zero => simp [keepsIllustration]
  | succ n =>
    have larger : ¬ a + (n + 1) ≤ a := by omega
    simp [keepsIllustration, larger]

/-- At the default threshold the first length below twice the excess already defers the figure. -/
theorem illustration_boundary (n : Nat) (positive : 0 < n) :
    keepsIllustration (3 * n) (2 * n) 2 1 = true ∧
    keepsIllustration (3 * n) (2 * n - 1) 2 1 = false ∧
    keepsIllustration (3 * n + 1) (2 * n) 2 1 = false := by
  simp [keepsIllustration] <;> omega

/-- The products fit both signed 64-bit integers and OCaml's signed 63-bit integers. -/
theorem weighted_products (extent weight : Nat) (he : extent ≤ 2147483647) (hw : weight ≤ 2147483647) :
    weightedProduct extent weight = some (extent * weight) := by
  have bound := Nat.mul_le_mul he hw
  unfold weightedProduct
  exact ite_eq_left (Nat.le_trans bound (by decide))

/-- The illustration has forty-four units inside and twenty-two outside. -/
private theorem illustration_ratio_witness :
    keepsIllustration (44 + 22) 44 2 1 = true ↔ 22 * 2 ≤ 44 * 1 :=
  illustration_ratio 44 22 2 1

/-- At a fixed depth, the last unit of available room changes the outcome. -/
private theorem illustration_boundary_witness :
    keepsIllustration (3 * 22) (2 * 22) 2 1 = true ∧
    keepsIllustration (3 * 22) (2 * 22 - 1) 2 1 = false ∧
    keepsIllustration (3 * 22 + 1) (2 * 22) 2 1 = false :=
  illustration_boundary 22 (by decide)

/-- The largest pair of factors still fits the narrowest native product. -/
private theorem weighted_products_witness :
    weightedProduct 2147483647 2147483647 = some (2147483647 * 2147483647) :=
  weighted_products 2147483647 2147483647 (by decide) (by decide)

/-- Minimum number of complete grid lines required by an illustration. -/
def coveringLines (depth em gap : Nat) : Nat :=
  (depth + gap - 1) / (em + gap) + 1

/-- An integral reservation fits exactly the bands no deeper than its physical extent. -/
theorem covers_exactly (depth em gap n : Nat) (positive : 0 < depth) (cell : 0 < em) :
    coveringLines depth em gap ≤ n ↔ depth ≤ span em n gap := by
  cases n with
  | zero =>
    simp [coveringLines, span, Nat.ne_of_gt positive]
  | succ k =>
    rw [interior_gaps]
    change (depth + gap - 1) / (em + gap) < k + 1 ↔ _
    rw [Nat.div_lt_iff_lt_mul (by omega), Nat.succ_mul]
    omega

/-- A bottom reservation moves the reference line precisely when the available suffix is too short. -/
theorem displaced_reference (depth em gap capacity anchor : Nat)
    (positive : 0 < depth) (cell : 0 < em) (valid : anchor < capacity) :
    capacity - coveringLines depth em gap ≤ anchor ↔
      span em (capacity - (anchor + 1)) gap < depth := by
  have room := covers_exactly depth em gap (capacity - (anchor + 1)) positive cell
  omega

/-- Four lines cover the forty-four available units exactly. -/
private theorem covers_exactly_witness :
    coveringLines 44 8 4 ≤ 4 ↔ 44 ≤ span 8 4 4 :=
  covers_exactly 44 8 4 4 (by decide) (by decide)

/-- The sixth line moves when the sixty-six-unit illustration stays at the foot. -/
private theorem displaced_reference_witness :
    10 - coveringLines 66 8 4 ≤ 5 ↔ span 8 (10 - (5 + 1)) 4 < 66 :=
  displaced_reference 66 8 4 10 5 (by decide) (by decide) (by decide)

/-- Whether a fragment displays the original header rows. -/
def tableHeader (present first every vertical : Bool) (page : Nat) : Bool :=
  present && (first || every || !vertical || decide (page % 2 = 0))

/-- The longest prefix of the remaining data rows that fits. -/
def dataPrefix (room : Nat) : List Nat → Nat
  | [] => 0
  | row :: rest =>
    if row > room then 0 else dataPrefix (room - row) rest + 1

/-- Reserve complete caption and header groups before fitting data. -/
def tableCount (room : Nat) (caption header rows : List Nat) : Nat :=
  if caption.sum > room then 0
  else if header.sum > room - caption.sum then 0
  else dataPrefix (room - caption.sum - header.sum) rows

/-- The default omission is confined to odd vertical continuation pages. -/
theorem table_omission (present first every vertical : Bool) (page : Nat) :
    tableHeader present first every vertical page = false ↔
      present = false ∨ (first = false ∧ every = false ∧ vertical = true ∧ page % 2 = 1) := by
  cases present <;> cases first <;> cases every <;> cases vertical <;>
    simp [tableHeader] <;> omega

/-- The page numbers in Figure 300 determine the two visible headers. -/
theorem table_spreads (spread : Nat) :
    tableHeader true false false true (2 * spread) = true ∧
    tableHeader true false false true (2 * spread + 1) = false ∧
    tableHeader true true false true (2 * spread + 1) = true := by
  simp [tableHeader] <;> omega

/-- The prefix ends exactly where the next measured row would exceed the available space. -/
theorem data_prefix (room n : Nat) (rows : List Nat) (valid : n ≤ rows.length) :
    n ≤ dataPrefix room rows ↔ (rows.take n).sum ≤ room := by
  induction rows generalizing room n with
  | nil => simp_all [dataPrefix]
  | cons d ds ih =>
    cases n with
    | zero => simp
    | succ k =>
      simp only [List.length_cons, Nat.succ_le_succ_iff] at valid
      have smaller := ih (room - d) k valid
      rw [dataPrefix, List.take_succ_cons, List.sum_cons]
      split <;> omega

/-- A nonempty piece includes both intact groups and the full requested prefix. -/
theorem table_group (room n : Nat) (caption header rows : List Nat) (positive : 0 < n)
    (valid : n ≤ rows.length) :
    n ≤ tableCount room caption header rows ↔ caption.sum + header.sum + (rows.take n).sum ≤ room := by
  have fits := data_prefix (room - caption.sum - header.sum) n rows valid
  unfold tableCount
  split
  · omega
  · split <;> omega

/-- Page thirteen follows the first page of the example. -/
private theorem table_omission_witness :
    tableHeader true false false true 13 = false ↔
      true = false ∨ (false = false ∧ false = false ∧ true = true ∧ 13 % 2 = 1) :=
  table_omission true false false true 13

/-- Pages fourteen and fifteen form the second spread. -/
private theorem table_spreads_witness :
    tableHeader true false false true (2 * 7) = true ∧
    tableHeader true false false true (2 * 7 + 1) = false ∧
    tableHeader true true false true (2 * 7 + 1) = true :=
  table_spreads 7

/-- Four data rows fit on page thirteen. -/
private theorem data_prefix_witness :
    4 ≤ dataPrefix 32 [8,8,8,8,8] ↔ ([8,8,8,8,8].take 4).sum ≤ 32 :=
  data_prefix 32 4 [8,8,8,8,8] (by decide)

/-- The caption and header leave room for two rows on page twelve. -/
private theorem table_group_witness :
    2 ≤ tableCount 32 [4,4] [4,4] [8,8,8] ↔
      [4,4].sum + [4,4].sum + ([8,8,8].take 2).sum ≤ 32 :=
  table_group 32 2 [4,4] [4,4] [8,8,8] (by decide) (by decide)

/-- Lower edge before the gap that separates the body from its notes. -/
def bodyLimit (free gap : Nat) (notes : Bool) : Int :=
  if notes then (free : Int) - gap else free

/-- Admit a note only after the existing body and its separator have space. -/
def admitNote (first : Bool) (free used gap depth : Nat) : Option Nat :=
  match noteRoom first free depth with
  | none => none
  | some rest =>
    if (used : Int) ≤ bodyLimit rest gap (decide (used > 0)) then some rest else none

/-- The body needs one boundary gap exactly when it shares a column with notes. -/
theorem note_clearance (first : Bool) (free used gap depth : Nat) :
    admitNote first free used gap depth =
      (if used + (if used = 0 then 0 else gap) + noteCost first depth ≤ free
       then some (free - noteCost first depth) else none) := by
  unfold admitNote
  rw [note_remainder]
  by_cases enough : noteCost first depth ≤ free
  · simp only [enough, ite_true]
    by_cases empty : used = 0
    · subst used
      simp [bodyLimit, enough]
    · have pos : used > 0 := by omega
      simp only [bodyLimit, pos, decide_true, empty, ite_false, ite_true]
      split <;> split <;> first | rfl | omega
  · have impossible : ¬ used + (if used = 0 then 0 else gap) + noteCost first depth ≤ free := by
      omega
    simp only [enough, impossible, ite_false]

/-- A table prefix leaves the requested gap above the reserved lower band. -/
theorem table_clearance (free gap start n : Nat) (caption header rows : List Nat)
    (before : start + gap ≤ free) (positive : 0 < n) (valid : n ≤ rows.length) :
    n ≤ tableCount (free - gap - start) caption header rows ↔
      (start : Int) + caption.sum + header.sum + (rows.take n).sum ≤ bodyLimit free gap true := by
  rw [table_group _ _ _ _ _ positive valid]
  simp [bodyLimit]
  omega

/-- The last fitting note leaves a four-unit line gap above its rule. -/
private theorem note_clearance_witness :
    admitNote true 68 32 4 20 =
      (if 32 + (if 32 = 0 then 0 else 4) + noteCost true 20 ≤ 68
       then some (68 - noteCost true 20) else none) :=
  note_clearance true 68 32 4 20

/-- The shared column leaves seventeen units for a header and a single data row. -/
private theorem table_clearance_witness :
    1 ≤ tableCount (57 - 4 - 36) [] [4] [12,12,12] ↔
      (36 : Int) + ([] : List Nat).sum + [4].sum + ([12,12,12].take 1).sum ≤ bodyLimit 57 4 true :=
  table_clearance 57 4 36 1 [] [4] [12,12,12] (by decide) (by decide) (by decide)

/-- Prior body line origins in reverse order stop at the preceding fixed object. -/
def movableOrigin (edge depth : Nat) (origins : List Nat) : Option Nat :=
  origins.find? (fun start => decide (start + depth ≤ edge))

/-- The chosen suffix fits and every shorter suffix leaves too little room. -/
theorem first_movable (edge depth start : Nat) (origins : List Nat) :
    movableOrigin edge depth origins = some start ↔
      start + depth ≤ edge ∧ ∃ recent prior, origins = recent ++ start :: prior ∧
        recent.all (fun p => decide (edge < p + depth)) = true := by
  simp [movableOrigin, List.find?_eq_some_iff_append, Nat.not_le]

/-- No displacement can keep a figure above the protected band if all suffixes fail. -/
theorem fixed_band (edge depth : Nat) (origins : List Nat) :
    movableOrigin edge depth origins = none ↔
      origins.all (fun p => decide (edge < p + depth)) = true := by
  simp [movableOrigin, Nat.not_le]

/-- A figure of depth 66 ends at 116 and displaces the lines at 60 and 48. -/
private theorem first_movable_witness :
    movableOrigin 116 66 [60,48,36,24] = some 48 ↔
      48 + 66 ≤ 116 ∧ ∃ recent prior, [60,48,36,24] = recent ++ 48 :: prior ∧
        recent.all (fun p => decide (116 < p + 66)) = true :=
  first_movable 116 66 48 [60,48,36,24]

/-- A reference to a footnote at 48 blocks further displacement. -/
private theorem fixed_band_witness :
    movableOrigin 116 66 [60] = none ↔
      [60].all (fun p => decide (116 < p + 66)) = true :=
  fixed_band 116 66 [60]

/-- Fit whole characters after subtracting the figure and its smallest gap. -/
def wrapMeasure (width figure gap cell least : Nat) : Option (Nat × Nat) :=
  let room := width - figure - gap
  let text := room - room % cell
  if cell = 0 ∨ least = 0 ∨ text < least * cell ∨ 4 * text ≤ width then none
  else some (text, width - figure - text)

/-- The text stops on a cell boundary and the actual gap cannot hold another cell. -/
theorem wrap_clearance (width figure gap cell least text space : Nat)
    (fits : wrapMeasure width figure gap cell least = some (text, space)) :
    text = (width - figure - gap) / cell * cell ∧ least * cell ≤ text ∧
      width < 4 * text ∧ text + space + figure = width ∧ gap ≤ space ∧ space < gap + cell := by
  unfold wrapMeasure at fits
  dsimp only at fits
  split at fits
  · contradiction
  · rename_i accept
    simp only [Option.some.injEq, Prod.mk.injEq] at fits
    have positive : 0 < cell := by omega
    have lower : 0 < least * cell := Nat.mul_pos (by omega) positive
    have exactSum := Nat.div_add_mod (width - figure - gap) cell
    have short := Nat.mod_lt (width - figure - gap) positive
    rw [Nat.mul_comm] at exactSum
    omega

/-- An eligible strip includes exactly nine cells when the quarter rule permits them. -/
theorem nine_cell_strip (figure : Nat) :
    wrapMeasure 288 figure 9 9 9 = some (81, 207 - figure) ↔ 190 ≤ figure ∧ figure ≤ 198 := by
  unfold wrapMeasure
  dsimp only
  split <;> simp <;> omega

/-- The last usable nine-cell strip has no excess spacing. -/
private theorem wrap_clearance_witness :
    81 = (288 - 198 - 9) / 9 * 9 ∧ 9 * 9 ≤ 81 ∧ 288 < 4 * 81 ∧
      81 + 9 + 198 = 288 ∧ 9 ≤ 9 ∧ 9 < 9 + 9 :=
  wrap_clearance 288 198 9 9 9 81 9 (by decide)

/-- The first usable nine-cell strip has a seventeen-point gap. -/
private theorem nine_cell_strip_witness :
    wrapMeasure 288 190 9 9 9 = some (81, 207 - 190) ↔ 190 ≤ 190 ∧ 190 ≤ 198 :=
  nine_cell_strip 190

/-- Select references in a half-open source interval. -/
def releases (first after anchor : Nat) : Bool :=
  decide (¬ anchor < first ∧ anchor < after)

/-- Splitting at any seam releases every in-range illustration exactly once. -/
theorem unique_release (first cut after anchor : Nat)
    (left : first ≤ cut) (right : cut ≤ after) :
    (releases first cut anchor || releases cut after anchor) = releases first after anchor ∧
      ¬ (releases first cut anchor = true ∧ releases cut after anchor = true) := by
  unfold releases
  constructor
  · apply Bool.eq_iff_iff.mpr
    simp only [Bool.or_eq_true, decide_eq_true_eq]
    omega
  · simp only [decide_eq_true_eq]
    omega

/-- Intersect reserved grid slots with all cells occupied by the current line. -/
def overlapsBand (first after used stop : Nat) : Bool :=
  decide (first < stop ∧ used < after)

/-- The line can touch either edge without sharing a slot. -/
theorem exclusive_edges (first after used stop : Nat) :
    overlapsBand first after used stop = false ↔ stop ≤ first ∨ after ≤ used := by
  simp only [overlapsBand, decide_eq_false_iff_not]
  omega

/-- A reference at the cut belongs to the second line. -/
private theorem unique_release_witness :
    (releases 0 12 12 || releases 12 18 12) = releases 0 18 12 ∧
      ¬ (releases 0 12 12 = true ∧ releases 12 18 12 = true) :=
  unique_release 0 12 18 12 (by decide) (by decide)

/-- The fourth cell starts exactly where the illustration ends. -/
private theorem exclusive_edges_witness :
    overlapsBand 1 3 3 4 = false ↔ 4 ≤ 1 ∨ 3 ≤ 3 :=
  exclusive_edges 1 3 3 4

/-- Compare paragraph ordinals before comparing offsets in the same source. -/
def atReference (paragraph first after source byte : Nat) : Bool :=
  decide (¬ (source < paragraph ∨ (source = paragraph ∧ byte < first)) ∧
    (source < paragraph ∨ (source = paragraph ∧ byte < after)))

/-- A line can release references in its own paragraph only. -/
theorem block_release (paragraph first after source byte : Nat) :
    atReference paragraph first after source byte =
      (decide (source = paragraph) && releases first after byte) := by
  apply Bool.eq_iff_iff.mpr
  simp only [atReference, releases, Bool.and_eq_true, decide_eq_true_eq]
  omega

/-- A byte offset shared by adjacent paragraphs retains its source identity. -/
private theorem block_release_witness :
    atReference 1 0 6 0 0 = (decide (0 = (1 : Nat)) && releases 0 6 0) :=
  block_release 1 0 6 0 0

/-- Express a point in the same coordinate system as the first cell on the page. -/
def onPage (vertical : Bool) (em : Int) (slot origin point : Int × Int) : Int × Int :=
  if vertical then (point.1 + (slot.1 + em - origin.1), point.2 + slot.2)
  else (point.1 + slot.1, point.2 + (slot.2 - origin.2))

/-- A vertical line starts on the right edge and a horizontal line starts at the top. -/
theorem reading_edge (vertical : Bool) (em : Int) (slot origin : Int × Int) :
    onPage vertical em slot origin origin =
      if vertical then (slot.1 + em, origin.2 + slot.2) else (origin.1 + slot.1, slot.2) := by
  cases vertical <;> simp [onPage] <;> omega

/-- The displacement of any two cells survives a change of page. -/
theorem relative_cells (vertical : Bool) (em : Int) (slot origin a b : Int × Int) :
    (onPage vertical em slot origin a).1 - (onPage vertical em slot origin b).1 = a.1 - b.1 ∧
    (onPage vertical em slot origin a).2 - (onPage vertical em slot origin b).2 = a.2 - b.2 := by
  cases vertical <;> simp [onPage] <;> omega

/-- The first vertical cell occupies the last sixteen units along the horizontal axis. -/
private theorem reading_edge_witness :
    onPage true 16 (20, 40) (0, 0) (0, 0) =
      if true then (20 + 16, 0 + 40) else (0 + 20, 40) :=
  reading_edge true 16 (20, 40) (0, 0)

/-- The first cell in a later horizontal column preserves its distance from the next one. -/
private theorem relative_cells_witness :
    (onPage false 16 (40, 0) (0, 32) (16, 32)).1 - (onPage false 16 (40, 0) (0, 32) (0, 32)).1 =
      16 - 0 ∧
    (onPage false 16 (40, 0) (0, 32) (16, 32)).2 - (onPage false 16 (40, 0) (0, 32) (0, 32)).2 =
      32 - 32 :=
  relative_cells false 16 (40, 0) (0, 32) (16, 32) (0, 32)

/-- Every prefix of a fitting heading fits the same reservation. -/
theorem heading_prefix (room gap first : Nat) (front suffix : List Nat)
    (positive : 0 < first) (nonzero : front.all (fun n => decide (0 < n)) = true)
    (fits : (headingLeading room gap first (front ++ suffix)).isSome = true) :
    headingLeading room gap first front =
      some ((room - (first + front.sum + front.length * gap)) / 2) := by
  apply centered_heading _ _ _ _ positive nonzero
  apply Nat.le_of_not_gt
  intro short
  have large : room < first + (front ++ suffix).sum + (front ++ suffix).length * gap := by
    rw [List.sum_append, List.length_append, Nat.add_mul]
    omega
  rw [heading_oversize room gap first (front ++ suffix) large] at fits
  contradiction

/-- The first two rows can move as a group when a third row completes the heading. -/
private theorem heading_prefix_witness :
    headingLeading 32 4 8 [8] = some 6 :=
  heading_prefix 32 4 8 [8] [8] (by decide) (by decide) (by decide)

/-- Number of footnote rows accepted while a candidate body prefix stays in the column. -/
def reserveNotes (first : Bool) (free used gap : Nat) : List Nat → Nat
  | [] => 0
  | d :: ds =>
    match admitNote first free used gap d with
    | none => 0
    | some rest => reserveNotes false rest used gap ds + 1

/-- Reserving from the bottom admits exactly the rows left by the top reservation. -/
theorem reserved_note_prefix (first : Bool) (free used gap : Nat) (ds : List Nat)
    (positive : ds.all (fun d => decide (0 < d)) = true) :
    reserveNotes first free used gap ds =
      notePrefix first (free - (used + if used = 0 then 0 else gap)) ds := by
  induction ds generalizing free first with
  | nil => rfl
  | cons d ds ih =>
    rw [reserveNotes, note_clearance, notePrefix, note_remainder]
    simp only [List.all_cons, Bool.and_eq_true, decide_eq_true_eq] at positive
    have cost : 0 < noteCost first d := by
      unfold noteCost
      omega
    by_cases enough : used + (if used = 0 then 0 else gap) + noteCost first d ≤ free
    · rw [ite_eq_left enough, ite_eq_left (by omega)]
      have smaller := ih false (free - noteCost first d) positive.2
      rw [show free - (used + if used = 0 then 0 else gap) - noteCost first d =
        free - noteCost first d - (used + if used = 0 then 0 else gap) from by omega]
      exact congrArg (· + 1) smaller
    · have small : free < used + (if used = 0 then 0 else gap) + noteCost first d := by omega
      rw [ite_eq_right enough, ite_eq_right (by omega)]

/-- Three note lines leave a single unit above their separator. -/
private theorem reserved_note_prefix_witness :
    reserveNotes true 4000 1000 0 [666,666,666,666] =
      notePrefix true (4000 - (1000 + if 1000 = 0 then 0 else 0)) [666,666,666,666] :=
  reserved_note_prefix true 4000 1000 0 [666,666,666,666] (by decide)

/-- Index original byte offsets and physical line numbers without renumbering placed lines. -/
def bySource (rows : List (Nat × Nat)) : List (Nat × Nat) :=
  rows.mergeSort (fun a b => decide (a.1 ≤ b.1))

/-- Placing a note before or after its mark cannot drop or duplicate an indexed line. -/
theorem source_order (rows : List (Nat × Nat)) :
    (bySource rows).Perm rows ∧ (bySource rows).Pairwise (fun a b => a.1 ≤ b.1) := by
  refine ⟨List.mergeSort_perm _ _, ?_⟩
  have ordered := List.pairwise_mergeSort
    (le := fun (a b : Nat × Nat) => decide (a.1 ≤ b.1))
    (by
      intro a b c
      simp only [decide_eq_true_eq]
      exact Nat.le_trans)
    (by
      intro a b
      simp only [Bool.or_eq_true, decide_eq_true_eq]
      exact Nat.le_total _ _)
    rows
  simpa only [bySource, decide_eq_true_eq] using ordered

/-- The second body row separates two fragments of a note at the start of the source. -/
private theorem source_order_witness :
    (bySource [(13,0),(0,1),(3,2),(6,3),(17,4),(9,5)]).Perm
      [(13,0),(0,1),(3,2),(6,3),(17,4),(9,5)] ∧
    (bySource [(13,0),(0,1),(3,2),(6,3),(17,4),(9,5)]).Pairwise (fun a b => a.1 ≤ b.1) :=
  source_order [(13,0),(0,1),(3,2),(6,3),(17,4),(9,5)]

/-- Destination data index of a table fragment, or no step if even one row cannot fit. -/
def afterTable (start room : Nat) (caption header rows : List Nat) : Option Nat :=
  let count := tableCount room caption header rows
  if count = 0 then none else some (start + count)

/-- No prefix can include a row that was not offered. -/
private theorem data_bound (rows : List Nat) (room : Nat) :
    dataPrefix room rows ≤ rows.length := by
  induction rows generalizing room with
  | nil => simp [dataPrefix]
  | cons row rows ih =>
    rw [dataPrefix, List.length_cons]
    have tail := ih (room - row)
    split <;> omega

/-- A successful split strictly reduces the number of remaining data rows. -/
theorem table_progress (start room stop : Nat) (caption header rows : List Nat)
    (placed : afterTable start room caption header rows = some stop) :
    start < stop ∧ stop ≤ start + rows.length ∧
    caption.sum + header.sum + (rows.take (stop - start)).sum ≤ room ∧
    (rows.drop (stop - start)).length < rows.length := by
  have bound : tableCount room caption header rows ≤ rows.length := by
    have h := data_bound rows (room - caption.sum - header.sum)
    unfold tableCount
    split <;> first | omega | split <;> omega
  simp only [afterTable] at placed
  split at placed
  · contradiction
  · simp only [Option.some.injEq] at placed
    have enough : 0 < stop - start := by omega
    have valid : stop - start ≤ rows.length := by omega
    refine ⟨by omega, by omega, ?_, ?_⟩
    · exact (table_group room (stop - start) caption header rows enough valid).mp (by omega)
    · rw [List.length_drop]
      omega

/-- A caption and header both fit with just one data row under an exact reservation. -/
private theorem table_progress_witness :
    0 < 1 ∧ 1 ≤ 0 + [800,800,800,800].length ∧
    [200].sum + [200].sum + ([800,800,800,800].take (1 - 0)).sum ≤ 1200 ∧
    ([800,800,800,800].drop (1 - 0)).length < [800,800,800,800].length :=
  table_progress 0 1200 1 [200] [200] [800,800,800,800] (by decide)

/-- Scale a signed offset with truncation toward zero and retain the appropriate edge on overflow. -/
def scaledMetric (value width depth : Int) : Int :=
  let q := (value * width).tdiv depth
  if -2147483648 ≤ q ∧ q ≤ 2147483647 then q
  else if q < 0 then -2147483648 else 2147483647

/-- A successful conversion returns the exact quotient.
A failed conversion reports the nearer edge of the signed fixed-point range. -/
theorem scaled_metric (value width depth : Int) :
    scaledMetric value width depth =
      min 2147483647 (max (-2147483648) ((value * width).tdiv depth)) := by
  unfold scaledMetric
  dsimp only
  split
  · omega
  · split <;> omega

/-- Doubling the most negative offset must preserve its direction. -/
private theorem scaled_metric_witness :
    scaledMetric (-2147483648) 2 1 =
      min 2147483647 (max (-2147483648) (((-2147483648 : Int) * 2).tdiv 1)) :=
  scaled_metric (-2147483648) 2 1

/-- Balancing by line count is sound for single-cell lines, including small type. -/
theorem single_cell (depth em gap : Nat) (pos : 0 < depth) (cell : 0 < em) :
    coveringLines depth em gap = 1 ↔ depth ≤ em := by
  have fits := covers_exactly depth em gap 1 pos cell
  simp [span] at fits
  have atLeast : 0 < coveringLines depth em gap := by
    exact Nat.succ_pos _
  omega

/-- A tall line takes the first whole number of steps that clears the specified gap. -/
theorem measured_clearance (depth em gap slots : Nat) (pos : 0 < depth) (cell : 0 < em) :
    coveringLines depth em gap ≤ slots ↔ depth + gap ≤ slots * (em + gap) := by
  rw [covers_exactly depth em gap slots pos cell]
  cases slots with
  | zero => simp [span]; omega
  | succ k =>
    simp only [span, Nat.succ_sub_one, Nat.mul_succ, Nat.succ_mul, Nat.mul_add]
    rw [Nat.mul_comm k em, Nat.mul_comm k gap]
    omega

/-- A smaller measured line can still use a single grid cell. -/
private theorem single_cell_witness :
    coveringLines 6 8 4 = 1 ↔ 6 ≤ 8 :=
  single_cell 6 8 4 (by decide) (by decide)

/-- A depth of sixteen and a gap of four consume two twelve-unit steps. -/
private theorem measured_clearance_witness :
    coveringLines 16 8 4 ≤ 2 ↔ 16 + 4 ≤ 2 * (8 + 4) :=
  measured_clearance 16 8 4 2 (by decide) (by decide)

/-- The first body line remains below the fixed heading in the same column. -/
theorem closing_prefix (fixed body columns : Nat) (positive : 0 < columns) :
    (let height := closingHeight (fixed + body) columns fixed
     fixed / height = 0 ∧ fixed % height = fixed) := by
  let height := closingHeight (fixed + body) columns fixed
  have available := (closing_capacity (fixed + body) columns fixed height positive).mp (Nat.le_refl _)
  exact ⟨Nat.div_eq_of_lt available.2, Nat.mod_eq_of_lt available.2⟩

/-- The two reserved slots precede a two-line body in the first balanced column. -/
private theorem closing_prefix_witness :
    (let height := closingHeight (2 + 5) 2 2
     2 / height = 0 ∧ 2 % height = 2) :=
  closing_prefix 2 5 2 (by decide)

/-- Each reference engine charges one trailing gap while it explores the lines of a heading. -/
private theorem heading_sum (gap initial : Nat) (rest : List Nat) :
    rest.foldl (fun used depth => used + depth + gap) initial =
      initial + rest.sum + rest.length * gap := by
  induction rest generalizing initial with
  | nil => simp
  | cons head tail ih =>
    rw [List.foldl_cons, ih, List.sum_cons, List.length_cons, Nat.succ_mul]
    omega

/-- The incremental charge fits exactly when the complete heading has a centered position. -/
theorem heading_charge (room gap first : Nat) (rest : List Nat)
    (positive : 0 < first) (nonzero : rest.all (fun n => decide (0 < n)) = true) :
    (first :: rest).foldl (fun used depth => used + depth + gap) 0 ≤ room + gap ↔
      (headingLeading room gap first rest).isSome = true := by
  rw [heading_sum, List.sum_cons, List.length_cons, Nat.succ_mul]
  by_cases fits : first + rest.sum + rest.length * gap ≤ room
  · rw [centered_heading room gap first rest positive nonzero fits]
    simp only [Option.isSome_some, iff_true]
    omega
  · rw [heading_oversize room gap first rest (by omega)]
    simp only [Option.isSome_none, Bool.false_eq_true, iff_false]
    omega

/-- Two eight-unit lines and two gaps fill a two-slot charge, with one gap inside the title. -/
private theorem heading_charge_witness :
    [8, 8].foldl (fun used depth => used + depth + 4) 0 ≤ 20 + 4 ↔
      (headingLeading 20 4 8 [8]).isSome = true :=
  heading_charge 20 4 8 [8] (by decide) (by decide)

/-- Sequential filling uses the full column, and horizontal balancing uses the smallest permitted height. -/
theorem closing_grid (vertical : Bool) (total columns reserved index capacity : Nat)
    (positive : 0 < columns) (valid : index < total)
    (fits : total ≤ capacity * columns) (free : reserved < capacity) :
    (let height := if vertical then capacity else closingHeight total columns reserved
     index / height < columns ∧ index % height < capacity ∧
       index / height * height + index % height = index ∧
       (if vertical || decide (index < reserved) then
         index / height = index / capacity ∧ index % height = index % capacity
        else height = closingHeight total columns reserved)) := by
  have allowance := (closing_capacity total columns reserved capacity positive).mpr ⟨fits,free⟩
  have room := ((closing_capacity total columns reserved _ positive).mp (Nat.le_refl _)).2
  cases vertical
  · dsimp
    obtain ⟨inside, row, cover⟩ := closing_address total columns reserved index positive valid
    refine ⟨inside, Nat.lt_of_lt_of_le row allowance, cover, ?_⟩
    by_cases early : index < reserved
    · simp [early, Nat.div_eq_of_lt (Nat.lt_trans early room), Nat.div_eq_of_lt (Nat.lt_trans early free),
            Nat.mod_eq_of_lt (Nat.lt_trans early room), Nat.mod_eq_of_lt (Nat.lt_trans early free)]
    · simp [early]
  · have nonempty := Nat.lt_of_le_of_lt (Nat.zero_le _) free
    have inside := Nat.lt_of_lt_of_le valid fits
    rw [Nat.mul_comm] at inside
    have cover := Nat.div_add_mod index capacity
    rw [Nat.mul_comm] at cover
    exact ⟨(Nat.div_lt_iff_lt_mul nonempty).mpr inside, Nat.mod_lt _ nonempty, cover, by simp⟩

/-- The fourth row stays in the opening column when a vertical page holds five rows. -/
private theorem closing_grid_witness :
    (let height := if true then 4 else closingHeight 5 2 0
     3 / height < 2 ∧ 3 % height < 4 ∧ 3 / height * height + 3 % height = 3 ∧
       (if true || decide (3 < (0 : Nat)) then
         3 / height = 3 / 4 ∧ 3 % height = 3 % 4
        else height = closingHeight 5 2 0)) :=
  closing_grid true 5 2 0 3 4 (by decide) (by decide) (by decide) (by decide)

/-- Either kind of content may determine the last occupied row before the notes. -/
theorem picture_note_prefix (first : Bool) (free body picture gap n : Nat) (ds : List Nat)
    (positive : ds.all (fun d => decide (0 < d)) = true)
    (valid : n ≤ ds.length) (bodyLine : 0 < body) (space : max body picture + gap ≤ free) :
    n ≤ reserveNotes first free (max body picture) gap ds ↔
      n ≤ reserveNotes first free body gap ds ∧
      picture + gap + bandCost first (ds.take n) ≤ free := by
  have bodyNZ : body ≠ 0 := by omega
  have occupied : max body picture ≠ 0 := by omega
  rw [reserved_note_prefix _ _ _ _ _ positive, reserved_note_prefix _ _ _ _ _ positive,
      maximal_note_prefix _ _ _ _ valid, maximal_note_prefix _ _ _ _ valid]
  simp only [bodyNZ, occupied, ↓reduceIte]
  omega

/-- Two note lines fit exactly below a picture occupying two basic grid slots. -/
private theorem picture_note_prefix_witness :
    2 ≤ reserveNotes true 44 (max 8 20) 4 [6,6,6] ↔
      2 ≤ reserveNotes true 44 8 4 [6,6,6] ∧
      20 + 4 + bandCost true ([6,6,6].take 2) ≤ 44 :=
  picture_note_prefix true 44 8 20 4 2 [6,6,6] (by decide) (by decide) (by decide) (by decide)

/-- Two adjacent fragments and the remaining rows recover the original data in order. -/
theorem table_continuation (start middle stop left right : Nat) (caption header repeatHead rows : List Nat)
    (first : afterTable start left caption header rows = some middle)
    (second : afterTable middle right [] repeatHead (rows.drop (middle - start)) = some stop) :
    start < middle ∧ middle < stop ∧ stop ≤ start + rows.length ∧
    rows.take (middle - start) ++ ((rows.drop (middle - start)).take (stop - middle) ++
      rows.drop (stop - start)) = rows := by
  obtain ⟨a, b, _, _⟩ := table_progress _ _ _ _ _ _ first
  obtain ⟨c, d, _, _⟩ := table_progress _ _ _ _ _ _ second
  rw [List.length_drop] at d
  refine ⟨a, c, by omega, ?_⟩
  have tail : rows.drop (stop - start) = (rows.drop (middle - start)).drop (stop - middle) := by
    rw [List.drop_drop]
    congr 1
    omega
  rw [tail, List.take_append_drop, List.take_append_drop]

/-- One row fits before the note rule and the last three fit under the repeated header. -/
private theorem table_continuation_witness :
    0 < 1 ∧ 1 < 4 ∧ 4 ≤ 0 + [10,10,10,10].length ∧
    [10,10,10,10].take (1 - 0) ++ (([10,10,10,10].drop (1 - 0)).take (4 - 1) ++
      [10,10,10,10].drop (4 - 0)) = [10,10,10,10] :=
  table_continuation 0 1 4 16 56 [] [4] [4] [10,10,10,10] (by decide) (by decide)

/-- A supplied clearance must meet the minimum for the two writing modes. -/
def marginGap (vertical : Bool) (em : Nat) (specified : Option Nat) : Option Nat :=
  match specified with
  | none => some (if vertical then em else em + (em + 1) / 2)
  | some gap => if em < gap ∨ (vertical = true ∧ em = gap) then some gap else none

/-- The top and bottom boxes use the same physical outer edge. -/
def marginOrigin (left top : Bool) (width height inset gap advance depth : Nat) : Int × Int :=
  (if left then inset else (width : Int) - inset - advance,
   if top then -(gap : Int) - depth else (height : Int) + gap)

/-- The minimum clearance includes equality only for horizontal labels on vertical pages. -/
theorem label_gap (vertical : Bool) (em gap : Nat) :
    marginGap vertical em (some gap) = some gap ↔
      (if vertical then em ≤ gap else em < gap) := by
  cases vertical <;> simp [marginGap] <;> omega

/-- Round the horizontal book default upward by less than one caller unit. -/
theorem label_default (em : Nat) (positive : 0 < em) :
    marginGap true em none = some em ∧
    ∃ gap, marginGap false em none = some gap ∧
      em < gap ∧ 3 * em ≤ 2 * gap ∧ 2 * gap < 3 * em + 2 := by
  refine ⟨rfl, em + (em + 1) / 2, rfl, ?_⟩
  omega

/-- Both boxes stay within the grid width and leave exactly the specified vertical gap. -/
theorem outer_label (left top : Bool) (width height inset gap advance depth : Nat)
    (fits : inset + advance ≤ width) :
    (let origin := marginOrigin left top width height inset gap advance depth
     0 ≤ origin.1 ∧ origin.1 + advance ≤ width ∧
     (if left then origin.1 else (width : Int) - origin.1 - advance) = inset ∧
     (if top then -origin.2 - depth else origin.2 - height) = gap) := by
  cases left <;> cases top <;> simp [marginOrigin] <;> omega

/-- A vertical book permits a nine-point clearance for a nine-point grid. -/
private theorem label_gap_witness :
    marginGap true 9 (some 9) = some 9 ↔ 9 ≤ 9 :=
  label_gap true 9 9

/-- An odd em gives a fourteen-point parallel clearance. -/
private theorem label_default_witness :
    marginGap true 9 none = some 9 ∧
    ∃ gap, marginGap false 9 none = some gap ∧
      9 < gap ∧ 3 * 9 ≤ 2 * gap ∧ 2 * gap < 3 * 9 + 2 :=
  label_default 9 (by decide)

/-- Figure 50 places the head one body em inside the left edge. -/
private theorem outer_label_witness :
    let origin := marginOrigin true true 298 468 9 9 36 8
    0 ≤ origin.1 ∧ origin.1 + (36 : Nat) ≤ (298 : Nat) ∧
    origin.1 = (9 : Nat) ∧ -origin.2 - (8 : Nat) = (9 : Nat) :=
  outer_label true true 298 468 9 9 36 8 (by decide)

/-- Displace the head toward the spine by the folio advance and an integral pair gap. -/
def pairInset (narrow : Bool) (edge folio em : Nat) : Nat :=
  edge + folio + (em + if narrow then (em + 1) / 2 else em)

/-- The fore edge uses two insets and reserves both measured runs. -/
def foreEdge (height em head folio : Nat) : Option (Nat × Nat) :=
  if 4 * em + head + folio + 5 * em ≤ height then some (4 * em, height - 5 * em - folio)
  else none

/-- Both horizontal arrangements place the number toward the outer edge with the same gap. -/
theorem paired_labels (narrow left : Bool) (width inset folio em head : Nat)
    (fit : pairInset narrow inset folio em + head ≤ width) :
    (let distance := pairInset narrow inset folio em
     let x := (marginOrigin left true width 0 distance 0 head em).1
     let y := (marginOrigin left true width 0 inset 0 folio em).1
     let space := if left then x - y - folio else y - x - head
     0 ≤ x ∧ x + head ≤ width ∧
     (if narrow then 3 * em ≤ 2 * space ∧ 2 * space < 3 * em + 2 else space = 2 * em)) := by
  cases left <;> cases narrow <;> simp [marginOrigin,pairInset] at * <;> omega

/-- The vertical labels touch exactly at the capacity limit and never overlap. -/
theorem fore_labels (height em head folio start stop : Nat) :
    foreEdge height em head folio = some (start,stop) ↔
      start = 4 * em ∧ start + head ≤ stop ∧ stop + folio + 5 * em = height := by
  unfold foreEdge
  split <;> simp <;> omega

/-- A seven-unit em gives an eleven-unit gap under the narrower option. -/
private theorem paired_labels_witness :
    (let distance := pairInset true 9 12 7
     let x := (marginOrigin true true 180 0 distance 0 36 7).1
     let y := (marginOrigin true true 180 0 9 0 12 7).1
     let space := x - y - (12 : Nat)
     0 ≤ x ∧ x + (36 : Nat) ≤ (180 : Nat) ∧
     3 * (7 : Nat) ≤ 2 * space ∧ 2 * space < 3 * (7 : Nat) + 2) :=
  paired_labels true true 180 9 12 7 36 (by decide)

/-- The two origins on the fifty-two-character page have the prescribed insets. -/
private theorem fore_labels_witness :
    foreEdge 468 9 36 12 = some (36,411) ↔
      36 = 4 * 9 ∧ 36 + 36 ≤ 411 ∧ 411 + 12 + 5 * 9 = 468 :=
  fore_labels 468 9 36 12 36 411

/-- Select premeasured copy by the physical page number after the last text break. -/
def leafCopy (odd even : Option Nat) (number : Bool) (page : Nat) (printed : Bool) :
    Option Nat × Option Nat :=
  if printed then (if page % 2 = 0 then even else odd, if number then some page else none)
  else (none, none)

/-- Every occupied or empty leaf consumes a page in continuous pagination. -/
def bookLabels (odd even : Option Nat) (number : Bool) (first : Nat) (leaves : List Bool) :
    List (Option Nat × Option Nat) :=
  match leaves with
  | [] => []
  | occupied :: rest => leafCopy odd even number first occupied ::
      bookLabels odd even number (first + 1) rest

/-- Both methods print a section on a recto, and only a double head prints on a verso. -/
theorem label_sides (sectionId : Nat) (chapter : Option Nat) (spread : Nat) :
    leafCopy (some sectionId) chapter true (2 * spread + 1) true =
        (some sectionId, some (2 * spread + 1)) ∧
    leafCopy (some sectionId) chapter true (2 * spread + 2) true =
        (chapter, some (2 * spread + 2)) := by
  simp [leafCopy, show (2 * spread + 2) % 2 = 0 by omega]

/-- The index includes all intervening blanks while the blank leaves themselves stay unmarked. -/
theorem blank_leaves (odd even : Option Nat) (first index : Nat) (leaves : List Bool)
    (printed : Bool) (found : leaves[index]? = some printed) :
    (bookLabels odd even true first leaves)[index]? =
      some (if printed then (if (first + index) % 2 = 0 then even else odd, some (first + index))
            else (none, none)) := by
  induction leaves generalizing first index with
  | nil => simp at found
  | cons head tail ih =>
    cases index with
    | zero =>
      simp at found
      subst head
      simp [bookLabels, leafCopy]
    | succ index =>
      simp only [List.getElem?_cons_succ] at found
      rw [bookLabels, List.getElem?_cons_succ, ih (first + 1) index found]
      rw [show first + 1 + index = first + (index + 1) by omega]

/-- A single running head on the first pair of pages. -/
private theorem label_sides_witness :
    leafCopy (some 8) none true 1 true = (some 8, some 1) ∧
    leafCopy (some 8) none true 2 true = (none, some 2) :=
  label_sides 8 none 0

/-- A blank before a page opening carries no number, and the verso still carries two. -/
private theorem blank_leaves_witness :
    (bookLabels (some 8) (some 4) true 1 [false,true])[1]? = some (some 4, some 2) :=
  blank_leaves (some 8) (some 4) 1 1 [false,true] true rfl

/-- The chosen margin determines the writing mode and usable length of label text. -/
def labelFrame (fore : Bool) (page : Nat × Nat) : Bool × Nat :=
  (fore, if fore then page.2 else page.1)

/-- Across the top of a vertical book the label spans the line count.
Along the fore-edge it spans the character grid, including the internal gutters. -/
theorem label_direction (em chars lines columns lineGap columnGap : Nat) :
    labelFrame false (dimensions true em chars lines columns lineGap columnGap) =
      (false, span em lines lineGap) ∧
    labelFrame true (dimensions true em chars lines columns lineGap columnGap) =
      (true, span (span em chars 0) columns columnGap) ∧
    labelFrame false (dimensions false em chars lines columns lineGap columnGap) =
      (false, span (span em chars 0) columns columnGap) := by
  exact ⟨rfl, rfl, rfl⟩

/-- Suppressing the printed numbers preserves head selection across all blank leaves. -/
theorem unnumbered_heads (odd even : Option Nat) (first : Nat) (leaves : List Bool) :
    bookLabels odd even false first leaves =
      (bookLabels odd even true first leaves).map (fun entry => (entry.1, none)) := by
  induction leaves generalizing first with
  | nil => rfl
  | cons printed rest ih =>
    cases printed <;> simp [bookLabels, leafCopy, ih (first + 1)]

/-- Two six-character columns with a one-em gutter. -/
private theorem label_direction_witness :
    labelFrame false (dimensions true 8 6 3 2 4 8) = (false, 32) ∧
    labelFrame true (dimensions true 8 6 3 2 4 8) = (true, 104) ∧
    labelFrame false (dimensions false 8 6 3 2 4 8) = (false, 104) :=
  label_direction 8 6 3 2 4 8

/-- The same pair of titles appears around a blank with and without numbers. -/
private theorem unnumbered_heads_witness :
    bookLabels (some 2) (some 7) false 1 [true,false,true,true] =
      [(some 2,none),(none,none),(some 2,none),(some 7,none)] :=
  unnumbered_heads (some 2) (some 7) 1 [true,false,true,true]

/-- Space for a picture at the line origin, above any footnote band. -/
def pictureRoom (edge em gap limit slot : Nat) : Nat :=
  if slot < limit then edge - cellStart em slot gap else 0

/-- The first moved line starts at zero in the following column. -/
def displacedSlot (column first slot : Nat) : Nat × Nat :=
  (column + 1, slot - first)

/-- A positive illustration fits exactly when its extent ends before the protected band. -/
theorem picture_clearance (edge em gap limit slot depth : Nat) (positive : 0 < depth) :
    depth ≤ pictureRoom edge em gap limit slot ↔
      slot < limit ∧ slot * (em + gap) + depth ≤ edge := by
  unfold pictureRoom cellStart
  rw [interior_gaps]
  split <;> omega

/-- A shifted suffix preserves every origin difference and ends inside a fresh column. -/
theorem shifted_suffix (column first slot stop limit : Nat)
    (after : first ≤ slot) (before : slot < stop) (fits : stop ≤ limit) :
    displacedSlot column first first = (column + 1, 0) ∧
    (displacedSlot column first slot).1 = column + 1 ∧
    (displacedSlot column first slot).2 + first = slot ∧
    (displacedSlot column first slot).2 < (displacedSlot column first stop).2 ∧
    (displacedSlot column first stop).2 ≤ limit := by
  simp [displacedSlot, Nat.sub_add_cancel after]
  omega

/-- The lower edge allows a 66-unit illustration after four retained lines. -/
private theorem picture_clearance_witness :
    66 ≤ pictureRoom 116 8 4 10 4 ↔ 4 < 10 ∧ 4 * (8 + 4) + 66 ≤ 116 :=
  picture_clearance 116 8 4 10 4 66 (by decide)

/-- At the tie the reference becomes the second line of the next column. -/
private theorem shifted_suffix_witness :
    displacedSlot 0 4 4 = (1, 0) ∧ (displacedSlot 0 4 5).1 = 1 ∧
    (displacedSlot 0 4 5).2 + 4 = 5 ∧
    (displacedSlot 0 4 5).2 < (displacedSlot 0 4 6).2 ∧
    (displacedSlot 0 4 6).2 ≤ 10 :=
  shifted_suffix 0 4 5 6 10 (by decide) (by decide) (by decide)

/-- A registration keeps its original index in the subsequence for its placement method. -/
def pictureStream (wrapped : Bool) (images : List (Nat × Bool)) : List Nat :=
  (images.filter (fun image => image.2 == wrapped)).map Prod.fst

/-- Reading a local registration gives the original picture despite interleaved methods. -/
theorem picture_registration (front back : List (Nat × Bool)) (id : Nat) (method : Bool) :
    (pictureStream method (front ++ (id, method) :: back))[(pictureStream method front).length]? =
      some id := by
  simp [pictureStream, List.filter_append]

/-- The local registration counts sum to the original number of illustrations. -/
theorem picture_count (images : List (Nat × Bool)) :
    (pictureStream true images).length + (pictureStream false images).length = images.length := by
  induction images with
  | nil => rfl
  | cons current rest ih =>
    rcases current with ⟨id, method⟩
    cases method <;> simp [pictureStream] at * <;> omega

/-- The plate registered second has local index zero after a wrapped illustration. -/
private theorem picture_registration_witness :
    (pictureStream false ([(0,true)] ++ (1,false) :: [(2,true)]))[(pictureStream false [(0,true)]).length]? =
      some 1 :=
  picture_registration [(0,true)] [(2,true)] 1 false

/-- Each method contributes one picture, even for two references in the same line. -/
private theorem picture_count_witness :
    (pictureStream true [(0,false),(1,true)]).length +
      (pictureStream false [(0,false),(1,true)]).length = [(0,false),(1,true)].length :=
  picture_count [(0,false),(1,true)]

/-- A run-in heading reserves the start of the same line and centers its block extent. -/
def runInLine (lines slot em depth advance measure : Nat) (gap : Option Nat) :
    Option (Nat × Nat × Nat × Nat) :=
  let reserved := advance + gap.getD em
  if slot < lines ∧ depth ≤ em ∧ reserved < measure ∧ reserved < 2 ^ 31 then
    some (slot, (em - depth) - ((em - depth + 1) / 2), reserved, measure - reserved)
  else none

/-- Even the last slot can take a smaller heading followed by the default body em. -/
theorem run_in_foot (slot em depth advance measure : Nat) (fits : depth ≤ em)
    (space : advance + em < measure) (bounded : measure < 2 ^ 31) :
    runInLine (slot + 1) slot em depth advance measure none =
      some (slot, (em - depth) / 2, advance + em, measure - (advance + em)) := by
  have bound : advance + em < 2 ^ 31 := by omega
  simp [runInLine, fits, space, bound]
  omega

/-- Figure 222 uses a smaller face while keeping the gap at the body size. -/
private theorem run_in_foot_witness :
    runInLine 12 11 18 16 48 180 none = some (11, 1, 66, 114) :=
  run_in_foot 11 18 16 48 180 (by decide) (by decide) (by decide)

/-- The explicit gap must leave a nonempty first line and fit a signed metric. -/
theorem run_in_limit (lines slot em depth advance measure gap : Nat) :
    (runInLine lines slot em depth advance measure (some gap)).isSome = true ↔
      slot < lines ∧ depth ≤ em ∧ advance + gap < measure ∧ advance + gap ≤ 2147483647 := by
  unfold runInLine
  simp only [Option.getD_some]
  split <;> simp_all <;> omega

/-- A four-unit gap leaves five units for the paragraph. -/
private theorem run_in_limit_witness :
    (runInLine 2 1 9 9 27 36 (some 4)).isSome = true ↔
      1 < 2 ∧ 9 ≤ 9 ∧ 27 + 4 < 36 ∧ 27 + 4 ≤ 2147483647 :=
  run_in_limit 2 1 9 9 27 36 4

/-- The Japanese text of §4.1.10 includes a title of exactly twenty-one characters. -/
def cutRows (count : Nat) : Nat :=
  if count ≤ 6 then 1 else if count ≤ 20 then 2 else 3

/-- The default row count partitions every nonempty title with only the last row shorter. -/
theorem cut_partition (count : Nat) (present : 0 < count) :
    (let rows := cutRows count
     let stride := (count + rows - 1) / rows
     let used := (rows - 1) * stride
     0 < count - used ∧ count - used ≤ stride ∧ used + (count - used) = count ∧
       (count ≤ 30 ↔ stride ≤ 10) ∧ (rows = 3 ↔ 21 ≤ count)) := by
  unfold cutRows
  split
  · simp [present]
    omega
  · split <;> simp <;> omega

/-- Three rows of seven characters give the shortest default three-line title. -/
private theorem cut_partition_witness :
    (let rows := cutRows 21
     let stride := (21 + rows - 1) / rows
     let used := (rows - 1) * stride
     0 < 21 - used ∧ 21 - used ≤ stride ∧ used + (21 - used) = 21 ∧
       (21 ≤ 30 ↔ stride ≤ 10) ∧ (rows = 3 ↔ 21 ≤ 21)) :=
  cut_partition 21 (by decide)

/-- Round the default half-em indent, title and following em up to a whole number of cells. -/
def cutMeasure (em title : Nat) : Nat :=
  span em (coveringLines ((em + 1) / 2 + title + em) em 0) 0

/-- The body starts on the grid, leaving at least one em and less than two after the title. -/
theorem cut_clearance (em title : Nat) (cell : 0 < em) :
    em ∣ cutMeasure em title ∧
      (em + 1) / 2 + title + em ≤ cutMeasure em title ∧
      cutMeasure em title < (em + 1) / 2 + title + 2 * em := by
  let required := (em + 1) / 2 + title + em
  let slots := coveringLines required em 0
  have fits := (covers_exactly required em 0 slots (by unfold required; omega) cell).mp (Nat.le_refl _)
  have tight : ¬ required ≤ span em (slots - 1) 0 := by
    rw [← covers_exactly required em 0 _ (by unfold required; omega) cell]
    change ¬ slots ≤ slots - 1
    exact Nat.not_succ_le_self _
  change em ∣ span em slots 0 ∧ required ≤ span em slots 0 ∧
    span em slots 0 < (em + 1) / 2 + title + 2 * em
  simp only [span, Nat.zero_mul, Nat.mul_sub, Nat.mul_one] at *
  exact ⟨⟨slots, rfl⟩, fits, by unfold required at tight; omega⟩

/-- The five eight-point characters in Figure 224 occupy six nine-point cells. -/
private theorem cut_clearance_witness :
    18 ∣ cutMeasure 18 80 ∧
      (18 + 1) / 2 + 80 + 18 ≤ cutMeasure 18 80 ∧
      cutMeasure 18 80 < (18 + 1) / 2 + 80 + 2 * 18 :=
  cut_clearance 18 80 (by decide)

/-- At the column foot the optional exception applies only to two heading lines. -/
def cutSlots (compact : Bool) (rows remaining : Nat) : Nat :=
  if rows = 1 ∨ (compact = true ∧ rows = 2 ∧ remaining = 2) then 2 else 3

/-- Either every reserved slot remains in the column or the entire group must move. -/
theorem cut_fit (compact : Bool) (rows slot capacity : Nat) :
    slot + cutSlots compact rows (capacity - slot) ≤ capacity ↔
      slot + 3 ≤ capacity ∨
      (slot + 2 = capacity ∧ (rows = 1 ∨ compact = true ∧ rows = 2)) := by
  unfold cutSlots
  by_cases enabled : compact = true
  · split <;> simp_all <;> omega
  · split <;> simp_all <;> omega

/-- Two heading lines can occupy the last two slots with the exception enabled. -/
private theorem cut_fit_witness :
    2 + cutSlots true 2 (4 - 2) ≤ 4 ↔
      2 + 3 ≤ 4 ∨ (2 + 2 = 4 ∧ (2 = 1 ∨ true = true ∧ 2 = 2)) :=
  cut_fit true 2 2 4

/-- Select the initial column in JLReq §4.1.11 before testing the foot. -/
def spanColumn (columns lines width column line : Nat) (requested : Option Nat) : Option Nat :=
  if column < columns ∧ line < lines ∧ 2 ≤ width ∧ requested.getD 0 + width ≤ columns then
    let preferred := if 0 < column ∧ line < lines - line then column - 1 else column
    some (requested.getD (min preferred (columns - width)))
  else none

/-- An automatic span retreats only before the midpoint or to fit the page. -/
theorem spanning_column (columns lines width column line : Nat)
    (inside : column < columns) (slot : line < lines) (legal : 2 ≤ width) (fits : width ≤ columns) :
    (let chosen := min (if 2 * line < lines then column - 1 else column) (columns - width)
     spanColumn columns lines width column line none = some chosen ∧
       chosen + width ≤ columns ∧ chosen ≤ column) := by
  simp only [spanColumn, Option.getD_none, Nat.zero_add, inside, slot, legal, fits, and_self, ite_true]
  simp only [Option.some.injEq]
  split <;> split <;> omega

/-- A requested start is exact and rejects any span crossing the last column. -/
theorem spanning_override (columns lines width column line first : Nat) :
    spanColumn columns lines width column line (some first) = some first ↔
      column < columns ∧ line < lines ∧ 2 ≤ width ∧ first + width ≤ columns := by
  simp [spanColumn]

/-- The second column retains an occurrence exactly at its midpoint. -/
private theorem spanning_column_witness :
    spanColumn 5 40 3 1 20 none = some 1 ∧ 1 + 3 ≤ 5 ∧ 1 ≤ 1 :=
  spanning_column 5 40 3 1 20 (by decide) (by decide) (by decide) (by decide)

/-- The rightmost starting column keeps the complete reservation on the page. -/
private theorem spanning_override_witness :
    spanColumn 5 40 3 0 0 (some 2) = some 2 ↔ 0 < 5 ∧ 0 < 40 ∧ 2 ≤ 3 ∧ 2 + 3 ≤ 5 :=
  spanning_override 5 40 3 0 0 2

/-- Turn body lines in source order before a spanning heading. -/
def foldLine (first base total columns index : Nat) : Option (Nat × Nat) :=
  let rows := alignPage total columns
  if index < total then some (first + index / rows, base + index % rows) else none

/-- Every folded line lies above the reservation and its address recovers its source index. -/
theorem fold_address (first base total columns index : Nat)
    (positive : 0 < columns) (inside : index < total) :
    (let rows := alignPage total columns
     ∃ column line, foldLine first base total columns index = some (column,line) ∧
       first ≤ column ∧ column < first + columns ∧ base ≤ line ∧ line < base + rows ∧
       (column - first) * rows + (line - base) = index) := by
  let rows := alignPage total columns
  have space : total ≤ rows * columns := (first_unused_page total columns positive).1
  have pos : 0 < rows := by
    apply Classical.byContradiction
    intro h
    have zero : rows = 0 := by omega
    rw [zero, Nat.zero_mul] at space
    omega
  rw [Nat.mul_comm] at space
  have col := (Nat.div_lt_iff_lt_mul pos).mpr (Nat.lt_of_lt_of_le inside space)
  have row := Nat.mod_lt index pos
  have cover := Nat.div_add_mod index rows
  rw [Nat.mul_comm] at cover
  refine ⟨first + index / rows, base + index % rows, ?_, Nat.le_add_right _ _,
    Nat.add_lt_add_left col _, Nat.le_add_right _ _, Nat.add_lt_add_left row _, ?_⟩
  · simp [foldLine,inside,rows]
  · simpa using cover

/-- All columns leave at least one line below the heading. -/
def headingFoot (base total columns slots lines : Nat) : Bool :=
  decide (base + alignPage total columns + slots < lines)

/-- The reserved block can end one slot before the foot but never at the foot. -/
theorem heading_foot (base total columns slots lines : Nat) :
    headingFoot base total columns slots lines = true ↔
      base + alignPage total columns + slots + 1 ≤ lines := by
  simp [headingFoot, Nat.lt_iff_add_one_le]

/-- Seven lines leave only one line in the third column. -/
private theorem fold_address_witness :
    ∃ column line, foldLine 0 0 7 3 6 = some (column,line) ∧
      0 ≤ column ∧ column < 0 + 3 ∧ 0 ≤ line ∧ line < 0 + alignPage 7 3 ∧
      (column - 0) * alignPage 7 3 + (line - 0) = 6 :=
  fold_address 0 0 7 3 6 (by decide) (by decide)

/-- The last slot remains available for body text. -/
private theorem heading_foot_witness :
    headingFoot 0 7 3 2 6 = true ↔ 0 + alignPage 7 3 + 2 + 1 ≤ 6 :=
  heading_foot 0 7 3 2 6

/-- Only the source rows preceding the heading have a location in the folded prefix. -/
theorem fold_domain (first base total columns index : Nat) :
    (foldLine first base total columns index).isSome = true ↔ index < total := by
  by_cases h : index < total <;> simp [foldLine,h]

/-- The last body line in Figure 228 still has a position. -/
private theorem fold_domain_witness :
    (foldLine 0 0 7 3 6).isSome = true ↔ 6 < 7 :=
  fold_domain 0 0 7 3 6

/-- Earliest automatic start and membership of a line in the compressed prefix. -/
def futureStart (lines last col used : Nat) : Nat :=
  min (if used < lines - used then col - 1 else col) last

/-- Count a line only when its stored column reaches the chosen start. -/
def keepColumn (first last start column : Nat) : Bool :=
  decide (first ≤ column) && decide (start ≤ min column last)

/-- Later text cannot turn a heading back beyond the current automatic start. -/
theorem future_start (lines last col used later row : Nat)
    (progress : col < later ∨ (col = later ∧ used ≤ row)) :
    futureStart lines last col used ≤ futureStart lines last later row ∧
      futureStart lines last later row ≤ last := by
  unfold futureStart
  split <;> split <;> omega

/-- Merging the columns past the last start and dropping earlier ones preserves the count. -/
theorem retained_columns (first last start : Nat) (columns : List Nat)
    (lower : first ≤ start) (upper : start ≤ last) :
    (columns.filter (keepColumn first last start)).length =
      (columns.filter fun column => decide (start ≤ column)).length := by
  have same : keepColumn first last start = fun column => decide (start ≤ column) := by
    funext col
    apply Bool.eq_iff_iff.mpr
    simp only [keepColumn, Bool.and_eq_true, decide_eq_true_eq]
    omega
  rw [same]

/-- Leaving the midpoint advances the earliest possible start. -/
private theorem future_start_witness :
    futureStart 8 2 1 3 ≤ futureStart 8 2 1 4 ∧ futureStart 8 2 1 4 ≤ 2 :=
  future_start 8 2 1 3 1 4 (by decide)

/-- Three final columns share the same key for a three-column span on a five-column page. -/
private theorem retained_columns_witness :
    ([0,1,1,2,3,4].filter (keepColumn 1 2 2)).length =
      ([0,1,1,2,3,4].filter fun column => decide (2 ≤ column)).length :=
  retained_columns 1 2 2 [0,1,1,2,3,4] (by decide) (by decide)

/-- Earliest usable row in the column below all intersecting headings. -/
def reservedRow (column : Nat) : List (Nat × Nat × Nat) → Nat
  | [] => 0
  | (start,stop,height) :: rest =>
    if start ≤ column ∧ column < stop then max height (reservedRow column rest)
    else reservedRow column rest

/-- End the run on the first later start or end edge, at the latest on the page boundary. -/
def columnRun (column boundary : Nat) : List (Nat × Nat × Nat) → Nat
  | [] => boundary
  | (start,stop,_) :: rest =>
    min (if column < start then start else boundary)
      (min (if column < stop then stop else boundary) (columnRun column boundary rest))

/-- A row fits below every active heading exactly when it reaches the highest occupied edge. -/
theorem reserved_row (column row : Nat) (walls : List (Nat × Nat × Nat)) :
    reservedRow column walls ≤ row ↔
      (walls.all fun w => decide (column < w.1 ∨ w.2.1 ≤ column ∨ w.2.2 ≤ row)) = true := by
  induction walls with
  | nil => simp [reservedRow]
  | cons w rest ih =>
    rcases w with ⟨a,b,h⟩
    simp only [reservedRow, List.all_cons, Bool.and_eq_true, decide_eq_true_eq]
    have bound (x y z : Nat) : max x y ≤ z ↔ x ≤ z ∧ y ≤ z := by omega
    split <;> simp only [bound, ih] <;> grind

/-- Skipping to a later edge never passes a column with more room. -/
theorem column_run (column boundary here : Nat) (walls : List (Nat × Nat × Nat))
    (page : column < boundary) (after : column ≤ here) :
    column < columnRun column boundary walls ∧ columnRun column boundary walls ≤ boundary ∧
      (columnRun column boundary walls ≤ here ∨
        reservedRow here walls = reservedRow column walls) := by
  induction walls with
  | nil => simp [columnRun, reservedRow, page]
  | cons w rest ih =>
    rcases w with ⟨a,b,h⟩
    simp only [columnRun, reservedRow]
    split <;> split <;> refine ⟨by omega, by omega, ?_⟩
    all_goals
      by_cases endReached : columnRun column boundary rest ≤ here
      · exact Or.inl (by omega)
      rw [ih.2.2.resolve_left endReached]
      split <;> split <;> first | exact Or.inr rfl | omega

/-- The two overlapping headings leave three occupied rows in the second column. -/
private theorem reserved_row_witness :
    reservedRow 1 [(0,7,2),(1,4,3)] ≤ 3 ↔
      ([(0,7,2),(1,4,3)].all fun w => decide (1 < w.1 ∨ w.2.1 ≤ 1 ∨ w.2.2 ≤ 3)) = true :=
  reserved_row 1 3 [(0,7,2),(1,4,3)]

/-- The fourth column has the same free rows as the second. -/
private theorem column_run_witness :
    1 < columnRun 1 8 [(0,7,2),(1,4,3)] ∧ columnRun 1 8 [(0,7,2),(1,4,3)] ≤ 8 ∧
      (columnRun 1 8 [(0,7,2),(1,4,3)] ≤ 3 ∨
        reservedRow 3 [(0,7,2),(1,4,3)] = reservedRow 1 [(0,7,2),(1,4,3)]) :=
  column_run 1 8 3 [(0,7,2),(1,4,3)] (by decide) (by decide)

/-- Try a carried note with a fresh separator under the active headings. -/
def carriedNote (em gap free column depth : Nat) (walls : List (Nat × Nat × Nat)) : Option Nat :=
  admitNote true free (span em (reservedRow column walls) gap) gap depth

/-- A carried row fits precisely when every occupied cell, its gap and the note fit together. -/
theorem carried_clearance (em gap free column depth : Nat) (walls : List (Nat × Nat × Nat))
    (positive : 0 < em) :
    carriedNote em gap free column depth walls =
      (if (em + gap) * reservedRow column walls + noteCost true depth ≤ free
       then some (free - noteCost true depth) else none) := by
  unfold carriedNote
  rw [note_clearance]
  cases reservedRow column walls with
  | zero => simp [span]
  | succ n =>
    have nonzero : span em (n+1) gap ≠ 0 := by
      simp only [span, Nat.add_sub_cancel, Nat.mul_succ]
      omega
    rw [ite_eq_right nonzero]
    simp only [span, Nat.add_sub_cancel, Nat.add_mul, Nat.mul_succ, Nat.add_assoc]
    rw [Nat.add_left_comm em (gap * n)]

/-- The first carried row cannot fit anywhere before the next reservation edge. -/
theorem carried_run (em gap free column depth boundary here : Nat)
    (walls : List (Nat × Nat × Nat)) (after : column ≤ here)
    (inside : here < columnRun column boundary walls) (page : column < boundary)
    (blocked : carriedNote em gap free column depth walls = none) :
    carriedNote em gap free here depth walls = none := by
  have same := (column_run column boundary here walls page after).2.2.resolve_left (by omega)
  unfold carriedNote at *
  rw [same, blocked]

/-- A note whose separator overlaps the heading by two units moves to a later column. -/
private theorem carried_clearance_witness :
    carriedNote 8 0 48 1 16 [(0,2,3)] =
      (if (8+0) * reservedRow 1 [(0,2,3)] + noteCost true 16 ≤ 48
       then some (48 - noteCost true 16) else none) :=
  carried_clearance 8 0 48 1 16 [(0,2,3)] (by decide)

/-- The third column under a full heading still lacks two units. -/
private theorem carried_run_witness :
    carriedNote 8 0 48 2 16 [(0,3,3)] = none :=
  carried_run 8 0 48 1 16 3 2 [(0,3,3)] (by decide) (by decide) (by decide) (by decide)

/-- Search only columns where a heading can change the first free row. -/
def firstOpening (column boundary last : Nat) (walls : List (Nat × Nat × Nat)) : Nat :=
  if _h : column < boundary ∧ last < reservedRow column walls then
    firstOpening (columnRun column boundary walls) boundary last walls
  else column
termination_by boundary - column
decreasing_by
  have advance := (column_run column boundary column walls _h.1 (Nat.le_refl column)).1
  omega

/-- The first fitting column is unchanged by skipping equally obstructed columns. -/
theorem first_opening (column boundary last earlier : Nat) (walls : List (Nat × Nat × Nat))
    (start : column ≤ boundary) (free : reservedRow boundary walls ≤ last) :
    column ≤ firstOpening column boundary last walls ∧
    firstOpening column boundary last walls ≤ boundary ∧
    reservedRow (firstOpening column boundary last walls) walls ≤ last ∧
    (earlier < column ∨ firstOpening column boundary last walls ≤ earlier ∨
      last < reservedRow earlier walls) := by
  rw [firstOpening]
  split
  · rename_i blocked
    have step := column_run column boundary column walls blocked.1 (Nat.le_refl column)
    have ih := first_opening (columnRun column boundary walls) boundary last earlier walls step.2.1 free
    refine ⟨by omega, ih.2.1, ih.2.2.1, ?_⟩
    by_cases fromStart : column ≤ earlier
    · have room := (column_run column boundary earlier walls blocked.1 fromStart).2.2
      omega
    · omega
  · refine ⟨Nat.le_refl _, start, ?_, by omega⟩
    by_cases endReached : column = boundary
    · rw [endReached]
      exact free
    · omega
termination_by boundary - column
decreasing_by omega

/-- A four-row illustration needs the less obstructed fifth column. -/
private theorem first_opening_witness :
    1 ≤ firstOpening 1 8 2 [(0,7,2),(1,4,3)] ∧
    firstOpening 1 8 2 [(0,7,2),(1,4,3)] ≤ 8 ∧
    reservedRow (firstOpening 1 8 2 [(0,7,2),(1,4,3)]) [(0,7,2),(1,4,3)] ≤ 2 ∧
    (3 < 1 ∨ firstOpening 1 8 2 [(0,7,2),(1,4,3)] ≤ 3 ∨
      2 < reservedRow 3 [(0,7,2),(1,4,3)]) :=
  first_opening 1 8 2 3 [(0,7,2),(1,4,3)] (by decide) (by decide)

/-- Translate the suffix to the first free row below any spanning heading. -/
def shiftedSlot (column first floor slot : Nat) : Nat × Nat :=
  (column + 1, floor + (slot - first))

/-- Translation keeps row offsets and fits precisely when the whole suffix fits. -/
theorem shifted_reference (column first floor slot stop limit : Nat)
    (after : first ≤ slot) (before : slot < stop) :
    shiftedSlot column first floor first = (column + 1, floor) ∧
    shiftedSlot column first 0 slot = displacedSlot column first slot ∧
    (shiftedSlot column first floor slot).1 = column + 1 ∧
    (shiftedSlot column first floor slot).2 + first = floor + slot ∧
    floor ≤ (shiftedSlot column first floor slot).2 ∧
    (shiftedSlot column first floor slot).2 < (shiftedSlot column first floor stop).2 ∧
    ((shiftedSlot column first floor stop).2 ≤ limit ↔ floor + stop ≤ limit + first) := by
  simp [shiftedSlot, displacedSlot]
  omega

/-- The three displaced rows fit below the three reserved rows. -/
private theorem shifted_reference_witness :
    shiftedSlot 0 3 3 3 = (1, 3) ∧
    shiftedSlot 0 3 0 4 = displacedSlot 0 3 4 ∧
    (shiftedSlot 0 3 3 4).1 = 1 ∧
    (shiftedSlot 0 3 3 4).2 + 3 = 3 + 4 ∧
    3 ≤ (shiftedSlot 0 3 3 4).2 ∧
    (shiftedSlot 0 3 3 4).2 < (shiftedSlot 0 3 3 6).2 ∧
    ((shiftedSlot 0 3 3 6).2 ≤ 6 ↔ 3 + 6 ≤ 6 + 3) :=
  shifted_reference 0 3 3 4 6 6 (by decide) (by decide)

/-- Last usable starting row below other headings when the top is occupied. -/
def headingLimit (lines slots : Nat) (automatic : Bool) : Nat :=
  if automatic then lines - slots - 1 else 0

/-- A moved heading starts at a free top or leaves at least one row below its block. -/
theorem heading_limit (lines slots floor : Nat) (automatic : Bool)
    (possible : slots < lines) :
    (floor ≤ headingLimit lines slots automatic ↔
      floor = 0 ∨ (automatic = true ∧ floor + slots < lines)) ∧
    (headingLimit lines slots automatic + slots < lines) := by
  cases automatic <;> simp [headingLimit] <;> omega

/-- Two rows fit below three occupied rows on a six-row page. -/
private theorem heading_limit_witness :
    (3 ≤ headingLimit 6 2 true ↔ 3 = 0 ∨ (true = true ∧ 3 + 2 < 6)) ∧
    headingLimit 6 2 true + 2 < 6 :=
  heading_limit 6 2 3 true (by decide)

/-- Target column when a moved block meets a spanning heading at its destination. -/
def headingColumn (column boundary lines slots : Nat) (automatic : Bool)
    (walls : List (Nat × Nat × Nat)) : Nat :=
  firstOpening column boundary (headingLimit lines slots automatic) walls

/-- The destination has room and the search passes no legal column. -/
theorem heading_column (column boundary lines slots earlier : Nat) (automatic : Bool)
    (walls : List (Nat × Nat × Nat)) (start : column ≤ boundary)
    (possible : slots < lines) (free : reservedRow boundary walls = 0) :
    column ≤ headingColumn column boundary lines slots automatic walls ∧
    headingColumn column boundary lines slots automatic walls ≤ boundary ∧
    reservedRow (headingColumn column boundary lines slots automatic walls) walls + slots < lines ∧
    (automatic = true ∨ reservedRow (headingColumn column boundary lines slots automatic walls) walls = 0) ∧
    (earlier < column ∨ headingColumn column boundary lines slots automatic walls ≤ earlier ∨
      (0 < reservedRow earlier walls ∧
        (automatic = false ∨ lines ≤ reservedRow earlier walls + slots))) := by
  unfold headingColumn
  have placement := first_opening column boundary (headingLimit lines slots automatic) earlier
    walls start (by omega)
  obtain ⟨first, last, fits, skipped⟩ := placement
  refine ⟨first, last, ?_, ?_, ?_⟩
  · have room := (heading_limit lines slots 0 automatic possible).2
    omega
  · cases automatic <;> simp [headingLimit] at fits ⊢
    exact fits
  · cases automatic <;> simp [headingLimit] at skipped ⊢ <;> omega

/-- A forced start passes the second occupied column. -/
private theorem heading_column_witness :
    1 ≤ headingColumn 1 3 6 2 false [(0,3,3)] ∧
    headingColumn 1 3 6 2 false [(0,3,3)] ≤ 3 ∧
    reservedRow (headingColumn 1 3 6 2 false [(0,3,3)]) [(0,3,3)] + 2 < 6 ∧
    (false = true ∨ reservedRow (headingColumn 1 3 6 2 false [(0,3,3)]) [(0,3,3)] = 0) ∧
    (2 < 1 ∨ headingColumn 1 3 6 2 false [(0,3,3)] ≤ 2 ∨
      (0 < reservedRow 2 [(0,3,3)] ∧ (false = false ∨ 6 ≤ reservedRow 2 [(0,3,3)] + 2))) :=
  heading_column 1 3 6 2 2 false [(0,3,3)] (by decide) (by decide) (by decide)

/-- Start the fold below a pending picture only within the heading interval. -/
def pictureFloor (base first stop column depth : Nat) : Nat :=
  if first ≤ column ∧ column < stop then max base depth else base

/-- A picture in a later column remains pending. -/
def beyondHeading (stop column : Nat) : Bool :=
  decide (stop ≤ column)

/-- Moving past a picture never hides it or raises a disjoint heading. -/
theorem picture_floor (base first stop column depth bound : Nat) :
    (pictureFloor base first stop column depth ≤ bound ↔
      base ≤ bound ∧ (column < first ∨ beyondHeading stop column = true ∨ depth ≤ bound)) ∧
    (beyondHeading stop column = true ↔ stop ≤ column) := by
  constructor
  · unfold pictureFloor
    simp only [beyondHeading, decide_eq_true_eq]
    have tight : max base depth ≤ bound ↔ base ≤ bound ∧ depth ≤ bound := by omega
    split <;> grind
  · simp [beyondHeading]

/-- An occupied middle column sets the heading height above the original floor. -/
private theorem picture_floor_witness :
    (pictureFloor 2 1 4 2 3 ≤ 3 ↔
      2 ≤ 3 ∧ (2 < 1 ∨ beyondHeading 4 2 = true ∨ 3 ≤ 3)) ∧
    (beyondHeading 4 2 = true ↔ 4 ≤ 2) :=
  picture_floor 2 1 4 2 3 3

/-- Advance one page or keep the requested recto or verso. -/
def retryPage (page : Nat) (paired : Bool) : Nat :=
  page + (if paired then 2 else 1)

/-- A retry keeps parity for a prescribed side and otherwise takes the following page. -/
theorem retry_page (page : Nat) (paired : Bool) :
    page < retryPage page paired ∧
    (retryPage page paired % 2 = page % 2 ↔ paired = true) ∧
    (retryPage page paired = page + 1 ↔ paired = false) := by
  cases paired <;> simp [retryPage] <;> omega

/-- A picture on the second page defers a verso heading to the fourth page. -/
private theorem retry_page_witness :
    2 < retryPage 2 true ∧
    (retryPage 2 true % 2 = 2 % 2 ↔ true = true) ∧
    (retryPage 2 true = 2 + 1 ↔ true = false) :=
  retry_page 2 true

/-- Test the grid edge and the label interval after projection onto the facing margin. -/
def numberAdjacent (leading : Bool) (limit first stop along across span depth : Int) : Bool :=
  decide ((if leading then across ≤ 0 ∧ 0 < across + depth
           else across < limit ∧ limit ≤ across + depth) ∧
    along < stop ∧ first < along + span)

/-- Adjacency means the object includes an edge unit and shares a positive interval. -/
theorem number_adjacent (leading : Bool) (limit first stop along across span depth : Int)
    (length : 0 < span) (label : first < stop) :
    numberAdjacent leading limit first stop along across span depth = true ↔
      across ≤ (if leading then 0 else limit - 1) ∧
      (if leading then 0 else limit - 1) < across + depth ∧
      max along first < min (along + span) stop := by
  cases leading <;> simp [numberAdjacent] <;> omega

/-- Only one unit of the figure faces the bottom number. -/
private theorem number_adjacent_witness :
    numberAdjacent false 48 24 32 17 40 8 8 = true ↔
      (40 : Int) ≤ 48 - 1 ∧ (48 : Int) - 1 < 40 + 8 ∧
      max (17 : Int) 24 < min (17 + 8) 32 :=
  number_adjacent false 48 24 32 17 40 8 8 (by decide) (by decide)

/-- Corner contact alone leaves a visible number. -/
theorem number_corner (leading : Bool) (limit first stop along across span depth : Int)
    (corner : along + span = first ∨ stop = along) :
    numberAdjacent leading limit first stop along across span depth = false := by
  unfold numberAdjacent
  apply decide_eq_false
  omega

/-- The figure ends at the beginning of the bottom number. -/
private theorem number_corner_witness :
    numberAdjacent false 48 24 32 16 40 8 8 = false :=
  number_corner false 48 24 32 16 40 8 8 (by decide)

/-- Compare the label band and the measured object along and across the edge. -/
def numberOverlap (first stop top bottom along across span depth : Int) : Bool :=
  decide (across < bottom ∧ top < across + depth ∧ along < stop ∧ first < along + span)

/-- The two half-open boxes meet in positive area, excluding side and corner contact. -/
theorem number_overlap (first stop top bottom along across span depth : Int)
    (height : top < bottom) (width : first < stop) (long : 0 < span) (short : 0 < depth) :
    numberOverlap first stop top bottom along across span depth = true ↔
      max along first < min (along + span) stop ∧ max across top < min (across + depth) bottom := by
  simp [numberOverlap]
  omega

/-- A single unit square touches the inside of the number box. -/
private theorem number_overlap_witness :
    numberOverlap 24 32 60 68 17 53 8 8 = true ↔
      max (17 : Int) 24 < min (17 + 8) 32 ∧ max (53 : Int) 60 < min (53 + 8) 68 :=
  number_overlap 24 32 60 68 17 53 8 8 (by decide) (by decide) (by decide) (by decide)

/-- A figure inside the grid cannot overlap a number outside either edge. -/
theorem number_outside (limit first stop top bottom along across span depth : Int)
    (near : 0 ≤ across) (far : across + depth ≤ limit)
    (margin : bottom ≤ 0 ∨ limit ≤ top) :
    numberOverlap first stop top bottom along across span depth = false := by
  unfold numberOverlap
  apply decide_eq_false
  omega

/-- A full column at the back edge leaves a flush number visible under the overlap rule. -/
private theorem number_outside_witness :
    numberOverlap 24 32 48 56 0 0 32 48 = false :=
  number_outside 48 24 32 48 56 0 0 32 48 (by decide) (by decide) (by decide)

/-- Suppress each label independently and mark numbers moved to the bottom center. -/
def labelExceptions (odd even : Option Nat) (number : Bool)
    (hideHead hideNumber foot : List Nat) (page : Nat) (printed : Bool) :
    Option Nat × Option (Nat × Bool) :=
  let labels := leafCopy odd even number page printed
  (if page ∈ hideHead then none else labels.1,
   if page ∈ hideNumber then none else labels.2.map (fun n => (n, decide (page ∈ foot))))

/-- Hiding a number takes precedence over moving it, even on a printed page. -/
theorem omitted_number (odd even : Option Nat) (hideHead hideNumber foot : List Nat)
    (page : Nat) (hidden : page ∈ hideNumber) :
    labelExceptions odd even true hideHead hideNumber foot page true =
      (if page ∈ hideHead then none else if page % 2 = 0 then even else odd, none) := by
  simp [labelExceptions, leafCopy, hidden]

/-- The third leaf still prints its section title. -/
private theorem omitted_number_witness :
    labelExceptions (some 7) (some 3) true [1] [3] [3] 3 true =
      (if 3 ∈ ([1] : List Nat) then none else if 3 % 2 = 0 then some 3 else some 7, none) :=
  omitted_number (some 7) (some 3) [1] [3] [3] 3 (by decide)

/-- Traverse blank pages and printed pages in binding order. -/
def selectedLeaves (odd even : Option Nat) (number : Bool)
    (hideHead hideNumber foot : List Nat) (first : Nat) (leaves : List Bool) :
    List (Option Nat × Option (Nat × Bool)) :=
  match leaves with
  | [] => []
  | occupied :: rest =>
    labelExceptions odd even number hideHead hideNumber foot first occupied ::
    selectedLeaves odd even number hideHead hideNumber foot (first + 1) rest

/-- Exceptions use the physical index, independent of prior omissions and blank pages. -/
theorem selected_leaf (odd even : Option Nat) (numbers : Bool) (hideHead hideNumber foot : List Nat)
    (first index : Nat) (leaves : List Bool) (printed : Bool)
    (found : leaves[index]? = some printed) :
    (selectedLeaves odd even numbers hideHead hideNumber foot first leaves)[index]? =
      some (if printed && decide (first + index ∉ hideHead)
            then if (first + index) % 2 = 0 then even else odd else none,
            if printed && numbers && decide (first + index ∉ hideNumber)
            then some (first + index, decide (first + index ∈ foot)) else none) := by
  induction leaves generalizing first index with
  | nil => simp at found
  | cons head tail ih =>
    cases index with
    | zero =>
      simp at found
      subst head
      by_cases h : first ∈ hideHead <;> by_cases n : first ∈ hideNumber <;>
        cases printed <;> cases numbers <;> simp [selectedLeaves, labelExceptions, leafCopy, h, n]
    | succ index =>
      simp only [List.getElem?_cons_succ] at found
      rw [selectedLeaves, List.getElem?_cons_succ, ih (first + 1) index found]
      rw [show first + 1 + index = first + (index + 1) by omega]

/-- A blank and a hidden number precede the relocated number. -/
private theorem selected_leaf_witness :
    (selectedLeaves (some 7) (some 3) true [1] [2] [3] 1 [false, true, true])[2]? =
      some (some 7, some (3, true)) :=
  selected_leaf (some 7) (some 3) true [1] [2] [3] 1 2 [false, true, true] true (by decide)

/-- The inline position before narrowing, including signed saturation at the lower bound. -/
def markOrigin (edge : Int) (width : Nat) : Int :=
  max (max (-9223372036854775808) (edge - width)) 0

/-- Section 4.2.3 keeps the end edges together whenever the mark fits before the target edge. -/
theorem mark_end (edge : Int) (width : Nat) (room : (width : Int) ≤ edge) :
    0 ≤ markOrigin edge width ∧ markOrigin edge width + width = edge := by
  unfold markOrigin
  omega

/-- A mark made of three equal advances ends with its base. -/
private theorem mark_end_witness :
    0 ≤ markOrigin 2000 1200 ∧ markOrigin 2000 1200 + 1200 = 2000 :=
  mark_end 2000 1200 (by decide)

/-- Section 4.2.3 protects the line start even when the complete mark passes the base end. -/
theorem mark_head (edge : Int) (width : Nat) (overhang : edge < (width : Int)) :
    markOrigin edge width = 0 ∧ edge < markOrigin edge width + width := by
  unfold markOrigin
  omega

/-- The first character is narrower than its attached number. -/
private theorem mark_head_witness :
    markOrigin 1000 1200 = 0 ∧ 1000 < markOrigin 1000 1200 + 1200 :=
  mark_head 1000 1200 (by decide)

/-- Record the leading offset, the depth charged to the page and the complete drawing depth. -/
def bandDepth (body annotation mirrored : Nat) : Nat × Nat × Nat :=
  (annotation, body, body + annotation + mirrored)

/-- Section 4.5.1 charges only the body while keeping both protruding bands in the line box. -/
theorem retained_bands (body annotation mirrored : Nat) :
    (bandDepth body annotation mirrored).1 = annotation ∧
    (bandDepth body annotation mirrored).2.1 = body ∧
    (bandDepth body annotation mirrored).2.2 = body + annotation + mirrored := by
  exact ⟨rfl, rfl, rfl⟩

/-- A leading mark and a trailing subscript extend a single body box. -/
private theorem retained_bands_witness :
    (bandDepth 1000 500 100).1 = 500 ∧
    (bandDepth 1000 500 100).2.1 = 1000 ∧
    (bandDepth 1000 500 100).2.2 = 1000 + 500 + 100 :=
  retained_bands 1000 500 100

/-- Section 4.2.3 keeps a reference mark outside the first cell without consuming another row. -/
theorem mark_advance (em gap mark : Nat) (positive : 0 < em) :
    (bandDepth em mark 0).1 = mark ∧
    coveringLines (bandDepth em mark 0).2.1 em gap = 1 := by
  exact ⟨rfl, (single_cell em em gap positive positive).mpr (Nat.le_refl _)⟩

/-- A two-fifths mark leaves the line pitch unchanged. -/
private theorem mark_advance_witness :
    (bandDepth 1000 400 0).1 = 400 ∧
    coveringLines (bandDepth 1000 400 0).2.1 1000 500 = 1 :=
  mark_advance 1000 500 400 (by decide)

/-- Translate the outer edge past the reading space without moving the body grid. -/
def markedSlot (vertical : Bool) (before : Nat) (slot : Int × Int) : Int × Int :=
  if vertical then (slot.1 + before, slot.2) else (slot.1, slot.2 - before)

/-- Every cell displaced by an interlinear band returns to its unmarked page position. -/
theorem interlinear_cells (vertical : Bool) (em : Int) (before : Nat) (slot origin cell : Int × Int) :
    onPage vertical em (markedSlot vertical before slot) origin
        (if vertical then (cell.1 - before, cell.2) else (cell.1, cell.2 + before)) =
      onPage vertical em slot origin cell := by
  cases vertical <;> simp [markedSlot, onPage] <;> omega

/-- The first mark extends above the horizontal body or to the right of the vertical body. -/
theorem interlinear_edge (vertical : Bool) (em : Int) (before : Nat) (slot origin : Int × Int)
    (visible : 0 < before) :
    if vertical then
      slot.1 + em < (onPage vertical em (markedSlot vertical before slot) origin origin).1
    else
      (onPage vertical em (markedSlot vertical before slot) origin origin).2 < slot.2 := by
  cases vertical <;> simp [markedSlot, onPage] <;> omega

/-- A horizontal base stays put under a half-em mark. -/
private theorem interlinear_cells_witness :
    onPage false 16 (markedSlot false 8 (0, 24)) (0, 0) (16, 0 + 8) =
      onPage false 16 (0, 24) (0, 0) (16, 0) :=
  interlinear_cells false 16 8 (0, 24) (0, 0) (16, 0)

/-- A right-hand mark extends past the edge of a vertical line. -/
private theorem interlinear_edge_witness :
    24 + 16 < (onPage true 16 (markedSlot true 8 (24, 0)) (0, 0) (0, 0)).1 :=
  interlinear_edge true 16 8 (24, 0) (0, 0) (by decide)

/-- Section 4.5.1 keeps both scripts outside the body pitch even when a taller mark shares the line. -/
theorem script_advance (em gap mark script mirrored : Nat) (positive : 0 < em) :
    (bandDepth em (max mark script) mirrored).1 = max mark script ∧
    coveringLines (bandDepth em (max mark script) mirrored).2.1 em gap = 1 ∧
    (bandDepth em (max mark script) mirrored).2.2 = em + max mark script + mirrored := by
  exact ⟨rfl, (single_cell em em gap positive positive).mpr (Nat.le_refl _), rfl⟩

/-- Two scripts and a smaller leading mark fit a single row. -/
private theorem script_advance_witness :
    (bandDepth 1000 (max 250 400) 300).1 = max 250 400 ∧
    coveringLines (bandDepth 1000 (max 250 400) 300).2.1 1000 500 = 1 ∧
    (bandDepth 1000 (max 250 400) 300).2.2 = 1000 + max 250 400 + 300 :=
  script_advance 1000 500 250 400 300 (by decide)

/-- A subscript extends below a horizontal row or to the left of a vertical row. -/
theorem script_edge (vertical : Bool) (em before after : Nat) (slot origin : Int × Int)
    (visible : 0 < after) :
    if vertical then
      (onPage vertical em (markedSlot vertical before slot) origin
        (origin.1 - before - em - after, origin.2)).1 < slot.1
    else
      slot.2 + em < (onPage vertical em (markedSlot vertical before slot) origin
        (origin.1, origin.2 + before + em + after)).2 := by
  cases vertical <;> simp [onPage, markedSlot] <;> omega

/-- The trailing script extends beyond the bottom of a single horizontal row. -/
private theorem script_edge_witness :
    0 + (1000 : Int) < (onPage false 1000 (markedSlot false 400 (0, 0)) (0, 0) (0, 1700)).2 :=
  script_edge false 1000 400 300 (0, 0) (0, 0) (by decide)

/-- Round toward the closer whole endnote cell and prefer the larger indent on a tie. -/
def endnoteFirst (span body cell : Nat) : Nat :=
  let target := span - body - body
  if target < cell then cell else
  let spare := target % cell
  let lower := target - spare
  if spare > cell - spare ∧ lower + cell ≤ span then lower + cell else lower

/-- Shorten later lines while preserving the end of the first line. -/
def endnoteLine (span first cell : Nat) (later single : Bool) : Option (Nat × Nat) :=
  let extra := if later then (if single then cell else cell + cell) else 0
  if cell = 0 ∨ span < first ∨ first ≤ extra then none
  else some (first - extra, span - (first - extra))

/-- The first endnote measure fits a positive whole number of cells. -/
theorem endnote_cells (span body cell : Nat) (positive : 0 < cell) (fits : cell ≤ span) :
    cell ≤ endnoteFirst span body cell ∧ endnoteFirst span body cell ≤ span ∧
      cell ∣ endnoteFirst span body cell := by
  let target := span - body - body
  have decompose := Nat.div_add_mod target cell
  have small := Nat.mod_lt target positive
  have bound : target ≤ span := by unfold target; omega
  unfold endnoteFirst
  by_cases narrow : target < cell
  · unfold target at narrow
    simp [narrow, fits]
  have full := Nat.mul_le_mul_left cell (Nat.div_pos (Nat.le_of_not_lt narrow) positive)
  rw [Nat.mul_one] at full
  unfold target at narrow decompose small bound full
  simp only [narrow, ↓reduceIte]
  split
  · refine ⟨by omega, by omega, target / cell + 1, ?_⟩
    rw [Nat.mul_succ]
    unfold target
    omega
  · exact ⟨by omega, by omega, target / cell, by unfold target; omega⟩

/-- The first line in Figure 249 has 53 cells. -/
private theorem endnote_cells_witness :
    7 ≤ endnoteFirst 387 9 7 ∧ endnoteFirst 387 9 7 ≤ 387 ∧ 7 ∣ endnoteFirst 387 9 7 :=
  endnote_cells 387 9 7 (by decide) (by decide)

/-- Continuing the note keeps the last cell flush with the edge of the column. -/
theorem endnote_indent (span first cell extra : Nat) (single : Bool)
    (indent : extra = if single then cell else cell + cell)
    (positive : 0 < cell) (room : extra < first) (fits : first ≤ span) :
    endnoteLine span first cell true single = some (first - extra, span - first + extra) ∧
      first - extra + (span - first + extra) = span := by
  unfold endnoteLine
  simp only [↓reduceIte, ← indent]
  rw [ite_eq_right (by omega)]
  have length : span - (first - extra) = span - first + extra := by omega
  exact ⟨by rw [length], by omega⟩

/-- A 52-cell note can continue with one additional cell of indent. -/
private theorem endnote_indent_witness :
    endnoteLine 387 364 7 true true = some (364 - 7, 387 - 364 + 7) ∧
      364 - 7 + (387 - 364 + 7) = 387 :=
  endnote_indent 387 364 7 7 true rfl (by decide) (by decide) (by decide)

/-- Reject a measure that cannot retain one cell after indentation. -/
theorem endnote_room (span first cell : Nat) (later single : Bool) :
    endnoteLine span first cell later single = none ↔
      cell = 0 ∨ span < first ∨ first ≤ (if later then (if single then cell else cell + cell) else 0) := by
  cases later <;> cases single <;> simp [endnoteLine] <;> omega

/-- Two cells of indent leave no text on a two-cell continuation. -/
private theorem endnote_room_witness :
    endnoteLine 387 14 7 true false = none ↔
      7 = 0 ∨ 387 < 14 ∨ 14 ≤ (if true then (if false then 7 else 7 + 7) else 0) :=
  endnote_room 387 14 7 true false

/-- Put the unused part of the reservation before a final fragment or after an interior fragment. -/
def endnoteSlack (last : Bool) (total em gap : Nat) : Nat × Nat :=
  let free := span em (coveringLines total em gap) gap - total
  if last then (free, 0) else (0, free)

/-- The text and the two spaces exhaust the smallest whole reservation. -/
theorem endnote_reservation (last : Bool) (total em gap : Nat)
    (positive : 0 < total) (cell : 0 < em) :
    (endnoteSlack last total em gap).1 + total + (endnoteSlack last total em gap).2 =
      span em (coveringLines total em gap) gap ∧
    span em (coveringLines total em gap - 1) gap < total := by
  have enough := (covers_exactly total em gap (coveringLines total em gap) positive cell).mp (by omega)
  have lower := (covers_exactly total em gap (coveringLines total em gap - 1) positive cell).mpr
  have rows : 0 < coveringLines total em gap := Nat.succ_pos _
  cases last <;> simp only [endnoteSlack, Bool.false_eq_true, ↓reduceIte] <;> omega

/-- Two 7-point lines with a 4-point gap fit in two body rows. -/
private theorem endnote_reservation_witness :
    (endnoteSlack true 18 9 8).1 + 18 + (endnoteSlack true 18 9 8).2 =
      span 9 (coveringLines 18 9 8) 8 ∧
    span 9 (coveringLines 18 9 8 - 1) 8 < 18 :=
  endnote_reservation true 18 9 8 (by decide) (by decide)

/-- Moving an endnote to the column foot transfers all spare space to the gap before it. -/
theorem endnote_edges (total em gap : Nat) :
    (endnoteSlack false total em gap).1 = 0 ∧
    (endnoteSlack true total em gap).2 = 0 ∧
    (endnoteSlack true total em gap).1 = (endnoteSlack false total em gap).2 := by
  simp [endnoteSlack]

/-- Figure 250 exchanges the two gaps at the column boundary. -/
private theorem endnote_edges_witness :
    (endnoteSlack false 18 9 8).1 = 0 ∧
    (endnoteSlack true 18 9 8).2 = 0 ∧
    (endnoteSlack true 18 9 8).1 = (endnoteSlack false 18 9 8).2 :=
  endnote_edges 18 9 8

/-- A centered vertical heading retains both margins after translation to the page. -/
theorem heading_cell (room gap depth : Nat) (edge inline : Int)
    (positive : 0 < depth) (fits : depth ≤ room) :
    ∃ lead, headingLeading room gap depth [] = some lead ∧
      onPage true depth (edge - lead - depth, inline) (0, 0) (0, 0) =
        (edge - lead, inline) ∧
      onPage true depth (edge - lead - depth, inline) (0, 0) (-(depth : Int), 0) =
        (edge - room + (room - depth - lead : Nat), inline) ∧
      lead ≤ room - depth - lead ∧ room - depth - lead ≤ lead + 1 := by
  refine ⟨(room - depth) / 2, ?_, ?_⟩
  · simpa using centered_heading room gap depth [] positive rfl (by simpa using fits)
  · simp [onPage]
    all_goals omega

/-- The smaller type leaves four points to each side inside a sixteen-point reservation. -/
private theorem heading_cell_witness :
    ∃ lead, headingLeading 16 0 8 [] = some lead ∧
      onPage true 8 ((48 : Int) - lead - 8, 0) (0, 0) (0, 0) = ((48 : Int) - lead, 0) ∧
      onPage true 8 ((48 : Int) - lead - 8, 0) (0, 0) (-8, 0) =
        ((48 : Int) - 16 + (16 - 8 - lead : Nat), 0) ∧
      lead ≤ 16 - 8 - lead ∧ 16 - 8 - lead ≤ lead + 1 :=
  heading_cell 16 0 8 48 0 (by decide) (by decide)

/-- The last column on the odd page, counting columns and page indices from zero. -/
def sideColumn (limit cols mark : Nat) : Option Nat :=
  let page := mark / cols
  let dest := (page + page % 2) * cols + (cols - 1)
  if 0 < cols ∧ dest ≤ limit then some dest else none

/-- The last column of the first odd physical page at or after the mark is unique. -/
theorem sidenote_column (limit cols mark dest : Nat) (h : 0 < cols) :
    sideColumn limit cols mark = some dest ↔
      dest ≤ limit ∧ dest % cols = cols - 1 ∧ (dest / cols) % 2 = 0 ∧
        mark / cols ≤ dest / cols ∧ dest / cols ≤ mark / cols + 1 := by
  have small : cols - 1 < cols := by omega
  have base : (cols - 1) / cols = 0 := Nat.div_eq_of_lt small
  have atPage (n : Nat) : (n * cols + (cols - 1)) / cols = n := by
    rw [Nat.add_comm, Nat.add_mul_div_right _ _ h, base, Nat.zero_add]
  have atEnd (n : Nat) : (n * cols + (cols - 1)) % cols = cols - 1 := by
    rw [Nat.add_comm, Nat.add_mul_mod_self_right, Nat.mod_eq_of_lt small]
  unfold sideColumn
  dsimp only
  constructor
  · intro eq
    split at eq
    · rename_i ok
      cases eq
      rw [atPage,atEnd]
      omega
    · contradiction
  · rintro ⟨fits,last,odd,lo,hi⟩
    have page : mark / cols + mark / cols % 2 = dest / cols := by omega
    have endpoint : dest / cols * cols + (cols - 1) = dest := by
      rw [← last,Nat.mul_comm,Nat.add_comm,Nat.mod_add_div]
    rw [page,endpoint,ite_eq_left ⟨h,fits⟩]

/-- A reference on the second page of a two-column book leads to page three. -/
private theorem sidenote_column_witness :
    sideColumn 5 2 2 = some 5 ↔
      5 ≤ 5 ∧ 5 % 2 = 2 - 1 ∧ (5 / 2) % 2 = 0 ∧ 2 / 2 ≤ 5 / 2 ∧ 5 / 2 ≤ 2 / 2 + 1 :=
  sidenote_column 5 2 2 5 (by decide)

/-- Split a spread's lines in reading order after reserving the body and its gap. -/
def sideBand (free used gap : Nat) (pending fresh : List Nat) : List Nat × List Nat :=
  let ds := pending ++ fresh
  let n := reserveNotes true free used gap ds
  (ds.take n, ds.drop n)

/-- Left edges of a line and its thin separator, measured from the column's left edge. -/
def sideEdge (depth : Nat) (later : List Nat) : Nat × Nat :=
  let x := bandCost false later
  (x, x + depth + (depth + 1) / 2 + 1)

/-- Carry the remaining lines before taking any new mark on the following spread. -/
theorem sidenote_order (free used gap : Nat) (pending fresh : List Nat)
    (positive : (pending ++ fresh).all (fun d => decide (0 < d)) = true)
    (short : free - (used + if used = 0 then 0 else gap) < bandCost true pending) :
    (let (here,rest) := sideBand free used gap pending fresh
     here.length < pending.length ∧ here ++ rest = pending ++ fresh ∧
       here = pending.take here.length ∧ rest = pending.drop here.length ++ fresh) := by
  dsimp only [sideBand]
  rw [show reserveNotes true free used gap (pending ++ fresh) =
      notePrefix true (free - (used + if used = 0 then 0 else gap)) (pending ++ fresh)
    from reserved_note_prefix true free used gap (pending ++ fresh) positive]
  obtain ⟨h, first, after⟩ := carry_first _ pending fresh short
  simp only [List.length_take, List.length_append, Nat.min_eq_left (by omega :
    notePrefix true (free - (used + if used = 0 then 0 else gap)) (pending ++ fresh) ≤
    pending.length + fresh.length)]
  exact ⟨h, List.take_append_drop _ _, first, after⟩

/-- A spread with no body text makes progress whenever the next line fits. -/
theorem sidenote_progress (free gap d : Nat) (rest : List Nat)
    (positive : (d :: rest).all (fun k => decide (0 < k)) = true)
    (fits : noteCost true d ≤ free) :
    (sideBand free 0 gap (d :: rest) []).2.length < (d :: rest).length := by
  have h := (maximal_note_prefix true free 1 (d :: rest) (by simp)).mpr
    (by simpa [bandCost] using fits)
  simp [sideBand,reserved_note_prefix _ _ _ _ _ positive]
  omega

/-- The separator takes one unit and the last note line ends at the left edge. -/
theorem sidenote_rule (depth : Nat) (later : List Nat) :
    (sideEdge depth later).2 + 1 = bandCost true (depth :: later) ∧
    (sideEdge depth later).1 = bandCost false later ∧ (sideEdge depth []).1 = 0 := by
  simp [sideEdge,bandCost,noteCost]
  omega

/-- Only the first pending line fits when one body line leaves 20 units. -/
private theorem sidenote_order_witness :
    let (here,rest) := sideBand 30 10 0 [7,7] [5]
    here.length < [7,7].length ∧ here ++ rest = [7,7] ++ [5] ∧
      here = [7,7].take here.length ∧ rest = [7,7].drop here.length ++ [5] :=
  sidenote_order 30 10 0 [7,7] [5] (by decide) (by decide)

/-- A 7-unit line, gap and rule fit exactly in 13 units. -/
private theorem sidenote_progress_witness :
    (sideBand 13 0 8 [7,7] []).2.length < [7,7].length :=
  sidenote_progress 13 8 7 [7] (by decide) (by decide)

/-- Two 7-unit lines and their separator use 24 units. -/
private theorem sidenote_rule_witness :
    (sideEdge 7 [7]).2 + 1 = bandCost true [7,7] ∧
    (sideEdge 7 [7]).1 = bandCost false [7] ∧ (sideEdge 7 []).1 = 0 :=
  sidenote_rule 7 [7]

/-- Place a forced break's excess in the first column of the following page. -/
def sideOverflow (limit cols mark : Nat) : Option Nat :=
  let first := (mark / cols + 1) * cols
  if 0 < cols ∧ first ≤ limit then some first else none

/-- An overflow skips the unfilled columns, with no exception for the even page. -/
theorem sidenote_overflow (limit cols mark dest : Nat) (positive : 0 < cols) :
    sideOverflow limit cols mark = some dest ↔
      dest ≤ limit ∧ dest % cols = 0 ∧ dest / cols = mark / cols + 1 := by
  unfold sideOverflow
  simp only [positive, true_and]
  split
  · rename_i fits
    constructor
    · intro h
      cases Option.some.inj h
      exact ⟨fits,Nat.mul_mod_left _ _,Nat.mul_div_cancel _ positive⟩
    · rintro ⟨_,first,p⟩
      have rem := Nat.div_add_mod dest cols
      rw [first, p, Nat.mul_comm cols _, Nat.add_zero] at rem
      exact congrArg some rem
  · rename_i large
    constructor
    · simp
    · rintro ⟨fits,first,p⟩
      have rem := Nat.div_add_mod dest cols
      rw [first, p, Nat.mul_comm cols _, Nat.add_zero] at rem
      exact (large (rem ▸ fits)).elim

/-- The surplus follows the notes, including in a column with no body. -/
def sideSpace (remaining used gap : Nat) : Option Nat :=
  let before := if used = 0 then 0 else gap
  if used + before ≤ remaining then some (remaining - before - used) else none

/-- A separator abuts the minimum gap and the final note keeps the whole surplus. -/
theorem sidenote_surplus (free used gap depth surplus : Nat) (later : List Nat)
    (fits : bandCost true (depth :: later) ≤ free) :
    sideSpace (free - bandCost true (depth :: later)) used gap = some surplus ↔
      surplus + (sideEdge depth later).2 + 1 + used + (if used = 0 then 0 else gap) = free := by
  have edge := (sidenote_rule depth later).1
  unfold sideSpace
  by_cases h : used = 0 <;> simp [h] <;> omega

/-- In two columns the first column on the even page sends excess to column four. -/
private theorem sidenote_overflow_witness :
    sideOverflow 4 2 2 = some 4 ↔ 4 ≤ 4 ∧ 4 % 2 = 0 ∧ 4 / 2 = 2 / 2 + 1 :=
  sidenote_overflow 4 2 2 4 (by decide)

/-- One body line and one note after a gap leave seven units at the left edge. -/
private theorem sidenote_surplus_witness :
    sideSpace (32 - bandCost true (7 :: [])) 10 2 = some 7 ↔
      7 + (sideEdge 7 []).2 + 1 + 10 + (if 10 = 0 then 0 else 2) = 32 :=
  sidenote_surplus 32 10 2 7 7 [] (by decide)

/-- A carried note fits beside a table exactly when its separator clears the reserved rows. -/
theorem sidenote_table (free table gap depth : Nat) (later localRows : List Nat)
    (occupied : 0 < table) :
    (sideBand free table gap (depth :: later) localRows).1 ≠ [] ↔
      table + gap + noteCost true depth ≤ free := by
  have used : table ≠ 0 := by omega
  simp only [sideBand, List.cons_append, reserveNotes, note_clearance, used, ite_false]
  split <;> simp_all <;> omega

/-- A table filling both slots of the third page leaves no room for a five-unit note. -/
private theorem sidenote_table_witness :
    (sideBand 17 17 1 [5] []).1 ≠ [] ↔ 17 + 1 + noteCost true 5 ≤ 17 :=
  sidenote_table 17 17 1 5 [] [] (by decide)

/-- The first line on a page needs no preceding gap, even when it continues a note. -/
def parallelRoom (first : Bool) (free gap depth : Nat) : Option Nat :=
  let cost := (if first then 0 else gap) + depth
  if cost ≤ free then some (free - cost) else none

/-- Greedy packing stops before the first line whose full cost exceeds the remaining extent. -/
def parallelCount (first : Bool) (free : Nat) : List (Nat × Nat) → Nat
  | [] => 0
  | (gap,depth) :: rows =>
    match parallelRoom first free gap depth with
    | none => 0
    | some left => 1 + parallelCount false left rows

/-- Minimum block extent of a run of lines, with a gap only between adjacent lines. -/
def parallelCost (first : Bool) : List (Nat × Nat) → Nat
  | [] => 0
  | (gap,depth) :: rows =>
    (if first then depth else gap + depth) + parallelCost false rows

/-- A line fits exactly when its last edge does, with the gap absent only at the start. -/
theorem parallel_room (first : Bool) (free gap depth left : Nat) :
    parallelRoom first free gap depth = some left ↔
      free = left + depth + (if first then 0 else gap) := by
  cases first <;> simp [parallelRoom] <;> omega

/-- A gap of three is suppressed before a carried first line. -/
private theorem parallel_room_witness :
    parallelRoom true 5 3 5 = some 0 ↔ 5 = 0 + 5 + (if true then 0 else 3) :=
  parallel_room true 5 3 5 0

/-- The largest fitting prefix is determined by the sum of depths and internal gaps. -/
theorem parallel_prefix (rows : List (Nat × Nat)) (first : Bool) (free count : Nat)
    (present : count ≤ rows.length) :
    count ≤ parallelCount first free rows ↔ parallelCost first (rows.take count) ≤ free := by
  induction rows generalizing first free count with
  | nil => simp [parallelCount,parallelCost] at *
           exact present
  | cons item rows ih =>
    obtain ⟨gap,depth⟩ := item
    cases count with
    | zero => simp [parallelCost]
    | succ n =>
      simp only [List.length_cons,Nat.succ_le_succ_iff] at present
      simp only [List.take_succ_cons,parallelCost,parallelCount]
      cases room : parallelRoom first free gap depth with
      | none =>
        simp only [parallelRoom] at room
        split at room <;> cases first <;> simp_all <;> omega
      | some left =>
        have cost := (parallel_room _ _ _ _ _).mp room
        have tail := ih false left n present
        cases first <;> simp at cost ⊢ <;> omega

/-- Both lines fit exactly with one internal gap. -/
private theorem parallel_prefix_witness :
    2 ≤ parallelCount true 6 [(3,2),(1,3)] ↔
      parallelCost true ([(3,2),(1,3)].take 2) ≤ 6 :=
  parallel_prefix [(3,2),(1,3)] true 6 2 (by decide)

/-- Retain every line in order and advance whenever the first pending line fits an empty page. -/
theorem parallel_carry (gap depth limit : Nat) (pending localRows : List (Nat × Nat))
    (fits : depth ≤ limit) :
    (let rows := (gap,depth) :: (pending ++ localRows)
     let n := parallelCount true limit rows
     0 < n ∧ (rows.take n ++ rows.drop n = rows) ∧ (rows.drop n).length < rows.length) := by
  dsimp only
  have progress := (parallel_prefix ((gap,depth) :: (pending ++ localRows)) true limit 1 (by simp)).mpr
    (by simp [parallelCost,fits])
  refine ⟨progress,List.take_append_drop ..,?_⟩
  simp only [List.length_drop,List.length_cons]
  omega

/-- Only the carried line fits before the local note. -/
private theorem parallel_carry_witness :
    let rows := (1,4) :: ([] ++ [(2,3)])
    let n := parallelCount true 6 rows
    0 < n ∧ (rows.take n ++ rows.drop n = rows) ∧ (rows.drop n).length < rows.length :=
  parallel_carry 1 4 6 [] [(2,3)] (by decide)

/-- A carried line aims at the start of its new page.
A new note keeps the reference offset on its own page. -/
def parallelTarget (source page target : Nat) : Nat :=
  if source = page then target else 0

/-- The prior shift gives the lower bound and the packed suffix gives the upper bound. -/
def parallelStart (packed shift slack target : Nat) : Nat :=
  min (max target (packed + shift)) (packed + slack)

/-- Continued and local notes choose separate targets. -/
theorem parallel_target (source page target : Nat) :
    parallelTarget source page target = target ↔ source = page ∨ target = 0 := by
  unfold parallelTarget
  split <;> omega

/-- A carried line on page two forgets an offset of four on page one. -/
private theorem parallel_target_witness :
    parallelTarget 1 2 4 = 4 ↔ 1 = 2 ∨ 4 = 0 :=
  parallel_target 1 2 4

/-- The result is the closest position to the target that preserves all required gaps. -/
theorem parallel_nearest (packed shift slack target alternative : Nat)
    (before : packed + shift ≤ alternative) (after : alternative ≤ packed + slack) :
    (let start := parallelStart packed shift slack target
     packed + shift ≤ start ∧ start ≤ packed + slack ∧
       start - target + (target - start) ≤ alternative - target + (target - alternative)) := by
  simp only [parallelStart]
  omega

/-- A target near the end moves back so that the following lines still fit. -/
private theorem parallel_nearest_witness :
    let start := parallelStart 3 1 4 9
    3 + 1 ≤ start ∧ start ≤ 3 + 4 ∧
      start - 9 + (9 - start) ≤ 5 - 9 + (9 - 5) :=
  parallel_nearest 3 1 4 9 5 (by decide) (by decide)

/-- Track the forward displacement of each line from the fully packed positions. -/
def parallelForward (shift : Nat) : List (Nat × Nat) → List Nat
  | [] => []
  | (packed,target) :: rest =>
    let required := max shift (target - packed)
    required :: parallelForward required rest

/-- Work backwards from the end and limit the shift by the next line's shift. -/
def parallelBackward (slack : Nat) : List Nat → List Nat
  | [] => []
  | requested :: rest =>
    let later := parallelBackward slack rest
    min requested (later.headD slack) :: later

/-- Compute each displacement in one forward scan using the slack of the whole page. -/
def parallelShifts (slack shift : Nat) : List (Nat × Nat) → List Nat
  | [] => []
  | (packed,target) :: rest =>
    let applied := parallelStart packed shift slack target - packed
    applied :: parallelShifts slack applied rest

/-- The backward pass preserves the smaller of the incoming shift and the page slack. -/
private theorem parallel_limit (slack shift : Nat) (rows : List (Nat × Nat)) :
    min shift slack ≤ (parallelBackward slack (parallelForward shift rows)).headD slack ∧
      (parallelBackward slack (parallelForward shift rows)).headD slack ≤ slack := by
  induction rows generalizing shift with
  | nil => simp [parallelForward,parallelBackward]; omega
  | cons item rows ih =>
    obtain ⟨packed,target⟩ := item
    have bound := ih (max shift (target - packed))
    simp only [parallelForward,parallelBackward,List.headD_cons]
    omega

/-- For any length of input the scan agrees with forward alignment followed by backward correction. -/
theorem parallel_passes (slack shift : Nat) (rows : List (Nat × Nat)) :
    parallelShifts slack (min shift slack) rows =
      parallelBackward slack (parallelForward shift rows) := by
  induction rows generalizing shift with
  | nil => rfl
  | cons item rows ih =>
    obtain ⟨packed,target⟩ := item
    have bound := parallel_limit slack (max shift (target - packed)) rows
    have first : parallelStart packed (min shift slack) slack target - packed =
        min (max shift (target - packed)) slack := by
      unfold parallelStart
      omega
    simp only [parallelShifts,parallelForward,parallelBackward,first]
    rw [List.cons.injEq]
    refine ⟨?_,ih _⟩
    omega

/-- Both notes move when the last target would place a line beyond the page. -/
private theorem parallel_passes_witness :
    parallelShifts 4 (min 0 4) [(0,7),(3,9)] =
      parallelBackward 4 (parallelForward 0 [(0,7),(3,9)]) :=
  parallel_passes 4 0 [(0,7),(3,9)]

/-- Overflowing a fully packed page leaves all its lines at the earliest legal positions. -/
theorem parallel_packed (rows : List (Nat × Nat)) :
    parallelShifts 0 0 rows = List.replicate rows.length 0 := by
  induction rows with
  | nil => rfl
  | cons item rows ih =>
    obtain ⟨packed,target⟩ := item
    have fixed : parallelStart packed 0 0 target = packed := by unfold parallelStart; omega
    simp only [parallelShifts,fixed,Nat.sub_self,ih,List.length_cons,List.replicate_succ]

/-- A third line that must move to another page leaves the first two lines packed. -/
private theorem parallel_packed_witness :
    parallelShifts 0 0 [(0,2),(3,6)] = List.replicate 2 0 :=
  parallel_packed [(0,2),(3,6)]

/-- A carried line cannot return to the preceding spread.
Page one is the only spread with a single leaf. -/
def parallelLeaves (limit previous reference : Nat) : Option (Nat × Nat) :=
  let next := max reference (previous + 1)
  if next > limit then none
  else if next = 1 then some (1,1)
  else
    let even := next - next % 2
    if even + 1 ≤ limit then some (even,even + 1) else none

/-- An opening page stands alone and every later spread starts on an even page. -/
theorem parallel_leaves (limit previous reference first last : Nat)
    (closed : previous = 0 ∨ previous % 2 = 1)
    (selected : parallelLeaves limit previous reference = some (first,last)) :
    previous < first ∧ first ≤ max reference (previous + 1) ∧
      max reference (previous + 1) ≤ last ∧ last ≤ limit ∧ last % 2 = 1 ∧
      ((first = 1 ∧ last = 1) ∨ (first % 2 = 0 ∧ last = first + 1)) := by
  simp only [parallelLeaves] at selected
  split at selected
  · contradiction
  · split at selected
    · simp only [Option.some.injEq,Prod.mk.injEq] at selected
      omega
    · split at selected
      · simp only [Option.some.injEq,Prod.mk.injEq] at selected
        omega
      · contradiction

/-- A mark on page three permits a note on page two of the same spread. -/
private theorem parallel_leaves_witness :
    1 < 2 ∧ 2 ≤ max 3 (1 + 1) ∧ max 3 (1 + 1) ≤ 3 ∧ 3 ≤ 7 ∧ 3 % 2 = 1 ∧
      ((2 = 1 ∧ 3 = 1) ∨ (2 % 2 = 0 ∧ 3 = 2 + 1)) :=
  parallel_leaves 7 1 3 2 3 (by decide) (by decide)

/-- The opening and last representable page fit for every odd machine limit. -/
theorem parallel_limit_reached (limit previous reference : Nat)
    (odd : limit % 2 = 1) (valid : reference ≤ limit) :
    parallelLeaves limit previous reference = none ↔ limit ≤ previous := by
  simp only [parallelLeaves]
  split
  · simp; omega
  · split
    · simp; omega
    · split <;> simp <;> omega

/-- Continuing past the largest representable page cannot wrap to page zero. -/
private theorem parallel_limit_reached_witness :
    parallelLeaves 7 7 6 = none ↔ 7 ≤ 7 :=
  parallel_limit_reached 7 7 6 (by decide) (by decide)

/-- The first leaf must take at least the prefix that cannot fit on the last leaf. -/
def parallelCut (localRows front required : Nat) : Nat :=
  max (min localRows front) required

/-- Choose the nearest feasible split in reference order.
Each unit of distance moves one line across the binding. -/
theorem parallel_cut (localRows front required alternative : Nat)
    (suffixFits : required ≤ alternative) (prefixFits : alternative ≤ front) :
    (let cut := parallelCut localRows front required
     required ≤ cut ∧ cut ≤ front ∧
       cut - localRows + (localRows - cut) ≤ alternative - localRows + (localRows - alternative)) := by
  simp only [parallelCut]
  omega

/-- A single line crosses to the first leaf when the last leaf is one line short. -/
private theorem parallel_cut_witness :
    (let cut := parallelCut 0 2 1
     1 ≤ cut ∧ cut ≤ 2 ∧ cut - 0 + (0 - cut) ≤ 2 - 0 + (0 - 2)) :=
  parallel_cut 0 2 1 2 (by decide) (by decide)

/-- A note moved to the preceding leaf seeks its last edge.
Overflow over the entire spread packs both leaves from their starting edges. -/
def parallelLeafTarget (packed : Bool) (source page target stop : Nat) : Nat :=
  if packed || source < page then 0
  else if source > page then stop
  else target

/-- The two carry directions and the unshifted case have different targets. -/
theorem parallel_leaf_target (source page target stop : Nat) :
    parallelLeafTarget true source page target stop = 0 ∧
      parallelLeafTarget false source page target stop =
        if page < source then stop else parallelTarget source page target := by
  simp [parallelLeafTarget,parallelTarget]
  split <;> split <;> first | rfl | omega | (split <;> first | rfl | omega)

/-- The reference on the later leaf pulls its note toward the binding. -/
private theorem parallel_leaf_target_witness :
    parallelLeafTarget true 3 2 7 10 = 0 ∧
      parallelLeafTarget false 3 2 7 10 = if 2 < 3 then 10 else parallelTarget 3 2 7 :=
  parallel_leaf_target 3 2 7 10

/-- Transfer each gap to the line that precedes it when scanning from the last edge. -/
def parallelRetreat (following : Nat) : List (Nat × Nat) → List (Nat × Nat)
  | [] => []
  | (gap,depth) :: rows => (following,depth) :: parallelRetreat gap rows

/-- The backward scan retains one measurement for every line. -/
private theorem retreat_length (rows : List (Nat × Nat)) (gap : Nat) :
    (parallelRetreat gap rows).length = rows.length := by
  induction rows generalizing gap with
  | nil => rfl
  | cons item rows ih => simp [parallelRetreat,ih]

/-- Earlier measurements do not change the suffix that has already been measured. -/
private theorem retreat_take (rows : List (Nat × Nat)) (gap n : Nat) :
    (parallelRetreat gap rows).take n = parallelRetreat gap (rows.take n) := by
  induction rows generalizing gap n with
  | nil => simp [parallelRetreat]
  | cons item rows ih =>
    cases n <;> simp [parallelRetreat,ih]

/-- Appending a last line consumes its depth and its gap if it follows another line. -/
private theorem parallel_last (rows : List (Nat × Nat)) (gap depth : Nat) (first : Bool) :
    parallelCost first (rows ++ [(gap,depth)]) =
      parallelCost first rows + depth + (if first && rows.isEmpty then 0 else gap) := by
  induction rows generalizing first with
  | nil => cases first <;> simp [parallelCost] <;> omega
  | cons item rows ih =>
    obtain ⟨g,d⟩ := item
    simp [parallelCost,ih]
    omega

/-- Measuring backwards gives the same total with the external gap at the other end. -/
private theorem retreat_cost (rows : List (Nat × Nat)) (gap : Nat) :
    parallelCost false (parallelRetreat gap rows) =
      parallelCost true rows.reverse + (if rows.isEmpty then 0 else gap) := by
  induction rows generalizing gap with
  | nil => simp [parallelCost,parallelRetreat]
  | cons item rows ih =>
    obtain ⟨g,d⟩ := item
    simp [parallelRetreat,parallelCost,ih,parallel_last]
    split <;> omega

/-- The prefix that cannot fit on the last leaf stays on the first one. -/
def parallelRequired (room : Nat) (rows : List (Nat × Nat)) : Nat :=
  rows.length - parallelCount false room (parallelRetreat 0 rows.reverse)

/-- A proposed split leaves a fitting suffix exactly when it preserves the required prefix. -/
theorem parallel_suffix (room kept : Nat) (rows : List (Nat × Nat)) (existsCut : kept ≤ rows.length) :
    parallelRequired room rows ≤ kept ↔ parallelCost true (rows.drop kept) ≤ room := by
  have fits := parallel_prefix (parallelRetreat 0 rows.reverse) false room (rows.length - kept)
    (by rw [retreat_length,List.length_reverse]; omega)
  rw [retreat_take,← List.reverse_drop,retreat_cost,List.reverse_reverse] at fits
  simp at fits
  unfold parallelRequired
  omega

/-- Only the later gap counts when two of three lines stay together on the last leaf. -/
private theorem parallel_suffix_witness :
    parallelRequired 9 [(2,6),(7,3),(1,5)] ≤ 1 ↔
      parallelCost true ([(2,6),(7,3),(1,5)].drop 1) ≤ 9 :=
  parallel_suffix 9 1 [(2,6),(7,3),(1,5)] (by decide)

/-- The packed prefix counts only supplied rows. -/
private theorem parallel_count_bound (rows : List (Nat × Nat)) (room : Nat) (first : Bool) :
    parallelCount first room rows ≤ rows.length := by
  induction rows generalizing room first with
  | nil => simp [parallelCount]
  | cons item rows ih =>
    obtain ⟨gap,depth⟩ := item
    simp only [parallelCount,List.length_cons]
    split
    · omega
    · next left _ => have := ih left false; omega

/-- Split at the closest legal boundary between leaves after packing in both directions. -/
def parallelSplit (room localRows : Nat) (rows : List (Nat × Nat)) : Nat :=
  parallelCut localRows (parallelCount true room rows) (parallelRequired room rows)

/-- Whenever both leaves can hold the notes, the selected split fits and moves the fewest lines. -/
theorem parallel_spread (room localRows alternative : Nat) (rows : List (Nat × Nat))
    (supplied : alternative ≤ rows.length)
    (first : parallelCost true (rows.take alternative) ≤ room)
    (last : parallelCost true (rows.drop alternative) ≤ room) :
    (let cut := parallelSplit room localRows rows
     cut ≤ rows.length ∧ parallelCost true (rows.take cut) ≤ room ∧
       parallelCost true (rows.drop cut) ≤ room ∧
       cut - localRows + (localRows - cut) ≤ alternative - localRows + (localRows - alternative)) := by
  have front := (parallel_prefix rows true room alternative supplied).mpr first
  have back := (parallel_suffix room alternative rows supplied).mpr last
  obtain ⟨a,b,closest⟩ := parallel_cut localRows _ _ alternative back front
  have bound := Nat.le_trans b (parallel_count_bound rows room true)
  exact ⟨bound,(parallel_prefix rows true room _ bound).mp b,
    (parallel_suffix room _ rows bound).mp a,closest⟩

/-- The later leaf cannot hold both lines, so the line of depth six moves first. -/
private theorem parallel_spread_witness :
    (let cut := parallelSplit 10 0 [(3,6),(1,5)]
     cut ≤ [(3,6),(1,5)].length ∧ parallelCost true ([(3,6),(1,5)].take cut) ≤ 10 ∧
       parallelCost true ([(3,6),(1,5)].drop cut) ≤ 10 ∧
       cut - 0 + (0 - cut) ≤ 1 - 0 + (0 - 1)) :=
  parallel_spread 10 0 1 [(3,6),(1,5)] (by decide) (by decide) (by decide)

/-- Count whole cells with no letter spacing or trailing gap. -/
def parallelMeasure (limit cell characters : Nat) : Option Nat :=
  if 0 < cell ∧ 0 < characters ∧ cell * characters ≤ limit then some (cell * characters)
  else none

/-- Short lines and long lines use the same integral measure. -/
theorem parallel_measure (limit cell characters width : Nat) :
    parallelMeasure limit cell characters = some width ↔
      0 < cell ∧ 0 < characters ∧ width = cell * characters ∧ width ≤ limit := by
  unfold parallelMeasure
  split <;> simp <;> omega

/-- Twenty-five cells remain possible beyond the usual range. -/
private theorem parallel_measure_witness :
    parallelMeasure 200 8 25 = some 200 ↔
      0 < 8 ∧ 0 < 25 ∧ 200 = 8 * 25 ∧ 200 ≤ 200 :=
  parallel_measure 200 8 25 200

/-- Round an odd half cell up to the next coordinate. -/
def parallelGap (noteCell : Nat) : Nat :=
  (noteCell + 1) / 2

/-- The default gap is the smallest whole unit count that covers half a cell. -/
theorem parallel_gap (cell candidate : Nat) :
    cell ≤ 2 * parallelGap cell ∧
    (cell ≤ 2 * candidate ↔ parallelGap cell ≤ candidate) := by
  unfold parallelGap
  omega

/-- Three units cannot cover half of a seven-unit cell. -/
private theorem parallel_gap_witness :
    7 ≤ 2 * parallelGap 7 ∧ (7 ≤ 2 * 3 ↔ parallelGap 7 ≤ 3) :=
  parallel_gap 7 3

/-- An explicit space between notes replaces the current line gap. -/
def parallelSpacing (line : Nat) (between : Option Nat) : Nat :=
  between.getD line

/-- A change of line gap affects the fallback even for dense notes. -/
theorem parallel_spacing (line gap : Nat) :
    parallelSpacing line none = line ∧ parallelSpacing line (some gap) = gap := by
  exact ⟨rfl,rfl⟩

/-- A two-unit line gap and a five-unit space between notes. -/
private theorem parallel_spacing_witness :
    parallelSpacing 2 none = 2 ∧ parallelSpacing 2 (some 5) = 5 :=
  parallel_spacing 2 5

/-- The clearance uses body ems unless the caller supplies the distance. -/
def parallelReservation (limit body cell measure : Nat) (clearance : Option Nat) : Option Nat :=
  let total := measure + clearance.getD (body + body)
  if cell < body ∧ total ≤ limit then some total else none

/-- A band with the recommended clearance consumes two body ems beyond its measure. -/
theorem parallel_default (limit body cell measure width : Nat) :
    parallelReservation limit body cell measure none = some width ↔
      cell < body ∧ width = measure + 2 * body ∧ width ≤ limit := by
  simp only [parallelReservation,Option.getD]
  split <;> simp <;> omega

/-- Fifteen seven-unit cells and two nine-unit body cells. -/
private theorem parallel_default_witness :
    parallelReservation 123 9 7 105 none = some 123 ↔
      7 < 9 ∧ 123 = 105 + 2 * 9 ∧ 123 ≤ 123 :=
  parallel_default 123 9 7 105 123

/-- Explicit clearance does not require twice the body cell to fit. -/
theorem parallel_clearance (limit body cell measure gap width : Nat) :
    parallelReservation limit body cell measure (some gap) = some width ↔
      cell < body ∧ width = measure + gap ∧ width ≤ limit := by
  simp only [parallelReservation,Option.getD]
  split <;> simp <;> omega

/-- A one-cell area can use a zero clearance. -/
private theorem parallel_clearance_witness :
    parallelReservation 9 9 7 7 (some 0) = some 7 ↔
      7 < 9 ∧ 7 = 7 + 0 ∧ 7 ≤ 9 :=
  parallel_clearance 9 9 7 7 0 7

/-- Adding an inline reservation keeps the full block extent.
The combined width must fit in one coordinate. -/
def parallelFrame (limit body depth band : Nat) : Option (Nat × Nat) :=
  if body + band ≤ limit then some (body + band,depth) else none

/-- The note line count never rounds the block extent of the page. -/
theorem parallel_frame (limit body depth band wide high : Nat) :
    parallelFrame limit body depth band = some (wide,high) ↔
      wide = body + band ∧ high = depth ∧ wide ≤ limit := by
  unfold parallelFrame
  split <;> simp <;> omega

/-- Three five-unit lines with two three-unit gaps would exceed the body depth by one. -/
private theorem parallel_frame_witness :
    parallelFrame 95 64 20 31 = some (95,20) ↔ 95 = 64 + 31 ∧ 20 = 20 ∧ 95 ≤ 95 :=
  parallel_frame 95 64 20 31 95 20

/-- A headnote precedes the body.
A horizontal note on the fore-edge precedes the body only on a left page. -/
def parallelBefore (head fore left : Bool) : Bool :=
  head || (fore && left)

/-- The fixed right edge stays after the body even on the verso. -/
theorem parallel_before (page : Nat) :
    parallelBefore true false (spreadSide true page).2 = true ∧
    parallelBefore false false (spreadSide true page).2 = false ∧
    parallelBefore false false (spreadSide false page).2 = false ∧
    (parallelBefore false true (spreadSide false page).2 = true ↔ page % 2 = 0) := by
  simp [parallelBefore,spreadSide]

/-- Page two distinguishes the two horizontal choices. -/
private theorem parallel_before_witness :
    parallelBefore true false (spreadSide true 2).2 = true ∧
    parallelBefore false false (spreadSide true 2).2 = false ∧
    parallelBefore false false (spreadSide false 2).2 = false ∧
    (parallelBefore false true (spreadSide false 2).2 = true ↔ 2 % 2 = 0) :=
  parallel_before 2

/-- Inline origins of the body and the parallel note band. -/
def parallelBands (before : Bool) (body gap measure : Nat) : Nat × Nat :=
  if before then (gap + measure, 0) else (0, body + gap + measure - measure)

/-- The specified clearance separates the areas and the outside edge uses all the space. -/
theorem parallel_bands (before : Bool) (body gap measure text note : Nat)
    (placed : parallelBands before body gap measure = (text,note)) :
    (if before then note + measure + gap = text ∧ note = 0
      else text + body + gap = note ∧ text = 0) ∧
    max (text + body) (note + measure) = body + gap + measure := by
  cases before <;> simp [parallelBands] at placed ⊢ <;> omega

/-- A headnote moves every column by thirty-one units. -/
private theorem parallel_bands_witness :
    (if true then 0 + 15 + 16 = 31 ∧ 0 = 0 else 31 + 64 + 16 = 0 ∧ 31 = 0) ∧
    max (31 + 64) (0 + 15) = 64 + 16 + 15 :=
  parallel_bands true 64 16 15 31 0 (by decide)

/-- Convert a block start into a physical coordinate or recover it from that coordinate. -/
def parallelEdge (vertical : Bool) (limit start depth : Nat) : Option Nat :=
  if start < limit ∧ 0 < depth ∧ depth ≤ limit - start then
    some (if vertical then limit - start - depth else start)
  else none

/-- A placed line fits the common band and the reference can be read back. -/
theorem parallel_edge (vertical : Bool) (limit start depth point : Nat)
    (placed : parallelEdge vertical limit start depth = some point) :
    point + depth ≤ limit ∧ 0 < depth ∧ parallelEdge vertical limit point depth = some start := by
  cases vertical <;> simp only [parallelEdge] at placed ⊢ <;>
    split at placed <;> simp at placed <;> split <;> simp <;> omega

/-- A five-unit vertical note at the left edge starts twelve units plus three from the right. -/
private theorem parallel_edge_witness :
    0 + 5 ≤ 20 ∧ 0 < 5 ∧ parallelEdge true 20 0 5 = some 15 :=
  parallel_edge true 20 15 5 0 (by decide)

/-- A line that exceeds the block extent by even one unit cannot be placed. -/
theorem parallel_outside (vertical : Bool) (limit start depth : Nat) :
    parallelEdge vertical limit start depth = none ↔ depth = 0 ∨ limit < start + depth := by
  unfold parallelEdge
  split <;> simp <;> omega

/-- No partial cell fits at the end of the band. -/
private theorem parallel_outside_witness :
    parallelEdge false 20 16 5 = none ↔ 5 = 0 ∨ 20 < 16 + 5 :=
  parallel_outside false 20 16 5

/-- Equal logical starts align right edges in vertical text and top edges in horizontal text. -/
theorem parallel_alignment (vertical : Bool) (limit offset body note mark row : Nat)
    (reference : parallelEdge vertical limit mark body = some offset)
    (placed : parallelEdge vertical limit offset note = some row) :
    if vertical then mark + body = row + note else mark = row := by
  cases vertical <;> simp only [parallelEdge] at reference placed <;>
    split at reference <;> simp at reference <;>
    split at placed <;> simp at placed <;> simp <;> omega

/-- The narrower note aligns with the right edge of its eight-unit reference. -/
private theorem parallel_alignment_witness :
    (if true then 12 + 8 = 15 + 5 else 12 = 15) :=
  parallel_alignment true 20 0 8 5 12 15 (by decide) (by decide)

/-- Write a cell count instead of the product of count and size. -/
def parallelCharacters (noteCell measure : Nat) : Nat :=
  measure / noteCell

/-- A successful grid measurement recovers its original count in a replay. -/
theorem parallel_characters (limit cell count measure : Nat)
    (recorded : parallelMeasure limit cell count = some measure) :
    parallelCharacters cell measure = count := by
  obtain ⟨positive,_,rfl,_⟩ := (parallel_measure limit cell count measure).mp recorded
  exact Nat.mul_div_cancel_left count positive

/-- A size of 328 units is 5.125 in caller units. -/
private theorem parallel_characters_witness :
    parallelCharacters 328 984 = 3 :=
  parallel_characters 1000 328 3 984 (by decide)

/-- Check the selected mode against the edge and restrict spread adjustment to vertical text. -/
def parallelMode (expected vertical spread : Bool) : Bool :=
  (vertical == expected) && (!spread || vertical)

/-- The explicit mode can neither move an area to another axis nor allow a horizontal spread. -/
theorem parallel_mode (expected vertical spread : Bool) :
    parallelMode expected vertical spread = true ↔
      vertical = expected ∧ (spread = false ∨ expected = true) := by
  cases expected <;> cases vertical <;> cases spread <;> decide

/-- A horizontal sidenote cannot request spread adjustment. -/
private theorem parallel_mode_witness :
    parallelMode false false true = true ↔
      false = false ∧ (true = false ∨ false = true) :=
  parallel_mode false false true

/-- The writer keeps both gaps and leaves the default clearance absent. -/
def savedParallelArea (cell measure line gap : Nat) (clearance : Option Nat) :
    Nat × Nat × Nat × Nat × Option Nat :=
  (cell,parallelCharacters cell measure,line,gap,clearance)

/-- Reading the saved values preserves both dimensions and every explicit zero. -/
theorem parallel_replay (limit cell count measure line gap : Nat) (clearance : Option Nat)
    (recorded : parallelMeasure limit cell count = some measure) :
    (let fields := savedParallelArea cell measure line gap clearance
     parallelMeasure limit fields.1 fields.2.1 = some measure ∧
       parallelSpacing fields.2.2.1 (some fields.2.2.2.1) = gap ∧
       fields.2.2.1 = line ∧ fields.2.2.2.2 = clearance) := by
  simp [savedParallelArea,parallel_characters limit cell count measure recorded,
    parallelSpacing,recorded]

/-- Zero distance is a choice distinct from default clearance. -/
private theorem parallel_replay_witness :
    (let fields := savedParallelArea 328 984 96 176 (some 0)
     parallelMeasure 1000 fields.1 fields.2.1 = some 984 ∧
       parallelSpacing fields.2.2.1 (some fields.2.2.2.1) = 176 ∧
       fields.2.2.1 = 96 ∧ fields.2.2.2.2 = some 0) :=
  parallel_replay 1000 328 3 984 96 176 (some 0) (by decide)

/-- Membership in a body line excludes the first byte of its successor. -/
def parallelReference (start stop byte : Nat) : Prop :=
  start ≤ byte ∧ byte < stop

/-- Skip all completed ranges before checking the first remaining start. -/
def parallelLookup (byte : Nat) : List (Nat × Nat × Nat) → Option Nat
  | [] => none
  | (start,stop,row) :: rest =>
    if stop ≤ byte then parallelLookup byte rest
    else if start ≤ byte then some row else none

/-- A reference at the exclusive endpoint cannot select the last available row. -/
theorem parallel_bounds (start stop row byte : Nat) :
    parallelLookup byte [(start,stop,row)] = some row ↔ parallelReference start stop byte := by
  by_cases ended : stop ≤ byte
  · simp [parallelLookup, parallelReference, ended, Nat.not_lt.mpr ended]
  · simp [parallelLookup, parallelReference, ended, Nat.lt_of_not_ge ended]

/-- No row follows the sixth byte. -/
private theorem parallel_bounds_witness :
    parallelLookup 6 [(3,6,9)] = some 9 ↔ parallelReference 3 6 6 :=
  parallel_bounds 3 6 9 6

/-- A reference at a break selects the next line, including after empty lines. -/
theorem parallel_reference (before after : List (Nat × Nat × Nat))
    (start stop row byte : Nat) (done : ∀ r ∈ before, r.2.1 ≤ byte) (next : byte < stop) :
    parallelLookup byte (before ++ (start,stop,row) :: after) = some row ↔
      parallelReference start stop byte := by
  induction before with
  | nil => simp [parallelLookup, parallelReference, next, Nat.not_le.mpr next]
  | cons r rs ih =>
    obtain ⟨a,b,i⟩ := r
    have past : b ≤ byte := done (a,b,i) (by simp)
    simpa only [List.cons_append, parallelLookup, past, ↓reduceIte] using
      ih (fun r h => done r (List.mem_cons_of_mem _ h))

/-- The earlier line ends exactly at the reference. -/
private theorem parallel_reference_witness :
    parallelLookup 3 ([(0,3,7),(3,3,8)] ++ (3,6,9) :: []) = some 9 ↔
      parallelReference 3 6 3 :=
  parallel_reference [(0,3,7),(3,3,8)] [] 3 6 9 3 (by simp) (by decide)

/-- Only the first row has an anchor and uses the distance between notes. -/
def parallelEntry (first : Bool) (offset between lineGap : Nat) : Option Nat × Nat :=
  if first then (some offset, between) else (none, lineGap)

/-- Attach the reference and spacing to the measured rows without changing their order. -/
def parallelRows (offset between lineGap : Nat) : List Nat → List (Nat × Option Nat × Nat)
  | [] => []
  | row :: rest => (row,parallelEntry true offset between lineGap) ::
      rest.map (fun r => (r,parallelEntry false offset between lineGap))

/-- All rows survive and continuation rows keep their own gap without an anchor. -/
theorem parallel_entries (offset between lineGap row : Nat) (rest : List Nat) :
    (let rows := parallelRows offset between lineGap (row :: rest)
     rows.map Prod.fst = row :: rest ∧ rows.head? = some (row,some offset,between) ∧
       rows.tail = rest.map (fun r => (r,none,lineGap))) := by
  simp [parallelRows, parallelEntry, Function.comp_def]

/-- The gaps differ by two units. -/
private theorem parallel_entries_witness :
    (let rows := parallelRows 6 4 2 [8,7,9]
     rows.map Prod.fst = [8,7,9] ∧ rows.head? = some (8,some 6,4) ∧
       rows.tail = [7,9].map (fun r => (r,none,2))) :=
  parallel_entries 6 4 2 8 [7,9]

/-- Choose the positions from the specified unit of adjustment. -/
def parallelChoice (perSpread : Bool) (single paired : List (Nat × Nat)) : List (Nat × Nat) :=
  if perSpread then paired else single

/-- An earlier page can be used only when spread layout is selected and assigns it. -/
theorem parallel_choice (perSpread : Bool) (single paired : List (Nat × Nat))
    (reference : Nat) (pages : ∀ p ∈ single, reference ≤ p.1) :
    (∃ p ∈ parallelChoice perSpread single paired, p.1 < reference) ↔
      perSpread = true ∧ ∃ p ∈ paired, p.1 < reference := by
  cases perSpread with
  | true => simp [parallelChoice]
  | false =>
    simp only [parallelChoice, Bool.false_eq_true, ↓reduceIte, false_and, iff_false]
    rintro ⟨p,mem,earlier⟩
    exact Nat.not_lt.mpr (pages p mem) earlier

/-- A two-line note on the third page can begin on page two. -/
private theorem parallel_choice_witness :
    (∃ p ∈ parallelChoice true [(3,0),(4,0)] [(2,0),(3,0)], p.1 < 3) ↔
      true = true ∧ ∃ p ∈ [(2,0),(3,0)], p.1 < 3 :=
  parallel_choice true [(3,0),(4,0)] [(2,0),(3,0)] 3 (by simp)

end Jlreq.PageGrid
