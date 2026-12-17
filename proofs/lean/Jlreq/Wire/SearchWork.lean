-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Wire.LineAddresses

/-!
# Search charges within a mandatory partition

A forbidden break is still a possible start in the raw candidate array.
Only reached starts pay for the intervening clusters, constructs and tabs.
The second search keeps the charge of the first pass.
-/

namespace Jlreq.Wire

/-- The protocol uses the default limit for paragraph transitions. -/
def searchLimit : Nat := 8000000

/-- Reject machine overflow before comparing the exact sum with the configured limit. -/
def checkedCharge (capacity limit used amount : Nat) : Option Nat :=
  let next := used + amount
  if next > capacity then none else if next > limit then none else some next

/-- Machine overflow cannot mask an affordable transition. -/
theorem checked_charge (capacity limit used amount : Nat) (fits : limit ≤ capacity) :
    checkedCharge capacity limit used amount =
      if used + amount ≤ limit then some (used + amount) else none := by
  simp only [checkedCharge]
  by_cases ok : used + amount ≤ limit
  · simp [Nat.not_lt.mpr (Nat.le_trans ok fits),Nat.not_lt.mpr ok,ok]
  · simp [ok,Nat.lt_of_not_ge ok]

/-- A positive final charge may reach the limit exactly. -/
private theorem checked_charge_witness :
    checkedCharge 8000000 8000000 7999999 1 = some 8000000 :=
  checked_charge _ _ _ _ (by decide)

/-- Rust stops at the first refused inspection. -/
def chargeAll (capacity limit : Nat) : Nat → List Nat → Option Nat
  | used,[] => some used
  | used,amount :: rest => (checkedCharge capacity limit used amount).bind
      fun next => chargeAll capacity limit next rest

/-- Admitting a sequence depends only on its exact sum, including prior charges. -/
theorem charge_all (capacity limit used : Nat) (amounts : List Nat)
    (fits : limit ≤ capacity) (initial : used ≤ limit) :
    chargeAll capacity limit used amounts =
      if used + amounts.sum ≤ limit then some (used + amounts.sum) else none := by
  induction amounts generalizing used with
  | nil => simp [chargeAll,initial]
  | cons amount rest ih =>
    simp only [chargeAll,checked_charge _ _ _ _ fits,List.sum_cons,← Nat.add_assoc]
    split
    · rename_i ok
      exact ih _ ok
    · rename_i over
      have absent : ¬ used + amount + rest.sum ≤ limit := by omega
      simp [absent]

/-- A later inspection can exhaust an otherwise admitted search. -/
private theorem charge_all_witness :
    chargeAll 12 10 2 [1,7,1] = none :=
  charge_all _ _ _ _ (by decide) (by decide)

/-- One or more measured clusters ending at a possible cut.
A forced end is always admitted. -/
structure ChargeStep where
  /-- Number of original clusters traversed. -/
  width : Nat
  /-- A declared cut that remains after removing furiwake interiors. -/
  declared : Bool
  /-- An allowed endpoint, including an implicit line tab. -/
  permitted : Bool
  /-- The right edge closes the mandatory partition. -/
  forced : Bool
  /-- At least one traversed cluster is a line tab. -/
  tab : Bool

/-- A scan may pass a declared cut without opening a new line there. -/
def reachedEnd (step : ChargeStep) : Bool := step.forced || step.permitted

/-- Newest starts come first.
A forbidden start has no distance, but still costs one inspection. -/
abbrev SearchStart := Option (Nat × Bool)

/-- A pending line grows by the whole interval and remembers every intervening tab. -/
def growSpan (step : ChargeStep) (start : SearchStart) : SearchStart :=
  start.map fun (distance,tab) => (distance + step.width,tab || step.tab)

/-- Separate the raw inspection, special measurement and optional tab preparation. -/
def chargeSpan (constructs : Nat) : SearchStart → List Nat
  | none => [1]
  | some (distance,tab) => [1] ++ [distance + constructs] ++ if tab then [distance + 1] else []

/-- A forbidden start does not incur the costs of a line measurement. -/
theorem charge_span (constructs : Nat) (start : SearchStart) :
    (chargeSpan constructs start).sum = 1 +
      match start with
      | none => 0
      | some (n,tab) => n + constructs + (if tab then n + 1 else 0) := by
  rcases start with _ | ⟨n,tab⟩
  · rfl
  · cases tab <;> simp [chargeSpan,Nat.add_assoc]

/-- One reached span contains two original clusters, a tab and one construct. -/
private theorem charge_span_witness :
    (chargeSpan 1 (some (2,true))).sum = 7 :=
  charge_span _ _

/-- All reached starts and the subset whose spans cross a tab. -/
structure SpanTotals where
  /-- Number of reached starts. -/
  active : Nat
  /-- Sum of cluster distances from reached starts. -/
  lengths : Nat
  /-- Number of reached starts at or before the latest tab. -/
  tabs : Nat
  /-- Sum of distances for the subset containing a tab. -/
  tabLengths : Nat

