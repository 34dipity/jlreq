-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.LineComposition
import Jlreq.Wire.Paragraph

/-!
# Construct nesting, break declarations and tab supply

The builder checks the supplied breaks before adding its terminal and tab opportunities.
Mandatory spans count line tabs on the original measurements, including breaks inside grouped text.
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

/-- A stop must be strictly before the line end, even when an earlier stop repeats. -/
def stopIssue (reader : SavedReader) (measure : Nat) (positions : List Nat) : Option String :=
  let ordered := sortedOffsets positions
  let inside := match reader with
    | .rust => stopsInterior measure ordered
    | .ocaml | .racket => ordered.all fun n => decide (n < measure)
    | _ => positions.all fun n => decide (n < measure)
  let unique := match reader with
    | .spec => decide positions.Nodup
    | _ => differentNeighbors ordered
  if !inside then some "input.tab-stop-outside-line: tab stops must be inside the line extent"
  else if !unique then some "input.duplicate-tab-stop: tab stop positions must be unique"
  else none

/-- Sorting preserves the interior test and places any equal positions together. -/
theorem stop_issue (reader : SavedReader) (measure : Nat) (positions : List Nat) :
    stopIssue reader measure positions = stopIssue .spec measure positions := by
  have perm : (sortedOffsets positions).Perm positions := List.mergeSort_perm _ _
  have inside : (sortedOffsets positions).all (fun n => decide (n < measure)) =
      positions.all (fun n => decide (n < measure)) := perm.all_eq
  have unique : differentNeighbors (sortedOffsets positions) = decide positions.Nodup := by
    apply Bool.eq_iff_iff.mpr
    rw [sorted_unique _ (ordered_offsets _),perm.nodup_iff,decide_eq_true_eq]
  cases reader <;> simp only [stopIssue,stop_bounds,inside,unique]

/-- The duplicate in the unsorted input cannot obscure the terminal stop. -/
private theorem stop_issue_witness :
    stopIssue .racket 16 [8,16,8] = stopIssue .spec 16 [8,16,8] :=
  stop_issue ..

/-- Only vertical tate-chu-yoko shares the stacked disposition of warichu and furiwake. -/
def stackedLane (reader : SavedReader) (vertical : Bool) (kind : Option String) : Bool :=
  match reader with
  | .rust | .ocaml | .haskell =>
    match kind with
    | some "tate-chu-yoko" => vertical
    | some "warichu" | some "furiwake" => true
    | _ => false
  | _ => (kind == some "warichu" || kind == some "furiwake") || (kind == some "tate-chu-yoko" && vertical)

/-- The construct branches and the writing-mode test select the same lanes. -/
theorem stacked_lane (reader : SavedReader) (vertical : Bool) (kind : Option String) :
    stackedLane reader vertical kind = stackedLane .spec vertical kind := by
  cases reader <;> simp only [stackedLane] <;> split <;> simp_all

/-- A horizontal instance still participates in the ordinary line. -/
private theorem stacked_lane_witness :
    stackedLane .haskell false (some "tate-chu-yoko") = stackedLane .spec false (some "tate-chu-yoko") :=
  stacked_lane ..

/-- Ranking measured boundaries preserves their byte order. -/
private theorem rank_order (edges : List Nat) (a b : Nat) (sorted : edges.Pairwise (· < ·))
    (ha : a ∈ edges) (hb : b ∈ edges) : edges.idxOf a ≤ edges.idxOf b ↔ a ≤ b := by
  have ma := List.idxOf_lt_length_iff.mpr ha
  have mb := List.idxOf_lt_length_iff.mpr hb
  have order := List.pairwise_iff_getElem.mp sorted
  have lt (h : edges.idxOf a < edges.idxOf b) : a < b := by
    simpa only [List.getElem_idxOf] using order _ _ ma mb h
  have gt (h : edges.idxOf b < edges.idxOf a) : b < a := by
    simpa only [List.getElem_idxOf] using order _ _ mb ma h
  have eq (h : edges.idxOf a = edges.idxOf b) : a = b := by
    have h' := List.getElem_idxOf ma
    simp only [h,List.getElem_idxOf] at h'
    exact h'.symm
  omega

/-- Each ordinal stores the maximum exclusive end among lanes starting there. -/
def tabLaneEnd (lanes : List (Nat × Nat)) (ordinal : Nat) : Nat :=
  LineComposition.laneReach 0 (lanes.map fun lane => if lane.1 = ordinal then lane.2 else 0)

/-- Rust reads the prefix of the start-indexed array up to and including the sign. -/
def inLanePrefix (lanes : List (Nat × Nat)) (ordinal : Nat) : Bool :=
  let ends := (List.range (ordinal + 1)).map (tabLaneEnd lanes)
  decide (ordinal < LineComposition.laneReach 0 ends)

/-- The two nested maximum scans are equivalent to testing membership in one half-open lane. -/
theorem in_lane_prefix (lanes : List (Nat × Nat)) (ordinal : Nat) :
    inLanePrefix lanes ordinal =
      lanes.any (fun lane => decide (lane.1 ≤ ordinal ∧ ordinal < lane.2)) := by
  apply Bool.eq_iff_iff.mpr
  have complement (p q : Prop) (h : ¬p ↔ ¬q) : p ↔ q := by grind
  apply complement
  simp only [inLanePrefix,decide_eq_true_eq,Nat.not_lt,LineComposition.exposed_sign,Nat.zero_le,true_and,
    List.all_eq_true,List.mem_map,forall_exists_index,and_imp,forall_apply_eq_imp_iff₂,tabLaneEnd,
    List.any_eq_true,not_exists,List.mem_range,Nat.lt_succ_iff]
  constructor
  · intro h lane pair
    have stop := h lane.1 pair.2.1 lane pair.1
    simp at stop
    omega
  · intro h n le lane mem
    by_cases start : lane.1 = n
    · simp only [start,ite_true]
      exact Nat.le_of_not_gt fun big => h lane ⟨mem,by omega,big⟩
    · simp [start]

/-- Several lanes can start together and the longer one still contains the sign. -/
private theorem in_lane_prefix_witness :
    inLanePrefix [(0,3),(0,1),(1,2)] 2 =
      [(0,3),(0,1),(1,2)].any (fun lane => decide (lane.1 ≤ 2 ∧ 2 < lane.2)) :=
  in_lane_prefix _ _

/-- The two predicates need only agree on rows in the actual list. -/
private theorem any_members {α : Type} {rows : List α} {left right : α → Bool}
    (same : ∀ row ∈ rows, left row = right row) : rows.any left = rows.any right := by
  apply Bool.eq_iff_iff.mpr
  rw [List.any_eq_true,List.any_eq_true]
  exact exists_congr fun entry => and_congr_right fun h => by rw [same entry h]

