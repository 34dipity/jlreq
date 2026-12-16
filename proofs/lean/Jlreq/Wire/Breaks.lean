-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Wire.Paragraph

/-!
# Construct nesting and break declarations

The builder checks the supplied breaks before adding its terminal and tab opportunities.
-/

namespace Jlreq.Wire

/-- Sort the outer range first when two constructs start at the same byte. -/
def spanOrder (a b : Nat × Nat) : Bool :=
  decide (a.1 ≤ b.1 ∧ (a.1 = b.1 → b.2 ≤ a.2))

/-- Only strictly interleaved endpoints cross. -/
def crossed (a b : Nat × Nat) : Bool :=
  decide (a.1 < b.1 ∧ b.1 < a.2 ∧ a.2 < b.2)

/-- The two directions account for either declaration order. -/
def compatibleSpans (a b : Nat × Nat) : Bool :=
  !(crossed a b || crossed b a)

/-- The innermost active range has the smallest open end. -/
def spanStack : List Nat → List (Nat × Nat) → Bool
  | _, [] => true
  | stack, item :: rest =>
    let active := stack.dropWhile (fun stop => decide (stop ≤ item.1))
    if active.head?.any (fun stop => decide (item.2 > stop)) then false
    else spanStack (item.2 :: active) rest

/-- Completed ranges cannot cross any later start. -/
private theorem active_ends (stack : List Nat) (start : Nat) (sorted : stack.Pairwise (· ≤ ·)) :
    let active := stack.dropWhile (fun stop => decide (stop ≤ start))
    active.Pairwise (· ≤ ·) ∧ (∀ n, n ∈ active ↔ n ∈ stack ∧ start < n) := by
  induction stack with
  | nil => simp
  | cons stop stack ih =>
    obtain ⟨greater,tail⟩ := List.pairwise_cons.mp sorted
    simp only [List.dropWhile_cons,decide_eq_true_eq]
    split
    · obtain ⟨ordered,keep⟩ := ih tail
      exact ⟨ordered,fun n => by rw [keep,List.mem_cons]; grind⟩
    · exact ⟨sorted,fun n => by simp only [List.mem_cons]; grind⟩

/-- A nonempty stack needs just one comparison. -/
private theorem inner_end (stack : List Nat) (stop : Nat) (sorted : stack.Pairwise (· ≤ ·)) :
    stack.head?.any (fun n => decide (stop > n)) = false ↔ ∀ n ∈ stack, stop ≤ n := by
  cases stack with
  | nil => simp
  | cons first rest =>
    have after := (List.pairwise_cons.mp sorted).1
    simp only [List.head?_cons,Option.any_some,decide_eq_false_iff_not,List.mem_cons]
    grind

/-- Every earlier range is either finished or encloses the current range. -/
private theorem stack_order (items : List (Nat × Nat)) (stack : List Nat)
    (sorted : items.Pairwise (fun a b => spanOrder a b = true)) (nested : stack.Pairwise (· ≤ ·)) :
    spanStack stack items = true ↔
      items.Pairwise (fun a b => compatibleSpans a b = true) ∧
      ∀ item ∈ items, ∀ n ∈ stack, n ≤ item.1 ∨ item.2 ≤ n := by
  induction items generalizing stack with
  | nil => simp [spanStack]
  | cons item rest ih =>
    obtain ⟨ordered,tail⟩ := List.pairwise_cons.mp sorted
    simp only [spanOrder,decide_eq_true_eq] at ordered
    let active := stack.dropWhile (fun n => decide (n ≤ item.1))
    have ends := active_ends stack item.1 nested
    have prior : (∀ n ∈ active, item.2 ≤ n) ↔
        (∀ n ∈ stack, n ≤ item.1 ∨ item.2 ≤ n) := by
      simp only [active,ends.2]
      grind
    have pair : ∀ other ∈ rest, compatibleSpans item other = true ↔
        item.2 ≤ other.1 ∨ other.2 ≤ item.2 := by
      intro other member
      specialize ordered other member
      simp [compatibleSpans,crossed]
      omega
    rw [spanStack,List.pairwise_cons]
    change (if active.head?.any (fun n => decide (item.2 > n)) then false
      else spanStack (item.2 :: active) rest) = true ↔ _
    cases check : active.head?.any (fun n => decide (item.2 > n)) with
    | true =>
      have bad : ¬(∀ n ∈ stack, n ≤ item.1 ∨ item.2 ≤ n) := by
        rw [← prior,← inner_end _ _ ends.1,check]
        decide
      simp only [ite_true,Bool.false_eq_true,List.forall_mem_cons,bad,false_and,and_false]
    | false =>
      have fits := (inner_end active item.2 ends.1).mp check
      have next := List.pairwise_cons.mpr ⟨fits,ends.1⟩
      simp only [Bool.false_eq_true,ite_false,ih _ tail next,List.forall_mem_cons]
      constructor
      · rintro ⟨good,later⟩
        refine ⟨⟨fun x h => (pair x h).mpr (later x h).1,good⟩,prior.mp fits,?_⟩
        intro x h n member
        by_cases passed : n ≤ item.1
        · exact .inl (Nat.le_trans passed (ordered x h).1)
        exact (later x h).2 n ((ends.2 n).mpr ⟨member,by omega⟩)
      · rintro ⟨⟨safe,good⟩,_,later⟩
        exact ⟨good,fun x h => ⟨(pair x h).mp (safe x h),
          fun n member => later x h n ((ends.2 n).mp member).1⟩⟩

