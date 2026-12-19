-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Wire.IllustrationPriority
import Jlreq.Search

/-!
# Dynamic programming for paragraph lines

Candidate generation, the cost of each edge, original cluster counts and rendering are explicit parameters.
The recurrence computes every unpruned prefix and selects a complete ascending path in each pass.
The comparison includes the source offset, so a backward traversal and the first minimum in ascending order agree.
The protocol result assumes the same normalized inputs, resource decisions, line renderer and remaining page operations.
-/

namespace Jlreq.Wire

/-- A candidate stores cumulative overrun, cumulative badness and the preceding byte offset. -/
abbrev LineRank := Nat × Nat × Nat

/-- Both cost components stop at the largest positive signed 63-bit integer. -/
def lineCeiling : Nat := 4611686018427387903

/-- Rust saturates at the machine maximum before the lower protocol limit. -/
def lineSum (reader : SavedReader) (a b : Nat) : Nat :=
  match reader with
  | .rust => min (min (a + b) 18446744073709551615) lineCeiling
  | _ => min (a + b) lineCeiling

/-- The extra machine bound cannot affect either component. -/
theorem line_sum (reader : SavedReader) (a b : Nat) :
    lineSum reader a b = min (a + b) lineCeiling := by
  cases reader <;> simp [lineSum,lineCeiling]

/-- The exact sum may exceed a machine integer. -/
private theorem line_sum_witness :
    lineSum .rust 18446744073709551615 1 = min (18446744073709551615 + 1) lineCeiling :=
  line_sum .rust 18446744073709551615 1

/-- The Haskell comparison uses all three tuple fields. -/
def tupleBefore (a b : LineRank) : Bool :=
  if a.1 != b.1 then decide (a.1 < b.1)
  else if a.2.1 != b.2.1 then decide (a.2.1 < b.2.1)
  else decide (a.2.2 < b.2.2)

/-- The tuple and the derived Rust order both break ties on the earlier candidate. -/
theorem tuple_before (a b : LineRank) : tupleBefore a b = Search.precedes a b := by
  unfold tupleBefore Search.precedes
  split <;> simp_all <;> try omega
  split <;> simp_all <;> omega

/-- A tie on both cost components. -/
private theorem tuple_before_witness :
    tupleBefore (0,9,3) (0,9,6) = Search.precedes (0,9,3) (0,9,6) :=
  tuple_before (0,9,3) (0,9,6)

/-- The executable comparison from the two array searches retains the first exact tie. -/
def costBefore (a b : LineRank) : Bool :=
  decide (a.1 < b.1 ∨ a.1 = b.1 ∧ a.2.1 < b.2.1)

/-- Ascending predecessor order makes the third comparison redundant. -/
private theorem cost_fold (head : LineRank) (tail : List LineRank)
    (ordered : (head :: tail).Pairwise (fun a b => a.2.2 < b.2.2)) :
    tail.foldl (fun kept next => if costBefore next kept then next else kept) head = Search.best head tail := by
  induction tail generalizing head with
  | nil => rfl
  | cons c rest ih =>
    have first := List.pairwise_cons.mp ordered
    have after := List.pairwise_cons.mp first.2
    have prior := first.1 c List.mem_cons_self
    have equal : costBefore c head = Search.precedes c head := by
      simp [costBefore,Search.precedes,show ¬c.2.2 < head.2.2 by omega]
    simp only [Search.best,List.foldl_cons,equal]
    cases h : Search.precedes c head
    · exact ih head (List.pairwise_cons.mpr ⟨fun q m => first.1 q (List.mem_cons_of_mem _ m),after.2⟩)
    · exact ih c first.2

/-- The minimum of an empty list represents a skipped search node. -/
def bestRank : List LineRank → Option LineRank
  | [] => none
  | a :: tail => some (Search.best a tail)

