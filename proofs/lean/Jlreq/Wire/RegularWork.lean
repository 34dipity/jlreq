-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Wire.SearchPruning

/-!
# Inspection counts for regular paragraphs

The regular search keeps raw candidates within the active mandatory partition.
The other readers can count inspections using just the first cost component.
A widow penalty can change the path while preserving the inspection count.
-/

namespace Jlreq.Wire

/-- Own advance after frame trimming and head suppression, before accounting for reductions -/
def minimumTerm (suppressed : Bool) (advance trim : Nat) : Nat :=
  if suppressed then 0 else advance - trim

/-- The signed metric subtraction is exact on every normalized frame. -/
theorem minimum_term (suppressed : Bool) (advance trim : Nat)
    (contained : trim ≤ advance) (metric : advance ≤ 2147483647) :
    (minimumTerm suppressed advance trim : Int) =
      if suppressed then 0 else max (-2147483648) (min 2147483647 ((advance : Int) - trim)) := by
  cases suppressed <;> simp [minimumTerm] <;> omega

/-- Removing half of a full punctuation cell leaves its intrinsic width. -/
private theorem minimum_term_witness :
    (minimumTerm false 10 5 : Int) =
      if false then 0 else max (-2147483648) (min 2147483647 ((10 : Int) - 5)) :=
  minimum_term false 10 5 (by decide) (by decide)

/-- Accumulation of the admitted width terms in the signed machine representation -/
def minimumPrefix (widths : List Nat) : Nat :=
  widths.foldl (fun prior own => min (prior + own) 9223372036854775807) 0

/-- Saturating after each addition has the same result as clamping the exact prefix. -/
private theorem minimum_sum (widths : List Nat) (prior : Nat) (bound : prior ≤ 9223372036854775807) :
    widths.foldl (fun value own => min (value + own) 9223372036854775807) prior =
      min (prior + widths.sum) 9223372036854775807 := by
  induction widths generalizing prior with
  | nil => simp [Nat.min_eq_left bound]
  | cons own rest ih =>
    rw [List.foldl_cons,ih _ (Nat.min_le_right ..),List.sum_cons]
    omega

/-- Taking a prefix before accumulating it includes precisely the clusters before the indicated ordinal. -/
theorem minimum_prefix (widths : List Nat) (endPos : Nat) :
    minimumPrefix (widths.take endPos) = widthPrefix widths endPos := by
  simp [minimumPrefix,minimum_sum _ 0 (by decide),widthPrefix]

/-- The penultimate cluster reaches the machine limit. -/
private theorem minimum_prefix_witness :
    minimumPrefix ([9223372036854775806,4,1].take 2) = widthPrefix [9223372036854775806,4,1] 2 :=
  minimum_prefix [9223372036854775806,4,1] 2

/-- The regular meter retains the raw starts rejected by the line rules. -/
structure RegularMeter where
  /-- Contributions in cluster order, or an empty list if a step prevents pruning -/
  advances : List Nat
  /-- Number of complete clusters through a byte offset. -/
  ordinal : Nat → Nat
  /-- Measure available to each line. -/
  available : Nat
  /-- Raw candidate positions before applying line prohibitions. -/
  declared : Nat → Bool

/-- The last byte and every interior forced break end the current partition. -/
def regularBarrier (problem : BreakProblem) (k : Nat) : Bool :=
  k == problem.stop || problem.forced k

/-- A reached byte has a mandatory or permitted break. -/
def regularEnd (problem : BreakProblem) (k : Nat) : Bool :=
  regularBarrier problem k || problem.permitted k

/-- Only a declared, prohibited start occupies an unreachable slot. -/
def keepBlocked {α : Type} (input : RegularMeter) (k : Nat) (slots : List (Option α)) : List (Option α) :=
  if input.declared k then none :: slots else slots

/-- A mandatory break retains the new node, including its prefix cost. -/
def keepReached {α : Type} (problem : BreakProblem) (k : Nat)
    (item : Option α) (slots : List (Option α)) : List (Option α) :=
  if regularBarrier problem k then [item] else item :: slots

/-- The regular search returns both its new table entries and its charges per admitted endpoint. -/
def regularScan (problem : BreakProblem) (input : RegularMeter) (price : EdgePrice) :
    List (Option LineEntry) → List Nat → List LineEntry × List Nat
  | _,[] => ([],[])
  | slots,k :: ks =>
    if regularEnd problem k then
      let rows := regularRows input.advances input.ordinal price k slots
      let decision := pruneScan input.available none rows
      let item := decision.1.map fun rank => (k,rank)
      let rest := regularScan problem input price (keepReached problem k item slots) ks
      (item.toList ++ rest.1,decision.2 :: rest.2)
    else regularScan problem input price (keepBlocked input k slots) ks

/-- Every price used by the unpruned line search covers its minimum width. -/
def boundedPrices (input : RegularMeter) (price : EdgePrice) : Prop :=
  (∀ a b, a < b → input.ordinal a ≤ input.ordinal b) ∧
  ∀ a b, a < b →
    floorCost (widthFloor (widthPrefix input.advances) (input.ordinal a) (input.ordinal b))
      input.available ≤ (price a b).1

/-- The example includes a forbidden raw slot at byte two. -/
def widowMeter : RegularMeter :=
  ⟨[1,1,1],(· / 3),3,(fun k => k == 2 || k == 3 || k == 6)⟩

/-- Even the entire paragraph fits the measure. -/
private theorem widow_bound (retry : Bool) : boundedPrices widowMeter (widowChoice.price retry) := by
  constructor
  · simp only [widowMeter]
    intro a b lt
    omega
  · intro a b _
    have cap : widthPrefix [1,1,1] (b / 3 - 1) ≤ 3 := by
      generalize b / 3 - 1 = n
      match n with
      | 0 | 1 | 2 | _ + 3 => simp [widthPrefix,List.take]
    simp only [widowMeter,floorCost]
    unfold widthFloor
    split <;> omega

/-- Drop penalties and backtracking offsets while retaining forbidden starts. -/
def costSlots (slots : List (Option LineEntry)) : List (Option (Nat × Nat)) :=
  slots.map fun slot => slot.map fun entry => (entry.1,entry.2.1)

/-- Project a single row using only the prefix overrun and the measured line overrun. -/
def costRows (input : RegularMeter) (cost : Nat → Nat → Nat) (k : Nat)
    (slots : List (Option (Nat × Nat))) : List (Option (Nat × Nat)) :=
  slots.map fun slot => slot.map fun entry =>
    (widthFloor (widthPrefix input.advances) (input.ordinal entry.1) (input.ordinal k),
      lineSum .spec entry.2 (cost entry.1 k))

/-- Each cost row agrees with the first component of a fully priced rank. -/
theorem cost_rows (input : RegularMeter) (price : EdgePrice) (k : Nat) (slots : List (Option LineEntry)) :
    costRows input (fun a b => (price a b).1) k (costSlots slots) =
      workRows (regularRows input.advances input.ordinal price k slots) := by
  simp [costRows,costSlots,workRows,regularRows,Function.comp_def,Option.map_map,extendLine,line_sum]