/-- Add one reachable span while scanning from the newest start to the oldest. -/
def collectSpan (n : Nat) (tab : Bool) (state : SpanTotals) : SpanTotals :=
  ⟨state.active + 1,state.lengths + n,state.tabs + (if tab then 1 else 0),
    state.tabLengths + (if tab then n else 0)⟩

/-- Project a list of raw starts onto four sums. -/
def spanTotals : List SearchStart → SpanTotals
  | [] => ⟨0,0,0,0⟩
  | none :: rest => spanTotals rest
  | some (n,tab) :: rest => collectSpan n tab (spanTotals rest)

/-- Extend the entire partition at once, including spans crossing more than one tab. -/
def growTotals (step : ChargeStep) (state : SpanTotals) : SpanTotals :=
  let lengths := state.lengths + step.width * state.active
  let tabs := if step.tab then state.active else state.tabs
  let marked := if step.tab then lengths else state.tabLengths + step.width * tabs
  ⟨state.active,lengths,tabs,marked⟩

/-- Replacing the tab subset at a new tab counts every crossing span exactly once. -/
theorem grow_totals (step : ChargeStep) (starts : List SearchStart) :
    spanTotals (starts.map (growSpan step)) = growTotals step (spanTotals starts) := by
  induction starts with
  | nil => simp [spanTotals,growTotals]
  | cons head rest ih =>
    rcases head with _ | ⟨n,tab⟩
    · simp only [List.map_cons,growSpan,Option.map_none,spanTotals] at *
      exact ih
    · rw [List.map_cons]
      change collectSpan (n + step.width) (tab || step.tab) (spanTotals (rest.map (growSpan step))) = _
      rw [ih]
      cases t : step.tab <;> cases tab <;>
        simp [spanTotals,growTotals,collectSpan,t,Nat.mul_add] <;> omega

/-- One preceding tab, one new tab and one forbidden cut. -/
private theorem grow_totals_witness :
    spanTotals ([some (1,true),none,some (3,false)].map (growSpan ⟨2,true,true,false,true⟩)) =
      growTotals ⟨2,true,true,false,true⟩ (spanTotals [some (1,true),none,some (3,false)]) :=
  grow_totals _ _

/-- Compute all line measurement charges from sums and counts. -/
def spanCharge (constructs raw : Nat) (s : SpanTotals) : Nat :=
  raw + s.lengths + s.active * constructs + s.tabLengths + s.tabs

/-- Raw starts contribute one unit even when no line can start there. -/
theorem span_charge (constructs : Nat) (starts : List SearchStart) :
    (starts.flatMap (chargeSpan constructs)).sum =
      spanCharge constructs starts.length (spanTotals starts) := by
  induction starts with
  | nil => simp [spanTotals,spanCharge]
  | cons head rest ih =>
    rw [List.flatMap_cons,List.sum_append,charge_span,ih]
    rcases head with _ | ⟨n,tab⟩
    · simp [spanCharge,spanTotals] <;> omega
    · cases tab <;> simp [spanCharge,spanTotals,collectSpan,Nat.add_mul] <;> omega

/-- The blocked start contributes a unit in addition to the cost of the measured line. -/
private theorem span_charge_witness :
    ([none,some (3,true)].flatMap (chargeSpan 2)).sum =
      spanCharge 2 2 (spanTotals [none,some (3,true)]) :=
  span_charge _ _

/-- The paragraph origin and each new mandatory partition have one reachable start. -/
def initialStarts : List SearchStart := [some (0,false)]

/-- Admitted ends inspect all preceding candidates in reverse order. -/
def endCharges (constructs : Nat) (step : ChargeStep) (moved : List SearchStart) : List Nat :=
  if reachedEnd step then moved.flatMap (chargeSpan constructs) else []

/-- Close a mandatory partition or retain the new start for subsequent ends. -/
def keepStarts (step : ChargeStep) (moved : List SearchStart) : List SearchStart :=
  if step.forced then initialStarts
  else if step.permitted then some (0,false) :: moved
  else if step.declared then none :: moved
  else moved

/-- The inspection trace of one unpruned search, including the cost of tab measurement. -/
def searchCharges (constructs : Nat) (starts : List SearchStart) : List ChargeStep → List Nat
  | [] => []
  | step :: rest =>
    let moved := starts.map (growSpan step)
    endCharges constructs step moved ++ searchCharges constructs (keepStarts step moved) rest

/-- One blocked start, two cuts with a crossing tab and a final partition of one cluster. -/
def exampleWork : List ChargeStep :=
  [⟨1,true,false,false,false⟩,⟨1,false,true,false,true⟩,⟨1,true,false,true,false⟩,⟨1,false,true,false,false⟩]

/-- Count the possible starts since the last mandatory cut, excluding the origin. -/
structure WorkState where
  /-- Total spent over the entire prefix. -/
  used : Nat
  /-- Raw candidates after the partition origin. -/
  raw : Nat
  /-- Sums and counts for the reached starts. -/
  spans : SpanTotals

/-- A new partition keeps the cumulative charge. -/
def freshWork (used : Nat) : WorkState := ⟨used,0,⟨1,0,0,0⟩⟩

