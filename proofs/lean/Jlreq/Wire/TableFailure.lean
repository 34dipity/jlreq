-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Wire.HeadingPair

/-!
# Failed tables in the page search

A table can pass admission and fail later when a line shares a column with other material.
The last reachable line determines which failed attempts can explain the refusal.
A stable ordering by reference position relates registration numbers to the local indices.
-/

namespace Jlreq.Wire

/-- Registration numbers disambiguate tables with coincident references. -/
def tableEarlier (a b : TableEntry) : Prop :=
  a.1.mark.byte < b.1.mark.byte ∨ a.1.mark.byte = b.1.mark.byte ∧ a.2 < b.2

/-- Select a paragraph in the globally ordered Rust plan. -/
def paragraphTables (ids : List String) (tables : List PreparedTable) (paragraph : Nat) : List TableEntry :=
  (tablePlan ids tables).filter fun entry => (tablePosition ids entry).1 == paragraph

/-- The original registrations increase at every pair of list indices. -/
private theorem registration_order (tables : List PreparedTable) :
    tables.zipIdx.Pairwise (fun a b => a.2 < b.2) := by
  apply List.pairwise_iff_getElem.mpr
  intro i j hi hj lt
  simpa only [List.getElem_zipIdx,Nat.zero_add] using lt

/-- A stable order by byte is a strict order once the registration is included. -/
private theorem strict_group (group : List TableEntry)
    (bytes : group.Pairwise (fun a b => a.1.mark.byte ≤ b.1.mark.byte))
    (ties : ∀ key, (group.filter fun e => e.1.mark.byte == key).Pairwise (fun a b => a.2 < b.2)) :
    group.Pairwise tableEarlier := by
  apply List.pairwise_iff_getElem.mpr
  intro i j hi hj lt
  rcases Nat.lt_or_eq_of_le (List.pairwise_iff_getElem.mp bytes i j hi hj lt) with earlier | eq
  · exact .inl earlier
  · have order := List.pairwise_filter.mp (ties group[j].1.mark.byte)
    exact .inr ⟨eq,List.pairwise_iff_getElem.mp order i j hi hj lt
      (beq_iff_eq.mpr eq) (by simp)⟩

/-- The plan orders tables within each paragraph by reference and then by registration. -/
theorem paragraph_tables (ids : List String) (tables : List PreparedTable) (paragraph : Nat) :
    (paragraphTables ids tables paragraph).Pairwise tableEarlier := by
  apply strict_group
  · apply List.pairwise_filter.mpr
    apply ((table_order ids tables (paragraph,0)).2.1).imp
    intro a b before left right
    have bound := of_decide_eq_true (show decide ((tablePosition ids a).1 < (tablePosition ids b).1 ∨
      (tablePosition ids a).1 = (tablePosition ids b).1 ∧ a.1.mark.byte ≤ b.1.mark.byte) = true from before)
    simp only [beq_iff_eq] at left right
    omega
  · intro key
    unfold paragraphTables
    rw [List.filter_filter]
    have select : (fun e : TableEntry => e.1.mark.byte == key && (tablePosition ids e).1 == paragraph) =
        (fun e => tablePosition ids e == (paragraph,key)) := by
      funext e
      apply Bool.eq_iff_iff.mpr
      simp [tablePosition,and_comm]
    rw [select,(table_order ids tables (paragraph,key)).2.2]
    exact (registration_order tables).filter _

/-- The first registration has a later mark than both of its successors. -/
private theorem paragraph_tables_witness :
    (paragraphTables ["p"] reversedTables 0).Pairwise tableEarlier :=
  paragraph_tables _ _ _

/-- The reference implementations sort the local registrations by byte only. -/
def tableByByte (a b : TableEntry) : Bool :=
  decide (a.1.mark.byte ≤ b.1.mark.byte)

/-- A paragraph selects its original records before the stable sort. -/
def localTables (ids : List String) (tables : List PreparedTable) (paragraph : Nat) : List TableEntry :=
  (tables.zipIdx.filter fun entry => (tablePosition ids entry).1 == paragraph).mergeSort tableByByte

/-- The comparison on reference positions is transitive. -/
private theorem by_byte_trans (a b c : TableEntry) (ab : tableByByte a b = true)
    (bc : tableByByte b c = true) : tableByByte a c = true := by
  simp only [tableByByte,decide_eq_true_eq] at *
  exact Nat.le_trans ab bc

/-- Equal marks are admissible in both directions. -/
private theorem by_byte_total (a b : TableEntry) :
    (tableByByte a b || tableByByte b a) = true := by
  simp only [tableByByte,Bool.or_eq_true,decide_eq_true_eq]
  exact Nat.le_total _ _

/-- A run of equal marks is already sorted.
Stability embeds the run in the output and the permutation preserves its size. -/
private theorem merge_ties (input : List TableEntry) (key : Nat) :
    (input.mergeSort tableByByte).filter (fun e => e.1.mark.byte == key) =
      input.filter (fun e => e.1.mark.byte == key) := by
  let atKey := fun e : TableEntry => e.1.mark.byte == key
  have ordered : (input.filter atKey).Pairwise (fun a b => tableByByte a b = true) := by
    apply List.pairwise_iff_getElem.mpr
    intro i j hi hj _
    have left := (List.mem_filter.mp (List.getElem_mem hi)).2
    have right := (List.mem_filter.mp (List.getElem_mem hj)).2
    simp only [atKey,beq_iff_eq] at left right
    simp only [atKey,tableByByte,decide_eq_true_eq,left,right,Nat.le_refl]
  have stable := List.sublist_mergeSort by_byte_trans by_byte_total ordered
    (List.filter_sublist (l := input))
  have retained := stable.filter atKey
  rw [List.filter_eq_self.mpr (fun _ h => (List.mem_filter.mp h).2)] at retained
  exact (retained.eq_of_length ((List.mergeSort_perm input tableByByte).filter atKey).length_eq.symm).symm

/-- A local stable sort agrees with selecting the paragraph after global insertion. -/
theorem local_tables (ids : List String) (tables : List PreparedTable) (paragraph : Nat) :
    localTables ids tables paragraph = paragraphTables ids tables paragraph := by
  let here := fun entry => (tablePosition ids entry).1 == paragraph
  have order : (localTables ids tables paragraph).Pairwise tableEarlier := by
    apply strict_group
    · exact (List.pairwise_mergeSort by_byte_trans by_byte_total _).imp
        (fun h => of_decide_eq_true h)
    · intro key
      unfold localTables
      rw [merge_ties]
      exact ((registration_order tables).filter _).filter _
  refine List.Perm.eq_of_pairwise ?_ order (paragraph_tables ids tables paragraph)
    ((List.mergeSort_perm (tables.zipIdx.filter here) tableByByte).trans
      (((table_order ids tables (paragraph,0)).1.filter here).symm))
  intro a b _ _ ab ba
  unfold tableEarlier at ab ba
  omega

/-- The two sorts agree on all fields and the three original numbers. -/
private theorem local_tables_witness :
    localTables ["p"] reversedTables 0 = paragraphTables ["p"] reversedTables 0 :=
  local_tables _ _ _

/-- Local lookups compare the target name with the current block name. -/
def namedTables (target : String) (tables : List PreparedTable) : List TableEntry :=
  (tables.zipIdx.filter fun entry => entry.1.mark.target == target).mergeSort tableByByte

/-- In a document with distinct block names, a local lookup returns the same projected plan. -/
theorem named_tables (ids : List String) (tables : List PreparedTable) (paragraph : Nat)
    (unique : ids.Nodup) (bound : paragraph < ids.length) :
    namedTables ids[paragraph] tables = paragraphTables ids tables paragraph := by
  rw [← local_tables]
  unfold namedTables localTables
  congr 1
  apply List.filter_congr
  intro entry _
  apply Bool.eq_iff_iff.mpr
  simp only [tablePosition,beq_iff_eq]
  constructor
  · intro eq
    rw [eq,unique.idxOf_getElem]
  · intro eq
    have present : ids.idxOf entry.1.mark.target < ids.length := eq.symm ▸ bound
    simpa only [eq] using (List.getElem_idxOf present).symm

/-- The paragraph number accounts for the earlier title. -/
private theorem named_tables_witness :
    namedTables "p" reversedTables = paragraphTables ["h","p"] reversedTables 1 :=
  named_tables ["h","p"] _ 1 (by decide) (by decide)