/-- A missing candidate and a reached candidate retain their order. -/
private theorem cost_rows_witness :
    costRows widowMeter (fun a b => (zeroPrice a b).1) 3 (costSlots [none,some (0,1,5,0)]) =
      workRows (regularRows widowMeter.advances widowMeter.ordinal zeroPrice 3 [none,some (0,1,5,0)]) :=
  cost_rows widowMeter zeroPrice 3 [none,some (0,1,5,0)]

/-- Project the regular search to a sequence of endpoint inspection counts. -/
def costScan (problem : BreakProblem) (input : RegularMeter) (cost : Nat → Nat → Nat) :
    List (Option (Nat × Nat)) → List Nat → List Nat
  | _,[] => []
  | slots,k :: ks =>
    if regularEnd problem k then
      let rows := costRows input cost k slots
      let result := countRegular input.available none rows
      let item := result.1.map fun overrun => (k,overrun)
      result.2 :: costScan problem input cost (keepReached problem k item slots) ks
    else costScan problem input cost (keepBlocked input k slots) ks

/-- A forbidden slot has no cost component. -/
private theorem cost_blocked (input : RegularMeter) (k : Nat) (slots : List (Option LineEntry)) :
    keepBlocked input k (costSlots slots) = costSlots (keepBlocked input k slots) := by
  unfold keepBlocked
  split <;> rfl

/-- A new node starts a new partition in both recurrences exactly at a mandatory break. -/
private theorem cost_reached (problem : BreakProblem) (k : Nat) (rank : Option LineRank)
    (slots : List (Option LineEntry)) :
    keepReached problem k ((rank.map Prod.fst).map fun cost => (k,cost)) (costSlots slots) =
      costSlots (keepReached problem k (rank.map fun value => (k,value)) slots) := by
  unfold keepReached
  split <;> cases rank <;> rfl

/-- The cost projection preserves all charges, including the inspection that stops the search. -/
theorem cost_scan (problem : BreakProblem) (input : RegularMeter) (price : EdgePrice)
    (slots : List (Option LineEntry)) (positions : List Nat) :
    costScan problem input (fun a b => (price a b).1) (costSlots slots) positions =
      (regularScan problem input price slots positions).2 := by
  induction positions generalizing slots with
  | nil => rfl
  | cons k ks ih =>
    simp only [costScan,regularScan]
    split
    · have step := count_regular input.available none
        (regularRows input.advances input.ordinal price k slots)
      rw [Option.map_none] at step
      rw [cost_rows,step]
      simp only [cost_reached,ih]
    · rw [cost_blocked,ih]

/-- The example pays for the forbidden start at each of the three reached endpoints. -/
private theorem cost_scan_witness :
    costScan widowChoice widowMeter (fun a b => (zeroPrice a b).1) (costSlots [some (0,0,0,0)]) [2,3,6,9] =
      (regularScan widowChoice widowMeter zeroPrice [some (0,0,0,0)] [2,3,6,9]).2 :=
  cost_scan widowChoice widowMeter zeroPrice [some (0,0,0,0)] [2,3,6,9]

/-- Penalty changes on the second pass cannot alter the prefix overruns or the inspection counts. -/
theorem regular_retry (problem : BreakProblem) (input : RegularMeter) (slots : List (Option LineEntry))
    (positions : List Nat) (same : ∀ a b, (problem.price true a b).1 = (problem.price false a b).1) :
    (regularScan problem input (problem.price true) slots positions).2 =
      (regularScan problem input (problem.price false) slots positions).2 := by
  rw [← cost_scan,← cost_scan]
  simp only [same]

/-- The retry changes a backtracking link while keeping every charge. -/
private theorem regular_retry_witness :
    (regularScan widowChoice widowMeter (widowChoice.price true) [some (0,0,0,0)] [2,3,6,9]).2 =
      (regularScan widowChoice widowMeter (widowChoice.price false) [some (0,0,0,0)] [2,3,6,9]).2 :=
  regular_retry widowChoice widowMeter [some (0,0,0,0)] [2,3,6,9] (fun _ _ => rfl)

/-- Future mandatory breaks can change the lower bound only when the search has passed them. -/
def partitionPlan (problem : BreakProblem) (mandatory : List Nat) (base : Nat)
    (positions : List Nat) : Prop :=
  ∀ k ∈ positions, base ≤ k ∧ partitionFloor mandatory k =
    max base (partitionFloor (positions.filter (regularBarrier problem)) k)

/-- At the current endpoint no future barrier is interior. -/
private theorem partition_now (problem : BreakProblem) (mandatory : List Nat) (base k : Nat) (ks : List Nat)
    (plan : partitionPlan problem mandatory base (k :: ks)) (order : ∀ n ∈ ks, k < n) :
    partitionFloor mandatory k = base := by
  have empty : (((k :: ks).filter (regularBarrier problem)).filter (· < k)) = [] := by
    apply List.filter_eq_nil_iff.mpr
    intro n present
    have prior : k ≤ n := by
      rcases List.mem_cons.mp (List.mem_filter.mp present).1 with rfl | mem
      · exact Nat.le_refl _
      · exact Nat.le_of_lt (order n mem)
    simp [Nat.not_lt.mpr prior]
  rw [(plan k List.mem_cons_self).2]
  simp [partitionFloor,empty]

/-- Install the new lower bound only after inspecting the mandatory endpoint. -/
private theorem partition_next (problem : BreakProblem) (mandatory : List Nat) (base k : Nat) (ks : List Nat)
    (plan : partitionPlan problem mandatory base (k :: ks)) (order : ∀ n ∈ ks, k < n) :
    partitionPlan problem mandatory (if regularBarrier problem k then k else base) ks := by
  intro n present
  have past := order n present
  have lower := (plan k List.mem_cons_self).1
  obtain ⟨le,floor⟩ := plan n (List.mem_cons_of_mem _ present)
  cases barrier : regularBarrier problem k with
  | false => simpa [barrier] using And.intro le floor
  | true =>
    simp only [ite_true]
    refine ⟨Nat.le_of_lt past,?_⟩
    rw [floor]
    simp [partitionFloor,barrier,past]
    omega

/-- The reached starts are precisely the entries from the most recent partition, newest first. -/
def openSlots (base : Nat) (table : List LineEntry) (slots : List (Option LineEntry)) : Prop :=
  slots.filterMap id = (table.filter fun item => decide (base ≤ item.1)).reverse

/-- Earlier table entries have already passed the strict predecessor check. -/
private theorem open_now (problem : BreakProblem) (mandatory : List Nat) (base k : Nat) (ks : List Nat)
    (table : List LineEntry) (slots : List (Option LineEntry)) (live : openSlots base table slots)
    (plan : partitionPlan problem mandatory base (k :: ks))
    (ordered : (table.map Prod.fst ++ k :: ks).Pairwise (· < ·)) :
    slots.filterMap id = (table.filter fun item => lineOpen .rust mandatory item.1 k).reverse := by
  obtain ⟨_,tail,earlier⟩ := List.pairwise_append.mp ordered
  rw [show slots.filterMap id = _ from live]
  congr 1
  apply List.filter_congr
  intro entry mem
  have before := earlier entry.1 (List.mem_map.mpr ⟨entry,mem,rfl⟩) k List.mem_cons_self
  simp [lineOpen,before,partition_now _ _ _ _ _ plan (List.pairwise_cons.mp tail).1]

