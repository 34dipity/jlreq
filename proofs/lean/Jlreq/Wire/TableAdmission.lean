-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Wire.NoteOverflow

/-!
# Table admission before page search

Every data row must fit an empty column.
The first fragment also needs the complete caption and header above its first data row.
The Rust plan stores tables in anchor order but selects a failure by the original registration number.
Only a document that passes all table checks is eligible for the page search.
-/

namespace Jlreq.Wire

/-- Each caption or header line is subtracted only after its full depth fits. -/
def reserveLines (room : Nat) : List Nat → Option Nat
  | [] => some room
  | line :: rest => if line > room then none else reserveLines (room - line) rest

/-- Repeated checked subtractions implement the same width-independent bound as an unbounded sum.
A large group can fail without computing its sum in a signed coordinate. -/
theorem reserve_lines (lines : List Nat) (room : Nat) :
    reserveLines room lines = if lines.sum ≤ room then some (room - lines.sum) else none := by
  induction lines generalizing room with
  | nil => simp [reserveLines]
  | cons line rest ih =>
    simp only [reserveLines,ih]
    repeat' split
    all_goals simp only [List.sum_cons,reduceCtorEq,Option.some.injEq] at *
    all_goals first | omega | rfl

/-- Both lines are individually representable, but the second does not fit. -/
private theorem reserve_lines_witness :
    reserveLines 2147483647 [2147483647,2147483647] = none :=
  reserve_lines [2147483647,2147483647] 2147483647

/-- The cursor consumes a maximal prefix of whole data rows. -/
def takeRows (free : Nat) : List Nat → Nat × Nat
  | [] => (0,free)
  | row :: rest =>
    if row > free then (0,free)
    else
      let later := takeRows (free - row) rest
      (later.1 + 1,later.2)

/-- A nonempty fragment needs exactly the first data row to fit.
Its depth and the remaining space account for the entire available interval. -/
theorem take_rows (rows : List Nat) (free : Nat) :
    (0 < (takeRows free rows).1 ↔ ∃ first rest, rows = first :: rest ∧ first ≤ free) ∧
    (takeRows free rows).1 ≤ rows.length ∧
    (rows.take (takeRows free rows).1).sum + (takeRows free rows).2 = free ∧
    (rows.drop (takeRows free rows).1).head?.all (fun row => decide ((takeRows free rows).2 < row)) = true := by
  induction rows generalizing free with
  | nil => simp [takeRows]
  | cons row rest ih =>
    by_cases over : row > free
    · simp [takeRows,over,Nat.not_le.mpr over]
    · obtain ⟨_,limit,sum,last⟩ := ih (free - row)
      simp only [takeRows,over,↓reduceIte,List.length_cons,List.take_succ_cons,List.sum_cons,List.drop_succ_cons]
      refine ⟨?_,by omega,by omega,last⟩
      exact ⟨fun _ => ⟨row,rest,rfl,by omega⟩,fun _ => Nat.zero_lt_succ _⟩

/-- The second row would exceed the remaining space by one unit. -/
private theorem take_rows_witness :
    (0 < (takeRows 15 [9,7]).1 ↔ ∃ first rest, [9,7] = first :: rest ∧ first ≤ (15 : Nat)) ∧
    (takeRows 15 [9,7]).1 ≤ [9,7].length ∧
    ([9,7].take (takeRows 15 [9,7]).1).sum + (takeRows 15 [9,7]).2 = 15 ∧
    ([9,7].drop (takeRows 15 [9,7]).1).head?.all (fun row => decide ((takeRows 15 [9,7]).2 < row)) = true :=
  take_rows [9,7] 15

/-- Rust rounds the occupied depth up to a whole number of slots after the last baseline. -/
def tableCells (used em gap : Nat) : Nat :=
  (used + gap - 1) / (em + gap) + 1

/-- The cell count is positive and fits in a signed coordinate even when the numerator needs a wider intermediate. -/
theorem table_cells (used em gap : Nat) (positive : 0 < used) (valid : 0 < em)
    (bounded : used ≤ 2147483647) :
    0 < tableCells used em gap ∧ tableCells used em gap ≤ used ∧ tableCells used em gap ≤ 2147483647 := by
  have step : 0 < em + gap := by omega
  have cell := Nat.mul_le_mul_left used valid
  have spacing := Nat.mul_le_mul_right gap positive
  have bound : (used + gap - 1) / (em + gap) < used := by
    rw [Nat.div_lt_iff_lt_mul step,Nat.mul_add]
    simp only [Nat.mul_one,Nat.one_mul] at cell spacing
    omega
  have atMost : tableCells used em gap ≤ used := bound
  exact ⟨Nat.zero_lt_succ _,atMost,Nat.le_trans atMost bounded⟩

/-- A large default gap does not require another slot for a one-unit fragment. -/
private theorem table_cells_witness :
    0 < tableCells 1 1 2147483647 ∧ tableCells 1 1 2147483647 ≤ 1 ∧
    tableCells 1 1 2147483647 ≤ 2147483647 :=
  table_cells 1 1 2147483647 (by decide) (by decide) (by decide)

/-- Replacing each group by its total preserves the checked free space on the first fragment. -/
theorem reserve_groups (room : Nat) (caption header : List Nat) :
    reserveLines room (caption ++ header) = reserveLines room [caption.sum,header.sum] := by
  rw [reserve_lines,reserve_lines]
  have same : (caption ++ header).sum = [caption.sum,header.sum].sum := by simp
  rw [same]

/-- A caption and two header rows leave nine units for data. -/
private theorem reserve_groups_witness :
    reserveLines 20 ([5,1] ++ [2,3]) = reserveLines 20 [[5,1].sum,[2,3].sum] :=
  reserve_groups 20 [5,1] [2,3]

/-- At slot zero the preceding gap is omitted and both groups are present. -/
def tableStart (room : Nat) (table : PreparedTable) : Option (Nat × Nat) := do
  let free ← reserveLines room [table.caption,table.header]
  let result := takeRows free table.rows
  guard (0 < result.1)
  return (result.1,room - result.2)

/-- An admitted table has a positive width and a nonempty array of indivisible, positive signed depths. -/
def tableInput (table : PreparedTable) : Prop :=
  0 < table.inline ∧ table.inline ≤ 2147483647 ∧ table.rows ≠ [] ∧
  table.rows.all (fun n => decide (0 < n ∧ n ≤ 2147483647)) = true

/-- A two-row example includes both groups and an explicit zero gap. -/
def measuredTable : PreparedTable :=
  ⟨⟨"t","p",0⟩,8,6,5,[9,7],some 0,true,true⟩