/-- Compare sorted ranges with a stack, all ordered pairs, or the remaining suffix. -/
def nestingAccepted (reader : SavedReader) (items : List (Nat × Nat)) : Bool :=
  match reader with
  | .rust => spanStack [] (items.mergeSort spanOrder)
  | .racket => items.all (fun a => items.all (fun b => !crossed a b))
  | _ => decide (items.Pairwise (fun a b => compatibleSpans a b = true))

/-- Ordered pairs catch exactly the crossings found by testing both directions in each suffix. -/
private theorem every_crossing (items : List (Nat × Nat)) :
    (∀ a ∈ items, ∀ b ∈ items, crossed a b = false) ↔
      items.Pairwise (fun a b => compatibleSpans a b = true) := by
  induction items with
  | nil => simp
  | cons a rest ih =>
    rw [List.pairwise_cons,← ih]
    have self : crossed a a = false := by simp [crossed]
    simp only [List.forall_mem_cons,compatibleSpans]
    grind

/-- Sorting by increasing start and decreasing end permits equal, nested and touching ranges. -/
theorem nesting_accepted (reader : SavedReader) (items : List (Nat × Nat)) :
    nestingAccepted reader items = nestingAccepted .spec items := by
  cases reader <;> try rfl
  · have trans : ∀ a b c, spanOrder a b = true → spanOrder b c = true → spanOrder a c = true := by
      simp only [spanOrder,decide_eq_true_eq]; intros; omega
    have total : ∀ a b, (spanOrder a b || spanOrder b a) = true := by
      simp only [spanOrder,Bool.or_eq_true,decide_eq_true_eq]; intros; omega
    have sorted := List.pairwise_mergeSort trans total items
    have both : ∀ {a b}, compatibleSpans a b = true → compatibleSpans b a = true := by
      simp only [compatibleSpans]; grind
    apply Bool.eq_iff_iff.mpr
    simp [nestingAccepted,stack_order _ [] sorted (by simp),(List.mergeSort_perm items spanOrder).pairwise_iff both]
  · apply Bool.eq_iff_iff.mpr
    simpa [nestingAccepted] using every_crossing items

/-- The outer construct appears after two nested constructs sharing an endpoint. -/
private theorem nesting_accepted_witness :
    nestingAccepted .rust [(4,7),(3,7),(0,8),(8,9)] = nestingAccepted .spec [(4,7),(3,7),(0,8),(8,9)] :=
  nesting_accepted .rust _

/-- Removing completed inner ranges must still expose an outer crossing. -/
private theorem stops_at_crossing :
    nestingAccepted .rust [(0,8),(1,5),(2,3),(5,9)] = false := by
  rw [nesting_accepted]
  decide

/-- The two sorted readers compare neighbors before generating a terminal break. -/
def differentNeighbors : List Nat → Bool
  | a :: b :: rest => a != b && differentNeighbors (b :: rest)
  | _ => true

/-- A duplicate in a monotone sequence always has an equal neighbor. -/
private theorem sorted_unique (points : List Nat) (ordered : points.Pairwise (· ≤ ·)) :
    differentNeighbors points = true ↔ points.Nodup := by
  induction points with
  | nil => simp [differentNeighbors]
  | cons a rest ih =>
    obtain ⟨lower,sorted⟩ := List.pairwise_cons.mp ordered
    cases rest with
    | nil => simp [differentNeighbors]
    | cons b tail =>
      rw [differentNeighbors,Bool.and_eq_true,ih sorted,List.nodup_cons]
      have later := (List.pairwise_cons.mp sorted).1
      have bound := lower b (by simp)
      simp only [bne_iff_ne]
      grind

/-- A set gains an element precisely when its key was absent. -/
def offsetCardinality : List Nat → Nat
  | [] => 0
  | n :: rest => offsetCardinality rest + (if n ∈ rest then 0 else 1)

/-- The set cannot outgrow its input, with equality exactly for distinct offsets. -/
private theorem offset_cardinality (points : List Nat) :
    offsetCardinality points ≤ points.length ∧ (points.length = offsetCardinality points ↔ points.Nodup) := by
  induction points with
  | nil => simp [offsetCardinality]
  | cons n rest ih =>
    rw [offsetCardinality,List.length_cons,List.nodup_cons]
    split <;> grind

/-- Canonical break order leaves the original input sequence intact. -/
def sortedOffsets (points : List Nat) : List Nat :=
  points.mergeSort (fun a b => decide (a ≤ b))