/-- An absent or forbidden position cannot be a mandatory break. -/
private theorem open_blocked (input : RegularMeter) (k base : Nat)
    (table : List LineEntry) (slots : List (Option LineEntry)) (live : openSlots base table slots) :
    openSlots base table (keepBlocked input k slots) := by
  unfold keepBlocked
  split <;> exact live

/-- Reaching a mandatory endpoint discards all earlier starts but retains its full prefix cost. -/
private theorem open_reached (problem : BreakProblem) (base k : Nat) (table : List LineEntry)
    (slots : List (Option LineEntry)) (rank : Option LineRank) (live : openSlots base table slots)
    (lower : base ≤ k) (prior : ∀ item ∈ table, item.1 < k) :
    openSlots (if regularBarrier problem k then k else base)
      (table ++ (rank.map fun value => (k,value)).toList)
      (keepReached problem k (rank.map fun value => (k,value)) slots) := by
  have discarded : (table.filter fun item => decide (k ≤ item.1)) = [] := by
    apply List.filter_eq_nil_iff.mpr
    intro item present
    simp [Nat.not_le.mpr (prior item present)]
  unfold openSlots at live ⊢
  unfold keepReached
  cases barrier : regularBarrier problem k <;> cases rank <;>
    simp [lower,discarded,live]

/-- Appending the selected node preserves strict byte order even if the choice were absent. -/
private theorem order_reached (table : List LineEntry) (rank : Option LineRank) (k : Nat) (ks : List Nat)
    (ordered : (table.map Prod.fst ++ k :: ks).Pairwise (· < ·)) :
    ((table ++ (rank.map fun value => (k,value)).toList).map Prod.fst ++ ks).Pairwise (· < ·) := by
  cases rank with
  | none =>
    simp only [Option.map_none,Option.toList_none,List.append_nil]
    exact ordered.sublist ((List.sublist_cons_self k ks).append_left _)
  | some value => simpa using ordered

/-- Replacing the reverse scan at each reached endpoint by the exhaustive recurrence leaves every link unchanged. -/
private theorem regular_suffix (reader : SavedReader) (problem : BreakProblem) (input : RegularMeter)
    (price : EdgePrice) (valid : boundedPrices input price) (mandatory positions : List Nat)
    (base : Nat) (table : List LineEntry) (slots : List (Option LineEntry))
    (ordered : (table.map Prod.fst ++ positions).Pairwise (· < ·))
    (plan : partitionPlan problem mandatory base positions) (live : openSlots base table slots) :
    table ++ (regularScan problem input price slots positions).1 =
      (positions.filter (regularEnd problem)).foldl (visitLine reader price mandatory) table := by
  induction positions generalizing base table slots with
  | nil => simp [regularScan]
  | cons k ks ih =>
    obtain ⟨sorted,tail,earlier⟩ := List.pairwise_append.mp ordered
    have plan' := partition_next _ _ _ _ _ plan (List.pairwise_cons.mp tail).1
    have prior : ∀ item ∈ table, item.1 < k := fun entry mem =>
      earlier entry.1 (List.mem_map.mpr ⟨entry,mem,rfl⟩) k List.mem_cons_self
    have openNow := open_now _ _ _ _ _ _ _ live plan ordered
    have priced := regular_inspection reader _ _ price input.available k mandatory table slots
      sorted openNow valid.1 (by
        intro entry present
        rw [openNow,List.mem_reverse] at present
        exact valid.2 _ _ (prior entry (List.mem_filter.mp present).1))
    cases reached : regularEnd problem k with
    | false =>
      have free : regularBarrier problem k = false := (Bool.or_eq_false_iff.mp reached).1
      rw [free] at plan'
      simp only [regularScan,reached,Bool.false_eq_true,ite_false,List.filter_cons]
      exact ih base table _ (by simpa using order_reached table none k ks ordered)
        plan' (open_blocked input k _ _ _ live)
    | true =>
      let rank := searchRank reader price mandatory table k
      have live' := open_reached problem base k table slots rank live (plan k List.mem_cons_self).1 prior
      have more := ih _ _ _ (order_reached table rank k ks ordered) plan' live'
      have step : visitLine reader price mandatory table k =
          table ++ (rank.map fun value => (k,value)).toList := by
        unfold visitLine
        change (match rank with | none => table | some r => table ++ [(k,r)]) = _
        cases rank <;> simp
      simp only [regularScan,reached,ite_true,priced,List.filter_cons,List.foldl_cons,step,← List.append_assoc]
      exact more

/-- Taking the admitted positions recovers the original candidate keys and the mandatory partition. -/
theorem regular_keys (problem : BreakProblem) (positive : 0 < problem.stop) :
    (workPositions problem.stop).filter (regularEnd problem) =
      lineKeys problem.stop problem.forced problem.permitted ∧
    (workPositions problem.stop).filter (regularBarrier problem) =
      lineBarriers problem.stop problem.forced problem.permitted := by
  have ends : (workPositions problem.stop).filter (regularEnd problem) =
      lineKeys problem.stop problem.forced problem.permitted := by
    have keys := charged_positions .spec problem exampleMeter false
    rw [(line_table .spec _ _ _ _).2,ite_eq_right (Nat.ne_of_gt positive)] at keys
    exact (List.cons.inj keys).2
  refine ⟨ends,?_⟩
  unfold lineBarriers
  rw [← ends,List.filter_filter]
  apply List.filter_congr
  intro k _
  simp [regularEnd,regularBarrier]
  exact Or.inl

/-- A forbidden position is absent from both the keys and the barriers. -/
private theorem regular_keys_witness :
    (workPositions widowChoice.stop).filter (regularEnd widowChoice) =
      lineKeys widowChoice.stop widowChoice.forced widowChoice.permitted ∧
    (workPositions widowChoice.stop).filter (regularBarrier widowChoice) =
      lineBarriers widowChoice.stop widowChoice.forced widowChoice.permitted :=
  regular_keys widowChoice (by decide)

/-- Byte positions visit the positive offsets once and in order. -/
private theorem work_order (stop : Nat) (positive : 0 < stop) :
    (0 :: workPositions stop).Pairwise (· < ·) := by
  rw [workPositions,ite_eq_right (Nat.ne_of_gt positive)]
  apply List.pairwise_cons.mpr
  refine ⟨?_,List.pairwise_append.mpr ⟨List.pairwise_lt_range.filter _,by simp,?_⟩⟩
  · intro x mem
    rcases List.mem_append.mp mem with prior | terminal
    · have gt := (List.mem_filter.mp prior).2
      simp at gt
      omega
    · simp at terminal
      omega
  · intro x prior y last
    simp at last
    exact last.symm ▸ List.mem_range.mp (List.mem_filter.mp prior).1

/-- Begin with the reached origin and no earlier charges. -/
def regularPass (problem : BreakProblem) (input : RegularMeter) (retry : Bool) : List LineEntry × List Nat :=
  let result := regularScan problem input (problem.price retry) [some (0,0,0,0)] (workPositions problem.stop)
  ((0,0,0,0) :: result.1,result.2)