/-- The start is inclusive and the end is exclusive even for a reference at the first byte. -/
def tableWindow (start finish : Nat) (entry : TableEntry) : Bool :=
  decide (start ≤ entry.1.mark.byte ∧ entry.1.mark.byte < finish)

/-- A global partition uses paragraph order before testing a byte offset. -/
def beforeLine (ids : List String) (paragraph offset : Nat) (entry : TableEntry) : Bool :=
  let slot := tablePosition ids entry
  decide (slot.1 < paragraph ∨ slot.1 = paragraph ∧ slot.2 < offset)

/-- The Rust iterator skips the partition before the line, then stops at the first later table. -/
def releasedTables (ids : List String) (tables : List PreparedTable) (paragraph start finish : Nat) :
    List TableEntry :=
  ((tablePlan ids tables).dropWhile (beforeLine ids paragraph start)).takeWhile
    (beforeLine ids paragraph finish)

/-- A table outside a prefix forces every later entry outside that prefix. -/
private theorem after_prefix (ids : List String) (paragraph offset : Nat) (a b : TableEntry)
    (before : tableBefore ids a b = true) (past : beforeLine ids paragraph offset a = false) :
    beforeLine ids paragraph offset b = false := by
  simp only [tableBefore,beforeLine,decide_eq_true_eq,decide_eq_false_iff_not] at *
  omega

/-- Prefix skipping and stopping implement one filter on the ordered plan. -/
private theorem partition_marks (ids : List String) (paragraph offset : Nat) (plan : List TableEntry)
    (sorted : plan.Pairwise (fun a b => tableBefore ids a b = true)) :
    plan.dropWhile (beforeLine ids paragraph offset) =
      plan.filter (fun entry => !beforeLine ids paragraph offset entry) ∧
    plan.takeWhile (beforeLine ids paragraph offset) = plan.filter (beforeLine ids paragraph offset) := by
  induction plan with
  | nil => simp
  | cons a tail ih =>
    obtain ⟨first,rest⟩ := List.pairwise_cons.mp sorted
    obtain ⟨drop,take⟩ := ih rest
    cases included : beforeLine ids paragraph offset a with
    | true => simp [included,drop,take]
    | false =>
      have past (b : TableEntry) (member : b ∈ tail) :=
        after_prefix ids paragraph offset a b (first b member) included
      have every : tail.filter (fun e => !beforeLine ids paragraph offset e) = tail :=
        List.filter_eq_self.mpr (by intro b h; simp [past b h])
      have none : tail.filter (beforeLine ids paragraph offset) = [] :=
        List.filter_eq_nil_iff.mpr (by intro b h; simp [past b h])
      simp [included,every,none]

/-- The global iterator and the local half-open interval release the same sequence. -/
theorem released_tables (ids : List String) (tables : List PreparedTable) (paragraph start finish : Nat) :
    releasedTables ids tables paragraph start finish =
      (localTables ids tables paragraph).filter (tableWindow start finish) := by
  have order := (table_order ids tables (paragraph,start)).2.1
  rw [releasedTables,(partition_marks ids paragraph start _ order).1,
    (partition_marks ids paragraph finish _ (order.filter _)).2,
    local_tables,paragraphTables,List.filter_filter,List.filter_filter]
  apply List.filter_congr
  intro entry _
  apply Bool.eq_iff_iff.mpr
  simp [beforeLine,tableWindow]
  simp only [tablePosition]
  omega

/-- Two tables are released at byte zero.
The table at the end of the line belongs to the next line. -/
private theorem released_tables_witness :
    releasedTables ["p"] reversedTables 0 0 3 =
      (localTables ["p"] reversedTables 0).filter (tableWindow 0 3) :=
  released_tables _ _ _ _ _

/-- The ordered group keeps registration numbers unique even after filtering. -/
theorem table_registrations (ids : List String) (tables : List PreparedTable) (paragraph : Nat) :
    ((paragraphTables ids tables paragraph).map Prod.snd).Nodup := by
  have unique : (tables.zipIdx.map Prod.snd).Nodup :=
    List.pairwise_map.mpr ((registration_order tables).imp (fun lt => Nat.ne_of_lt lt))
  have stable := ((table_order ids tables (paragraph,0)).1.symm.map Prod.snd).nodup unique
  exact stable.sublist (List.filter_sublist.map _)

/-- Both entries at byte zero have distinct indices. -/
private theorem table_registrations_witness :
    ((paragraphTables ["p"] reversedTables 0).map Prod.snd).Nodup :=
  table_registrations _ _ _

/-- Each name in a projected group identifies at most one record. -/
theorem table_names (ids : List String) (tables : List PreparedTable) (paragraph : Nat)
    (unique : (tables.map (·.mark.id)).Nodup) :
    ((paragraphTables ids tables paragraph).map (fun e => e.1.mark.id)).Nodup := by
  have names : (tables.zipIdx.map (fun e => e.1.mark.id)).Nodup := by
    rw [← List.zipIdx_map_fst 0 tables,List.map_map] at unique
    exact unique
  have stable := ((table_order ids tables (paragraph,0)).1.symm.map (fun e => e.1.mark.id)).nodup names
  exact stable.sublist (List.filter_sublist.map _)

/-- Shared marks are legal when the table names differ. -/
private theorem table_names_witness :
    ((paragraphTables ["p"] reversedTables 0).map (fun e => e.1.mark.id)).Nodup :=
  table_names _ _ _ (by decide +kernel)

/-- A local index can be recovered from its original registration. -/
def tableOrdinal (group : List TableEntry) (registration : Nat) : Nat :=
  (group.map Prod.snd).idxOf registration

/-- Numbering after selection assigns exactly the recovered ordinal. -/
theorem table_ordinal (group : List TableEntry) (unique : (group.map Prod.snd).Nodup)
    (entry : TableEntry) (rank : Nat) (numbered : (entry,rank) ∈ group.zipIdx) :
    tableOrdinal group entry.2 = rank := by
  obtain ⟨within,equal⟩ := List.mem_zipIdx' numbered
  rw [equal]
  have bound : rank < (group.map Prod.snd).length := by simpa using within
  simpa only [List.getElem_map,tableOrdinal] using unique.idxOf_getElem rank bound

/-- Registration zero becomes the third entry. -/
private theorem table_ordinal_witness :
    tableOrdinal (paragraphTables ["p"] reversedTables 0) 0 = 2 := by
  apply table_ordinal _ (table_registrations _ _ _)
    ({measuredTable with mark := ⟨"x","p",3⟩,inline := 12},0) 2
  simp only [List.mk_mem_zipIdx_iff_getElem?]
  rfl

/-- Two items with the same projected key are equal in a group with unique keys. -/
private theorem table_key_unique {α : Type} (key : TableEntry → α) (group : List TableEntry)
    (unique : (group.map key).Nodup) (a b : TableEntry) (left : a ∈ group) (right : b ∈ group)
    (equal : key a = key b) : a = b := by
  obtain ⟨i,hi,rfl⟩ := List.mem_iff_getElem.mp left
  obtain ⟨j,hj,rfl⟩ := List.mem_iff_getElem.mp right
  have same : i = j := by
    apply (unique.getElem_inj (hi := by simpa using hi) (hj := by simpa using hj)).mp
    simpa only [List.getElem_map] using equal
  subst j
  rfl

/-- The local index comparison reflects the strict order by mark and registration. -/
theorem table_ordinal_order (group : List TableEntry) (sorted : group.Pairwise tableEarlier)
    (unique : (group.map Prod.snd).Nodup) (a b : TableEntry) (left : a ∈ group) (right : b ∈ group) :
    tableOrdinal group a.2 < tableOrdinal group b.2 ↔ tableEarlier a b := by
  obtain ⟨i,hi,rfl⟩ := List.mem_iff_getElem.mp left
  obtain ⟨j,hj,rfl⟩ := List.mem_iff_getElem.mp right
  have numbered (k : Nat) (hk : k < group.length) : tableOrdinal group group[k].2 = k :=
    table_ordinal group unique group[k] k (List.mk_mem_zipIdx_iff_getElem?.mpr (List.getElem?_eq_getElem hk))
  rw [numbered i hi,numbered j hj]
  refine ⟨fun lt => List.pairwise_iff_getElem.mp sorted i j hi hj lt,?_⟩
  intro before
  rcases Nat.lt_trichotomy i j with lt | eq | gt
  · exact lt
  · subst j
    unfold tableEarlier at before
    omega
  · have reverse := List.pairwise_iff_getElem.mp sorted j i hj hi gt
    unfold tableEarlier at before reverse
    omega