/-- Compare the ordinal scan, the start-only test, and whole-cluster containment. -/
def laneMask (reader : SavedReader) (spans : List (Nat × Nat)) (limit : Nat)
    (lanes : List (Nat × Nat)) (span : Nat × Nat) : Bool :=
  match reader with
  | .rust =>
    let rank := measuredOrdinal spans limit
    inLanePrefix (lanes.map fun lane => (rank lane.1,rank lane.2)) (rank span.1)
  | .haskell => lanes.any (fun lane => decide (lane.1 ≤ span.1 ∧ span.1 < lane.2))
  | _ => lanes.any (fun lane => fullyInside lane.1 lane.2 span)

/-- Aligned lanes cannot end inside the measured cluster that starts at the tested byte. -/
theorem lane_mask (reader : SavedReader) (boundaries : List Nat) (limit : Nat)
    (spans lanes : List (Nat × Nat)) (span : Nat × Nat)
    (covered : clusterCoverage boundaries limit 0 spans = true) (present : span ∈ spans)
    (aligned : ∀ lane ∈ lanes, lane.1 ∈ 0 :: spans.map Prod.snd ∧ lane.2 ∈ 0 :: spans.map Prod.snd) :
    laneMask reader spans limit lanes span = laneMask .spec spans limit lanes span := by
  let edges := 0 :: spans.map Prod.snd
  obtain ⟨order,sorted⟩ := cluster_edges _ _ _ _ covered
  have start : span.1 ∈ edges := by
    unfold edges
    rw [order]
    exact List.mem_append_left _ (List.mem_map_of_mem present)
  have test (lane : Nat × Nat) (member : lane ∈ lanes) :
      span.1 < lane.2 ↔ span.2 ≤ lane.2 := by
    have valid := (aligned lane member).2
    have split := separated_edge _ _ _ _ covered lane.2 (by simpa using valid) span present
    omega
  cases reader with
  | rust =>
    simp only [laneMask,in_lane_prefix,List.any_map]
    apply any_members
    intro lane mem
    obtain ⟨first,last⟩ := aligned lane mem
    have left := rank_order _ _ _ sorted first start
    have right := rank_order _ _ _ sorted last start
    have stop := test lane mem
    simp only [Function.comp_apply,measured_ordinal _ _ _ covered lane.1 first,
      measured_ordinal _ _ _ covered lane.2 last,measured_ordinal _ _ _ covered span.1 start,fullyInside]
    apply Bool.eq_iff_iff.mpr
    simp only [decide_eq_true_eq]
    omega
  | haskell =>
    simp only [laneMask]
    apply any_members
    intro lane mem
    simp only [fullyInside,test lane mem]
  | _ => rfl

/-- The second cluster is still inside a two-cluster lane. -/
private theorem lane_mask_witness :
    laneMask .rust [(0,2),(2,4)] 4 [(0,4)] (2,4) = laneMask .spec [(0,2),(2,4)] 4 [(0,4)] (2,4) :=
  lane_mask .rust [0,2,4] 4 _ _ _ (by decide) (by decide) (by simp)

/-- The entire decoded measurement must equal a single horizontal tab. -/
def tabCharacter (reader : SavedReader) (piece : List Char) : Bool :=
  match reader with
  | .racket => piece.length == 1 && piece.head? == some '\t'
  | _ => piece == ['\t']

/-- A cluster containing an additional character does not consume a stop. -/
theorem tab_character (reader : SavedReader) (piece : List Char) :
    tabCharacter reader piece = tabCharacter .spec piece := by
  cases reader <;> try rfl
  cases piece with
  | nil => rfl
  | cons c rest =>
    cases rest <;> simp [tabCharacter]

/-- A leading tab is insufficient. -/
private theorem tab_character_witness :
    tabCharacter .racket ['\t','a'] = tabCharacter .spec ['\t','a'] :=
  tab_character ..

/-- Reuse the caller's writing mode and the declared lane boundaries. -/
def tabLanes (reader : SavedReader) (value : JsonDatum) : List (Nat × Nat) :=
  let vertical := ruleString (noteField "writing_mode" value) == some "vertical-rl"
  ((constructItems value).filter fun item =>
    stackedLane reader vertical (ruleString (noteField "kind" item))).map noteInterval

/-- All four readers project the same measured tab outside stacked text. -/
def inputTab (reader : SavedReader) (value : JsonDatum) (span : Nat × Nat) : Bool :=
  let source := inputChars value
  let stacked := laneMask reader (inputSpans value) (String.ofList source).utf8ByteSize (tabLanes reader value) span
  tabCharacter reader (clusterPiece source span) && !stacked

/-- Both endpoints of every selected lane came through the construct checks. -/
theorem input_tab (reader : SavedReader) (keys : List (Nat × Nat)) (value : JsonDatum) (span : Nat × Nat)
    (ok : measuredSlices value = true) (checked : constructIssue .spec keys value = none)
    (member : span ∈ inputSpans value) :
    inputTab reader value span = inputTab .spec value span := by
  have lanes : tabLanes reader value = tabLanes .spec value := by simp only [tabLanes,stacked_lane reader]
  let edges := 0 :: (inputSpans value).map Prod.snd
  have physical (k : Nat) (h : textEdge .spec keys value k = true) : k ∈ edges :=
    List.contains_iff_mem.mp (Bool.and_eq_true_iff.mp h).1
  have aligned : ∀ lane ∈ tabLanes .spec value, lane.1 ∈ edges ∧ lane.2 ∈ edges := by
    intro lane kept
    obtain ⟨item,present,rfl⟩ := List.mem_map.mp kept
    have ends := aligned_items keys value checked item (List.mem_filter.mp present).1
    simp only [baseIssue] at ends
    split at ends
    · contradiction
    · rename_i valid
      simp at valid
      exact ⟨physical _ valid.1,physical _ valid.2⟩
  have same := lane_mask reader (haskellEdges (inputChars value)) _ _ _ span
    (input_spans _ ok).1 member aligned
  simp only [inputTab,lanes,same,tab_character reader]

/-- Two signs straddle a mandatory break inside a two-column furiwake. -/
private def groupedTabs : JsonDatum :=
  let piece (n : Int) := JsonDatum.object [("range".toList,.array [.number n,.number (n + 1)]),
    ("advance".toList,.number 8)]
  let block := JsonDatum.object [("kind".toList,.text "furiwake".toList),
    ("range".toList,.array [.number 1,.number 3]),("columns".toList,.number 2),("line_gap".toList,.number 0)]
  .object [("source".toList,.text ['\t','a','b','\t','c']),("frame".toList,.text "proportional".toList),
    ("size".toList,.object [("inline".toList,.number 8),("block".toList,.number 8)]),
    ("clusters".toList,.array [piece 0,piece 1,piece 2,piece 3,piece 4]),
    ("line_extent".toList,.number 32),("constructs".toList,.array [block]),
    ("breaks".toList,.array [.object [("kind".toList,.text "mandatory".toList),("offset".toList,.number 2)]]),
    ("tab_stops".toList,.array [.object [("position".toList,.number 16),("alignment".toList,.text "start".toList)]])]

