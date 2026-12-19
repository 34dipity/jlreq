-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Wire.SearchRefusal

/-!
# Regular line search and its stopping position

The regular search charges forbidden starts but never stops at one.
The stopping condition compares a strict width deficit with the best accumulated overrun.
A valid floor preserves both the full winner and the position of the last inspection.
-/

namespace Jlreq.Wire

/-- The least possible width omits the last cluster, whose advance may change at the line end. -/
def widthFloor (prefixAt : Nat → Nat) (startPos endPos : Nat) : Nat :=
  if startPos < endPos - 1 then prefixAt (endPos - 1) - prefixAt startPos else 0

/-- Each cluster adds a nonnegative advance to a saturating prefix. -/
def widthPrefix (advances : List Nat) (upto : Nat) : Nat :=
  min (advances.take upto).sum 9223372036854775807

/-- Taking a longer prefix can only add width. -/
private theorem width_monotone (advances : List Nat) {a b : Nat} (before : a ≤ b) :
    widthPrefix advances a ≤ widthPrefix advances b := by
  have sub : advances.take a <+: advances.take b := by
    simpa [List.take_take,Nat.min_eq_left before] using List.take_prefix a (advances.take b)
  obtain ⟨suffix,eq⟩ := sub
  simp only [widthPrefix,← eq,List.sum_append]
  omega

/-- Moving the start backwards preserves or increases the lower bound, even for empty and singleton lines. -/
theorem width_floor (advances : List Nat) (a b stop : Nat) (before : a ≤ b) :
    widthFloor (widthPrefix advances) b stop ≤ widthFloor (widthPrefix advances) a stop := by
  have increasing := width_monotone advances before
  unfold widthFloor
  split <;> split <;> omega

/-- A space has zero minimum advance and the final cluster remains outside both sums. -/
private theorem width_floor_witness :
    widthFloor (widthPrefix [4,0,8,2]) 1 4 ≤ widthFloor (widthPrefix [4,0,8,2]) 0 4 :=
  width_floor [4,0,8,2] 0 1 4 (by decide)

/-- The lower bound uses the same saturation threshold as the overrun component. -/
def floorCost (low available : Nat) : Nat := min (low - available) lineCeiling

/-- A tie on overrun must continue so an earlier or cheaper break can still win. -/
theorem floor_stop (low available best : Nat) :
    Search.stop low available best = true ↔ best < floorCost low available := by
  simp only [Search.stop,decide_eq_true_eq,floorCost,lineCeiling]
  omega

/-- A one-unit overrun ties the current cost. -/
private theorem floor_stop_witness :
    Search.stop 17 16 1 = true ↔ 1 < floorCost 17 16 :=
  floor_stop 17 16 1

/-- The bound survives the addition of any reached prefix cost. -/
theorem floor_rank (reader : SavedReader) (available earlier later actual previous : Nat)
    (ordered : earlier ≤ later) (valid : later ≤ actual) :
    floorCost earlier available ≤ lineSum reader previous (actual - available) := by
  rw [line_sum]
  unfold floorCost
  omega

/-- A prefix already at the ceiling cannot overflow the comparison. -/
private theorem floor_rank_witness :
    floorCost 5 3 ≤ lineSum .rust lineCeiling (7 - 3) :=
  floor_rank .rust 3 5 6 7 lineCeiling (by decide) (by decide)

/-- The first reachable start installs its rank without comparing an uninitialized node. -/
def pickLine (kept : Option LineRank) (rank : LineRank) : LineRank :=
  match kept with
  | none => rank
  | some prior => if Search.precedes rank prior then rank else prior

/-- A missing row is charged even though its predecessor is unreachable. -/
def pruneScan (available : Nat) (kept : Option LineRank) :
    List (Option (Nat × LineRank)) → Option LineRank × Nat
  | [] => (kept,0)
  | none :: rest =>
    let result := pruneScan available kept rest
    (result.1,1 + result.2)
  | some (low,rank) :: rest =>
    let next := pickLine kept rank
    if Search.stop low available next.1 then (some next,1)
    else
      let result := pruneScan available (some next) rest
      (result.1,1 + result.2)

/-- The exhaustive answer includes any rank installed before entering the remaining interval. -/
def fullWinner (kept : Option LineRank) (rows : List (Option (Nat × LineRank))) : Option LineRank :=
  bestRank (kept.toList ++ rows.filterMap (fun row => row.map Prod.snd))