/-- The partition searches require only a nondecreasing order. -/
private theorem ordered_offsets (points : List Nat) : (sortedOffsets points).Pairwise (· ≤ ·) := by
  unfold sortedOffsets
  have trans : ∀ a b c : Nat, decide (a ≤ b) = true → decide (b ≤ c) = true → decide (a ≤ c) = true := by
    simp only [decide_eq_true_eq]; intros; omega
  have total : ∀ a b : Nat, (decide (a ≤ b) || decide (b ≤ a)) = true := by
    simp only [Bool.or_eq_true,decide_eq_true_eq]; intros; omega
  simpa only [decide_eq_true_eq] using List.pairwise_mergeSort trans total points

/-- Count keys, insert them one at a time, or compare adjacent sorted offsets. -/
def distinctOffsets (reader : SavedReader) (points : List Nat) : Bool :=
  match reader with
  | .spec => decide points.Nodup
  | .rust | .ocaml => differentNeighbors (sortedOffsets points)
  | .haskell => points.length == offsetCardinality points
  | .racket => insertPages .racket [] points

/-- The checks agree before an implicit end or tab break is added. -/
theorem distinct_offsets (reader : SavedReader) (points : List Nat) :
    distinctOffsets reader points = distinctOffsets .spec points := by
  have sorted : differentNeighbors (sortedOffsets points) = true ↔ points.Nodup :=
    (sorted_unique _ (ordered_offsets points)).trans (List.mergeSort_perm points _).nodup_iff
  apply Bool.eq_iff_iff.mpr
  cases reader <;> simp [distinctOffsets,sorted,(offset_cardinality points).2,page_insertion]

/-- The repetition is separated in the original order. -/
private theorem distinct_offsets_witness :
    distinctOffsets .ocaml [7,2,7] = distinctOffsets .spec [7,2,7] :=
  distinct_offsets .ocaml _

/-- The input has already excluded zero and the terminal byte. -/
def statedOffsets (value : JsonDatum) : List Nat :=
  (inputItems value "breaks").map (noteNumber "offset")

/-- Boundary failure takes precedence over repeated positions. -/
def offsetIssue (reader : SavedReader) (keys : List (Nat × Nat)) (value : JsonDatum) : Option String :=
  let points := statedOffsets value
  let kept := points.filter (fun n => n != 0)
  let tested := match reader with
    | .haskell => kept
    | _ => points
  if !(tested.all (textEdge reader keys value)) then
    some "input.break-splits-cluster: break offsets must be shaped-cluster boundaries"
  else if !(distinctOffsets reader kept) then
    some "input.duplicate-break: each byte offset may carry only one break kind"
  else none

/-- The positive offset check uses the same numeric field as break construction. -/
private theorem break_positive (chars : List Char) (entry : JsonDatum)
    (ok : breakFields .spec chars entry = true) : noteNumber "offset" entry ≠ 0 := by
  have value := (Bool.and_eq_true_iff.mp ok).2
  unfold noteNumber noteField at *
  cases h : noteMember "offset" entry with
  | none => rw [h] at value; contradiction
  | some item =>
    rw [h] at value
    cases item <;> try contradiction
    simp only [Option.getD_some,breakOffset,Bool.and_eq_true,decide_eq_true_eq] at value
    simp only [readOrdinal,ite_eq_left (Int.le_of_lt value.1.2.1),Option.getD_some]
    omega

/-- Every declared offset passed its type, range and scalar boundary checks. -/
def offsetDomain (value : JsonDatum) : Bool :=
  (inputItems value "breaks").all (breakFields .spec (inputChars value))

/-- Every accepted paragraph supplied the stated offsets to the field checks. -/
theorem offset_domain (style : SavedCheck) (document : Bool) (value kept : JsonDatum)
    (ok : paragraphFields .spec style document value = .ok kept) :
    offsetDomain kept = true := by
  unfold paragraphFields measuredCheck optionResult at ok
  split at ok
  · split at ok
    · rename_i optional
      cases ok
      let test := breakFields .spec (inputChars value)
      have passed : inputOverride (savedItems test) value "breaks" = true := by
        simp only [optionChecks] at optional
        cases initial : inputOverride (savedItems test) value "breaks"
        · rw [show inputOverride (savedItems (breakFields .spec (inputChars value))) value "breaks" = false
            from initial] at optional
          contradiction
        · rfl
      unfold offsetDomain inputItems noteField
      unfold inputOverride at passed
      cases h : noteMember "breaks" value with
      | none => rfl
      | some item =>
        rw [h] at passed
        cases item <;> try contradiction
        exact passed
    · contradiction
  · contradiction

/-- The two tones occupy one two-line construct. -/
private def twoSublines : JsonDatum :=
  .object [("kind".toList,.text "furiwake".toList),("range".toList,.array [.number 0,.number 4]),
    ("columns".toList,.number 2),("line_gap".toList,.number 0)]

/-- The adjacent tones cover two measured clusters without an allowed interior edge. -/
private def twoTones : JsonDatum :=
  .object [("source".toList,.text ['˥','˩']),("frame".toList,.text "proportional".toList),
    ("size".toList,.object [("inline".toList,.number 8),("block".toList,.number 8)]),
    ("clusters".toList,.array [
      .object [("range".toList,.array [.number 0,.number 2]),("advance".toList,.number 8)],
      .object [("range".toList,.array [.number 2,.number 4]),("advance".toList,.number 8)]]),
    ("line_extent".toList,.number 32),("constructs".toList,.array [twoSublines])]

