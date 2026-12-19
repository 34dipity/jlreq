-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Wire.NoteAdmission

/-!
# Stable reference order of note lines

The primary key is the position of the target block in the document.
The secondary key is the byte offset in that block.
A stable sort preserves the input order of notes and the position of each line in its note.
These keys determine placement order independently of the order of warnings.
-/

namespace Jlreq.Wire

/-- A placed line retains its original note, including the target and the source text. -/
abbrev NoteLine := PreparedNote × OutputLine

/-- The body index and the byte offset within that body. -/
abbrev NotePosition := Nat × Nat

/-- The name is resolved before sorting. -/
def notePosition (ids : List String) (row : NoteLine) : NotePosition :=
  (ids.idxOf row.1.target,row.1.byte)

/-- The relation is nonstrict, including on ties between two lines of a single note. -/
def positionLE (key : NoteLine → NotePosition) (a b : NoteLine) : Bool :=
  decide ((key a).1 < (key b).1 ∨ ((key a).1 = (key b).1 ∧ (key a).2 ≤ (key b).2))

/-- Transitivity holds without requiring the keys to be distinct. -/
private theorem position_trans (key : NoteLine → NotePosition) (a b c : NoteLine) :
    positionLE key a b = true → positionLE key b c = true → positionLE key a c = true := by
  simp only [positionLE,decide_eq_true_eq]
  omega

/-- A byte offset is compared only after resolving the target block. -/
private theorem position_total (key : NoteLine → NotePosition) (a b : NoteLine) :
    (positionLE key a b || positionLE key b a) = true := by
  simp only [positionLE,Bool.or_eq_true,decide_eq_true_eq]
  omega

/-- A run of tied rows keeps the exact original sequence of lines. -/
def tiedRows (key : NoteLine → NotePosition) (atKey : NotePosition) (items : List NoteLine) : List NoteLine :=
  items.filter fun row => key row == atKey

/-- Stability follows from the sublist property and preservation of multiplicities. -/
theorem stable_note_rows (key : NoteLine → NotePosition) (atKey : NotePosition) (items : List NoteLine) :
    tiedRows key atKey (items.mergeSort (positionLE key)) = tiedRows key atKey items := by
  let keep := fun row => key row == atKey
  have same : ∀ row ∈ items.filter keep, key row = atKey :=
    fun _ h => beq_iff_eq.mp (List.mem_filter.mp h).2
  have together : (items.filter keep).Pairwise (fun a b => positionLE key a b = true) := by
    have any (xs : List NoteLine) : xs.Pairwise (fun _ _ => True) := by
      induction xs with
      | nil => exact .nil
      | cons _ _ ih => exact .cons (by intros; trivial) ih
    exact (any _).imp_of_mem (fun p q _ => by simp [positionLE,same _ p,same _ q])
  have ordered := List.sublist_mergeSort (position_trans key) (position_total key) together List.filter_sublist
  have kept := ordered.filter keep
  rw [List.filter_eq_self.mpr (fun a h => (List.mem_filter.mp h).2)] at kept
  exact (kept.eq_of_length ((List.mergeSort_perm items _).filter keep).length_eq.symm).symm

/-- An ordinary note with the selected identifier, target and byte position. -/
def rowAt (id target : String) (byte : Nat) : NoteLine :=
  ({placedSide with block := { placedSide.block with id },target,byte},outputLineExample)

/-- The relative order of both tied entries survives a move ahead of a later paragraph. -/
private theorem stable_note_rows_witness :
    let key := notePosition ["z","a"]
    let rows := [rowAt "late" "a" 0,rowAt "x" "z" 3,rowAt "y" "z" 3]
    tiedRows key (0,3) (rows.mergeSort (positionLE key)) = tiedRows key (0,3) rows :=
  stable_note_rows _ _ _

/-- A nonempty list has a first row in its own group. -/
private theorem head_present (key : NoteLine → NotePosition) (x : NoteLine) (xs : List NoteLine) :
    x ∈ tiedRows key (key x) (x :: xs) := by
  simp [tiedRows]

/-- The leading key is no greater than the key of any row, including the first. -/
private theorem head_before (key : NoteLine → NotePosition) (x : NoteLine) (xs : List NoteLine)
    (ordered : (x :: xs).Pairwise (fun a b => positionLE key a b = true)) (y : NoteLine)
    (present : y ∈ x :: xs) : positionLE key x y = true := by
  rcases List.mem_cons.mp present with rfl | later
  · simp [positionLE]
  · exact (List.pairwise_cons.mp ordered).1 _ later

/-- Ordered rows with identical groups at every key agree as lists, including on duplicate rows. -/
theorem note_order_unique (key : NoteLine → NotePosition) (left right : List NoteLine)
    (first : left.Pairwise (fun a b => positionLE key a b = true))
    (second : right.Pairwise (fun a b => positionLE key a b = true))
    (ties : ∀ pos, tiedRows key pos left = tiedRows key pos right) :
    left = right := by
  induction left generalizing right with
  | nil =>
    cases right with
    | nil => rfl
    | cons y ys =>
      have h := head_present key y ys
      rw [← ties] at h
      contradiction
  | cons x xs ih =>
    cases right with
    | nil =>
      have h := head_present key x xs
      rw [ties] at h
      contradiction
    | cons y ys =>
      have yIn := head_present key y ys
      have xIn := head_present key x xs
      rw [← ties] at yIn
      rw [ties] at xIn
      have xy := head_before key x xs first y (List.mem_filter.mp yIn).1
      have yx := head_before key y ys second x (List.mem_filter.mp xIn).1
      have same : key x = key y := by
        simp only [positionLE,decide_eq_true_eq] at xy yx
        exact Prod.ext (by omega) (by omega)
      have leading := ties (key x)
      simp only [tiedRows,List.filter_cons,← same,beq_self_eq_true,↓reduceIte,List.cons.injEq] at leading
      obtain ⟨rfl,_⟩ := leading
      have rest : ∀ pos, tiedRows key pos xs = tiedRows key pos ys := by
        intro pos
        have groups := ties pos
        cases eq : key x == pos <;> simpa [tiedRows,List.filter_cons,eq] using groups
      exact congrArg (x :: ·) (ih ys (List.pairwise_cons.mp first).2 (List.pairwise_cons.mp second).2 rest)

