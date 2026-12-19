-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Wire.TableFailure

/-!
# Line positions in the page graph

Rust and OCaml use indices into arrays of possible breaks.
Racket counts measured items, while Haskell works in bytes.
Each reachable position maps to one byte boundary in its own paragraph.
-/

namespace Jlreq.Wire

/-- A paragraph supplies validated opportunities, extra tab breaks and measured item spans.
The validated opportunities already include the terminal byte. -/
structure AddressInput where
  /-- Byte length of the paragraph. -/
  stop : Nat
  /-- Distinct declared offsets and the terminal byte. -/
  written : List Nat
  /-- Eligible tabs without a declared break. -/
  tabs : List Nat
  /-- Positions strictly inside a furiwake. -/
  inside : Nat → Bool
  /-- Byte boundaries of the source. -/
  boundaries : List Nat
  /-- A measured item may span more than one cluster. -/
  items : List (Nat × Nat)

/-- The prepared Rust array begins with an explicit origin. -/
def candidateBytes (stated : List Nat) (inside : Nat → Bool) : List Nat :=
  0 :: (stated.filter fun offset => !inside offset)

/-- OCaml sorts the visible offsets after it adds the unstated tabs. -/
def ocamlBytes (input : AddressInput) : List Nat :=
  0 :: sortedOffsets ((input.written.filter fun offset => !input.inside offset) ++ input.tabs)

/-- The initial and terminal entries coincide for empty text.
The page loop immediately advances to the next paragraph in that case. -/
def reachableBytes (stop : Nat) (candidates : List Nat) : List Nat :=
  if stop = 0 then [0] else candidates

/-- The terminal item index denotes the end of the source. -/
def itemBytes (items : List (Nat × Nat)) (stop : Nat) : List Nat :=
  (items.map Prod.fst) ++ [stop]

/-- Indexing by a byte is the identity on every position in the source. -/
def addressBytes (reader : SavedReader) (input : AddressInput) : List Nat :=
  match reader with
  | .rust => reachableBytes input.stop (candidateBytes (sortedOffsets (input.written ++ input.tabs)) input.inside)
  | .ocaml => reachableBytes input.stop (ocamlBytes input)
  | .racket => itemBytes input.items input.stop
  | .haskell | .spec => List.range (input.stop + 1)

/-- Generated tabs avoid hidden boundaries.
Every remaining candidate falls on an item boundary. -/
def addressInputValid (input : AddressInput) : Prop :=
  let all := input.written ++ input.tabs
  all.Nodup ∧ input.stop ∈ input.written ∧ input.inside input.stop = false ∧
    (∀ offset ∈ input.tabs, input.inside offset = false) ∧
    (∀ offset ∈ all, offset = 0 → input.stop = 0) ∧
    (∀ offset ∈ all, input.inside offset = false → offset ∈ 0 :: input.items.map Prod.snd) ∧
    clusterCoverage input.boundaries input.stop 0 input.items = true

/-- An item between a declared break and an extra tab separates all three index systems. -/
def addressExample : AddressInput :=
  ⟨12,[3,6,12],[9],fun k => k == 3,[0,3,6,8,9,12],[(0,6),(6,8),(8,9),(9,12)]⟩

/-- Every visible candidate in the example is an item boundary. -/
private theorem address_valid : addressInputValid addressExample := by
  simp [addressInputValid,addressExample]
  <;> decide

/-- Sorting numeric offsets puts earlier bytes first. -/
private theorem offset_sort (xs : List Nat) : (sortedOffsets xs).Pairwise (· ≤ ·) := by
  have trans : ∀ a b c : Nat, decide (a ≤ b) = true → decide (b ≤ c) = true → decide (a ≤ c) = true := by
    simp only [decide_eq_true_eq]
    intros
    omega
  have total : ∀ a b : Nat, (decide (a ≤ b) || decide (b ≤ a)) = true := by
    simp only [Bool.or_eq_true,decide_eq_true_eq]
    intros
    omega
  simpa only [sortedOffsets,decide_eq_true_eq] using List.pairwise_mergeSort trans total xs

/-- Inserting visible tabs before sorting or filtering the complete sorted array gives the same indices. -/
theorem candidate_bytes (input : AddressInput) (valid : addressInputValid input) :
    candidateBytes (sortedOffsets (input.written ++ input.tabs)) input.inside = ocamlBytes input := by
  let visible := fun offset => !input.inside offset
  have allTabs : input.tabs.filter visible = input.tabs :=
    List.filter_eq_self.mpr fun offset present => by simp [visible,valid.2.2.2.1 offset present]
  have perm : ((sortedOffsets (input.written ++ input.tabs)).filter visible).Perm
      ((input.written.filter visible) ++ input.tabs) := by
    have kept := (List.mergeSort_perm (input.written ++ input.tabs) (fun a b => decide (a ≤ b))).filter visible
    rw [List.filter_append,allTabs] at kept
    exact kept
  exact congrArg (List.cons 0) (List.Perm.eq_of_pairwise (fun _ _ _ _ => Nat.le_antisymm)
    ((offset_sort _).filter visible) (offset_sort _) (perm.trans (List.mergeSort_perm _ _).symm))