/-- The checked prefix is nonempty exactly when both groups fit with a complete data row. -/
theorem first_fragment (room : Nat) (table : PreparedTable) :
    (tableStart room table).isSome = true ↔
    ∃ first rest, table.rows = first :: rest ∧ table.caption + table.header + first ≤ room := by
  have groups : reserveLines room (table.caption :: table.header :: []) =
      if table.caption + table.header ≤ room then some (room - (table.caption + table.header)) else none := by
    rw [reserve_lines,show [table.caption,table.header].sum = table.caption + table.header by simp]
  by_cases fits : table.caption + table.header ≤ room
  · have raw := (take_rows table.rows (room - (table.caption + table.header))).1
    have success : (tableStart room table).isSome = true ↔
        0 < (takeRows (room - (table.caption + table.header)) table.rows).1 := by
      simp only [tableStart,groups,fits,↓reduceIte,bind,Option.bind]
      by_cases takes : 0 < (takeRows (room - (table.caption + table.header)) table.rows).1 <;> simp [guard,takes]
      rfl
    rw [success,raw]
    constructor
    · rintro ⟨first,rest,eq,ok⟩
      exact ⟨first,rest,eq,by omega⟩
    · rintro ⟨first,rest,eq,ok⟩
      exact ⟨first,rest,eq,by omega⟩
  · simp only [tableStart,groups,fits,↓reduceIte,bind,Option.bind,Option.isSome_none]
    exact iff_of_false (by decide) (by rintro ⟨_,_,_,h⟩; omega)

/-- The two groups and exactly one row use the final unit. -/
private theorem first_fragment_witness :
    (tableStart 20 measuredTable).isSome = true ↔
    ∃ first rest, measuredTable.rows = first :: rest ∧ measuredTable.caption + measuredTable.header + first ≤ 20 :=
  first_fragment 20 measuredTable

/-- Every member of the decoded list inherits the bounds of its own input value. -/
private theorem depths_valid (values : List JsonDatum) (rows : List Nat)
    (fields : values.mapM (rowDepth .spec) = some rows) :
    rows.all (fun n => decide (0 < n ∧ n ≤ 2147483647)) = true := by
  induction values generalizing rows with
  | nil => simp at fields; subst rows; rfl
  | cons head tail ih =>
    rw [List.mapM_cons] at fields
    simp only [bind,Option.bind_eq_some_iff,pure,Option.some.injEq] at fields
    obtain ⟨n,raw,rest,parsed,rfl⟩ := fields
    rw [List.all_cons,Bool.and_eq_true]
    exact ⟨decide_eq_true ((row_depth _ _ _).mp raw).2,ih rest parsed⟩

/-- No page operation can observe a missing, empty or malformed list of data rows. -/
private theorem data_nonempty (value : Option JsonDatum) (rows : List Nat)
    (parsed : dataRows .spec value = some rows) :
    rows ≠ [] ∧ rows.all (fun n => decide (0 < n ∧ n ≤ 2147483647)) = true := by
  cases value with
  | none => contradiction
  | some item =>
    cases item <;> try contradiction
    rename_i values
    cases result : values.mapM (rowDepth .spec) with
    | none => simp [dataRows,tableGroup,result] at parsed
    | some data =>
      cases data with
      | nil => simp [dataRows,tableGroup,result,guard] at parsed; contradiction
      | cons row tail =>
        have equal : row :: tail = rows := by simpa [dataRows,tableGroup,result,guard] using parsed
        subst rows
        exact ⟨by simp,depths_valid _ _ result⟩

/-- The successful reader supplies the positive widths and depths used by the Rust table constructor. -/
theorem table_input (reader : SavedReader) (value : JsonDatum) (table : PreparedTable)
    (accepted : readTable reader value = some table) :
    tableInput table := by
  rw [read_table] at accepted
  simp only [readTable,tableParts,bind,Option.bind_eq_some_iff,pure,Option.some.injEq] at accepted
  obtain ⟨_,_,_,_,width,dimension,parts,levels,tail⟩ := accepted
  obtain ⟨_,_,_,_,rows,data,rfl⟩ := levels
  obtain ⟨_,_,_,_,_,_,rfl⟩ := tail
  exact ⟨((row_depth _ _ _).mp dimension).2.1,((row_depth _ _ _).mp dimension).2.2,data_nonempty _ _ data⟩

/-- All displayed choices are on, and both rows use valid positive depths. -/
private theorem table_input_witness : tableInput measuredTable :=
  table_input .rust anchoredTable measuredTable rfl

/-- A successful attachment array has an input witness for each of its rows. -/
private theorem table_items (items : List JsonDatum) (frame : DocumentFrame) (tables : List PreparedTable)
    (parsed : pagedList .spec (notePage frame).isSome
      "a table requires a page" "invalid table" (readTable .spec) items = .ok tables) :
    ∀ table ∈ tables, tableInput table := by
  induction items generalizing tables with
  | nil => simp [pagedList,readAttachments] at parsed; subst tables; simp
  | cons item rest ih =>
    simp only [pagedList,readAttachments,bind,Except.bind,pure,Except.pure] at parsed
    split at parsed <;> try contradiction
    rename_i first found
    split at parsed <;> try contradiction
    rename_i later done
    split at found <;> try contradiction
    split at found <;> try contradiction
    rename_i checked ok
    cases found
    cases parsed
    intro table member
    rcases List.mem_cons.mp member with rfl | tail
    · exact table_input _ _ _ ok
    · exact ih _ done _ tail

/-- Only the actual table array can proceed to the page plan. -/
theorem table_inputs (body : JsonDatum) (frame : DocumentFrame) (assets : Attachments)
    (accepted : readAttachmentsAfterNotes .spec assets.notes body frame = .ok assets) :
    ∀ table ∈ assets.tables, tableInput table := by
  simp only [readAttachmentsAfterNotes,documentTables,bind,Except.bind,pure,Except.pure] at accepted
  split at accepted <;> try contradiction
  split at accepted <;> try contradiction
  rename_i tables parsed
  split at parsed <;> try contradiction
  have eq := congrArg Attachments.tables (Except.ok.inj accepted)
  rw [← eq]
  exact table_items _ _ _ parsed

/-- A single attachment reaches the page admission check. -/
private theorem table_inputs_witness : tableInput measuredTable :=
  table_inputs (.object [("tables".toList,.array [anchoredTable])]) noteFrame
    ⟨[],[],[measuredTable]⟩ rfl measuredTable (by simp)