/-- Distinct identifiers at one byte are not interchangeable. -/
private theorem note_order_unique_witness :
    let rows := [rowAt "x" "z" 3,rowAt "y" "z" 3]
    (rowAt "other" "a" 0 :: rows).filter (fun row => row.1.target == "z") = rows :=
  note_order_unique (notePosition ["z","a"]) _ _ (by decide) (by decide) (by intro; rfl)

/-- The same relative order survives the separation of ordinary notes from parallel notes. -/
theorem sorted_note_filter (key : NoteLine → NotePosition) (keep : NoteLine → Bool) (items : List NoteLine) :
    (items.mergeSort (positionLE key)).filter keep = (items.filter keep).mergeSort (positionLE key) := by
  have sorted := List.pairwise_mergeSort (position_trans key) (position_total key)
  refine note_order_unique key _ _ ((sorted items).sublist List.filter_sublist) (sorted _) ?_
  intro pos
  rw [stable_note_rows]
  have commute (xs : List NoteLine) :
      tiedRows key pos (xs.filter keep) = (tiedRows key pos xs).filter keep := by
    simp only [tiedRows,List.filter_filter]
    exact List.filter_congr fun _ _ => Bool.and_comm _ _
  rw [commute,commute,stable_note_rows]

/-- Filtering out the later target can be done before or after sorting. -/
private theorem sorted_note_filter_witness :
    let items := [rowAt "late" "a" 0,rowAt "x" "z" 3,rowAt "y" "z" 3]
    let key := notePosition ["z","a"]
    let keep := fun row : NoteLine => row.1.target == "z"
    (items.mergeSort (positionLE key)).filter keep = (items.filter keep).mergeSort (positionLE key) :=
  sorted_note_filter _ _ _

/-- A table indexed by a single target compares only the anchor bytes. -/
def byteKey (row : NoteLine) : NotePosition := (0,row.1.byte)

/-- Select the registered lines that reference a single body paragraph. -/
def targetRows (target : String) (rows : List NoteLine) : List NoteLine :=
  rows.filter fun row => row.1.target == target

/-- On a single target, dropping the common block number cannot change a tied group. -/
private theorem tied_bytes (ids : List String) (target : String) (pos : NotePosition) (xs : List NoteLine)
    (same : ∀ row ∈ xs, row.1.target = target) :
    tiedRows byteKey pos xs = if pos.1 = 0 then
      tiedRows (notePosition ids) (ids.idxOf target,pos.2) xs else [] := by
  split
  · rename_i first
    apply List.filter_congr
    intro x used
    apply Bool.eq_iff_iff.mpr
    simp [byteKey,notePosition,same x used,Prod.ext_iff,first]
  · rename_i first
    apply List.filter_eq_nil_iff.mpr
    intro x _
    simp [byteKey,Prod.ext_iff,Ne.symm first]

/-- Sorting a target's lines by anchor byte gives its exact segment of the global stable ordering. -/
theorem target_order (ids : List String) (target : String) (items : List NoteLine) :
    targetRows target (items.mergeSort (positionLE (notePosition ids))) =
      (targetRows target items).mergeSort (positionLE byteKey) := by
  let key := notePosition ids
  let xs := targetRows target items
  have fromTarget : ∀ x ∈ xs, x.1.target = target :=
    fun _ used => beq_iff_eq.mp (List.mem_filter.mp used).2
  have sortedTarget : ∀ x ∈ xs.mergeSort (positionLE key), x.1.target = target :=
    fun _ used => fromTarget _ (List.mem_mergeSort.mp used)
  rw [targetRows,sorted_note_filter]
  have global := List.pairwise_mergeSort (position_trans key) (position_total key) xs
  refine note_order_unique byteKey _ _ ?_ (List.pairwise_mergeSort (position_trans _) (position_total _) xs) ?_
  · refine global.imp_of_mem ?_
    intro x y xIn yIn h
    simpa [key,positionLE,byteKey,notePosition,sortedTarget x xIn,sortedTarget y yIn] using h
  · intro pos
    change tiedRows byteKey pos (xs.mergeSort (positionLE (notePosition ids))) =
      tiedRows byteKey pos (xs.mergeSort (positionLE byteKey))
    rw [stable_note_rows byteKey,tied_bytes ids target pos _ sortedTarget,tied_bytes ids target pos _ fromTarget,
      stable_note_rows]

/-- The first target contains a later mark followed by two earlier marks. -/
private theorem target_order_witness :
    let items := [rowAt "other" "a" 0,rowAt "late" "z" 3,rowAt "x" "z" 0,rowAt "y" "z" 0]
    targetRows "z" (items.mergeSort (positionLE (notePosition ["z","a"]))) =
      (targetRows "z" items).mergeSort (positionLE byteKey) :=
  target_order _ _ _

