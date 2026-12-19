-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Wire.Attachments

/-!
# Resolving document references

An endnote can refer only to an earlier body cluster.
The other attachments can select any body cluster by its original byte position.
A repeated identifier takes precedence over every failed lookup.
-/

namespace Jlreq.Wire

/-- All four arrays contribute identifiers before any cluster lookup. -/
def registeredIds (blocks : List PreparedBlock) (assets : Attachments) : List String :=
  blocks.map (·.id) ++ (assets.notes.map (·.block.id) ++
    (assets.pictures.map (·.mark.id) ++ assets.tables.map (·.mark.id)))

/-- Rust and Racket stop at the first key already inserted. -/
def insertKeys (seen : List String) : List String → Bool
  | [] => true
  | key :: rest => !seen.contains key && insertKeys (key :: seen) rest

/-- Successful insertion excludes duplicates within the suffix and across the join. -/
theorem insert_keys (seen keys : List String) :
    insertKeys seen keys = true ↔ keys.Nodup ∧ (keys.all fun k => decide (k ∉ seen)) = true := by
  simp only [List.all_eq_true,decide_eq_true_eq]
  induction keys generalizing seen with
  | nil => simp [insertKeys]
  | cons key rest ih =>
    have fresh : (!seen.contains key) = true ↔ key ∉ seen := by simp
    rw [insertKeys,Bool.and_eq_true,fresh,ih,List.nodup_cons]
    constructor
    · rintro ⟨newKey,distinct,prior⟩
      refine ⟨⟨fun used => prior key used (by simp),distinct⟩,?_⟩
      intro k inside
      rcases List.mem_cons.mp inside with rfl | later
      · exact newKey
      · exact fun used => prior k later (List.mem_cons_of_mem _ used)
    · rintro ⟨⟨absent,distinct⟩,prior⟩
      refine ⟨prior key (by simp),distinct,?_⟩
      intro k later earlier
      rcases List.mem_cons.mp earlier with rfl | used
      · exact absent later
      · exact prior k (List.mem_cons_of_mem _ later) used

/-- A table repeats the identifier of an earlier paragraph. -/
private theorem insert_keys_witness :
    insertKeys ["p"] ["i","p"] = true ↔ ["i","p"].Nodup ∧ (["i","p"].all fun k => decide (k ∉ ["p"])) = true :=
  insert_keys ["p"] ["i","p"]

/-- In the cardinality check each key contributes exactly once. -/
def distinctKeys : List String → Nat
  | [] => 0
  | key :: rest => if key ∈ rest then distinctKeys rest else distinctKeys rest + 1

/-- Comparing the set size with the list length detects every repeated identifier. -/
theorem distinct_keys (keys : List String) :
    distinctKeys keys ≤ keys.length ∧ (keys.length = distinctKeys keys ↔ keys.Nodup) := by
  induction keys with
  | nil => simp [distinctKeys]
  | cons key rest ih =>
    rw [distinctKeys,List.length_cons,List.nodup_cons]
    split
    · rename_i present
      simp only [present,not_true_eq_false,false_and,iff_false]
      omega
    · rename_i fresh
      simp [fresh,ih.1,ih.2]

/-- A table and a picture contribute distinct keys. -/
private theorem distinct_keys_witness :
    distinctKeys ["i","t"] ≤ ["i","t"].length ∧
      (["i","t"].length = distinctKeys ["i","t"] ↔ ["i","t"].Nodup) :=
  distinct_keys ["i","t"]

/-- Haskell and OCaml compare the sizes in opposite orders. -/
def documentDistinct (reader : SavedReader) (keys : List String) : Bool :=
  match reader with
  | .rust | .racket => insertKeys [] keys
  | .haskell => decide (keys.length = distinctKeys keys)
  | .ocaml => !decide (distinctKeys keys ≠ keys.length)
  | .spec => decide keys.Nodup

/-- A key must be unique across all roles. -/
theorem document_distinct (reader : SavedReader) (keys : List String) :
    documentDistinct reader keys = documentDistinct .spec keys := by
  rw [Bool.eq_iff_iff]
  cases reader <;> simp [documentDistinct,insert_keys,(distinct_keys keys).2]
  exact eq_comm.trans (distinct_keys keys).2

/-- Repeated identifiers need not be adjacent. -/
private theorem document_distinct_witness :
    documentDistinct .ocaml ["p","n","p"] = documentDistinct .spec ["p","n","p"] :=
  document_distinct .ocaml ["p","n","p"]

/-- A shared heading also requires a page, even when it occupies only part of a line. -/
def requiresHeadingPage (role : RequestedRole) : Bool :=
  match role with
  | .heading .. | .shared .. => true
  | _ => false

/-- The Haskell guard tests that every role is permitted on the continuous path. -/
def pageRolePresent (reader : SavedReader) (test : PreparedBlock → Bool) (blocks : List PreparedBlock) : Bool :=
  match reader with
  | .haskell => !(blocks.all fun block => !(test block))
  | _ => blocks.any test

/-- Ordered existential and universal traversals agree for every block predicate. -/
theorem page_role_present (reader : SavedReader) (test : PreparedBlock → Bool) (blocks : List PreparedBlock) :
    pageRolePresent reader test blocks = pageRolePresent .spec test blocks := by
  rw [Bool.eq_iff_iff]
  cases reader <;> simp [pageRolePresent,List.any_eq_true]