/-- Filtering drops three, while the tab at nine remains before the terminal entry. -/
private theorem candidate_bytes_witness :
    candidateBytes (sortedOffsets (addressExample.written ++ addressExample.tabs)) addressExample.inside =
      ocamlBytes addressExample :=
  candidate_bytes addressExample address_valid

/-- Both candidate arrays give the same reachable positions, even when the terminal byte is zero. -/
theorem reachable_bytes (input : AddressInput) (valid : addressInputValid input) :
    addressBytes .rust input = addressBytes .ocaml input := by
  simp only [addressBytes,candidate_bytes input valid]

/-- The empty paragraph has only its initial position. -/
private theorem reachable_bytes_witness :
    addressBytes .rust ⟨0,[0],[],fun _ => false,[0],[]⟩ =
      addressBytes .ocaml ⟨0,[0],[],fun _ => false,[0],[]⟩ := by
  apply reachable_bytes
  simp [addressInputValid,clusterCoverage]

/-- Each table begins at zero and gives a strictly increasing embedding into the source. -/
def orderedBytes (points : List Nat) : Prop :=
  points[0]? = some 0 ∧ points.Pairwise (· < ·)

/-- Every implementation orders all reachable starts strictly by byte position. -/
theorem address_bytes (reader : SavedReader) (input : AddressInput) (valid : addressInputValid input) :
    orderedBytes (addressBytes reader input) := by
  have rust : orderedBytes (addressBytes .rust input) := by
    by_cases empty : input.stop = 0
    · simp [orderedBytes,addressBytes,reachableBytes,empty]
    let all := input.written ++ input.tabs
    have unique : (sortedOffsets all).Nodup := (List.mergeSort_perm _ _).nodup_iff.mpr valid.1
    have strict : (sortedOffsets all).Pairwise (· < ·) :=
      ((offset_sort all).and unique).imp fun h => Nat.lt_of_le_of_ne h.1 h.2
    simp only [addressBytes,reachableBytes,empty,↓reduceIte,candidateBytes]
    refine ⟨rfl,List.pairwise_cons.mpr ⟨?_,strict.filter _⟩⟩
    intro k present
    have member := (List.mem_filter.mp present).1
    have raw : k ∈ all := (List.mergeSort_perm _ _).mem_iff.mp member
    exact Nat.pos_of_ne_zero fun zero => empty (valid.2.2.2.2.1 k raw zero)
  cases reader with
  | rust => exact rust
  | ocaml => exact (reachable_bytes input valid) ▸ rust
  | racket =>
    obtain ⟨same,ordered⟩ := cluster_edges _ _ _ _ valid.2.2.2.2.2.2
    rw [addressBytes,itemBytes,← same]
    exact ⟨rfl,ordered⟩
  | haskell | spec =>
    exact ⟨List.getElem?_range (Nat.zero_lt_succ _),List.pairwise_lt_range⟩

/-- The item at byte eight is present in the Racket index and absent from the Rust array. -/
private theorem address_bytes_witness : orderedBytes (addressBytes .racket addressExample) :=
  address_bytes .racket _ address_valid

/-- The only lookup into the candidate array on an empty paragraph uses the initial slot. -/
theorem reachable_lookup (stop index : Nat) (keys : List Nat) (ordered : keys[0]? = some 0)
    (used : index < (reachableBytes stop keys).length) :
    (reachableBytes stop keys)[index]? = keys[index]? := by
  unfold reachableBytes at *
  split at used
  · rename_i zero
    simp at used
    subst index
    simp [zero,ordered]
  · rename_i nonempty
    simp [nonempty]

/-- The duplicate terminal slot is beyond the domain of reachable indices. -/
private theorem reachable_lookup_witness : (reachableBytes 0 [0,0])[0]? = [0,0][0]? :=
  reachable_lookup _ _ _ rfl (by decide)

/-- Every visible candidate denotes an item boundary.
The input may contain other item boundaries that are unavailable for a break. -/
theorem candidate_item (input : AddressInput) (valid : addressInputValid input)
    (byte : Nat) (present : byte ∈ addressBytes .rust input) :
    byte ∈ 0 :: input.items.map Prod.snd := by
  rw [addressBytes,reachableBytes] at present
  split at present
  · exact List.mem_cons.mpr (Or.inl (List.mem_singleton.mp present))
  · rw [candidateBytes] at present
    rcases List.mem_cons.mp present with rfl | kept
    · exact List.mem_cons_self
    obtain ⟨raw,visible⟩ := List.mem_filter.mp kept
    exact valid.2.2.2.2.2.1 byte ((List.mergeSort_perm _ _).mem_iff.mp raw) (by simpa using visible)

