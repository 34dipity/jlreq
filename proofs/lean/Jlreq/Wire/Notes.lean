-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Wire.Replies

/-!
# Measured document notes

The requested page determines the diagnostic for a missing note area or an incompatible direction.
Each note then inherits a whole-cell paragraph measure and retains its target and byte position.
Name resolution follows the remaining document arrays.
-/

namespace Jlreq.Wire

/-- The Rust adapter falls back to one unit when a complete note cell cannot fit.
The other readers take the remainder before clamping the width. -/
def marginMeasure (reader : SavedReader) (width cell : Nat) : Nat :=
  match reader with
  | .rust => if cell == 0 || cell > width then 1 else width - width % cell
  | .haskell | .ocaml | .racket => max 1 (width - width % cell)
  | .spec => if cell > width then 1 else width - width % cell

/-- All positive cells give the same paragraph measure, including an oversized first cell. -/
theorem margin_measure (reader : SavedReader) (width cell : Nat) (positive : 0 < cell) :
    marginMeasure reader width cell = marginMeasure .spec width cell := by
  by_cases oversized : width < cell
  · cases reader <;> simp [marginMeasure,oversized,Nat.mod_eq_of_lt oversized]
  · have bound := Nat.mod_lt width positive
    have fit : 1 ≤ width - width % cell := by omega
    cases reader <;> simp [marginMeasure,oversized,Nat.ne_of_gt positive,Nat.max_eq_right fit]

/-- A three-unit cell leaves an inset of two. -/
private theorem margin_measure_witness :
    marginMeasure .rust 20 3 = marginMeasure .spec 20 3 :=
  margin_measure .rust 20 3 (by decide)

/-- The measure of a parallel area comes directly from two positive page dimensions. -/
def documentBand (request : JsonDatum) : Option NoteBand :=
  (pageParallelArea (noteField "page" request)).map fun area =>
    ⟨noteNumber "em" area,bandCells area⟩

/-- An accepted area retains both factors of its original width. -/
private theorem note_band_area (vertical : Bool) (body inline : Nat) (area : JsonDatum)
    (valid : (readParallelArea .spec vertical body inline area).isSome = true) :
    0 < noteNumber "em" area * bandCells area := by
  obtain ⟨value,accepted⟩ := Option.isSome_iff_exists.mp valid
  unfold readParallelArea at accepted
  split at accepted
  · contradiction
  simp only [bind,Option.bind_eq_some_iff] at accepted
  obtain ⟨_,_,_,_,_,em,_,chars,_⟩ := accepted
  simp [guard] at em chars
  exact Nat.mul_pos (note_dimension area "em" em) (note_dimension area "characters_per_line" chars)

/-- Selecting the page axes requires successful validation of an optional note area. -/
private theorem note_band_size (vertical : Bool) (size expanded : GridSize) (page : JsonDatum)
    (valid : parallelGrid .spec vertical size page = some expanded)
    (area : JsonDatum) (member : pageParallelArea page = some area) :
    0 < noteNumber "em" area * bandCells area := by
  rcases size with ⟨width,height,measure⟩
  simp only [parallelGrid,member,bind,Option.bind_eq_some_iff] at valid
  obtain ⟨value,h,_⟩ := valid
  exact note_band_area _ _ _ _ (Option.isSome_iff_exists.mpr ⟨_,h⟩)

/-- A successful document header cannot expose a zero-width band to later note validation. -/
theorem document_band (request : JsonDatum) (frame : DocumentFrame)
    (accepted : readFrame .spec request = .ok frame) (band : NoteBand) (selected : band ∈ documentBand request) :
    0 < band.cell * band.cells := by
  cases page : noteMember "page" request with
  | none => simp only [documentBand,noteField,page] at selected
            contradiction
  | some body =>
    simp only [documentBand,noteField,page,Option.getD_some,Option.mem_def,Option.map_eq_some_iff] at selected
    obtain ⟨area,h,rfl⟩ := selected
    cases grid : readPage .spec request body with
    | error =>
      cases obj : objectBody (some request) <;>
        simp [readFrame,readGrid,page,grid,obj,bind,Except.bind] at accepted
      all_goals repeat' split at accepted
      all_goals contradiction
    | ok value =>
      simp only [readPage,bind,Except.bind] at grid
      repeat' split at grid
      all_goals try contradiction
      all_goals exact note_band_size _ _ _ _ (by assumption) area h