/-- Two minima of the same ranks have identical predecessor offsets. -/
private theorem rank_permutation (left right : List LineRank) (perm : left.Perm right) :
    bestRank left = bestRank right := by
  cases left with
  | nil => simp [List.Perm.nil_eq perm]
  | cons a xs =>
    cases right with
    | nil => simp at perm
    | cons b ys =>
      obtain ⟨lm,small⟩ := Search.minimum a xs
      obtain ⟨rm,least⟩ := Search.minimum b ys
      have l := List.all_eq_true.mp small _ (perm.mem_iff.mpr rm)
      have r := List.all_eq_true.mp least _ (perm.mem_iff.mp lm)
      simp only [Bool.not_eq_true',Search.precedes,decide_eq_false_iff_not] at l r
      simp only [bestRank,Option.some.injEq]
      apply Prod.ext
      · omega
      apply Prod.ext <;> omega

/-- Rust visits predecessors in reverse.
The other scans enumerate them in ascending order. -/
def rankWinner (reader : SavedReader) (ranks : List LineRank) : Option LineRank :=
  match reader with
  | .rust => bestRank ranks.reverse
  | .spec => bestRank ranks
  | .haskell =>
    match ranks with
    | [] => none
    | a :: rest => some (rest.foldl (fun kept next => if tupleBefore next kept then next else kept) a)
  | .ocaml | .racket =>
    match ranks with
    | [] => none
    | a :: rest => some (rest.foldl (fun kept next => if costBefore next kept then next else kept) a)

/-- For every reachable predecessor list, all four comparison orders give the same score and byte offset. -/
theorem rank_winner (reader : SavedReader) (ranks : List LineRank)
    (ordered : ranks.Pairwise (fun a b => a.2.2 < b.2.2)) :
    rankWinner reader ranks = bestRank ranks := by
  cases reader
  case rust => exact rank_permutation _ _ (List.reverse_perm ranks)
  case spec => rfl
  case haskell => cases ranks <;> simp [rankWinner,tuple_before,bestRank,Search.best]
  all_goals
    cases ranks with
    | nil => rfl
    | cons head tail => exact congrArg some (cost_fold head tail ordered)

/-- A later candidate ties the best earlier candidate. -/
private theorem rank_winner_witness :
    rankWinner .rust [(2,9,0),(1,7,3),(1,7,6)] = bestRank [(2,9,0),(1,7,3),(1,7,6)] :=
  rank_winner .rust [(2,9,0),(1,7,3),(1,7,6)] (by decide)

/-- The last forced position strictly before the proposed line end supplies the lower bound. -/
def partitionFloor (mandatory : List Nat) (stop : Nat) : Nat :=
  (mandatory.filter (· < stop)).foldr max 0

/-- A forced break at either end is allowed.
A forced break in the open interval rules out the predecessor. -/
theorem partition_floor (mandatory : List Nat) (start stop : Nat) :
    partitionFloor mandatory stop ≤ start ↔
      mandatory.any (fun m => decide (start < m ∧ m < stop)) = false := by
  induction mandatory with
  | nil => simp [partitionFloor]
  | cons m ms ih =>
    by_cases past : m < stop
    · simp [partitionFloor,past] at ih ⊢
      rw [Nat.max_le,ih]
    · simp [partitionFloor,past] at ih ⊢
      exact ih

/-- A line can occupy the entire interval between two mandatory breaks. -/
private theorem partition_floor_witness :
    partitionFloor [0,3,9,12] 9 ≤ 3 ↔
      [0,3,9,12].any (fun m => decide (3 < m ∧ m < 9)) = false :=
  partition_floor [0,3,9,12] 3 9

/-- Each implementation tests the same predecessor against its own view of the mandatory partition. -/
def lineOpen (reader : SavedReader) (mandatory : List Nat) (start stop : Nat) : Bool :=
  decide (start < stop) &&
    match reader with
    | .rust | .racket => decide (partitionFloor mandatory stop ≤ start)
    | .haskell => !(mandatory.any fun m => decide (start < m) && decide (m < stop))
    | .ocaml => mandatory.all (fun m => !(decide (start < m ∧ m < stop)))
    | .spec => !(mandatory.any fun m => decide (start < m ∧ m < stop))

/-- The partition limit, interior scan and absence test agree on every interval. -/
theorem line_open (reader : SavedReader) (mandatory : List Nat) (start stop : Nat) :
    lineOpen reader mandatory start stop = lineOpen .spec mandatory start stop := by
  have lower : decide (partitionFloor mandatory stop ≤ start) =
      !(mandatory.any fun m => decide (start < m ∧ m < stop)) := by
    apply Bool.eq_iff_iff.mpr
    rw [decide_eq_true_eq,Bool.not_eq_true']
    exact partition_floor mandatory start stop
  cases reader <;> simp [lineOpen,lower]
  apply Bool.eq_iff_iff.mpr
  simp [List.all_eq_true,List.any_eq_false]
  intro _
  constructor <;> intro h x mem <;> specialize h x mem <;> omega

/-- A forced split at the middle position rules out the full line. -/
private theorem line_open_witness : lineOpen .ocaml [3,6,9] 3 9 = lineOpen .spec [3,6,9] 3 9 :=
  line_open .ocaml [3,6,9] 3 9

/-- A line price has separate components for overrun and the remaining charges. -/
abbrev EdgePrice := Nat → Nat → Nat × Nat

/-- The stored rank includes the predecessor used to reconstruct the selected intervals. -/
abbrev LineEntry := Nat × LineRank

/-- Extend a reached prefix without charging a line for an unavailable start. -/
def extendLine (reader : SavedReader) (price : EdgePrice) (stop : Nat) (entry : LineEntry) : LineRank :=
  let cost := price entry.1 stop
  (lineSum reader entry.2.1 cost.1,lineSum reader entry.2.2.1 cost.2,entry.1)

/-- The filtered list retains the order of the previously reached nodes. -/
def lineRanks (reader : SavedReader) (price : EdgePrice) (mandatory : List Nat)
    (table : List LineEntry) (stop : Nat) : List LineRank :=
  (table.filter fun item => lineOpen reader mandatory item.1 stop).map (extendLine reader price stop)

/-- The new entry is absent only when no legal line can end at the requested offset. -/
def searchRank (reader : SavedReader) (price : EdgePrice) (mandatory : List Nat)
    (table : List LineEntry) (stop : Nat) : Option LineRank :=
  rankWinner reader (lineRanks reader price mandatory table stop)

/-- A table sorted by source offset gives the same stored rank with each traversal and cost representation. -/
theorem search_rank (reader : SavedReader) (price : EdgePrice) (mandatory : List Nat)
    (table : List LineEntry) (stop : Nat) (ordered : (table.map Prod.fst).Pairwise (· < ·)) :
    searchRank reader price mandatory table stop = searchRank .spec price mandatory table stop := by
  have order : (lineRanks reader price mandatory table stop).Pairwise (fun a b => a.2.2 < b.2.2) := by
    rw [lineRanks,List.pairwise_map,List.pairwise_filter]
    exact (List.pairwise_map.mp ordered).imp (fun lt _ _ => lt)
  have same : extendLine reader price stop = extendLine .spec price stop := by
    funext x
    simp [extendLine,line_sum]
  rw [searchRank,rank_winner reader _ order,searchRank]
  simp [rankWinner,lineRanks,same,line_open reader]

/-- A mandatory break blocks the cheaper edge from the origin. -/
private theorem search_rank_witness :
    searchRank .haskell (fun a _ => (0,a)) [3] [(0,0,0,0),(3,0,2,0)] 6 =
    searchRank .spec (fun a _ => (0,a)) [3] [(0,0,0,0),(3,0,2,0)] 6 :=
  search_rank .haskell (fun a _ => (0,a)) [3] [(0,0,0,0),(3,0,2,0)] 6 (by decide)

/-- Adjacent candidates cannot straddle a mandatory one in a strictly increasing list. -/
private theorem adjacent_line (mandatory earlier later : List Nat) (a b : Nat)
    (ordered : (earlier ++ a :: b :: later).Pairwise (· < ·))
    (present : mandatory ⊆ earlier ++ a :: b :: later) :
    lineOpen .spec mandatory a b = true := by
  obtain ⟨_,tail,before⟩ := List.pairwise_append.mp ordered
  obtain ⟨after,suffix⟩ := List.pairwise_cons.mp tail
  have lt := after b List.mem_cons_self
  have no : mandatory.any (fun m => decide (a < m ∧ m < b)) = false := by
    apply List.any_eq_false.mpr
    intro m mem yes
    have inside := of_decide_eq_true yes
    rcases List.mem_append.mp (present mem) with prev | next
    · have h := before m prev a List.mem_cons_self
      omega
    simp only [List.mem_cons] at next
    rcases next with eq | eq | laterMember
    · omega
    · omega
    · have h := (List.pairwise_cons.mp suffix).1 m laterMember
      omega
  unfold lineOpen
  simp only [no,lt,decide_true,Bool.not_false,Bool.and_self]

/-- A nonempty prefix ending immediately before the next candidate provides at least one eligible start. -/
private theorem next_reached (price : EdgePrice) (mandatory : List Nat) (table : List LineEntry)
    (stop : Nat) (later : List Nat) (nonempty : table ≠ [])
    (ordered : (table.map Prod.fst ++ stop :: later).Pairwise (· < ·))
    (present : mandatory ⊆ table.map Prod.fst ++ stop :: later) :
    ∃ rank, searchRank .spec price mandatory table stop = some rank := by
  have form : ∃ before last, table = before ++ [last] := by
    obtain ⟨before,h⟩ := List.getLast?_eq_some_iff.mp (List.getLast?_eq_some_getLast nonempty)
    exact ⟨before,_,h⟩
  obtain ⟨before,last,rfl⟩ := form
  simp only [List.map_append,List.map_cons,List.map_nil,List.append_assoc,List.cons_append,List.nil_append] at ordered present
  have legal := adjacent_line mandatory (before.map Prod.fst) later last.1 stop ordered present
  have mem : extendLine .spec price stop last ∈ lineRanks .spec price mandatory (before ++ [last]) stop :=
    List.mem_map.mpr ⟨last,List.mem_filter.mpr ⟨by simp,legal⟩,rfl⟩
  unfold searchRank
  cases h : lineRanks .spec price mandatory (before ++ [last]) stop with
  | nil => simp [h] at mem
  | cons first rest => exact ⟨Search.best first rest,rfl⟩

/-- Process one candidate after all possible predecessors have received their final costs. -/
def visitLine (reader : SavedReader) (price : EdgePrice) (mandatory : List Nat)
    (table : List LineEntry) (stop : Nat) : List LineEntry :=
  match searchRank reader price mandatory table stop with
  | none => table
  | some rank => table ++ [(stop,rank)]

/-- Both the complete table and all its keys are preserved across any remaining visits. -/
private theorem visit_suffix (reader : SavedReader) (price : EdgePrice) (mandatory : List Nat)
    (table : List LineEntry) (tail : List Nat) (nonempty : table ≠ [])
    (ordered : (table.map Prod.fst ++ tail).Pairwise (· < ·))
    (present : mandatory ⊆ table.map Prod.fst ++ tail) :
    tail.foldl (visitLine reader price mandatory) table =
      tail.foldl (visitLine .spec price mandatory) table ∧
    (tail.foldl (visitLine .spec price mandatory) table).map Prod.fst = table.map Prod.fst ++ tail := by
  induction tail generalizing table with
  | nil => simp
  | cons stop rest ih =>
    have sorted := (List.pairwise_append.mp ordered).1
    obtain ⟨rank,found⟩ := next_reached price mandatory table stop rest nonempty ordered present
    have ext : (table ++ [(stop,rank)]).map Prod.fst ++ rest = table.map Prod.fst ++ stop :: rest := by simp
    have cont := ih (table ++ [(stop,rank)]) (by simp) (ext.symm ▸ ordered) (ext.symm ▸ present)
    have next : ∀ r, visitLine r price mandatory table stop = table ++ [(stop,rank)] := by
      intro r
      rw [visitLine,search_rank r price mandatory table stop sorted,found]
    simp only [List.foldl_cons,next]
    exact ⟨cont.1,cont.2.trans ext⟩

/-- All permitted internal breaks have positive offsets.
The final byte is always admitted, including when the input is empty. -/
def lineKeys (stop : Nat) (forced permitted : Nat → Bool) : List Nat :=
  ((List.range stop).filter (fun k => k != 0 && (forced k || permitted k))) ++ [stop]

/-- A nonempty text has increasing candidates, with its forced endpoint after all interior positions. -/
theorem line_keys (stop : Nat) (positive : 0 < stop) (forced permitted : Nat → Bool) :
    (0 :: lineKeys stop forced permitted).Pairwise (· < ·) ∧
      stop ∈ lineKeys stop forced permitted := by
  unfold lineKeys
  refine ⟨List.pairwise_cons.mpr ⟨?_,List.pairwise_append.mpr ⟨List.pairwise_lt_range.filter _,by simp,?_⟩⟩,by simp⟩
  · intro x member
    rcases List.mem_append.mp member with internal | last
    · have h := (List.mem_filter.mp internal).2
      simp at h
      omega
    · simp at last
      omega
  · intro x member y last
    have lt := List.mem_range.mp (List.mem_filter.mp member).1
    simp at last
    omega

/-- The only interior breakpoint is mandatory even though the line rules forbid optional breaks. -/
private theorem line_keys_witness :
    (0 :: lineKeys 6 (fun k => k == 3) (fun _ => false)).Pairwise (· < ·) ∧
      6 ∈ lineKeys 6 (fun k => k == 3) (fun _ => false) :=
  line_keys 6 (by decide) (fun k => k == 3) (fun _ => false)

/-- Only the endpoint and retained forced breaks partition the search. -/
def lineBarriers (stop : Nat) (forced permitted : Nat → Bool) : List Nat :=
  (lineKeys stop forced permitted).filter (fun k => k == stop || forced k)

/-- The search of an empty paragraph stops at the initial entry. -/
def lineTable (reader : SavedReader) (price : EdgePrice) (stop : Nat)
    (forced permitted : Nat → Bool) : List LineEntry :=
  let initial := [(0,0,0,0)]
  if stop = 0 then initial else
    (lineKeys stop forced permitted).foldl (visitLine reader price (lineBarriers stop forced permitted)) initial

/-- Every implementation of the recurrence reaches every admitted offset and assigns it the same predecessor. -/
theorem line_table (reader : SavedReader) (price : EdgePrice) (stop : Nat) (forced permitted : Nat → Bool) :
    lineTable reader price stop forced permitted = lineTable .spec price stop forced permitted ∧
    (lineTable reader price stop forced permitted).map Prod.fst =
      if stop = 0 then [0] else 0 :: lineKeys stop forced permitted := by
  by_cases empty : stop = 0
  · simp [lineTable,empty]
  have sorted := (line_keys stop (by omega) forced permitted).1
  have present : lineBarriers stop forced permitted ⊆ 0 :: lineKeys stop forced permitted :=
    fun _ h => List.mem_cons_of_mem _ (List.mem_filter.mp h).1
  obtain ⟨same,keys⟩ := visit_suffix reader price _ [(0,0,0,0)] (lineKeys stop forced permitted)
    (by decide) sorted present
  simp only [lineTable,empty,ite_false,same]
  exact ⟨trivial,keys⟩

/-- A zero price makes the least admissible predecessor win all ties. -/
def zeroPrice : EdgePrice := fun _ _ => (0,0)

/-- Optional breaks lie before and after a mandatory boundary. -/
private theorem line_table_witness :
    lineTable .rust zeroPrice 12 (fun k => k == 6) (fun k => k % 3 == 0) =
    lineTable .spec zeroPrice 12 (fun k => k == 6) (fun k => k % 3 == 0) ∧
    (lineTable .rust zeroPrice 12 (fun k => k == 6) (fun k => k % 3 == 0)).map Prod.fst =
    (if (12 : Nat) = 0 then [0] else 0 :: lineKeys 12 (fun k => k == 6) (fun k => k % 3 == 0)) :=
  line_table .rust zeroPrice 12 (fun k => k == 6) (fun k => k % 3 == 0)

/-- Every entry apart from the origin must name an earlier entry in the same table. -/
def linkedLines (table : List LineEntry) : Prop :=
  ∀ e ∈ table, e.1 = 0 ∨ (e.2.2.2 < e.1 ∧ e.2.2.2 ∈ table.map Prod.fst)

/-- All legal line sequences accumulate exact charges independently of the search table. -/
inductive Arrangement (price : EdgePrice) (keys mandatory : List Nat) : Nat → LineRank → Prop where
  /-- Before the first line both totals are zero. -/
  | origin : Arrangement price keys mandatory 0 (0,0,0)
  /-- Every eligible edge extends every legal prefix with its full charges. -/
  | step {a b : Nat} {prior : LineRank} :
      b ∈ keys → lineOpen .spec mandatory a b = true →
      Arrangement price keys mandatory a prior →
      Arrangement price keys mandatory b
        (prior.1 + (price a b).1,prior.2.1 + (price a b).2,a)

/-- A stored rank comes from a legal offer and no legal offer beats it. -/
private theorem selected_minimum (price : EdgePrice) (mandatory : List Nat) (table : List LineEntry)
    (stop : Nat) (rank : LineRank) (selected : searchRank .spec price mandatory table stop = some rank) :
    rank ∈ lineRanks .spec price mandatory table stop ∧
      ∀ rival ∈ lineRanks .spec price mandatory table stop, Search.precedes rival rank = false := by
  unfold searchRank rankWinner at selected
  cases h : lineRanks .spec price mandatory table stop with
  | nil => simp [h,bestRank] at selected
  | cons a xs =>
    simp [h,bestRank] at selected
    rw [← selected]
    obtain ⟨mem,least⟩ := Search.minimum a xs
    refine ⟨mem, fun x hx => ?_⟩
    simpa only [Bool.not_eq_true'] using List.all_eq_true.mp least x hx

/-- Each selected predecessor is an eligible start already present in the table. -/
private theorem rank_parent (price : EdgePrice) (mandatory : List Nat) (table : List LineEntry)
    (stop : Nat) (rank : LineRank) (selected : searchRank .spec price mandatory table stop = some rank) :
    rank.2.2 < stop ∧ rank.2.2 ∈ table.map Prod.fst := by
  have inside := (selected_minimum price mandatory table stop rank selected).1
  obtain ⟨entry,valid,rfl⟩ := List.mem_map.mp inside
  obtain ⟨mem,legal⟩ := List.mem_filter.mp valid
  simp only [lineOpen,Bool.and_eq_true,decide_eq_true_eq] at legal
  exact ⟨legal.1,List.mem_map.mpr ⟨entry,mem,rfl⟩⟩

/-- Every stored rank bounds all exact rivals, even if either component has reached the ceiling.
A legal path supplies the totals before clipping and the exact final predecessor. -/
private def OptimalEntry (price : EdgePrice) (keys mandatory : List Nat) (e : LineEntry) : Prop :=
  (∃ full, Arrangement price keys mandatory e.1 full ∧
    (min full.1 lineCeiling, min full.2.1 lineCeiling, full.2.2) = e.2) ∧
  ∀ other, Arrangement price keys mandatory e.1 other → Search.precedes other e.2 = false

/-- A path to zero has no edges. -/
private theorem optimal_origin (price : EdgePrice) (keys mandatory : List Nat) :
    OptimalEntry price keys mandatory (0,0,0,0) := by
  refine ⟨⟨(0,0,0), .origin, rfl⟩, ?_⟩
  intro other path
  change Arrangement price keys mandatory 0 other at path
  cases path with
  | origin => rfl
  | step _ legal _ => simp [lineOpen] at legal

/-- Extending a legal prefix and clipping once gives the same totals as clipping at each step. -/
private theorem attained_offer (price : EdgePrice) (keys mandatory : List Nat) (table : List LineEntry)
    (stop : Nat) (rank : LineRank) (key : stop ∈ keys)
    (valid : ∀ e ∈ table, OptimalEntry price keys mandatory e)
    (offer : rank ∈ lineRanks .spec price mandatory table stop) :
    ∃ full, Arrangement price keys mandatory stop full ∧
      (min full.1 lineCeiling, min full.2.1 lineCeiling, full.2.2) = rank := by
  obtain ⟨entry,ok,rfl⟩ := List.mem_map.mp offer
  obtain ⟨mem,legal⟩ := List.mem_filter.mp ok
  obtain ⟨prior,path,clipped⟩ := (valid entry mem).1
  refine ⟨_, .step key legal path, ?_⟩
  simp only [extendLine, lineSum]
  rw [← clipped]
  simp only [Prod.mk.injEq, and_true]
  constructor <;> omega

/-- Extending the selected prefix cannot lose to an exact alternative through the same start. -/
private theorem compare_extension (price : EdgePrice) (a b : Nat) (kept prior winner : LineRank)
    (prefixBound : Search.precedes prior kept = false)
    (choice : Search.precedes (extendLine .spec price b (a,kept)) winner = false) :
    Search.precedes (prior.1 + (price a b).fst, prior.2.1 + (price a b).snd, a) winner = false := by
  simp only [Search.precedes,decide_eq_false_iff_not] at prefixBound choice ⊢
  simp only [extendLine,lineSum] at choice
  omega

/-- Each admissible earlier endpoint has a stored entry before the next visit. -/
private theorem earlier_entry (price : EdgePrice) (keys mandatory : List Nat)
    (table : List LineEntry) (stop : Nat) (later : List Nat)
    (order : (0 :: keys).Pairwise (· < ·))
    (shape : 0 :: keys = table.map Prod.fst ++ stop :: later)
    (a : Nat) (prior : LineRank) (path : Arrangement price keys mandatory a prior)
    (legal : lineOpen .spec mandatory a stop = true) : ∃ kept, (a,kept) ∈ table := by
  have reached : a ∈ 0 :: keys := by
    cases path with
    | origin => simp
    | step key _ _ => exact List.mem_cons_of_mem _ key
  rw [shape] at reached order
  rcases List.mem_append.mp reached with prev | rest
  · obtain ⟨⟨i,rank⟩,mem,rfl⟩ := List.mem_map.mp prev
    exact ⟨rank,mem⟩
  simp only [lineOpen,Bool.and_eq_true,decide_eq_true_eq] at legal
  rcases List.mem_cons.mp rest with eq | after
  · omega
  · have reverse := (List.pairwise_cons.mp (List.pairwise_append.mp order).2.1).1 _ after
    omega

/-- Each new winning offer dominates every path through every earlier legal start. -/
private theorem optimal_visit (price : EdgePrice) (keys mandatory : List Nat)
    (table : List LineEntry) (stop : Nat) (later : List Nat)
    (order : (0 :: keys).Pairwise (· < ·))
    (shape : 0 :: keys = table.map Prod.fst ++ stop :: later)
    (valid : ∀ e ∈ table, OptimalEntry price keys mandatory e)
    (rank : LineRank) (selected : searchRank .spec price mandatory table stop = some rank) :
    OptimalEntry price keys mandatory (stop,rank) := by
  obtain ⟨member,unbeaten⟩ := selected_minimum price mandatory table stop rank selected
  have positive := (rank_parent price mandatory table stop rank selected).1
  have key : stop ∈ keys := by
    have present : stop ∈ 0 :: keys := by rw [shape]; simp
    exact (List.mem_cons.mp present).resolve_left (by omega)
  refine ⟨attained_offer price keys mandatory table stop rank key valid member, ?_⟩
  intro other path
  change Arrangement price keys mandatory stop other at path
  cases path with
  | origin => omega
  | @step a _ prior _ legal prefixPath =>
    obtain ⟨kept,mem⟩ := earlier_entry price keys mandatory table stop later order shape a prior prefixPath legal
    have offer : extendLine .spec price stop (a,kept) ∈ lineRanks .spec price mandatory table stop :=
      List.mem_map.mpr ⟨(a,kept),List.mem_filter.mpr ⟨mem,legal⟩,rfl⟩
    exact compare_extension price a stop kept prior rank
      ((valid (a,kept) mem).2 prior prefixPath) (unbeaten _ offer)

/-- Advancing through the remaining keys preserves the bounds and attainable ranks. -/
private theorem optimal_suffix (price : EdgePrice) (keys mandatory : List Nat)
    (order : (0 :: keys).Pairwise (· < ·)) (present : mandatory ⊆ 0 :: keys)
    (table : List LineEntry) (tail : List Nat)
    (shape : 0 :: keys = table.map Prod.fst ++ tail) (nonempty : table ≠ [])
    (valid : ∀ e ∈ table, OptimalEntry price keys mandatory e) :
    ∀ e ∈ tail.foldl (visitLine .spec price mandatory) table, OptimalEntry price keys mandatory e := by
  induction tail generalizing table with
  | nil => exact valid
  | cons stop later ih =>
    have order' := shape ▸ order
    have present' : mandatory ⊆ table.map Prod.fst ++ stop :: later := by rw [← shape]; exact present
    obtain ⟨rank,chosen⟩ := next_reached price mandatory table stop later nonempty order' present'
    rw [List.foldl_cons,visitLine,chosen]
    apply ih (table ++ [(stop,rank)]) (by simpa using shape) (by simp)
    intro e mem
    rcases List.mem_append.mp mem with old | fresh
    · exact valid e old
    obtain rfl := List.mem_singleton.mp fresh
    exact optimal_visit price keys mandatory table stop later order shape valid rank chosen

/-- Each stored entry extends a path and bounds all rivals with the same endpoint. -/
private theorem optimal_table (reader : SavedReader) (price : EdgePrice) (stop : Nat)
    (forced permitted : Nat → Bool) :
    ∀ e ∈ lineTable reader price stop forced permitted,
    OptimalEntry price (lineKeys stop forced permitted) (lineBarriers stop forced permitted) e := by
  have initial : ∀ e ∈ [(0,0,0,0)],
      OptimalEntry price (lineKeys stop forced permitted) (lineBarriers stop forced permitted) e := by
    intro e mem
    obtain rfl := List.mem_singleton.mp mem
    exact optimal_origin _ _ _
  rw [(line_table reader price stop forced permitted).1,lineTable]
  by_cases empty : stop = 0
  · simpa only [empty,ite_true] using initial
  have order := (line_keys stop (by omega) forced permitted).1
  have present : lineBarriers stop forced permitted ⊆ 0 :: lineKeys stop forced permitted :=
    fun _ h => List.mem_cons_of_mem _ (List.mem_filter.mp h).1
  simp only [empty,ite_false]
  exact optimal_suffix price _ _ order present _ _ rfl (by decide) initial

/-- Each table entry gives the capped charges of a legal arrangement and its exact last start. -/
theorem line_search_attained (reader : SavedReader) (price : EdgePrice) (stop : Nat)
    (forced permitted : Nat → Bool) (entry : LineEntry)
    (selected : entry ∈ lineTable reader price stop forced permitted) :
    ∃ full, Arrangement price (lineKeys stop forced permitted)
      (lineBarriers stop forced permitted) entry.1 full ∧
      (min full.1 lineCeiling, min full.2.1 lineCeiling, full.2.2) = entry.2 :=
  (optimal_table reader price stop forced permitted entry selected).1

/-- One line exceeds both ceilings. -/
private theorem line_search_attained_witness :
    ∃ full, Arrangement (fun _ _ => (lineCeiling + 1, lineCeiling + 2))
      (lineKeys 1 (fun _ => false) (fun _ => false))
      (lineBarriers 1 (fun _ => false) (fun _ => false)) 1 full ∧
      (min full.1 lineCeiling, min full.2.1 lineCeiling, full.2.2) = (lineCeiling,lineCeiling,0) :=
  line_search_attained .rust (fun _ _ => (lineCeiling + 1, lineCeiling + 2)) 1
    (fun _ => false) (fun _ => false) (1,lineCeiling,lineCeiling,0) (by decide)

/-- Below both ceilings the search attains a minimum over all legal arrangements.
The comparison includes the start of the final line. -/
theorem line_search_minimum (reader : SavedReader) (price : EdgePrice) (stop : Nat)
    (forced permitted : Nat → Bool) (rank other : LineRank)
    (selected : (stop,rank) ∈ lineTable reader price stop forced permitted)
    (overrun : rank.1 < lineCeiling) (rest : rank.2.1 < lineCeiling)
    (admitted : Arrangement price (lineKeys stop forced permitted)
      (lineBarriers stop forced permitted) stop other) :
    Arrangement price (lineKeys stop forced permitted) (lineBarriers stop forced permitted) stop rank ∧
      Search.precedes other rank = false := by
  have best := optimal_table reader price stop forced permitted (stop,rank) selected
  obtain ⟨full,path,clipped⟩ := best.1
  change (min full.1 lineCeiling, min full.2.1 lineCeiling, full.2.2) = rank at clipped
  have same : full = rank := by
    obtain ⟨v,r,s⟩ := rank
    obtain ⟨x,y,z⟩ := full
    change v < lineCeiling at overrun
    change r < lineCeiling at rest
    simp only [Prod.mk.injEq] at clipped ⊢
    exact ⟨by omega, by omega, clipped.2.2⟩
  exact ⟨same ▸ path, best.2 other admitted⟩

/-- Two unit charges beat a direct charge of three. -/
private theorem line_search_minimum_witness :
    Arrangement (fun i j => (0, if j - i = 2 then 3 else 1))
      (lineKeys 2 (fun _ => false) (fun _ => true))
      (lineBarriers 2 (fun _ => false) (fun _ => true)) 2 (0,2,1) ∧
      Search.precedes (0,3,0) (0,2,1) = false :=
  line_search_minimum .rust (fun i j => (0, if j - i = 2 then 3 else 1)) 2
    (fun _ => false) (fun _ => true) (0,2,1) (0,3,0) (by decide) (by decide) (by decide)
    (.step (a := 0) (prior := (0,0,0)) (by decide) (by decide) .origin)

/-- Appending a node never invalidates the origin or any saved link. -/
private theorem fold_links (price : EdgePrice) (mandatory : List Nat) (table : List LineEntry)
    (keys : List Nat) (safe : linkedLines table) :
    linkedLines (keys.foldl (visitLine .spec price mandatory) table) := by
  induction keys generalizing table with
  | nil => exact safe
  | cons stop rest ih =>
    rw [List.foldl_cons]
    apply ih
    unfold visitLine
    cases chosen : searchRank .spec price mandatory table stop with
    | none => exact safe
    | some rank =>
      intro e mem
      rw [List.map_append]
      rcases List.mem_append.mp mem with prev | last
      · rcases safe e prev with start | ⟨lt,prior⟩
        · exact Or.inl start
        · exact Or.inr ⟨lt,List.mem_append_left _ prior⟩
      · obtain ⟨lt,prior⟩ := rank_parent _ _ _ _ _ chosen
        obtain rfl := List.mem_singleton.mp last
        exact Or.inr ⟨lt,List.mem_append_left _ prior⟩

/-- Retrieve the previous position instead of copying a complete path at each extension. -/
def lineLink (table : List LineEntry) (stop : Nat) : Option Nat :=
  (table.find? (fun e => e.1 == stop)).map (·.2.2.2)

/-- Strict descent recovers a path to every stored node, including the empty path at the origin. -/
private theorem line_route (table : List LineEntry) (safe : linkedLines table)
    (stop : Nat) (present : stop ∈ table.map Prod.fst) :
    ∃ route, Search.Route (lineLink table) stop route := by
  induction stop using Nat.strongRecOn with
  | ind stop ih =>
    obtain ⟨node,inside,equal⟩ := List.mem_map.mp present
    have yes : (table.find? (fun e => e.1 == stop)).isSome = true :=
      List.find?_isSome.mpr ⟨node,inside,by simp [equal]⟩
    cases h : table.find? (fun e => e.1 == stop) with
    | none => simp [h] at yes
    | some entry =>
      have matchKey := List.find?_some h
      have key : entry.1 = stop := eq_of_beq matchKey
      have prev : lineLink table stop = some entry.2.2.2 := by simp [lineLink,h]
      rcases safe entry (List.mem_of_find?_eq_some h) with origin | ⟨smaller,existsPrev⟩
      · have start : stop = 0 := key.symm.trans origin
        rw [start] at prev ⊢
        exact ⟨[0],Search.Route.origin prev⟩
      · rw [key] at smaller
        obtain ⟨path,valid⟩ := ih _ smaller existsPrev
        exact ⟨_,Search.Route.step prev smaller valid⟩

/-- A full pass obtains all breaks in source order from the selected table. -/
def linePath (reader : SavedReader) (price : EdgePrice) (stop : Nat) (forced permitted : Nat → Bool) :
    Option (List Nat) :=
  Search.backtrack (lineLink (lineTable reader price stop forced permitted)) (stop + 1)

/-- The final lookup always succeeds, for every pair of candidate predicates and any finite edge prices.
Consequently neither pass can report a missing endpoint in this recurrence. -/
theorem line_path (reader : SavedReader) (price : EdgePrice) (stop : Nat) (forced permitted : Nat → Bool) :
    linePath reader price stop forced permitted = linePath .spec price stop forced permitted ∧
    (linePath reader price stop forced permitted).isSome = true := by
  obtain ⟨same,allKeys⟩ := line_table reader price stop forced permitted
  have last : stop ∈ (lineTable reader price stop forced permitted).map Prod.fst := by
    rw [allKeys]
    split
    · simp_all
    · exact List.mem_cons_of_mem _ (line_keys stop (by omega) forced permitted).2
  have safe : linkedLines (lineTable reader price stop forced permitted) := by
    have origin : linkedLines [(0,0,0,0)] := by simp [linkedLines]
    rw [same,lineTable]
    split
    · exact origin
    · exact fold_links _ _ _ _ origin
  obtain ⟨route,valid⟩ := line_route _ safe _ last
  constructor
  · rw [linePath,linePath,same]
  · rw [linePath,(Search.backtrack_exact _ _ route).mpr valid]
    rfl

/-- All optional edges are suppressed between two mandatory endpoints. -/
private theorem line_path_witness :
    linePath .haskell zeroPrice 6 (fun k => k == 3) (fun _ => false) =
    linePath .spec zeroPrice 6 (fun k => k == 3) (fun _ => false) ∧
    (linePath .haskell zeroPrice 6 (fun k => k == 3) (fun _ => false)).isSome = true :=
  line_path .haskell zeroPrice 6 (fun k => k == 3) (fun _ => false)

/-- The shared input to the two passes leaves normalization and measurement as parameters. -/
structure BreakProblem where
  /-- Final byte offset of the paragraph. -/
  stop : Nat
  /-- Mandatory offsets after removing internal division points. -/
  forced : Nat → Bool
  /-- Optional offsets admitted by the line rules. -/
  permitted : Nat → Bool
  /-- The second pass adds a charge for a short final line. -/
  price : Bool → EdgePrice
  /-- Count the original clusters in a half-open interval. -/
  clusters : Nat → Nat → Nat
  /-- No threshold means no second pass. -/
  minimum : Option Nat

/-- Count the last interval of a path that includes its origin. -/
def lastClusters (problem : BreakProblem) (path : List Nat) : Nat :=
  match path.reverse with
  | stop :: start :: _ => problem.clusters start stop
  | _ => 0

/-- Rust and OCaml count endpoints.
Haskell and Racket count intervals. -/
def replaceLines (reader : SavedReader) (natural alternate : List Nat) (wanted held : Nat) : Bool :=
  let same := decide (alternate.length = natural.length)
  let intervals := decide (alternate.length - 1 = natural.length - 1)
  match reader with
  | .rust | .ocaml => same && decide (held ≥ wanted)
  | .haskell => intervals && decide (held ≥ wanted)
  | .racket => decide (held ≥ wanted) && intervals
  | .spec => Search.replace natural.length alternate.length wanted held

/-- Exact equality with the threshold suffices but any change of line count disqualifies a replacement. -/
theorem replace_lines (reader : SavedReader) (natural alternate : List Nat) (wanted held : Nat)
    (first : natural ≠ []) (second : alternate ≠ []) :
    replaceLines reader natural alternate wanted held = decide (alternate.length = natural.length ∧ held ≥ wanted) := by
  have a : 0 < natural.length := List.length_pos_iff.mpr first
  have b : 0 < alternate.length := List.length_pos_iff.mpr second
  have same : alternate.length - 1 = natural.length - 1 ↔ alternate.length = natural.length := by omega
  cases reader <;> simp [replaceLines,Search.replace,same,Bool.and_comm]

/-- The new break keeps two lines, moving one cluster onto the final line. -/
private theorem replace_lines_witness :
    replaceLines .racket [0,6,9] [0,3,9] 2 2 = decide ([0,3,9].length = [0,6,9].length ∧ 2 ≥ 2) :=
  replace_lines .racket [0,6,9] [0,3,9] 2 2 (by decide) (by decide)

/-- Return the first or second path together with the final line warning flag. -/
def selectLines (reader : SavedReader) (problem : BreakProblem) (natural alternate : List Nat) : List Nat × Bool :=
  match problem.minimum with
  | none => (natural,false)
  | some wanted =>
    if problem.stop = 0 ∨ lastClusters problem natural ≥ wanted then (natural,false)
    else if replaceLines reader natural alternate wanted (lastClusters problem alternate) then (alternate,false)
    else (natural,true)

/-- An alternate solution is used only for a short natural line and a successful second pass. -/
def linePasses (reader : SavedReader) (problem : BreakProblem) : Option (List Nat × Bool) := do
  let pass := fun retry => linePath reader (problem.price retry) problem.stop problem.forced problem.permitted
  let natural ← pass false
  let retry := problem.minimum.any fun wanted =>
    decide (problem.stop ≠ 0 ∧ lastClusters problem natural < wanted)
  let alternate ← if retry then pass true else some natural
  return selectLines reader problem natural alternate

/-- Every recovered path includes its origin. -/
private theorem path_present (reader : SavedReader) (problem : BreakProblem) (retry : Bool)
    (xs : List Nat)
    (found : linePath reader (problem.price retry) problem.stop problem.forced problem.permitted = some xs) :
    xs ≠ [] := by
  have route := (Search.backtrack_exact _ _ xs).mp found
  have nonempty : ∀ (prev : Nat → Option Nat) n ys, Search.Route prev n ys → ys ≠ [] := by
    intro prev n ys valid
    cases valid <;> simp
  exact nonempty _ _ _ route

/-- Each actual search has a nonempty result independently of the amount charged for a short line. -/
private theorem pass_result (problem : BreakProblem) (retry : Bool) :
    ∃ xs, xs ≠ [] ∧ ∀ r, linePath r (problem.price retry) problem.stop problem.forced problem.permitted = some xs := by
  have yes := (line_path .spec (problem.price retry) problem.stop problem.forced problem.permitted).2
  cases h : linePath .spec (problem.price retry) problem.stop problem.forced problem.permitted with
  | none => simp [h] at yes
  | some xs =>
    exact ⟨xs,path_present .spec problem retry xs h,fun r =>
      (line_path r (problem.price retry) problem.stop problem.forced problem.permitted).1.trans h⟩

/-- Both passes terminate with the same break positions and warning decision on the normalized inputs. -/
theorem line_passes (reader : SavedReader) (problem : BreakProblem) :
    linePasses reader problem = linePasses .spec problem ∧ (linePasses reader problem).isSome = true := by
  obtain ⟨natural,first,ordinary⟩ := pass_result problem false
  obtain ⟨alternate,second,bought⟩ := pass_result problem true
  have same (path : List Nat) (nonempty : path ≠ []) :
      selectLines reader problem natural path = selectLines .spec problem natural path := by
    simp only [selectLines,replace_lines _ natural path _ _ first nonempty]
  simp only [linePasses,ordinary,bought,bind,Option.bind,pure]
  split <;> simp [same _ first,same _ second]

/-- A two-line paragraph has a short preferred line and an alternative with the same line count. -/
def widowChoice : BreakProblem :=
  ⟨9,(fun _ => false),(fun k => k == 3 || k == 6),
    (fun retry a b => (if a = 0 ∧ b = 9 then 1 else 0,
      if b = 9 ∧ a = (if retry then 6 else 3) then 7 else 0)),
    (fun a b => (b - a) / 3),some 2⟩

/-- Moving the break from byte six to byte three satisfies the threshold. -/
private theorem line_passes_witness :
    linePasses .haskell widowChoice = linePasses .spec widowChoice ∧ (linePasses .haskell widowChoice).isSome = true :=
  line_passes .haskell widowChoice

/-- Selection preserves a partition shared by the ordinary and replacement paths. -/
private theorem selected_partition (reader : SavedReader) (problem : BreakProblem)
    (natural alternate : List Nat)
    (first : (Partition.lines natural).flatMap Partition.span = List.range problem.stop)
    (second : (Partition.lines alternate).flatMap Partition.span = List.range problem.stop) :
    (Partition.lines (selectLines reader problem natural alternate).1).flatMap Partition.span =
      List.range problem.stop := by
  unfold selectLines
  split
  · exact first
  · split
    · exact first
    · split
      · exact second
      · exact first

/-- The chosen lines partition the original offsets even after a retry for a short final line. -/
theorem line_passes_partition (reader : SavedReader) (problem : BreakProblem) :
    ∃ result, linePasses reader problem = some result ∧
      (Partition.lines result.1).flatMap Partition.span = List.range problem.stop := by
  obtain ⟨natural,_,ordinary⟩ := pass_result problem false
  obtain ⟨alternate,_,bought⟩ := pass_result problem true
  have first := Search.backtrack_offsets _ problem.stop natural (ordinary reader)
  have second := Search.backtrack_offsets _ problem.stop alternate (bought reader)
  simp only [linePasses,ordinary,bought,bind,Option.bind,pure]
  split
  · exact ⟨_,rfl,selected_partition reader problem natural alternate first second⟩
  · exact ⟨_,rfl,selected_partition reader problem natural natural first first⟩

/-- The path that moves a cluster to the final line covers all nine original bytes. -/
private theorem line_passes_partition_witness :
    ∃ result, linePasses .haskell widowChoice = some result ∧
      (Partition.lines result.1).flatMap Partition.span = List.range widowChoice.stop :=
  line_passes_partition .haskell widowChoice

/-- The retry actually changes the break and leaves no warning. -/
private theorem widow_choice_result : linePasses .spec widowChoice = some ([0,3,9],false) := by decide

/-- A checked paragraph supplies the candidates, costs, cluster counts and any early resource failure. -/
abbrev LinePreparation := JsonDatum → Except ParagraphIssue BreakProblem

/-- Position the selected lines in source order and emit diagnostics. -/
abbrev LinePlacement := JsonDatum → List Nat → Bool → Except String ComposedParagraph

/-- The last argument is the widow warning, independent of other placement diagnostics. -/
def searchedParagraph (reader : SavedReader) (prepare : LinePreparation)
    (place : LinePlacement) : ParagraphEngine := fun input => do
  let problem ← prepare input
  let some (path,warning) := linePasses reader problem
    | .error (.fatal "no admissible arrangement")
  (place input path warning).mapError ParagraphIssue.fatal

/-- Placement equivalence matters only for paths the search actually selects. -/
def chosenLines (prepare : LinePreparation) (input : JsonDatum) (path : List Nat) (warning : Bool) : Prop :=
  ∃ problem, prepare input = .ok problem ∧ linePasses .spec problem = some (path,warning)

/-- Equal preparation and placement on selected paths imply equal composition. -/
theorem searched_paragraph (reader : SavedReader) (first second : LinePreparation)
    (left right : LinePlacement) (input : JsonDatum) (prepared : first input = second input)
    (placed : ∀ path warning, chosenLines second input path warning → left input path warning = right input path warning) :
    searchedParagraph reader first left input = searchedParagraph .spec second right input := by
  simp only [searchedParagraph,prepared,bind,Except.bind]
  cases decoded : second input with
  | error => rfl
  | ok problem =>
    obtain ⟨same,found⟩ := line_passes reader problem
    rw [same] at found
    simp only [same]
    cases result : linePasses .spec problem with
    | none => simp [result] at found
    | some pair =>
      obtain ⟨path,warning⟩ := pair
      exact congrArg (Except.mapError ParagraphIssue.fatal) (placed _ _ ⟨problem,decoded,result⟩)

/-- A probe that always prepares the same nontrivial widow problem. -/
def exampleBreaks : LinePreparation := fun _ => .ok widowChoice

/-- The selected warning is observable in the returned diagnostics. -/
def examplePlacement : LinePlacement := fun _ _ warning =>
  .ok (if warning then composedExample else ⟨[outputLineExample],[]⟩)

/-- The request is accepted and the second pass moves a break. -/
private theorem searched_paragraph_witness :
    searchedParagraph .rust exampleBreaks examplePlacement markedParagraph.text =
      searchedParagraph .spec exampleBreaks examplePlacement markedParagraph.text :=
  searched_paragraph .rust exampleBreaks exampleBreaks examplePlacement examplePlacement markedParagraph.text
    rfl (by intros; rfl)

/-- Process every record through the two-pass line search and the first illustration refusal. -/
def lineSearchRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (prepare : LinePreparation) (place : LinePlacement)
    (pages : LayoutContent) : List (List UInt8) → Transcript :=
  illustrationRun reader rows width ideograph (searchedParagraph reader prepare place) pages

/-- The remaining paragraph obligations concern edge inputs and placement of the selected lines. -/
theorem line_search_calls (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (first second : LinePreparation)
    (left right : LinePlacement)
    (inputs : ∀ value, compositionDomain rows width value → first value = second value)
    (placed : ∀ value path warning, compositionDomain rows width value → chosenLines second value path warning →
      left value path warning = right value path warning)
    (before after : LayoutContent)
    (pages : ∀ geometry columns points assets line id request,
      fittingDomain rows width geometry columns points assets line request →
      before (.paginated geometry columns) points assets (blockStyles .spec request) line id request =
        after (.paginated geometry columns) points assets (blockStyles .spec request) line id request)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    lineSearchRun reader rows width ideograph first left before chunks =
      lineSearchRun .spec rows width (fun _ => false) second right after parts := by
  apply illustration_calls reader rows checked _ _ _ _ _ _ _ pages chunks parts bytes
  intro value valid
  exact searched_paragraph reader first second left right value (inputs value valid)
    (fun path warning => placed value path warning valid)

/-- The split occurs within the first request. -/
private theorem line_search_calls_witness :
    lineSearchRun .haskell [] (fun _ => none) (fun _ => false) exampleBreaks examplePlacement
      (fun _ _ _ _ => blockMarker) [paragraphMessages.take 5,paragraphMessages.drop 5] =
    lineSearchRun .spec [] (fun _ => none) (fun _ => false) exampleBreaks examplePlacement
      (fun _ _ _ _ => blockMarker) [paragraphMessages] :=
  line_search_calls .haskell [] (by decide) _ _ _ _ _ _ (by intros; rfl) (by intros; rfl)
    _ _ (by intros; rfl) _ _ (by simp)

/-- Common preparation, placement and remaining page functions suffice for equal complete transcripts. -/
theorem line_search_run (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (prepare : LinePreparation)
    (place : LinePlacement) (pages : LayoutContent)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    lineSearchRun reader rows width ideograph prepare place pages chunks =
      lineSearchRun .spec rows width (fun _ => false) prepare place pages parts := by
  exact line_search_calls reader rows checked _ _ _ _ _ _ (by intros; rfl) (by intros; rfl)
    _ _ (by intros; rfl) chunks parts bytes

/-- An empty leading chunk leaves the final result intact. -/
private theorem line_search_run_witness :
    lineSearchRun .ocaml [] (fun _ => none) (fun _ => true) exampleBreaks examplePlacement
      (fun _ _ _ _ => blockMarker) [[],paragraphMessages] =
    lineSearchRun .spec [] (fun _ => none) (fun _ => false) exampleBreaks examplePlacement
      (fun _ _ _ _ => blockMarker) [paragraphMessages] :=
  line_search_run .ocaml [] (by decide) _ _ _ _ _ _ _ (by simp)

/-- All six pairs preserve the terminal outcome and earlier records with common line inputs, placement and remaining page computation. -/
theorem line_search_pairs (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool)
    (prepare : LinePreparation) (place : LinePlacement) (next : LayoutContent) (r h o k : List (List UInt8))
    (hsBytes : r.flatten = h.flatten) (mlBytes : r.flatten = o.flatten) (rkBytes : r.flatten = k.flatten) :
    sixTranscripts (lineSearchRun .rust rows width ideograph prepare place next r)
      (lineSearchRun .haskell rows width ideograph prepare place next h)
      (lineSearchRun .ocaml rows width ideograph prepare place next o)
      (lineSearchRun .racket rows width ideograph prepare place next k) := by
  rw [line_search_run .rust rows checked _ _ _ _ _ r r rfl,line_search_run .haskell rows checked _ _ _ _ _ h r hsBytes.symm,
    line_search_run .ocaml rows checked _ _ _ _ _ o r mlBytes.symm,line_search_run .racket rows checked _ _ _ _ _ k r rkBytes.symm]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- Each reader receives the paragraph and document across different byte partitions. -/
private theorem line_search_pairs_witness :
    sixTranscripts (lineSearchRun .rust [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement (fun _ _ _ _ => blockMarker) [paragraphMessages])
      (lineSearchRun .haskell [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement (fun _ _ _ _ => blockMarker) [paragraphMessages.take 17,paragraphMessages.drop 17])
      (lineSearchRun .ocaml [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement (fun _ _ _ _ => blockMarker) [paragraphMessages,[]])
      (lineSearchRun .racket [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement (fun _ _ _ _ => blockMarker) [[],paragraphMessages]) :=
  line_search_pairs [] (by decide) (fun _ => some '=') (fun _ => false)
    exampleBreaks examplePlacement (fun _ _ _ _ => blockMarker) [paragraphMessages] [paragraphMessages.take 17,paragraphMessages.drop 17]
    [paragraphMessages,[]] [[],paragraphMessages] (by simp) (by simp) (by simp)

end Jlreq.Wire