/-- The sign immediately after the grouped text is on the parent line. -/
private theorem input_tab_witness :
    inputTab .rust groupedTabs (3,4) = inputTab .spec groupedTabs (3,4) :=
  input_tab .rust [] _ _ (by decide +kernel) (by decide +kernel) (by decide +kernel)

/-- Retain only mandatory offsets from the original declaration order. -/
def mandatoryPoints (value : JsonDatum) : List Nat :=
  ((inputItems value "breaks").filter fun item =>
    ruleString (noteField "kind" item) == some "mandatory").map (noteNumber "offset")

/-- The sorted sequence has no repeated points and every point ends a measured cluster. -/
def cutsFit (points : List Nat) (spans : List (Nat × Nat)) : Prop :=
  points.Pairwise (· < ·) ∧ points ⊆ spans.map Prod.snd

/-- Both the sorted and completed break sequences derive from the validated declarations. -/
theorem mandatory_points (keys : List (Nat × Nat)) (value : JsonDatum)
    (fields : offsetDomain value = true) (ok : offsetIssue .spec keys value = none) :
    cutsFit (sortedOffsets (mandatoryPoints value)) (inputSpans value) ∧
      (mandatoryPoints value).all (fun p => decide (p < (String.ofList (inputChars value)).utf8ByteSize)) = true := by
  let all := statedOffsets value
  have inside (p : Nat) (mem : p ∈ all) : p ≠ 0 ∧ p < (String.ofList (inputChars value)).utf8ByteSize := by
    obtain ⟨item,rest,rfl⟩ := List.mem_map.mp mem
    have checked := List.all_eq_true.mp fields item rest
    refine ⟨break_positive _ _ checked,?_⟩
    have h := (Bool.and_eq_true_iff.mp checked).2
    unfold noteNumber noteField at *
    cases eq : noteMember "offset" item with
    | none => rw [eq] at h; contradiction
    | some entry =>
      rw [eq] at h
      cases entry <;> try contradiction
      simp only [Option.getD_some,breakOffset,Bool.and_eq_true,decide_eq_true_eq] at h
      simp only [readOrdinal,ite_eq_left (Int.le_of_lt h.1.2.1),Option.getD_some]
      exact h.1.2.2
  have positive : all.filter (fun n => n != 0) = all :=
    List.filter_eq_self.mpr fun n h => bne_iff_ne.mpr (inside n h).1
  have sub : (mandatoryPoints value).Sublist all := List.filter_sublist.map _
  have perm : (sortedOffsets (mandatoryPoints value)).Perm (mandatoryPoints value) :=
    List.mergeSort_perm _ _
  refine ⟨?_,List.all_eq_true.mpr fun p h => decide_eq_true (inside p (sub.subset h)).2⟩
  simp only [offsetIssue,distinctOffsets,← show all = statedOffsets value from rfl,positive] at ok
  split at ok
  · contradiction
  · rename_i tested
    split at ok
    · contradiction
    · rename_i unique
      simp at unique tested
      have noDup := perm.nodup_iff.mpr (List.Nodup.sublist sub unique)
      refine ⟨((ordered_offsets _).and noDup).imp (fun h => Nat.lt_of_le_of_ne h.1 h.2),?_⟩
      intro p hp
      have member := sub.subset (perm.mem_iff.mp hp)
      have edge : p ∈ 0 :: (inputSpans value).map Prod.snd :=
        List.contains_iff_mem.mp (Bool.and_eq_true_iff.mp (tested p member)).1
      exact (List.mem_cons.mp edge).resolve_left (inside p member).1

/-- The internal mandatory edge survives the filter and the sort. -/
private theorem mandatory_points_witness :
    cutsFit (sortedOffsets (mandatoryPoints groupedTabs)) (inputSpans groupedTabs) ∧
    (mandatoryPoints groupedTabs).all (fun p => decide (p < (String.ofList (inputChars groupedTabs)).utf8ByteSize)) = true :=
  mandatory_points [] groupedTabs (by decide +kernel) (by decide +kernel)


/-- The ordered iterator advances only at the next stated offset. -/
def nextCut (endByte : Nat) (points : List Nat) : Bool × List Nat :=
  match points with
  | [] => (false,[])
  | p :: rest => if p == endByte then (true,rest) else (false,points)

/-- The head test removes a cut at the present edge and preserves membership at every later edge. -/
private theorem cut_progress (points : List Nat) (b : Nat) (tail : List (Nat × Nat))
    (ordered : (b :: tail.map Prod.snd).Pairwise (· < ·))
    (sorted : points.Pairwise (· < ·)) (sub : points ⊆ b :: tail.map Prod.snd) :
    (nextCut b points).1 = points.contains b ∧ cutsFit (nextCut b points).2 tail ∧
      ∀ x ∈ tail.map Prod.snd, (nextCut b points).2.contains x = points.contains x := by
  have after := (List.pairwise_cons.mp ordered).1
  cases points with
  | nil => simp [nextCut,cutsFit]
  | cons p rest =>
    obtain ⟨ahead,later⟩ := List.pairwise_cons.mp sorted
    have start := List.mem_cons.mp (sub (show p ∈ p :: rest by simp))
    have le : b ≤ p := by grind
    have tailSub : rest ⊆ tail.map Prod.snd := by
      intro x h
      have big := ahead _ h
      exact (List.mem_cons.mp (sub (List.mem_cons_of_mem _ h))).resolve_left (by omega)
    by_cases equal : p = b
    · subst p
      simp only [nextCut,beq_self_eq_true,ite_true,List.contains_cons,Bool.true_or,true_and]
      refine ⟨⟨later,tailSub⟩,?_⟩
      intro x h
      have := after _ h
      simp [show x ≠ b by omega]
    · have larger := start.resolve_left equal
      have absent : b ∉ rest := fun h => by have := ahead _ h; omega
      have missing : (p :: rest).contains b = false := by simp [Ne.symm equal,absent]
      simp only [nextCut,beq_iff_eq,equal,ite_false,missing,true_and,implies_true,
        and_true]
      exact ⟨List.pairwise_cons.mpr ⟨ahead,later⟩,List.cons_subset.mpr ⟨larger,tailSub⟩⟩

/-- Every line sign is counted before testing the break at its exclusive end. -/
def tabEvents (sign : Nat × Nat → Bool) (points : List Nat) (spans : List (Nat × Nat)) : List (Bool × Bool) :=
  spans.map fun span => (sign span,points.contains span.2)

/-- Passing a mandatory point advances the Rust iterator exactly once. -/
def iteratedTabs (sign : Nat × Nat → Bool) : List Nat → List (Nat × Nat) → List (Bool × Bool)
  | _, [] => []
  | points, span :: tail =>
    let hit := nextCut span.2 points
    (sign span,hit.1) :: iteratedTabs sign hit.2 tail