/-- The accumulator used by Haskell for single atoms and Racket for measured groups. -/
def workStep (constructs : Nat) (state : WorkState) (step : ChargeStep) : WorkState :=
  let admitted := reachedEnd step
  let raw := if admitted || step.declared then state.raw + 1 else state.raw
  let moved := growTotals step state.spans
  let used := if admitted then state.used + spanCharge constructs raw moved else state.used
  if step.forced then freshWork used
  else ⟨used,raw,if admitted then collectSpan 0 false moved else moved⟩

/-- Relate a nonempty stack of candidate starts to the stored counters. -/
def pendingWork (used : Nat) (starts : List SearchStart) : WorkState :=
  ⟨used,starts.length - 1,spanTotals starts⟩

/-- Each counter update matches a complete visit to the current endpoint. -/
theorem work_step (constructs used : Nat) (starts : List SearchStart)
    (step : ChargeStep) (nonempty : starts ≠ []) :
    workStep constructs (pendingWork used starts) step =
      pendingWork (used + (endCharges constructs step (starts.map (growSpan step))).sum)
        (keepStarts step (starts.map (growSpan step))) := by
  have positive := List.length_pos_iff.mpr nonempty
  have raw : starts.length - 1 + 1 = starts.length := by omega
  cases force : step.forced <;> cases permitted : step.permitted <;> cases written : step.declared <;>
    simp [workStep,pendingWork,endCharges,keepStarts,reachedEnd,force,permitted,written,
      span_charge,spanTotals,grow_totals,raw] <;> rfl

/-- A forced endpoint charges the preceding spans before resetting the active starts. -/
private theorem work_step_witness :
    workStep 1 (pendingWork 3 [none,some (2,false)]) ⟨1,true,true,true,true⟩ =
      pendingWork (3 + (endCharges 1 ⟨1,true,true,true,true⟩ [none,some (3,true)]).sum) initialStarts :=
  work_step 1 3 [none,some (2,false)] ⟨1,true,true,true,true⟩ (by decide)

/-- The next endpoint always has at least the current partition origin. -/
private theorem keep_nonempty (step : ChargeStep) (starts : List SearchStart) (h : starts ≠ []) :
    keepStarts step (starts.map (growSpan step)) ≠ [] := by
  cases force : step.forced <;> cases allow : step.permitted <;> cases written : step.declared <;>
    simp [keepStarts,force,allow,written,initialStarts,h]

/-- The counters sum all inspections, including the charges from previous partitions. -/
theorem work_total (constructs used : Nat) (starts : List SearchStart)
    (steps : List ChargeStep) (nonempty : starts ≠ []) :
    (steps.foldl (workStep constructs) (pendingWork used starts)).used =
      used + (searchCharges constructs starts steps).sum := by
  induction steps generalizing used starts with
  | nil => simp [pendingWork,searchCharges]
  | cons step rest ih =>
    rw [List.foldl_cons,work_step _ _ _ _ nonempty]
    simp only [ih _ _ (keep_nonempty step starts nonempty),searchCharges,List.sum_append,Nat.add_assoc]

/-- The compulsory third endpoint prevents a later scan from charging the first two again. -/
private theorem work_total_witness :
    (exampleWork.foldl (workStep 2) (freshWork 0)).used =
      0 + (searchCharges 2 initialStarts exampleWork).sum :=
  work_total _ _ initialStarts _ (by decide)

/-- A group with no intervening cut retains its original cluster count and each line tab. -/
def mergeVisit (n : Nat) (tab : Bool) (step : ChargeStep) : ChargeStep :=
  { step with width := n + step.width, tab := tab || step.tab }

/-- A cluster strictly inside a measured group has no candidate. -/
def silentVisit (n : Nat) (tab : Bool) : ChargeStep := ⟨n,false,false,false,tab⟩

/-- Skipping a noncandidate preserves every inspection, including a tab before the endpoint. -/
theorem merge_visit (constructs : Nat) (starts : List SearchStart)
    (n : Nat) (tab : Bool) (step : ChargeStep) (rest : List ChargeStep) :
    searchCharges constructs starts (silentVisit n tab :: step :: rest) =
      searchCharges constructs starts (mergeVisit n tab step :: rest) := by
  have grow : growSpan step ∘ growSpan (silentVisit n tab) = growSpan (mergeVisit n tab step) := by
    funext start
    rcases start with _ | ⟨distance,marked⟩
    · rfl
    · simp [growSpan,mergeVisit,silentVisit,Nat.add_assoc,Bool.or_assoc]
  have keep (xs : List SearchStart) : keepStarts (silentVisit n tab) xs = xs := rfl
  simp only [searchCharges,keep,List.map_map,grow]
  rfl

/-- The first cluster of an item may carry the tab. -/
private theorem merge_visit_witness :
    searchCharges 0 initialStarts [silentVisit 1 true,⟨1,false,true,false,false⟩] =
      searchCharges 0 initialStarts [mergeVisit 1 true ⟨1,false,true,false,false⟩] :=
  merge_visit _ _ _ _ _ _

