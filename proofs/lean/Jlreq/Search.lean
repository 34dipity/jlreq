-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Contract.Basic
import Jlreq.Partition

/-!
# Line search at one candidate endpoint

The components of a rank are the accumulated overrun, the remaining cost and the predecessor index.
The order and the two passes implementing the preference in §3.5.4 are project choices.
Every candidate in the list belongs to the current mandatory partition.
-/

namespace Jlreq.Search

/-- Rust derives the first two comparisons from the order of the fields in SearchCost. -/
def precedes (a b : Nat × Nat × Nat) : Bool :=
  decide (a.1 < b.1 ∨ (a.1 = b.1 ∧
    (a.2.1 < b.2.1 ∨ (a.2.1 = b.2.1 ∧ a.2.2 < b.2.2))))

/-- The predecessor closest to the beginning wins an exact cost tie. -/
theorem tie (overrun rest a b : Nat) :
    precedes (overrun, rest, a) (overrun, rest, b) = true ↔ a < b := by
  simp [precedes]

/-- An earlier break wins even when the search examines it last. -/
private theorem tie_witness :
    precedes (0, 518400, 1) (0, 518400, 2) = true ↔ 1 < 2 :=
  tie 0 518400 1 2

/-- Scan a nonempty list of reachable predecessors in visit order. -/
def best (head : Nat × Nat × Nat) (tail : List (Nat × Nat × Nat)) : Nat × Nat × Nat :=
  tail.foldl (fun old c => if precedes c old then c else old) head