/-- The page readers all check the target against the set of headings. -/
def tableOnTitle (blocks : List PreparedBlock) (table : PreparedTable) : Bool :=
  blocks.any fun block =>
    block.id == table.mark.target && match block.role with
      | .body => false
      | _ => true

/-- The earlier reference pass rules out a second block with the target identifier. -/
theorem table_target (blocks : List PreparedBlock) (table : PreparedTable)
    (unique : (blocks.map (·.id)).Nodup) (present : markPair table.mark ∈ bodyIndex blocks) :
    tableOnTitle blocks table = false := by
  obtain ⟨entry,known,point⟩ := List.mem_flatMap.mp present
  obtain ⟨source,member,rfl⟩ := List.mem_map.mp known
  rw [reference_entry] at point
  cases role : source.role <;> rw [role] at point <;> try contradiction
  change markPair table.mark ∈ savedClusterStarts source.id source.text at point
  unfold savedClusterStarts at point
  split at point <;> try contradiction
  obtain ⟨cell,_,eq⟩ := List.mem_map.mp point
  have target : source.id = table.mark.target := (Prod.mk.inj eq).1
  apply Bool.eq_false_iff.mpr
  intro found
  obtain ⟨other,seen,hit⟩ := List.any_eq_true.mp found
  obtain ⟨key,bad⟩ := Bool.and_eq_true_iff.mp hit
  obtain ⟨i,left,rfl⟩ := List.mem_iff_getElem.mp member
  obtain ⟨j,right,rfl⟩ := List.mem_iff_getElem.mp seen
  have equal : i = j := by
    apply (unique.getElem_inj (hi := by simpa using left) (hj := by simpa using right)).mp
    rw [List.getElem_map,List.getElem_map]
    exact target.trans (eq_of_beq key).symm
  subst j
  rw [role] at bad
  contradiction

/-- The first cluster of the paragraph is a legal reference point. -/
private theorem table_target_witness : tableOnTitle [markedParagraph] measuredTable = false :=
  table_target [markedParagraph] measuredTable (by simp) (by rw [bodyIndex]; decide +kernel)

/-- Every registration has been decoded and located before it enters the page plan. -/
def locatedTable (blocks : List PreparedBlock) (table : PreparedTable) : Prop :=
  tableInput table ∧ markPair table.mark ∈ bodyIndex blocks ∧ tableOnTitle blocks table = false

/-- A small paginated request stores the table as its only attachment. -/
def tableRequest : JsonDatum := .object [("tables".toList,.array [anchoredTable])]

/-- The table array passed to composition contains only valid nonempty groups and legal body marks. -/
theorem located_tables (body : JsonDatum) (frame : DocumentFrame) (blocks : List PreparedBlock)
    (assets : Attachments) (line : Nat)
    (accepted : readAttachmentsAfterNotes .spec assets.notes body frame = .ok assets)
    (marked : resolvedReferences line frame blocks assets) :
    ∀ table ∈ assets.tables, locatedTable blocks table := by
  intro table used
  have known : markPair table.mark ∈ bodyIndex blocks :=
    marked.2.2.2.2.1 (List.mem_map.mpr ⟨table,used,rfl⟩)
  have unique : (blocks.map (·.id)).Nodup := marked.2.1.sublist (List.sublist_append_left _ _)
  exact ⟨table_inputs _ _ _ accepted table used,known,table_target _ _ unique known⟩

/-- The example has a real table and an ordinary source with two cluster starts. -/
private theorem located_tables_witness : locatedTable [markedParagraph] measuredTable :=
  located_tables tableRequest noteFrame [markedParagraph] ⟨[],[],[measuredTable]⟩ 1 rfl
    ((resolved_references .spec 1 noteFrame [markedParagraph] ⟨[],[],[measuredTable]⟩
      (by simp)).mp rfl) measuredTable (by simp)

/-- Rust checks the mark and a first fragment on an empty cursor.
Haskell sums a singleton prefix, while OCaml and Racket inspect the first row directly. -/
def tableRejected (reader : SavedReader) (blocks : List PreparedBlock)
    (measure room : Nat) (table : PreparedTable) : Bool :=
  let title := tableOnTitle blocks table
  let wide := decide (table.inline > measure)
  let deep := table.rows.any (fun depth => decide (depth > room))
  let excess := fun row => decide (table.caption + table.header + row > room)
  match reader with
  | .rust =>
    let valid := decide (0 < table.inline) && decide (table.inline ≤ measure) &&
      !table.rows.isEmpty && table.rows.all (fun d => decide (0 < d))
    decide (markPair table.mark ∉ bodyIndex blocks) || title || !valid || deep || !(tableStart room table).isSome
  | .haskell => title || wide || deep || excess (table.rows.take 1).sum
  | .ocaml => title || wide || deep || match table.rows with
    | [] => true
    | first :: _ => excess first
  | .racket => title || wide || deep || table.rows.isEmpty || excess (table.rows.headD 0)
  | .spec => wide || deep || table.rows.isEmpty || excess (table.rows.headD 0)

/-- A valid measurement makes all per-row sign checks succeed. -/
private theorem positive_rows (table : PreparedTable) (valid : tableInput table) :
    table.rows.all (fun d => decide (0 < d)) = true := by
  apply List.all_eq_true.mpr
  intro row member
  exact decide_eq_true (of_decide_eq_true (List.all_eq_true.mp valid.2.2.2 row member)).1

/-- For a present first row the checked fragment test is the integer sum comparison. -/
private theorem first_test (room : Nat) (table : PreparedTable) (row : Nat) (rest : List Nat)
    (rows : table.rows = row :: rest) :
    (tableStart room table).isSome = decide (table.caption + table.header + row ≤ room) := by
  apply Bool.eq_iff_iff.mpr
  rw [first_fragment,rows,decide_eq_true_eq]
  simp

/-- Every admitted mark and set of dimensions uses the same inclusive boundaries in the four readers. -/
theorem table_rejected (reader : SavedReader) (blocks : List PreparedBlock) (measure room : Nat)
    (table : PreparedTable) (valid : locatedTable blocks table) :
    tableRejected reader blocks measure room table = tableRejected .spec blocks measure room table := by
  obtain ⟨fields,point,title⟩ := valid
  cases rows : table.rows with
  | nil => exact False.elim (fields.2.2.1 rows)
  | cons first rest =>
    have checked := first_test room table first rest rows
    cases reader <;>
      simp only [tableRejected,checked,title,positive_rows _ fields,fields.1,point]
    all_goals apply Bool.eq_iff_iff.mpr
    all_goals simp [rows]