/-- A single ordinary paragraph with two three-byte clusters. -/
def markedParagraph : PreparedBlock :=
  ⟨"p",.body,.object [("clusters".toList,.array [
    .object [("range".toList,.array [.number 0,.number 3])],
    .object [("range".toList,.array [.number 3,.number 6])]])]⟩

/-- The endnote points at the beginning of the second cluster. -/
def markedEnding : PreparedBlock := ⟨"e",.endnote "p" 3 none 2 none,markedParagraph.text⟩

/-- The endnote follows its target. -/
private theorem page_role_present_witness :
    pageRolePresent .haskell PreparedBlock.endnote [markedParagraph,markedEnding] =
      pageRolePresent .spec PreparedBlock.endnote [markedParagraph,markedEnding] :=
  page_role_present .haskell PreparedBlock.endnote _

/-- A missing page remains a field error with the physical input line. -/
def roleIssue (reader : SavedReader) (line : Nat) (frame : DocumentFrame) (blocks : List PreparedBlock) :
    Option String :=
  if (notePage frame).isSome then none
  else if pageRolePresent reader (fun b => requiresHeadingPage b.role) blocks then
    some (lineReason line "a block heading needs a page grid")
  else if pageRolePresent reader PreparedBlock.endnote blocks then
    some (lineReason line "an endnote needs a page grid")
  else none

/-- Missing pages for headings take priority over missing pages for endnotes. -/
theorem role_issue (reader : SavedReader) (line : Nat) (frame : DocumentFrame) (blocks : List PreparedBlock) :
    roleIssue reader line frame blocks = roleIssue .spec line frame blocks := by
  simp only [roleIssue,page_role_present reader]

/-- A shared title next to the body also triggers the page guard. -/
def markedTitle : PreparedBlock := ⟨"h",.shared false none none false,markedParagraph.text⟩

/-- The heading appears after the endnote. -/
private theorem role_issue_witness :
    roleIssue .haskell 3 sampleFrame [markedEnding,markedTitle] =
      roleIssue .spec 3 sampleFrame [markedEnding,markedTitle] :=
  role_issue .haskell 3 sampleFrame _

/-- The diagnostic records the input line only for a missing page. -/
private theorem missing_page_reason :
    roleIssue .rust 3 sampleFrame [markedEnding,markedTitle] = some "line 3: a block heading needs a page grid" ∧
    roleIssue .ocaml 4 sampleFrame [markedEnding] = some "line 4: an endnote needs a page grid" ∧
    roleIssue .racket 5 noteFrame [markedEnding,markedTitle] = none := by
  exact ⟨rfl,rfl,rfl⟩

/-- A body block can add several byte positions, whereas an endnote demands one earlier position. -/
abbrev ReferenceEntry := (String × Bool × List (Nat × Nat)) × Option (String × Nat)

/-- Project the same measured intervals used by the paragraph reader. -/
def referenceEntry (block : PreparedBlock) : ReferenceEntry :=
  let spans := match noteField "clusters" block.text with
    | .array cells => cells.map noteInterval
    | _ => []
  let target := match block.role with
    | .endnote key offset .. => some (key,offset)
    | _ => none
  ((block.id,requiresHeadingPage block.role,spans),target)

/-- Neither the containing endnote's key nor its formatting can replace the original anchor. -/
theorem reference_byte (id target : String) (offset : Nat) (cells : Option Nat) (indent : Nat)
    (gap : Option Nat) (text : JsonDatum) :
    (referenceEntry ⟨id,.endnote target offset cells indent gap,text⟩).2 = some (target,offset) := by
  rfl

/-- The requested offset skips over the first three-byte cluster. -/
private theorem reference_byte_witness :
    (referenceEntry markedEnding).2 = some ("p",3) :=
  reference_byte "e" "p" 3 none 2 none markedParagraph.text

/-- No other role can contribute a byte, even if the text has the same intervals. -/
theorem reference_entry (block : PreparedBlock) :
    markBlock (referenceEntry block) =
      match block.role with
      | .body => savedClusterStarts block.id block.text
      | _ => [] := by
  cases block with
  | mk key role paragraph =>
    cases role <;>
      simp [referenceEntry,markBlock,bodyMarks,requiresHeadingPage,startsOf,savedClusterStarts]
    cases noteField "clusters" paragraph <;> simp [Function.comp_def]

/-- The two body offsets are zero and three. -/
private theorem reference_entry_witness :
    markBlock (referenceEntry markedParagraph) =
      match markedParagraph.role with
      | .body => savedClusterStarts markedParagraph.id markedParagraph.text
      | _ => [] :=
  reference_entry markedParagraph

/-- OCaml first finds the paragraph and then the byte in its set of starts. -/
def referenceMember (reader : SavedReader) (marks : List (String × Nat)) (key : String × Nat) : Bool :=
  match reader with
  | .rust | .racket => marks.contains key
  | .ocaml => ((marks.filter (fun mark => mark.1 == key.1)).map Prod.snd).contains key.2
  | .haskell => marks.any fun mark => mark == key
  | .spec => decide (key ∈ marks)

/-- Looking up the pair or looking up the offset within a block has the same result. -/
theorem reference_member (reader : SavedReader) (marks : List (String × Nat)) (key : String × Nat) :
    referenceMember reader marks key = decide (key ∈ marks) := by
  rw [Bool.eq_iff_iff]
  cases reader <;> simp [referenceMember,List.any_eq_true]