/-- The array of break declarations may be omitted. -/
private theorem offset_domain_witness : offsetDomain twoTones = true :=
  offset_domain (readStyle .spec) false twoTones _ (by rfl)

/-- Filtering zero from validated declarations preserves both the sequence and its first diagnostic. -/
theorem offset_issue (reader : SavedReader) (keys : List (Nat × Nat)) (value : JsonDatum)
    (ok : measuredSlices value = true)
    (fields : offsetDomain value = true) :
    offsetIssue reader keys value = offsetIssue .spec keys value := by
  unfold offsetDomain at fields
  have positive : (statedOffsets value).filter (fun n => n != 0) = statedOffsets value := by
    apply List.filter_eq_self.mpr
    intro n member
    obtain ⟨item,valid,rfl⟩ := List.mem_map.mp member
    exact bne_iff_ne.mpr (break_positive _ _ (List.all_eq_true.mp fields item valid))
  simp only [offsetIssue,positive,distinct_offsets reader,text_edge reader keys value ok]
  cases reader <;> rfl

/-- The two offset declarations differ only in kind. -/
private def repeatedPoint : JsonDatum :=
  .object [("source".toList,.text ['˥','˩']),
    ("clusters".toList,.array (measuredItems twoTones)),
    ("breaks".toList,.array [
      .object [("offset".toList,.number 2),("kind".toList,.text "allowed".toList)],
      .object [("offset".toList,.number 2),("kind".toList,.text "mandatory".toList)]])]

/-- The set comparison sees both declarations. -/
private theorem offset_issue_witness :
    offsetIssue .haskell [] repeatedPoint = offsetIssue .spec [] repeatedPoint :=
  offset_issue .haskell [] repeatedPoint (by rfl) (by rfl)

/-- A declared split belongs to a construct only in its open interval. -/
def splitInside (first last offset : Nat) : Bool :=
  decide (first < offset ∧ offset < last)

/-- Count interior offsets by partition indices, filters or a sum of indicators. -/
def declaredSplits (reader : SavedReader) (points : List Nat) (first last : Nat) : Nat :=
  let inside := splitInside first last
  match reader with
  | .rust =>
    let ordered := sortedOffsets points
    let lo := (ordered.takeWhile (fun n => decide (n ≤ first))).length
    let hi := (ordered.takeWhile (fun n => decide (n < last))).length
    hi - lo
  | .ocaml => ((sortedOffsets points).filter inside).length
  | .racket => points.foldl (fun n offset => n + (if inside offset then 1 else 0)) 0
  | .haskell => (points.filter inside).length
  | .spec => points.countP inside

/-- A monotone prefix test counts exactly the keys satisfying it. -/
private theorem prefix_count (items : List Nat) (p : Nat → Bool) (ordered : items.Pairwise (· ≤ ·))
    (lower : ∀ i j, i ≤ j → p j = true → p i = true) :
    (items.takeWhile p).length = items.countP p := by
  induction items with
  | nil => rfl
  | cons n rest ih =>
    obtain ⟨ge,tail⟩ := List.pairwise_cons.mp ordered
    rw [List.takeWhile_cons,List.countP_cons]
    split
    · simp [ih tail]
    · rename_i no
      have absent : rest.countP p = 0 :=
        List.countP_eq_zero.mpr (fun x h ok => no (lower n x (ge x h) ok))
      simp [absent]

/-- Counting closed lower endpoints and strict interior points reaches the open upper endpoint. -/
private theorem split_counts (points : List Nat) (first last : Nat) (lt : first < last) :
    points.countP (fun n => decide (n < last)) =
      points.countP (fun n => decide (n ≤ first)) + points.countP (splitInside first last) := by
  induction points with
  | nil => rfl
  | cons n rest ih =>
    simp only [List.countP_cons,splitInside,decide_eq_true_eq] at *
    split <;> split <;> split <;> omega

/-- The sum counts the elements accepted by the predicate, preserving any incoming total. -/
private theorem sum_indicators {α : Type} (items : List α) (p : α → Bool) (start : Nat) :
    items.foldl (fun n x => n + (if p x then 1 else 0)) start = start + items.countP p := by
  induction items generalizing start with
  | nil => rfl
  | cons item rest ih =>
    rw [List.foldl_cons,ih,List.countP_cons]
    omega

/-- Both endpoints and any exterior breaks are excluded, even in unsorted input. -/
theorem declared_splits (reader : SavedReader) (points : List Nat) (first last : Nat) (lt : first < last) :
    declaredSplits reader points first last = declaredSplits .spec points first last := by
  have same : (sortedOffsets points).countP (splitInside first last) = points.countP (splitInside first last) := by
    rw [List.countP_eq_length_filter,List.countP_eq_length_filter]
    exact ((List.mergeSort_perm points _).filter _).length_eq
  cases reader with
  | spec => rfl
  | haskell => exact List.countP_eq_length_filter.symm
  | ocaml => exact List.countP_eq_length_filter.symm.trans same
  | racket => simp only [declaredSplits,sum_indicators,Nat.zero_add]
  | rust =>
    have sorted := ordered_offsets points
    simp only [declaredSplits]
    rw [prefix_count _ _ sorted (by simp only [decide_eq_true_eq]; intros; omega),
        prefix_count _ _ sorted (by simp only [decide_eq_true_eq]; intros; omega),
        split_counts _ _ _ lt,same]
    omega