/-- Treating the last cut as mandatory changes no later partition. -/
theorem final_charge (constructs : Nat) (starts : List SearchStart) (step : ChargeStep) :
    searchCharges constructs starts [{ step with permitted := true }] =
      searchCharges constructs starts [{ step with forced := true }] := by
  have same : growSpan { step with permitted := true } = growSpan { step with forced := true } := rfl
  simp [searchCharges,endCharges,reachedEnd,same]

/-- Haskell may see an implicit terminal cut without an explicit mandatory break. -/
private theorem final_charge_witness :
    searchCharges 2 initialStarts [⟨2,false,true,false,false⟩] =
      searchCharges 2 initialStarts [⟨2,false,false,true,false⟩] :=
  final_charge _ _ ⟨2,false,false,false,false⟩

/-- OCaml sums start ordinals instead of storing distances from the current end. -/
structure OriginState where
  /-- Current ordinal in the original shaped text. -/
  position : Nat
  /-- Index of the next raw candidate. -/
  candidate : Nat
  /-- Index of the last mandatory candidate. -/
  partition : Nat
  /-- Number of reached candidate starts. -/
  reached : Nat
  /-- Sum of the reached start ordinals. -/
  origins : Nat
  /-- Number of starts with at least one intervening tab. -/
  marked : Nat
  /-- Sum of the corresponding start ordinals. -/
  markedOrigins : Nat
  /-- Inspections already charged. -/
  used : Nat

/-- Positions and indices denote different units even in a single mandatory partition. -/
def originState (s : OriginState) (w : WorkState) : Prop :=
  s.used = w.used ∧ s.candidate = s.partition + (w.raw + 1) ∧
  s.reached = w.spans.active ∧ s.marked = w.spans.tabs ∧
  s.origins + w.spans.lengths = s.reached * s.position ∧
  s.markedOrigins + w.spans.tabLengths = s.marked * s.position

/-- Initial counters for the implicit mandatory origin. -/
def initialOrigin : OriginState := ⟨0,1,0,1,0,0,0,0⟩

/-- Compute the extra cost before admitting a new start at the current end. -/
def originCharge (constructs : Nat) (s : OriginState) (step : ChargeStep) : Nat :=
  let finish := s.position + step.width
  let tabs := if step.tab then s.reached else s.marked
  let tabOrigins := if step.tab then s.origins else s.markedOrigins
  let spans := s.reached * (finish + constructs) - s.origins
  let extra := tabs * (finish + 1) - tabOrigins
  s.candidate - s.partition + spans + extra

/-- The difference of the ordinal sums is the total length of the measured spans. -/
theorem origin_charge (constructs : Nat) (s : OriginState) (w : WorkState)
    (step : ChargeStep) (same : originState s w) :
    originCharge constructs s step =
      spanCharge constructs (w.raw + 1) (growTotals step w.spans) := by
  obtain ⟨_,index,active,marked,spans,tabs⟩ := same
  rw [active] at spans
  rw [marked] at tabs
  cases hasTab : step.tab <;>
    simp [originCharge,spanCharge,growTotals,hasTab,index,active,marked,Nat.mul_add,
      Nat.mul_comm step.width] <;> omega

/-- The second start is farther from the origin than the first. -/
private theorem origin_charge_witness :
    originCharge 2 ⟨3,4,1,2,4,1,1,6⟩ ⟨2,true,true,false,true⟩ =
      spanCharge 2 3 (growTotals ⟨2,true,true,false,true⟩ ⟨2,2,1,2⟩) :=
  origin_charge 2 _ ⟨6,2,⟨2,2,1,2⟩⟩ _ ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- Visit a raw candidate or advance the ordinal through a run with no cut. -/
def originStep (constructs : Nat) (s : OriginState) (step : ChargeStep) : OriginState :=
  let finish := s.position + step.width
  let admitted := reachedEnd step
  let tabs := if step.tab then s.reached else s.marked
  let tabOrigins := if step.tab then s.origins else s.markedOrigins
  let index := if admitted || step.declared then s.candidate + 1 else s.candidate
  let used := if admitted then s.used + originCharge constructs s step else s.used
  if step.forced then ⟨finish,index,s.candidate,1,finish,0,0,used⟩
  else ⟨finish,index,s.partition,if admitted then s.reached + 1 else s.reached,
    if admitted then s.origins + finish else s.origins,tabs,tabOrigins,used⟩

/-- Growing the two sets of spans is exactly dual to advancing the ordinal. -/
private theorem origin_distances (s : OriginState) (w : WorkState) (step : ChargeStep)
    (same : originState s w) :
    let moved := growTotals step w.spans
    let finish := s.position + step.width
    let tabs := if step.tab then s.reached else s.marked
    s.origins + moved.lengths = s.reached * finish ∧
      moved.active = s.reached ∧ moved.tabs = tabs ∧
      (if step.tab then s.origins else s.markedOrigins) + moved.tabLengths = tabs * finish := by
  obtain ⟨_,_,active,marked,spans,tabs⟩ := same
  rw [active] at spans
  rw [marked] at tabs
  cases found : step.tab <;>
    simp [growTotals,found,active,marked,Nat.mul_add,Nat.mul_comm step.width] <;> omega