/-- The generated tab becomes a candidate even though the caller omitted it. -/
private theorem candidate_item_witness : 9 ∈ 0 :: addressExample.items.map Prod.snd := by
  apply candidate_item _ address_valid
  rw [reachable_bytes _ address_valid]
  simp [addressBytes,reachableBytes,addressExample,ocamlBytes,sortedOffsets,List.mergeSort]

/-- The ready-to-use item number agrees with the ordinal computed from the leading edges. -/
theorem item_bytes (input : AddressInput) (valid : addressInputValid input)
    (byte : Nat) (present : byte ∈ addressBytes .rust input) :
    (addressBytes .racket input)[measuredOrdinal input.items input.stop byte]? = some byte := by
  have edge := candidate_item input valid byte present
  have covered := valid.2.2.2.2.2.2
  have same := (cluster_edges _ _ _ _ covered).1
  rw [addressBytes,itemBytes,← same,measured_ordinal _ _ _ covered byte edge]
  have bound := List.idxOf_lt_length_of_mem edge
  rw [List.getElem?_eq_getElem bound,List.getElem_idxOf bound]

/-- The byte number, candidate number and item number of the tab are nine, two and three. -/
private theorem item_bytes_witness : (addressBytes .racket addressExample)[3]? = some 9 := by
  apply item_bytes _ address_valid 9
  rw [reachable_bytes _ address_valid]
  simp [addressBytes,reachableBytes,addressExample,ocamlBytes,sortedOffsets,List.mergeSort]

/-- All native index systems contain every visible break of the original paragraph. -/
theorem visible_byte (reader : SavedReader) (input : AddressInput) (valid : addressInputValid input)
    (byte : Nat) (present : byte ∈ addressBytes .rust input) :
    byte ∈ addressBytes reader input := by
  have edge := candidate_item input valid byte present
  obtain ⟨same,ordered⟩ := cluster_edges _ _ _ _ valid.2.2.2.2.2.2
  rw [same] at edge ordered
  cases reader with
  | rust => exact present
  | ocaml => exact (reachable_bytes _ valid) ▸ present
  | racket => exact edge
  | haskell | spec =>
    apply List.mem_range.mpr
    rcases List.mem_append.mp edge with before | last
    · exact Nat.lt_succ_of_lt ((List.pairwise_append.mp ordered).2.2 byte before input.stop List.mem_cons_self)
    · rw [List.mem_singleton.mp last]
      omega

/-- The terminal byte is an address in the direct Haskell representation. -/
private theorem visible_byte_witness : 12 ∈ addressBytes .haskell addressExample := by
  apply visible_byte _ _ address_valid
  rw [reachable_bytes _ address_valid]
  simp [addressBytes,reachableBytes,addressExample,ocamlBytes,sortedOffsets,List.mergeSort]

/-- A layout job uses one ordered index per paragraph. -/
abbrev LinePoints := Nat → List Nat

/-- A lookup on a reachable state never needs the default value. -/
def lineByte (points : LinePoints) (paragraph index : Nat) : Nat :=
  (points paragraph)[index]?.getD 0

/-- Only the line start changes coordinates. -/
def lineAddress (points : LinePoints) (point : PageAddress) : PageAddress :=
  (point.1,lineByte points point.1 point.2)

/-- The native position corresponding to a byte boundary is unique in an ordered array. -/
def positionIndex (points : LinePoints) (point : PageAddress) : PageAddress :=
  (point.1,(points point.1).idxOf point.2)

/-- Checks on native indices refer to the length of the correct paragraph. -/
def inParagraph (points : LinePoints) (point : PageAddress) : Prop :=
  point.2 < (points point.1).length

/-- Representing a known byte by its index always gives an in-range lookup and recovers the byte. -/
theorem position_index (points : LinePoints) (point : PageAddress)
    (present : point.2 ∈ points point.1) :
    inParagraph points (positionIndex points point) ∧
    lineAddress points (positionIndex points point) = point := by
  have bound := List.idxOf_lt_length_of_mem present
  refine ⟨bound,?_⟩
  simp only [lineAddress,positionIndex,lineByte,List.getElem?_eq_getElem bound,
    List.getElem_idxOf bound,Option.getD_some]

/-- The tab occupies slot three in the item array. -/
private theorem position_index_witness :
    inParagraph (fun _ => [0,6,8,9,12]) (2,3) ∧
      lineAddress (fun _ => [0,6,8,9,12]) (2,3) = (2,9) :=
  position_index (fun _ => [0,6,8,9,12]) (2,9) (by decide)

/-- A larger native index in the same paragraph always gives a larger byte address. -/
theorem line_byte (points : LinePoints) (paragraph i j : Nat) (ordered : orderedBytes (points paragraph))
    (hi : i < (points paragraph).length) (hj : j < (points paragraph).length) :
    lineByte points paragraph i < lineByte points paragraph j ↔ i < j := by
  have lt := List.pairwise_iff_getElem.mp ordered.2
  simp only [lineByte,List.getElem?_eq_getElem hi,List.getElem?_eq_getElem hj,Option.getD_some]
  refine ⟨fun h => ?_,lt i j hi hj⟩
  rcases Nat.lt_trichotomy i j with earlier | same | later
  · exact earlier
  · subst j
    omega
  · have reverse := lt j i hj hi later
    omega