/-- The regular pass with a valid minimum produces the exhaustive table for every reader. -/
theorem regular_table (reader : SavedReader) (problem : BreakProblem) (input : RegularMeter)
    (retry : Bool) (valid : boundedPrices input (problem.price retry)) :
    (regularPass problem input retry).1 =
      lineTable reader (problem.price retry) problem.stop problem.forced problem.permitted := by
  by_cases zero : problem.stop = 0
  · simp [regularPass,lineTable,workPositions,zero,regularScan]
  have positive := Nat.pos_of_ne_zero zero
  obtain ⟨ends,barriers⟩ := regular_keys problem positive
  have plan : partitionPlan problem
      (lineBarriers problem.stop problem.forced problem.permitted) 0 (workPositions problem.stop) := by
    intro k _
    simp [barriers]
  have step := regular_suffix reader problem input _ valid _ (workPositions problem.stop) 0
    [(0,0,0,0)] [some (0,0,0,0)] (work_order problem.stop positive) plan rfl
  rw [ends] at step
  rw [lineTable,ite_eq_right zero]
  exact step

/-- The penalty pass retains the same complete ranks as the exhaustive search. -/
private theorem regular_table_witness :
    (regularPass widowChoice widowMeter true).1 =
      lineTable .ocaml (widowChoice.price true) widowChoice.stop widowChoice.forced widowChoice.permitted :=
  regular_table .ocaml widowChoice widowMeter true (widow_bound true)

/-- The native counters start at the ceiling and avoid measuring further lines after reaching zero. -/
def inspectCosts (available : Nat) : Nat → List (Option (Nat × Nat)) → Nat × Nat
  | kept,[] => (kept,0)
  | kept,none :: tail =>
    let rest := inspectCosts available kept tail
    (rest.1,1 + rest.2)
  | kept,some (low,cost) :: tail =>
    let best := if kept = 0 then 0 else min kept cost
    if best < floorCost low available then (best,1)
    else
      let rest := inspectCosts available best tail
      (rest.1,1 + rest.2)

/-- Every projected edge and prefix total lies below the sentinel. -/
theorem cost_ceiling (input : RegularMeter) (cost : Nat → Nat → Nat) (k : Nat)
    (slots : List (Option (Nat × Nat))) (low total : Nat)
    (present : some (low,total) ∈ costRows input cost k slots) : total ≤ lineCeiling := by
  obtain ⟨slot,_,eq⟩ := List.mem_map.mp present
  cases slot with
  | none => contradiction
  | some pair =>
    simp only [Option.map_some,Option.some.injEq,Prod.mk.injEq,line_sum] at eq
    exact eq.2 ▸ Nat.min_le_right _ _

/-- Adding a nonzero overrun to the maximum prefix cannot wrap around. -/
private theorem cost_ceiling_witness : lineSum .spec lineCeiling 5 ≤ lineCeiling :=
  cost_ceiling widowMeter (fun _ _ => 5) 3 [some (0,lineCeiling)] 0 (lineSum .spec lineCeiling 5) (by decide)

/-- A numeric ceiling and an initially absent rank lead to identical costs and counts. -/
theorem inspect_costs (available : Nat) (kept : Option Nat) (rows : List (Option (Nat × Nat)))
    (bound : ∀ low total, some (low,total) ∈ rows → total ≤ lineCeiling) :
    inspectCosts available (kept.getD lineCeiling) rows =
      ((countRegular available kept rows).1.getD lineCeiling,(countRegular available kept rows).2) := by
  induction rows generalizing kept with
  | nil => rfl
  | cons row rows ih =>
    have tail := fun low cost (mem : some (low,cost) ∈ rows) =>
      bound low cost (List.mem_cons_of_mem _ mem)
    cases row with
    | none => simp [inspectCosts,ih kept tail,countRegular]
    | some pair =>
      obtain ⟨low,cost⟩ := pair
      have cap := bound low cost List.mem_cons_self
      have update : (if kept.getD lineCeiling = 0 then 0 else min (kept.getD lineCeiling) cost) =
          min (kept.getD cost) cost := by
        cases kept <;> simp only [Option.getD] <;> split <;> omega
      have later := ih (some (min (kept.getD cost) cost)) tail
      rw [Option.getD_some] at later
      simp only [inspectCosts,update,countRegular]
      split
      · rfl
      · rw [later]

/-- Reaching zero leaves the following forbidden slot and the stopping slot chargeable. -/
private theorem inspect_costs_witness :
    inspectCosts 5 (none.getD lineCeiling) [some (2,0),none,some (6,4)] =
      ((countRegular 5 none [some (2,0),none,some (6,4)]).1.getD lineCeiling,
        (countRegular 5 none [some (2,0),none,some (6,4)]).2) :=
  inspect_costs 5 none [some (2,0),none,some (6,4)] (by
    intro low total mem
    simp [lineCeiling] at mem ⊢
    omega)

/-- If the earliest start fits, every later start fits and the counter can charge all slots at once. -/
theorem regular_fits (input : RegularMeter) (price : EdgePrice) (base k : Nat) (slots : List (Option LineEntry))
    (index : ∀ a b, a < b → input.ordinal a ≤ input.ordinal b)
    (first : ∀ entry ∈ slots.filterMap id, base ≤ entry.1)
    (fits : widthFloor (widthPrefix input.advances) (input.ordinal base) (input.ordinal k) ≤ input.available) :
    (countRegular input.available none (costRows input (fun a b => (price a b).1) k (costSlots slots))).2 =
      slots.length := by
  have count := count_regular input.available none (regularRows input.advances input.ordinal price k slots)
  rw [Option.map_none] at count
  rw [cost_rows,count]
  have same : (regularRows input.advances input.ordinal price k slots).length = slots.length := by
    simp [regularRows]
  refine Eq.trans (fitting_partition input.available none _ ?_) same
  intro low rank member
  obtain ⟨slot,present,eq⟩ := List.mem_map.mp member
  cases slot with
  | none => contradiction
  | some entry =>
    have lower := first entry (List.mem_filterMap.mpr ⟨some entry,present,rfl⟩)
    have le : input.ordinal base ≤ input.ordinal entry.1 := by
      rcases Nat.eq_or_lt_of_le lower with eq | lt
      · exact Nat.le_of_eq (congrArg input.ordinal eq)
      · exact index _ _ lt
    simp only [Option.map_some,Option.some.injEq,Prod.mk.injEq] at eq
    rw [← eq.1]
    exact Nat.le_trans (width_floor _ _ _ _ le) fits

/-- The first mandatory node still participates in the charge. -/
private theorem regular_fits_witness :
    (countRegular widowMeter.available none (costRows widowMeter (fun a b => (zeroPrice a b).1) 9
      (costSlots [some (6,0,5,3),none,some (3,0,0,0)]))).2 = 3 :=
  regular_fits widowMeter zeroPrice 3 9 [some (6,0,5,3),none,some (3,0,0,0)]
    (widow_bound false).1 (by simp) (by decide)

/-- Rust charges a single transition for each inspected raw candidate. -/
def unitCharges (amounts : List Nat) : List Nat :=
  amounts.flatMap fun amount => List.replicate amount 1