/-- A vertical column has a three-cell band above its body. -/
def noteDocument : JsonDatum :=
  .object [("writing_mode".toList,.text "vertical-rl".toList),
    ("page".toList,.object [("em".toList,.number 8),("characters_per_line".toList,.number 4),
      ("lines_per_column".toList,.number 1),("columns".toList,.number 1),
      ("line_gap".toList,.number 0),("column_gap".toList,.number 0),("parallel_area".toList,adjacentBand)]),
    ("blocks".toList,.array [])]

/-- The reserved area increases the height but leaves the column measure unchanged. -/
def noteFrame : DocumentFrame :=
  ⟨true,.page (8,47,32) ⟨1,by decide⟩,32,[]⟩

/-- A five-unit cell and three characters give the selected measure. -/
private theorem document_band_witness :
    0 < (⟨5,3⟩ : NoteBand).cell * (⟨5,3⟩ : NoteBand).cells :=
  document_band noteDocument noteFrame rfl ⟨5,3⟩ rfl

/-- Get the outer note and nested measurement fields without losing absent or malformed values. -/
def noteDimensions (value : JsonDatum) : JsonDatum :=
  noteField "size" (noteField "text" value)

/-- The note kind is read by the earlier page check.
All failures in the remaining group share its diagnostic. -/
def noteInputFields (reader : SavedReader) (value : JsonDatum) : Bool :=
  let closed := closedInput ["id","kind","text","anchor"] value
  let key := hasRuleText (noteField "id" value)
  let anchor := savedMark reader (noteField "anchor" value)
  let cell := savedMeasure reader .dimension (noteField "inline" (noteDimensions value))
  match reader with
  | .ocaml => closed && cell && key && anchor
  | .racket => closed && anchor && key && cell
  | _ => closed && key && anchor && cell

/-- Reading the mark before the cell or the cell before the mark selects the same group error. -/
theorem note_input_fields (reader : SavedReader) (value : JsonDatum) :
    noteInputFields reader value = noteInputFields .spec value := by
  simp only [noteInputFields,same_measure reader,same_mark reader]
  cases reader <;> simp [Bool.and_assoc,Bool.and_left_comm,Bool.and_comm]

/-- A nonempty vertical note references the first byte of a body paragraph. -/
def markedNote : JsonDatum :=
  .object [("id".toList,.text ['n']),("kind".toList,.text "sidenote".toList),
    ("anchor".toList,.object [("block_id".toList,.text ['p']),("offset".toList,.number 0)]),
    ("text".toList,.object [("source".toList,.text ['注']),("frame".toList,.text "full-em".toList),
      ("size".toList,.object [("inline".toList,.number 6),("block".toList,.number 6)]),
      ("clusters".toList,.array [.object [("range".toList,.array [.number 0,.number 3]),
        ("advance".toList,.number 6)]])])]

/-- The mark and dimension checks can both succeed. -/
private theorem note_input_fields_witness : noteInputFields .ocaml markedNote = noteInputFields .spec markedNote :=
  note_input_fields .ocaml markedNote

/-- Only the requested note class can select an outer diagnostic. -/
def noteError (kind : String) : String :=
  if kind == "parallel" then "invalid parallel note"
  else if kind == "sidenote" then "invalid sidenote"
  else "invalid footnote"

/-- The writing direction matters only when the request has a page. -/
def notePage (frame : DocumentFrame) : Option Bool :=
  match frame.grid with
  | .page .. => some frame.vertical
  | _ => none

/-- Read the available page, then the mark and cell.
The returned triple contains the placement class, the measure and the inset. -/
def noteGeometry (reader : SavedReader) (request : JsonDatum) (frame : DocumentFrame) (value : JsonDatum) :
    Except String ((Bool ⊕ Nat) × Nat × Nat) :=
  let kind := (ruleString (noteField "kind" value)).getD ""
  let cell := noteNumber "inline" (noteDimensions value)
  match measuredKind reader (notePage frame) (documentBand request) kind cell with
  | .inl reason => .error reason
  | .inr mode =>
    if noteInputFields reader value then
      match mode with
      | .inl _ => .ok (mode,marginMeasure reader frame.measure cell,frame.measure % cell)
      | .inr width => .ok (mode,width,0)
    else .error (noteError kind)