/-- Both the inline width and the first group are equal to their limits. -/
private theorem table_rejected_witness :
    tableRejected .rust [markedParagraph] 8 20 measuredTable =
      tableRejected .spec [markedParagraph] 8 20 measuredTable :=
  table_rejected .rust _ _ _ _ located_tables_witness

/-- A first fragment must have at least one row and all later rows must fit individually. -/
def tableFits (measure room : Nat) (table : PreparedTable) : Prop :=
  table.inline ≤ measure ∧ table.rows.all (fun row => decide (row ≤ room)) = true ∧
    ∃ first rest, table.rows = first :: rest ∧ table.caption + table.header + first ≤ room

/-- Admission never requires the header and a later row to fit together before search. -/
theorem table_fits (reader : SavedReader) (blocks : List PreparedBlock) (measure room : Nat)
    (table : PreparedTable) (valid : locatedTable blocks table) :
    tableRejected reader blocks measure room table = false ↔ tableFits measure room table := by
  rw [table_rejected _ _ _ _ _ valid]
  unfold tableFits tableRejected
  cases rows : table.rows <;> simp [List.headD,List.any_eq_false,List.all_eq_true,and_assoc]

/-- The second row is inspected even though it would continue on another page. -/
private theorem table_fits_witness :
    tableRejected .haskell [markedParagraph] 8 20 measuredTable = false ↔ tableFits 8 20 measuredTable :=
  table_fits .haskell _ _ _ _ located_tables_witness

/-- The original registration number follows its table into the page plan. -/
abbrev TableEntry := PreparedTable × Nat

/-- Offsets are relative to their body paragraph.
The order of identifiers in the document determines the paragraph index. -/
def tablePosition (ids : List String) (entry : TableEntry) : Nat × Nat :=
  (ids.idxOf entry.1.mark.target,entry.1.mark.byte)

/-- The insertion point follows every existing entry at an equal position. -/
def tableBefore (ids : List String) (earlier later : TableEntry) : Bool :=
  let slot := tablePosition ids earlier
  let key := tablePosition ids later
  decide (slot.1 < key.1 ∨ slot.1 = key.1 ∧ slot.2 ≤ key.2)

/-- The plan inserts at the first strictly greater anchor. -/
def insertTable (ids : List String) (entry : TableEntry) : List TableEntry → List TableEntry
  | [] => [entry]
  | head :: tail =>
    if tableBefore ids head entry then head :: insertTable ids entry tail
    else entry :: head :: tail

/-- Registration order is assigned before the first insertion. -/
def tablePlan (ids : List String) (tables : List PreparedTable) : List TableEntry :=
  tables.zipIdx.foldl (fun plan entry => insertTable ids entry plan) []

/-- Inserting at the end of an equal run preserves every registration exactly once. -/
private theorem insert_perm (ids : List String) (entry : TableEntry) (plan : List TableEntry) :
    (insertTable ids entry plan).Perm (entry :: plan) := by
  induction plan with
  | nil => exact .refl _
  | cons head tail ih =>
    rw [insertTable]
    split
    · exact (ih.cons head).trans (List.Perm.swap _ _ _)
    · exact .refl _

/-- The order relation is transitive for all paragraph indices and byte positions. -/
private theorem table_trans (ids : List String) (a b c : TableEntry)
    (left : tableBefore ids a b = true) (right : tableBefore ids b c = true) :
    tableBefore ids a c = true := by
  simp only [tableBefore,decide_eq_true_eq] at *
  omega

/-- An ordered plan is partitioned at the same mark as the insertion predicate. -/
private theorem insert_sorted (ids : List String) (entry : TableEntry) (plan : List TableEntry)
    (sorted : plan.Pairwise (fun a b => tableBefore ids a b = true)) :
    (insertTable ids entry plan).Pairwise (fun a b => tableBefore ids a b = true) := by
  induction plan with
  | nil => simp [insertTable]
  | cons head tail ih =>
    obtain ⟨earliest,ready⟩ := List.pairwise_cons.mp sorted
    rw [insertTable]
    split
    · rename_i earlier
      refine List.pairwise_cons.mpr ⟨?_,ih ready⟩
      intro other used
      rcases List.mem_cons.mp ((insert_perm ids entry tail).mem_iff.mp used) with rfl | later
      · exact earlier
      · exact earliest _ later
    · rename_i later
      have first : tableBefore ids entry head = true := by
        simp only [tableBefore,decide_eq_true_eq] at *
        omega
      refine List.pairwise_cons.mpr ⟨?_,sorted⟩
      intro other used
      rcases List.mem_cons.mp used with rfl | more
      · exact first
      · exact table_trans _ _ _ _ first (earliest _ more)

/-- An inserted entry follows every existing registration for its own anchor. -/
private theorem insert_ties (ids : List String) (entry : TableEntry) (plan : List TableEntry)
    (key : Nat × Nat) (sorted : plan.Pairwise (fun a b => tableBefore ids a b = true)) :
    (insertTable ids entry plan).filter (fun t => tablePosition ids t == key) =
      (plan ++ [entry]).filter (fun t => tablePosition ids t == key) := by
  let keep := fun t => tablePosition ids t == key
  induction plan with
  | nil => rfl
  | cons head tail ih =>
    obtain ⟨earliest,ready⟩ := List.pairwise_cons.mp sorted
    rw [insertTable]
    split
    · simp only [List.cons_append,List.filter_cons,ih ready]
    · rename_i later
      by_cases matchesKey : tablePosition ids entry = key
      · have none : (head :: tail).filter keep = [] := by
          apply List.filter_eq_nil_iff.mpr
          intro another used equal
          have same : tablePosition ids another = tablePosition ids entry :=
            (eq_of_beq equal).trans matchesKey.symm
          have before : tableBefore ids head another = true := by
            rcases List.mem_cons.mp used with rfl | laterEntry
            · simp [tableBefore]
            · exact earliest _ laterEntry
          apply later
          simpa only [tableBefore,same] using before
        have selected : keep entry = true := beq_iff_eq.mpr matchesKey
        rw [List.filter_append,List.filter_cons_of_pos selected]
        change entry :: (head :: tail).filter keep = (head :: tail).filter keep ++ [entry].filter keep
        rw [none]
        simp [keep,matchesKey]
      · rw [List.filter_append,List.filter_cons_of_neg]
        · simp [matchesKey]
        · simpa using matchesKey