/-- The selected rank occurs in the input and no input rank improves it. -/
theorem minimum (head : Nat × Nat × Nat) (tail : List (Nat × Nat × Nat)) :
    best head tail ∈ head :: tail ∧
      (head :: tail).all (fun c => !precedes c (best head tail)) = true := by
  induction tail generalizing head with
  | nil => simp [best, precedes]
  | cons c rest ih =>
    let next := if precedes c head then c else head
    have step : best head (c :: rest) = best next rest := rfl
    rw [step]
    have result := ih next
    simp only [List.mem_cons, List.all_cons, Bool.and_eq_true, Bool.not_eq_true'] at result ⊢
    obtain ⟨member, unbeaten, others⟩ := result
    refine ⟨?_, ?_, ?_, others⟩
    · rcases member with eq | mem
      · rw [eq]
        unfold next
        split <;> simp
      · exact Or.inr (Or.inr mem)
    all_goals
      generalize best next rest = winner at unbeaten ⊢
      unfold next at unbeaten
      split at unbeaten
      all_goals
        rename_i compared
        simp only [precedes, decide_eq_true_eq, decide_eq_false_iff_not] at compared unbeaten ⊢
        omega

/-- A shorter last line can lose to an earlier predecessor while an overrun loses to both. -/
private theorem minimum_witness :
    best (1, 0, 3) [(0, 1, 2), (0, 1, 1)] ∈ [(1, 0, 3), (0, 1, 2), (0, 1, 1)] ∧
      [(1, 0, 3), (0, 1, 2), (0, 1, 1)].all
        (fun c => !precedes c (best (1, 0, 3) [(0, 1, 2), (0, 1, 1)])) = true :=
  minimum (1, 0, 3) [(0, 1, 2), (0, 1, 1)]

/-- Only a strict excess can stop the remaining scan. -/
def stop (width available best : Nat) : Bool :=
  decide (width > available ∧ min (width - available) (2 ^ 62 - 1) > best)

/-- Every extension respecting the width floor loses even after the cost reaches its ceiling. -/
theorem pruning (low width available prefixCost bestCost : Nat)
    (floor : low ≤ width) (pruned : stop low available bestCost = true) :
    bestCost < min (prefixCost + (width - available)) (2 ^ 62 - 1) := by
  simp only [stop, decide_eq_true_eq] at pruned
  omega

/-- Reject an edge with at least one unit of overrun against a fitting line. -/
private theorem pruning_witness : 0 < min (1 + (2002 - 2000)) (2 ^ 62 - 1) :=
  pruning 2001 2002 2000 1 0 (by decide) (by decide)

/-- One regular cluster before the line ends -/
structure WidthStep where
  /-- Body after frame trimming -/
  own : Nat
  /-- Body with its following space after clamping -/
  natural : Nat
  /-- Space the reductions can remove at the boundary -/
  capacity : Nat
  /-- Eligibility for omission at a line head -/
  omitted : Bool

/-- The line end after the rules for omitted clusters -/
structure LineEnd where
  /-- Terminal body -/
  body : Nat
  /-- Space at the line end -/
  gap : Nat
  /-- Space the reduction rule retains -/
  limit : Nat
  /-- Indent and any accepted sentence space -/
  extra : Nat
  /-- Eligibility of the terminal mark for hanging -/
  hangs : Bool

/-- Guaranteed contribution outside the terminal cluster -/
def stepMinimum (x : WidthStep) : Nat :=
  if x.omitted then 0 else min x.own (x.natural - x.capacity)

/-- Interior steps after omitting any suppressed head -/
def visibleSteps : List WidthStep → List WidthStep
  | [] => []
  | x :: xs => if x.omitted then xs else x :: xs

/-- Difference between two cumulative prices clamped to the machine limit -/
def priceRange (prior xs : List WidthStep) (price : WidthStep → Nat) : Nat :=
  min ((prior ++ xs).map price).sum 9223372036854775807 -
    min (prior.map price).sum 9223372036854775807

/-- Indexed charge after removing any suppressed head -/
def interiorPrice (prior xs : List WidthStep) (price : WidthStep → Nat) : Nat :=
  let total := priceRange prior xs price
  match xs with
  | [] => 0
  | x :: _ => if x.omitted then total - price x else total

/-- Lower bound for the shared interior using the full paragraph index -/
def indexedMinimum (prior earlier shared rest : List WidthStep) : Nat :=
  let allSteps := prior ++ (earlier ++ shared) ++ rest
  if allSteps.all (fun x => decide (x.capacity ≤ x.natural)) = true ∧
      (allSteps.map WidthStep.natural).sum + 3 * 2147483647 ≤ 9223372036854775807 then
    priceRange (prior ++ earlier) shared stepMinimum
  else 0

/-- Earlier line width after reduction and any hanging -/
def measuredWidth (prior xs : List WidthStep) (last : LineEnd) (available : Nat) : Nat :=
  let occupied := interiorPrice prior xs WidthStep.natural + last.body + last.gap + last.extra
  let capacity := interiorPrice prior xs WidthStep.capacity + (last.gap - last.limit)
  let reduced := occupied - min (occupied - available) capacity
  if last.hangs then reduced - min (reduced - available) last.body else reduced

/-- The natural advances cover both the lower bound and the available reductions -/
private theorem step_budget (xs : List WidthStep)
    (safe : ∀ x ∈ xs, x.capacity ≤ x.natural) :
    (xs.map stepMinimum).sum + (xs.map WidthStep.capacity).sum ≤
      (xs.map WidthStep.natural).sum := by
  induction xs with
  | nil => simp
  | cons x xs ih =>
    have paid := safe x (by simp)
    have head : stepMinimum x + x.capacity ≤ x.natural := by
      unfold stepMinimum
      split <;> omega
    have tail := ih (fun y hy => safe y (List.mem_cons_of_mem x hy))
    simp only [List.map_cons, List.sum_cons]
    omega

/-- Omitting the first cluster removes its reduction and leaves the lower bound intact -/
private theorem visible_budget (xs : List WidthStep)
    (safe : ∀ x ∈ xs, x.capacity ≤ x.natural) :
    (xs.map stepMinimum).sum + ((visibleSteps xs).map WidthStep.capacity).sum ≤
      ((visibleSteps xs).map WidthStep.natural).sum := by
  cases xs with
  | nil => simp [visibleSteps]
  | cons x xs =>
    by_cases omitted : x.omitted = true
    · have tail := step_budget xs (fun y hy => safe y (List.mem_cons_of_mem x hy))
      simpa [visibleSteps, stepMinimum, omitted] using tail
    · simpa [visibleSteps, omitted] using step_budget (x :: xs) safe

/-- Differences of prefixes within the machine limit recover the sum over visible steps -/
private theorem exact_interior (prior xs : List WidthStep) (price : WidthStep → Nat)
    (fits : ((prior ++ xs).map price).sum ≤ 9223372036854775807) :
    interiorPrice prior xs price = ((visibleSteps xs).map price).sum := by
  have exactSum : priceRange prior xs price = (xs.map price).sum := by
    simp only [priceRange, List.map_append, List.sum_append] at fits ⊢
    omega
  unfold interiorPrice
  rw [exactSum]
  cases xs with
  | nil => rfl
  | cons x xs =>
    by_cases omitted : x.omitted = true <;> simp [visibleSteps, omitted]

/-- The width after reduction and hanging covers the bound for the shared suffix -/
private theorem measured_floor (prior earlier shared rest : List WidthStep)
    (last : LineEnd) (available : Nat) :
    indexedMinimum prior earlier shared rest ≤ measuredWidth prior (earlier ++ shared) last available := by
  unfold indexedMinimum
  dsimp only
  split
  · rename_i admitted
    have safe := admitted.1
    simp only [List.all_eq_true, decide_eq_true_eq] at safe
    have room := admitted.2
    rw [List.map_append, List.sum_append] at room
    have amounts := step_budget (prior ++ (earlier ++ shared)) (fun x hx => safe x
      (List.mem_append.mpr (.inl hx)))
    have natural := exact_interior prior (earlier ++ shared) WidthStep.natural (by omega)
    have capacity := exact_interior prior (earlier ++ shared) WidthStep.capacity (by omega)
    have low : priceRange (prior ++ earlier) shared stepMinimum ≤ (shared.map stepMinimum).sum := by
      simp only [priceRange, List.map_append, List.sum_append]
      omega
    have budget := visible_budget (earlier ++ shared) (fun x hx => safe x
      (List.mem_append.mpr (.inl (List.mem_append.mpr (.inr hx)))))
    rw [List.map_append, List.sum_append] at budget
    unfold measuredWidth
    rw [natural, capacity]
    dsimp only
    split <;> omega
  · exact Nat.zero_le _

/-- Strict loss for every earlier start at the same end under capped costs -/
theorem earlier_starts_lose (prior earlier shared rest : List WidthStep) (last : LineEnd)
    (available prefixCost bestCost : Nat)
    (pruned : stop (indexedMinimum prior earlier shared rest) available bestCost = true) :
    bestCost < min (prefixCost + (measuredWidth prior (earlier ++ shared) last available - available))
      (2 ^ 62 - 1) :=
  pruning _ _ _ _ _ (measured_floor prior earlier shared rest last available) pruned

/-- An omitted head, a reduced step, and a hanging terminal mark -/
private theorem earlier_starts_lose_witness : 44 < 45 :=
  earlier_starts_lose [⟨1, 1, 0, false⟩] [⟨2, 5, 2, true⟩] [⟨100, 100, 25, false⟩]
    [⟨10, 10, 0, false⟩] ⟨10, 5, 0, 0, true⟩ 30 0 44 (by decide)

/-- Adopt a second arrangement only when its line count agrees and it satisfies the minimum. -/
def replace (natural bought minimum last : Nat) : Bool :=
  decide (bought = natural ∧ last ≥ minimum)

/-- A failed second pass keeps the natural breaks and the short-line diagnostic. -/
theorem same_lines (natural bought minimum last : Nat) :
    replace natural bought minimum last = false ↔ bought ≠ natural ∨ last < minimum := by
  simp only [replace, decide_eq_false_iff_not]
  omega

/-- Two clusters on the last line cannot meet a request for three. -/
private theorem same_lines_witness :
    replace 3 3 3 2 = false ↔ 3 ≠ 3 ∨ 2 < 3 :=
  same_lines 3 3 3 2

/-- Overrun, other line charges, column costs, and the rank of equal-length cut sequences. -/
def pageLE (a b : Nat × Nat × Nat × Nat) : Bool :=
  decide (a.1 < b.1 ∨ (a.1 = b.1 ∧
    (a.2.1 < b.2.1 ∨ (a.2.1 = b.2.1 ∧
      (a.2.2.1 < b.2.2.1 ∨ (a.2.2.1 = b.2.2.1 ∧ a.2.2.2 ≤ b.2.2.2))))))

/-- Omit either of the two bounded line costs from a comparison. -/
def masked (capOver capRest : Bool) (a : Nat × Nat × Nat × Nat) : Nat × Nat × Nat × Nat :=
  (if capOver then 0 else a.1, if capRest then 0 else a.2.1, a.2.2)

/-- Add the same suffix to paths at an equal continuation state. -/
def appendScore (cap x y z : Nat) (a : Nat × Nat × Nat × Nat) : Nat × Nat × Nat × Nat :=
  (min cap (a.1 + x), min cap (a.2.1 + y), a.2.2.1 + z, a.2.2.2)

/-- Choose a prefix with least projected score. -/
def choosePrefix (c d : Bool) (head : Nat × Nat × Nat × Nat)
    (tail : List (Nat × Nat × Nat × Nat)) : Nat × Nat × Nat × Nat :=
  tail.foldl (fun old a => if pageLE (masked c d a) (masked c d old) then a else old) head

/-- Keep the winner for each combination of capped costs. -/
def keepPrefixes (head : Nat × Nat × Nat × Nat)
    (tail : List (Nat × Nat × Nat × Nat)) : List (Nat × Nat × Nat × Nat) :=
  [choosePrefix false false head tail, choosePrefix false true head tail,
   choosePrefix true false head tail, choosePrefix true true head tail]

/-- Choose the least projected rank from a nonempty set of competing prefixes. -/
private theorem choose_le (c d : Bool) (head b : Nat × Nat × Nat × Nat)
    (tail : List (Nat × Nat × Nat × Nat)) (member : b ∈ head :: tail) :
    pageLE (masked c d (choosePrefix c d head tail)) (masked c d b) = true := by
  induction tail generalizing head b with
  | nil =>
    obtain rfl := List.mem_singleton.mp member
    simp [choosePrefix, pageLE]
  | cons a rest ih =>
    let mid := if pageLE (masked c d a) (masked c d head) then a else head
    have same : choosePrefix c d head (a :: rest) = choosePrefix c d mid rest := rfl
    rw [same]
    simp only [List.mem_cons] at member
    rcases member with eq | eq | later
    · subst b
      have win := ih mid mid (List.mem_cons_self ..)
      generalize choosePrefix c d mid rest = winner at win ⊢
      unfold mid at win
      split at win
      · rename_i order
        simp only [pageLE, decide_eq_true_eq] at order win ⊢
        omega
      · exact win
    · subst b
      have win := ih mid mid (List.mem_cons_self ..)
      generalize choosePrefix c d mid rest = winner at win ⊢
      unfold mid at win
      split at win
      · exact win
      · rename_i order
        simp only [pageLE, decide_eq_true_eq] at order win ⊢
        omega
    · exact ih mid b (List.mem_cons_of_mem _ later)

/-- A ceiling on the reference path can erase a distinction but never favor a worse retained rank. -/
theorem projected_score (cap x y z : Nat) (a b : Nat × Nat × Nat × Nat)
    (wins : pageLE (masked (decide (cap ≤ b.1 + x)) (decide (cap ≤ b.2.1 + y)) a)
      (masked (decide (cap ≤ b.1 + x)) (decide (cap ≤ b.2.1 + y)) b) = true) :
    pageLE (appendScore cap x y z a) (appendScore cap x y z b) = true := by
  simp only [pageLE, masked] at wins
  apply decide_eq_true
  simp only [appendScore]
  by_cases over : cap ≤ b.1 + x <;> by_cases rest : cap ≤ b.2.1 + y <;>
    simp [over, rest] at wins <;> omega

/-- For each original prefix and common suffix a retained prefix finishes at least as well. -/
theorem capped_frontier (cap x y z : Nat) (head b : Nat × Nat × Nat × Nat)
    (tail : List (Nat × Nat × Nat × Nat)) (member : b ∈ head :: tail) :
    ∃ a ∈ keepPrefixes head tail,
      pageLE (appendScore cap x y z a) (appendScore cap x y z b) = true := by
  let c := decide (cap ≤ b.1 + x)
  let d := decide (cap ≤ b.2.1 + y)
  refine ⟨choosePrefix c d head tail, ?_, projected_score cap x y z _ b (choose_le c d head b tail member)⟩
  generalize c = u
  generalize d = v
  cases u <;> cases v <;> simp [keepPrefixes]

/-- Adding five units ties the overruns and leaves the second component decisive. -/
private theorem projected_score_witness :
    pageLE (appendScore 10 5 0 3 (6,2,0,1)) (appendScore 10 5 0 3 (5,4,1,2)) = true :=
  projected_score 10 5 0 3 (6,2,0,1) (5,4,1,2) (by decide)

/-- The smaller overrun loses when the suffix exhausts both cost components. -/
private theorem capped_frontier_witness :
    ∃ a ∈ keepPrefixes (6,2,0,1) [(5,4,1,2)],
      pageLE (appendScore 10 5 9 3 a) (appendScore 10 5 9 3 (5,4,1,2)) = true :=
  capped_frontier 10 5 9 3 (6,2,0,1) (5,4,1,2) [(5,4,1,2)] (by decide)

/-- Rank a continuation by both charges, space, and its first unconsumed break. -/
def queued (cap x y z finish : Nat) (a : Nat × Nat × Nat × Nat) : Nat × Nat × Nat × Nat :=
  let score := appendScore cap x y z a
  (score.1, score.2.1, score.2.2.1, finish)

/-- Every strict prefix leaves the queue before a completion, even with both line costs capped. -/
theorem prefix_priority (cap x y z finish : Nat) (a : Nat × Nat × Nat × Nat)
    (first : a.1 ≤ cap) (second : a.2.1 ≤ cap) (progress : a.2.2.2 < finish) :
    pageLE (queued cap x y z finish a) a = false := by
  simp [pageLE, queued, appendScore]
  omega

/-- A free continuation advances to the next breakpoint at both ceilings. -/
private theorem prefix_priority_witness :
    pageLE (queued 7 0 0 0 2 (7,7,0,1)) (7,7,0,1) = false :=
  prefix_priority 7 0 0 0 2 (7,7,0,1) (by decide) (by decide) (by decide)

/-- Penalties on the two sides of one split after all later lines have been visited. -/
def splitCost (moved carried : Bool) (head total first last : Nat) : Nat :=
  let start := if head ≠ 0 ∧ head < first then 1 else 0
  let charged := if moved then start else if carried then start else 0
  let waiting := if head > 0 ∧ (moved ∨ carried) then [head + last] else []
  charged + (waiting.filter (fun n => decide (n > total))).length

/-- Advancing twice across a column of notes still creates just one text boundary. -/
theorem carried_split (moved carried : Bool) (head tail first last : Nat)
    (crossed : (moved || carried) = true) (before : 0 < head) :
    splitCost moved carried head (head + tail) first last =
      (if head < first then 1 else 0) + (if tail < last then 1 else 0) := by
  have nonempty : head ≠ 0 := by omega
  cases moved <;> cases carried <;>
    simp [splitCost, nonempty, before, List.filter, Nat.add_lt_add_iff_left] at *
  all_goals split <;> simp_all

/-- Moving again after a carried note leaves both paragraph penalties payable once. -/
private theorem carried_split_witness :
    splitCost true true 1 (1 + 1) 2 2 =
      (if 1 < 2 then 1 else 0) + (if 1 < 2 then 1 else 0) :=
  carried_split true true 1 1 2 2 (by decide) (by decide)

/-- Each successful step consumes one candidate and follows a strictly earlier predecessor.
An absent predecessor represents a candidate with the unreached cost. -/
def follow (prev : Nat → Option Nat) : Nat → Nat → Option (List Nat)
  | 0, _ => none
  | fuel + 1, cursor =>
    match prev cursor with
    | none => none
    | some parent =>
      if cursor = 0 then some [0]
      else if parent < cursor then (follow prev fuel parent).map (cursor :: ·)
      else none

/-- Return the chosen break positions in source order. -/
def backtrack (prev : Nat → Option Nat) : Nat → Option (List Nat)
  | 0 => none
  | last + 1 => (follow prev (last + 1) last).map List.reverse

/-- A path contains the origin followed by exactly the recorded ascending edges. -/
inductive Route (prev : Nat → Option Nat) : Nat → List Nat → Prop where
  /-- The origin must be reachable. -/
  | origin {root : Nat} : prev 0 = some root → Route prev 0 [0]
  /-- Append the destination of one recorded forward edge. -/
  | step {a b : Nat} {xs : List Nat} :
      prev b = some a → a < b → Route prev a xs → Route prev b (xs ++ [b])

/-- Every returned list starts at the origin and follows the stored edges. -/
private theorem valid_path (prev : Nat → Option Nat) (fuel last : Nat) (xs : List Nat)
    (found : (follow prev fuel last).map List.reverse = some xs) : Route prev last xs := by
  induction fuel generalizing last xs with
  | zero => simp [follow] at found
  | succ fuel ih =>
    cases link : prev last with
    | none => simp [follow, link] at found
    | some earlier =>
      by_cases root : last = 0
      · subst last
        simp [follow, link] at found
        subst xs
        exact .origin link
      by_cases smaller : earlier < last
      · cases tail : follow prev fuel earlier with
        | none => simp [follow, link, root, smaller, tail] at found
        | some path =>
          simp [follow, link, root, smaller, tail] at found
          subst xs
          exact .step link smaller (ih earlier path.reverse (by simp [tail]))
      · simp [follow, link, root, smaller] at found

/-- A candidate index bounds the number of earlier nodes in every valid path. -/
private theorem complete_path (prev : Nat → Option Nat) (fuel last : Nat) (xs : List Nat)
    (path : Route prev last xs) (enough : last < fuel) :
    follow prev fuel last = some xs.reverse := by
  induction path generalizing fuel with
  | origin link =>
    cases fuel with
    | zero => omega
    | succ fuel => simp [follow, link]
  | @step a b xs link smaller _ ih =>
    cases fuel with
    | zero => omega
    | succ fuel =>
      have positive : b ≠ 0 := by omega
      simp [follow, link, positive, smaller, ih fuel (by omega)]

/-- Recovery accepts exactly the strictly ascending paths to the last candidate. -/
theorem backtrack_exact (prev : Nat → Option Nat) (last : Nat) (xs : List Nat) :
    backtrack prev (last + 1) = some xs ↔ Route prev last xs := by
  rw [backtrack]
  constructor
  · exact valid_path prev (last + 1) last xs
  · intro path
    simp [complete_path prev (last + 1) last xs path (by omega)]

/-- The final candidate skips the second break and reaches the origin through the first. -/
private theorem backtrack_exact_witness :
    backtrack (fun n => some (n / 2)) 4 = some [0, 1, 3] ↔
      Route (fun n => some (n / 2)) 3 [0, 1, 3] :=
  backtrack_exact (fun n => some (n / 2)) 3 [0, 1, 3]

/-- The origin and every appended endpoint bound the route in source order. -/
private theorem route_bounds (prev : Nat → Option Nat) (last : Nat) (xs : List Nat)
    (path : Route prev last xs) :
    xs.head? = some 0 ∧ xs.getLast? = some last ∧ xs.Pairwise (· ≤ ·) ∧
      ∀ x ∈ xs, x ≤ last := by
  induction path with
  | origin => simp
  | @step a b xs _ smaller _ ih =>
    obtain ⟨first, _, sorted, bound⟩ := ih
    refine ⟨by simp [List.head?_append, first], by simp, ?_, ?_⟩
    · refine List.pairwise_append.mpr ⟨sorted, by simp, ?_⟩
      intro x hx y hy
      have eq := List.mem_singleton.mp hy
      have := bound x hx
      omega
    · intro x hx
      rcases List.mem_append.mp hx with member | final
      · exact Nat.le_trans (bound x member) (Nat.le_of_lt smaller)
      · simp at final
        omega

/-- The ordered spans of a recovered chain contain every original index exactly once. -/
theorem backtrack_offsets (prev : Nat → Option Nat) (last : Nat) (breaks : List Nat)
    (found : backtrack prev (last + 1) = some breaks) :
    (Partition.lines breaks).flatMap Partition.span = List.range last := by
  obtain ⟨first, final, sorted, _⟩ := route_bounds prev last breaks
    ((backtrack_exact prev last breaks).mp found)
  exact Partition.lines_partition_clusters last breaks first final sorted

/-- The first line holds one position and the second holds two. -/
private theorem backtrack_offsets_witness :
    (Partition.lines [0, 1, 3]).flatMap Partition.span = List.range 3 :=
  backtrack_offsets (fun n => some (n / 2)) 3 [0, 1, 3] (by decide)

/-- Every recovered path assigns each byte to one line in source order. -/
theorem backtrack_partition (prev : Nat → Option Nat) (last : Nat) (breaks widths : List Nat)
    (found : backtrack prev (last + 1) = some breaks) (count : widths.length = last) :
    ((Partition.lines breaks).map (Partition.byteRange widths)).flatMap Partition.span =
      List.range widths.sum := by
  obtain ⟨first, final, sorted, _⟩ := route_bounds prev last breaks
    ((backtrack_exact prev last breaks).mp found)
  exact Partition.lines_partition_bytes last breaks first final sorted widths count

/-- A split after the first three bytes leaves two intervals on the second line. -/
private theorem backtrack_partition_witness :
    ((Partition.lines [0, 1, 3]).map (Partition.byteRange [3, 1, 3])).flatMap Partition.span =
      List.range [3, 1, 3].sum :=
  backtrack_partition (fun n => some (n / 2)) 3 [0, 1, 3] [3, 1, 3] (by decide) rfl

/-- Keep only deadlines that later lines might still satisfy. -/
def outstanding (seen : Nat) (limits : List Nat) : List Nat :=
  limits.filter fun deadline => decide (seen < deadline)

/-- The queue may discard fulfilled obligations before learning about later column breaks. -/
theorem expiry (seen total : Nat) (earlier later : List Nat) (monotone : seen ≤ total) :
    outstanding total (outstanding seen earlier ++ later) =
      outstanding total (earlier ++ later) := by
  induction earlier with
  | nil => rfl
  | cons head rest ih =>
    by_cases past : seen < head
    · simp [outstanding, List.filter, past] at ih ⊢
      split <;> simp_all
    · have expired : ¬total < head := by omega
      simp [outstanding, List.filter, past, expired] at ih ⊢
      exact ih

/-- Prepending new obligations and appending them give the same charge. -/
theorem native_deadlines (seen : Nat) (limits : List Nat) :
    (outstanding seen limits.reverse).length = (outstanding seen limits).length := by
  simp [outstanding, List.filter_reverse]

/-- Every charged break has strictly fewer than the requested number of trailing lines. -/
theorem short_suffix (total target : Nat) (cuts : List Nat)
    (valid : ∀ cut ∈ cuts, cut ≤ total) :
    (outstanding total (cuts.map (fun cut => cut + target))).length =
      (cuts.filter (fun cut => decide (total - cut < target))).length := by
  induction cuts with
  | nil => rfl
  | cons cut rest ih =>
    have here := valid cut (by simp)
    have tail := ih (by intro c mem; exact valid c (by simp [mem]))
    have charge : total < cut + target ↔ total - cut < target := by omega
    simp [outstanding, List.filter, charge] at tail ⊢
    split <;> simp_all

/-- One deadline expires at the boundary, one later, and the last one remains due. -/
private theorem expiry_witness :
    outstanding 5 (outstanding 3 [3, 4] ++ [6]) = outstanding 5 ([3, 4] ++ [6]) :=
  expiry 3 5 [3, 4] [6] (by decide)

/-- Reversing three deadlines preserves two charges. -/
private theorem native_deadlines_witness :
    (outstanding 3 [3, 4, 6].reverse).length = (outstanding 3 [3, 4, 6]).length :=
  native_deadlines 3 [3, 4, 6]

/-- A four-line paragraph ending after three cuts still owes for the last two. -/
private theorem short_suffix_witness :
    (outstanding 4 ([1, 2, 3].map (fun cut => cut + 3))).length =
      ([1, 2, 3].filter (fun cut => decide (4 - cut < 3))).length :=
  short_suffix 4 3 [1, 2, 3] (by simp)

/-- Crossing a paragraph boundary requires either exhaustion or an explicitly suppressed blank. -/
def endsParagraph (keep empty : Bool) (start last : Nat) : Bool :=
  decide (start = last) || (empty && !keep)

/-- Ordinary sources and preserved blanks contribute a line only while a break is pending. -/
theorem pending_line (keep empty : Bool) (start last : Nat) (bounded : start ≤ last) :
    endsParagraph keep empty start last = false ↔
      start < last ∧ (keep = true ∨ empty = false) := by
  cases keep <;> cases empty <;> simp [endsParagraph] <;> omega

/-- A blank has one candidate edge followed by its terminal node. -/
theorem blank_edge (keep : Bool) :
    endsParagraph keep true 0 1 = !keep ∧ endsParagraph keep true 1 1 = true := by
  cases keep <;> decide

/-- Two distinct positions can both have byte offset zero in an empty paragraph. -/
private theorem pending_line_witness :
    endsParagraph true true 0 1 = false ↔ 0 < 1 ∧ (true = true ∨ true = false) :=
  pending_line true true 0 1 (by decide)

/-- The terminal candidate consumes a blank exactly once. -/
private theorem blank_edge_witness :
    endsParagraph true true 0 1 = !true ∧ endsParagraph true true 1 1 = true :=
  blank_edge true

/-- The largest paragraph index reached by any prefix of the document. -/
def blockedAt (seen : Nat) (positions : List (Nat × Nat)) : Nat :=
  positions.foldl (fun furthest entry => max furthest entry.1) seen

/-- The traversal order and candidate offsets do not affect the reported paragraph. -/
theorem source_bound (seen bound : Nat) (positions : List (Nat × Nat)) :
    blockedAt seen positions ≤ bound ↔
      seen ≤ bound ∧ (positions.all fun entry => decide (entry.1 ≤ bound)) = true := by
  induction positions generalizing seen with
  | nil => simp [blockedAt]
  | cons head tail ih =>
    change blockedAt (max seen head.1) tail ≤ bound ↔ _
    rw [ih]
    simp [Nat.max_le, and_assoc]

/-- The last key of a lexicographically ordered map returns the same index as the fold. -/
theorem last_source (entries : List (Nat × Nat)) (last : Nat × Nat)
    (ordered : ∀ e ∈ entries, e.1 < last.1 ∨ (e.1 = last.1 ∧ e.2 ≤ last.2)) :
    blockedAt 0 (entries ++ [last]) = last.1 := by
  apply Nat.le_antisymm
  · apply (source_bound _ _ _).mpr
    simp only [List.all_eq_true, decide_eq_true_eq]
    refine ⟨Nat.zero_le _, ?_⟩
    intro e mem
    simp only [List.mem_append, List.mem_singleton] at mem
    rcases mem with prev | rfl
    · rcases ordered e prev with smaller | same
      · exact Nat.le_of_lt smaller
      · exact Nat.le_of_eq same.1
    · exact Nat.le_refl _
  · have all := ((source_bound 0 _ (entries ++ [last])).mp (Nat.le_refl _)).2
    simp only [List.all_eq_true, decide_eq_true_eq] at all
    exact all last (by simp)

/-- An empty paragraph still advances the index when the following paragraph cannot fit. -/
private theorem source_bound_witness :
    blockedAt 0 [(2, 0), (0, 1), (1, 0)] ≤ 2 ↔
      0 ≤ 2 ∧ ([(2, 0), (0, 1), (1, 0)].all fun entry : Nat × Nat => decide (entry.1 ≤ 2)) = true :=
  source_bound 0 2 [(2, 0), (0, 1), (1, 0)]

/-- The final paragraph index wins even when a preceding candidate offset is larger. -/
private theorem last_source_witness :
    blockedAt 0 ([(0, 3), (1, 0)] ++ [(2, 0)]) = 2 :=
  last_source [(0, 3), (1, 0)] (2, 0) (by decide)

/-- The body position, mark and registration break ties in that order. -/
def laterTable (a b : Nat × Nat × Nat) : Nat × Nat × Nat :=
  if a.1 < b.1 ∨ (a.1 = b.1 ∧ (a.2.1 < b.2.1 ∨ (a.2.1 = b.2.1 ∧ a.2.2 ≤ b.2.2))) then b else a

/-- Only an attempted table at the furthest reachable position can explain failure. -/
def failedTable (start : Nat) (failure : Option (Nat × Nat × Nat)) : Option Nat :=
  failure.bind fun entry => if entry.1 = start then some entry.2.2 else none

/-- Discarding a superseded failure preserves every possible attribution to a table. -/
theorem failed_source (start : Nat) (seen : Nat × Nat × Nat) (attempts : List (Nat × Nat × Nat))
    (reached : seen.1 ≤ start) (past : attempts.all (fun x => decide (x.1 ≤ start)) = true) :
    failedTable start (some (attempts.foldl laterTable seen)) = none ↔
      seen.1 < start ∧ (attempts.all fun x => decide (x.1 < start)) = true := by
  induction attempts generalizing seen with
  | nil =>
    simp only [failedTable, Option.bind_some, List.foldl_nil, List.all_nil, and_true]
    split <;> simp_all <;> omega
  | cons entry entries ih =>
    simp only [List.all_cons, Bool.and_eq_true, decide_eq_true_eq] at past ⊢
    have latest : (laterTable seen entry).1 = max seen.1 entry.1 := by
      unfold laterTable
      split <;> omega
    rw [List.foldl_cons, ih _ (by rw [latest]; omega) past.2, latest]
    have both : max seen.1 entry.1 < start ↔ seen.1 < start ∧ entry.1 < start := by
      by_cases order : seen.1 ≤ entry.1
      · rw [Nat.max_eq_right order]
        omega
      · rw [Nat.max_eq_left (by omega : entry.1 ≤ seen.1)]
        omega
    rw [both, and_assoc]

/-- A later mark outranks registration order while tied marks keep the last registration. -/
theorem failure_priority (start a b i j : Nat) :
    failedTable start (some (laterTable (start,a,i) (start,b,j))) =
      some (if a = b then max i j else if a < b then j else i) := by
  by_cases eq : a = b
  · subst b
    by_cases reg : i ≤ j
    · simp [laterTable, failedTable,reg, Nat.max_eq_right reg]
    · have greater : j ≤ i := by omega
      simp [laterTable, failedTable,reg, Nat.max_eq_left greater]
  · by_cases earlier : a < b <;> simp [laterTable, failedTable,eq,earlier]

/-- A column containing only an earlier failed attempt still reports an oversized body. -/
private theorem failed_source_witness :
    failedTable 6 (some ([(3,9,1)].foldl laterTable (0,6,2))) = none ↔
      0 < 6 ∧ ([(3,9,1)].all fun x : Nat × Nat × Nat => decide (x.1 < 6)) = true :=
  failed_source 6 (0,6,2) [(3,9,1)] (by decide) (by decide)

/-- A second table at the same mark fails after the first has fit. -/
private theorem failure_priority_witness :
    failedTable 0 (some (laterTable (0,0,0) (0,0,1))) = some 1 :=
  failure_priority 0 0 0 0 1

/-- Compare successive columns after the line and text-cut scores tie. -/
def earlierPictures : List Nat → List Nat → Bool
  | [], [] => false
  | [], _ :: _ => true
  | _ :: _, [] => false
  | a :: xs, b :: ys => if a = b then earlierPictures xs ys else decide (a < b)

/-- The one-based page and zero-based column form a single reading-order index. -/
def pictureIndex (width page column : Nat) : Nat :=
  (page - 1) * width + column

/-- A shared prefix and the suffix following the first difference cannot reverse the choice. -/
theorem picture_priority (common xs ys : List Nat) (a b : Nat) (different : a ≠ b) :
    earlierPictures (common ++ a :: xs) (common ++ b :: ys) = true ↔ a < b := by
  induction common with
  | nil => simp [earlierPictures, different]
  | cons head tail ih => simp [earlierPictures, ih]

/-- Lexicographic page and column order agrees with the absolute column on every valid spread. -/
theorem picture_address (n p q a b : Nat) (first : 0 < p) (second : 0 < q)
    (left : a < n) (right : b < n) :
    pictureIndex n p a < pictureIndex n q b ↔ p < q ∨ p = q ∧ a < b := by
  unfold pictureIndex
  have earlier (u v i j : Nat) (positive : 0 < u) (before : u < v) (inside : i < n) :
      (u - 1) * n + i < (v - 1) * n + j := by
    have le := Nat.mul_le_mul_right n (show u - 1 + 1 ≤ v - 1 by omega)
    rw [Nat.add_mul, Nat.one_mul] at le
    omega
  by_cases f : p < q
  · have := earlier p q a b first f left
    omega
  by_cases r : q < p
  · have := earlier q p b a second r right
    omega
  have equal : p = q := by omega
  subst q
  omega

/-- An earlier second illustration wins even if the final illustration is later. -/
private theorem picture_priority_witness :
    earlierPictures ([0] ++ 2 :: [5]) ([0] ++ 3 :: [4]) = true ↔ 2 < 3 :=
  picture_priority [0] [5] [4] 2 3 (by decide)

/-- The last column of one page precedes the first column of the following page. -/
private theorem picture_address_witness :
    pictureIndex 2 1 1 < pictureIndex 2 2 0 ↔ 1 < 2 ∨ 1 = 2 ∧ 1 < 0 :=
  picture_address 2 1 2 1 0 (by decide) (by decide) (by decide) (by decide)

end Jlreq.Search