/-- Offsets one and seven mark the ends of the range. -/
private theorem declared_splits_witness :
    declaredSplits .rust [7,5,1,9,2] 1 7 = declaredSplits .spec [7,5,1,9,2] 1 7 :=
  declared_splits .rust _ _ _ (by decide)

/-- The terminal byte has the ordinal just beyond the last measured cluster. -/
def measuredOrdinal (spans : List (Nat × Nat)) (limit point : Nat) : Nat :=
  if point = limit then spans.length else (spans.map Prod.fst).idxOf point

/-- The ranks of the strict and inclusive prefixes differ by one at each present edge. -/
private theorem edge_rank (edges : List Nat) (point : Nat) (ordered : edges.Pairwise (· < ·))
    (present : point ∈ edges) :
    edges.countP (fun n => decide (n < point)) = edges.idxOf point ∧
    edges.countP (fun n => decide (n ≤ point)) = edges.idxOf point + 1 := by
  induction edges with
  | nil => contradiction
  | cons x rest ih =>
    obtain ⟨ahead,tail⟩ := List.pairwise_cons.mp ordered
    rcases List.mem_cons.mp present with rfl|later
    · have lt : rest.countP (fun n => decide (n < point)) = 0 :=
        List.countP_eq_zero.mpr (fun y h => by simp; exact Nat.le_of_lt (ahead y h))
      have le : rest.countP (fun n => decide (n ≤ point)) = 0 :=
        List.countP_eq_zero.mpr (fun y h => by simp; exact ahead y h)
      simp [lt,le]
    · have lt := ahead point later
      obtain ⟨low,high⟩ := ih tail later
      simp [List.idxOf_cons,low,high,lt,Nat.ne_of_lt lt,Nat.le_of_lt lt]

/-- No measured interval straddles a measured edge. -/
private theorem separated_edge (boundaries : List Nat) (limit cursor : Nat) (spans : List (Nat × Nat))
    (covered : clusterCoverage boundaries limit cursor spans = true)
    (point : Nat) (present : point ≤ cursor ∨ point ∈ spans.map Prod.snd) :
    ∀ span ∈ spans, point ≤ span.1 ↔ point < span.2 := by
  induction spans generalizing cursor with
  | nil => simp
  | cons span rest ih =>
    obtain ⟨a,b⟩ := span
    rw [clusterCoverage] at covered
    split at covered
    · contradiction
    split at covered
    · contradiction
    split at covered
    · contradiction
    rename_i nonempty fits _
    simp at fits
    have later := (List.pairwise_cons.mp (cluster_edges _ _ _ _ covered).2).1
    simp only [List.map_cons,List.mem_cons] at present
    rw [List.forall_mem_cons]
    exact ⟨by grind,ih b covered (by grind)⟩

/-- The binary search over starts and the explicit terminal case give an index in the complete edge list. -/
theorem measured_ordinal (boundaries : List Nat) (limit : Nat) (spans : List (Nat × Nat))
    (covered : clusterCoverage boundaries limit 0 spans = true)
    (point : Nat) (edge : point ∈ 0 :: spans.map Prod.snd) :
    measuredOrdinal spans limit point = (0 :: spans.map Prod.snd).idxOf point := by
  have order := (cluster_edges _ _ _ _ covered).1
  rw [order] at edge ⊢
  rw [measuredOrdinal,List.idxOf_append]
  have final : limit ∉ spans.map Prod.fst := by
    intro present
    obtain ⟨span,member,equal⟩ := List.mem_map.mp present
    have bounds := List.all_eq_true.mp (cluster_partition _ _ _ _ covered).2 span member
    simp only [decide_eq_true_eq] at bounds
    omega
  by_cases done : point = limit
  · subst point
    simp [final]
  · have earlier : point ∈ spans.map Prod.fst := by simpa [done] using edge
    simp [done,earlier]

/-- Two multibyte clusters make the terminal ordinal two. -/
private theorem measured_ordinal_witness :
    measuredOrdinal [(0,2),(2,4)] 4 4 = (0 :: [(0,2),(2,4)].map Prod.snd).idxOf 4 :=
  measured_ordinal [0,2,4] 4 [(0,2),(2,4)] (by decide) 4 (by decide)

/-- Count a complete cluster when both of its edges are in the closed range. -/
def fullyInside (first last : Nat) (span : Nat × Nat) : Bool :=
  decide (first ≤ span.1 ∧ span.2 ≤ last)

/-- Each implementation counts measurements before considering permitted split positions. -/
def sublineCapacity (reader : SavedReader) (spans : List (Nat × Nat)) (limit first last : Nat) : Nat :=
  let inside := fullyInside first last
  match reader with
  | .rust => measuredOrdinal spans limit last - measuredOrdinal spans limit first
  | .haskell => 1 + ((spans.map Prod.snd).filter (splitInside first last)).length
  | .ocaml => spans.foldl (fun n item => if inside item then n + 1 else n) 0
  | .racket => spans.foldl (fun n item => n + (if inside item then 1 else 0)) 0
  | .spec => spans.countP inside