/-- Comparing the two tab positions compares their source bytes. -/
private theorem line_byte_witness :
    lineByte (fun _ => [0,6,9,12]) 2 1 < lineByte (fun _ => [0,6,9,12]) 2 2 ↔ (1 : Nat) < 2 :=
  line_byte _ _ _ _ (by unfold orderedBytes; decide) (by decide) (by decide)

/-- The inverse lookup recovers each native array index. -/
theorem line_index (points : LinePoints) (point : PageAddress) (ordered : orderedBytes (points point.1))
    (used : inParagraph points point) :
    positionIndex points (lineAddress points point) = point := by
  obtain ⟨p,i⟩ := point
  change i < (points p).length at used
  have present : lineByte points p i ∈ points p := by
    simp only [lineByte,List.getElem?_eq_getElem used,Option.getD_some]
    exact List.getElem_mem _
  obtain ⟨bound,same⟩ := position_index points (p,lineByte points p i) present
  let j := (points p).idxOf (lineByte points p i)
  change j < (points p).length at bound
  have eq : lineByte points p j = lineByte points p i := congrArg Prod.snd same
  have a := line_byte points p i j ordered used bound
  have b := line_byte points p j i ordered bound used
  exact Prod.ext rfl (show j = i by omega)

/-- Byte three is candidate one in the second paragraph. -/
private theorem line_index_witness :
    positionIndex (fun _ => [0,3,6]) (lineAddress (fun _ => [0,3,6]) (1,1)) = (1,1) :=
  line_index _ _ (by unfold orderedBytes; decide) (by unfold inParagraph; decide)

/-- Comparing positions first compares paragraph ordinals.
The order within one paragraph is exactly the order on byte addresses. -/
theorem line_address (points : LinePoints) (ordered : ∀ p, orderedBytes (points p))
    (a b : PageAddress) (left : inParagraph points a) (right : inParagraph points b) :
    reachedBy (lineAddress points a) (lineAddress points b) ↔ reachedBy a b := by
  obtain ⟨p,i⟩ := a
  obtain ⟨q,j⟩ := b
  simp only [reachedBy,lineAddress]
  by_cases same : p = q
  · subst q
    have compare := line_byte points p j i (ordered p) right left
    omega
  · simp [same]

/-- Paragraph order dominates a larger byte position in an earlier paragraph. -/
private theorem line_address_witness :
    reachedBy (lineAddress (fun _ => [0,6]) (1,1)) (lineAddress (fun _ => [0,6]) (2,0)) ↔
      reachedBy (1,1) (2,0) :=
  line_address _ (by intro; unfold orderedBytes; decide) _ _
    (by unfold inParagraph; decide) (by unfold inParagraph; decide)

/-- Translate every visited position, including repeated visits. -/
def lineVisits (points : LinePoints) (visits : List PageAddress) : List PageAddress :=
  visits.map (lineAddress points)

/-- The origin need not appear among explicit insertions. -/
theorem line_visits (points : LinePoints) (ordered : ∀ p, orderedBytes (points p))
    (visits : List PageAddress) :
    (0,0) :: lineVisits points visits = ((0,0) :: visits).map (lineAddress points) := by
  simp [lineVisits,lineAddress,lineByte,(ordered 0).1]

/-- Repeated entries preserve the same byte address. -/
private theorem line_visits_witness :
    (0,0) :: lineVisits (fun _ => [0,6]) [(0,1),(0,1)] =
      [(0,0),(0,1),(0,1)].map (lineAddress (fun _ => [0,6])) :=
  line_visits _ (by intro; unfold orderedBytes; decide) _

/-- Reaching any final position in native order and translating it gives the final byte address. -/
theorem reached_bytes (reader : SavedReader) (points : LinePoints) (ordered : ∀ p, orderedBytes (points p))
    (visits : List PageAddress) (valid : ∀ p ∈ (0,0) :: visits, inParagraph points p) :
    lineAddress points (reachedPage reader visits) = reachedPage .spec (lineVisits points visits) := by
  have convert := line_visits points ordered visits
  have visited := reached_member reader visits
  have selected := reached_member .spec (lineVisits points visits)
  rw [convert] at selected
  obtain ⟨p,hp,same⟩ := List.mem_map.mp selected
  have earlier := (line_address _ ordered _ _ (valid _ hp) (valid _ visited)).mpr
    (reached_maximum _ _ _ hp)
  rw [same] at earlier
  have later := reached_maximum .spec (lineVisits points visits) (lineAddress points (reachedPage reader visits))
    (by rw [convert]; exact List.mem_map_of_mem visited)
  unfold reachedBy at later earlier
  exact Prod.ext (by omega) (by omega)