/-- The relation survives every endpoint, including blocked starts and partition resets. -/
theorem origin_step (constructs : Nat) (s : OriginState) (w : WorkState)
    (step : ChargeStep) (same : originState s w) :
    originState (originStep constructs s step) (workStep constructs w step) := by
  obtain ⟨distances,active,marked,tabs⟩ := origin_distances s w step same
  have price := origin_charge constructs s w step same
  obtain ⟨spent,index,_,_,_,_⟩ := same
  cases force : step.forced <;> cases allow : step.permitted <;> cases written : step.declared <;>
    simp [originState,originStep,workStep,freshWork,collectSpan,reachedEnd,force,allow,written,
      price,spent,index,Nat.add_mul,active,marked] <;> omega

/-- With no valid cut the index advances while the number of reached starts stays fixed. -/
private theorem origin_step_witness :
    originState (originStep 2 initialOrigin ⟨1,true,false,false,false⟩)
      (workStep 2 (freshWork 0) ⟨1,true,false,false,false⟩) :=
  origin_step _ _ _ _ ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- Both intermediate products and the entire update fit a signed OCaml integer.
The bounds apply to accepted requests on a 64-bit host. -/
theorem origin_capacity (constructs : Nat) (s : OriginState) (step : ChargeStep)
    (items : s.position + step.width ≤ 65536) (starts : s.candidate ≤ 65536)
    (reachable : s.reached ≤ s.candidate) (marked : s.marked ≤ s.reached)
    (count : constructs ≤ 4096) (budget : s.used ≤ searchLimit) :
    s.reached * (s.position + step.width + constructs) < 2^62 ∧
      s.reached * (s.position + step.width + 1) < 2^62 ∧
      s.used + originCharge constructs s step < 2^62 := by
  have bounded (n k : Nat) (h : n ≤ s.reached) (d : k ≤ 4096) :
      n * (s.position + step.width + k) ≤ 65536 * (65536 + 4096) :=
    Nat.mul_le_mul (by omega) (by omega)
  have a := bounded s.reached constructs (by omega) count
  have b := bounded s.reached 1 (by omega) (by decide)
  have c := bounded s.marked 1 marked (by decide)
  unfold searchLimit at budget
  cases tab : step.tab <;> simp [originCharge,tab] <;> omega

/-- A full partition can reach the last possible cluster with the maximum construct count. -/
private theorem origin_capacity_witness :
    65536 * (65535 + 1 + 4096) < 2^62 ∧ 65536 * (65535 + 1 + 1) < 2^62 ∧
    8000000 + originCharge 4096 ⟨65535,65536,0,65536,2147450880,0,0,8000000⟩
      ⟨1,true,false,true,true⟩ < 2^62 :=
  origin_capacity 4096 ⟨65535,65536,0,65536,2147450880,0,0,8000000⟩ ⟨1,true,false,true,true⟩
    (by decide) (by decide) (by decide) (by decide) (by decide) (by decide)

/-- The inclusive limit is tested before each new endpoint and before returning. -/
def withinWork (limit amount : Nat) : Option Nat :=
  if amount ≤ limit then some amount else none

/-- OCaml may stop accumulating once the total has crossed the limit. -/
def originRun (limit constructs : Nat) (s : OriginState) : List ChargeStep → Option Nat
  | [] => withinWork limit s.used
  | step :: rest =>
    if s.used > limit then none
    else originRun limit constructs (originStep constructs s step) rest

/-- Every visit adds a nonnegative charge and partition resets preserve the total. -/
private theorem origin_monotone (constructs : Nat) (steps : List ChargeStep) (s : OriginState) :
    s.used ≤ (steps.foldl (originStep constructs) s).used := by
  induction steps generalizing s with
  | nil => exact Nat.le_refl _
  | cons step rest ih =>
    rw [List.foldl_cons]
    apply Nat.le_trans _ (ih _)
    simp only [originStep]
    split <;> simp <;> split <;> omega

/-- A prefix already over budget cannot become affordable again. -/
theorem origin_run (limit constructs : Nat) (steps : List ChargeStep) (s : OriginState) :
    originRun limit constructs s steps =
      withinWork limit (steps.foldl (originStep constructs) s).used := by
  induction steps generalizing s with
  | nil => rfl
  | cons step rest ih =>
    rw [originRun]
    split
    · have h := origin_monotone constructs (step :: rest) s
      unfold withinWork
      split <;> first | rfl | omega
    · exact ih _

/-- The last partition is unnecessary when the previous one has exhausted the budget. -/
private theorem origin_run_witness :
    originRun 10 2 initialOrigin exampleWork =
      withinWork 10 (exampleWork.foldl (originStep 2) initialOrigin).used :=
  origin_run _ _ _ _

/-- The two accumulator representations agree after any finite sequence of visits. -/
private theorem origin_fold (constructs : Nat) (steps : List ChargeStep)
    (s : OriginState) (w : WorkState) (same : originState s w) :
    originState (steps.foldl (originStep constructs) s) (steps.foldl (workStep constructs) w) := by
  induction steps generalizing s w with
  | nil => exact same
  | cons step rest ih => exact ih _ _ (origin_step constructs _ _ step same)