/-- Count the same spans with the accumulator update used by the array fold. -/
private theorem increment_inside (spans : List (Nat × Nat)) (first last start : Nat) :
    spans.foldl (fun n item => if fullyInside first last item then n + 1 else n) start =
      start + spans.countP (fullyInside first last) := by
  induction spans generalizing start with
  | nil => rfl
  | cons item rest ih =>
    rw [List.foldl_cons,ih,List.countP_cons]
    split <;> omega

/-- In a measured partition the rank difference counts whole spans, including those in inseparable pairs. -/
theorem subline_capacity (reader : SavedReader) (boundaries : List Nat) (limit : Nat) (spans : List (Nat × Nat))
    (covered : clusterCoverage boundaries limit 0 spans = true) (first last : Nat) (lt : first < last)
    (start : first ∈ 0 :: spans.map Prod.snd) (stop : last ∈ 0 :: spans.map Prod.snd) :
    sublineCapacity reader spans limit first last = sublineCapacity .spec spans limit first last := by
  let edges := 0 :: spans.map Prod.snd
  have ordered : edges.Pairwise (· < ·) := (cluster_edges _ _ _ _ covered).2
  have low := (edge_rank edges first ordered start).2
  obtain ⟨before,through⟩ := edge_rank edges last ordered stop
  have separated := separated_edge _ _ _ _ covered first (by simpa using start)
  have whole : edges.countP (splitInside first (last + 1)) = spans.countP (fullyInside first last) := by
    simp only [edges,List.countP_cons,splitInside,decide_eq_true_eq,Nat.not_lt_zero,false_and,
      ite_false,Nat.add_zero,List.countP_map]
    apply List.countP_congr
    intro span member
    simp only [Function.comp_apply,splitInside,fullyInside,decide_eq_true_eq,Nat.lt_succ_iff,separated span member]
  have count := split_counts edges first (last + 1) (by omega)
  simp only [Nat.lt_succ_iff,whole] at count
  have splitAt := split_counts edges first last lt
  have interior : edges.countP (splitInside first last) =
      ((spans.map Prod.snd).filter (splitInside first last)).length := by
    rw [← List.countP_eq_length_filter]
    simp [edges,splitInside]
  cases reader with
  | spec => rfl
  | rust =>
    simp only [sublineCapacity,measured_ordinal _ _ _ covered first start,measured_ordinal _ _ _ covered last stop]
    change edges.idxOf last - edges.idxOf first = _
    omega
  | haskell =>
    simp only [sublineCapacity]
    omega
  | ocaml => simp only [sublineCapacity,increment_inside,Nat.zero_add]
  | racket => simp only [sublineCapacity,sum_indicators,Nat.zero_add]

/-- The interior at byte two still contributes one measured end. -/
private theorem subline_capacity_witness :
    sublineCapacity .haskell [(0,2),(2,4)] 4 0 4 = sublineCapacity .spec [(0,2),(2,4)] 4 0 4 :=
  subline_capacity .haskell [0,2,4] 4 [(0,2),(2,4)] (by decide) 0 4 (by decide) (by decide) (by decide)

/-- A nonempty declared range survives the conversion from JSON integers to byte offsets. -/
private theorem positive_span (chars : List Char) (limit : Nat) (value : JsonDatum)
    (valid : rubySlice .spec chars 0 limit value = true) :
    ((notePair value).getD (0,0)).1 < ((notePair value).getD (0,0)).2 := by
  unfold rubySlice at valid
  split at valid
  · simp only [Bool.and_eq_true,rubyInterval,decide_eq_true_eq] at valid
    exact valid.2.1.1.2.2.1
  · contradiction

/-- The declared count cannot exceed the unsigned sixteen-bit field. -/
private theorem column_bounds (item : JsonDatum)
    (valid : constructCount .spec (noteField "columns" item) = true) :
    1 ≤ noteNumber "columns" item ∧ noteNumber "columns" item ≤ 65535 := by
  unfold noteNumber noteField at *
  cases h : noteMember "columns" item with
  | none => rw [h] at valid; contradiction
  | some count =>
    rw [h] at valid
    cases count <;> try contradiction
    simp only [Option.getD_some,constructCount,checkedMinimum,decide_eq_true_eq] at valid
    rename_i n
    have unsigned : 0 ≤ n := by omega
    simp only [readOrdinal,ite_eq_left unsigned,Option.getD_some]
    omega

/-- Rust's checked increment cannot overflow and still equal an accepted column count. -/
def splitMatches (reader : SavedReader) (columns splits : Nat) : Bool :=
  match reader with
  | .rust => decide (splits < 18446744073709551615) && splits + 1 == columns
  | .spec => splits + 1 == columns
  | _ => splits == columns - 1