/-- Equal offsets on different paragraphs must remain separate. -/
private theorem reference_member_witness :
    referenceMember .ocaml [("x",0),("p",3)] ("p",0) = decide (("p",0) ∈ [("x",0),("p",3)]) :=
  reference_member .ocaml _ _

/-- Store sets as lists in insertion order.
Replacing the entry for a paragraph in the OCaml map would remove that paragraph's previous starts. -/
def extendIndex (reader : SavedReader) (seen : List (String × Nat)) (entry : ReferenceEntry) :
    List (String × Nat) :=
  let prior := match reader with
    | .ocaml =>
      if entry.1.2.1 || entry.2.isSome then seen
      else seen.filter (fun point => point.1 != entry.1.1)
    | _ => seen
  prior ++ markBlock entry

/-- A fresh paragraph cannot replace an earlier position. -/
theorem extend_index (reader : SavedReader) (seen : List (String × Nat)) (entry : ReferenceEntry)
    (fresh : ∀ p ∈ seen, p.1 ≠ entry.1.1) :
    extendIndex reader seen entry = seen ++ markBlock entry := by
  have keep : seen.filter (fun point => point.1 != entry.1.1) = seen := by
    apply List.filter_eq_self.mpr
    intro point member
    simp [fresh point member]
  cases reader <;> simp [extendIndex,keep]

/-- The new paragraph supplies two distinct positions. -/
private theorem extend_index_witness :
    extendIndex .ocaml [("x",0)] (referenceEntry markedParagraph) =
      [("x",0)] ++ markBlock (referenceEntry markedParagraph) :=
  extend_index .ocaml _ _ (by simp [referenceEntry,markedParagraph])

/-- Reject a forward endnote reference before entering any later paragraph. -/
def scanMarks (reader : SavedReader) (seen : List (String × Nat)) :
    List ReferenceEntry → Option (List (String × Nat))
  | [] => some seen
  | item :: rest =>
    if item.2.all (referenceMember reader seen) then scanMarks reader (extendIndex reader seen item) rest
    else none

/-- A newly added position belongs to the key of its own paragraph. -/
private theorem added_key (entry : ReferenceEntry) (point : String × Nat) (hit : point ∈ markBlock entry) :
    point.1 = entry.1.1 := by
  by_cases note : entry.2.isSome
  · simp [markBlock,note] at hit
  by_cases title : entry.1.2.1
  · simp [markBlock,note,bodyMarks,title] at hit
  simp [markBlock,note,bodyMarks,title,startsOf] at hit
  obtain ⟨_,_,_,rfl⟩ := hit
  rfl

/-- A valid forward scan returns every body start and excludes all headings and endnotes. -/
theorem scan_marks (reader : SavedReader) (seen : List (String × Nat)) (entries : List ReferenceEntry)
    (unique : (entries.map (fun item => item.1.1)).Nodup)
    (fresh : ∀ item ∈ entries, ∀ point ∈ seen, point.1 ≠ item.1.1) :
    scanMarks reader seen entries =
      if endnoteTargets seen entries then some (seen ++ entries.flatMap markBlock) else none := by
  induction entries generalizing seen with
  | nil => simp [scanMarks,endnoteTargets]
  | cons entry rest ih =>
    rw [List.map_cons,List.nodup_cons] at unique
    have keep : ∀ point ∈ seen, point.1 ≠ entry.1.1 := fresh entry (by simp)
    have later : ∀ item ∈ rest, ∀ point ∈ seen ++ markBlock entry, point.1 ≠ item.1.1 := by
      intro item member point hit
      rcases List.mem_append.mp hit with before | added
      · exact fresh item (List.mem_cons_of_mem _ member) point before
      · intro same
        exact unique.1 (List.mem_map.mpr ⟨item,member,same.symm.trans (added_key entry point added)⟩)
    have lookup : referenceMember reader seen = fun key => decide (key ∈ seen) :=
      funext (reference_member reader seen)
    rw [scanMarks,lookup,extend_index reader seen entry keep,ih _ unique.2 later,endnoteTargets]
    cases entry.2.all (fun key => decide (key ∈ seen)) <;> simp

/-- The only accepted endnote of the two arrangements appears after the paragraph. -/
private theorem scan_marks_witness :
    scanMarks .ocaml [] [referenceEntry markedParagraph,referenceEntry markedEnding] =
      if endnoteTargets [] [referenceEntry markedParagraph,referenceEntry markedEnding] then
        some ([] ++ [referenceEntry markedParagraph,referenceEntry markedEnding].flatMap markBlock)
      else none :=
  scan_marks .ocaml _ _ (by decide) (by simp)

/-- First bytes, including the start of the second cluster, are the only legal targets. -/
private theorem forward_mark_examples :
    scanMarks .rust [] [referenceEntry markedParagraph,referenceEntry markedEnding] = some [("p",0),("p",3)] ∧
    scanMarks .haskell [] [referenceEntry markedEnding,referenceEntry markedParagraph] = none ∧
    scanMarks .ocaml [] [referenceEntry markedParagraph,
      referenceEntry {markedEnding with role := .endnote "p" 1 none 2 none}] = none ∧
    scanMarks .racket [] [referenceEntry markedTitle] = some [] ∧
    referenceMember .ocaml [("p",0),("p",3)] ("p",1) = false := by
  exact ⟨rfl,rfl,rfl,rfl,rfl⟩