/-- Carry the order and multiplicity invariants through any remaining suffix of registrations. -/
private theorem register_tables (ids : List String) (entries plan : List TableEntry) (key : Nat × Nat)
    (sorted : plan.Pairwise (fun a b => tableBefore ids a b = true)) :
    let result := entries.foldl (fun acc t => insertTable ids t acc) plan
    result.Perm (plan ++ entries) ∧
    result.Pairwise (fun a b => tableBefore ids a b = true) ∧
    result.filter (fun t => tablePosition ids t == key) =
      (plan ++ entries).filter (fun t => tablePosition ids t == key) := by
  induction entries generalizing plan with
  | nil => simp [sorted]
  | cons head rest ih =>
    obtain ⟨perm,order,ties⟩ := ih _ (insert_sorted ids head plan sorted)
    have move : (insertTable ids head plan).Perm (plan ++ [head]) := by
      exact (insert_perm _ _ _).trans (List.perm_append_comm (l₁ := [head]) (l₂ := plan))
    refine ⟨?_,order,?_⟩
    · simpa only [List.foldl_cons,List.append_assoc,List.singleton_append] using perm.trans (move.append_right rest)
    · change (List.foldl _ (insertTable ids head plan) rest).filter _ = _
      rw [ties,List.filter_append,insert_ties _ _ _ _ sorted,← List.filter_append]
      simp

/-- Stable anchor order keeps both the original numbers and every tie in input order. -/
theorem table_order (ids : List String) (tables : List PreparedTable) (key : Nat × Nat) :
    (tablePlan ids tables).Perm tables.zipIdx ∧
    (tablePlan ids tables).Pairwise (fun a b => tableBefore ids a b = true) ∧
    (tablePlan ids tables).filter (fun t => tablePosition ids t == key) =
      tables.zipIdx.filter (fun t => tablePosition ids t == key) := by
  exact register_tables ids tables.zipIdx [] key .nil

/-- Two entries have equal anchors and follow an item that moves to the end. -/
def reversedTables : List PreparedTable :=
  [{measuredTable with mark := ⟨"x","p",3⟩,inline := 12},measuredTable,
    {measuredTable with mark := ⟨"y","p",0⟩}]

/-- Both equal entries stay in order after they move ahead of the first registration. -/
private theorem table_order_witness :
    (tablePlan ["p"] reversedTables).Perm reversedTables.zipIdx ∧
    (tablePlan ["p"] reversedTables).Pairwise (fun a b => tableBefore ["p"] a b = true) ∧
    (tablePlan ["p"] reversedTables).filter (fun t => tablePosition ["p"] t == (0,0)) =
      reversedTables.zipIdx.filter (fun t => tablePosition ["p"] t == (0,0)) :=
  table_order _ _ _

/-- Rust returns the smallest registration among rejected tables, independently of anchor order. -/
def failedRegistration (rejected : PreparedTable → Bool) (plan : List TableEntry) : Option Nat :=
  let bad := plan.filter fun entry => rejected entry.1
  (bad.map Prod.snd).min?

/-- The least available number depends only on the registered values. -/
private theorem registration_minimum (left right : List Nat) (perm : left.Perm right) :
    left.min? = right.min? := by
  apply Option.ext
  intro index
  simp only [List.min?_eq_some_iff,perm.mem_iff]

/-- The comparison of registration numbers ignores the position of their marks. -/
theorem failed_registration (ids : List String) (tables : List PreparedTable) (rejected : PreparedTable → Bool) :
    failedRegistration rejected (tablePlan ids tables) = failedRegistration rejected tables.zipIdx := by
  exact registration_minimum _ _ (((table_order ids tables (0,0)).1.filter _).map _)

/-- All three fail, including the last entry in the ordered plan. -/
private theorem failed_registration_witness :
    failedRegistration (fun t => decide (t.inline > 7)) (tablePlan ["p"] reversedTables) =
      failedRegistration (fun t => decide (t.inline > 7)) reversedTables.zipIdx :=
  failed_registration _ _ _

/-- A suffix contains no numbers earlier than its first registration. -/
private theorem number_bound (tables : List PreparedTable) (start : Nat) (rejected : PreparedTable → Bool)
    (n : Nat) (stored : n ∈ ((tables.zipIdx start).filter (fun t => rejected t.1)).map Prod.snd) :
    start ≤ n := by
  obtain ⟨⟨t,k⟩,used,eq⟩ := List.mem_map.mp stored
  subst n
  exact (List.mem_zipIdx (List.mem_filter.mp used).1).1

/-- Looking up the least failed registration in the original suffix yields its first failed table. -/
private theorem registered_failure (tables : List PreparedTable) (start : Nat)
    (rejected : PreparedTable → Bool) :
    (failedRegistration rejected (tables.zipIdx start)).bind (fun i => tables[i - start]?) =
      tables.find? rejected := by
  induction tables generalizing start with
  | nil => rfl
  | cons head tail ih =>
    rw [List.zipIdx_cons]
    by_cases bad : rejected head = true
    · have earliest : failedRegistration rejected ((head,start) :: tail.zipIdx (start+1)) = some start := by
        simp only [failedRegistration,List.filter_cons,bad,↓reduceIte,List.map_cons]
        refine List.min?_eq_some_iff.mpr ⟨by simp,?_⟩
        intro index used
        rcases List.mem_cons.mp used with rfl | more
        · exact Nat.le_refl _
        · exact Nat.le_of_succ_le (number_bound _ _ _ _ more)
      rw [earliest,List.find?_cons_of_pos bad]
      simp
    · have skip : failedRegistration rejected ((head,start) :: tail.zipIdx (start+1)) =
          failedRegistration rejected (tail.zipIdx (start+1)) := by simp [failedRegistration,bad]
      rw [skip,List.find?_cons_of_neg bad,← ih (start+1)]
      cases hit : failedRegistration rejected (tail.zipIdx (start+1)) with
      | none => rfl
      | some index =>
        have later := number_bound tail (start+1) rejected index (List.min?_eq_some_iff.mp hit).1
        change (head :: tail)[index - start]? = tail[index - (start+1)]?
        rw [show index - start = index - (start+1) + 1 by omega,List.getElem?_cons_succ]

/-- Registration lookup on an anchor-sorted plan implements first failure in declaration order. -/
theorem registration_lookup (ids : List String) (tables : List PreparedTable) (rejected : PreparedTable → Bool) :
    (failedRegistration rejected (tablePlan ids tables)).bind (fun i => tables[i]?) =
      tables.find? rejected := by
  rw [failed_registration]
  exact registered_failure tables 0 rejected