/-- All readers require one fewer split than the positive number of sublines. -/
theorem split_matches (reader : SavedReader) (columns splits : Nat) (lo : 1 ≤ columns) (hi : columns ≤ 65535) :
    splitMatches reader columns splits = splitMatches .spec columns splits := by
  apply Bool.eq_iff_iff.mpr
  cases reader <;> simp only [splitMatches,Bool.and_eq_true,decide_eq_true_eq,beq_iff_eq] <;> omega

/-- One split separates two sublines. -/
private theorem split_matches_witness : splitMatches .rust 2 1 = splitMatches .spec 2 1 :=
  split_matches .rust 2 1 (by decide) (by decide)

/-- Furiwake requires enough whole clusters before it considers the number of declared splits. -/
def furiwakeIssue (reader : SavedReader) (value item : JsonDatum) : Option String :=
  if ruleString (noteField "kind" item) = some "furiwake" then
    let interval := noteInterval item
    let columns := noteNumber "columns" item
    let limit := (String.ofList (inputChars value)).utf8ByteSize
    let capacity := sublineCapacity reader (inputSpans value) limit interval.1 interval.2
    let splits := declaredSplits reader (statedOffsets value) interval.1 interval.2
    if columns > capacity then
      some "input.furiwake-empty-subline: every furiwake subline must contain at least one shaped cluster"
    else if !(splitMatches reader columns splits) then
      some "input.furiwake-split-count: furiwake needs exactly one declared split between adjacent sublines"
    else none
  else none

/-- Passing the earlier endpoint checks supplies the two measured ranks for this item. -/
theorem furiwake_issue (reader : SavedReader) (keys : List (Nat × Nat)) (document : Bool)
    (value item : JsonDatum) (measured : measuredSlices value = true)
    (fields : constructFields .spec document (inputChars value) item = true)
    (aligned : baseIssue .spec keys value item = none) :
    furiwakeIssue reader value item = furiwakeIssue .spec value item := by
  obtain ⟨interval,payload⟩ := Bool.and_eq_true_iff.mp fields
  have lt : (noteInterval item).1 < (noteInterval item).2 := positive_span _ _ _ interval
  have checked : textEdge .spec keys value (noteInterval item).1 = true ∧
      textEdge .spec keys value (noteInterval item).2 = true := by
    simp only [baseIssue] at aligned
    split at aligned
    · contradiction
    · rename_i ends
      simpa using ends
  have physical (n : Nat) (edge : textEdge .spec keys value n = true) : n ∈ 0 :: (inputSpans value).map Prod.snd :=
    List.contains_iff_mem.mp (Bool.and_eq_true_iff.mp edge).1
  have covered := (input_spans value measured).1
  by_cases kind : ruleString (noteField "kind" item) = some "furiwake"
  · rw [kind,constructPayload] at payload
    have bounds := column_bounds item (Bool.and_eq_true_iff.mp (Bool.and_eq_true_iff.mp payload).1).2
    have capacity := subline_capacity reader (haskellEdges (inputChars value)) _ _ covered _ _ lt
      (physical _ checked.1) (physical _ checked.2)
    simp only [furiwakeIssue,capacity,declared_splits reader _ _ _ lt,
      split_matches reader _ _ bounds.1 bounds.2]
  · simp [furiwakeIssue,kind]

/-- Two clusters supply the requested capacity, but the declaration omits the split. -/
private theorem furiwake_issue_witness :
    furiwakeIssue .haskell twoTones twoSublines =
      furiwakeIssue .spec twoTones twoSublines :=
  furiwake_issue .haskell [] false _ twoSublines (by rfl) (by rfl) (by rfl)

/-- The ordered passes check bases, crossings, positions, duplicates and finally subline counts. -/
def breakIssue (reader : SavedReader) (keys : List (Nat × Nat)) (value : JsonDatum) : Option String :=
  let items := constructItems value
  (constructIssue reader keys value).orElse fun _ =>
    if !(nestingAccepted reader (items.map noteInterval)) then
      some "input.crossing-constructs: inline construct ranges may nest or be disjoint, but may not cross"
    else (offsetIssue reader keys value).orElse fun _ => items.findSome? (furiwakeIssue reader value)

/-- An accepted sequence has already supplied both endpoints of every construct. -/
private theorem aligned_items (keys : List (Nat × Nat)) (value : JsonDatum)
    (ok : constructIssue .spec keys value = none) :
    ∀ item ∈ constructItems value, baseIssue .spec keys value item = none := by
  apply List.findSome?_eq_none_iff.mp
  simp only [constructIssue] at ok
  cases a : keyIssue .spec keys value <;> rw [a] at ok
  · cases b : (constructItems value).findSome? (annotationIssue .spec keys) <;> rw [b] at ok
    · exact ok
    · contradiction
  · contradiction