/-- The first target's rows form a prefix, including when the prefix is empty. -/
private theorem leading_target (target : String) (ids : List String) (xs : List NoteLine)
    (sorted : xs.Pairwise (fun a b => positionLE (notePosition (target :: ids)) a b = true)) :
    targetRows target xs ++ xs.filter (fun row => row.1.target != target) = xs := by
  induction xs with
  | nil => rfl
  | cons row xs ih =>
    obtain ⟨before,rest⟩ := List.pairwise_cons.mp sorted
    by_cases h : row.1.target = target
    · simpa [targetRows,List.filter_cons,h] using congrArg (row :: ·) (ih rest)
    · have absent : targetRows target xs = [] := by
        apply List.filter_eq_nil_iff.mpr
        intro next used
        have le := before next used
        by_cases same : next.1.target = target
        · simp [positionLE,notePosition,List.idxOf_cons,same,Ne.symm h] at le
        · simp [same]
      have clear := ih rest
      rw [absent,List.nil_append] at clear
      unfold targetRows at absent ⊢
      simp [h,clear,absent]

/-- Removing the leading group shifts every remaining paragraph index by exactly one. -/
private theorem remaining_order (target : String) (ids : List String) (xs : List NoteLine)
    (sorted : xs.Pairwise (fun a b => positionLE (notePosition (target :: ids)) a b = true)) :
    (xs.filter (fun row => row.1.target != target)).Pairwise
      (fun a b => positionLE (notePosition ids) a b = true) := by
  refine (sorted.sublist List.filter_sublist).imp_of_mem ?_
  intro a b used other h
  have ha : a.1.target ≠ target := by simpa using (List.mem_filter.mp used).2
  have hb : b.1.target ≠ target := by simpa using (List.mem_filter.mp other).2
  apply decide_eq_true
  simpa [positionLE,notePosition,List.idxOf_cons,Ne.symm ha,Ne.symm hb] using h

/-- Repeated lookup cannot recover the same line twice because body identifiers are unique. -/
private theorem remaining_groups (target : String) (ids : List String) (xs : List NoteLine)
    (fresh : target ∉ ids) :
    ids.flatMap (fun id => targetRows id xs) =
      ids.flatMap (fun id => targetRows id (xs.filter fun row => row.1.target != target)) := by
  induction ids with
  | nil => rfl
  | cons id rest ih =>
    obtain ⟨other,later⟩ : target ≠ id ∧ target ∉ rest := by simpa using fresh
    rw [List.flatMap_cons,List.flatMap_cons,ih later]
    congr 1
    unfold targetRows
    rw [List.filter_filter]
    apply List.filter_congr
    intro row _
    by_cases selected : row.1.target = id
    · simp [selected,Ne.symm other]
    · simp [selected]

/-- No other group can be missing when every reference has passed the body lookup. -/
private theorem sorted_groups (ids : List String) (items : List NoteLine) (unique : ids.Nodup)
    (known : ∀ row ∈ items, row.1.target ∈ ids)
    (sorted : items.Pairwise (fun a b => positionLE (notePosition ids) a b = true)) :
    ids.flatMap (fun id => targetRows id items) = items := by
  induction ids generalizing items with
  | nil =>
    cases items with
    | nil => rfl
    | cons row rest => exact False.elim (List.not_mem_nil (known row List.mem_cons_self))
  | cons target ids ih =>
    obtain ⟨fresh,distinct⟩ := List.nodup_cons.mp unique
    have remain : ∀ row ∈ items.filter (fun row => row.1.target != target), row.1.target ∈ ids := by
      intro row used
      obtain ⟨found,ne⟩ := List.mem_filter.mp used
      exact (List.mem_cons.mp (known row found)).resolve_left (by simpa using ne)
    rw [List.flatMap_cons,remaining_groups target ids items fresh,
      ih _ distinct remain (remaining_order _ _ _ sorted),leading_target _ _ _ sorted]

/-- Looking up the stable groups in document order gives the global stable ordering. -/
theorem body_note_order (ids : List String) (items : List NoteLine) (unique : ids.Nodup)
    (known : ∀ row ∈ items, row.1.target ∈ ids) :
    ids.flatMap (fun id => (targetRows id items).mergeSort (positionLE byteKey)) =
      items.mergeSort (positionLE (notePosition ids)) := by
  have sorted := List.pairwise_mergeSort (position_trans (notePosition ids)) (position_total _) items
  have assigned : ∀ x ∈ items.mergeSort (positionLE (notePosition ids)), x.1.target ∈ ids :=
    fun x h => known x (List.mem_mergeSort.mp h)
  rw [← sorted_groups ids _ unique assigned sorted]
  exact congrArg (fun f => ids.flatMap f) (funext fun id => (target_order ids id items).symm)

/-- The document order of the block names is the reverse of their lexical order. -/
private theorem body_note_order_witness :
    let items := [rowAt "late" "a" 0,rowAt "side" "z" 3,rowAt "near" "z" 0]
    ["z","a"].flatMap (fun id => (targetRows id items).mergeSort (positionLE byteKey)) =
      items.mergeSort (positionLE (notePosition ["z","a"])) :=
  body_note_order _ _ (by decide) (by simp [rowAt])

/-- The row pair uses the original line and the note that supplied it. -/
def linesOfNote (pair : ComposedNote) : List NoteLine :=
  pair.2.lines.map (fun line => (pair.1,line))

/-- This list is in request order, before either kind of placement. -/
def allNoteLines (notes : List ComposedNote) : List NoteLine :=
  notes.flatMap linesOfNote