/-- The first table appears last at placement but wins on refusal. -/
private theorem registration_lookup_witness :
    (failedRegistration (fun t => decide (t.inline > 7)) (tablePlan ["p"] reversedTables)).bind
      (fun i => reversedTables[i]?) =
      reversedTables.find? (fun t => decide (t.inline > 7)) :=
  registration_lookup _ _ _

/-- The example changes the order and the selected registration is still zero. -/
private theorem first_registered_example :
    (tablePlan ["p"] reversedTables).map Prod.snd = [1,2,0] ∧
    failedRegistration (fun t => decide (t.inline > 7)) (tablePlan ["p"] reversedTables) = some 0 := by
  exact ⟨rfl,rfl⟩

/-- Haskell selects the head of a filtered list.
OCaml and Racket search the input directly, while Rust looks up a registration number. -/
def failedTable (reader : SavedReader) (blocks : List PreparedBlock) (measure room : Nat)
    (tables : List PreparedTable) : Option PreparedTable :=
  let rejected := tableRejected reader blocks measure room
  match reader with
  | .rust => (failedRegistration rejected (tablePlan (blocks.map (·.id)) tables)).bind (fun i => tables[i]?)
  | .haskell => (tables.filter rejected).head?
  | _ => tables.find? rejected

/-- All selection strategies use the same input predicate on a decoded document. -/
theorem failed_table (reader : SavedReader) (blocks : List PreparedBlock) (measure room : Nat)
    (tables : List PreparedTable) (valid : ∀ entry ∈ tables, locatedTable blocks entry) :
    failedTable reader blocks measure room tables = tables.find? (tableRejected .spec blocks measure room) := by
  have chosen : failedTable reader blocks measure room tables =
      tables.find? (tableRejected reader blocks measure room) := by
    cases reader <;> simp [failedTable,registration_lookup,List.head?_filter]
  rw [chosen,← List.head?_filter,← List.head?_filter]
  exact congrArg List.head? (List.filter_congr (fun table used => table_rejected _ _ _ _ _ (valid table used)))

/-- All registered examples refer to real positions, with distinct identifiers. -/
private theorem reversed_located : ∀ entry ∈ reversedTables, locatedTable [markedParagraph] entry := by
  intro entry used
  simp only [reversedTables,List.mem_cons,List.not_mem_nil,or_false] at used
  rcases used with rfl | rfl | rfl <;> unfold locatedTable tableInput <;> decide +kernel

/-- Three failed registrations expose the difference between anchor and declaration order. -/
private theorem failed_table_witness :
    failedTable .rust [markedParagraph] 7 20 reversedTables =
      reversedTables.find? (tableRejected .spec [markedParagraph] 7 20) :=
  failed_table .rust _ _ _ _ reversed_located

/-- The first failing item has a passing input prefix and may have arbitrary successors. -/
theorem first_failed_table (reader : SavedReader) (blocks : List PreparedBlock) (measure room : Nat)
    (tables : List PreparedTable) (valid : ∀ entry ∈ tables, locatedTable blocks entry)
    (table : PreparedTable) :
    failedTable reader blocks measure room tables = some table ↔
    ∃ prior later, tables = prior ++ table :: later ∧
      prior.all (fun item => !tableRejected .spec blocks measure room item) = true ∧
      ¬ tableFits measure room table := by
  rw [failed_table _ _ _ _ _ valid,List.find?_eq_some_iff_append]
  constructor
  · rintro ⟨bad,prior,later,split,pass⟩
    have used : table ∈ tables := by rw [split]; simp
    refine ⟨prior,later,split,List.all_eq_true.mpr pass,?_⟩
    intro fits
    rw [(table_fits .spec _ _ _ _ (valid _ used)).mpr fits] at bad
    contradiction
  · rintro ⟨prior,later,split,pass,bad⟩
    have used : table ∈ tables := by rw [split]; simp
    refine ⟨?_,prior,later,split,List.all_eq_true.mp pass⟩
    cases ok : tableRejected .spec blocks measure room table with
    | true => rfl
    | false => exact False.elim (bad ((table_fits .spec _ _ _ _ (valid _ used)).mp ok))

/-- A narrower limit rejects the first registration even though its anchor is last. -/
private theorem first_failed_table_witness :
    let table := {measuredTable with mark := ⟨"x","p",3⟩,inline := 12}
    failedTable .racket [markedParagraph] 8 20 reversedTables = some table ↔
    ∃ prior later, reversedTables = prior ++ table :: later ∧
      prior.all (fun item => !tableRejected .spec [markedParagraph] 8 20 item) = true ∧
      ¬ tableFits 8 20 table :=
  first_failed_table .racket _ _ _ _ reversed_located _

/-- Page search can start only when every individual check has succeeded. -/
theorem tables_clear (reader : SavedReader) (blocks : List PreparedBlock) (measure room : Nat)
    (tables : List PreparedTable) (valid : ∀ entry ∈ tables, locatedTable blocks entry) :
    failedTable reader blocks measure room tables = none ↔
      tables.all (fun table => !tableRejected .spec blocks measure room table) = true := by
  rw [failed_table _ _ _ _ _ valid,List.find?_eq_none,List.all_eq_true]
  simp

/-- The same three tables pass once the column is wide enough. -/
private theorem tables_clear_witness :
    failedTable .ocaml [markedParagraph] 12 20 reversedTables = none ↔
      reversedTables.all (fun table => !tableRejected .spec [markedParagraph] 12 20 table) = true :=
  tables_clear .ocaml _ _ _ _ reversed_located

/-- The layout refusal is distinct from an invalid table in a malformed request. -/
def tableCode : String := "layout.table-does-not-fit"

/-- The table identifier and an empty range are returned independently of the anchor offset. -/
def tableProblem (reader : SavedReader) (table : PreparedTable) : String × ParagraphFailure :=
  match reader with
  | .rust => (table.mark.id,"layout.table-does-not-fit",0,0)
  | .haskell => (table.mark.id,tableCode,(0,0))
  | .ocaml | .racket | .spec => (table.mark.id,tableCode,0,0)

/-- All paths preserve the failed identifier while setting both endpoints to zero. -/
theorem table_problem (reader : SavedReader) (table : PreparedTable) :
    tableProblem reader table = (table.mark.id,tableCode,0,0) := by
  cases reader <;> rfl

/-- A reference to the second cluster has a nonzero byte offset. -/
private theorem table_problem_witness :
    tableProblem .rust {measuredTable with mark := ⟨"x","p",3⟩} = ("x",tableCode,0,0) :=
  table_problem .rust {measuredTable with mark := ⟨"x","p",3⟩}