/-- A stale visit in the first paragraph has a larger byte position than the final one. -/
private theorem reached_bytes_witness :
    lineAddress (fun _ => [0,6,9,12]) (reachedPage .ocaml [(0,3),(1,1),(1,2),(1,0)]) =
      reachedPage .spec [(0,12),(1,6),(1,9),(1,0)] :=
  reached_bytes .ocaml (fun _ => [0,6,9,12]) (by intro; unfold orderedBytes; decide)
    [(0,3),(1,1),(1,2),(1,0)] (by simp [inParagraph])

/-- Replacing each byte address by its native position commutes with the maximum.
The paragraph can use a different break array at every index. -/
theorem reached_indices (reader : SavedReader) (points : LinePoints) (ordered : ∀ p, orderedBytes (points p))
    (visits : List PageAddress) (valid : ∀ p ∈ visits, p.2 ∈ points p.1) :
    lineAddress points (reachedPage reader (visits.map (positionIndex points))) = reachedPage .spec visits := by
  have slots : ∀ p ∈ (0,0) :: visits.map (positionIndex points), inParagraph points p := by
    intro p member
    rcases List.mem_cons.mp member with rfl | used
    · exact (List.getElem?_eq_some_iff.mp (ordered 0).1).choose
    · obtain ⟨address,raw,rfl⟩ := List.mem_map.mp used
      exact (position_index _ _ (valid _ raw)).1
  rw [reached_bytes reader points ordered _ slots]
  congr 1
  rw [lineVisits,List.map_map]
  exact (List.map_congr_left (l := visits) (g := id) fun p h =>
    (position_index points p (valid p h)).2).trans (List.map_id _)

/-- The byte maximum survives an out-of-order traversal through the candidate array. -/
private theorem reached_indices_witness :
    lineAddress (fun _ => [0,6,9,12]) (reachedPage .rust ([(0,9),(0,6)].map (positionIndex (fun _ => [0,6,9,12])))) =
      reachedPage .spec [(0,9),(0,6)] :=
  reached_indices _ _ (by intro; unfold orderedBytes; decide) _ (by simp)

/-- A log entry uses native indices for both ends but keeps the original table and registration. -/
def lineAttempt (points : LinePoints) (paragraph : Nat) (attempt : TableAttempt) : TableAttempt :=
  ⟨(lineByte points paragraph attempt.start),lineByte points paragraph attempt.finish,attempt.entry⟩

/-- The final-line test can use either the native key or its byte address. -/
theorem line_attempt (points : LinePoints) (paragraph : Nat) (ordered : orderedBytes (points paragraph))
    (attempt : TableAttempt) (index : Nat) (first : attempt.start < (points paragraph).length)
    (last : index < (points paragraph).length) :
    (lineAttempt points paragraph attempt).start = lineByte points paragraph index ↔ attempt.start = index := by
  have lt := line_byte points paragraph attempt.start index ordered first last
  have gt := line_byte points paragraph index attempt.start ordered last first
  simp only [lineAttempt]
  omega

/-- Two starts that share the same possible end remain distinct. -/
private theorem line_attempt_witness :
    (lineAttempt (fun _ => [0,6,9,12]) 0 ⟨1,3,tiedAttempts[0].entry⟩).start =
      lineByte (fun _ => [0,6,9,12]) 0 2 ↔ (1 : Nat) = 2 :=
  line_attempt _ _ (by unfold orderedBytes; decide) _ _ (by decide) (by decide)

/-- Each blocked graph has an index system, visited positions and rejected table attempts.
The graph contains only real paragraphs and table insertions from their source intervals. -/
structure IndexedHistory (job : PageJob) where
  /-- Native indices identify positions in the current paragraph. -/
  points : LinePoints
  /-- The reachable indices include the origin and strictly increase. -/
  private ordered : ∀ i, orderedBytes (points i)
  /-- Record all inserted states in traversal order. -/
  visits : List PageAddress
  /-- Reaching the terminal paragraph would complete the search. -/
  private bounded : ∀ p ∈ (0,0) :: visits, p.1 < job.blocks.length ∧ inParagraph points p
  /-- Failed attempts are grouped by paragraph and can include earlier lines. -/
  attempts : Nat → List TableAttempt
  /-- Both ends of each attempted edge are addressable.
  Only the start must be reachable. -/
  private valid : ∀ paragraph, ∀ attempt ∈ attempts paragraph,
    (paragraph,attempt.start) ∈ (0,0) :: visits ∧ inParagraph points (paragraph,attempt.finish) ∧
    attemptedIn (paragraphTables (job.blocks.map (·.id)) job.assets.tables paragraph)
      (lineAttempt points paragraph attempt)