/-- The lower registration number comes later in the local order. -/
private theorem table_ordinal_order_witness :
    let group := paragraphTables ["p"] reversedTables 0
    tableOrdinal group group[0].2 < tableOrdinal group group[2].2 ↔ tableEarlier group[0] group[2] :=
  table_ordinal_order _ (paragraph_tables _ _ _) (table_registrations _ _ _)
    _ _ (List.getElem_mem _) (List.getElem_mem _)

/-- Haskell starts numbering again at each line start. -/
def remainingTables (group : List TableEntry) (start : Nat) : List TableEntry :=
  group.filter fun e => decide (start ≤ e.1.mark.byte)

/-- For a released table, all its predecessors are also before the end of the line. -/
private theorem ordinal_prefix (group : List TableEntry) (sorted : group.Pairwise tableEarlier)
    (entry : TableEntry) (used : entry ∈ group) (finish : Nat) (within : finish > entry.1.mark.byte) :
    tableOrdinal (group.filter fun e => decide (e.1.mark.byte < finish)) entry.2 =
      tableOrdinal group entry.2 := by
  induction group with
  | nil => simp at used
  | cons head rest ih =>
    obtain ⟨first,more⟩ := List.pairwise_cons.mp sorted
    rcases List.mem_cons.mp used with eq | later
    · subst entry
      simp [tableOrdinal,within]
    · have before := first _ later
      have early : head.1.mark.byte < finish := by unfold tableEarlier at before; omega
      have same := ih more later
      unfold tableOrdinal at *
      simp [early,List.idxOf_cons,same]

/-- A different candidate end cannot change the ordinal of a table released by both candidates. -/
theorem line_table_ordinal (group : List TableEntry) (sorted : group.Pairwise tableEarlier)
    (entry : TableEntry) (start finish : Nat) (released : entry ∈ group.filter (tableWindow start finish)) :
    tableOrdinal (group.filter (tableWindow start finish)) entry.2 =
      tableOrdinal (remainingTables group start) entry.2 := by
  obtain ⟨used,window⟩ := List.mem_filter.mp released
  simp only [tableWindow,decide_eq_true_eq] at window
  have present : entry ∈ remainingTables group start := List.mem_filter.mpr ⟨used,decide_eq_true window.1⟩
  unfold remainingTables
  rw [← ordinal_prefix _ (sorted.filter _) _ present finish window.2,List.filter_filter]
  congr 1
  apply List.filter_congr
  intro e _
  apply Bool.eq_iff_iff.mpr
  simp [tableWindow,and_comm]

/-- Only the last table is in the second line and its local index is zero. -/
private theorem line_table_ordinal_witness :
    let group := paragraphTables ["p"] reversedTables 0
    tableOrdinal (group.filter (tableWindow 3 6)) group[2].2 =
      tableOrdinal (remainingTables group 3) group[2].2 :=
  line_table_ordinal _ (paragraph_tables _ _ _) _ 3 6 (List.mem_filter.mpr ⟨List.getElem_mem _,rfl⟩)

/-- One candidate stopped at a particular registration within its own source interval. -/
structure TableAttempt where
  /-- The offset used as the search key. -/
  start : Nat
  /-- The candidate break that determines the released prefix. -/
  finish : Nat
  /-- The first table that could not be inserted. -/
  entry : TableEntry

/-- Only released tables may contribute a failed attempt. -/
def attemptedIn (group : List TableEntry) (attempt : TableAttempt) : Prop :=
  attempt.entry ∈ group.filter (tableWindow attempt.start attempt.finish)

/-- The model carries both endpoints even though the upper endpoint is absent from the failure key. -/
def tableStamp (attempt : TableAttempt) : Nat × Nat × Nat :=
  (attempt.start,attempt.entry.1.mark.byte,attempt.entry.2)

/-- Two candidates on the first line fail at two different tables.
The first candidate has the longer interval. -/
def tiedAttempts : List TableAttempt :=
  let group := paragraphTables ["p"] reversedTables 0
  [⟨0,6,group[1]⟩,⟨0,3,group[0]⟩]

/-- The two numbering schemes count either all tables in the paragraph or only the released ones. -/
def failureRank (line : Bool) (group : List TableEntry) (attempt : TableAttempt) : Nat :=
  let numbered := if line then group.filter (tableWindow attempt.start attempt.finish) else group
  tableOrdinal numbered attempt.entry.2

/-- Erasing the end offset is sound because only a suffix depends on the break. -/
private theorem same_start_rank (line : Bool) (group : List TableEntry) (sorted : group.Pairwise tableEarlier)
    (attempt : TableAttempt) (ok : attemptedIn group attempt) :
    failureRank line group attempt =
      tableOrdinal (if line then remainingTables group attempt.start else group) attempt.entry.2 := by
  cases line
  · rfl
  · exact line_table_ordinal group sorted _ _ _ ok

/-- A failure belongs to the group and to the suffix starting at the candidate. -/
private theorem used_table (line : Bool) (group : List TableEntry) (attempt : TableAttempt)
    (ok : attemptedIn group attempt) :
    attempt.entry ∈ (if line then remainingTables group attempt.start else group) := by
  obtain ⟨present,window⟩ := List.mem_filter.mp ok
  cases line
  · exact present
  · exact List.mem_filter.mpr ⟨present,decide_eq_true (of_decide_eq_true window).1⟩

/-- Both numbering schemes compare failed tables in the same order at any common line start. -/
theorem failure_rank (line : Bool) (group : List TableEntry) (sorted : group.Pairwise tableEarlier)
    (unique : (group.map Prod.snd).Nodup) (a b : TableAttempt)
    (left : attemptedIn group a) (right : attemptedIn group b) (same : a.start = b.start) :
    failureRank line group a < failureRank line group b ↔ tableEarlier a.entry b.entry := by
  rw [same_start_rank _ _ sorted _ left,same_start_rank _ _ sorted _ right,same]
  have first := used_table line group a left
  rw [same] at first
  refine table_ordinal_order _ ?_ ?_ _ _ first (used_table line group b right)
  · cases line
    · exact sorted
    · exact sorted.filter _
  · cases line
    · exact unique
    · exact unique.sublist (List.filter_sublist.map _)

/-- Both candidate windows contain the coincident references. -/
private theorem ties_valid (attempt : TableAttempt) (member : attempt ∈ tiedAttempts) :
    attemptedIn (paragraphTables ["p"] reversedTables 0) attempt := by
  simp only [tiedAttempts,List.mem_cons,List.not_mem_nil,or_false] at member
  rcases member with rfl | rfl <;> exact List.mem_filter.mpr ⟨List.getElem_mem _,rfl⟩

/-- Enumeration gives the second reference the larger rank, even under a shorter release window. -/
private theorem failure_rank_witness :
    let group := paragraphTables ["p"] reversedTables 0
    failureRank true group tiedAttempts[1] < failureRank true group tiedAttempts[0] ↔
      tableEarlier tiedAttempts[1].entry tiedAttempts[0].entry :=
  failure_rank true _ (paragraph_tables _ _ _) (table_registrations _ _ _) _ _
    (ties_valid _ (List.getElem_mem _)) (ties_valid _ (List.getElem_mem _)) rfl

/-- Lexicographic maximum for the Haskell and OCaml tuples.
The string comparison is consulted only after the two numeric keys tie. -/
def rankedChoice (line : Bool) (group : List TableEntry) (a b : TableAttempt) : Bool :=
  let i := failureRank line group a
  let j := failureRank line group b
  decide (a.start < b.start ∨ a.start = b.start ∧
    (i < j ∨ i = j ∧ a.entry.1.mark.id ≤ b.entry.1.mark.id))

/-- A tie on both numeric components identifies the same table, including its name. -/
private theorem rank_tie (line : Bool) (group : List TableEntry) (sorted : group.Pairwise tableEarlier)
    (unique : (group.map Prod.snd).Nodup) (a b : TableAttempt)
    (left : attemptedIn group a) (right : attemptedIn group b) (same : a.start = b.start)
    (rank : failureRank line group a = failureRank line group b) : a.entry = b.entry := by
  have forward := failure_rank line group sorted unique a b left right same
  have reverse := failure_rank line group sorted unique b a right left same.symm
  apply table_key_unique Prod.snd group unique _ _ (List.mem_filter.mp left).1 (List.mem_filter.mp right).1
  unfold tableEarlier at forward reverse
  omega