/-- On a successful nonparallel note the wire kind decides the writing direction. -/
private theorem side_selected (page : Option Bool) (area : Option NoteBand) (kind : String) (cell : Nat)
    (side : Bool) (accepted : measuredKind .spec page area kind cell = .inr (.inl side)) :
    page = some side := by
  unfold measuredKind at accepted
  split at accepted
  · split at accepted
    · split at accepted <;> cases accepted
    · contradiction
  · split at accepted
    · contradiction
    · rename_i other pageOk
      cases accepted
      simp only [noteKind] at pageOk
      split at pageOk
      · contradiction
      · rename_i ok
        split at pageOk
        · cases pageOk
          simpa using ok
        · contradiction

/-- The measured note retains the page direction for the choice of diagnostic. -/
def noteOrientation (frame : DocumentFrame) (note : PreparedNote) : Prop :=
  ∀ side, note.mode = .inl side → frame.vertical = side

/-- A prepared note keeps the mode returned by the geometry check. -/
private theorem note_keeps_mode (frame : DocumentFrame) (value : JsonDatum) (mode : Bool ⊕ Nat)
    (measure inset : Nat) (note : PreparedNote)
    (valid : noteBody .spec frame value mode measure inset = .ok note) : note.mode = mode := by
  simp only [noteBody,bind,Except.bind,pure,Except.pure] at valid
  split at valid <;> try contradiction
  split at valid <;> try contradiction
  split at valid <;> try contradiction
  cases valid
  rfl

/-- Either the format is parallel or the page direction uniquely fixes the margin note kind. -/
theorem read_note_orientation (request : JsonDatum) (frame : DocumentFrame) (value : JsonDatum)
    (note : PreparedNote) (valid : readNote .spec request frame value = .ok note) :
    noteOrientation frame note := by
  simp only [readNote,bind,Except.bind] at valid
  cases h : noteGeometry .spec request frame value with
  | error => rw [h] at valid; contradiction
  | ok triple =>
    obtain ⟨mode,measure,inset⟩ := triple
    rw [h] at valid
    intro side selected
    rw [note_keeps_mode frame value mode measure inset note valid] at selected
    subst mode
    simp only [noteGeometry] at h
    cases chosen : measuredKind .spec (notePage frame) (documentBand request)
        ((ruleString (noteField "kind" value)).getD "") (noteNumber "inline" (noteDimensions value)) with
    | inl => rw [chosen] at h; contradiction
    | inr setting =>
      simp only [chosen] at h
      split at h <;> try contradiction
      cases setting with
      | inr => cases h
      | inl actual =>
        cases h
        have matchesPage := side_selected _ _ _ _ _ chosen
        unfold notePage at matchesPage
        split at matchesPage <;> simp at matchesPage
        exact matchesPage

/-- A correctly measured vertical note supplies a concrete accepted input. -/
def preparedSide : PreparedNote :=
  ⟨⟨"n",.body,noteExampleText⟩,"p",0,.inl true,2,paragraphStyle .spec noteExampleText⟩

/-- The sidenote and its body paragraph use the same vertical page. -/
private theorem read_note_orientation_witness :
    noteOrientation noteFrame preparedSide :=
  read_note_orientation noteRequest noteFrame markedNote _ (by rfl)

/-- Successful list traversal preserves a property of every result in the same input order. -/
private theorem every_attachment {α : Type} (read : JsonDatum → Except String α) (test : α → Prop)
    (holds : ∀ item x, read item = .ok x → test x) (items : List JsonDatum) (xs : List α)
    (valid : readAttachments read items = .ok xs) : ∀ x ∈ xs, test x := by
  induction items generalizing xs with
  | nil => simp [readAttachments] at valid; subst xs; simp
  | cons item rest ih =>
    simp only [readAttachments,bind,Except.bind,pure,Except.pure] at valid
    split at valid <;> try contradiction
    rename_i first good
    split at valid <;> try contradiction
    rename_i later done
    cases valid
    intro x member
    rcases List.mem_cons.mp member with rfl | found
    · exact holds item _ good
    · exact ih later done x found

/-- The diagnostic for each note may use either the verified flag or the document direction. -/
theorem note_orientations (request : JsonDatum) (frame : DocumentFrame) (notes : List PreparedNote)
    (valid : measuredNotes .spec request frame = .ok notes) :
    ∀ note ∈ notes, noteOrientation frame note := by
  simp only [measuredNotes,bind,Except.bind] at valid
  split at valid <;> try contradiction
  exact every_attachment _ _ (read_note_orientation request frame) _ notes valid

/-- The marked note is present, so the quantified property is nonvacuous. -/
private theorem note_orientations_witness :
    noteOrientation noteFrame preparedSide :=
  note_orientations noteRequest noteFrame [preparedSide] (by rfl) preparedSide (by simp)

/-- A singleton input supplies the orientation of every element of its result. -/
private theorem prepared_side_valid :
    ∀ note ∈ [preparedSide], noteOrientation noteFrame note :=
  note_orientations noteRequest noteFrame _ (by rfl)