/-- The translated history meets the domain and registration requirements of the byte model. -/
def byteHistory {job : PageJob} (history : IndexedHistory job) : TableHistory job.blocks job.assets.tables :=
  ⟨lineVisits history.points history.visits,by
    intro point member
    rw [line_visits _ history.ordered] at member
    obtain ⟨position,visited,rfl⟩ := List.mem_map.mp member
    exact (history.bounded position visited).1,
    fun i => (history.attempts i).map (lineAttempt history.points i),by
    intro paragraph attempt used
    obtain ⟨item,present,rfl⟩ := List.mem_map.mp used
    obtain ⟨reached,_,released⟩ := history.valid _ item present
    rw [line_visits _ history.ordered]
    exact ⟨List.mem_map_of_mem (f := lineAddress history.points) reached,released⟩⟩

/-- Two rejected fragment windows start at the origin of a two-character paragraph. -/
def indexedStops : IndexedHistory failureJob :=
  ⟨fun _ => [0,3,6],by intro; unfold orderedBytes; decide,[],by simp [failureJob,inParagraph],
    fun i => if i = 0 then [⟨0,2,tiedAttempts[0].entry⟩,⟨0,1,tiedAttempts[1].entry⟩] else [],by
      intro paragraph attempt present
      split at present
      · rename_i eq
        subst paragraph
        simp only [List.mem_cons,List.not_mem_nil,or_false] at present
        rcases present with rfl | rfl
        · exact ⟨List.mem_cons_self,by unfold inParagraph; decide,List.mem_filter.mpr ⟨List.getElem_mem _,rfl⟩⟩
        · exact ⟨List.mem_cons_self,by unfold inParagraph; decide,List.mem_filter.mpr ⟨List.getElem_mem _,rfl⟩⟩
      · contradiction⟩

/-- Translating the maximum of a blocked search always yields the maximum of the translated graph. -/
theorem byte_history (reader : SavedReader) (job : PageJob) (history : IndexedHistory job) :
    lineAddress history.points (reachedPage reader history.visits) =
      reachedPage .spec (byteHistory history).visits := by
  exact reached_bytes reader _ history.ordered _ fun p h => (history.bounded p h).2

/-- With no successful edge, the cache still contains the first line. -/
private theorem byte_history_witness :
    lineAddress indexedStops.points (reachedPage .rust indexedStops.visits) = reachedPage .spec (byteHistory indexedStops).visits :=
  byte_history .rust _ indexedStops

/-- The original keys and the translated keys identify precisely the same failed registrations. -/
theorem indexed_failures (job : PageJob) (history : IndexedHistory job) (point : PageAddress)
    (used : point ∈ (0,0) :: history.visits) (entry : TableEntry) :
    (∃ a ∈ (byteHistory history).attempts point.1, a.start = (lineAddress history.points point).2 ∧ a.entry = entry) ↔
    (∃ a ∈ history.attempts point.1, a.start = point.2 ∧ a.entry = entry) := by
  have compare (a : TableAttempt) (h : a ∈ history.attempts point.1) :=
    line_attempt history.points point.1 (history.ordered _) a point.2
      (history.bounded _ (history.valid _ a h).1).2 (history.bounded _ used).2
  constructor
  · rintro ⟨a,present,eq,key⟩
    obtain ⟨attempt,member,rfl⟩ := List.mem_map.mp present
    exact ⟨attempt,member,(compare _ member).mp eq,key⟩
  · rintro ⟨a,present,eq,key⟩
    exact ⟨lineAttempt history.points point.1 a,List.mem_map_of_mem present,(compare _ present).mpr eq,key⟩

/-- Both windows can expose their original registrations at the first line. -/
private theorem indexed_failures_witness :
    (∃ a ∈ (byteHistory indexedStops).attempts 0, a.start = 0 ∧ a.entry = tiedAttempts[0].entry) ↔
    (∃ a ∈ indexedStops.attempts 0, a.start = 0 ∧ a.entry = tiedAttempts[0].entry) :=
  indexed_failures _ indexedStops (0,0) List.mem_cons_self _

/-- Every stored line and every attempted break has a slot.
The final visit of the whole document belongs only to a successful graph. -/
def historyFits (points : LinePoints) {job : PageJob} (log : TableHistory job.blocks job.assets.tables) : Prop :=
  (∀ p ∈ (0,0) :: log.visits, p.2 ∈ points p.1) ∧
    (∀ i, ∀ item ∈ log.attempts i, item.finish ∈ points i)

/-- Recode an attempted fragment in a new index system. -/
def attemptIndex (points : LinePoints) (paragraph : Nat) (item : TableAttempt) : TableAttempt :=
  ⟨(points paragraph).idxOf item.start,(points paragraph).idxOf item.finish,item.entry⟩