/-- The two local tuple comparisons refine the Rust priority rule. -/
theorem ranked_choice (line : Bool) (group : List TableEntry) (sorted : group.Pairwise tableEarlier)
    (unique : (group.map Prod.snd).Nodup) (a b : TableAttempt)
    (left : attemptedIn group a) (right : attemptedIn group b) :
    rankedChoice line group a b = true ↔
      a.start < b.start ∨ a.start = b.start ∧ ¬ tableEarlier b.entry a.entry := by
  simp only [rankedChoice,decide_eq_true_eq]
  by_cases same : a.start = b.start
  · have reverse := failure_rank line group sorted unique b a right left same.symm
    rw [← reverse]
    by_cases rank : failureRank line group a = failureRank line group b
    · have eq := rank_tie line group sorted unique a b left right same rank
      simp [same,eq,rank]
    · omega
  · omega

/-- A later local entry wins even when its failure was visited first. -/
private theorem ranked_choice_witness :
    let group := paragraphTables ["p"] reversedTables 0
    rankedChoice false group tiedAttempts[0] tiedAttempts[1] = true ↔
      tiedAttempts[0].start < tiedAttempts[1].start ∨ tiedAttempts[0].start = tiedAttempts[1].start ∧
        ¬ tableEarlier tiedAttempts[1].entry tiedAttempts[0].entry :=
  ranked_choice false _ (paragraph_tables _ _ _) (table_registrations _ _ _) _ _
    (ties_valid _ (List.getElem_mem _)) (ties_valid _ (List.getElem_mem _))

/-- The Rust accumulator stores a line start, a byte position and an original registration. -/
def stampChoice (a b : Nat × Nat × Nat) : Bool :=
  Search.laterTable a b == b

/-- Only an earlier mark or a lower registration can lose at a common start. -/
def attemptedBefore (a b : TableAttempt) : Prop :=
  a.start < b.start ∨ a.start = b.start ∧ ¬ tableEarlier b.entry a.entry

/-- Rust and the two readers that enumerate tables each use their own comparison. -/
def chooseFailure (reader : SavedReader) (group : List TableEntry) (a b : TableAttempt) : Bool :=
  match reader with
  | .haskell => rankedChoice true group a b
  | .ocaml => rankedChoice false group a b
  | _ => stampChoice (tableStamp a) (tableStamp b)

/-- The specification uses registration priority in every group.
Racket uses the reverse lookup below instead of the accumulator. -/
theorem choose_failure (reader : SavedReader) (group : List TableEntry) (sorted : group.Pairwise tableEarlier)
    (unique : (group.map Prod.snd).Nodup) (a b : TableAttempt)
    (left : attemptedIn group a) (right : attemptedIn group b) :
    chooseFailure reader group a b = true ↔ attemptedBefore a b := by
  have rust : stampChoice (tableStamp a) (tableStamp b) = true ↔ attemptedBefore a b := by
    simp only [stampChoice,beq_iff_eq,Search.laterTable]
    split <;> simp [tableStamp,attemptedBefore,tableEarlier] at * <;> omega
  cases reader
  · exact rust
  · exact rust
  · exact ranked_choice _ _ sorted unique _ _ left right
  · exact ranked_choice _ _ sorted unique _ _ left right
  · exact rust

/-- The earlier mark cannot displace the later registration in the same line. -/
private theorem choose_failure_witness :
    chooseFailure .rust (paragraphTables ["p"] reversedTables 0) tiedAttempts[0] tiedAttempts[1] = true ↔
      attemptedBefore tiedAttempts[0] tiedAttempts[1] :=
  choose_failure .rust _ (paragraph_tables _ _ _) (table_registrations _ _ _) _ _
    (ties_valid _ (List.getElem_mem _)) (ties_valid _ (List.getElem_mem _))

/-- One failed insertion updates the optional accumulator. -/
def recordTable (reader : SavedReader) (group : List TableEntry) (old : Option TableAttempt)
    (attempt : TableAttempt) : Option TableAttempt :=
  match old with
  | none => some attempt
  | some previous => if chooseFailure reader group previous attempt then some attempt else old

/-- The maximum in Rust retains exactly the winning triple. -/
theorem record_table (group : List TableEntry) (old : Option TableAttempt) (attempt : TableAttempt) :
    (recordTable .rust group old attempt).map tableStamp =
      some (match old with
      | none => tableStamp attempt
      | some previous => Search.laterTable (tableStamp previous) (tableStamp attempt)) := by
  cases old with
  | none => rfl
  | some previous =>
    simp only [recordTable,chooseFailure,stampChoice,beq_iff_eq,Search.laterTable]
    split <;> simp
    split <;> simp_all

/-- A failed attempt at a later registration remains in the accumulator. -/
private theorem record_table_witness :
    (recordTable .rust (paragraphTables ["p"] reversedTables 0) (some tiedAttempts[0])
      tiedAttempts[1]).map tableStamp =
      some (Search.laterTable (tableStamp tiedAttempts[0]) (tableStamp tiedAttempts[1])) :=
  record_table _ _ _

/-- The accumulator is empty exactly for an empty history.
Otherwise its value occurred in the history and bounds every attempt. -/
def maximumTable (history : List TableAttempt) (result : Option TableAttempt) : Prop :=
  match result with
  | none => history = []
  | some winner => winner ∈ history ∧ ∀ attempt ∈ history, attemptedBefore attempt winner

/-- Every comparison is reflexive on its input. -/
private theorem attempt_self (a : TableAttempt) : attemptedBefore a a := by
  simp [attemptedBefore,tableEarlier]

/-- The comparison on attempts is transitive. -/
private theorem attempt_trans (a b c : TableAttempt)
    (first : attemptedBefore a b) (last : attemptedBefore b c) : attemptedBefore a c := by
  unfold attemptedBefore tableEarlier at *
  omega

/-- Appending an attempt preserves the bound, regardless of the previous winner. -/
private theorem update_maximum (reader : SavedReader) (group : List TableEntry)
    (sorted : group.Pairwise tableEarlier) (unique : (group.map Prod.snd).Nodup)
    (history : List TableAttempt) (old : Option TableAttempt)
    (valid : ∀ x ∈ history, attemptedIn group x) (best : maximumTable history old)
    (attempt : TableAttempt) (ok : attemptedIn group attempt) :
    maximumTable (history ++ [attempt]) (recordTable reader group old attempt) := by
  cases old with
  | none =>
    change history = [] at best
    subst history
    simp [recordTable,maximumTable,attempt_self]
  | some prev =>
    obtain ⟨used,bound⟩ := best
    have criterion := choose_failure reader group sorted unique prev attempt (valid prev used) ok
    simp only [recordTable]
    split
    · rename_i chose
      have le := criterion.mp chose
      refine ⟨by simp,?_⟩
      intro x mem
      rcases List.mem_append.mp mem with earlier | last
      · exact attempt_trans x prev attempt (bound x earlier) le
      · rw [List.mem_singleton.mp last]
        exact attempt_self _
    · rename_i rejected
      have gt := mt criterion.mpr rejected
      refine ⟨List.mem_append_left _ used,?_⟩
      intro x mem
      rcases List.mem_append.mp mem with earlier | last
      · exact bound x earlier
      · rw [List.mem_singleton.mp last]
        unfold attemptedBefore tableEarlier at *
        omega

/-- A prefix of the fold can be stored without the history that justified it. -/
private theorem fold_maximum (reader : SavedReader) (group : List TableEntry)
    (sorted : group.Pairwise tableEarlier) (unique : (group.map Prod.snd).Nodup)
    (tail : List TableAttempt) (seen : List TableAttempt) (old : Option TableAttempt)
    (valid : ∀ x ∈ seen ++ tail, attemptedIn group x) (best : maximumTable seen old) :
    maximumTable (seen ++ tail) (tail.foldl (recordTable reader group) old) := by
  induction tail generalizing seen old with
  | nil => simpa using best
  | cons attempt rest ih =>
    rw [List.foldl_cons,← List.singleton_append,← List.append_assoc]
    exact ih _ _ (by simpa using valid) (update_maximum reader group sorted unique seen old
      (fun x member => valid x (List.mem_append_left _ member)) best attempt (valid _ (by simp)))