/-- The ordinal totals describe the same unpruned scan as the explicit Rust inspections. -/
theorem origin_total (constructs : Nat) (steps : List ChargeStep) :
    (steps.foldl (originStep constructs) initialOrigin).used =
      (searchCharges constructs initialStarts steps).sum := by
  have related := origin_fold constructs steps initialOrigin (freshWork 0) ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩
  rw [related.1]
  have total := work_total constructs 0 initialStarts steps (by decide)
  rw [Nat.zero_add] at total
  exact total

/-- The implicit tab, the blocked cut and both partitions require 28 inspections. -/
private theorem origin_total_witness :
    (exampleWork.foldl (originStep 2) initialOrigin).used = 28 :=
  origin_total 2 exampleWork

/-- Combine a run of noncandidate clusters with its first raw endpoint.
Any suffix with no endpoint costs nothing. -/
def compactVisits : List ChargeStep → List ChargeStep
  | [] => []
  | step :: rest =>
    let tail := compactVisits rest
    if step.declared || reachedEnd step then step :: tail
    else match tail with
      | [] => []
      | last :: more => mergeVisit step.width step.tab last :: more

/-- A stack of starts produces the same trace when only raw candidates are visited. -/
theorem compact_visits (constructs : Nat) (starts : List SearchStart) (steps : List ChargeStep) :
    searchCharges constructs starts (compactVisits steps) = searchCharges constructs starts steps := by
  induction steps generalizing starts with
  | nil => rfl
  | cons step rest ih =>
    have shortened : searchCharges constructs starts (step :: compactVisits rest) =
        searchCharges constructs starts (step :: rest) := by
      simp only [searchCharges,ih]
    rw [← shortened,compactVisits]
    split
    · rfl
    · rename_i silent
      have shape : step = silentVisit step.width step.tab := by
        cases step
        simp [reachedEnd] at silent
        simp [silentVisit,silent]
      cases compactVisits rest with
      | nil =>
        rw [shape]
        rfl
      | cons last more =>
        conv =>
          rhs
          rw [shape]
        exact (merge_visit _ _ _ _ _ _).symm

/-- A tab inside the omitted run still affects the line that ends at the next cut. -/
private theorem compact_visits_witness :
    searchCharges 2 initialStarts (compactVisits (silentVisit 3 true :: exampleWork)) =
      searchCharges 2 initialStarts (silentVisit 3 true :: exampleWork) :=
  compact_visits _ _ _

/-- The total for a single pass over every measured item. -/
def countedWork (constructs : Nat) (steps : List ChargeStep) : Nat :=
  (steps.foldl (workStep constructs) (freshWork 0)).used

/-- There is no rounding when folding over grouped clusters with a positive width. -/
theorem counted_work (constructs : Nat) (steps : List ChargeStep) :
    countedWork constructs steps = (searchCharges constructs initialStarts steps).sum := by
  have total := work_total constructs 0 initialStarts steps (by decide)
  rw [Nat.zero_add] at total
  exact total

/-- An explicit aggregate counts the final singleton partition too. -/
private theorem counted_work_witness : countedWork 2 exampleWork = 28 :=
  counted_work _ _

/-- Work is cumulative across both searches when the last line triggers a retry. -/
def bothPasses (retry : Bool) (cost : Nat) : Nat :=
  if retry then cost + cost else cost

/-- The explicit visits of a second pass follow all the visits of the first. -/
def passCharges (retry : Bool) (amounts : List Nat) : List Nat :=
  if retry then amounts ++ amounts else amounts

/-- The repeated unpruned search sees identical candidates, independently of the two prices. -/
theorem pass_charges (retry : Bool) (amounts : List Nat) :
    (passCharges retry amounts).sum = bothPasses retry amounts.sum := by
  cases retry <;> simp [passCharges,bothPasses]

/-- A two-pass total of eight million is admissible. -/
private theorem pass_charges_witness : (passCharges true [1,3999999]).sum = 8000000 :=
  pass_charges _ _

/-- Reference engines check the first pass before attempting a second. -/
def retryWork (limit : Nat) (retry : Bool) : Option Nat → Option Nat
  | none => none
  | some used => if retry then withinWork limit (used + used) else some used

/-- Exhausting the budget on the first pass excludes every later success. -/
theorem retry_work (limit : Nat) (retry : Bool) (used : Nat) :
    retryWork limit retry (withinWork limit used) = withinWork limit (bothPasses retry used) := by
  cases retry
  · simp [withinWork,bothPasses]
    split <;> rfl
  · by_cases ok : used ≤ limit
    · simp [withinWork,retryWork,bothPasses,ok]
    · have excess : ¬ used + used ≤ limit := by omega
      simp [withinWork,retryWork,bothPasses,ok,excess]

/-- A successful first search can leave one unit too little for another search. -/
private theorem retry_work_witness : retryWork 55 true (withinWork 55 28) = none :=
  retry_work 55 true 28