/-- Count every inspected slot through the first reachable bound strictly above the final minimum. -/
def visitsUntil (available best : Nat) : List (Option (Nat × LineRank)) → Nat
  | [] => 0
  | none :: rest => 1 + visitsUntil available best rest
  | some (low,_) :: rest =>
    if best < floorCost low available then 1 else 1 + visitsUntil available best rest

/-- A bound on one reachable row also bounds all subsequent reachable ranks in visit order. -/
def respectsFloor (available : Nat) : List (Option (Nat × LineRank)) → Prop
  | [] => True
  | none :: rest => respectsFloor available rest
  | some (low,_) :: rest =>
    (∀ later rank, some (later,rank) ∈ rest → floorCost low available ≤ rank.1) ∧
    respectsFloor available rest

/-- Removing an unreachable slot has no effect on the unpruned winner. -/
private theorem full_skip (kept : Option LineRank) (rest : List (Option (Nat × LineRank))) :
    fullWinner kept (none :: rest) = fullWinner kept rest := by
  simp [fullWinner]

/-- A reachable slot and the installed rank form the first comparison of the unpruned scan. -/
private theorem full_step (kept : Option LineRank) (low : Nat) (rank : LineRank)
    (rest : List (Option (Nat × LineRank))) :
    fullWinner kept (some (low,rank) :: rest) = fullWinner (some (pickLine kept rank)) rest := by
  cases kept <;> rfl

/-- Read the overrun component when an exhaustive winner exists. -/
def winnerOverrun (winner : Option LineRank) : Nat :=
  (winner.map Prod.fst).getD lineCeiling