/-- Only exclusive ends in the measured sequence affect the event stream. -/
private theorem tab_events_at (sign : Nat × Nat → Bool) (left right : List Nat) (spans : List (Nat × Nat))
    (same : ∀ x ∈ spans.map Prod.snd, left.contains x = right.contains x) :
    tabEvents sign left spans = tabEvents sign right spans := by
  apply List.map_congr_left
  intro span mem
  rw [same _ (List.mem_map_of_mem mem)]

/-- The iterator never skips a cut or assigns it to another measurement. -/
theorem iterated_tabs (sign : Nat × Nat → Bool) (points : List Nat) (spans : List (Nat × Nat))
    (ordered : (spans.map Prod.snd).Pairwise (· < ·)) (valid : cutsFit points spans) :
    iteratedTabs sign points spans = tabEvents sign points spans := by
  induction spans generalizing points with
  | nil => rfl
  | cons span tail ih =>
    obtain ⟨hit,remaining,same⟩ := cut_progress _ span.2 tail ordered valid.1 valid.2
    have later := ih _ (List.pairwise_cons.mp ordered).2 remaining
    rw [iteratedTabs,hit,later,tab_events_at _ _ _ _ same]
    rfl

/-- A sign at the end of a span consumes a stop before the reset. -/
private theorem iterated_tabs_witness :
    iteratedTabs (fun _ => true) [1,2] [(0,1),(1,2)] = tabEvents (fun _ => true) [1,2] [(0,1),(1,2)] :=
  iterated_tabs _ _ _ (by decide) (by simp [cutsFit])

/-- Unpack the first nonempty measurement and its remaining coverage obligation. -/
private theorem first_piece {bounds : List Nat} {limit cursor a b : Nat} {tail : List (Nat × Nat)}
    (ok : clusterCoverage bounds limit cursor ((a,b) :: tail) = true) :
    a = cursor ∧ a < b ∧ b ≤ limit ∧ clusterCoverage bounds limit b tail = true := by
  rw [clusterCoverage] at ok
  split at ok
  · contradiction
  split at ok
  · contradiction
  split at ok
  · contradiction
  rename_i _ fit _
  simp at fit
  exact ⟨fit.1,by omega,fit.2,ok⟩

/-- A reset at the terminal edge cannot alter any subsequent consumption. -/
private theorem final_cut (sign : Nat × Nat → Bool) (points : List Nat) (capacity left : Nat)
    (bounds : List Nat) (limit cursor : Nat) (spans : List (Nat × Nat))
    (ok : clusterCoverage bounds limit cursor spans = true) :
    stopsLeft capacity left (tabEvents sign (points ++ [limit]) spans) =
      stopsLeft capacity left (tabEvents sign points spans) := by
  induction spans generalizing left cursor with
  | nil => rfl
  | cons span tail ih =>
    obtain ⟨a,b⟩ := span
    have rest := (first_piece ok).2.2.2
    cases tail with
    | nil => simp [tabEvents,stopsLeft]
    | cons piece later =>
      obtain ⟨c,d⟩ := piece
      obtain ⟨eq,lt,le,_⟩ := first_piece rest
      have cut : (points ++ [limit]).contains b = points.contains b := by
        simp [show b ≠ limit by omega]
      have step (n : Nat) := ih n b rest
      unfold tabEvents at step ⊢
      simp only [List.map_cons,stopsLeft,cut]
      split
      · rfl
      · exact step _

/-- The synthetic terminal cut replenishes no stop that a later measurement could use. -/
theorem terminal_supply (sign : Nat × Nat → Bool) (capacity : Nat) (points : List Nat)
    (bounds : List Nat) (limit : Nat) (spans : List (Nat × Nat))
    (ok : clusterCoverage bounds limit 0 spans = true) (valid : cutsFit points spans)
    (internal : ∀ p ∈ points, p < limit) :
    stopsLeft capacity capacity (iteratedTabs sign (points ++ [limit]) spans) =
      (signCounts 0 (tabEvents sign points spans)).all (fun n => decide (n ≤ capacity)) := by
  cases spans with
  | nil => rfl
  | cons head rest =>
    obtain ⟨a,b⟩ := head
    obtain ⟨eq,lt,_,_⟩ := first_piece ok
    obtain ⟨ends,sorted⟩ := cluster_edges _ _ _ _ ok
    have last : limit ∈ 0 :: (((a,b) :: rest).map Prod.snd) := by rw [ends]; simp
    have positive := (cluster_partition _ _ _ _ ok).2
    have bLimit := List.all_eq_true.mp positive (a,b) (by simp)
    simp only [decide_eq_true_eq] at bLimit
    have present := (List.mem_cons.mp last).resolve_left (by omega)
    have extended : cutsFit (points ++ [limit]) ((a,b) :: rest) := by
      refine ⟨List.pairwise_append.mpr ⟨valid.1,by simp,?_⟩,?_⟩
      · simpa using internal
      · intro n mem
        rcases List.mem_append.mp mem with h|h
        · exact valid.2 h
        · simpa [List.mem_singleton.mp h] using present
    rw [iterated_tabs _ _ _ (List.pairwise_cons.mp sorted).2 extended,
      final_cut _ _ _ _ _ _ _ _ ok]
    exact span_supply capacity 0 _ (Nat.zero_le _)

/-- One stop suffices when the first sign ends the first mandatory span. -/
private theorem terminal_supply_witness :
    stopsLeft 1 1 (iteratedTabs (fun _ => true) [1,2] [(0,1),(1,2)]) =
      (signCounts 0 (tabEvents (fun _ => true) [1] [(0,1),(1,2)])).all (fun n => decide (n ≤ 1)) :=
  terminal_supply _ 1 [1] [0,1,2] 2 _ (by decide) (by simp [cutsFit]) (by simp)

/-- Racket checks the preceding count at a cluster start before counting the new sign. -/
def startCounts (sign : Nat × Nat → Bool) (points : List Nat) (capacity : Nat) :
    Nat → List (Nat × Nat) → Bool
  | n, [] => decide (n ≤ capacity)
  | n, span :: rest =>
    let cut := points.contains span.1
    (!cut || decide (n ≤ capacity)) &&
      startCounts sign points capacity ((if cut then 0 else n) + (sign span).toNat) rest

/-- Carry the incoming count through the first start test, including a possible reset. -/
private theorem start_counts_from (sign : Nat × Nat → Bool) (points : List Nat) (capacity used : Nat)
    (bounds : List Nat) (limit cursor : Nat) (spans : List (Nat × Nat))
    (ok : clusterCoverage bounds limit cursor spans = true) :
    startCounts sign points capacity used spans =
      ((!points.contains cursor || decide (used ≤ capacity)) &&
        (signCounts (if points.contains cursor then 0 else used) (tabEvents sign points spans)).all
          (fun n => decide (n ≤ capacity))) := by
  cases spans with
  | nil =>
    cases points.contains cursor <;> simp [startCounts,signCounts,tabEvents]
  | cons span rest =>
    obtain ⟨a,b⟩ := span
    obtain ⟨rfl,_,_,tail⟩ := first_piece ok
    rw [startCounts,start_counts_from sign points capacity _ bounds limit b rest tail]
    simp only [tabEvents,List.map_cons,signCounts]
    cases points.contains b <;> simp