/-- Every occurrence of a marked line has the target of the corresponding note. -/
theorem note_line_origin (notes : List ComposedNote) (row : NoteLine)
    (used : row ∈ allNoteLines notes) :
    ∃ entry ∈ notes, row.1 = entry.1 ∧ row.2 ∈ entry.2.lines := by
  obtain ⟨entry,found,member⟩ := List.mem_flatMap.mp used
  obtain ⟨line,original,rfl⟩ := List.mem_map.mp member
  exact ⟨entry,found,rfl,original⟩

/-- The note still names the right output line after flattening. -/
private theorem note_line_origin_witness :
    ∃ entry ∈ [((placedSide,composedExample) : ComposedNote)],
      placedSide = entry.1 ∧ outputLineExample ∈ entry.2.lines :=
  note_line_origin _ (placedSide,outputLineExample) (by simp [allNoteLines,linesOfNote,composedExample])

/-- The retained target must be an ordinary body paragraph containing a cluster with this byte start. -/
private theorem body_member (blocks : List PreparedBlock) (target : String) (offset : Nat)
    (present : (target,offset) ∈ bodyIndex blocks) :
    ∃ block ∈ blocks, block.id = target ∧ block.role = .body := by
  obtain ⟨entry,known,atEntry⟩ := List.mem_flatMap.mp present
  obtain ⟨block,used,rfl⟩ := List.mem_map.mp known
  rw [reference_entry] at atEntry
  cases role : block.role <;> rw [role] at atEntry <;> try contradiction
  change (target,offset) ∈ savedClusterStarts block.id block.text at atEntry
  unfold savedClusterStarts at atEntry
  split at atEntry <;> try contradiction
  obtain ⟨cell,_,pair⟩ := List.mem_map.mp atEntry
  exact ⟨block,used,(Prod.mk.inj pair).1,role⟩

/-- Each successful registration supplies a unique list of body names. -/
theorem registered_names (rows : ClassRows) (width : Char → Option Char) (compose : ParagraphEngine)
    (size : GridSize) (columns : Fin 2147483648) (points : List (Option Nat)) (assets : Attachments)
    (line : Nat) (body : JsonDatum) (frame : DocumentFrame) (blocks : List PreparedBlock)
    (notes : List ComposedNote)
    (valid : registeredDomain rows width compose size columns points assets line (.document body frame blocks) notes) :
    (blocks.map (·.id)).Nodup := by
  have checked : resolvedReferences line frame blocks assets := valid.1.1.1.1.2
  exact checked.2.1.sublist (List.sublist_append_left _ _)

/-- This request has passed actual geometry, validation and registration. -/
theorem placed_domain (result : ComposedParagraph) :
    registeredDomain [] (fun _ => none) (fun _ => .ok result) (30,60,30) ⟨2,by decide⟩ [none,none]
      ⟨[placedSide],[],[]⟩ 1 (.document notedDocument notedFrame [notedBody]) [(placedSide,result)] := by
  refine ⟨?_,rfl,?_⟩
  · have well : wireDomain notedDocument = true := by
      simp [notedDocument,notedBlock,markedNote,noteField,noteMember,memberValue,
        wireDomain,boundedDatum,integerValues,uniqueKeys,keyCount] <;> decide +kernel
    refine ⟨⟨⟨⟨⟨⟨⟨well,rfl,rfl⟩,rfl⟩,rfl⟩,?_⟩,trivial,?_⟩,rfl,by simp,rfl⟩,?_⟩
    · exact (resolved_references .spec 1 notedFrame [notedBody] ⟨[placedSide],[],[]⟩
        (note_orientations notedDocument notedFrame [placedSide] rfl)).mp rfl
    · have validated : pagePreflight .spec [] noteExampleText = none := by decide +kernel
      have point : callerOffset .spec [] (fun _ => none) (fun _ => false) noteExampleText = none := by decide +kernel
      simp only [selectLayout,document_build_order,deferred_builders,notedBody,placedSide,preparedSide,List.map_cons,
        List.map_nil,List.cons_append,List.nil_append,List.findSome?,show appendixPairs [] = [] from rfl,validated,
        point,bind,Except.bind,pure,Except.pure]
      rfl
    · intro job used
      have same : job = (notedBody,none) := by simpa using used
      subst job
      exact ⟨rfl,rfl,by intro h; contradiction⟩
  · intro pair used
    obtain rfl := List.mem_singleton.mp used
    refine ⟨⟨⟨⟨notedDocument,notedFrame,markedNote,rfl⟩,?_,?_⟩,rfl⟩,rfl⟩
    · exact note_coverage notedDocument notedFrame markedNote placedSide rfl
    · change pageBuild .spec [] (fun _ => none) (fun _ => false) noteExampleText = .ok none
      unfold pageBuild
      have validated : pagePreflight .spec (appendixPairs []) noteExampleText = none := by decide +kernel
      have point : callerOffset .spec [] (fun _ => none) (fun _ => false) noteExampleText = none := by decide +kernel
      rw [validated,point]

/-- The accepted document has one note and the example call supplies one line. -/
private theorem placed_domain_witness :
    registeredDomain [] (fun _ => none) (fun _ => .ok composedExample) (30,60,30) ⟨2,by decide⟩ [none,none]
      ⟨[placedSide],[],[]⟩ 1 (.document notedDocument notedFrame [notedBody]) [(placedSide,composedExample)] :=
  placed_domain composedExample