/-- Converting both ends recovers the same table, start and candidate break. -/
theorem attempt_index (points : LinePoints) (paragraph : Nat) (item : TableAttempt)
    (start : item.start ∈ points paragraph) (finish : item.finish ∈ points paragraph) :
    lineAttempt points paragraph (attemptIndex points paragraph item) = item := by
  have left : lineByte points paragraph ((points paragraph).idxOf item.start) = item.start :=
    congrArg Prod.snd (position_index points (paragraph,item.start) start).2
  have right : lineByte points paragraph ((points paragraph).idxOf item.finish) = item.finish :=
    congrArg Prod.snd (position_index points (paragraph,item.finish) finish).2
  simp only [attemptIndex,lineAttempt,left,right]

/-- A table at the second start keeps its interval. -/
private theorem attempt_index_witness :
    lineAttempt (fun _ => [0,3,6]) 0 (attemptIndex (fun _ => [0,3,6]) 0 ⟨3,6,tiedAttempts[0].entry⟩) =
      ⟨3,6,tiedAttempts[0].entry⟩ :=
  attempt_index _ _ _ (by decide) (by decide)

/-- Every initial slot is the first occurrence of zero. -/
private theorem origin_index (points : LinePoints) (ordered : ∀ p, orderedBytes (points p)) :
    positionIndex points (0,0) = (0,0) := by
  have h := (ordered 0).1
  change (0,(points 0).idxOf 0) = (0,0)
  cases e : points 0 with
  | nil => simp [e] at h
  | cons x xs =>
    simp [e] at h
    simp [h]

/-- Change the representation of a blocked graph without deciding the final failure. -/
def indexHistory (job : PageJob) (points : LinePoints) (ordered : ∀ p, orderedBytes (points p))
    (history : TableHistory job.blocks job.assets.tables)
    (fits : historyFits (job := job) points history) : IndexedHistory job :=
  match history with
  | ⟨visits,bounded,attempts,valid⟩ =>
    ⟨points,ordered,visits.map (positionIndex points),by
      intro p present
      have list : (0,0) :: visits.map (positionIndex points) =
          ((0,0) :: visits).map (positionIndex points) := by rw [List.map_cons,origin_index _ ordered]
      rw [list] at present
      obtain ⟨a,used,rfl⟩ := List.mem_map.mp present
      exact ⟨bounded a used,(position_index points a (fits.1 _ used)).1⟩,
      fun i => (attempts i).map (attemptIndex points i),by
        intro i attempt member
        obtain ⟨a,used,rfl⟩ := List.mem_map.mp member
        obtain ⟨visited,released⟩ := valid _ _ used
        have start : a.start ∈ points i := fits.1 _ visited
        have finish : a.finish ∈ points i := fits.2 _ _ used
        refine ⟨?_,List.idxOf_lt_length_of_mem finish,?_⟩
        · have seen := List.mem_map_of_mem (f := positionIndex points) visited
          rw [List.map_cons,origin_index _ ordered] at seen
          exact seen
        · rw [attempt_index _ _ _ start finish]
          exact released⟩

/-- Converting a graph to any adequate native index system and back preserves the entire history. -/
theorem index_history (job : PageJob) (points : LinePoints) (ordered : ∀ p, orderedBytes (points p))
    (history : TableHistory job.blocks job.assets.tables)
    (fits : historyFits (job := job) points history) :
    byteHistory (indexHistory job points ordered history fits) = history := by
  obtain ⟨visits,bounded,attempts,valid⟩ := history
  have first : lineVisits points (visits.map (positionIndex points)) = visits := by
    rw [lineVisits,List.map_map]
    exact (List.map_congr_left (l := visits) (g := id) fun p h =>
      (position_index points p (fits.1 _ (List.mem_cons_of_mem _ h))).2).trans (List.map_id _)
  have second : (fun i => ((attempts i).map (attemptIndex points i)).map (lineAttempt points i)) = attempts := by
    funext i
    rw [List.map_map]
    exact (List.map_congr_left (l := attempts i) (g := id) fun a h =>
      attempt_index points i a (fits.1 _ (valid i a h).1) (fits.2 i a h)).trans (List.map_id _)
  simp only [indexHistory,byteHistory,first,second]

/-- The two attempted line ends fit the sample index. -/
private theorem first_line_fits : historyFits (job := failureJob) (fun _ => [0,3,6]) firstLineStops := by
  refine ⟨by simp [firstLineStops],?_⟩
  intro paragraph item used
  simp only [firstLineStops,tiedAttempts] at used
  split at used
  · simp only [List.mem_cons,List.not_mem_nil,or_false] at used
    rcases used with rfl | rfl <;> simp
  · contradiction

/-- The history with two failures at one reference survives the conversion. -/
private theorem index_history_witness :
    byteHistory (indexHistory failureJob (fun _ => [0,3,6]) (by intro; unfold orderedBytes; decide)
      firstLineStops first_line_fits) = firstLineStops :=
  index_history _ _ _ _ _

/-- Index each paragraph independently in its implementation's native coordinates. -/
def paragraphPoints (reader : SavedReader) (inputs : Nat → AddressInput) : LinePoints :=
  fun i => addressBytes reader (inputs i)