/-- Every failure at a later start wins over every failure at an earlier start. -/
theorem maximum_table (reader : SavedReader) (group : List TableEntry)
    (sorted : group.Pairwise tableEarlier) (unique : (group.map Prod.snd).Nodup)
    (history : List TableAttempt) (valid : ∀ x ∈ history, attemptedIn group x) :
    maximumTable history (history.foldl (recordTable reader group) none) := by
  exact fold_maximum reader group sorted unique history [] none (by simpa using valid) rfl

/-- A reversed visit order does not reverse the priority of the two tied marks. -/
private theorem maximum_table_witness :
    maximumTable tiedAttempts
      (tiedAttempts.foldl (recordTable .haskell (paragraphTables ["p"] reversedTables 0)) none) :=
  maximum_table .haskell _ (paragraph_tables _ _ _) (table_registrations _ _ _) _ ties_valid

/-- Keep only failed keys belonging to the line start in question. -/
def failedNames (start : Nat) (history : List TableAttempt) : List String :=
  (history.filter (fun item => item.start == start)).map (fun item => item.entry.1.mark.id)

/-- The Racket hash records membership by identifier, independently of insertion order. -/
def failedName (names : List String) (entry : TableEntry) : Bool :=
  names.any fun id => entry.1.mark.id == id

/-- Racket scans the sorted group backwards for a recorded failure. -/
def reverseTable (group : List TableEntry) (start : Nat) (history : List TableAttempt) : Option TableEntry :=
  let failed := failedName (failedNames start history)
  List.find? failed group.reverse

/-- An identifier test recovers an actual failed registration at this start. -/
theorem failed_name (group : List TableEntry) (unique : (group.map (fun e => e.1.mark.id)).Nodup)
    (start : Nat) (history : List TableAttempt) (valid : ∀ x ∈ history, attemptedIn group x)
    (entry : TableEntry) (used : entry ∈ group) :
    failedName (failedNames start history) entry = true ↔
      ∃ x ∈ history, x.start = start ∧ x.entry = entry := by
  simp only [failedName,failedNames,List.any_eq_true,List.mem_map,List.mem_filter,beq_iff_eq]
  constructor
  · rintro ⟨_,⟨x,⟨member,same⟩,rfl⟩,eq⟩
    exact ⟨x,member,same,table_key_unique _ group unique x.entry entry
      (List.mem_filter.mp (valid _ member)).1 used eq.symm⟩
  · rintro ⟨x,member,same,rfl⟩
    exact ⟨_,⟨x,⟨member,same⟩,rfl⟩,rfl⟩

/-- The identifier of the second mark is present at the start of the first line. -/
private theorem failed_name_witness :
    failedName (failedNames 0 tiedAttempts) (paragraphTables ["p"] reversedTables 0)[1] = true ↔
      ∃ x ∈ tiedAttempts, x.start = 0 ∧ x.entry = (paragraphTables ["p"] reversedTables 0)[1] :=
  failed_name _ (table_names _ _ _ (by decide +kernel)) _ _ ties_valid _ (List.getElem_mem _)

/-- If no failure belongs to the selected line then the reverse lookup also misses. -/
private theorem reverse_missing (group : List TableEntry)
    (unique : (group.map (fun e => e.1.mark.id)).Nodup) (start : Nat)
    (history : List TableAttempt) (valid : ∀ x ∈ history, attemptedIn group x)
    (miss : ∀ attempt ∈ history, attempt.start ≠ start) :
    reverseTable group start history = none := by
  apply List.find?_eq_none.mpr
  intro entry used hit
  obtain ⟨attempt,member,same,_⟩ := (failed_name _ unique start history valid entry
    (List.mem_reverse.mp used)).mp hit
  exact miss _ member same

/-- A maximum at the selected position is the first hit in the reverse scan. -/
private theorem reverse_found (group : List TableEntry) (sorted : group.Pairwise tableEarlier)
    (unique : (group.map (fun e => e.1.mark.id)).Nodup)
    (history : List TableAttempt) (valid : ∀ x ∈ history, attemptedIn group x)
    (winner : TableAttempt) (best : maximumTable history (some winner)) :
    reverseTable group winner.start history = some winner.entry := by
  obtain ⟨present,bound⟩ := best
  have member := (List.mem_filter.mp (valid _ present)).1
  apply List.find?_eq_some_iff_append.mpr
  refine ⟨(failed_name _ unique _ _ valid _ member).mpr ⟨winner,present,rfl,rfl⟩,?_⟩
  obtain ⟨before,after,parts⟩ := List.mem_iff_append.mp member
  refine ⟨after.reverse,before.reverse,by rw [parts]; simp,?_⟩
  intro entry later
  have used := List.mem_reverse.mp later
  have seen : entry ∈ group := by rw [parts]; simp [used]
  have ordering : tableEarlier winner.entry entry := by
    rw [parts] at sorted
    exact (List.pairwise_cons.mp (List.pairwise_append.mp sorted).2.1).1 entry used
  have miss : ¬ failedName (failedNames winner.start history) entry = true := by
    intro hit
    obtain ⟨x,mem,first,same⟩ := (failed_name _ unique _ _ valid _ seen).mp hit
    have last := bound _ mem
    simp [attemptedBefore,first,same,ordering] at last
  simpa using miss

/-- The chosen address bounds all attempts in its paragraph.
Older failures have no effect on the reported table. -/
def reachedAttempts (start : Nat) (history : List TableAttempt) : Prop :=
  ∀ attempt ∈ history, attempt.start ≤ start

/-- Filtering on the final line after finding a maximum is equivalent to a reverse lookup. -/
theorem reverse_table (group : List TableEntry) (sorted : group.Pairwise tableEarlier)
    (unique : (group.map (fun e => e.1.mark.id)).Nodup)
    (start : Nat) (history : List TableAttempt) (valid : ∀ x ∈ history, attemptedIn group x)
    (reached : reachedAttempts start history) (result : Option TableAttempt)
    (best : maximumTable history result) :
    Search.failedTable start (result.map tableStamp) =
      (reverseTable group start history).map Prod.snd := by
  cases result with
  | none =>
    change history = [] at best
    rw [reverse_missing _ unique _ history valid (by simp [best])]
    rfl
  | some winner =>
    by_cases same : winner.start = start
    · subst start
      rw [reverse_found _ sorted unique history valid winner best]
      simp [Search.failedTable,tableStamp]
    · obtain ⟨member,bound⟩ := best
      have last := reached _ member
      have earlier (x : TableAttempt) (used : x ∈ history) : x.start ≠ start := by
        have le := bound _ used
        unfold attemptedBefore at le
        omega
      rw [reverse_missing _ unique _ history valid earlier]
      simp [Search.failedTable,tableStamp,same]

/-- A later visit to the same paragraph invalidates both failures from the first line. -/
private theorem reverse_table_witness :
    Search.failedTable 3 ((some tiedAttempts[0]).map tableStamp) =
      (reverseTable (paragraphTables ["p"] reversedTables 0) 3 tiedAttempts).map Prod.snd := by
  apply reverse_table _ (paragraph_tables _ _ _) (table_names _ _ _ (by decide +kernel)) _ _ ties_valid
  · intro x member
    simp only [tiedAttempts,List.mem_cons,List.not_mem_nil,or_false] at member
    rcases member with rfl | rfl <;> decide +kernel
  · exact maximum_table .rust _ (paragraph_tables _ _ _) (table_registrations _ _ _) _ ties_valid

/-- Select the failed registration using the algorithm for each reader. -/
def failedAtLine (reader : SavedReader) (ids : List String) (tables : List PreparedTable)
    (point : PageAddress) (history : List TableAttempt) : Option Nat :=
  let localGroup := localTables ids tables point.1
  let plan := paragraphTables ids tables point.1
  let latest := fun (items : List TableEntry) =>
    Search.failedTable point.2 ((history.foldl (recordTable reader items) none).map tableStamp)
  match reader with
  | .rust => latest plan
  | .haskell | .ocaml => latest localGroup
  | .racket => (reverseTable localGroup point.2 history).map Prod.snd
  | .spec => (reverseTable plan point.2 history).map Prod.snd

/-- The same registration wins whether failures are recorded by name, local index or original number. -/
theorem failed_at_line (reader : SavedReader) (ids : List String) (tables : List PreparedTable)
    (point : PageAddress) (history : List TableAttempt) (unique : (tables.map (·.mark.id)).Nodup)
    (valid : ∀ a ∈ history, attemptedIn (paragraphTables ids tables point.1) a)
    (reached : reachedAttempts point.2 history) :
    failedAtLine reader ids tables point history =
      failedAtLine .spec ids tables point history := by
  have order := paragraph_tables ids tables point.1
  have lookup := reverse_table _ order (table_names _ _ _ unique) point.2 history valid reached _
    (maximum_table reader _ order (table_registrations _ _ _) history valid)
  cases reader <;> simp only [failedAtLine,local_tables] <;> exact lookup