/-- Compare the inspection trace, ordinal sums and two forms of span accumulation.
The caller chooses the unpruned path for a construct or a line tab. -/
def unprunedWork (reader : SavedReader) (capacity limit constructs : Nat)
    (steps : List ChargeStep) (retry : Bool) : Option Nat :=
  let inspections := searchCharges constructs initialStarts steps
  match reader with
  | .rust => chargeAll capacity limit 0 (passCharges retry inspections)
  | .ocaml => retryWork limit retry (originRun limit constructs initialOrigin (compactVisits steps))
  | .haskell => retryWork limit retry (withinWork limit (countedWork constructs steps))
  | .racket => retryWork limit retry (withinWork limit (countedWork constructs (compactVisits steps)))
  | .spec => withinWork limit (bothPasses retry inspections.sum)

/-- An arbitrary finite list of cuts, tabs and original cluster counts has the same budget result. -/
theorem unpruned_work (reader : SavedReader) (capacity limit constructs : Nat)
    (steps : List ChargeStep) (retry : Bool) (fits : limit ≤ capacity) :
    unprunedWork reader capacity limit constructs steps retry =
      unprunedWork .spec capacity limit constructs steps retry := by
  cases reader
  · rfl
  all_goals
    simp only [unprunedWork,charge_all _ _ _ _ fits (Nat.zero_le _),Nat.zero_add,pass_charges,
      origin_run,origin_total,counted_work,compact_visits,retry_work] <;> rfl

/-- Both attempts reach the inclusive boundary. -/
private theorem unpruned_work_witness :
    unprunedWork .ocaml 255 56 2 exampleWork true =
      unprunedWork .spec 255 56 2 exampleWork true :=
  unpruned_work _ _ _ _ _ _ (by decide)

/-- The available budget can change the answer even when the retry keeps the same lines. -/
theorem unpruned_pairs (first second : SavedReader) (capacity limit constructs : Nat)
    (steps : List ChargeStep) (retry : Bool) (fits : limit ≤ capacity) :
    unprunedWork first capacity limit constructs steps retry =
      unprunedWork second capacity limit constructs steps retry ∧
    ((unprunedWork first capacity limit constructs steps retry).isSome = true ↔
      bothPasses retry (countedWork constructs steps) ≤ limit) := by
  rw [unpruned_work first _ _ _ _ _ fits,unpruned_work second _ _ _ _ _ fits,counted_work]
  simp only [unprunedWork,withinWork]
  split <;> simp_all

/-- A retry costs 56 units despite the 55-unit budget. -/
private theorem unpruned_pairs_witness :
    unprunedWork .racket 255 55 2 exampleWork true =
      unprunedWork .rust 255 55 2 exampleWork true ∧
    ((unprunedWork .racket 255 55 2 exampleWork true).isSome = true ↔
      bothPasses true (countedWork 2 exampleWork) ≤ 55) :=
  unpruned_pairs _ _ _ _ _ _ _ (by decide)

/-- Additional measurements needed for a special paragraph.
The end of each original cluster contributes one unit of distance. -/
structure WorkInput where
  /-- Number of inline constructs in the whole paragraph. -/
  constructs : Nat
  /-- Raw starts surviving removal of furiwake interiors. -/
  declared : Nat → Bool
  /-- Cluster end offsets before grouping into items. -/
  clusterEnd : Nat → Bool
  /-- End offsets of original clusters that carry a line tab. -/
  tabEnd : Nat → Bool

/-- Services keyed by bytes can scan the intervening noncandidate bytes at zero cost. -/
def chargeAt (problem : BreakProblem) (input : WorkInput) (k : Nat) : ChargeStep :=
  ⟨if input.clusterEnd k then 1 else 0,input.declared k,problem.permitted k,
    k == problem.stop || problem.forced k,input.tabEnd k⟩

/-- The empty paragraph has no transition, even at its mandatory origin. -/
def workPositions (stop : Nat) : List Nat :=
  if stop = 0 then [] else ((List.range stop).filter fun k => k != 0) ++ [stop]

/-- A prepared paragraph determines the complete sequence of visits before any price comparison. -/
def workVisits (problem : BreakProblem) (input : WorkInput) : List ChargeStep :=
  (workPositions problem.stop).map (chargeAt problem input)

/-- Every admitted end has an assigned predecessor in both passes, and no other end is charged. -/
theorem charged_positions (reader : SavedReader) (problem : BreakProblem)
    (input : WorkInput) (retry : Bool) :
    0 :: ((workPositions problem.stop).filter fun k => reachedEnd (chargeAt problem input k)) =
      (lineTable reader (problem.price retry) problem.stop problem.forced problem.permitted).map Prod.fst := by
  rw [(line_table reader _ _ _ _).2]
  by_cases zero : problem.stop = 0
  · simp [zero,workPositions]
  · simp only [workPositions,zero,ite_false,List.filter_append,List.filter_filter,lineKeys]
    have left : (List.range problem.stop).filter (fun k => reachedEnd (chargeAt problem input k) && k != 0) =
        (List.range problem.stop).filter (fun k => k != 0 && (problem.forced k || problem.permitted k)) := by
      apply List.filter_congr
      intro k member
      have before := List.mem_range.mp member
      have earlier : (k == problem.stop) = false := by
        simp
        omega
      simp [reachedEnd,chargeAt,earlier,Bool.and_comm]
    rw [left]
    simp [reachedEnd,chargeAt]