/-- Grouping unit charges by endpoint preserves the exact sum. -/
theorem unit_charges (amounts : List Nat) : (unitCharges amounts).sum = amounts.sum := by
  induction amounts with
  | nil => rfl
  | cons n ns ih =>
    rw [unitCharges,List.flatMap_cons,← unitCharges,List.sum_append,ih,List.sum_cons]
    simp

/-- The second endpoint charges the forbidden start too. -/
private theorem unit_charges_witness : (unitCharges [1,3,1]).sum = [1,3,1].sum :=
  unit_charges [1,3,1]

/-- The strict reference counters can stop as soon as the current charge exceeds the limit. -/
def chargeUntil (limit : Nat) : Nat → List Nat → Option Nat
  | used,[] => withinWork limit used
  | used,n :: ns => if used > limit then none else chargeUntil limit (used + n) ns

/-- Early refusal and checking the entire sum are equivalent even with zero increments. -/
theorem charge_until (limit used : Nat) (amounts : List Nat) :
    chargeUntil limit used amounts = withinWork limit (used + amounts.sum) := by
  induction amounts generalizing used with
  | nil => simp [chargeUntil]
  | cons n ns ih =>
    simp only [chargeUntil,List.sum_cons,← Nat.add_assoc]
    split
    · rename_i over
      have excess : ¬ used + n + ns.sum ≤ limit := by omega
      simp [withinWork,excess]
    · exact ih _

/-- A charge can equal the budget before every remaining endpoint has been processed. -/
private theorem charge_until_witness :
    chargeUntil 8 2 [6,0,1] = withinWork 8 (2 + [6,0,1].sum) :=
  charge_until 8 2 [6,0,1]

/-- The search charges the actual two passes while the projected counters can reuse the first pass. -/
def regularWork (reader : SavedReader) (limit : Nat) (problem : BreakProblem)
    (input : RegularMeter) (retry : Bool) : Option Nat :=
  let first := (regularPass problem input false).2
  let second := (regularPass problem input true).2
  let projected := costScan problem input (fun a b => (problem.price false a b).1)
    [some (0,0)] (workPositions problem.stop)
  match reader with
  | .rust => chargeAll (2^64 - 1) limit 0 (unitCharges (if retry then first ++ second else first))
  | .haskell => retryWork limit retry (withinWork limit projected.sum)
  | .ocaml | .racket => retryWork limit retry (chargeUntil limit 0 projected)
  | .spec => withinWork limit (bothPasses retry first.sum)

/-- Every reader admits the same charges even when the alternate path is discarded. -/
theorem regular_work (reader : SavedReader) (limit : Nat) (problem : BreakProblem)
    (input : RegularMeter) (retry : Bool) (capacity : limit ≤ 2^64 - 1)
    (same : ∀ a b, (problem.price true a b).1 = (problem.price false a b).1) :
    regularWork reader limit problem input retry =
      withinWork limit (bothPasses retry (regularPass problem input false).2.sum) := by
  have projected : costScan problem input (fun a b => (problem.price false a b).1)
      [some (0,0)] (workPositions problem.stop) = (regularPass problem input false).2 :=
    cost_scan problem input (problem.price false) [some (0,0,0,0)] (workPositions problem.stop)
  have second : (regularPass problem input true).2 = (regularPass problem input false).2 :=
    regular_retry problem input _ _ same
  have charges (amounts : List Nat) : (if retry then amounts ++ amounts else amounts).sum =
      bothPasses retry amounts.sum := pass_charges retry amounts
  cases reader <;>
    simp only [regularWork,projected,second,charge_all _ _ _ _ capacity (Nat.zero_le _),
      unit_charges,charges,charge_until,Nat.zero_add,retry_work] <;> rfl

/-- Both passes fit exactly, with the same charges despite different winning breaks. -/
private theorem regular_work_witness :
    regularWork .rust 18 widowChoice widowMeter true =
      withinWork 18 (bothPasses true (regularPass widowChoice widowMeter false).2.sum) :=
  regular_work .rust 18 widowChoice widowMeter true (by decide) (fun _ _ => rfl)

/-- Rust follows the links stored by the pruned search.
The other readers recover their path from their own complete table. -/
def regularPath (reader : SavedReader) (problem : BreakProblem) (input : RegularMeter)
    (retry : Bool) : Option (List Nat) :=
  match reader with
  | .rust => Search.backtrack (lineLink (regularPass problem input retry).1) (problem.stop + 1)
  | _ => linePath reader (problem.price retry) problem.stop problem.forced problem.permitted

/-- A valid floor suffices for backtracking to reach the origin and recover the exhaustive breaks. -/
theorem regular_path (reader : SavedReader) (problem : BreakProblem) (input : RegularMeter)
    (retry : Bool) (valid : boundedPrices input (problem.price retry)) :
    regularPath reader problem input retry =
      linePath reader (problem.price retry) problem.stop problem.forced problem.permitted ∧
    (regularPath reader problem input retry).isSome = true := by
  have same : regularPath reader problem input retry =
      linePath reader (problem.price retry) problem.stop problem.forced problem.permitted := by
    cases reader <;> try rfl
    rw [regularPath,regular_table .rust _ _ _ valid]
    rfl
  exact ⟨same,same.symm ▸ (line_path _ _ _ _ _).2⟩

/-- The natural last line has a single original cluster. -/
private theorem regular_path_witness :
    regularPath .rust widowChoice widowMeter false =
      linePath .rust (widowChoice.price false) widowChoice.stop widowChoice.forced widowChoice.permitted ∧
    (regularPath .rust widowChoice widowMeter false).isSome = true :=
  regular_path .rust widowChoice widowMeter false (widow_bound false)

/-- Reuse the observed inspection count only when a short last line actually triggers another search. -/
def regularRequired (problem : BreakProblem) (input : RegularMeter) : Nat :=
  let path := linePath .spec (problem.price false) problem.stop problem.forced problem.permitted
  bothPasses (needsWidowPass problem (path.getD [])) (regularPass problem input false).2.sum

/-- The final choice is affordable only if all attempted passes have been charged. -/
def regularLines (reader : SavedReader) (limit : Nat) (problem : BreakProblem)
    (input : RegularMeter) : Option (List Nat × Bool) := do
  let pass := regularPath reader problem input
  let natural ← pass false
  let retry := needsWidowPass problem natural
  let _ ← regularWork reader limit problem input retry
  let alternate ← if retry then pass true else some natural
  return selectLines reader problem natural alternate

/-- Both price functions cover the lower bound and the widow penalty changes no overrun. -/
def regularPrices (problem : BreakProblem) (input : RegularMeter) : Prop :=
  (∀ retry, boundedPrices input (problem.price retry)) ∧
    (∀ a b, (problem.price true a b).1 = (problem.price false a b).1)