/-- An impossible table blocks page search, but a valid list reaches the original continuation unchanged. -/
def tableAnswer (reader : SavedReader) (next : OrderedContent) : OrderedContent :=
  fun areas reports route points assets styles line id input =>
    let proceed := fun (_ : Unit) => next areas reports route points assets styles line id input
    match route,input with
    | .paginated size _,.document body frame blocks =>
      let depth := columnRoom reader body frame.vertical size
      match failedTable reader blocks frame.measure depth assets.tables with
      | some table =>
        let problem := tableProblem reader table
        .inr (documentFailure reader id problem.1 problem.2)
      | none => proceed ()
    | _,_ => proceed ()

/-- Equal responses on the remaining page domain suffice for equality of the complete table check. -/
theorem table_answer (reader : SavedReader) (body : JsonDatum) (frame : DocumentFrame)
    (size : GridSize) (columns : Fin 2147483648) (blocks : List PreparedBlock) (areas : OrderedNotes)
    (reports : List JsonDatum) (points : List (Option Nat)) (assets : Attachments) (line : Nat)
    (id : String) (before after : OrderedContent) (fields : readFrame .spec body = .ok frame)
    (page : frame.grid = .page size columns)
    (valid : ∀ table ∈ assets.tables, locatedTable blocks table)
    (pages : (∀ table ∈ assets.tables, tableFits size.2.2 (bodyExtent frame.vertical size) table) →
      before areas reports (.paginated size columns) points assets
        (blockStyles .spec (.document body frame blocks)) line id (.document body frame blocks) =
      after areas reports (.paginated size columns) points assets
        (blockStyles .spec (.document body frame blocks)) line id (.document body frame blocks)) :
    tableAnswer reader before areas reports (.paginated size columns) points assets
        (blockStyles .spec (.document body frame blocks)) line id (.document body frame blocks) =
    tableAnswer .spec after areas reports (.paginated size columns) points assets
        (blockStyles .spec (.document body frame blocks)) line id (.document body frame blocks) := by
  obtain ⟨width,room,_⟩ := column_room reader _ _ _ _ fields page
  simp only [tableAnswer,width,room,(column_room .spec _ _ _ _ fields page).2.1,table_problem,
    failed_table reader _ _ _ _ valid,failed_table .spec _ _ _ _ valid]
  cases hit : assets.tables.find? (tableRejected .spec blocks size.2.2 (bodyExtent frame.vertical size)) with
  | none =>
    apply pages
    intro table used
    have passed := (tables_clear .spec blocks size.2.2 (bodyExtent frame.vertical size) assets.tables valid).mp hit
    apply (table_fits .spec _ _ _ _ (valid table used)).mp
    simpa using List.all_eq_true.mp passed table used
  | some entry => exact congrArg Sum.inr (limit_record reader id entry.mark.id (tableCode,0,0)).2

/-- The vertical body is eight units deep, while the table requires twenty. -/
def tablePage : JsonDatum :=
  .object [("writing_mode".toList,.text "vertical-rl".toList),("page".toList,noteField "page" noteDocument),
    ("blocks".toList,.array [notedBlock]),("tables".toList,.array [anchoredTable])]

/-- The request reaches table validation without relying on a prior failure or an empty body. -/
theorem table_domain (compose : ParagraphEngine) :
    registeredDomain [] (fun _ => none) compose (8,47,32) ⟨1,by decide⟩ [none]
      ⟨[],[],[measuredTable]⟩ 1 (.document tablePage overflowFrame [overflowBody]) [] := by
  have well : wireDomain tablePage = true := by
    simp [tablePage,noteDocument,adjacentBand,notedBlock,markedNote,anchoredTable,noteField,noteMember,memberValue,
      wireDomain,boundedDatum,integerValues,uniqueKeys,keyCount] <;> decide +kernel
  refine ⟨⟨⟨⟨⟨⟨⟨⟨well,rfl,rfl⟩,rfl⟩,rfl⟩,?_⟩,trivial,?_⟩,rfl,by simp,rfl⟩,?_⟩,rfl,by simp⟩
  · exact (resolved_references .spec 1 overflowFrame [overflowBody] ⟨[],[],[measuredTable]⟩
      (by simp)).mp rfl
  · have validated : pagePreflight .spec [] overflowBody.text = none := by decide +kernel
    have point : callerOffset .spec [] (fun _ => none) (fun _ => false) overflowBody.text = none := by decide +kernel
    simp only [selectLayout,document_build_order,deferred_builders,List.map_cons,List.map_nil,
      List.cons_append,List.nil_append,List.findSome?,show appendixPairs [] = [] from rfl,validated,
      point,bind,Except.bind,pure,Except.pure]
    rfl
  · intro job used
    have same : job = (overflowBody,none) := by simpa using used
    subst job
    exact ⟨rfl,rfl,by intro h; contradiction⟩

/-- The ordinary paragraph supplies the table mark. -/
private theorem table_domain_witness :
    registeredDomain [] (fun _ => none) (fun _ => .ok composedExample) (8,47,32) ⟨1,by decide⟩ [none]
      ⟨[],[],[measuredTable]⟩ 1 (.document tablePage overflowFrame [overflowBody]) [] :=
  table_domain _

/-- The real table cannot fit an empty column. -/
private theorem short_column :
    ∀ table ∈ [measuredTable], locatedTable [overflowBody] table := by
  have checked := table_domain_witness
  exact located_tables tablePage overflowFrame [overflowBody] ⟨[],[],[measuredTable]⟩ 1
    checked.1.1.1.1.1.2 checked.1.1.1.1.2

/-- The table check itself selects the refusal for every reader. -/
private theorem short_column_refusal (reader : SavedReader) :
    failedTable reader [overflowBody] 32 8 [measuredTable] = some measuredTable := by
  rw [failed_table _ _ _ _ _ short_column]
  rfl

/-- The original table produces a refusal before the shared continuation. -/
private theorem table_answer_witness :
    let input := BlockRequest.document tablePage overflowFrame [overflowBody]
    let route := LayoutRoute.paginated (8,47,32) ⟨1,by decide⟩
    let assets : Attachments := ⟨[],[],[measuredTable]⟩
    tableAnswer .rust areaMarker ([],[]) [] route [none] assets
        (blockStyles .spec input) 1 "n" input =
    tableAnswer .spec areaMarker ([],[]) [] route [none] assets
        (blockStyles .spec input) 1 "n" input :=
  table_answer .rust tablePage overflowFrame (8,47,32) ⟨1,by decide⟩ [overflowBody] ([],[]) [] [none]
    ⟨[],[],[measuredTable]⟩ 1 "n" areaMarker areaMarker rfl rfl short_column (by intros; rfl)