/-- The page check precedes the first note field and a reserved area supplies exactly its own width. -/
theorem note_geometry (reader : SavedReader) (request : JsonDatum) (frame : DocumentFrame) (value : JsonDatum)
    (accepted : readFrame .spec request = .ok frame) :
    noteGeometry reader request frame value = noteGeometry .spec request frame value := by
  simp only [noteGeometry,measured_kind reader _ _ _ _ (document_band request frame accepted),note_input_fields reader]
  cases h : noteInputFields .spec value with
  | false => rfl
  | true =>
    have cell := note_dimension (noteDimensions value) "inline" (Bool.and_eq_true_iff.mp h).2
    rw [margin_measure reader _ _ cell]

/-- The 32-unit measure has room for five cells of six units each. -/
private theorem note_geometry_witness :
    noteGeometry .rust noteDocument noteFrame markedNote = noteGeometry .spec noteDocument noteFrame markedNote :=
  note_geometry .rust noteDocument noteFrame markedNote rfl

/-- Every byte of the original source belongs to a valid measured cluster. -/
def completeClusters (value : JsonDatum) : Bool :=
  inputClusters .spec (inputChars value) (noteField "clusters" value)

/-- Rust tests the source string, OCaml tests its byte length and the other readers test the clusters. -/
def vacantNote (reader : SavedReader) (value : JsonDatum) : Bool :=
  match reader with
  | .haskell | .racket =>
    match noteField "clusters" value with
    | .array items => items.isEmpty
    | _ => false
  | .ocaml => decide ((String.ofList (inputChars value)).utf8ByteSize = 0)
  | _ => (inputChars value).isEmpty

/-- Accepted coverage rules out a nonempty text with zero clusters and the converse. -/
theorem vacant_note (reader : SavedReader) (value : JsonDatum)
    (valid : completeClusters value = true) :
    vacantNote reader value = vacantNote .spec value := by
  unfold completeClusters at valid
  have empty := clusters_empty _ _ _ valid
  rw [String.utf8ByteSize_eq_zero_iff] at empty
  have equivalence : (inputChars value).isEmpty = true ↔ noteField "clusters" value = .array [] := by
    simpa using empty
  cases reader <;> simp only [vacantNote] <;> try rfl
  all_goals rw [Bool.eq_iff_iff,equivalence]
  · cases noteField "clusters" value <;> simp
  · simpa [String.utf8ByteSize_eq_zero_iff] using empty
  · cases noteField "clusters" value <;> simp

/-- An empty string with no clusters is a valid measurement before the note check. -/
def blankNote : JsonDatum := .object [("source".toList,.text []),("clusters".toList,.array [])]

/-- A note needs some source even when cluster coverage itself succeeds. -/
private theorem vacant_note_witness : vacantNote .haskell blankNote = vacantNote .spec blankNote :=
  vacant_note .haskell blankNote rfl

/-- A successful paragraph check leaves the original item and establishes cluster coverage. -/
theorem paragraph_coverage (document : Bool) (input value : JsonDatum)
    (accepted : paragraphFields .spec (readStyle .spec) document input = .ok value) :
    value = input ∧ completeClusters value = true := by
  simp only [paragraphFields,measuredCheck,optionResult] at accepted
  split at accepted
  · rename_i valid
    split at accepted
    · cases accepted
      refine ⟨rfl,?_⟩
      unfold completeClusters
      simp only [measuredIssue,measuredFault] at valid
      repeat' split at valid
      all_goals first | contradiction | simp_all
    · contradiction
  · contradiction

/-- The note body carries the document width and writing direction. -/
def noteExampleText : JsonDatum :=
  inheritedText {noteFrame with measure := 30}
    (match noteField "text" markedNote with | .object fields => fields | _ => [])

/-- The single Japanese scalar occupies the three bytes of the only cluster. -/
private theorem paragraph_coverage_witness :
    noteExampleText = noteExampleText ∧
      inputClusters .spec (inputChars noteExampleText) (noteField "clusters" noteExampleText) = true :=
  paragraph_coverage true noteExampleText noteExampleText rfl

/-- The note inherits document settings through an ordinary paragraph with its own identifier. -/
def noteParagraph (value : JsonDatum) : JsonDatum :=
  .object [("kind".toList,.text "paragraph".toList),("id".toList,noteField "id" value),
    ("text".toList,noteField "text" value)]