/-- Each visit crosses at most one original cluster. -/
def exampleMeter : WorkInput :=
  ⟨1,(fun n => n == 3 || n == 6),(fun n => n % 3 == 0),(fun _ => false)⟩

/-- The three original clusters end at bytes three, six and nine. -/
private theorem charged_positions_witness :
    0 :: ((workPositions widowChoice.stop).filter fun k => reachedEnd (chargeAt widowChoice exampleMeter k)) =
      (lineTable .rust (widowChoice.price false) widowChoice.stop widowChoice.forced widowChoice.permitted).map Prod.fst :=
  charged_positions _ _ _ _

/-- Retry exactly when the last line of a nonempty paragraph falls below its minimum. -/
def needsWidowPass (problem : BreakProblem) (path : List Nat) : Bool :=
  problem.minimum.any fun wanted =>
    decide (problem.stop ≠ 0 ∧ lastClusters problem path < wanted)

/-- The required charge depends on the first path even when the alternate path is rejected. -/
def requiredWork (problem : BreakProblem) (input : WorkInput) : Nat :=
  let natural := linePath .spec (problem.price false) problem.stop problem.forced problem.permitted
  let retry := needsWidowPass problem (natural.getD [])
  bothPasses retry (countedWork input.constructs (workVisits problem input))

/-- Refuse the special paragraph when either pass crosses the budget. -/
def chargedLines (reader : SavedReader) (limit : Nat) (problem : BreakProblem)
    (input : WorkInput) : Option (List Nat × Bool) := do
  let pass := fun retry => linePath reader (problem.price retry) problem.stop problem.forced problem.permitted
  let natural ← pass false
  let retry := needsWidowPass problem natural
  let _ ← unprunedWork reader (2^64 - 1) limit input.constructs (workVisits problem input) retry
  let alternate ← if retry then pass true else some natural
  return selectLines reader problem natural alternate

/-- Each affordable paragraph follows the original two-pass selection.
A resource refusal takes precedence over returning either path. -/
theorem charged_lines (reader : SavedReader) (limit : Nat) (problem : BreakProblem) (input : WorkInput)
    (bound : limit ≤ 2^64 - 1) :
    chargedLines reader limit problem input =
      if requiredWork problem input ≤ limit then linePasses .spec problem else none := by
  rw [← (line_passes reader problem).1]
  have first := line_path reader (problem.price false) problem.stop problem.forced problem.permitted
  cases natural : linePath reader (problem.price false) problem.stop problem.forced problem.permitted with
  | none => simp [natural] at first
  | some path =>
    have reference : linePath .spec (problem.price false) problem.stop problem.forced problem.permitted = some path :=
      first.1.symm.trans natural
    simp only [chargedLines,linePasses,requiredWork,needsWidowPass,natural,reference,Option.getD,
      unpruned_work reader _ _ _ _ _ bound,counted_work,bind,Option.bind]
    by_cases fits : requiredWork problem input ≤ limit <;>
      simp only [requiredWork,reference,Option.getD,needsWidowPass,counted_work] at fits <;>
      simp only [unprunedWork,withinWork,fits,ite_true,ite_false] <;> rfl

/-- A natural short line triggers two passes of 22 units.
A budget of 43 cannot finish the second search. -/
private theorem charged_lines_witness :
    chargedLines .ocaml 43 widowChoice exampleMeter =
      if requiredWork widowChoice exampleMeter ≤ 43 then linePasses .spec widowChoice else none :=
  charged_lines _ _ _ _ (by decide)

/-- The configured limit is inclusive for every reader, including on a second search. -/
theorem charge_decision (reader : SavedReader) (problem : BreakProblem) (input : WorkInput) :
    chargedLines reader searchLimit problem input = chargedLines .spec searchLimit problem input ∧
    ((chargedLines reader searchLimit problem input).isSome = true ↔ requiredWork problem input ≤ searchLimit) := by
  have bound : searchLimit ≤ 2^64 - 1 := by decide
  rw [charged_lines reader _ _ _ bound,charged_lines .spec _ _ _ bound]
  split <;> simp_all [(line_passes .spec problem).2]

/-- The short first path can be replaced within the default budget. -/
private theorem charge_decision_witness :
    chargedLines .haskell searchLimit widowChoice exampleMeter = chargedLines .spec searchLimit widowChoice exampleMeter ∧
    ((chargedLines .haskell searchLimit widowChoice exampleMeter).isSome = true ↔
      requiredWork widowChoice exampleMeter ≤ searchLimit) :=
  charge_decision _ _ _

/-- Both searches visit three ends and charge 22 units each. -/
private theorem actual_retry : requiredWork widowChoice exampleMeter = 44 := by decide +kernel

end Jlreq.Wire