/-- The list contains a nonempty body identifier. -/
private theorem registered_names_witness : ([notedBody].map (·.id)).Nodup :=
  registered_names _ _ _ _ _ _ _ _ _ _ _ _ placed_domain_witness

/-- A line cannot be anchored to a heading, an endnote or a missing block. -/
theorem registered_anchor (rows : ClassRows) (width : Char → Option Char) (compose : ParagraphEngine)
    (size : GridSize) (columns : Fin 2147483648) (points : List (Option Nat)) (assets : Attachments)
    (line : Nat) (body : JsonDatum) (frame : DocumentFrame) (blocks : List PreparedBlock)
    (notes : List ComposedNote) (row : NoteLine)
    (valid : registeredDomain rows width compose size columns points assets line (.document body frame blocks) notes)
    (used : row ∈ allNoteLines notes) :
    ∃ block ∈ blocks, block.id = row.1.target ∧ block.role = .body := by
  have checked : resolvedReferences line frame blocks assets := valid.1.1.1.1.2
  obtain ⟨pair,fromNotes,which,_⟩ := note_line_origin notes row used
  have stored : row.1 ∈ assets.notes := by
    rw [← valid.2.1,which]
    exact List.mem_map_of_mem fromNotes
  exact body_member blocks row.1.target row.1.byte (checked.2.2.2.2.2 (List.mem_map_of_mem stored))

/-- The referenced paragraph contains the same text as the note. -/
private theorem registered_anchor_witness :
    ∃ block ∈ [notedBody], block.id = placedSide.target ∧ block.role = .body :=
  registered_anchor _ _ _ _ _ _ _ _ _ _ _ _ (placedSide,outputLineExample) placed_domain_witness
    (by simp [allNoteLines,linesOfNote,composedExample])

/-- The line sequence of a single note retains the order produced by composition. -/
theorem note_line_sequence (pair : ComposedNote) :
    (linesOfNote pair).map Prod.snd = pair.2.lines := by
  simp [linesOfNote,Function.comp_def]

/-- The line starting at byte zero precedes the line starting at byte three. -/
private theorem note_line_sequence_witness :
    let pair : ComposedNote := (placedSide,⟨[{outputLineExample with range := (0,3)},outputLineExample],[]⟩)
    (linesOfNote pair).map Prod.snd = pair.2.lines :=
  note_line_sequence _

/-- Look up a single key in the map built by each implementation.
Haskell prepends each group in reverse input order and Racket prepends individual lines. -/
def collectedGroup (reader : SavedReader) (target : String) (notes : List ComposedNote) : List NoteLine :=
  let chosen := fun pair : ComposedNote => if pair.1.target == target then linesOfNote pair else []
  match reader with
  | .haskell => notes.reverse.foldl (fun acc pair => chosen pair ++ acc) []
  | .ocaml => notes.foldl (fun acc pair => acc ++ chosen pair) []
  | .racket =>
    (notes.foldl (fun acc pair => (chosen pair).foldl (fun kept line => line :: kept) acc) []).reverse
  | _ => targetRows target (allNoteLines notes)

/-- Selecting the target before or after collecting the rows gives identical keys and lines. -/
private theorem selected_group (target : String) (notes : List ComposedNote) :
    notes.flatMap (fun pair => if pair.1.target == target then linesOfNote pair else []) =
      targetRows target (allNoteLines notes) := by
  induction notes with
  | nil => rfl
  | cons first rest ih =>
    simp only [List.flatMap_cons,targetRows,allNoteLines,List.filter_append] at ih ⊢
    rw [ih]
    by_cases selected : first.1.target = target
    · simp [selected,linesOfNote,List.filter_map,Function.comp_def,
        List.filter_eq_self.mpr (show ∀ _ ∈ first.2.lines, true = true by simp)]
    · simp [selected,linesOfNote,List.filter_map,Function.comp_def]

/-- Left to right updates append all lines of a note to any prior lines. -/
private theorem append_group (chosen : ComposedNote → List NoteLine) (notes : List ComposedNote)
    (prior : List NoteLine) :
    notes.foldl (fun acc pair => acc ++ chosen pair) prior = prior ++ notes.flatMap chosen := by
  induction notes generalizing prior <;> simp_all

/-- Reversing a list built one line at a time restores both levels of order. -/
private theorem reverse_group (chosen : ComposedNote → List NoteLine) (notes : List ComposedNote)
    (prior : List NoteLine) :
    (notes.foldl (fun acc pair => (chosen pair).foldl (fun kept item => item :: kept) acc) prior).reverse =
      prior.reverse ++ notes.flatMap chosen := by
  have individual (xs acc : List NoteLine) :
      (xs.foldl (fun kept item => item :: kept) acc).reverse = acc.reverse ++ xs := by
    induction xs generalizing acc <;> simp_all
  induction notes generalizing prior <;> simp_all

/-- Each target receives all its lines in input order before sorting. -/
theorem collected_group (reader : SavedReader) (target : String) (notes : List ComposedNote) :
    collectedGroup reader target notes = targetRows target (allNoteLines notes) := by
  cases reader with
  | spec | rust => rfl
  | ocaml =>
    rw [← selected_group]
    exact append_group (fun pair => if pair.1.target == target then linesOfNote pair else []) notes []
  | racket =>
    rw [← selected_group]
    exact reverse_group (fun pair => if pair.1.target == target then linesOfNote pair else []) notes []
  | haskell =>
    rw [← selected_group]
    simp only [collectedGroup,List.foldl_reverse]
    induction notes <;> simp_all