/-- No later subline error can replace an earlier shape or boundary diagnostic. -/
theorem break_issue (reader : SavedReader) (keys : List (Nat × Nat)) (document : Bool) (value : JsonDatum)
    (valid : constructDomain document value = true) (offsets : offsetDomain value = true) :
    breakIssue reader keys value = breakIssue .spec keys value := by
  obtain ⟨covered,items⟩ := Bool.and_eq_true_iff.mp valid
  simp only [breakIssue,construct_issue reader keys document value valid,nesting_accepted reader,
    offset_issue reader keys value covered offsets]
  cases finished : constructIssue .spec keys value with
  | some => rfl
  | none =>
    have aligned := aligned_items keys value finished
    have splits (rows : List JsonDatum) (subset : rows ⊆ constructItems value) :
        rows.findSome? (furiwakeIssue reader value) = rows.findSome? (furiwakeIssue .spec value) := by
      induction rows with
      | nil => rfl
      | cons item rest ih =>
        have h : item ∈ constructItems value := subset (by simp)
        have same := furiwake_issue reader keys document value item covered
          (List.all_eq_true.mp items item h) (aligned item h)
        have tail := ih (fun _ member => subset (List.mem_cons_of_mem _ member))
        simp only [List.findSome?_cons,same,tail]
    rw [splits _ (fun _ h => h)]

/-- The admissible two-line construct needs one declared split. -/
private theorem break_issue_witness :
    breakIssue .rust [] twoTones = breakIssue .spec [] twoTones :=
  break_issue .rust _ false _ (by decide +kernel) (by decide +kernel)

/-- Standalone text reaches tab validation only after its declared breaks have passed. -/
def checkedBreaks (reader : SavedReader) (keys : List (Nat × Nat)) (next : StyledContent) : StyledContent :=
  fun settings line id request =>
    match request with
    | .document .. => next settings line id request
    | .paragraph value =>
      match breakIssue reader keys value with
      | some reason => .inl reason
      | none => next settings line id request

/-- Keep the successful prefix while applying break validation to standalone requests. -/
def breakRun (reader : SavedReader) (keys : List (Nat × Nat)) (next : StyledContent) :
    List (List UInt8) → Transcript :=
  assignedRun reader (checkedBreaks reader keys next)

/-- The four break checks reach the same continuation or first invalid request across chunk boundaries. -/
theorem break_run (reader : SavedReader) (keys : List (Nat × Nat)) (next : StyledContent)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    breakRun reader keys next chunks = breakRun .spec keys next parts := by
  apply assigned_domain reader _ _ _ chunks parts bytes
  intro n id request ok
  cases request with
  | document => rfl
  | paragraph value =>
    obtain ⟨source,_,fields⟩ := ok
    simp only [checkedBreaks,break_issue reader keys false value (construct_domain _ _ _ _ fields)
      (offset_domain _ _ _ _ fields)]

/-- The Appendix A pair is two measured clusters and one indivisible break unit. -/
private def missingSplit : List UInt8 :=
  "{\"id\":\"p\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"protocol\":\"jlreq.conformance/1\",\"request\":{\"source\":\"˥˩\",\"frame\":\"proportional\",\"size\":{\"inline\":8,\"block\":8},\"clusters\":[{\"range\":[0,2],\"advance\":8},{\"range\":[2,4],\"advance\":8}],\"line_extent\":32,\"constructs\":[{\"kind\":\"furiwake\",\"range\":[0,4],\"columns\":2,\"line_gap\":0}]}}\n".toUTF8.data.toList

/-- A prohibited interior position does not reduce the number of measurements. -/
private theorem break_run_witness :
    breakRun .haskell [(741,745)] (fun _ => blockMarker) [missingSplit,[]] =
      breakRun .spec [(741,745)] (fun _ => blockMarker) [missingSplit] :=
  break_run .haskell _ _ _ _ (by simp)

/-- All six comparisons pass through nesting and declared-break validation. -/
theorem break_pairs (keys : List (Nat × Nat)) (next : StyledContent) (r h o k : List (List UInt8))
    (hsBytes : r.flatten = h.flatten) (mlBytes : r.flatten = o.flatten) (rkBytes : r.flatten = k.flatten) :
    sixTranscripts (breakRun .rust keys next r) (breakRun .haskell keys next h)
      (breakRun .ocaml keys next o) (breakRun .racket keys next k) := by
  rw [break_run .rust _ _ r r rfl,break_run .haskell _ _ h r hsBytes.symm,
    break_run .ocaml _ _ o r mlBytes.symm,break_run .racket _ _ k r rkBytes.symm]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- Empty chunks do not affect the first diagnostic. -/
private theorem break_pairs_witness :
    sixTranscripts (breakRun .rust [(741,745)] (fun _ => blockMarker) [missingSplit])
      (breakRun .haskell [(741,745)] (fun _ => blockMarker) [[],missingSplit])
      (breakRun .ocaml [(741,745)] (fun _ => blockMarker) [missingSplit,[]])
      (breakRun .racket [(741,745)] (fun _ => blockMarker) [[],missingSplit,[]]) :=
  break_pairs [(741,745)] (fun _ => blockMarker) [missingSplit] [[],missingSplit] [missingSplit,[]] [[],missingSplit,[]]
    (by simp) (by simp) (by simp)

/-- The two measurements pass the capacity check and the absent split stops the request. -/
private theorem missing_split_diagnostic :
    constructDomain false twoTones = true ∧
      textEdge .spec [(741,745)] twoTones 2 = false ∧
      breakIssue .spec [(741,745)] twoTones =
        some "input.furiwake-split-count: furiwake needs exactly one declared split between adjacent sublines" := by
  decide +kernel

end Jlreq.Wire