/-- The preceding exclusive end is precisely the next cluster start. -/
theorem start_counts (sign : Nat × Nat → Bool) (points : List Nat) (capacity : Nat)
    (bounds : List Nat) (limit : Nat) (spans : List (Nat × Nat))
    (ok : clusterCoverage bounds limit 0 spans = true) :
    startCounts sign points capacity 0 spans =
      (signCounts 0 (tabEvents sign (sortedOffsets points) spans)).all (fun n => decide (n ≤ capacity)) := by
  have perm : (sortedOffsets points).Perm points := List.mergeSort_perm _ _
  rw [start_counts_from _ _ _ _ _ _ _ _ ok,tab_events_at sign _ points spans (fun _ _ => perm.contains_eq)]
  simp

/-- The reset between non-tab clusters matters even when they share one furiwake. -/
private theorem start_counts_witness :
    startCounts (inputTab .spec groupedTabs) [2] 1 0 (inputSpans groupedTabs) =
      (signCounts 0 (tabEvents (inputTab .spec groupedTabs) (sortedOffsets [2]) (inputSpans groupedTabs))).all
        (fun n => decide (n ≤ 1)) :=
  start_counts _ _ _ (haskellEdges (inputChars groupedTabs)) _ _ (input_spans groupedTabs (by decide +kernel)).1

/-- OCaml drops all offsets reached at this cluster, then fails as soon as a sign exceeds the supply. -/
def reachedSupply (sign : Nat × Nat → Bool) (capacity : Nat) :
    Nat → List Nat → List (Nat × Nat) → Bool
  | _, _, [] => true
  | used, points, span :: rest =>
    let left := points.dropWhile fun p => decide (p ≤ span.1)
    let count := if points.head?.any (fun p => decide (p ≤ span.1)) then 0 else used
    if sign span then
      if count + 1 > capacity then false else reachedSupply sign capacity (count + 1) left rest
    else reachedSupply sign capacity count left rest

/-- A count above capacity stays invalid until the span closes. -/
private theorem count_overflow (capacity used : Nat) (events : List (Bool × Bool)) (big : capacity < used) :
    (signCounts used events).all (fun n => decide (n ≤ capacity)) = false := by
  induction events generalizing used with
  | nil => simp [signCounts,Nat.not_le.mpr big]
  | cons pair tail ih =>
    obtain ⟨s,c⟩ := pair
    have larger : capacity < used + s.toNat := by omega
    cases c <;> simp [signCounts,ih _ larger,Nat.not_le.mpr larger]

/-- Distinct ordered cuts leave at most one point to consume at the current start. -/
private theorem reached_once (cursor : Nat) (points : List Nat)
    (ahead : ∀ x ∈ points, cursor ≤ x) (ordered : points.Pairwise (· < ·)) :
    (points.head?.any (fun p => decide (p ≤ cursor)),points.dropWhile fun p => decide (p ≤ cursor)) =
      nextCut cursor points := by
  cases points with
  | nil => rfl
  | cons p rest =>
    have le := ahead p (by simp)
    by_cases same : p = cursor
    · subst p
      have left : rest.dropWhile (fun p => decide (p ≤ cursor)) = rest := by
        cases rest with
        | nil => rfl
        | cons q more =>
          have gt := (List.pairwise_cons.mp ordered).1 q (by simp)
          simp [Nat.not_le.mpr gt]
      simp only [List.head?_cons,Option.any_some,decide_eq_true (Nat.le_refl _),List.dropWhile_cons,
        ite_true,left,nextCut,beq_self_eq_true]
    · have gt : cursor < p := by omega
      simp [nextCut,same,Nat.not_le.mpr gt]

/-- The eager scan and the deferred scan agree when the preceding count still fits. -/
private theorem reached_from (sign : Nat × Nat → Bool) (capacity used : Nat) (points : List Nat)
    (bounds : List Nat) (limit cursor : Nat) (spans : List (Nat × Nat))
    (ok : clusterCoverage bounds limit cursor spans = true) (fits : used ≤ capacity)
    (ordered : points.Pairwise (· < ·)) (sub : points ⊆ cursor :: spans.map Prod.snd) :
    reachedSupply sign capacity used points spans = startCounts sign points capacity used spans := by
  induction spans generalizing points used cursor with
  | nil => simp [reachedSupply,startCounts,fits]
  | cons span tail ih =>
    obtain ⟨a,b⟩ := span
    obtain ⟨rfl,_,_,rest⟩ := first_piece ok
    have order := (cluster_edges _ _ _ _ ok).2
    have ahead (x : Nat) (mem : x ∈ points) : a ≤ x := by
      rcases List.mem_cons.mp (sub mem) with h|h
      · exact Nat.le_of_eq h.symm
      · exact Nat.le_of_lt ((List.pairwise_cons.mp order).1 x h)
    obtain ⟨hit,valid,same⟩ := cut_progress _ a ((a,b) :: tail) order ordered sub
    have reach := reached_once _ _ ahead ordered
    have first := (congrArg Prod.fst reach).trans hit
    have left := congrArg Prod.snd reach
    dsimp only at first left
    let remaining := (nextCut a points).2
    have next (n : Nat) : (if n > capacity then false else reachedSupply sign capacity n remaining tail) =
        startCounts sign points capacity n tail := by
      split
      · rename_i big
        rw [start_counts_from _ _ _ _ _ _ _ _ rest]
        cases points.contains b <;> simp [Nat.not_le.mpr big,count_overflow _ _ _ big]
      · rename_i room
        rw [ih n remaining b rest (Nat.le_of_not_gt room) valid.1 valid.2,
          start_counts_from sign remaining capacity n bounds limit b _ rest,
          start_counts_from sign points capacity n bounds limit b _ rest]
        have endHit : remaining.contains b = points.contains b := same b (by simp)
        rw [endHit,tab_events_at sign remaining points tail (fun x h => same x (List.mem_cons_of_mem _ h))]
    have bound : (if points.contains a then 0 else used) ≤ capacity := by split <;> omega
    simp only [reachedSupply,startCounts,first,left,decide_eq_true fits,Bool.or_true,Bool.true_and]
    cases sign (a,b) with
    | false =>
      have equal := next (if points.contains a then 0 else used)
      rw [ite_eq_right (Nat.not_lt.mpr bound)] at equal
      exact equal
    | true => exact next _