/-- Every affordable regular paragraph follows the winning exhaustive path.
The first attempted unit beyond the budget refuses the full paragraph. -/
theorem regular_lines (reader : SavedReader) (limit : Nat) (problem : BreakProblem) (input : RegularMeter)
    (capacity : limit ≤ 2^64 - 1) (valid : regularPrices problem input) :
    regularLines reader limit problem input =
      if regularRequired problem input ≤ limit then linePasses .spec problem else none := by
  rw [← (line_passes reader problem).1]
  obtain ⟨path,found⟩ := Option.isSome_iff_exists.mp
    (line_path reader (problem.price false) problem.stop problem.forced problem.permitted).2
  have reference : linePath .spec (problem.price false) problem.stop problem.forced problem.permitted = some path :=
    (line_path reader _ _ _ _).1.symm.trans found
  have route := fun retry => (regular_path reader problem input retry (valid.1 retry)).1
  simp only [regularLines,linePasses,regularRequired,needsWidowPass,route,found,reference,Option.getD,
    regular_work reader _ _ _ _ capacity valid.2,bind,Option.bind,withinWork]
  by_cases ok : regularRequired problem input ≤ limit <;>
    simp only [regularRequired,reference,Option.getD,needsWidowPass] at ok <;>
    simp only [ok,ite_true,ite_false] <;> rfl

/-- One transition short, the alternate pass cannot produce a partial arrangement. -/
private theorem regular_lines_witness :
    regularLines .racket 17 widowChoice widowMeter =
      if regularRequired widowChoice widowMeter ≤ 17 then linePasses .spec widowChoice else none :=
  regular_lines .racket 17 widowChoice widowMeter (by decide) ⟨widow_bound,fun _ _ => rfl⟩

/-- The 18th unit recovers the alternative and removes the warning. -/
private theorem regular_example :
    (regularPass widowChoice widowMeter false).2 = [2,3,4] ∧
    regularRequired widowChoice widowMeter = 18 ∧
    regularLines .racket 17 widowChoice widowMeter = none ∧
    regularLines .rust 18 widowChoice widowMeter = some ([0,3,9],false) := by decide

/-- Paragraph preparation supplies prices, raw breaks and normalized widths for both algorithms. -/
abbrev PricePlan := JsonDatum → BreakProblem × RegularMeter

/-- Special lines use their measured clusters and tabs in place of a regular width bound. -/
def rawPlan (plan : PricePlan) : SpecialPlan :=
  fun value => ((plan value).1,(plan value).2.declared)

/-- A refused regular search is a recoverable layout error. -/
def regularBreaks (reader : SavedReader) (limit : Nat) (plan : PricePlan) : LinePreparation :=
  fun value =>
    let (problem,input) := plan value
    match regularLines reader limit problem input with
    | none => .error .exhausted
    | some _ => .ok problem

/-- Supply both the regular prices and the declared offsets of a paragraph that needs two passes. -/
def priceExample : PricePlan := fun _ => (widowChoice,widowMeter)

/-- Preparation accepts exactly the paragraphs within the inclusive limit. -/
theorem regular_breaks (reader : SavedReader) (limit : Nat) (plan : PricePlan) (value : JsonDatum)
    (capacity : limit ≤ 2^64 - 1) (valid : regularPrices (plan value).1 (plan value).2) :
    regularBreaks reader limit plan value =
      if regularRequired (plan value).1 (plan value).2 ≤ limit then .ok (plan value).1 else .error .exhausted := by
  simp only [regularBreaks,regular_lines reader _ _ _ capacity valid]
  obtain ⟨_,found⟩ := Option.isSome_iff_exists.mp (line_passes .spec (plan value).1).2
  rw [found]
  by_cases fits : regularRequired (plan value).1 (plan value).2 ≤ limit <;> simp [fits]

/-- At the boundary the prepared paragraph can proceed to placement. -/
private theorem regular_breaks_witness :
    regularBreaks .haskell 18 priceExample markedParagraph.text =
      if regularRequired widowChoice widowMeter ≤ 18 then .ok widowChoice else .error .exhausted :=
  regular_breaks .haskell 18 priceExample markedParagraph.text (by decide) ⟨widow_bound,fun _ _ => rfl⟩

/-- Dispatch both search algorithms from the same measured data. -/
def pricedBreaks (reader : SavedReader) (plan : PricePlan) : LinePreparation :=
  registrationBreaks reader (regularBreaks reader searchLimit plan) (rawPlan plan)