/-- Representability in the break array implies representability in the item and byte arrays. -/
theorem history_fits (reader : SavedReader) (inputs : Nat → AddressInput)
    (valid : ∀ i, addressInputValid (inputs i)) (job : PageJob)
    (history : TableHistory job.blocks job.assets.tables)
    (available : historyFits (job := job) (paragraphPoints .rust inputs) history) :
    historyFits (job := job) (paragraphPoints reader inputs) history := by
  exact ⟨fun p h => visible_byte reader _ (valid _) _ (available.1 p h),
    fun i a h => visible_byte reader _ (valid _) _ (available.2 i a h)⟩

/-- The first example uses the two measured characters of the table diagnostic. -/
def tiedInput : AddressInput :=
  ⟨6,[6,3],[],fun _ => false,[0,3,6],[(0,3),(3,6)]⟩

/-- The example supplies the terminal byte and both measured items. -/
private theorem tied_input_valid : addressInputValid tiedInput := by
  simp [addressInputValid,tiedInput]
  <;> decide

/-- Both failed windows are representable in the Rust array. -/
private theorem tied_available :
    historyFits (job := failureJob) (paragraphPoints .rust (fun _ => tiedInput)) firstLineStops := by
  have keys : paragraphPoints .rust (fun _ => tiedInput) = fun _ => [0,3,6] := by
    funext
    simp [paragraphPoints,addressBytes,reachableBytes,candidateBytes,tiedInput,sortedOffsets,List.mergeSort]
  rw [keys]
  exact first_line_fits

/-- Both rejected ends are item boundaries. -/
private theorem history_fits_witness :
    historyFits (job := failureJob) (paragraphPoints .racket (fun _ => tiedInput)) firstLineStops :=
  history_fits _ _ (fun _ => tied_input_valid) failureJob _ tied_available

/-- Construct each native representation using only the common break-domain condition. -/
def nativeHistory (reader : SavedReader) (inputs : Nat → AddressInput)
    (valid : ∀ i, addressInputValid (inputs i)) (job : PageJob)
    (history : TableHistory job.blocks job.assets.tables)
    (available : historyFits (job := job) (paragraphPoints .rust inputs) history) : IndexedHistory job :=
  indexHistory job (paragraphPoints reader inputs) (fun i => address_bytes reader _ (valid i)) history
    (history_fits reader inputs valid job history available)

/-- The four native keys can be different, yet always recover the same blocked history. -/
theorem native_history (reader : SavedReader) (inputs : Nat → AddressInput)
    (valid : ∀ i, addressInputValid (inputs i)) (job : PageJob)
    (history : TableHistory job.blocks job.assets.tables)
    (available : historyFits (job := job) (paragraphPoints .rust inputs) history) :
    byteHistory (nativeHistory reader inputs valid job history available) = history := by
  exact index_history _ _ _ _ _

/-- Haskell uses the source byte directly. -/
private theorem native_history_witness :
    byteHistory (nativeHistory .haskell (fun _ => tiedInput) (fun _ => tied_input_valid)
      failureJob firstLineStops tied_available) = firstLineStops :=
  native_history _ _ _ _ _ _

/-- Translate the maximum native key in a blocked graph. -/
def lastVisit (reader : SavedReader) {job : PageJob} (history : IndexedHistory job) : PageAddress :=
  lineAddress history.points (reachedPage reader history.visits)

/-- The chosen byte position and registration are invariant under the native index conversion. -/
theorem indexed_stop (reader : SavedReader) (inputs : Nat → AddressInput)
    (valid : ∀ i, addressInputValid (inputs i)) (job : PageJob)
    (history : TableHistory job.blocks job.assets.tables)
    (available : historyFits (job := job) (paragraphPoints .rust inputs) history)
    (unique : (job.assets.tables.map (·.mark.id)).Nodup) :
    lastVisit reader (nativeHistory reader inputs valid job history available) = reachedPage .spec history.visits ∧
      ((recordedStop reader (byteHistory (nativeHistory reader inputs valid job history available))).failure
        (lastVisit reader (nativeHistory reader inputs valid job history available))).map Fin.val =
      failedAtLine .spec (job.blocks.map (·.id)) job.assets.tables (reachedPage .spec history.visits)
        (history.attempts (reachedPage .spec history.visits).1) := by
  unfold lastVisit
  rw [byte_history,native_history]
  exact ⟨rfl,recorded_stop reader _ _ _ unique⟩

/-- The entry with original registration two wins the tie in the native graph. -/
private theorem indexed_stop_witness :
    let indexed := nativeHistory .ocaml (fun _ => tiedInput) (fun _ => tied_input_valid)
      failureJob firstLineStops tied_available
    let last := lastVisit .ocaml indexed
    last = (0,0) ∧ ((recordedStop .ocaml (byteHistory indexed)).failure last).map Fin.val = some 2 :=
  indexed_stop .ocaml _ (fun _ => tied_input_valid) failureJob _ tied_available (by decide +kernel)

end Jlreq.Wire