/-- Eager failure on the first excess sign gives the same decision as the last count on that line. -/
theorem reached_supply (sign : Nat × Nat → Bool) (capacity : Nat) (points : List Nat)
    (bounds : List Nat) (limit : Nat) (spans : List (Nat × Nat))
    (ok : clusterCoverage bounds limit 0 spans = true) (valid : cutsFit points spans)
    (internal : ∀ p ∈ points, p < limit) :
    reachedSupply sign capacity 0 (points ++ [limit]) spans =
      (signCounts 0 (tabEvents sign points spans)).all (fun n => decide (n ≤ capacity)) := by
  have sub : points ++ [limit] ⊆ 0 :: spans.map Prod.snd := by
    intro n mem
    rcases List.mem_append.mp mem with h|h
    · exact List.mem_cons_of_mem _ (valid.2 h)
    · rw [(cluster_edges _ _ _ _ ok).1,List.mem_singleton.mp h]
      simp
  have ordered : (points ++ [limit]).Pairwise (· < ·) :=
    List.pairwise_append.mpr ⟨valid.1,by simp,by simpa using internal⟩
  rw [reached_from _ _ _ _ _ _ _ _ ok (Nat.zero_le _) ordered sub,
    start_counts_from _ _ _ _ _ _ _ _ ok]
  simp only [Nat.zero_le,decide_true,Bool.or_true,Bool.true_and,ite_self]
  have count (events : List (Bool × Bool)) := span_supply capacity 0 events (Nat.zero_le _)
  rw [← count,← count,final_cut _ _ _ _ _ _ _ _ ok]

/-- The extra sign on the last span gives a negative answer. -/
private theorem reached_supply_witness :
    reachedSupply (fun _ => true) 1 0 [2] [(0,1),(1,2)] =
      (signCounts 0 (tabEvents (fun _ => true) [] [(0,1),(1,2)])).all (fun n => decide (n ≤ 1)) :=
  reached_supply _ 1 [] [0,1,2] 2 _ (by decide) (by simp [cutsFit]) (by simp)

/-- The Haskell comprehension keeps the starting bytes of the selected measurements. -/
def signStarts (sign : Nat × Nat → Bool) (spans : List (Nat × Nat)) : List Nat :=
  (spans.filter sign).map Prod.fst

/-- Assign a sign at a mandatory offset to the interval that begins there. -/
def signsWithin (starts : List Nat) (interval : Nat × Nat) : Nat :=
  (starts.filter (fun x => decide (interval.1 ≤ x ∧ x < interval.2))).length

/-- Include the last interval even when the source has no tab signs. -/
def intervalCounts (cursor limit : Nat) (points starts : List Nat) : List Nat :=
  ((cursor :: points).zip (points ++ [limit])).map (signsWithin starts)

/-- A selected measurement prepends exactly its start byte. -/
private theorem sign_head (sign : Nat × Nat → Bool) (a b : Nat) (tail : List (Nat × Nat)) :
    signStarts sign ((a,b) :: tail) =
      if sign (a,b) then a :: signStarts sign tail else signStarts sign tail := by
  cases h : sign (a,b) <;> simp [signStarts,h]

/-- Removing the first cluster advances the lower bound by its full measured width. -/
private theorem sign_window (sign : Nat × Nat → Bool) (a b c : Nat) (tail : List (Nat × Nat))
    (lt : a < b) (le : b ≤ c) (ahead : ∀ x ∈ signStarts sign tail, b ≤ x) :
    signsWithin (signStarts sign ((a,b) :: tail)) (a,c) =
      (sign (a,b)).toNat + signsWithin (signStarts sign tail) (b,c) := by
  have restrict : signsWithin (signStarts sign tail) (a,c) = signsWithin (signStarts sign tail) (b,c) := by
    unfold signsWithin
    congr 1
    apply List.filter_congr
    intro x h
    have := ahead x h
    simp [this,show a ≤ x by omega]
  rw [sign_head,← restrict]
  cases sign (a,b) <;> simp [signsWithin,show a < c by omega,Nat.add_comm]

/-- The current cluster cannot contribute to any later interval. -/
private theorem sign_future (sign : Nat × Nat → Bool) (a b c limit : Nat) (tail : List (Nat × Nat))
    (points : List Nat) (lt : a < c) (later : ∀ x ∈ points, c < x) :
    intervalCounts c limit points (signStarts sign ((a,b) :: tail)) =
      intervalCounts c limit points (signStarts sign tail) := by
  unfold intervalCounts
  apply List.map_congr_left
  rintro ⟨x,y⟩ h
  have after : a < x := by
    rcases List.mem_cons.mp (List.of_mem_zip h).1 with eq|present
    · omega
    · exact Nat.lt_trans lt (later _ present)
  rw [sign_head]
  cases sign (a,b) <;> simp [signsWithin,Nat.not_le.mpr after]

/-- The first declared point ends one span and begins the next. -/
private theorem intervals_step (a b limit : Nat) (ps xs : List Nat) :
    intervalCounts a limit (b :: ps) xs = signsWithin xs (a,b) :: intervalCounts b limit ps xs := by
  simp [intervalCounts]

/-- The single interval extends to the source end in the absence of cuts. -/
private theorem intervals_empty (a limit : Nat) (xs : List Nat) :
    intervalCounts a limit [] xs = [signsWithin xs (a,limit)] := by
  simp [intervalCounts]

/-- Adding zero to the first count preserves the list, including an empty list. -/
private theorem unchanged_head (xs : List Nat) : xs.modifyHead (fun x => x) = xs :=
  congrFun List.modifyHead_id xs