/-- Prices determine both searches, so no caller has to assume matching budget decisions. -/
theorem priced_breaks (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (first second : PricePlan) (value : JsonDatum) (checked : registrationInput rows width value)
    (same : first value = second value)
    (valid : regularInput .spec value = true → regularPrices (second value).1 (second value).2) :
    pricedBreaks reader first value = pricedBreaks .spec second value := by
  apply registration_breaks reader rows width _ _ _ _ _ checked
  · intro ordinary
    have left : regularPrices (first value).1 (first value).2 := by rw [same]; exact valid ordinary
    rw [regular_breaks reader _ _ _ (by decide) left,regular_breaks .spec _ _ _ (by decide) (valid ordinary),same]
  · intro _
    simp [rawPlan,same]

/-- A registered side note reaches measurement after the body. -/
private theorem priced_side : registrationInput [] (fun _ => none) preparedSide.block.text := by
  refine Or.inr ⟨preparedSide,⟨⟨⟨noteRequest,noteFrame,markedNote,rfl⟩,?_,?_⟩,rfl⟩,rfl⟩
  · decide +kernel
  · have check : pagePreflight .spec [] preparedSide.block.text = none := by decide +kernel
    have clear : callerOffset .spec [] (fun _ => none) (fun _ => false) preparedSide.block.text = none :=
      by decide +kernel
    simp only [pageBuild,show appendixPairs [] = [] from rfl,check,clear]

/-- The side note has already passed all checks required for price-based preparation. -/
private theorem priced_breaks_witness :
    pricedBreaks .ocaml priceExample preparedSide.block.text =
      pricedBreaks .spec priceExample preparedSide.block.text :=
  priced_breaks .ocaml [] (fun _ => none) priceExample priceExample preparedSide.block.text priced_side rfl
    (fun _ => ⟨widow_bound,fun _ _ => rfl⟩)

/-- Connect the two searches to the original stream, validation, placement and page history. -/
def pricedRun {Step : Type} (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (plan : PricePlan) (place : LinePlacement)
    (search : HistorySearch Step) (render : PageRendering Step) : List (List UInt8) → Transcript :=
  historyRun reader rows width ideograph (pricedBreaks reader plan) place search render

/-- Matching prepared prices with valid width floors suffice for both search budgets.
Placement, heights and the remaining page decisions are still explicit premises. -/
theorem priced_calls {Step : Type} (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool)
    (first second : PricePlan) (left right : LinePlacement)
    (measured : ∀ value, registrationInput rows width value → first value = second value)
    (valid : ∀ value, registrationInput rows width value → regularInput .spec value = true →
      regularPrices (second value).1 (second value).2)
    (placed : ∀ value path warning, registrationInput rows width value →
      chosenLines (pricedBreaks .spec second) value path warning →
      left value path warning = right value path warning)
    (depths : placedHeights (searchedParagraph .spec (pricedBreaks .spec second) right) rows width)
    (before after : HistorySearch Step) (draw output : PageRendering Step)
    (chosen : ∀ job reports,
      eligiblePage rows width (searchedParagraph .spec (pricedBreaks .spec second) right) job reports →
      comparableHistories reader job (historySearch .spec before job) (historySearch .spec after job))
    (rendered : ∀ job reports groups id,
      eligiblePage rows width (searchedParagraph .spec (pricedBreaks .spec second) right) job reports →
      historySearch .spec after job = .inr groups → draw job groups reports id = output job groups reports id)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    pricedRun reader rows width ideograph first left before draw chunks =
      pricedRun .spec rows width (fun _ => false) second right after output parts := by
  apply history_calls reader rows checked width ideograph _ _ _ _ _ placed depths _ _ _ _ chosen rendered _ _ bytes
  exact fun value input => priced_breaks reader _ _ _ _ _ input (measured value input) (valid value input)

/-- The example placement respects the height bound for either possible warning. -/
private theorem price_depth :
    placedHeights (searchedParagraph .spec (pricedBreaks .spec priceExample) examplePlacement)
      [] (fun _ => none) := by
  intro entry valid line used
  have success := valid.2
  simp only [searchedParagraph,examplePlacement,bind,Except.bind] at success
  repeat' split at success
  all_goals try contradiction
  all_goals
    rw [← Except.ok.inj success] at used
    simp only [composedExample,List.mem_singleton] at used
    subst line
    unfold noteHeight
    decide

/-- The original page history and a split byte stream exercise the reached calls. -/
private theorem priced_calls_witness :
    pricedRun .racket [] (fun _ => none) (fun _ => true) priceExample examplePlacement
      historyTrial pageExampleRendering [pageMessages.take 17,pageMessages.drop 17] =
    pricedRun .spec [] (fun _ => none) (fun _ => false) priceExample examplePlacement
      historyTrial pageExampleRendering [pageMessages] := by
  refine priced_calls .racket [] (by decide) (fun _ => none) (fun _ => true)
    priceExample priceExample examplePlacement examplePlacement
    (by intros; rfl) (fun _ _ _ => ⟨widow_bound,fun _ _ => rfl⟩) (by intros; rfl) price_depth historyTrial historyTrial
    pageExampleRendering pageExampleRendering ?_ (by intros; rfl) _ _ (by simp)
  intro job reports eligible
  apply Or.inr
  cases historySearch .spec historyTrial job
  · exact ⟨fun _ => Iff.rfl,fun _ => Iff.rfl⟩
  · exact rfl

/-- On the remaining measurement, placement and page premises all six comparisons preserve the response sequence, diagnostics and exit status through arbitrary input chunk boundaries. -/
theorem priced_pairs {Step : Type} (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool)
    (plan : SavedReader → PricePlan) (place : SavedReader → LinePlacement)
    (measured : ∀ reader value, registrationInput rows width value → plan reader value = plan .spec value)
    (valid : ∀ value, registrationInput rows width value → regularInput .spec value = true →
      regularPrices (plan .spec value).1 (plan .spec value).2)
    (placed : ∀ reader value path warning, registrationInput rows width value →
      chosenLines (pricedBreaks .spec (plan .spec)) value path warning →
      place reader value path warning = place .spec value path warning)
    (depths : placedHeights (searchedParagraph .spec
      (pricedBreaks .spec (plan .spec)) (place .spec)) rows width)
    (search : SavedReader → HistorySearch Step) (render : SavedReader → PageRendering Step)
    (chosen : ∀ reader job reports, eligiblePage rows width
      (searchedParagraph .spec (pricedBreaks .spec (plan .spec)) (place .spec)) job reports →
      comparableHistories reader job (historySearch .spec (search reader) job) (historySearch .spec (search .spec) job))
    (rendered : ∀ reader job reports groups id, eligiblePage rows width
      (searchedParagraph .spec (pricedBreaks .spec (plan .spec)) (place .spec)) job reports →
      historySearch .spec (search .spec) job = .inr groups → render reader job groups reports id = render .spec job groups reports id)
    (r h o k : List (List UInt8)) (hsBytes : r.flatten = h.flatten)
    (mlBytes : r.flatten = o.flatten) (rkBytes : r.flatten = k.flatten) :
    sixTranscripts
      (pricedRun .rust rows width ideograph (plan .rust) (place .rust) (search .rust) (render .rust) r)
      (pricedRun .haskell rows width ideograph (plan .haskell) (place .haskell) (search .haskell) (render .haskell) h)
      (pricedRun .ocaml rows width ideograph (plan .ocaml) (place .ocaml) (search .ocaml) (render .ocaml) o)
      (pricedRun .racket rows width ideograph (plan .racket) (place .racket) (search .racket) (render .racket) k) := by
  have all (reader : SavedReader) (parts : List (List UInt8)) (eq : parts.flatten = r.flatten) :=
    priced_calls reader rows checked width ideograph _ _ _ _
      (measured reader) valid (placed reader) depths _ _ _ _ (chosen reader) (rendered reader) _ _ eq
  rw [all .rust r rfl,all .haskell h hsBytes.symm,all .ocaml o mlBytes.symm,all .racket k rkBytes.symm]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- Two chunks can meet inside a field and may include an empty chunk. -/
private theorem priced_pairs_witness :
    sixTranscripts
      (pricedRun .rust [] (fun _ => none) (fun _ => false) priceExample examplePlacement
        historyTrial pageExampleRendering [pageMessages])
      (pricedRun .haskell [] (fun _ => none) (fun _ => false) priceExample examplePlacement
        historyTrial pageExampleRendering [pageMessages.take 17,pageMessages.drop 17])
      (pricedRun .ocaml [] (fun _ => none) (fun _ => false) priceExample examplePlacement
        historyTrial pageExampleRendering [pageMessages,[]])
      (pricedRun .racket [] (fun _ => none) (fun _ => false) priceExample examplePlacement
        historyTrial pageExampleRendering [[],pageMessages]) := by
  refine priced_pairs [] (by decide) (fun _ => none) (fun _ => false)
    (fun _ => priceExample) (fun _ => examplePlacement)
    (by intros; rfl) (fun _ _ _ => ⟨widow_bound,fun _ _ => rfl⟩) (by intros; rfl) price_depth
    (fun _ => historyTrial) (fun _ => pageExampleRendering)
    ?_ (by intros; rfl) [pageMessages] [pageMessages.take 17,pageMessages.drop 17] [pageMessages,[]] [[],pageMessages]
    (by simp) (by simp) (by simp)
  intro reader job reports eligible
  apply Or.inr
  cases historySearch .spec historyTrial job
  · exact ⟨fun _ => Iff.rfl,fun _ => Iff.rfl⟩
  · exact rfl

/-- If the entire prefix fits, the search reaches the oldest slot at every endpoint. -/
private theorem fitting_step (input : RegularMeter) (price : EdgePrice) (k : Nat)
    (slots : List (Option LineEntry)) (fits : input.advances.sum ≤ input.available) :
    (pruneScan input.available none (regularRows input.advances input.ordinal price k slots)).2 = slots.length := by
  have same : (regularRows input.advances input.ordinal price k slots).length = slots.length := by
    simp [regularRows]
  refine Eq.trans (fitting_partition _ _ _ ?_) same
  intro low rank member
  obtain ⟨slot,_,eq⟩ := List.mem_map.mp member
  cases slot with
  | none => contradiction
  | some entry =>
    simp only [Option.map_some,Option.some.injEq,Prod.mk.injEq] at eq
    have part := congrArg List.sum (List.take_append_drop (input.ordinal k - 1) input.advances)
    rw [List.sum_append] at part
    rw [← eq.1]
    unfold widthFloor widthPrefix
    split <;> omega

/-- With no interior barrier or forbidden slot, each admitted end contributes one more visit. -/
private theorem fitting_suffix (problem : BreakProblem) (input : RegularMeter) (price : EdgePrice)
    (slots : List (Option LineEntry)) (positions : List Nat)
    (fits : input.advances.sum ≤ input.available) (order : positions.Pairwise (· < ·))
    (range : ∀ k ∈ positions, k ≤ problem.stop)
    (openEnds : ∀ k ∈ positions, input.declared k = true → regularEnd problem k = true)
    (barriers : ∀ k ∈ positions, regularBarrier problem k = true → k = problem.stop) :
    (regularScan problem input price slots positions).2 =
      (List.range (positions.filter (regularEnd problem)).length).map (fun i => slots.length + i) := by
  induction positions generalizing slots with
  | nil => rfl
  | cons k ks ih =>
    have cont := fun slots => ih slots (List.pairwise_cons.mp order).2
      (fun n mem => range n (List.mem_cons_of_mem _ mem))
      (fun n mem => openEnds n (List.mem_cons_of_mem _ mem))
      (fun n mem => barriers n (List.mem_cons_of_mem _ mem))
    cases reached : regularEnd problem k with
    | false =>
      have absent : input.declared k = false := Bool.eq_false_iff.mpr fun h =>
        Bool.false_ne_true (reached.symm.trans (openEnds k List.mem_cons_self h))
      simpa [regularScan,reached,keepBlocked,absent] using cont slots
    | true =>
      by_cases done : ks = []
      · subst ks
        simp [regularScan,reached,fitting_step _ _ _ _ fits]
      have interior : regularBarrier problem k = false := by
        apply Bool.eq_false_iff.mpr
        intro cut
        have atEnd := barriers k List.mem_cons_self cut
        obtain ⟨next,mem⟩ := List.exists_mem_of_ne_nil ks done
        have after := (List.pairwise_cons.mp order).1 next mem
        have last := range next (List.mem_cons_of_mem _ mem)
        omega
      simp [regularScan,reached,fitting_step _ _ _ _ fits,cont,keepReached,interior,
        List.range_succ_eq_map,Function.comp_def,Nat.add_assoc,Nat.add_comm 1]

/-- The dense formula applies to the actual search when the entire paragraph fits and every raw start is legal. -/
theorem regular_dense (problem : BreakProblem) (input : RegularMeter) (retry : Bool)
    (fits : input.advances.sum ≤ input.available)
    (legal : ∀ k, 0 < k → k < problem.stop → input.declared k = true → problem.permitted k = true)
    (free : ∀ k, 0 < k → k < problem.stop → problem.forced k = false) :
    (regularPass problem input retry).2.sum =
      denseInspections ((workPositions problem.stop).filter (regularEnd problem)).length := by
  by_cases zero : problem.stop = 0
  · simp [regularPass,workPositions,regularScan,denseInspections,zero]
  have pos := Nat.pos_of_ne_zero zero
  obtain ⟨start,order⟩ := List.pairwise_cons.mp (work_order problem.stop pos)
  have range : ∀ k ∈ workPositions problem.stop, k ≤ problem.stop := by
    intro k present
    simp [workPositions,zero] at present
    omega
  have step := fitting_suffix problem input (problem.price retry) [some (0,0,0,0)]
    (workPositions problem.stop) fits order range (by
      intro k mem raw
      rcases Nat.eq_or_lt_of_le (range k mem) with endAt | lt
      · simp [regularEnd,regularBarrier,endAt]
      · simp [regularEnd,legal k (start k mem) lt raw]) (by
      intro k mem forced
      rcases Nat.eq_or_lt_of_le (range k mem) with endAt | lt
      · exact endAt
      · simp [regularBarrier,free k (start k mem) lt] at forced
        exact forced)
  simpa [regularPass,denseInspections,Nat.add_comm 1] using congrArg List.sum step

/-- Dropping the single forbidden raw start makes the three charges one, two and three. -/
private theorem regular_dense_witness :
    (regularPass widowChoice {widowMeter with declared := widowChoice.permitted} false).2.sum =
      denseInspections ((workPositions widowChoice.stop).filter (regularEnd widowChoice)).length :=
  regular_dense widowChoice {widowMeter with declared := widowChoice.permitted} false (by decide)
    (fun _ _ _ h => h) (fun _ _ _ => rfl)

/-- The fully fitting four-thousand-endpoint regression already exceeds the budget on its first pass. -/
theorem regular_excess (reader : SavedReader) (problem : BreakProblem) (input : RegularMeter)
    (fits : input.advances.sum ≤ input.available)
    (legal : ∀ k, 0 < k → k < problem.stop → input.declared k = true → problem.permitted k = true)
    (free : ∀ k, 0 < k → k < problem.stop → problem.forced k = false)
    (same : ∀ a b, (problem.price true a b).1 = (problem.price false a b).1)
    (count : ((workPositions problem.stop).filter (regularEnd problem)).length = 4000) :
    regularWork reader searchLimit problem input false = none := by
  rw [regular_work reader _ _ _ _ (by decide) same,regular_dense _ _ _ fits legal free,count]
  have total := dense_inspections 4000
  have excess : ¬ denseInspections 4000 ≤ searchLimit := by
    unfold searchLimit
    omega
  exact ite_eq_right excess

/-- Every positive byte is a candidate for this unit-width paragraph. -/
def unitProblem (length : Nat) : BreakProblem :=
  ⟨length,(fun _ => false),(fun _ => true),(fun _ => zeroPrice),(fun a b => b - a),none⟩

/-- A unit-width paragraph admits every endpoint. -/
private theorem unit_count (n : Nat) :
    ((workPositions n).filter (regularEnd (unitProblem n))).length = n := by
  cases n with
  | zero => rfl
  | succ k =>
    simp [regularEnd,unitProblem,workPositions,List.range_succ_eq_map,Function.comp_def,List.filter_map]
    rw [List.filter_eq_self.mpr (by intros; rfl),List.length_range]

/-- Each admitted byte contributes one unit of advance. -/
private theorem unit_fit (n : Nat) : (List.replicate n 1).sum ≤ n := by simp

/-- A single pass over the unit-width paragraph needs 8,002,000 inspections. -/
private theorem regular_excess_witness :
    regularWork .ocaml searchLimit (unitProblem 4000)
      ⟨List.replicate 4000 1,id,4000,fun _ => true⟩ false = none :=
  regular_excess .ocaml (unitProblem 4000) ⟨List.replicate 4000 1,id,4000,fun _ => true⟩
    (unit_fit 4000) (by intros; rfl) (by intros; rfl) (fun _ _ => rfl) (unit_count 4000)

end Jlreq.Wire