/-- Rust retains the flag from note validation.
The other readers use the document direction after checking for a parallel note. -/
def missingTarget (reader : SavedReader) (frame : DocumentFrame) (note : PreparedNote) : String :=
  match note.mode with
  | .inr _ => "a parallel note must reference the start of a body cluster"
  | .inl flag =>
    let side := match reader with
      | .rust => flag
      | _ => frame.vertical
    if side then "a sidenote must reference the start of a body cluster"
    else "a footnote must reference the start of a body cluster"

/-- Either source of the note kind gives the same reason for a missing target. -/
theorem missing_target (reader : SavedReader) (frame : DocumentFrame) (note : PreparedNote)
    (valid : noteOrientation frame note) :
    missingTarget reader frame note = missingTarget .spec frame note := by
  cases h : note.mode with
  | inr => simp [missingTarget,h]
  | inl side =>
    have direction := valid side h
    cases reader <;> simp [missingTarget,h,direction]

/-- The verified sidenote flag supplies the same reason as the vertical page. -/
private theorem missing_target_witness :
    missingTarget .rust noteFrame preparedSide = missingTarget .spec noteFrame preparedSide :=
  missing_target .rust _ _ (read_note_orientation_witness)

/-- Pictures and tables each have one diagnostic for the first missing pair. -/
def allTargets (reader : SavedReader) (marks targets : List (String × Nat)) : Bool :=
  match reader with
  | .haskell => targets.all (referenceMember reader marks)
  | .spec => targets.all fun mark => decide (mark ∈ marks)
  | _ => !(targets.any fun mark => !(referenceMember reader marks mark))

/-- Stopping at the first missing pair succeeds exactly when every target is present. -/
theorem all_targets (reader : SavedReader) (marks targets : List (String × Nat)) :
    allTargets reader marks targets = true ↔ targets ⊆ marks := by
  have subset : targets ⊆ marks ↔ ∀ x ∈ targets, x ∈ marks := by
    exact ⟨fun h _ mem => h mem,fun h _ mem => h _ mem⟩
  cases reader <;> simp [allTargets,reference_member,subset,List.all_eq_true]

/-- Distinct objects may select the very same position. -/
private theorem all_targets_witness :
    allTargets .haskell [("p",3)] [("p",3),("p",3)] = true ↔ [("p",3),("p",3)] ⊆ [("p",3)] :=
  all_targets .haskell _ _

/-- The first missing note determines the diagnostic, including its kind. -/
def noteLookup (reader : SavedReader) (frame : DocumentFrame) (marks : List (String × Nat)) :
    List PreparedNote → Option String
  | [] => none
  | note :: notes =>
    if referenceMember reader marks (note.target,note.byte) then noteLookup reader frame marks notes
    else some (missingTarget reader frame note)

/-- A successful note lookup covers every target, independently of the notes' kinds. -/
theorem note_lookup (reader : SavedReader) (frame : DocumentFrame) (marks : List (String × Nat))
    (notes : List PreparedNote) (valid : ∀ note ∈ notes, noteOrientation frame note) :
    noteLookup reader frame marks notes = noteLookup .spec frame marks notes ∧
      (noteLookup reader frame marks notes = none ↔ notes.map (fun n => (n.target,n.byte)) ⊆ marks) := by
  induction notes with
  | nil => simp [noteLookup]
  | cons note notes ih =>
    have head := valid note (by simp)
    have rest := ih fun n member => valid n (List.mem_cons_of_mem _ member)
    simp only [noteLookup,reference_member,missing_target reader frame note head,List.map_cons,List.cons_subset]
    by_cases member : (note.target,note.byte) ∈ marks
    · simpa only [member,decide_true,ite_true,true_and] using rest
    · simp [member]

/-- A missing note is visible to the caller. -/
private theorem note_lookup_witness :
    noteLookup .rust noteFrame [] [preparedSide] = noteLookup .spec noteFrame [] [preparedSide] ∧
      (noteLookup .rust noteFrame [] [preparedSide] = none ↔
        [preparedSide].map (fun n => (n.target,n.byte)) ⊆ []) :=
  note_lookup .rust _ _ _ prepared_side_valid

/-- The mark stores the requested target separately from the object's own identifier. -/
def markPair (mark : AttachmentMark) : String × Nat := (mark.target,mark.byte)

/-- Reference errors have no input line prefix, unlike the earlier field checks. -/
def objectLookup (reader : SavedReader) (frame : DocumentFrame) (marks : List (String × Nat))
    (assets : Attachments) : Option String :=
  if !allTargets reader marks (assets.pictures.map fun p => markPair p.mark) then some figureTarget
  else if !allTargets reader marks (assets.tables.map fun t => markPair t.mark) then some tableTarget
  else noteLookup reader frame marks assets.notes

/-- The three checked groups are tested strictly in the order pictures, tables, notes. -/
theorem object_lookup (reader : SavedReader) (frame : DocumentFrame) (marks : List (String × Nat))
    (assets : Attachments) (valid : ∀ note ∈ assets.notes, noteOrientation frame note) :
    objectLookup reader frame marks assets = objectLookup .spec frame marks assets := by
  have same (keys : List (String × Nat)) : allTargets reader marks keys = allTargets .spec marks keys := by
    rw [Bool.eq_iff_iff,all_targets,all_targets]
  simp only [objectLookup,same,(note_lookup reader frame marks assets.notes valid).1]