/-- The accumulated count contributes only to the interval in progress. -/
private theorem interval_progress (sign : Nat × Nat → Bool) (used cursor limit : Nat) (points : List Nat)
    (bounds : List Nat) (spans : List (Nat × Nat)) (ok : clusterCoverage bounds limit cursor spans = true)
    (valid : cutsFit points spans) :
    (intervalCounts cursor limit points (signStarts sign spans)).modifyHead (used + ·) =
      signCounts used (tabEvents sign points spans) := by
  induction spans generalizing points cursor used with
  | nil =>
    have empty : points = [] := List.eq_nil_of_subset_nil valid.2
    simp [empty,intervals_empty,signStarts,signsWithin,tabEvents,signCounts]
  | cons span tail ih =>
    obtain ⟨a,b⟩ := span
    obtain ⟨rfl,lt,last,rest⟩ := first_piece ok
    have ahead (x : Nat) (h : x ∈ signStarts sign tail) : b ≤ x := by
      obtain ⟨entry,selected,rfl⟩ := List.mem_map.mp h
      have le := List.all_eq_true.mp (cluster_partition _ _ _ _ rest).2 entry (List.mem_filter.mp selected).1
      exact (of_decide_eq_true le).1
    have ordered := (List.pairwise_cons.mp (cluster_edges _ _ _ _ ok).2).2
    obtain ⟨hit,remaining,same⟩ := cut_progress _ b tail ordered valid.1 valid.2
    have later (n : Nat) := ih n b _ rest remaining
    rw [tab_events_at _ _ _ _ same] at later
    change _ = signCounts used ((sign (a,b),points.contains b) :: tabEvents sign points tail)
    rw [signCounts,← hit]
    cases points with
    | nil =>
      have next := later (used + (sign (a,b)).toNat)
      simp only [nextCut,intervals_empty,ite_false,Bool.false_eq_true,List.modifyHead_cons,
        sign_window sign a b limit tail lt last ahead,Nat.add_assoc] at next ⊢
      exact next
    | cons p ps =>
      have position := (List.cons_subset.mp valid.2).1
      have le : b ≤ p := by
        rcases List.mem_cons.mp position with eq|h
        · omega
        · exact Nat.le_of_lt ((List.pairwise_cons.mp ordered).1 _ h)
      have remainingSigns := sign_future sign a b p limit tail ps (by omega) (List.pairwise_cons.mp valid.1).1
      rw [intervals_step,List.modifyHead_cons,sign_window sign a b p tail lt le ahead,remainingSigns]
      by_cases sameEdge : p = b
      · subst p
        have next := later 0
        have zero : signsWithin (signStarts sign tail) (b,b) = 0 := by
          simp [signsWithin, List.filter_eq_nil_iff]
        simp only [nextCut,beq_self_eq_true,ite_true,Nat.zero_add,unchanged_head,zero,Nat.add_zero] at next ⊢
        rw [← next]
      · have next := later (used + (sign (a,b)).toNat)
        simp only [nextCut,beq_iff_eq,sameEdge,ite_false,Bool.false_eq_true] at next ⊢
        rw [← next,intervals_step,List.modifyHead_cons,Nat.add_assoc]

/-- Counting tab positions in adjacent half-open intervals gives exactly the sequence of line totals. -/
theorem interval_counts (sign : Nat × Nat → Bool) (limit : Nat) (points bounds : List Nat)
    (spans : List (Nat × Nat)) (ok : clusterCoverage bounds limit 0 spans = true) (valid : cutsFit points spans) :
    intervalCounts 0 limit points (signStarts sign spans) = signCounts 0 (tabEvents sign points spans) := by
  simpa only [Nat.zero_add,unchanged_head] using interval_progress sign 0 0 limit points bounds spans ok valid

/-- The adjacent signs belong to different intervals. -/
private theorem interval_counts_witness :
    intervalCounts 0 2 [1] (signStarts (fun _ => true) [(0,1),(1,2)]) =
      signCounts 0 (tabEvents (fun _ => true) [1] [(0,1),(1,2)]) :=
  interval_counts _ 2 [1] [0,1,2] _ (by decide) (by simp [cutsFit])

/-- The four independent supply algorithms applied to a single sequence of measured clusters. -/
def tabSupply (reader : SavedReader) (sign : Nat × Nat → Bool) (capacity limit : Nat)
    (declared : List Nat) (spans : List (Nat × Nat)) : Bool :=
  let cuts := sortedOffsets declared
  let completed := cuts ++ [limit]
  let fits := fun n => decide (n ≤ capacity)
  match reader with
  | .spec => (signCounts 0 (tabEvents sign cuts spans)).all fits
  | .rust => stopsLeft capacity capacity (iteratedTabs sign completed spans)
  | .haskell => (intervalCounts 0 limit cuts (signStarts sign spans)).all fits
  | .ocaml => reachedSupply sign capacity 0 completed spans
  | .racket => startCounts sign declared capacity 0 spans

/-- The four scans reuse the same number of stops at each mandatory break. -/
theorem tab_supply (reader : SavedReader) (sign : Nat × Nat → Bool) (capacity limit : Nat)
    (declared bounds : List Nat) (spans : List (Nat × Nat))
    (ok : clusterCoverage bounds limit 0 spans = true) (valid : cutsFit (sortedOffsets declared) spans)
    (internal : ∀ p ∈ declared, p < limit) :
    tabSupply reader sign capacity limit declared spans = tabSupply .spec sign capacity limit declared spans := by
  have perm : (sortedOffsets declared).Perm declared := List.mergeSort_perm _ _
  have inside (p : Nat) (h : p ∈ sortedOffsets declared) : p < limit := internal p (perm.mem_iff.mp h)
  cases reader with
  | spec => rfl
  | rust => exact terminal_supply _ _ _ _ _ _ ok valid inside
  | haskell => simp only [tabSupply,interval_counts sign limit _ _ spans ok valid]
  | ocaml => exact reached_supply _ _ _ _ _ _ ok valid inside
  | racket => exact start_counts _ _ _ _ _ _ ok

/-- The declarations may be out of order. -/
private theorem tab_supply_witness :
    tabSupply .ocaml (fun _ => true) 1 3 [2,1] [(0,1),(1,2),(2,3)] =
      tabSupply .spec (fun _ => true) 1 3 [2,1] [(0,1),(1,2),(2,3)] :=
  tab_supply _ _ _ _ _ [0,1,2,3] _ (by decide) (by simp [cutsFit,sortedOffsets,List.mergeSort]) (by simp)

/-- Position validation precedes the first mandatory interval with insufficient stops. -/
def tabIssue (reader : SavedReader) (value : JsonDatum) : Option String :=
  let positions := (inputItems value "tab_stops").map (noteNumber "position")
  let limit := (String.ofList (inputChars value)).utf8ByteSize
  (stopIssue reader (noteNumber "line_extent" value) positions).orElse fun _ =>
    if tabSupply reader (inputTab reader value) positions.length limit (mandatoryPoints value) (inputSpans value) then
      none
    else some "input.insufficient-tab-stops: each tab character needs a declared stop on its mandatory-delimited line"

/-- The masks and the mandatory counts agree on every span examined by the builder. -/
theorem tab_issue (reader : SavedReader) (keys : List (Nat × Nat)) (value : JsonDatum)
    (ok : measuredSlices value = true) (fields : offsetDomain value = true)
    (shapes : constructIssue .spec keys value = none) (breaks : offsetIssue .spec keys value = none) :
    tabIssue reader value = tabIssue .spec value := by
  obtain ⟨valid,internal⟩ := mandatory_points keys value fields breaks
  have supply := tab_supply reader (inputTab reader value)
    (((inputItems value "tab_stops").map (noteNumber "position")).length) _
    _ (haskellEdges (inputChars value)) _ (input_spans value ok).1 valid
    (fun p h => of_decide_eq_true (List.all_eq_true.mp internal p h))
  have events (cuts : List Nat) :
      tabEvents (inputTab reader value) cuts (inputSpans value) =
      tabEvents (inputTab .spec value) cuts (inputSpans value) := by
    apply List.map_congr_left
    intro span mem
    rw [input_tab reader keys _ _ ok shapes mem]
  simp only [tabIssue,stop_issue reader,supply]
  simp only [tabSupply,events]
  rfl