/-- Projecting the note text through a synthetic paragraph preserves its bounds. -/
private theorem note_options (frame : DocumentFrame) (value : JsonDatum) (block : PreparedBlock)
    (valid : wireDomain value = true) (success : prepareBlock .spec frame (noteParagraph value) = .ok block) :
    optionDomain block.text := by
  have domain := option_domain _ (lookup_domain "text" value valid)
  have original : noteField "text" (noteParagraph value) = noteField "text" value := by rfl
  unfold prepareBlock at success
  rw [original] at success
  repeat' split at success
  all_goals try contradiction
  all_goals
    simp only [pure,Except.pure] at success
    cases success
    rename_i fields h _
    rw [h] at domain
    exact domain

/-- Store the target byte, remaining inset and chosen style with the complete measured paragraph. -/
structure PreparedNote where
  /-- The borrowed identifier and text belong to the same input note. -/
  block : PreparedBlock
  /-- A paragraph identifier is resolved only after all document arrays have been read. -/
  target : String
  /-- The offset counts UTF-8 bytes in the original source. -/
  byte : Nat
  /-- A left value selects a footnote or sidenote and a right value gives the reserved measure. -/
  mode : Bool ⊕ Nat
  /-- A margin note starts after the unused part of the body measure. -/
  inset : Nat
  /-- The settings used for the note are independent of the body style. -/
  style : Option (List (String × String))

/-- Check all paragraph settings before the additional nonempty note constraint. -/
def noteBody (reader : SavedReader) (frame : DocumentFrame) (value : JsonDatum)
    (mode : Bool ⊕ Nat) (measure inset : Nat) : Except String PreparedNote := do
  let block ← prepareBlock reader {frame with measure} (noteParagraph value)
  let text ← paragraphFields reader (readStyle reader) true block.text
  if vacantNote reader text then
    return ← .error (noteError ((ruleString (noteField "kind" value)).getD ""))
  let mark := noteField "anchor" value
  return ⟨{block with text},noteName mark,noteNumber "offset" mark,mode,inset,paragraphStyle reader text⟩

/-- The original anchor and effective style survive only after a successful, nonempty measurement. -/
theorem note_body (reader : SavedReader) (frame : DocumentFrame) (value : JsonDatum)
    (mode : Bool ⊕ Nat) (measure inset : Nat) (valid : wireDomain value = true) :
    noteBody reader frame value mode measure inset = noteBody .spec frame value mode measure inset := by
  simp only [noteBody,prepared_block reader,read_style reader,bind,Except.bind]
  cases h : prepareBlock .spec {frame with measure} (noteParagraph value) with
  | error => rfl
  | ok block =>
    simp only [paragraph_fields reader _ _ _ (note_options _ _ _ valid h)]
    cases good : paragraphFields .spec (readStyle .spec) true block.text with
    | error => rfl
    | ok output =>
      have present := (paragraph_coverage _ _ _ good).2
      simp only [vacant_note reader output present,paragraphStyle,supplied_style reader]

/-- Identifiers, bounds and numbers are checked on a successful note. -/
private theorem marked_domain : wireDomain markedNote = true := by
  simp [markedNote,wireDomain,boundedDatum,uniqueKeys,integerValues,keyCount] <;> decide +kernel

/-- A vertical note keeps its mark even when the line starts with a two-unit inset. -/
private theorem note_body_witness :
    noteBody .racket noteFrame markedNote (.inl true) 30 2 = noteBody .spec noteFrame markedNote (.inl true) 30 2 :=
  note_body .racket noteFrame markedNote (.inl true) 30 2 marked_domain

/-- The page predicate runs before the text, including on an ill-typed note. -/
def readNote (reader : SavedReader) (request : JsonDatum) (frame : DocumentFrame) (value : JsonDatum) :
    Except String PreparedNote := do
  let (mode,measure,inset) ← noteGeometry reader request frame value
  noteBody reader frame value mode measure inset

/-- Each note keeps both its anchor and the measure of its own paragraph. -/
theorem read_note (reader : SavedReader) (request : JsonDatum) (frame : DocumentFrame) (value : JsonDatum)
    (accepted : readFrame .spec request = .ok frame) (valid : wireDomain value = true) :
    readNote reader request frame value = readNote .spec request frame value := by
  simp only [readNote,note_geometry reader _ _ _ accepted,note_body reader _ _ _ _ _ valid]