/-- A complete paginated envelope for the short column. -/
def tableMessages : List UInt8 :=
  (compactJson .spec (.object [
    ("id".toList,.text ['n']),("protocol".toList,.text "jlreq.conformance.document/1".toList),
    ("spec".toList,.text "jlreq-2020-08-11+unicode-17.0.0".toList),
    ("request".toList,tablePage)])).toUTF8.data.toList ++ [10]

/-- Check all tables before starting the search for page breaks. -/
def tableRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (prepare : LinePreparation) (place : LinePlacement)
    (pages : OrderedContent) : List (List UInt8) → Transcript :=
  overflowRun reader rows width ideograph prepare place (tableAnswer reader pages)

/-- The remaining page computation needs only documents with valid notes and tables.
The assumptions on line placement apply only to successful compositions. -/
theorem table_calls (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (first second : LinePreparation)
    (left right : LinePlacement)
    (inputs : ∀ value, registrationInput rows width value → first value = second value)
    (placed : ∀ value path warning, registrationInput rows width value → chosenLines second value path warning →
      left value path warning = right value path warning)
    (depths : placedHeights (searchedParagraph .spec second right) rows width)
    (before after : OrderedContent)
    (pages : ∀ size columns points assets line id body frame blocks notes,
      registeredDomain rows width (searchedParagraph .spec second right) size columns points assets line
        (.document body frame blocks) notes →
      fittingNotes body frame size (orderNotes .spec (blocks.map (·.id)) notes) →
      (∀ table ∈ assets.tables, tableFits size.2.2 (bodyExtent frame.vertical size) table) →
      before (orderNotes .spec (blocks.map (·.id)) notes) (noteReports .spec notes)
        (.paginated size columns) points assets (blockStyles .spec (.document body frame blocks))
        line id (.document body frame blocks) =
      after (orderNotes .spec (blocks.map (·.id)) notes) (noteReports .spec notes)
        (.paginated size columns) points assets (blockStyles .spec (.document body frame blocks))
        line id (.document body frame blocks))
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    tableRun reader rows width ideograph first left before chunks =
      tableRun .spec rows width (fun _ => false) second right after parts := by
  apply overflow_calls reader rows checked _ _ _ _ _ _ inputs placed depths _ _ _ chunks parts bytes
  intro size columns points assets line id body frame blocks notes valid fits
  have decoded : readAttachmentsAfterNotes .spec assets.notes body frame = .ok assets :=
    valid.1.1.1.1.1.2
  have resolved : resolvedReferences line frame blocks assets := valid.1.1.1.1.2
  exact table_answer reader body frame size columns blocks _ _ points assets line id before after
    valid.1.1.1.1.1.1.1.2.1 valid.1.1.2.1 (located_tables _ _ _ _ _ decoded resolved)
    (pages size columns points assets line id body frame blocks notes valid fits)

/-- The sample layout is nonempty and has a positive bounded depth. -/
private theorem table_example_depth (width : Char → Option Char) :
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

/-- The message can be split inside the leading field. -/
private theorem table_calls_witness :
    tableRun .haskell [] (fun _ => none) (fun _ => false) exampleBreaks examplePlacement
      areaMarker [tableMessages.take 8,tableMessages.drop 8] =
    tableRun .spec [] (fun _ => none) (fun _ => false) exampleBreaks examplePlacement
      areaMarker [tableMessages] :=
  table_calls .haskell [] (by decide) _ _ _ _ _ _ (by intros; rfl) (by intros; rfl)
    (table_example_depth _) _ _ (by intros; rfl) _ _ (by simp)

/-- The shared placement has positive bounded depths for the note lines it produces. -/
theorem table_run (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (prepare : LinePreparation)
    (place : LinePlacement)
    (depths : placedHeights (searchedParagraph .spec prepare place) rows width)
    (pages : OrderedContent)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    tableRun reader rows width ideograph prepare place pages chunks =
      tableRun .spec rows width (fun _ => false) prepare place pages parts := by
  exact table_calls reader rows checked _ _ _ _ _ _ (by intros; rfl) (by intros; rfl)
    depths _ _ (by intros; rfl) chunks parts bytes

/-- An empty leading chunk leaves the final result intact. -/
private theorem table_run_witness :
    tableRun .ocaml [] (fun _ => none) (fun _ => true) exampleBreaks examplePlacement
      areaMarker [[],tableMessages] =
    tableRun .spec [] (fun _ => none) (fun _ => false) exampleBreaks examplePlacement
      areaMarker [tableMessages] :=
  table_run .ocaml [] (by decide) _ _ _ _ (table_example_depth _) _ _ _ (by simp)

/-- The six comparisons use common line preparation, placement and page search after table admission. -/
theorem table_pairs (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool)
    (prepare : LinePreparation) (place : LinePlacement)
    (depths : placedHeights (searchedParagraph .spec prepare place) rows width)
    (next : OrderedContent) (r h o k : List (List UInt8))
    (hsBytes : r.flatten = h.flatten) (mlBytes : r.flatten = o.flatten) (rkBytes : r.flatten = k.flatten) :
    sixTranscripts (tableRun .rust rows width ideograph prepare place next r)
      (tableRun .haskell rows width ideograph prepare place next h)
      (tableRun .ocaml rows width ideograph prepare place next o)
      (tableRun .racket rows width ideograph prepare place next k) := by
  rw [table_run .rust rows checked _ _ _ _ depths _ r r rfl,table_run .haskell rows checked _ _ _ _ depths _ h r hsBytes.symm,
    table_run .ocaml rows checked _ _ _ _ depths _ o r mlBytes.symm,table_run .racket rows checked _ _ _ _ depths _ k r rkBytes.symm]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- Each reader receives the table across different byte partitions. -/
private theorem table_pairs_witness :
    sixTranscripts (tableRun .rust [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement areaMarker [tableMessages])
      (tableRun .haskell [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement areaMarker [tableMessages.take 17,tableMessages.drop 17])
      (tableRun .ocaml [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement areaMarker [tableMessages,[]])
      (tableRun .racket [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement areaMarker [[],tableMessages]) :=
  table_pairs [] (by decide) (fun _ => some '=') (fun _ => false)
    exampleBreaks examplePlacement (table_example_depth _) areaMarker [tableMessages] [tableMessages.take 17,tableMessages.drop 17]
    [tableMessages,[]] [[],tableMessages] (by simp) (by simp) (by simp)

end Jlreq.Wire