/-- Two objects follow a note with the same body reference. -/
def referencedContent : Attachments :=
  ⟨[preparedSide],[⟨⟨"i","p",0⟩,9,12,(2,1),none⟩],[⟨⟨"t","p",0⟩,8,6,5,[9,7],some 0,true,true⟩]⟩

/-- A single body mark suffices for all three attachment kinds. -/
private theorem object_lookup_witness :
    objectLookup .ocaml noteFrame [("p",0)] referencedContent =
      objectLookup .spec noteFrame [("p",0)] referencedContent :=
  object_lookup .ocaml _ _ _ prepared_side_valid

/-- The three lists of legal references can be checked without comparing their sizes. -/
theorem object_coverage (frame : DocumentFrame) (marks : List (String × Nat)) (assets : Attachments)
    (valid : ∀ note ∈ assets.notes, noteOrientation frame note) :
    objectLookup .spec frame marks assets = none ↔
      (assets.pictures.map fun p => markPair p.mark) ⊆ marks ∧
      (assets.tables.map fun t => markPair t.mark) ⊆ marks ∧
      (assets.notes.map fun n => (n.target,n.byte)) ⊆ marks := by
  have notes := (note_lookup .spec frame marks assets.notes valid).2
  rw [← all_targets .spec,← all_targets .spec,← notes,objectLookup]
  cases allTargets .spec marks (assets.pictures.map fun p => markPair p.mark) <;>
    cases allTargets .spec marks (assets.tables.map fun t => markPair t.mark) <;> simp

/-- No extra position is needed for a repeated mark on three objects. -/
private theorem object_coverage_witness :
    objectLookup .spec noteFrame [("p",0)] referencedContent = none ↔
      (referencedContent.pictures.map fun p => markPair p.mark) ⊆ [("p",0)] ∧
      (referencedContent.tables.map fun t => markPair t.mark) ⊆ [("p",0)] ∧
      (referencedContent.notes.map fun n => (n.target,n.byte)) ⊆ [("p",0)] :=
  object_coverage _ _ _ prepared_side_valid

/-- A document without attachments or endnotes may skip the construction of the body index. -/
def skipIndex (reader : SavedReader) (blocks : List PreparedBlock) (assets : Attachments) : Bool :=
  let empty := assets.notes.isEmpty && assets.pictures.isEmpty && assets.tables.isEmpty
  let ends := blocks.any PreparedBlock.endnote
  match reader with
  | .haskell | .spec => false
  | .rust => empty && blocks.all (fun b => !b.endnote)
  | .ocaml => !(ends || !empty)
  | .racket => !(ends || !assets.notes.isEmpty || !assets.pictures.isEmpty || !assets.tables.isEmpty)

/-- Every omitted index would be unused by all four kinds of dependent object. -/
theorem skip_index (reader : SavedReader) (blocks : List PreparedBlock) (assets : Attachments)
    (skipped : skipIndex reader blocks assets = true) :
    assets.notes = [] ∧ assets.pictures = [] ∧ assets.tables = [] ∧ blocks.any PreparedBlock.endnote = false := by
  cases reader <;>
    simp [skipIndex,List.all_eq_true,and_assoc,and_comm,and_left_comm] at skipped ⊢ <;> exact skipped

/-- The ordinary paragraph remains valid in the absence of all attachments. -/
private theorem skip_index_witness :
    (⟨[],[],[]⟩ : Attachments).notes = [] ∧ (⟨[],[],[]⟩ : Attachments).pictures = [] ∧
      (⟨[],[],[]⟩ : Attachments).tables = [] ∧
      [markedParagraph].any PreparedBlock.endnote = false :=
  skip_index .rust [markedParagraph] ⟨[],[],[]⟩ (by rfl)

/-- A scan of ordinary paragraphs and titles has no endnote condition to fail. -/
private theorem no_endnote_targets (blocks : List PreparedBlock)
    (plain : ∀ block ∈ blocks, block.endnote = false) (seen : List (String × Nat)) :
    endnoteTargets seen (blocks.map referenceEntry) = true := by
  induction blocks generalizing seen with
  | nil => rfl
  | cons block rest ih =>
    have head := plain block (by simp)
    have absent : (referenceEntry block).2 = none := by
      cases h : block.role <;> simp [PreparedBlock.endnote,referenceEntry,h] at head ⊢
    rw [List.map_cons,endnoteTargets,absent]
    exact ih (fun b hit => plain b (List.mem_cons_of_mem _ hit)) _

/-- A failed earlier-body lookup takes precedence over any later attachment failure. -/
def earlierReason : String := "an endnote must reference the start of an earlier body cluster"

/-- The page check precedes registration and the complete name set precedes lookup. -/
def references (reader : SavedReader) (line : Nat) (frame : DocumentFrame)
    (blocks : List PreparedBlock) (assets : Attachments) : Option String := do
  if let some reason := roleIssue reader line frame blocks then return reason
  if !documentDistinct reader (registeredIds blocks assets) then return duplicateName
  if skipIndex reader blocks assets then return ← none
  match scanMarks reader [] (blocks.map referenceEntry) with
  | none => some earlierReason
  | some marks => objectLookup reader frame marks assets