/-- The second registration at the tie wins despite an earlier visit. -/
private theorem failed_at_line_witness :
    failedAtLine .haskell ["p"] reversedTables (0,0) tiedAttempts =
      failedAtLine .spec ["p"] reversedTables (0,0) tiedAttempts := by
  apply failed_at_line _ _ _ _ _ (by decide +kernel) ties_valid
  intro x member
  simp only [tiedAttempts,List.mem_cons,List.not_mem_nil,or_false] at member
  rcases member with rfl | rfl <;> exact Nat.le_refl _

/-- An actual table in the input occupies the selected index. -/
theorem registration_bound (ids : List String) (tables : List PreparedTable) (point : PageAddress)
    (history : List TableAttempt) (registration : Nat)
    (reported : failedAtLine .spec ids tables point history = some registration) :
    registration < tables.length := by
  simp only [failedAtLine,Option.map_eq_some_iff] at reported
  obtain ⟨entry,selected,rfl⟩ := reported
  have member := List.mem_reverse.mp (List.mem_of_find?_eq_some selected)
  have placed := (List.mem_filter.mp member).1
  have original := (table_order ids tables point).1.mem_iff.mp placed
  simpa using List.snd_lt_of_mem_zipIdx original

/-- Registration two is in bounds although the second failing candidate has index one. -/
private theorem registration_bound_witness : 2 < reversedTables.length :=
  registration_bound ["p"] reversedTables (0,0) tiedAttempts 2 rfl

/-- The final failure depends only on the set of registrations that failed at the final line. -/
def sameTableStops (start : Nat) (left right : List TableAttempt) : Prop :=
  ∀ entry, (∃ x ∈ left, x.start = start ∧ x.entry = entry) ↔
    (∃ y ∈ right, y.start = start ∧ y.entry = entry)

/-- Reordering or revisiting attempts preserves the answer, even if earlier failures differ. -/
theorem same_table_stops (ids : List String) (tables : List PreparedTable) (point : PageAddress)
    (left right : List TableAttempt) (same : sameTableStops point.2 left right) :
    failedAtLine .spec ids tables point left =
      failedAtLine .spec ids tables point right := by
  have equivalent : failedName (failedNames point.2 left) = failedName (failedNames point.2 right) := by
    funext entry
    apply Bool.eq_iff_iff.mpr
    have hit (history : List TableAttempt) :
        failedName (failedNames point.2 history) entry = true ↔
          ∃ e, (∃ x ∈ history, x.start = point.2 ∧ x.entry = e) ∧ entry.1.mark.id = e.1.mark.id := by
      simp only [failedName,failedNames,List.any_eq_true,List.mem_map,List.mem_filter,beq_iff_eq]
      constructor
      · rintro ⟨_,⟨x,⟨mem,first⟩,rfl⟩,eq⟩
        exact ⟨_,⟨x,mem,first,rfl⟩,eq⟩
      · rintro ⟨_,⟨x,mem,first,rfl⟩,eq⟩
        exact ⟨_,⟨x,⟨mem,first⟩,rfl⟩,eq⟩
    rw [hit,hit]
    exact exists_congr fun e => and_congr_left' (same e)
  simp only [failedAtLine,reverseTable,equivalent]

/-- A repeated attempt and a different order leave the reported table unchanged. -/
private theorem same_table_stops_witness :
    failedAtLine .spec ["p"] reversedTables (0,0) tiedAttempts =
      failedAtLine .spec ["p"] reversedTables (0,0) (tiedAttempts ++ tiedAttempts.reverse) := by
  apply same_table_stops
  intro entry
  simp

/-- Before attribution a blocked search has visits and a list of failed attempts per paragraph. -/
structure TableHistory (blocks : List PreparedBlock) (tables : List PreparedTable) where
  /-- The graph already includes its origin. -/
  visits : List PageAddress
  /-- A terminal visit would make the search successful. -/
  private bounded : ∀ p ∈ (0,0) :: visits, p.1 < blocks.length
  /-- Failed insertions in traversal order with repetitions allowed. -/
  attempts : Nat → List TableAttempt
  /-- Each insertion is for a table released by a candidate at a visited address. -/
  private valid : ∀ paragraph, ∀ a ∈ attempts paragraph, (paragraph,a.start) ∈ (0,0) :: visits ∧
    attemptedIn (paragraphTables (blocks.map (·.id)) tables paragraph) a

/-- A vertical body with two measured clusters supplies both candidate ends. -/
def tableFailureBody : PreparedBlock :=
  ⟨"p",.body,inheritedText notedFrame [
    ("source".toList,.text ['本','文']),("frame".toList,.text "full-em".toList),
    ("size".toList,.object [("inline".toList,.number 6),("block".toList,.number 6)]),
    ("clusters".toList,.array [
      .object [("range".toList,.array [.number 0,.number 3]),("advance".toList,.number 6)],
      .object [("range".toList,.array [.number 3,.number 6]),("advance".toList,.number 6)]])]⟩

/-- A search with two failures at the origin. -/
def firstLineStops : TableHistory [tableFailureBody] reversedTables :=
  ⟨[],by simp,fun i => if i = 0 then tiedAttempts else [],by
    intro paragraph x member
    split at member
    · rename_i eq
      subst paragraph
      refine ⟨?_,ties_valid x member⟩
      simp only [tiedAttempts,List.mem_cons,List.not_mem_nil,or_false] at member
      rcases member with rfl | rfl <;> exact List.mem_cons_self
    · contradiction⟩

/-- Visits provide the upper bound required to ignore stale failure keys. -/
theorem reached_attempts (blocks : List PreparedBlock) (tables : List PreparedTable)
    (history : TableHistory blocks tables) :
    reachedAttempts (reachedPage .spec history.visits).2
      (history.attempts (reachedPage .spec history.visits).1) := by
  intro attempt member
  have hit := (history.valid _ attempt member).1
  have le := reached_maximum .spec _ _ hit
  simp only [reachedBy,Nat.lt_irrefl,false_or,true_and] at le
  exact le

/-- Both attempts use the only reachable address. -/
private theorem reached_attempts_witness :
    reachedAttempts (reachedPage .spec firstLineStops.visits).2
      (firstLineStops.attempts (reachedPage .spec firstLineStops.visits).1) :=
  reached_attempts _ _ firstLineStops

/-- Conversion to the bounded registration type used for the final array lookup. -/
def tableIndex (size : Nat) (selected : Option Nat) : Option (Fin size) :=
  selected.bind fun k => if h : k < size then some ⟨k,h⟩ else none

/-- Derive the reported table from the unsuccessful candidates in the selected paragraph. -/
def recordedStop (reader : SavedReader) {blocks : List PreparedBlock} {tables : List PreparedTable}
    (history : TableHistory blocks tables) : PageBlockage blocks tables :=
  ⟨history.visits,history.bounded,fun point => tableIndex tables.length
    (failedAtLine reader (blocks.map (·.id)) tables point (history.attempts point.1))⟩

/-- No selected registration is lost at the conversion to a bounded index. -/
theorem recorded_stop (reader : SavedReader) (blocks : List PreparedBlock) (tables : List PreparedTable)
    (history : TableHistory blocks tables) (unique : (tables.map (·.mark.id)).Nodup) :
    ((recordedStop reader history).failure (reachedPage .spec history.visits)).map Fin.val =
      failedAtLine .spec (blocks.map (·.id)) tables (reachedPage .spec history.visits)
        (history.attempts (reachedPage .spec history.visits).1) := by
  let point := reachedPage .spec history.visits
  have selected := failed_at_line reader (blocks.map (·.id)) tables point (history.attempts point.1)
    unique (fun a member => (history.valid _ a member).2) (reached_attempts _ _ history)
  change (tableIndex _ (failedAtLine reader _ _ point _)).map Fin.val = failedAtLine .spec _ _ point _
  rw [selected]
  cases hit : failedAtLine .spec (blocks.map (·.id)) tables point (history.attempts point.1) with
  | none => rfl
  | some k => simp [tableIndex,registration_bound _ _ _ _ _ hit]