/-- A group can contain nonconsecutive notes separated by an unrelated target. -/
def inputNotes : List ComposedNote :=
  [((rowAt "late" "a" 0).1,composedExample),((rowAt "x" "z" 3).1,composedExample),
    ((rowAt "last" "a" 0).1,composedExample),((rowAt "y" "z" 0).1,composedExample)]

/-- The fold visits the two notes at the first target in the order entered. -/
private theorem collected_group_witness :
    collectedGroup .racket "z" inputNotes = targetRows "z" (allNoteLines inputNotes) :=
  collected_group .racket "z" inputNotes

/-- Racket uses a strict comparator, so a merge keeps the left row unless the right row comes first. -/
def earlierMark (reader : SavedReader) (row other : NoteLine) : Bool :=
  match reader with
  | .racket => !(decide (other.1.byte < row.1.byte))
  | _ => decide (row.1.byte ≤ other.1.byte)

/-- Each paragraph sorts all its marks before releasing any of its lines. -/
def orderedGroup (reader : SavedReader) (key : String) (notes : List ComposedNote) : List NoteLine :=
  (collectedGroup reader key notes).mergeSort (earlierMark reader)

/-- A tie uses the original order, including for the strict comparator. -/
theorem ordered_group (reader : SavedReader) (key : String) (notes : List ComposedNote) :
    orderedGroup reader key notes =
      (targetRows key (allNoteLines notes)).mergeSort (positionLE byteKey) := by
  have cmp : earlierMark reader = positionLE byteKey := by
    funext a b
    cases reader <;> apply Bool.eq_iff_iff.mpr <;> simp [earlierMark,byteKey,positionLE]
  rw [orderedGroup,collected_group,cmp]

/-- Both marks refer to byte zero. -/
private theorem ordered_group_witness :
    orderedGroup .racket "a" inputNotes =
      (targetRows "a" (allNoteLines inputNotes)).mergeSort (positionLE byteKey) :=
  ordered_group .racket "a" inputNotes

/-- Parallel lines occupy the separate band. -/
def bandLine (row : NoteLine) : Bool :=
  match row.1.mode with
  | .inl _ => false
  | .inr _ => true

/-- Footnotes and sidenotes occupy the margin. -/
def marginLine (row : NoteLine) : Bool := !bandLine row

/-- Separate ordinary lines and parallel lines in their respective reference orders. -/
abbrev OrderedNotes := List NoteLine × List NoteLine

/-- Omit empty buckets when producing the ordinary notes from the Haskell map. -/
def emittedGroup (group : List NoteLine) : List NoteLine :=
  let kept := group.filter marginLine
  if kept.isEmpty then [] else kept

/-- Rust sorts each destination independently.
The reference implementations traverse the targets in body order. -/
def orderNotes (reader : SavedReader) (ids : List String) (notes : List ComposedNote) : OrderedNotes :=
  let all := allNoteLines notes
  let groups := ids.map (fun key => orderedGroup reader key notes)
  let ordered := groups.flatten
  let compare := positionLE (notePosition ids)
  match reader with
  | .rust => ((all.filter marginLine).mergeSort compare,(all.filter bandLine).mergeSort compare)
  | .haskell => ((groups.map emittedGroup).flatten,ordered.filter bandLine)
  | .ocaml =>
    let parts := ordered.partition bandLine
    (parts.2,parts.1)
  | .racket => ((groups.map (fun group => group.filter marginLine)).flatten,ordered.filter bandLine)
  | .spec =>
    let rows := all.mergeSort compare
    (rows.filter marginLine,rows.filter bandLine)

/-- Empty groups contribute no elements, regardless of whether the map stores them. -/
private theorem collected_margin (groups : List (List NoteLine)) :
    (groups.map emittedGroup).flatten = groups.flatten.filter marginLine ∧
    (groups.map (fun bucket => bucket.filter marginLine)).flatten = groups.flatten.filter marginLine := by
  have skip (group : List NoteLine) : emittedGroup group = group.filter marginLine := by
    unfold emittedGroup
    cases group.filter marginLine <;> rfl
  induction groups with
  | nil => exact ⟨rfl,rfl⟩
  | cons group groups ih => simp only [List.map_cons,List.flatten_cons,skip,ih.1,ih.2,List.filter_append,and_self]

/-- The two placement lists agree with the global stable order restricted to each area. -/
theorem order_notes (reader : SavedReader) (ids : List String) (notes : List ComposedNote)
    (unique : ids.Nodup) (known : ∀ row ∈ allNoteLines notes, row.1.target ∈ ids) :
    orderNotes reader ids notes = orderNotes .spec ids notes := by
  have byTarget (r : SavedReader) :
      (ids.map (fun key => orderedGroup r key notes)).flatten =
        (allNoteLines notes).mergeSort (positionLE (notePosition ids)) := by
    simp only [ordered_group,← List.flatMap_def]
    exact body_note_order ids _ unique known
  cases reader with
  | spec => rfl
  | rust => simp only [orderNotes,sorted_note_filter]
  | haskell => simp only [orderNotes,(collected_margin _).1,byTarget]
  | ocaml =>
    simp only [orderNotes,byTarget,List.partition_eq_filter_filter]
    rfl
  | racket => simp only [orderNotes,(collected_margin _).2,byTarget]

/-- Two marks at the first target and two tied marks at the last target. -/
private theorem order_notes_witness :
    orderNotes .rust ["z","a"] inputNotes = orderNotes .spec ["z","a"] inputNotes :=
  order_notes .rust _ _ (by decide) (by simp [allNoteLines,linesOfNote,inputNotes,composedExample,rowAt])