/-- The same vertical note passes both page and paragraph checks. -/
private theorem read_note_witness :
    readNote .ocaml noteDocument noteFrame markedNote = readNote .spec noteDocument noteFrame markedNote :=
  read_note .ocaml noteDocument noteFrame markedNote rfl marked_domain

/-- Absence denotes an empty array.
An explicit null is invalid. -/
def documentItems (name : String) (request : JsonDatum) : Except String (List JsonDatum) :=
  match noteMember name request with
  | none => .ok []
  | some (.array values) => .ok values
  | _ => .error ("invalid " ++ name)

/-- Members of any optional attachment array inherit the domain of the decoded request. -/
theorem document_items (name : String) (request : JsonDatum) (items : List JsonDatum)
    (domain : wireDomain request = true) (found : documentItems name request = .ok items) :
    items.all wireDomain = true := by
  rw [List.all_eq_true]
  have valid := lookup_domain name request domain
  unfold documentItems at found
  split at found
  · cases found
    simp
  · rename_i values present
    cases found
    simp only [noteField,present,Option.getD_some] at valid
    exact fun value member => item_domain _ value valid member
  · contradiction

/-- Add an optional attachment array to the page used by the witnesses. -/
def withNotes (value : JsonDatum) : JsonDatum :=
  match noteDocument with
  | .object fields => .object (("notes".toList,value) :: fields)
  | _ => .null

/-- The input fixture ends before any reference to a body paragraph is resolved. -/
def noteRequest : JsonDatum := withNotes (.array [markedNote])

/-- A complete page and nonempty note satisfy the decoded input bounds. -/
private theorem note_request_domain : wireDomain noteRequest = true := by
  simp [noteRequest,withNotes,noteDocument,adjacentBand,markedNote,wireDomain,boundedDatum,uniqueKeys,
    integerValues,keyCount] <;> decide +kernel

/-- The array contains an actual note. -/
private theorem document_items_witness :
    [markedNote].all wireDomain = true :=
  document_items "notes" noteRequest [markedNote] note_request_domain rfl

/-- Stop at the first failed element.
Every successful traversal returns one result per original item in input order. -/
def readAttachments {α : Type} (read : JsonDatum → Except String α) :
    List JsonDatum → Except String (List α)
  | [] => .ok []
  | value :: values => do
    let parsed ← read value
    let rest ← readAttachments read values
    return parsed :: rest

/-- A projection law for decoding attachments with different implementations. -/
private theorem attachment_steps {α : Type} (left right : JsonDatum → Except String α)
    (items : List JsonDatum) (agree : ∀ value ∈ items, left value = right value) :
    readAttachments left items = readAttachments right items := by
  induction items with
  | nil => rfl
  | cons value values ih =>
    rw [readAttachments,readAttachments,agree _ (List.mem_cons_self ..),
      ih (fun item member => agree item (List.mem_cons_of_mem _ member))]

/-- Read every note before the first illustration or table field. -/
def measuredNotes (reader : SavedReader) (request : JsonDatum) (frame : DocumentFrame) :
    Except String (List PreparedNote) := do
  let items ← documentItems "notes" request
  readAttachments (readNote reader request frame) items

/-- Array type, note class, position, dimensions and body are diagnosed in document order. -/
theorem measured_notes (reader : SavedReader) (request : JsonDatum) (frame : DocumentFrame)
    (valid : wireDomain request = true) (accepted : readFrame .spec request = .ok frame) :
    measuredNotes reader request frame = measuredNotes .spec request frame := by
  unfold measuredNotes
  cases found : documentItems "notes" request with
  | error => rfl
  | ok items =>
    apply attachment_steps
    intro value member
    exact read_note _ _ _ _ accepted (List.all_eq_true.mp (document_items _ _ _ valid found) value member)

/-- The array is present and its only note has a valid paragraph. -/
private theorem measured_notes_witness :
    measuredNotes .rust noteRequest noteFrame = measuredNotes .spec noteRequest noteFrame :=
  measured_notes .rust _ _ note_request_domain rfl

/-- Later fields see all decoded notes and the assignments of the original body paragraphs. -/
abbrev NoteContent := List PreparedNote → StyledContent

/-- Version one carries no note array.
A malformed version-two array reports the current document line. -/
def noteAnswer (reader : SavedReader) (next : NoteContent) : StyledContent :=
  fun styles line id input =>
    match input with
    | .paragraph _ => next [] styles line id input
    | .document request frame _ =>
      match measuredNotes reader request frame with
      | .error reason => .inl (lineReason line reason)
      | .ok notes => next notes styles line id input