/-- The Racket lookup returns registration two, the second entry at its mark. -/
private theorem recorded_stop_witness :
    ((recordedStop .racket firstLineStops).failure (0,0)).map Fin.val = some 2 :=
  recorded_stop .racket _ _ firstLineStops (by decide +kernel)

/-- History comparison ignores multiplicities, candidate ends and failures at earlier starts. -/
def sameHistory {blocks : List PreparedBlock} {tables : List PreparedTable}
    (left right : TableHistory blocks tables) : Prop :=
  (∀ p, p ∈ (0,0) :: left.visits ↔ p ∈ (0,0) :: right.visits) ∧
  let point := reachedPage .spec left.visits
  sameTableStops point.2 (left.attempts point.1) (right.attempts point.1)

/-- Matching histories discharge the table condition in the page refusal theorem. -/
theorem history_blockage (reader : SavedReader) (blocks : List PreparedBlock) (tables : List PreparedTable)
    (left right : TableHistory blocks tables) (unique : (tables.map (·.mark.id)).Nodup)
    (same : sameHistory left right) :
    sameBlockage (recordedStop reader left) (recordedStop .spec right) := by
  apply same_blockage _ _ _ _ same.1
  have chosen := failed_at_line reader (blocks.map (·.id)) tables (reachedPage .spec left.visits)
    _ unique (fun a member => (left.valid _ a member).2) (reached_attempts _ _ left)
  exact congrArg (tableIndex tables.length)
    (chosen.trans (same_table_stops _ _ _ _ _ same.2))

/-- The two implementations use different ways to identify the same failed table. -/
private theorem history_blockage_witness :
    sameBlockage (recordedStop .ocaml firstLineStops) (recordedStop .spec firstLineStops) :=
  history_blockage .ocaml _ _ _ _ (by decide +kernel) ⟨by intros; rfl,fun _ => Iff.rfl⟩

/-- The original table identified by the reverse scan supplies the response identifier. -/
theorem reported_table (reader : SavedReader) (blocks : List PreparedBlock) (tables : List PreparedTable)
    (history : TableHistory blocks tables) (unique : (tables.map (·.mark.id)).Nodup)
    (entry : TableEntry) (point : PageAddress) (atEnd : reachedPage .spec history.visits = point)
    (selected : reverseTable (paragraphTables (blocks.map (·.id)) tables point.1)
      point.2 (history.attempts point.1) = some entry) :
    pageProblem reader blocks tables (recordedStop reader history) = some (entry.1.mark.id,tableCode,0,0) := by
  have member := List.mem_reverse.mp (List.mem_of_find?_eq_some selected)
  have placed := (List.mem_filter.mp member).1
  have original := (table_order (blocks.map (·.id)) tables point).1.mem_iff.mp placed
  have equal := List.mem_zipIdx_iff_getElem?.mp original
  have bound : point.1 < blocks.length := atEnd ▸ history.bounded _ (reached_member .spec _)
  have index := recorded_stop reader _ _ history unique
  simp only [atEnd,failedAtLine,selected,Option.map_some] at index
  obtain ⟨i,found,number⟩ := Option.map_eq_some_iff.mp index
  have table : tables[i.val] = entry.1 := by
    have hit : tables[i.val]? = some entry.1 := by rw [number]; exact equal
    exact Option.some.inj ((List.getElem?_eq_getElem i.isLt).symm.trans hit)
  have endPoint : reachedPage reader (recordedStop reader history).visits = point :=
    (reached_page reader _).trans atEnd
  simp only [pageProblem,endPoint,page_block_at,List.getElem?_eq_getElem bound,found,Option.map_some,
    table,blocked_table]
  rfl

/-- The third registration carries the name of the second table at the first byte. -/
private theorem reported_table_witness :
    pageProblem .haskell [tableFailureBody] reversedTables (recordedStop .haskell firstLineStops) =
      some ("y",tableCode,0,0) :=
  reported_table .haskell _ _ firstLineStops (by decide +kernel)
    (paragraphTables ["p"] reversedTables 0)[1] (0,0) rfl rfl

/-- Earlier reference checks ensure that the observed table names form a set. -/
theorem eligible_tables (rows : ClassRows) (width : Char → Option Char)
    (compose : ParagraphEngine) (job : PageJob) (reports : List JsonDatum)
    (eligible : eligiblePage rows width compose job reports) : (job.assets.tables.map (·.mark.id)).Nodup := by
  obtain ⟨_,line,_,valid,_⟩ := eligible
  have resolved : resolvedReferences line job.frame job.blocks job.assets := valid.1.1.1.1.2
  have unique := resolved.2.1
  unfold registeredIds at unique
  exact (List.nodup_append.mp (List.nodup_append.mp (List.nodup_append.mp unique).2.1).2.1).2.1

/-- An empty table array also satisfies the premise. -/
private theorem eligible_tables_witness : (pageExample.assets.tables.map (·.mark.id)).Nodup := by
  apply eligible_tables [] (fun _ => none) (fun _ => .ok composedExample) pageExample []
  refine ⟨[none,none],1,[],unpaired_domain _,?_,rfl,?_,?_⟩
  · simp [pageExample,orderNotes,allNoteLines]
  · simp [fittingNotes,pageExample]
  · simp [pageExample,emptyAssets]

/-- A search can expose the attempted insertions without deciding which table to report. -/
abbrev TableOutcome (Step : Type) (job : PageJob) :=
  TableHistory job.blocks job.assets.tables ⊕ List (List Step)

/-- Successful page groups bypass the refusal calculation. -/
def recordedAttempt {Step : Type} (reader : SavedReader) (job : PageJob)
    (outcome : TableOutcome Step job) : PageAttempt Step job :=
  match outcome with
  | .inl history => .inl (recordedStop reader history)
  | .inr groups => .inr groups

/-- The first unpaired heading may already decide both searches.
Otherwise the comparison uses the failed candidates or the selected page groups. -/
def comparableHistories {Step : Type} (reader : SavedReader) (job : PageJob)
    (left right : TableOutcome Step job) : Prop :=
  let first := recordedAttempt reader job left
  let second := recordedAttempt .spec job right
  (∃ index, firstUnpaired job.blocks = some index ∧
    followsHeadings .spec job first ∧ followsHeadings .spec job second ∧
    enteredBlock job first index ∧ enteredBlock job second index) ∨
  match left,right with
  | .inl a,.inl b => sameHistory a b
  | .inr a,.inr b => a = b
  | _,_ => False

/-- The comparison no longer requires agreement on the chosen registration. -/
theorem comparable_histories {Step : Type} (reader : SavedReader) (job : PageJob)
    (left right : TableOutcome Step job) (ready : ∀ block ∈ job.blocks, pairReady job.frame.vertical block)
    (unique : (job.assets.tables.map (·.mark.id)).Nodup) (same : comparableHistories reader job left right) :
    samePageAttempt (recordedAttempt reader job left) (recordedAttempt .spec job right) := by
  rcases same with ⟨index,bad,first,second,one,two⟩ | pair
  · exact same_heading .spec job _ _ index ready bad first second one two
  cases left <;> cases right
  · exact history_blockage reader _ _ _ _ unique pair
  · contradiction
  · contradiction
  · exact pair

/-- A paragraph and three registrations provide an inhabited case with a table failure. -/
def failureJob : PageJob :=
  ⟨notedDocument,notedFrame,[tableFailureBody],(30,60,30),⟨2,by decide⟩,
    {emptyAssets with tables := reversedTables},([],[])⟩

/-- Both searches use the failed table branch of the comparison. -/
private theorem comparable_histories_witness :
    samePageAttempt (recordedAttempt .rust failureJob (.inl firstLineStops : TableOutcome Nat failureJob))
      (recordedAttempt .spec failureJob (.inl firstLineStops)) := by
  apply comparable_histories
  · intro block member
    simp only [failureJob,List.mem_singleton] at member
    subst block
    exact ⟨⟨True.intro,by decide +kernel⟩,by decide +kernel,by intro; contradiction⟩
  · decide +kernel
  · exact Or.inr ⟨by intros; rfl,fun _ => Iff.rfl⟩

/-- The search reports histories on failure and complete groups on success. -/
abbrev HistorySearch (Step : Type) :=
  (job : PageJob) → (List PageAddress → Bool) → TableOutcome Step job

/-- Supply the heading predicate before collecting table failures. -/
def historySearch {Step : Type} (reader : SavedReader) (search : HistorySearch Step)
    (job : PageJob) : TableOutcome Step job :=
  search job (headingWalk reader job.blocks (0,0))