/-- A line belongs to its own area, with its original text, anchor and measured range. -/
theorem ordered_line (ids : List String) (notes : List ComposedNote) (row : NoteLine) :
    (row ∈ (orderNotes .spec ids notes).1 ↔ row ∈ allNoteLines notes ∧ bandLine row = false) ∧
    (row ∈ (orderNotes .spec ids notes).2 ↔ row ∈ allNoteLines notes ∧ bandLine row = true) := by
  simp [orderNotes,marginLine]

/-- A parallel note lies outside the ordinary margin and has a positive band measure. -/
def sampleBand : PreparedNote := { placedSide with mode := .inr 8 }

/-- The line is an actual member of the second list. -/
private theorem ordered_line_witness :
    let row : NoteLine := (sampleBand,outputLineExample)
    let notes := [(sampleBand,composedExample)]
    (row ∈ (orderNotes .spec ["p"] notes).1 ↔ row ∈ allNoteLines notes ∧ bandLine row = false) ∧
    (row ∈ (orderNotes .spec ["p"] notes).2 ↔ row ∈ allNoteLines notes ∧ bandLine row = true) :=
  ordered_line ["p"] _ _

/-- The body identifiers sort in reverse lexical order.
Two notes share an anchor and the band contains a separate line. -/
private theorem ordered_areas_example (reader : SavedReader) :
    let notes := inputNotes ++ [(sampleBand,composedExample)]
    orderNotes reader ["z","p","a"] notes =
      ([rowAt "y" "z" 0,rowAt "x" "z" 3,rowAt "late" "a" 0,rowAt "last" "a" 0],
        [(sampleBand,outputLineExample)]) := by
  intro notes
  rw [order_notes reader _ _ (by decide) (by
    simp [notes,inputNotes,sampleBand,allNoteLines,linesOfNote,rowAt,composedExample,placedSide,preparedSide])]
  simp [orderNotes,notes,inputNotes,allNoteLines,linesOfNote,composedExample,List.mergeSort,
    List.filter_cons,positionLE,notePosition,List.idxOf_cons,rowAt,sampleBand,placedSide,preparedSide,marginLine,bandLine]

/-- The order of the two lists determines which overflow can be observed first. -/
abbrev OrderedContent := OrderedNotes → List JsonDatum → LayoutContent

/-- Warnings pass through unchanged while the placed lines follow the anchors. -/
def orderedAnswer (reader : SavedReader) (next : OrderedContent) : RegisteredContent :=
  fun notes reports route points assets styles line id input =>
    match input with
    | .document _ _ blocks =>
      let ordered := orderNotes reader (blocks.map (·.id)) notes
      next ordered reports route points assets styles line id input
    | .paragraph _ => next ([],[]) reports route points assets styles line id input