/-- The overrun of the exhaustive winner crosses the threshold precisely when the current minimum does. -/
private theorem full_threshold (available low : Nat) (next : LineRank)
    (rest : List (Option (Nat × LineRank)))
    (safe : ∀ later rank, some (later,rank) ∈ rest → floorCost low available ≤ rank.1) :
    (winnerOverrun (fullWinner (some next) rest) < floorCost low available ↔
      next.1 < floorCost low available) ∧
    (next.1 < floorCost low available → fullWinner (some next) rest = some next) := by
  let ranks := rest.filterMap (fun row => row.map Prod.snd)
  change ((Search.best next ranks).1 < floorCost low available ↔ next.1 < floorCost low available) ∧
    (next.1 < floorCost low available → some (Search.best next ranks) = some next)
  obtain ⟨member,minimum⟩ := Search.minimum next ranks
  have first := List.all_eq_true.mp minimum next List.mem_cons_self
  simp only [Bool.not_eq_true',Search.precedes,decide_eq_false_iff_not] at first
  rcases List.mem_cons.mp member with eq | later
  · simp [eq]
  obtain ⟨row,found,entry⟩ := List.mem_filterMap.mp later
  rcases row with _ | ⟨width,rank⟩
  · simp at entry
  simp only [Option.map_some,Option.some.injEq] at entry
  subst rank
  have lower := safe width _ found
  constructor
  · omega
  intro lt
  omega

/-- Pruning preserves the predecessor, both accumulated costs and the exact number of inspected slots. -/
theorem prune_scan (available : Nat) (kept : Option LineRank) (rows : List (Option (Nat × LineRank)))
    (safe : respectsFloor available rows) :
    pruneScan available kept rows =
      (fullWinner kept rows,visitsUntil available (winnerOverrun (fullWinner kept rows)) rows) := by
  induction rows generalizing kept with
  | nil => cases kept <;> rfl
  | cons row rest ih =>
    cases row with
    | none =>
      rw [pruneScan,full_skip,visitsUntil,ih kept safe]
    | some data =>
      obtain ⟨low,rank⟩ := data
      rw [respectsFloor] at safe
      obtain ⟨threshold,chosen⟩ := full_threshold available low (pickLine kept rank) rest safe.1
      rw [pruneScan,full_step,visitsUntil]
      simp only [floor_stop,threshold]
      split
      · rename_i stops
        rw [chosen stops]
      · rw [ih _ safe.2]

/-- A forbidden slot is charged, a tie is inspected, and a later strict excess ends the scan. -/
private theorem prune_scan_witness :
    pruneScan 5 none [some (4,0,9,6),none,some (5,0,9,3),some (7,2,0,1),some (8,3,0,0)] =
      (fullWinner none [some (4,0,9,6),none,some (5,0,9,3),some (7,2,0,1),some (8,3,0,0)],
        visitsUntil 5 (winnerOverrun (fullWinner none
          [some (4,0,9,6),none,some (5,0,9,3),some (7,2,0,1),some (8,3,0,0)]))
          [some (4,0,9,6),none,some (5,0,9,3),some (7,2,0,1),some (8,3,0,0)]) :=
  prune_scan 5 none [some (4,0,9,6),none,some (5,0,9,3),some (7,2,0,1),some (8,3,0,0)]
    (by simp [respectsFloor,floorCost,lineCeiling] <;> omega)

/-- A reachable slot adds its exact edge price to the accumulated rank.
The width floor uses cluster ordinals while the predecessor retains the original byte offset. -/
def regularRows (advances : List Nat) (ordinal : Nat → Nat) (price : EdgePrice) (stop : Nat)
    (slots : List (Option LineEntry)) : List (Option (Nat × LineRank)) :=
  slots.map fun slot => slot.map fun entry =>
    (widthFloor (widthPrefix advances) (ordinal entry.1) (ordinal stop),extendLine .rust price stop entry)

/-- Ordered predecessor offsets and valid edge measurements suffice to protect all skipped ranks. -/
private theorem regular_safe (advances : List Nat) (ordinal : Nat → Nat) (price : EdgePrice)
    (available stop : Nat) (slots : List (Option LineEntry))
    (sorted : (slots.filterMap id).Pairwise (fun a b => b.1 < a.1))
    (indexed : ∀ a b, a < b → ordinal a ≤ ordinal b)
    (valid : ∀ entry ∈ slots.filterMap id,
      floorCost (widthFloor (widthPrefix advances) (ordinal entry.1) (ordinal stop)) available ≤
        (price entry.1 stop).1) :
    respectsFloor available (regularRows advances ordinal price stop slots) := by
  induction slots with
  | nil => trivial
  | cons slot rest ih =>
    cases slot with
    | none =>
      simp only [List.filterMap_cons,id_eq] at sorted valid
      exact ih sorted valid
    | some head =>
      simp only [List.filterMap_cons,id_eq,List.pairwise_cons] at sorted valid
      rw [regularRows,List.map_cons,Option.map_some,respectsFloor]
      refine ⟨?_,ih sorted.2 (fun x hx => valid x (List.mem_cons_of_mem _ hx))⟩
      intro later rank member
      obtain ⟨row,found,e⟩ := List.mem_map.mp member
      rcases row with _ | entry
      · simp at e
      simp only [Option.map_some,Option.some.injEq,Prod.mk.injEq] at e
      rw [← e.2]
      have present : entry ∈ rest.filterMap id := List.mem_filterMap.mpr ⟨some entry,found,rfl⟩
      have order := indexed _ _ (sorted.1 entry present)
      have bound := width_floor advances _ _ (ordinal stop) order
      have edge := valid entry (List.mem_cons_of_mem _ present)
      simp only [extendLine,line_sum,floorCost] at edge ⊢
      omega

/-- Discarding unreachable slots yields exactly the ranks of the reached predecessors in reverse order. -/
private theorem regular_full (advances : List Nat) (ordinal : Nat → Nat) (price : EdgePrice)
    (stop : Nat) (slots : List (Option LineEntry)) :
    fullWinner none (regularRows advances ordinal price stop slots) =
      bestRank ((slots.filterMap id).map (extendLine .rust price stop)) := by
  have same : (regularRows advances ordinal price stop slots).filterMap (fun row => row.map Prod.snd) =
      (slots.filterMap id).map (extendLine .rust price stop) := by
    induction slots with
    | nil => rfl
    | cons slot rest ih =>
      cases slot <;> simp [regularRows] at ih ⊢ <;> exact ih
  simp [fullWinner,same]

/-- Every reader selects the same predecessor as the pruned search through a raw mandatory partition. -/
theorem regular_inspection (reader : SavedReader) (advances : List Nat) (ordinal : Nat → Nat)
    (price : EdgePrice) (available stop : Nat) (mandatory : List Nat)
    (table : List LineEntry) (slots : List (Option LineEntry))
    (ordered : (table.map Prod.fst).Pairwise (· < ·))
    (partitioned : slots.filterMap id =
      (table.filter (fun entry => lineOpen .rust mandatory entry.1 stop)).reverse)
    (indexed : ∀ a b, a < b → ordinal a ≤ ordinal b)
    (valid : ∀ entry ∈ slots.filterMap id,
      floorCost (widthFloor (widthPrefix advances) (ordinal entry.1) (ordinal stop)) available ≤
        (price entry.1 stop).1) :
    pruneScan available none (regularRows advances ordinal price stop slots) =
      (searchRank reader price mandatory table stop,
        visitsUntil available (winnerOverrun (searchRank reader price mandatory table stop))
          (regularRows advances ordinal price stop slots)) := by
  have sorted : (slots.filterMap id).Pairwise (fun a b => b.1 < a.1) := by
    rw [partitioned,List.pairwise_reverse]
    exact (List.pairwise_map.mp ordered).filter _
  have equal : fullWinner none (regularRows advances ordinal price stop slots) =
      searchRank reader price mandatory table stop := by
    rw [regular_full,partitioned,List.map_reverse,search_rank reader _ _ _ _ ordered,
      ← search_rank .rust _ _ _ _ ordered]
    rfl
  rw [prune_scan _ _ _ (regular_safe advances ordinal price available stop slots sorted indexed valid),equal]

/-- An unreachable predecessor follows a mandatory break.
Its inspection costs one unit but cannot affect the winner. -/
private theorem regular_inspection_witness :
    pruneScan 3 none (regularRows [2,3,3,7] id (fun x y => (y - x,0)) 4 [some (3,0,8,1),none,some (1,0,0,0)]) =
      (searchRank .racket (fun x y => (y - x,0)) [1] [(0,0,0,0),(1,0,0,0),(3,0,8,1)] 4,
        visitsUntil 3 (winnerOverrun
          (searchRank .racket (fun x y => (y - x,0)) [1] [(0,0,0,0),(1,0,0,0),(3,0,8,1)] 4))
          (regularRows [2,3,3,7] id (fun x y => (y - x,0)) 4 [some (3,0,8,1),none,some (1,0,0,0)])) :=
  regular_inspection .racket [2,3,3,7] id (fun x y => (y - x,0)) 3 4 [1]
    [(0,0,0,0),(1,0,0,0),(3,0,8,1)] [some (3,0,8,1),none,some (1,0,0,0)]
    (by decide) (by decide) (fun _ _ h => Nat.le_of_lt h)
    (by simp [widthFloor,widthPrefix,floorCost,lineCeiling])

/-- No regular search inspects a raw slot twice at the same endpoint. -/
theorem inspection_bound (available : Nat) (kept : Option LineRank) (rows : List (Option (Nat × LineRank))) :
    (pruneScan available kept rows).2 ≤ rows.length := by
  induction rows generalizing kept with
  | nil => simp [pruneScan]
  | cons row rest ih =>
    cases row with
    | none => simpa [pruneScan,Nat.add_comm] using Nat.add_le_add_left (ih kept) 1
    | some value =>
      obtain ⟨low,rank⟩ := value
      simp only [pruneScan,List.length_cons]
      split
      · simp
      · simpa [Nat.add_comm] using Nat.add_le_add_left (ih (some (pickLine kept rank))) 1

/-- A strict excess on the first slot can leave a forbidden slot uninspected. -/
private theorem inspection_bound_witness :
    (pruneScan 3 (some (0,9,8)) [some (5,2,0,4),none]).2 ≤
      ([some (5,2,0,4),none] : List (Option (Nat × LineRank))).length :=
  inspection_bound 3 (some (0,9,8)) [some (5,2,0,4),none]

/-- If every lower bound fits, a regular search charges the entire raw partition. -/
theorem fitting_partition (available : Nat) (kept : Option LineRank) (rows : List (Option (Nat × LineRank)))
    (fits : ∀ low rank, some (low,rank) ∈ rows → low ≤ available) :
    (pruneScan available kept rows).2 = rows.length := by
  induction rows generalizing kept with
  | nil => rfl
  | cons row rest ih =>
    have tail := fun low rank (mem : some (low,rank) ∈ rest) => fits low rank (List.mem_cons_of_mem _ mem)
    cases row with
    | none => simp [pruneScan,ih _ tail,Nat.add_comm]
    | some value =>
      obtain ⟨low,rank⟩ := value
      have bound := fits low rank List.mem_cons_self
      simp [pruneScan,Search.stop,Nat.not_lt.mpr bound,ih _ tail,Nat.add_comm]

/-- Fitting the available width exactly still charges the last forbidden slot. -/
private theorem fitting_partition_witness :
    (pruneScan 5 none [some (5,0,0,8),none]).2 = 2 :=
  fitting_partition 5 none [some (5,0,0,8),none] (by simp)

/-- A single paragraph with every raw break admitted inspects a triangular number of slots. -/
def denseInspections (ends : Nat) : Nat :=
  ((List.range ends).map Nat.succ).sum

/-- The exact dense charge can be checked before constructing quadratic line tables. -/
theorem dense_inspections (ends : Nat) : 2 * denseInspections ends = ends * (ends + 1) := by
  induction ends with
  | zero => rfl
  | succ n ih =>
    rw [denseInspections,List.range_succ,List.map_append,List.sum_append,List.map_singleton,
      List.sum_singleton,← denseInspections,Nat.mul_add,ih]
    rw [Nat.add_mul n 1,Nat.mul_add n (n + 1) 1,Nat.one_mul,Nat.mul_one]
    omega

/-- Four thousand possible line ends require more than eight million inspections. -/
private theorem dense_inspections_witness :
    2 * denseInspections 4000 = 4000 * (4000 + 1) :=
  dense_inspections 4000

/-- A work counter needs only the overrun and the floor of each reachable start. -/
def workRows (rows : List (Option (Nat × LineRank))) : List (Option (Nat × Nat)) :=
  rows.map fun row => row.map fun value => (value.1,value.2.1)

/-- The projected counter never reads a penalty, a line count or a tie-breaking byte offset. -/
def countRegular (available : Nat) (kept : Option Nat) :
    List (Option (Nat × Nat)) → Option Nat × Nat
  | [] => (kept,0)
  | none :: rest =>
    let result := countRegular available kept rest
    (result.1,1 + result.2)
  | some (low,cost) :: rest =>
    let best := min (kept.getD cost) cost
    if best < floorCost low available then (some best,1)
    else
      let result := countRegular available (some best) rest
      (result.1,1 + result.2)

/-- Dropping the secondary cost commutes with each comparison. -/
private theorem pick_overrun (kept : Option LineRank) (rank : LineRank) :
    (pickLine kept rank).1 = min ((kept.map Prod.fst).getD rank.1) rank.1 := by
  cases kept with
  | none => simp [pickLine]
  | some saved =>
    simp only [pickLine,Search.precedes,decide_eq_true_eq,Option.map_some,Option.getD_some]
    split <;> omega

/-- The projected search reports exactly the same overrun and work even without a width hypothesis. -/
theorem count_regular (available : Nat) (kept : Option LineRank) (rows : List (Option (Nat × LineRank))) :
    countRegular available (kept.map Prod.fst) (workRows rows) =
      ((pruneScan available kept rows).1.map Prod.fst,(pruneScan available kept rows).2) := by
  induction rows generalizing kept with
  | nil => rfl
  | cons row rest ih =>
    rw [workRows,List.map_cons,← workRows]
    cases row with
    | none => simp [countRegular,pruneScan,ih]
    | some value =>
      obtain ⟨low,rank⟩ := value
      have step := ih (some (pickLine kept rank))
      rw [Option.map_some] at step
      simp only [Option.map_some,countRegular,pruneScan,floor_stop,← pick_overrun]
      split
      · rfl
      · rw [step]

/-- Earlier ranks can improve the penalty while leaving the count unchanged. -/
private theorem count_regular_witness :
    countRegular 3 ((some (0,7,4) : Option LineRank).map Prod.fst)
      (workRows [some (3,0,1,3),none,some (5,2,0,0)]) =
      ((pruneScan 3 (some (0,7,4)) [some (3,0,1,3),none,some (5,2,0,0)]).1.map Prod.fst,
        (pruneScan 3 (some (0,7,4)) [some (3,0,1,3),none,some (5,2,0,0)]).2) :=
  count_regular 3 (some (0,7,4)) [some (3,0,1,3),none,some (5,2,0,0)]

/-- A widow pass can change the predecessor or the penalty without increasing the number of inspections. -/
theorem retry_inspections (available : Nat) (first second : List (Option (Nat × LineRank)))
    (same : workRows first = workRows second) :
    (pruneScan available none first).2 = (pruneScan available none second).2 := by
  have one := count_regular available none first
  have two := count_regular available none second
  rw [same,two] at one
  exact (Prod.mk.inj one.symm).2

/-- The second pass prices a late break differently. -/
private theorem retry_inspections_witness :
    (pruneScan 9 none [some (7,0,0,5),some (9,0,3,2)]).2 =
      (pruneScan 9 none [some (7,0,8,5),some (9,0,3,2)]).2 :=
  retry_inspections 9 [some (7,0,0,5),some (9,0,3,2)] [some (7,0,8,5),some (9,0,3,2)] rfl

end Jlreq.Wire