/-- A mandatory break inside furiwake separates the two signs despite the grouped layout item. -/
private theorem tab_issue_witness :
    tabIssue .racket groupedTabs = tabIssue .spec groupedTabs :=
  tab_issue .racket [] _ (by decide +kernel) (by decide +kernel) (by decide +kernel) (by decide +kernel)

/-- Reject malformed measurements, declarations and stops in builder order. -/
def builderIssue (reader : SavedReader) (keys : List (Nat × Nat)) (value : JsonDatum) : Option String :=
  (breakIssue reader keys value).orElse fun _ => tabIssue reader value

/-- Tab constraints are reached only after every construct and break check. -/
theorem builder_issue (reader : SavedReader) (keys : List (Nat × Nat)) (document : Bool) (value : JsonDatum)
    (valid : constructDomain document value = true) (offsets : offsetDomain value = true) :
    builderIssue reader keys value = builderIssue .spec keys value := by
  simp only [builderIssue,break_issue reader keys document value valid offsets]
  cases prior : breakIssue .spec keys value with
  | some => rfl
  | none =>
    simp only [breakIssue] at prior
    cases shapes : constructIssue .spec keys value with
    | some => rw [shapes] at prior; contradiction
    | none =>
      rw [shapes] at prior
      simp only [Option.orElse_none] at prior
      split at prior
      · contradiction
      · cases declared : offsetIssue .spec keys value with
        | some => rw [declared] at prior; contradiction
        | none => exact tab_issue reader _ _ (Bool.and_eq_true_iff.mp valid).1 offsets shapes declared

/-- Both signs have one stop available on their own mandatory span. -/
private theorem builder_issue_witness :
    builderIssue .haskell [] groupedTabs = builderIssue .spec [] groupedTabs :=
  builder_issue .haskell _ false _ (by decide +kernel) (by decide +kernel)

/-- The declared break creates two nonempty spans and neither needs a second stop. -/
private theorem grouped_tab_counts :
    mandatoryPoints groupedTabs = [2] ∧
    signCounts 0 (tabEvents (inputTab .spec groupedTabs) [2] (inputSpans groupedTabs)) = [1,1] ∧
    builderIssue .spec [] groupedTabs = none := by
  decide +kernel

/-- A terminal stop takes precedence over a duplicate and scalar equality excludes a multi-character sign. -/
private theorem tab_boundary_examples :
    stopIssue .spec 16 [8,16,8] = some "input.tab-stop-outside-line: tab stops must be inside the line extent" ∧
    stackedLane .spec false (some "tate-chu-yoko") = false ∧ stackedLane .spec true (some "tate-chu-yoko") = true ∧
    inLanePrefix [(0,3),(0,1),(1,2)] 2 = true ∧ inLanePrefix [(0,3),(0,1),(1,2)] 3 = false ∧
    tabCharacter .spec ['\t','a'] = false := by
  decide

/-- A valid standalone paragraph can reach the first in-band layout refusal. -/
def checkedBuilder (reader : SavedReader) (keys : List (Nat × Nat)) (next : StyledContent) : StyledContent :=
  fun settings line id request =>
    match request with
    | .document .. => next settings line id request
    | .paragraph value =>
      match builderIssue reader keys value with
      | some reason => .inl reason
      | none => next settings line id request

/-- Extend the standalone prefix through the mandatory tab counts. -/
def builderRun (reader : SavedReader) (keys : List (Nat × Nat)) (next : StyledContent) :
    List (List UInt8) → Transcript :=
  assignedRun reader (checkedBuilder reader keys next)

/-- Arbitrary chunking preserves the first error and the prefix through paragraph validation. -/
theorem builder_run (reader : SavedReader) (keys : List (Nat × Nat)) (next : StyledContent)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    builderRun reader keys next chunks = builderRun .spec keys next parts := by
  apply assigned_domain reader _ _ _ chunks parts bytes
  intro n id request ok
  cases request with
  | document => rfl
  | paragraph value =>
    obtain ⟨source,_,fields⟩ := ok
    simp only [checkedBuilder,builder_issue reader keys false value (construct_domain _ _ _ _ fields)
      (offset_domain _ _ _ _ fields)]

/-- One stop serves both tabs in separate mandatory spans. -/
private def tabReset : List UInt8 :=
  "{\"protocol\":\"jlreq.conformance/1\",\"id\":\"p\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"request\":{\"source\":\"\\tab\\tc\",\"frame\":\"proportional\",\"size\":{\"inline\":8,\"block\":8},\"clusters\":[{\"range\":[0,1],\"advance\":8},{\"range\":[1,2],\"advance\":8},{\"range\":[2,3],\"advance\":8},{\"range\":[3,4],\"advance\":8},{\"range\":[4,5],\"advance\":8}],\"constructs\":[{\"kind\":\"furiwake\",\"range\":[1,3],\"columns\":2,\"line_gap\":0}],\"tab_stops\":[{\"position\":16,\"alignment\":\"start\"}],\"breaks\":[{\"kind\":\"mandatory\",\"offset\":2}],\"line_extent\":32,\"writing_mode\":\"horizontal-tb\"}}\n".toUTF8.data.toList

/-- The successful tab reset reaches the layout continuation. -/
private theorem builder_run_witness :
    builderRun .haskell [] (fun _ => blockMarker) [tabReset,[]] =
      builderRun .spec [] (fun _ => blockMarker) [tabReset] :=
  builder_run .haskell _ _ _ _ (by simp)

/-- All six pairs agree through the last paragraph input constraint. -/
theorem builder_pairs (keys : List (Nat × Nat)) (next : StyledContent) (r h o k : List (List UInt8))
    (hsBytes : r.flatten = h.flatten) (mlBytes : r.flatten = o.flatten) (rkBytes : r.flatten = k.flatten) :
    sixTranscripts (builderRun .rust keys next r) (builderRun .haskell keys next h)
      (builderRun .ocaml keys next o) (builderRun .racket keys next k) := by
  rw [builder_run .rust _ _ r r rfl,builder_run .haskell _ _ h r hsBytes.symm,
    builder_run .ocaml _ _ o r mlBytes.symm,builder_run .racket _ _ k r rkBytes.symm]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- Empty chunks around the two-span input preserve the result. -/
private theorem builder_pairs_witness :
    sixTranscripts (builderRun .rust [] (fun _ => blockMarker) [tabReset])
      (builderRun .haskell [] (fun _ => blockMarker) [[],tabReset])
      (builderRun .ocaml [] (fun _ => blockMarker) [tabReset,[]])
      (builderRun .racket [] (fun _ => blockMarker) [[],tabReset,[]]) :=
  builder_pairs [] (fun _ => blockMarker) [tabReset] [[],tabReset] [tabReset,[]] [[],tabReset,[]]
    (by simp) (by simp) (by simp)

end Jlreq.Wire