/-- The header, styles and all other assets stay attached to the ordered notes. -/
theorem ordered_answer (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (compose : ParagraphEngine) (size : GridSize) (columns : Fin 2147483648) (points : List (Option Nat))
    (assets : Attachments) (line : Nat) (id : String) (body : JsonDatum) (frame : DocumentFrame)
    (blocks : List PreparedBlock) (notes : List ComposedNote) (before after : OrderedContent)
    (valid : registeredDomain rows width compose size columns points assets line (.document body frame blocks) notes)
    (pages : before (orderNotes .spec (blocks.map (·.id)) notes) (noteReports .spec notes)
      (.paginated size columns) points assets (blockStyles .spec (.document body frame blocks))
        line id (.document body frame blocks) =
      after (orderNotes .spec (blocks.map (·.id)) notes) (noteReports .spec notes)
      (.paginated size columns) points assets (blockStyles .spec (.document body frame blocks))
        line id (.document body frame blocks)) :
    orderedAnswer reader before notes (noteReports .spec notes) (.paginated size columns) points assets
      (blockStyles .spec (.document body frame blocks)) line id (.document body frame blocks) =
    after (orderNotes .spec (blocks.map (·.id)) notes) (noteReports .spec notes)
      (.paginated size columns) points assets (blockStyles .spec (.document body frame blocks))
        line id (.document body frame blocks) := by
  have unique := registered_names _ _ _ _ _ _ _ _ _ _ _ _ valid
  have known : ∀ row ∈ allNoteLines notes, row.1.target ∈ blocks.map (·.id) := by
    intro row used
    obtain ⟨block,present,eq,_⟩ := registered_anchor _ _ _ _ _ _ _ _ _ _ _ _ row valid used
    exact List.mem_map.mpr ⟨block,present,eq⟩
  simp only [orderedAnswer,order_notes reader _ _ unique known]
  exact pages

/-- The observation keeps both ordered counts and the original warnings. -/
def areaMarker : OrderedContent := fun areas reports _ _ _ _ _ _ _ =>
  .inr (compactJson .spec (.array [.number areas.1.length,.number areas.2.length,.array reports]))

/-- The registered document contains a single ordinary line. -/
private theorem ordered_answer_witness :
    let input := BlockRequest.document notedDocument notedFrame [notedBody]
    let route := LayoutRoute.paginated (30,60,30) ⟨2,by decide⟩
    let assets : Attachments := ⟨[placedSide],[],[]⟩
    let notes := [(placedSide,composedExample)]
    orderedAnswer .ocaml areaMarker notes (noteReports .spec notes) route [none,none] assets
      (blockStyles .spec input) 1 "d" input =
    areaMarker (orderNotes .spec ["p"] notes) (noteReports .spec notes) route [none,none] assets
      (blockStyles .spec input) 1 "d" input :=
  ordered_answer .ocaml _ _ _ _ _ _ _ _ "d" _ _ _ _ areaMarker areaMarker placed_domain_witness rfl

/-- At this boundary every note line is in placement order and its reports are in input order. -/
def orderedRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (prepare : LinePreparation) (place : LinePlacement)
    (pages : OrderedContent) : List (List UInt8) → Transcript :=
  registrationRun reader rows width ideograph prepare place (orderedAnswer reader pages)

/-- Each downstream comparison uses the exact order for that validated request. -/
theorem ordered_calls (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (first second : LinePreparation)
    (left right : LinePlacement)
    (inputs : ∀ value, registrationInput rows width value → first value = second value)
    (placed : ∀ value path warning, registrationInput rows width value → chosenLines second value path warning →
      left value path warning = right value path warning)
    (before after : OrderedContent)
    (pages : ∀ size columns points assets line id body frame blocks notes,
      registeredDomain rows width (searchedParagraph .spec second right) size columns points assets line
        (.document body frame blocks) notes →
      before (orderNotes .spec (blocks.map (·.id)) notes) (noteReports .spec notes)
        (.paginated size columns) points assets (blockStyles .spec (.document body frame blocks))
        line id (.document body frame blocks) =
      after (orderNotes .spec (blocks.map (·.id)) notes) (noteReports .spec notes)
        (.paginated size columns) points assets (blockStyles .spec (.document body frame blocks))
        line id (.document body frame blocks))
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    orderedRun reader rows width ideograph first left before chunks =
      orderedRun .spec rows width (fun _ => false) second right after parts := by
  apply registration_calls reader rows checked _ _ _ _ _ _ inputs placed _ _ _ chunks parts bytes
  intro size columns points assets line id input notes valid
  cases input with
  | paragraph => exact False.elim valid.1.2
  | document body frame blocks =>
    exact ordered_answer reader _ _ _ _ _ _ _ _ _ _ _ _ _ before after valid
      (pages size columns points assets line id body frame blocks notes valid)

/-- The byte stream can be split inside an identifier. -/
private theorem ordered_calls_witness :
    orderedRun .haskell [] (fun _ => none) (fun _ => false) exampleBreaks examplePlacement
      areaMarker [noteMessages.take 8,noteMessages.drop 8] =
    orderedRun .spec [] (fun _ => none) (fun _ => false) exampleBreaks examplePlacement
      areaMarker [noteMessages] :=
  ordered_calls .haskell [] (by decide) _ _ _ _ _ _ (by intros; rfl) (by intros; rfl)
    _ _ (by intros; rfl) _ _ (by simp)

/-- Common preparation, line placement and placement of the ordered notes suffice for equal complete transcripts. -/
theorem ordered_run (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (prepare : LinePreparation)
    (place : LinePlacement) (pages : OrderedContent)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    orderedRun reader rows width ideograph prepare place pages chunks =
      orderedRun .spec rows width (fun _ => false) prepare place pages parts := by
  exact ordered_calls reader rows checked _ _ _ _ _ _ (by intros; rfl) (by intros; rfl)
    _ _ (by intros; rfl) chunks parts bytes

/-- An empty leading chunk leaves the final result intact. -/
private theorem ordered_run_witness :
    orderedRun .ocaml [] (fun _ => none) (fun _ => true) exampleBreaks examplePlacement
      areaMarker [[],noteMessages] =
    orderedRun .spec [] (fun _ => none) (fun _ => false) exampleBreaks examplePlacement
      areaMarker [noteMessages] :=
  ordered_run .ocaml [] (by decide) _ _ _ _ _ _ _ (by simp)

/-- All six pairs preserve the terminal outcome and earlier records with common line inputs, placement and remaining page computation. -/
theorem ordered_pairs (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool)
    (prepare : LinePreparation) (place : LinePlacement) (next : OrderedContent) (r h o k : List (List UInt8))
    (hsBytes : r.flatten = h.flatten) (mlBytes : r.flatten = o.flatten) (rkBytes : r.flatten = k.flatten) :
    sixTranscripts (orderedRun .rust rows width ideograph prepare place next r)
      (orderedRun .haskell rows width ideograph prepare place next h)
      (orderedRun .ocaml rows width ideograph prepare place next o)
      (orderedRun .racket rows width ideograph prepare place next k) := by
  rw [ordered_run .rust rows checked _ _ _ _ _ r r rfl,ordered_run .haskell rows checked _ _ _ _ _ h r hsBytes.symm,
    ordered_run .ocaml rows checked _ _ _ _ _ o r mlBytes.symm,ordered_run .racket rows checked _ _ _ _ _ k r rkBytes.symm]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- Each reader receives the notes across different byte partitions. -/
private theorem ordered_pairs_witness :
    sixTranscripts (orderedRun .rust [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement areaMarker [noteMessages])
      (orderedRun .haskell [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement areaMarker [noteMessages.take 17,noteMessages.drop 17])
      (orderedRun .ocaml [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement areaMarker [noteMessages,[]])
      (orderedRun .racket [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement areaMarker [[],noteMessages]) :=
  ordered_pairs [] (by decide) (fun _ => some '=') (fun _ => false)
    exampleBreaks examplePlacement areaMarker [noteMessages] [noteMessages.take 17,noteMessages.drop 17]
    [noteMessages,[]] [[],noteMessages] (by simp) (by simp) (by simp)

end Jlreq.Wire