/-- Distinct global names imply that no body index entry is overwritten. -/
private theorem entry_names (blocks : List PreparedBlock) (assets : Attachments)
    (valid : (registeredIds blocks assets).Nodup) :
    ((blocks.map referenceEntry).map fun item => item.1.1).Nodup := by
  have distinct : (blocks.map (·.id)).Nodup := valid.sublist (List.sublist_append_left _ _)
  simpa [List.map_map,Function.comp_def,referenceEntry] using distinct

/-- The optimized scan and the complete scan respect the same diagnostic priority. -/
theorem reference_checks (reader : SavedReader) (line : Nat) (frame : DocumentFrame)
    (blocks : List PreparedBlock) (assets : Attachments)
    (valid : ∀ note ∈ assets.notes, noteOrientation frame note) :
    references reader line frame blocks assets = references .spec line frame blocks assets := by
  simp only [references,role_issue reader,document_distinct reader]
  cases roleIssue .spec line frame blocks with
  | some => rfl
  | none =>
    by_cases unique : (registeredIds blocks assets).Nodup
    · have names := entry_names blocks assets unique
      have scan r := scan_marks r [] (blocks.map referenceEntry) names (by simp)
      have always : skipIndex .spec blocks assets = false := rfl
      simp only [documentDistinct,unique,decide_true,Bool.not_true,Bool.false_eq_true,ite_false,scan,always]
      cases h : skipIndex reader blocks assets with
      | false =>
        cases endnoteTargets [] (blocks.map referenceEntry) with
        | false => rfl
        | true => exact object_lookup reader _ _ _ valid
      | true =>
        obtain ⟨notes,pictures,tables,plain⟩ := skip_index reader blocks assets h
        rw [no_endnote_targets blocks (by simpa using plain)]
        simp [objectLookup,notes,pictures,tables,allTargets,noteLookup]
    · simp [documentDistinct,unique]

/-- All input arrays and one earlier endnote are present. -/
private theorem reference_checks_witness :
    references .ocaml 1 noteFrame [markedParagraph,markedEnding] referencedContent =
      references .spec 1 noteFrame [markedParagraph,markedEnding] referencedContent :=
  reference_checks .ocaml _ _ _ _ prepared_side_valid

/-- All ordinary cluster starts are visible to pictures, tables and the nonterminal notes. -/
def bodyIndex (blocks : List PreparedBlock) : List (String × Nat) :=
  (blocks.map referenceEntry).flatMap markBlock

/-- The downstream builder may assume unique names, legal roles and every reference condition. -/
def resolvedReferences (line : Nat) (frame : DocumentFrame) (blocks : List PreparedBlock)
    (assets : Attachments) : Prop :=
  roleIssue .spec line frame blocks = none ∧
  (registeredIds blocks assets).Nodup ∧
  endnoteTargets [] (blocks.map referenceEntry) = true ∧
  (assets.pictures.map fun p => markPair p.mark) ⊆ bodyIndex blocks ∧
  (assets.tables.map fun t => markPair t.mark) ⊆ bodyIndex blocks ∧
  (assets.notes.map fun n => (n.target,n.byte)) ⊆ bodyIndex blocks

/-- Each listed reference condition is both necessary and sufficient after decoding the fields. -/
theorem resolved_references (reader : SavedReader) (line : Nat) (frame : DocumentFrame)
    (blocks : List PreparedBlock) (assets : Attachments)
    (valid : ∀ note ∈ assets.notes, noteOrientation frame note) :
    references reader line frame blocks assets = none ↔ resolvedReferences line frame blocks assets := by
  rw [reference_checks reader line frame blocks assets valid]
  unfold references resolvedReferences
  cases roleIssue .spec line frame blocks with
  | some => simp
  | none =>
    by_cases unique : (registeredIds blocks assets).Nodup
    · have scan := scan_marks .spec [] (blocks.map referenceEntry) (entry_names blocks assets unique) (by simp)
      simp only [documentDistinct,unique,decide_true,Bool.not_true,skipIndex,Bool.false_eq_true,ite_false,scan,
        List.nil_append,true_and,bodyIndex]
      cases endnoteTargets [] (blocks.map referenceEntry) with
      | false => simp
      | true => simpa using object_coverage frame ((blocks.map referenceEntry).flatMap markBlock) assets valid
    · simp [documentDistinct,unique]

/-- All four classes of references have valid targets in the earlier paragraph. -/
private theorem resolved_references_witness :
    references .racket 2 noteFrame [markedParagraph,markedEnding] referencedContent = none ↔
      resolvedReferences 2 noteFrame [markedParagraph,markedEnding] referencedContent :=
  resolved_references .racket _ _ _ _ prepared_side_valid

/-- The repeated paragraph wins before the forward endnote, then the first bad picture wins before the table. -/
private theorem reference_priority :
    references .rust 2 noteFrame [markedParagraph,markedEnding] referencedContent = none ∧
    references .haskell 3 noteFrame [markedEnding,markedParagraph,markedParagraph] referencedContent =
      some "duplicate block identifier" ∧
    references .ocaml 3 noteFrame [markedEnding,markedParagraph] referencedContent =
      some "an endnote must reference the start of an earlier body cluster" ∧
    references .racket 3 noteFrame [markedTitle] referencedContent =
      some "an illustration must reference the start of a body cluster" ∧
    references .rust 3 noteFrame [markedTitle] { referencedContent with pictures := [] } =
      some "a table must reference the start of a body cluster" ∧
    references .ocaml 3 noteFrame [markedTitle] ⟨[preparedSide],[],[]⟩ =
      some "a sidenote must reference the start of a body cluster" := by
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- The next computation receives all arrays only when the name and mark checks have succeeded. -/
def referenceAnswer (reader : SavedReader) (next : AttachmentContent) : AttachmentContent :=
  fun assets styles line id input =>
    match input with
    | .paragraph _ => next assets styles line id input
    | .document _ frame blocks =>
      match references reader line frame blocks assets with
      | some reason => .inl reason
      | none => next assets styles line id input