/-- Attribute a refusal after the search has finished. -/
def recordPages {Step : Type} (reader : SavedReader) (search : HistorySearch Step) : PageSearch Step :=
  fun job => recordedAttempt reader job (historySearch reader search job)

/-- A search with no successful line has just its origin and no failed insertions. -/
def historyTrial : HistorySearch Nat :=
  fun job _ =>
    if one : 0 < job.blocks.length then .inl ⟨[],by simp [one],fun _ => [],by simp⟩
    else .inr []

/-- The example records an empty history or completes an empty document. -/
private theorem trial_history (reader : SavedReader) (job : PageJob) :
    comparableHistories reader job (historySearch .spec historyTrial job) (historySearch .spec historyTrial job) := by
  apply Or.inr
  cases historySearch .spec historyTrial job
  · exact ⟨fun _ => Iff.rfl,fun _ => Iff.rfl⟩
  · exact rfl

/-- Apply the heading rule and the registration comparison in the stream. -/
def historyRun {Step : Type} (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (prepare : LinePreparation) (place : LinePlacement)
    (search : HistorySearch Step) (render : PageRendering Step) : List (List UInt8) → Transcript :=
  pageRun reader rows width ideograph prepare place (recordPages reader search) render

/-- Admitted searches need only the original attempts, the shared heading stop or the selected page groups. -/
theorem history_calls {Step : Type} (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (first second : LinePreparation)
    (left right : LinePlacement)
    (inputs : ∀ value, registrationInput rows width value → first value = second value)
    (placed : ∀ value path warning, registrationInput rows width value → chosenLines second value path warning →
      left value path warning = right value path warning)
    (depths : placedHeights (searchedParagraph .spec second right) rows width)
    (before after : HistorySearch Step) (draw output : PageRendering Step)
    (chosen : ∀ job reports, eligiblePage rows width (searchedParagraph .spec second right) job reports →
      comparableHistories reader job (historySearch .spec before job) (historySearch .spec after job))
    (rendered : ∀ job reports groups id, eligiblePage rows width (searchedParagraph .spec second right) job reports →
      historySearch .spec after job = .inr groups → draw job groups reports id = output job groups reports id)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    historyRun reader rows width ideograph first left before draw chunks =
      historyRun .spec rows width (fun _ => false) second right after output parts := by
  apply page_calls reader rows checked _ _ _ _ _ _ inputs placed depths _ _ _ _ _ _ chunks parts bytes
  · intro job reports eligible
    have ready := admitted_pair rows width _ job _ eligible
    have same : headingWalk reader job.blocks (0,0) = headingWalk .spec job.blocks (0,0) := by
      funext path
      exact heading_walk reader _ _ _ _ ready rfl
    simp only [recordPages,historySearch,same]
    exact comparable_histories reader job _ _ ready (eligible_tables rows width _ job _ eligible)
      (chosen job _ eligible)
  · intro job reports groups id eligible selected
    apply rendered job reports groups id eligible
    unfold recordPages at selected
    cases answer : historySearch .spec after job with
    | inl blocked => rw [answer] at selected; contradiction
    | inr paths => rw [answer,recordedAttempt] at selected; exact congrArg Sum.inr (Sum.inr.inj selected)

/-- The example line has a positive depth within the supported range. -/
private theorem history_example_depth (width : Char → Option Char) :
    placedHeights (searchedParagraph .spec exampleBreaks examplePlacement) [] width := by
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

/-- Even a two-message stream may be partitioned in the middle of a field. -/
private theorem history_calls_witness :
    historyRun .haskell [] (fun _ => none) (fun _ => true) exampleBreaks examplePlacement
      historyTrial pageExampleRendering [pageMessages.take 8,pageMessages.drop 8] =
    historyRun .spec [] (fun _ => none) (fun _ => false) exampleBreaks examplePlacement
      historyTrial pageExampleRendering [pageMessages] :=
  history_calls .haskell [] (by decide) _ _ _ _ _ _ (by intros; rfl) (by intros; rfl)
    (history_example_depth _) _ _ _ _ (by intros; apply trial_history) (by intros; rfl) _ _ (by simp)

/-- The calls can share line preparation and placement while using different page searches. -/
theorem history_run {Step : Type} (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (prepare : LinePreparation)
    (place : LinePlacement) (depths : placedHeights (searchedParagraph .spec prepare place) rows width)
    (before after : HistorySearch Step) (draw output : PageRendering Step)
    (chosen : ∀ job reports, eligiblePage rows width (searchedParagraph .spec prepare place) job reports →
      comparableHistories reader job (historySearch .spec before job) (historySearch .spec after job))
    (rendered : ∀ job reports groups id, eligiblePage rows width (searchedParagraph .spec prepare place) job reports →
      historySearch .spec after job = .inr groups → draw job groups reports id = output job groups reports id)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    historyRun reader rows width ideograph prepare place before draw chunks =
      historyRun .spec rows width (fun _ => false) prepare place after output parts := by
  exact history_calls reader rows checked _ _ _ _ _ _ (by intros; rfl) (by intros; rfl)
    depths _ _ _ _ chosen rendered chunks parts bytes

/-- A leading empty chunk preserves both responses. -/
private theorem history_run_witness :
    historyRun .ocaml [] (fun _ => none) (fun _ => true) exampleBreaks examplePlacement
      historyTrial pageExampleRendering [[],pageMessages] =
    historyRun .spec [] (fun _ => none) (fun _ => false) exampleBreaks examplePlacement
      historyTrial pageExampleRendering [pageMessages] :=
  history_run .ocaml [] (by decide) _ _ _ _ (history_example_depth _) _ _ _ _
    (by intros; apply trial_history) (by intros; rfl) _ _ (by simp)

/-- Each reader can supply a separate search and renderer.
All six pairs agree if those computations satisfy the local obligations on admitted jobs. -/
theorem history_pairs {Step : Type} (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool)
    (prepare : LinePreparation) (place : LinePlacement)
    (depths : placedHeights (searchedParagraph .spec prepare place) rows width)
    (search : SavedReader → HistorySearch Step) (render : SavedReader → PageRendering Step)
    (chosen : ∀ reader job reports, eligiblePage rows width (searchedParagraph .spec prepare place) job reports →
      comparableHistories reader job (historySearch .spec (search reader) job) (historySearch .spec (search .spec) job))
    (rendered : ∀ reader job reports groups id, eligiblePage rows width (searchedParagraph .spec prepare place) job reports →
      historySearch .spec (search .spec) job = .inr groups → render reader job groups reports id = render .spec job groups reports id)
    (r h o k : List (List UInt8)) (hsBytes : r.flatten = h.flatten)
    (mlBytes : r.flatten = o.flatten) (rkBytes : r.flatten = k.flatten) :
    sixTranscripts (historyRun .rust rows width ideograph prepare place (search .rust) (render .rust) r)
      (historyRun .haskell rows width ideograph prepare place (search .haskell) (render .haskell) h)
      (historyRun .ocaml rows width ideograph prepare place (search .ocaml) (render .ocaml) o)
      (historyRun .racket rows width ideograph prepare place (search .racket) (render .racket) k) := by
  have all (reader : SavedReader) (parts : List (List UInt8)) (eq : parts.flatten = r.flatten) :=
    history_run reader rows checked width ideograph prepare place depths _ _ _ _ (chosen reader) (rendered reader)
      parts r eq
  rw [all .rust r rfl,all .haskell h hsBytes.symm,all .ocaml o mlBytes.symm,all .racket k rkBytes.symm]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- The four partitions include empty chunks and a division inside a field. -/
private theorem history_pairs_witness :
    sixTranscripts (historyRun .rust [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement historyTrial pageExampleRendering [pageMessages])
      (historyRun .haskell [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement historyTrial pageExampleRendering [pageMessages.take 17,pageMessages.drop 17])
      (historyRun .ocaml [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement historyTrial pageExampleRendering [pageMessages,[]])
      (historyRun .racket [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement historyTrial pageExampleRendering [[],pageMessages]) :=
  history_pairs [] (by decide) (fun _ => some '=') (fun _ => false)
    exampleBreaks examplePlacement (history_example_depth _) (fun _ => historyTrial) (fun _ => pageExampleRendering)
    (by intros; apply trial_history) (by intros; rfl)
    [pageMessages] [pageMessages.take 17,pageMessages.drop 17] [pageMessages,[]] [[],pageMessages]
    (by simp) (by simp) (by simp)

end Jlreq.Wire