/-- Run the stream through the note reader, including the earlier standalone refusal path. -/
def noteRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (next : NoteContent) : List (List UInt8) → Transcript :=
  compactRun reader rows width ideograph (noteAnswer reader next)

/-- Equality of later continuations is needed only on decoded input, even for a split request. -/
theorem compact_domain (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (left right : StyledContent)
    (agree : ∀ line id request, assignedDomain request →
      left (blockStyles .spec request) line id request = right (blockStyles .spec request) line id request)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    compactRun reader rows width ideograph left chunks =
      compactRun .spec rows width (fun _ => false) right parts := by
  rw [compact_run reader rows checked _ _ _ chunks parts bytes]
  unfold compactRun replyRun callerRun builderRun
  apply assigned_domain .spec _ _ _ parts parts rfl
  intro line id request valid
  cases request with
  | document => exact agree _ _ _ valid
  | paragraph value =>
    simp only [checkedBuilder,callerSelection]
    cases builderIssue .spec (appendixPairs rows) value with
    | some => rfl
    | none =>
      cases callerOffset .spec rows width (fun _ => false) value with
      | some => rfl
      | none => exact agree _ _ _ valid

/-- A document with a referenced sidenote, including a non-ASCII body and a six-unit note. -/
def markedMessage : List UInt8 :=
  ("{\"id\":\"n\",\"protocol\":\"jlreq.conformance/2\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"request\":{\"writing_mode\":\"vertical-rl\",\"page\":{\"em\":8,\"characters_per_line\":4,\"lines_per_column\":12,\"columns\":1,\"line_gap\":3,\"column_gap\":0}," ++
   "\"blocks\":[{\"kind\":\"paragraph\",\"id\":\"p\",\"text\":{\"source\":\"日\",\"size\":{\"inline\":8,\"block\":8},\"frame\":\"full-em\",\"clusters\":[{\"range\":[0,3],\"advance\":8}]}}]," ++
   "\"notes\":[{\"id\":\"n\",\"kind\":\"sidenote\",\"anchor\":{\"block_id\":\"p\",\"offset\":0},\"text\":{\"source\":\"注\",\"size\":{\"inline\":6,\"block\":6},\"frame\":\"full-em\",\"clusters\":[{\"range\":[0,3],\"advance\":6}],\"breaks\":[]}}]}}\n").toUTF8.data.toList

/-- The same continuation is sufficient when the chunks differ only by a cut. -/
private theorem compact_domain_witness :
    compactRun .rust [] (fun _ => none) (fun _ => true) (fun _ => blockMarker) [markedMessage] =
      compactRun .spec [] (fun _ => none) (fun _ => false) (fun _ => blockMarker) [[],markedMessage] :=
  compact_domain .rust [] (by decide) _ _ _ _ (by intros; rfl) _ _ (by simp)

/-- Every finite stream reaches the same ordered notes, refusal or first terminal error. -/
theorem note_run (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (next : NoteContent)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    noteRun reader rows width ideograph next chunks =
      noteRun .spec rows width (fun _ => false) next parts := by
  apply compact_domain reader rows checked _ _ _ _ _ chunks parts bytes
  intro line id request valid
  cases request with
  | paragraph => rfl
  | document body frame blocks =>
    simp only [noteAnswer,measured_notes reader _ _ valid.1 valid.2.1]

/-- A vertical note remains in the current document across the chunk boundary. -/
private theorem note_run_witness :
    noteRun .racket [] (fun _ => none) (fun _ => false) (fun _ _ => blockMarker)
      [markedMessage.take 74,markedMessage.drop 74] =
    noteRun .spec [] (fun _ => none) (fun _ => false) (fun _ _ => blockMarker) [markedMessage] :=
  note_run .racket [] (by decide) _ _ _ _ _ (by simp)

/-- All six pairs preserve the terminal outcome and earlier records through the last note. -/
theorem note_pairs (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool)
    (next : NoteContent) (r h o k : List (List UInt8))
    (hsBytes : r.flatten = h.flatten) (mlBytes : r.flatten = o.flatten) (rkBytes : r.flatten = k.flatten) :
    sixTranscripts (noteRun .rust rows width ideograph next r)
      (noteRun .haskell rows width ideograph next h)
      (noteRun .ocaml rows width ideograph next o)
      (noteRun .racket rows width ideograph next k) := by
  rw [note_run .rust rows checked _ _ _ r r rfl,note_run .haskell rows checked _ _ _ h r hsBytes.symm,
    note_run .ocaml rows checked _ _ _ o r mlBytes.symm,note_run .racket rows checked _ _ _ k r rkBytes.symm]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- The note and its referring paragraph span different chunks in the four readers. -/
private theorem note_pairs_witness :
    sixTranscripts (noteRun .rust [] (fun _ => some '=') (fun _ => false)
      (fun _ _ => blockMarker) [markedMessage])
      (noteRun .haskell [] (fun _ => some '=') (fun _ => false)
      (fun _ _ => blockMarker) [markedMessage.take 17,markedMessage.drop 17])
      (noteRun .ocaml [] (fun _ => some '=') (fun _ => false)
      (fun _ _ => blockMarker) [markedMessage,[]])
      (noteRun .racket [] (fun _ => some '=') (fun _ => false)
      (fun _ _ => blockMarker) [[],markedMessage]) :=
  note_pairs [] (by decide) (fun _ => some '=') (fun _ => false)
    (fun _ _ => blockMarker) [markedMessage] [markedMessage.take 17,markedMessage.drop 17]
    [markedMessage,[]] [[],markedMessage] (by simp) (by simp) (by simp)

/-- The next field reader receives an intact document and all its checked notes, or a standalone paragraph. -/
def noteDomain (notes : List PreparedNote) (request : BlockRequest) : Prop :=
  assignedDomain request ∧ match request with
  | .paragraph _ => notes = []
  | .document body frame _ => measuredNotes .spec body frame = .ok notes

/-- A later diagnostic cannot mask a malformed earlier note. -/
theorem note_domain (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (left right : NoteContent)
    (agree : ∀ notes line id request, noteDomain notes request →
      left notes (blockStyles .spec request) line id request = right notes (blockStyles .spec request) line id request)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    noteRun reader rows width ideograph left chunks =
      noteRun .spec rows width (fun _ => false) right parts := by
  apply compact_domain reader rows checked _ _ _ _ _ chunks parts bytes
  intro line id request valid
  cases request with
  | paragraph value => exact agree [] line id (.paragraph value) ⟨valid,rfl⟩
  | document body frame blocks =>
    simp only [noteAnswer,measured_notes reader _ _ valid.1 valid.2.1]
    cases read : measuredNotes .spec body frame with
    | error => rfl
    | ok notes => exact agree notes line id (.document body frame blocks) ⟨valid,read⟩

/-- Empty input chunks have no effect before or after a complete note. -/
private theorem note_domain_witness :
    noteRun .ocaml [] (fun _ => none) (fun _ => true) (fun _ _ => blockMarker) [[],markedMessage] =
      noteRun .spec [] (fun _ => none) (fun _ => false) (fun _ _ => blockMarker) [markedMessage,[]] :=
  note_domain .ocaml [] (by decide) _ _ _ _ (by intros; rfl) _ _ (by simp)

/-- The measure is 30, the inset is two units and the target is byte zero of paragraph p. -/
private theorem measured_note_result :
    measuredNotes .spec noteRequest noteFrame =
      .ok [⟨⟨"n",.body,noteExampleText⟩,"p",0,.inl true,2,paragraphStyle .spec noteExampleText⟩] := by
  rfl

/-- A missing band, an ill-typed array and a malformed first entry are different failures. -/
private theorem note_priorities :
    measuredNotes .ocaml (withNotes .null) noteFrame = .error "invalid notes" ∧
    measuredNotes .rust (withNotes (.array [.null,markedNote])) noteFrame =
      .error "a footnote requires a horizontal page" ∧
    noteGeometry .racket .null noteFrame (.object [("kind".toList,.text "parallel".toList)]) =
      .error "a parallel note requires a reserved area on the page" ∧
    marginMeasure .rust 5 6 = 1 ∧ marginMeasure .ocaml 6 6 = 6 := by
  exact ⟨rfl,rfl,rfl,rfl,rfl⟩

/-- A bad array on the third input line is fatal before the continuation can return a reply. -/
private theorem note_line_diagnostic :
    noteAnswer .ocaml (fun _ _ => blockMarker) [] 3 "n" (.document (withNotes .null) noteFrame []) =
      .inl "line 3: invalid notes" := by
  rfl

end Jlreq.Wire