/-- Validate all references in any split of a finite stream. -/
def referenceRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (next : AttachmentContent) : List (List UInt8) → Transcript :=
  attachmentRun reader rows width ideograph (referenceAnswer reader next)

/-- Preserve the earlier checked fields and expose exactly the validated reference conditions. -/
def referenceDomain (assets : Attachments) (line : Nat) (request : BlockRequest) : Prop :=
  attachmentDomain assets request ∧ match request with
  | .paragraph _ => True
  | .document _ frame blocks => resolvedReferences line frame blocks assets

/-- All malformed reference paths terminate before the paragraph builder. -/
theorem reference_domain (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (left right : AttachmentContent)
    (agree : ∀ assets line id request, referenceDomain assets line request →
      left assets (blockStyles .spec request) line id request = right assets (blockStyles .spec request) line id request)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    referenceRun reader rows width ideograph left chunks =
      referenceRun .spec rows width (fun _ => false) right parts := by
  apply attachment_domain reader rows checked _ _ _ _ _ chunks parts bytes
  intro assets line id request valid
  cases request with
  | paragraph value => exact agree assets line id (.paragraph value) ⟨valid,trivial⟩
  | document body frame blocks =>
    have direction := note_orientations body frame assets.notes valid.1.2
    simp only [referenceAnswer,reference_checks reader line frame blocks assets direction]
    cases h : references .spec line frame blocks assets with
    | some => rfl
    | none =>
      exact agree assets line id (.document body frame blocks)
        ⟨valid,(resolved_references .spec line frame blocks assets direction).mp h⟩

/-- Reference validation remains stable across a split in the header. -/
private theorem reference_domain_witness :
    referenceRun .ocaml [] (fun _ => none) (fun _ => true) (fun _ _ => blockMarker)
      [attachmentMessage.take 103,attachmentMessage.drop 103] =
      referenceRun .spec [] (fun _ => none) (fun _ => false) (fun _ _ => blockMarker) [attachmentMessage] :=
  reference_domain .ocaml [] (by decide) _ _ _ _ (by intros; rfl) _ _ (by simp)

/-- A common continuation receives the same checked positions under all input partitions. -/
theorem reference_run (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (next : AttachmentContent)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    referenceRun reader rows width ideograph next chunks =
      referenceRun .spec rows width (fun _ => false) next parts := by
  exact reference_domain reader rows checked _ _ _ _ (by intros; rfl) chunks parts bytes

/-- The valid marks still reach the builder when the last chunk is empty. -/
private theorem reference_run_witness :
    referenceRun .haskell [] (fun _ => none) (fun _ => false) (fun _ _ => blockMarker) [attachmentMessage,[]] =
      referenceRun .spec [] (fun _ => none) (fun _ => false) (fun _ _ => blockMarker) [attachmentMessage] :=
  reference_run .haskell [] (by decide) _ _ _ _ _ (by simp)

/-- All six pairs preserve the terminal outcome and earlier records through reference validation. -/
theorem reference_pairs (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool)
    (next : AttachmentContent) (r h o k : List (List UInt8))
    (hsBytes : r.flatten = h.flatten) (mlBytes : r.flatten = o.flatten) (rkBytes : r.flatten = k.flatten) :
    sixTranscripts (referenceRun .rust rows width ideograph next r)
      (referenceRun .haskell rows width ideograph next h)
      (referenceRun .ocaml rows width ideograph next o)
      (referenceRun .racket rows width ideograph next k) := by
  rw [reference_run .rust rows checked _ _ _ r r rfl,reference_run .haskell rows checked _ _ _ h r hsBytes.symm,
    reference_run .ocaml rows checked _ _ _ o r mlBytes.symm,reference_run .racket rows checked _ _ _ k r rkBytes.symm]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- The two references span different chunks in the four readers. -/
private theorem reference_pairs_witness :
    sixTranscripts (referenceRun .rust [] (fun _ => some '=') (fun _ => false)
      (fun _ _ => blockMarker) [attachmentMessage])
      (referenceRun .haskell [] (fun _ => some '=') (fun _ => false)
      (fun _ _ => blockMarker) [attachmentMessage.take 17,attachmentMessage.drop 17])
      (referenceRun .ocaml [] (fun _ => some '=') (fun _ => false)
      (fun _ _ => blockMarker) [attachmentMessage,[]])
      (referenceRun .racket [] (fun _ => some '=') (fun _ => false)
      (fun _ _ => blockMarker) [[],attachmentMessage]) :=
  reference_pairs [] (by decide) (fun _ => some '=') (fun _ => false)
    (fun _ _ => blockMarker) [attachmentMessage] [attachmentMessage.take 17,attachmentMessage.drop 17]
    [attachmentMessage,[]] [[],attachmentMessage] (by simp) (by simp) (by simp)

end Jlreq.Wire
