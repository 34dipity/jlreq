-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Wire.HeadingAdmission

/-!
# Admission of page notes

The builder offsets after the body belong to the notes in input order.
Each note retains its identifier and measured paragraph on the way to line selection.
A failure discards earlier successes, while success passes every line and warning to the page algorithm.
Ordering the lines for placement still requires a separate pass over the anchors.
-/

namespace Jlreq.Wire

/-- Pair the note with its own builder result after the body entries. -/
abbrev NoteJob := PreparedNote × Option Nat

/-- Both fields in a successful entry come from a single call. -/
abbrev ComposedNote := PreparedNote × ComposedParagraph

/-- The request can contain many notes for a single body reference. -/
def noteJobs (points : List (Option Nat)) (blocks : List PreparedBlock) (assets : Attachments) :
    List NoteJob :=
  assets.notes.zip (points.drop blocks.length)

/-- The caller retains the note's original text and its own validation result. -/
def readyNote (rows : ClassRows) (width : Char → Option Char) (job : NoteJob) : Prop :=
  (∃ request frame item, readNote .spec request frame item = .ok job.1) ∧
  completeClusters job.1.block.text = true ∧
  pageBuild .spec rows width (fun _ => false) job.1.block.text = .ok job.2

/-- A successful note decoder retains the complete sequence of shaped clusters. -/
theorem note_coverage (request : JsonDatum) (frame : DocumentFrame) (item : JsonDatum)
    (note : PreparedNote) (accepted : readNote .spec request frame item = .ok note) :
    completeClusters note.block.text = true := by
  simp only [readNote,bind,Except.bind] at accepted
  cases h : noteGeometry .spec request frame item with
  | error => rw [h] at accepted; contradiction
  | ok triple =>
    obtain ⟨mode,measure,inset⟩ := triple
    rw [h] at accepted
    simp only [noteBody,bind,Except.bind,pure,Except.pure] at accepted
    split at accepted <;> try contradiction
    split at accepted <;> try contradiction
    rename_i fields
    split at accepted <;> try contradiction
    cases accepted
    exact (paragraph_coverage _ _ _ fields).2

/-- The text of the vertical note occupies three source bytes. -/
private theorem note_coverage_witness : completeClusters preparedSide.block.text = true :=
  note_coverage noteRequest noteFrame markedNote preparedSide (by rfl)

/-- Each note has an input record, even when the same anchor occurs repeatedly. -/
private theorem measured_origin (body : JsonDatum) (frame : DocumentFrame) (notes : List PreparedNote)
    (parsed : measuredNotes .spec body frame = .ok notes) :
    ∀ note ∈ notes, ∃ item, readNote .spec body frame item = .ok note := by
  simp only [measuredNotes,bind,Except.bind] at parsed
  split at parsed <;> try contradiction
  rename_i items input
  clear input
  induction items generalizing notes with
  | nil => simp [readAttachments] at parsed; subst notes; simp
  | cons item rest ih =>
    simp only [readAttachments,bind,Except.bind,pure,Except.pure] at parsed
    split at parsed <;> try contradiction
    rename_i first good
    split at parsed <;> try contradiction
    rename_i later done
    cases parsed
    intro note used
    rcases List.mem_cons.mp used with rfl | next
    · exact ⟨item,good⟩
    · exact ih later done note next

/-- A parallel list produced by mapping the inputs cannot lose its last element during pairing. -/
private theorem pair_results (notes : List PreparedNote) (point : PreparedNote → Option Nat) :
    notes.zip (notes.map point) = notes.map (fun note => (note,point note)) := by
  induction notes <;> simp_all

/-- No note can consume a body offset or lose its own validation result. -/
private theorem paired_notes (rows : ClassRows) (width : Char → Option Char) (size : GridSize)
    (columns : Fin 2147483648) (points : List (Option Nat)) (assets : Attachments)
    (line : Nat) (body : JsonDatum) (frame : DocumentFrame) (blocks : List PreparedBlock)
    (valid : fittingDomain rows width size columns points assets line (.document body frame blocks)) :
    (noteJobs points blocks assets).map Prod.fst = assets.notes ∧
    ∀ job ∈ noteJobs points blocks assets, readyNote rows width job := by
  have selected := valid.1.2.2
  simp only [selectLayout,bind,Except.bind,pure,Except.pure] at selected
  split at selected <;> try contradiction
  rename_i result built
  have prior := (successful_scan .spec rows width (fun _ => false) _ _ result built).1
  rw [noteJobs,(page_offsets _ _ _ _ _ _ _ _ _ _ valid).2.2,pair_results]
  refine ⟨by simp [Function.comp_def],?_⟩
  intro job used
  obtain ⟨note,member,rfl⟩ := List.mem_map.mp used
  obtain ⟨item,decoded⟩ := measured_origin body frame assets.notes valid.1.1.1.1.2 note member
  refine ⟨⟨body,frame,item,decoded⟩,note_coverage _ _ _ _ decoded,?_⟩
  have checked := List.findSome?_eq_none_iff.mp prior note.block.text
    (List.mem_append_right _ (List.mem_map_of_mem member))
  simp only [pageBuild,checked,cachedIssue]

/-- Body text and its note have the same measured contents and distinct identifiers. -/
def notedBlock : JsonDatum :=
  .object [("kind".toList,.text "paragraph".toList),("id".toList,.text ['p']),
    ("text".toList,noteField "text" markedNote)]

/-- Three lines leave space for both the body and the note. -/
def notedDocument : JsonDatum :=
  .object [("writing_mode".toList,.text "vertical-rl".toList),
    ("page".toList,.object [("em".toList,.number 10),("characters_per_line".toList,.number 3),
      ("lines_per_column".toList,.number 3),("columns".toList,.number 2),
      ("line_gap".toList,.number 0),("column_gap".toList,.number 0)]),
    ("blocks".toList,.array [notedBlock]),("notes".toList,.array [markedNote])]

/-- The adopted page geometry uses two columns. -/
def notedFrame : DocumentFrame := ⟨true,.page (30,60,30) ⟨2,by decide⟩,30,[notedBlock]⟩

/-- The thirty-unit measure fits five cells without an inset. -/
def placedSide : PreparedNote := { preparedSide with inset := 0 }

/-- The body text starts at the referenced byte. -/
def notedBody : PreparedBlock := ⟨"p",.body,noteExampleText⟩

/-- Both paragraphs have passed every prior check, including the heading tests. -/
private theorem noted_domain :
    headingDomain [] (fun _ => none) (30,60,30) ⟨2,by decide⟩ [none,none] ⟨[placedSide],[],[]⟩ 1
      (.document notedDocument notedFrame [notedBody]) := by
  have well : wireDomain notedDocument = true := by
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

/-- The note at each occupied position has passed validation on the corresponding paragraph. -/
theorem note_jobs (rows : ClassRows) (width : Char → Option Char) (size : GridSize)
    (columns : Fin 2147483648) (points : List (Option Nat)) (assets : Attachments)
    (line : Nat) (body : JsonDatum) (frame : DocumentFrame) (blocks : List PreparedBlock)
    (valid : fittingDomain rows width size columns points assets line (.document body frame blocks))
    (job : NoteJob) (used : job ∈ noteJobs points blocks assets) :
    readyNote rows width job := by
  exact (paired_notes _ _ _ _ _ _ _ _ _ _ valid).2 job used

/-- The note still has its own slot after the body consumes the first offset. -/
private theorem note_jobs_witness : readyNote [] (fun _ => none) (placedSide,none) :=
  note_jobs _ _ _ _ _ _ _ _ _ _ noted_domain.1 _ (by simp [noteJobs])

/-- A count or split refusal replaces the whole list of successful calls. -/
abbrev NoteSelection := (String × ParagraphFailure) ⊕ List ComposedNote

/-- Rust checks the number of rows before pairing the layout with the serialized lines. -/
def missingNoteRows (reader : SavedReader) (output : ComposedParagraph) : Bool :=
  match reader with
  | .rust => (paragraphRows reader output).1.length != output.lines.length
  | _ => false

/-- Every line in a note has exactly one encoded row. -/
theorem note_row_count (reader : SavedReader) (output : ComposedParagraph) :
    missingNoteRows reader output = false ∧
    (output.lines.zip (paragraphRows reader output).1).map Prod.fst = output.lines := by
  have count := (paragraph_counts reader output).1
  constructor
  · cases reader <;> simp [missingNoteRows] at count ⊢ <;> exact count
  · simp [List.map_fst_zip,count]

/-- The number of warnings may differ from the line count. -/
private theorem note_row_count_witness :
    missingNoteRows .rust composedExample = false ∧
    (composedExample.lines.zip (paragraphRows .rust composedExample).1).map Prod.fst = composedExample.lines :=
  note_row_count .rust composedExample

/-- Scan in request order.
A reversed prefix records each admitted call and the paragraph that it returned. -/
def registerNotes (reader : SavedReader) (compose : ParagraphEngine) :
    List ComposedNote → List NoteJob → Except String NoteSelection
  | prior,[] => .ok (.inr prior.reverse)
  | prior,job :: rest =>
    match paragraphFailure reader job.1.block.text job.2 with
    | some issue => .ok (.inl (job.1.block.id,issue))
    | none =>
      match compose job.1.block.text with
      | .error (.fatal message) => .error message
      | .error .exhausted => .ok (.inl (job.1.block.id,transitionCode,0,sourceEnd reader job.1.block.text))
      | .ok output =>
        if missingNoteRows reader output then .error "incomplete layout"
        else registerNotes reader compose ((job.1,output) :: prior) rest

/-- A note can reach line selection only after its own builder and both count guards succeed. -/
def notePermit (rows : ClassRows) (width : Char → Option Char) (note : PreparedNote) : Prop :=
  readyNote rows width (note,none) ∧ inputLimit .spec note.block.text = none

/-- Both the composition argument and the two refusal endpoints belong to the current note. -/
theorem note_guard (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char) (entry : NoteJob)
    (valid : readyNote rows width entry) :
    paragraphFailure reader entry.1.block.text entry.2 = paragraphFailure .spec entry.1.block.text entry.2 := by
  exact (paragraph_failure reader _ _ valid.2.1).trans (paragraph_failure .spec _ _ valid.2.1).symm

/-- The note has passed the sizing and character checks. -/
private theorem note_guard_witness :
    paragraphFailure .ocaml placedSide.block.text none = paragraphFailure .spec placedSide.block.text none :=
  note_guard .ocaml [] (fun _ => none) (placedSide,none) note_jobs_witness

/-- A clear guard on the assigned offset establishes both admission conditions. -/
theorem admitted_note (rows : ClassRows) (width : Char → Option Char) (entry : NoteJob)
    (valid : readyNote rows width entry)
    (clear : paragraphFailure .spec entry.1.block.text entry.2 = none) :
    notePermit rows width entry.1 := by
  obtain ⟨note,point⟩ := entry
  cases point with
  | some => contradiction
  | none =>
    simp only [paragraphFailure,Option.map_eq_none_iff] at clear
    exact ⟨valid,clear⟩

/-- A valid note has no hidden refusal after its body. -/
private theorem admitted_note_witness : notePermit [] (fun _ => none) placedSide :=
  admitted_note _ _ _ note_jobs_witness rfl

/-- Ties between anchors do not change the first failed composition or its source range. -/
theorem register_notes (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (first second : ParagraphEngine) (prior : List ComposedNote) (jobs : List NoteJob)
    (ready : ∀ job ∈ jobs, readyNote rows width job)
    (calls : ∀ note, notePermit rows width note → first note.block.text = second note.block.text) :
    registerNotes reader first prior jobs = registerNotes .spec second prior jobs := by
  induction jobs generalizing prior with
  | nil => rfl
  | cons job rest ih =>
    have filter := note_guard reader rows width job (ready job List.mem_cons_self)
    simp only [registerNotes,filter]
    cases found : paragraphFailure .spec job.1.block.text job.2 with
    | some => rfl
    | none =>
      simp only [calls job.1 (admitted_note _ _ job (ready job List.mem_cons_self) found)]
      cases second job.1.block.text with
      | error issue =>
        cases issue with
        | fatal => rfl
        | exhausted => simp only [source_end reader _ (ready job List.mem_cons_self).2.1]
      | ok value =>
        simp only [(note_row_count reader value).1,(note_row_count .spec value).1,Bool.false_eq_true,↓reduceIte]
        exact ih _ (fun x member => ready x (List.mem_cons_of_mem _ member))

/-- The Haskell search sees the measured note that passed the page builder. -/
private theorem register_notes_witness :
    registerNotes .haskell (searchedParagraph .haskell exampleBreaks examplePlacement) []
      (noteJobs [none,none] [notedBody] ⟨[placedSide],[],[]⟩) =
    registerNotes .spec (searchedParagraph .spec exampleBreaks examplePlacement) []
      (noteJobs [none,none] [notedBody] ⟨[placedSide],[],[]⟩) :=
  register_notes .haskell _ _ _ _ _ _ (paired_notes _ _ _ _ _ _ _ _ _ _ noted_domain.1).2
    (fun _ _ => searched_paragraph .haskell _ _ _ _ _ rfl (by intros; rfl))

/-- A successful prefix can contain several lines and warnings per note. -/
def notePrefix (reader : SavedReader) (compose : ParagraphEngine) (jobs : List NoteJob) : Prop :=
  ∀ item ∈ jobs, paragraphFailure reader item.1.block.text item.2 = none ∧
    ∃ result, compose item.1.block.text = .ok result

/-- A later refusal cannot replace the first failed note.
Successes from earlier notes are absent from the response. -/
theorem first_note_refusal (reader : SavedReader) (compose : ParagraphEngine) (prior : List ComposedNote)
    (jobs : List NoteJob) (failed : NoteJob) (rest : List NoteJob) (reason : ParagraphFailure)
    (prefixOk : notePrefix reader compose jobs)
    (stopped : paragraphFailure reader failed.1.block.text failed.2 = some reason) :
    registerNotes reader compose prior (jobs ++ failed :: rest) = .ok (.inl (failed.1.block.id,reason)) := by
  induction jobs generalizing prior with
  | nil => simp only [List.nil_append,registerNotes,stopped]
  | cons job jobs ih =>
    obtain ⟨valid,result,done⟩ := prefixOk job List.mem_cons_self
    simp only [List.cons_append,registerNotes,valid,done,(note_row_count reader result).1,
      Bool.false_eq_true,↓reduceIte]
    exact ih _ (fun x used => prefixOk x (List.mem_cons_of_mem _ used))

/-- The second refusal has an earlier byte offset in a different note. -/
private theorem first_note_refusal_witness :
    registerNotes .racket (fun _ => .ok composedExample) []
      ([({placedSide with block := { placedSide.block with id := "first" }},none)] ++ (preparedSide,some 2) :: [({preparedSide with block := { notedBody with id := "last" }},some 1)]) =
      .ok (.inl (preparedSide.block.id,refusedCode,2,2)) :=
  first_note_refusal .racket (fun _ => .ok composedExample) [] [({placedSide with block := { placedSide.block with id := "first" }},none)]
    (preparedSide,some 2) [({preparedSide with block := { notedBody with id := "last" }},some 1)] _
    (by intro job h; obtain rfl := List.mem_singleton.mp h; exact ⟨rfl,_,rfl⟩) rfl

/-- Each returned paragraph is precisely the successful call on an admitted note. -/
def composedBy (rows : ClassRows) (width : Char → Option Char) (compose : ParagraphEngine)
    (entry : ComposedNote) : Prop :=
  notePermit rows width entry.1 ∧ compose entry.1.block.text = .ok entry.2

/-- A successful scan neither drops a note with no rows nor duplicates a multirow note. -/
private theorem scanned_results (rows : ClassRows) (width : Char → Option Char) (compose : ParagraphEngine)
    (prior : List ComposedNote) (jobs : List NoteJob) (notes : List ComposedNote)
    (ready : ∀ job ∈ jobs, readyNote rows width job)
    (correct : ∀ entry ∈ prior, composedBy rows width compose entry)
    (done : registerNotes .spec compose prior jobs = .ok (.inr notes)) :
    notes.map Prod.fst = prior.reverse.map Prod.fst ++ jobs.map Prod.fst ∧
    ∀ entry ∈ notes, composedBy rows width compose entry := by
  induction jobs generalizing prior with
  | nil =>
    simp only [registerNotes,Except.ok.injEq,Sum.inr.injEq] at done
    subst notes
    exact ⟨by simp,fun entry used => correct entry (List.mem_reverse.mp used)⟩
  | cons job jobs ih =>
    simp only [registerNotes] at done
    cases h : paragraphFailure .spec job.1.block.text job.2 with
    | some => simp [h] at done
    | none =>
      have allowed := admitted_note _ _ job (ready job List.mem_cons_self) h
      cases composed : compose job.1.block.text with
      | error issue => cases issue <;> simp [h,composed] at done
      | ok result =>
        simp only [h,composed,(note_row_count .spec result).1,Bool.false_eq_true,↓reduceIte] at done
        have earlier : ∀ entry ∈ (job.1,result) :: prior, composedBy rows width compose entry := by
          intro entry used
          rcases List.mem_cons.mp used with rfl | before
          · exact ⟨allowed,composed⟩
          · exact correct entry before
        have next := ih _ (fun j used => ready j (List.mem_cons_of_mem _ used)) earlier done
        simpa using next

/-- Downstream placement receives exactly one result per note in the request. -/
theorem note_results (rows : ClassRows) (width : Char → Option Char) (compose : ParagraphEngine)
    (jobs : List NoteJob) (notes : List ComposedNote) (ready : ∀ job ∈ jobs, readyNote rows width job)
    (done : registerNotes .spec compose [] jobs = .ok (.inr notes)) :
    notes.map Prod.fst = jobs.map Prod.fst := by
  exact (scanned_results rows width compose [] jobs notes ready (by simp) done).1

/-- The note occupies a single position in the original input. -/
private theorem note_results_witness :
    [((placedSide,composedExample) : ComposedNote)].map Prod.fst =
      (noteJobs [none,none] [notedBody] ⟨[placedSide],[],[]⟩).map Prod.fst :=
  note_results _ _ (fun _ => .ok composedExample) _ _
    (paired_notes _ _ _ _ _ _ _ _ _ _ noted_domain.1).2 rfl

/-- Each output includes precisely the result of the call on that note. -/
theorem note_result (rows : ClassRows) (width : Char → Option Char) (compose : ParagraphEngine)
    (jobs : List NoteJob) (notes : List ComposedNote) (ready : ∀ job ∈ jobs, readyNote rows width job)
    (done : registerNotes .spec compose [] jobs = .ok (.inr notes))
    (entry : ComposedNote) (found : entry ∈ notes) :
    composedBy rows width compose entry := by
  exact (scanned_results rows width compose [] jobs notes ready (by simp) done).2 entry found

/-- A single call produced one line and two warnings for the sidenote. -/
private theorem note_result_witness :
    composedBy [] (fun _ => none) (fun _ => .ok composedExample) (placedSide,composedExample) :=
  note_result _ _ (fun _ => .ok composedExample) _ [(placedSide,composedExample)]
    (paired_notes _ _ _ _ _ _ _ _ _ _ noted_domain.1).2 rfl _ List.mem_cons_self

/-- A diagnostic names the note itself, even when several notes share its anchor. -/
def noteTags (reader : SavedReader) (placed : ComposedNote) : List JsonDatum :=
  (paragraphRows reader placed.2).2.map (tagItem placed.1.block.id "diagnostic")

/-- Haskell prepends whole groups.
The other accumulators add individual reports. -/
def noteReports (reader : SavedReader) (notes : List ComposedNote) : List JsonDatum :=
  let groups := notes.foldl (fun prior placed => noteTags reader placed :: prior) []
  match reader with
  | .spec => notes.flatMap (noteTags .spec)
  | .haskell => groups.reverse.flatten
  | _ => restoreItems reader (notes.foldl (fun prior placed =>
      storeItems reader placed.1.block.id "diagnostic" prior (paragraphRows reader placed.2).2) [])

/-- Adding a group preserves the order of warnings within it. -/
private theorem group_tags (notes : List ComposedNote) (prior : List (List JsonDatum)) :
    (notes.foldl (fun groups note => noteTags .haskell note :: groups) prior).reverse.flatten =
      prior.reverse.flatten ++ notes.flatMap (noteTags .spec) := by
  induction notes generalizing prior with
  | nil => simp
  | cons note rest ih =>
    rw [List.foldl_cons,ih]
    simp only [List.reverse_cons,List.flatten_append,List.flatten_cons,
      List.flatten_nil,List.append_nil,List.flatMap_cons,List.append_assoc,noteTags,paragraph_rows .haskell]

/-- Reversing a stack of reports preserves both levels of order. -/
private theorem individual_tags (reader : SavedReader) (notes : List ComposedNote) (prior : List JsonDatum) :
    restoreItems reader (notes.foldl (fun acc entry =>
      storeItems reader entry.1.block.id "diagnostic" acc (paragraphRows reader entry.2).2) prior) =
    restoreItems reader prior ++ notes.flatMap (noteTags .spec) := by
  induction notes generalizing prior with
  | nil => simp
  | cons note rest ih =>
    rw [List.foldl_cons,ih,store_items]
    simp only [paragraph_rows reader,List.flatMap_cons,List.append_assoc,noteTags]

/-- The placement order of the anchors has no effect on the order of diagnostics. -/
theorem note_reports (reader : SavedReader) (notes : List ComposedNote) :
    noteReports reader notes = notes.flatMap (noteTags .spec) := by
  cases reader with
  | spec => rfl
  | haskell => exact group_tags notes []
  | rust => exact individual_tags .rust notes []
  | ocaml => exact individual_tags .ocaml notes []
  | racket => exact individual_tags .racket notes []

/-- A later note precedes the first note in the body, but its warnings are emitted last. -/
private theorem note_reports_witness :
    let second : PreparedNote := { placedSide with block := { placedSide.block with id := "m" } }
    let notes := [({placedSide with byte := 3},composedExample),(second,composedExample)]
    noteReports .haskell notes = notes.flatMap (noteTags .spec) :=
  note_reports .haskell _

/-- Key for a single tagged warning. -/
def noteDiagnosticKey : String := "diagnostic"

/-- Each warning retains its own byte range and note identifier after tagging. -/
theorem note_tags (reader : SavedReader) (note : PreparedNote) (output : ComposedParagraph)
    (warning : JsonDatum) (reported : warning ∈ (paragraphRows reader output).2) :
    ∃ tagged ∈ noteTags reader (note,output),
      noteField blockIdField tagged = .text note.block.id.toList ∧ noteField noteDiagnosticKey tagged = warning := by
  exact ⟨_,List.mem_map_of_mem reported,tag_item note.block.id _ _ (by decide)⟩

/-- Two diagnostics are attached to the same note, each with its own code. -/
private theorem note_tags_witness :
    ∃ tagged ∈ noteTags .rust (placedSide,composedExample),
      noteField blockIdField tagged = .text placedSide.block.id.toList ∧
        noteField noteDiagnosticKey tagged = outputDiagnostic .rust ⟨.frame,(3,6)⟩ :=
  note_tags .rust placedSide composedExample _ (by
    simp [paragraphRows,output_array,composedExample])

/-- The next page stage receives complete notes and a separate list of tagged diagnostics. -/
abbrev RegisteredContent := List ComposedNote → List JsonDatum → LayoutContent

/-- Placement starts only after all note calls have succeeded. -/
def registeredDomain (rows : ClassRows) (width : Char → Option Char) (compose : ParagraphEngine)
    (size : GridSize) (columns : Fin 2147483648) (points : List (Option Nat)) (assets : Attachments)
    (line : Nat) (input : BlockRequest) (notes : List ComposedNote) : Prop :=
  headingDomain rows width size columns points assets line input ∧
  notes.map Prod.fst = assets.notes ∧ ∀ entry ∈ notes, composedBy rows width compose entry

/-- A refusal for a note is a document response.
A failed engine call ends the stream instead. -/
def registrationAnswer (reader : SavedReader) (compose : ParagraphEngine) (next : RegisteredContent) :
    LayoutContent :=
  fun route points assets styles line id input =>
    match route,input with
    | .paginated ..,.document _ _ blocks =>
      match registerNotes reader compose [] (noteJobs points blocks assets) with
      | .error reason => .inl reason
      | .ok (.inl (key,reason)) => .inr (documentFailure reader id key reason)
      | .ok (.inr notes) => next notes (noteReports reader notes) route points assets styles line id input
    | _,_ => next [] [] route points assets styles line id input

/-- All admitted calls and only those calls can contribute rows and diagnostics. -/
theorem registration_answer (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (first second : ParagraphEngine) (size : GridSize) (columns : Fin 2147483648)
    (points : List (Option Nat)) (assets : Attachments) (line : Nat) (id : String)
    (input : BlockRequest) (before after : RegisteredContent)
    (valid : headingDomain rows width size columns points assets line input)
    (calls : ∀ note, notePermit rows width note → first note.block.text = second note.block.text)
    (pages : ∀ notes, registeredDomain rows width second size columns points assets line input notes →
      before notes (noteReports .spec notes) (.paginated size columns) points assets (blockStyles .spec input)
        line id input =
      after notes (noteReports .spec notes) (.paginated size columns) points assets (blockStyles .spec input)
        line id input) :
    registrationAnswer reader first before (.paginated size columns) points assets (blockStyles .spec input)
      line id input =
    registrationAnswer .spec second after (.paginated size columns) points assets (blockStyles .spec input)
      line id input := by
  cases input with
  | paragraph => exact False.elim valid.2
  | document body frame blocks =>
    have jobs := paired_notes _ _ _ _ _ _ _ _ _ _ valid.1
    simp only [registrationAnswer,register_notes reader _ _ first second [] _ jobs.2 calls]
    cases h : registerNotes .spec second [] (noteJobs points blocks assets) with
    | error => rfl
    | ok choice =>
      cases choice with
      | inl pair =>
        obtain ⟨key,issue⟩ := pair
        exact congrArg Sum.inr (limit_record reader id key issue).2
      | inr notes =>
        have placed := note_results _ _ _ _ _ jobs.2 h
        simp only [note_reports reader]
        exact pages notes ⟨valid,placed.trans jobs.1,note_result _ _ _ _ _ jobs.2 h⟩

/-- Keep the returned reports observable in the stream examples. -/
def reportMarker : RegisteredContent := fun _ reports _ _ _ _ _ _ _ => .inr (compactJson .spec (.array reports))

/-- The sample document reaches the continuation with exactly one note. -/
private theorem registration_answer_witness :
    let request := BlockRequest.document notedDocument notedFrame [notedBody]
    let route := LayoutRoute.paginated (30,60,30) ⟨2,by decide⟩
    let assets : Attachments := ⟨[placedSide],[],[]⟩
    let next := reportMarker
    registrationAnswer .racket (fun _ => .ok composedExample) next route [none,none] assets
      (blockStyles .spec request) 1 "d" request =
    registrationAnswer .spec (fun _ => .ok composedExample) next route [none,none] assets
      (blockStyles .spec request) 1 "d" request :=
  registration_answer .racket _ _ (fun _ => .ok composedExample) (fun _ => .ok composedExample)
    _ _ _ _ _ "d" _ reportMarker reportMarker noted_domain
    (by intros; rfl) (by intros; rfl)

/-- Line preparation and placement are needed on admissible text, including notes. -/
def registrationInput (rows : ClassRows) (width : Char → Option Char) (value : JsonDatum) : Prop :=
  admittedDomain rows width value ∨
    ∃ note, notePermit rows width note ∧ note.block.text = value

/-- Run the body and note guards before any page placing or splitting. -/
def registrationRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (prepare : LinePreparation) (place : LinePlacement)
    (pages : RegisteredContent) : List (List UInt8) → Transcript :=
  headingRun reader rows width ideograph prepare place
    (registrationAnswer reader (searchedParagraph reader prepare place) pages)

/-- An admissible note uses the same line recurrence as the body.
The page continuation sees only notes for which every composition call succeeded. -/
theorem registration_calls (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (first second : LinePreparation)
    (left right : LinePlacement)
    (inputs : ∀ value, registrationInput rows width value → first value = second value)
    (placed : ∀ value path warning, registrationInput rows width value → chosenLines second value path warning →
      left value path warning = right value path warning)
    (before after : RegisteredContent)
    (pages : ∀ size columns points assets line id input notes,
      registeredDomain rows width (searchedParagraph .spec second right) size columns points assets line input notes →
      before notes (noteReports .spec notes) (.paginated size columns) points assets (blockStyles .spec input)
        line id input =
      after notes (noteReports .spec notes) (.paginated size columns) points assets (blockStyles .spec input)
        line id input)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    registrationRun reader rows width ideograph first left before chunks =
      registrationRun .spec rows width (fun _ => false) second right after parts := by
  apply heading_calls reader rows checked _ _ _ _ _ _ (fun v h => inputs v (.inl h))
    (fun v p w h => placed v p w (.inl h)) _ _ _ chunks parts bytes
  intro size columns points assets line id input valid
  apply registration_answer reader _ _ _ _ _ _ _ _ _ _ _ _ _ valid _ (pages size columns points assets line id input)
  intro note admitted
  have relevant : registrationInput rows width note.block.text := .inr ⟨note,admitted,rfl⟩
  exact searched_paragraph reader _ _ _ _ _ (inputs _ relevant) (fun path warning => placed _ path warning relevant)

/-- The input includes a real note after a standalone request and a continuous document. -/
def noteMessages : List UInt8 :=
  paragraphMessages ++ (compactJson .spec (.object [
    ("id".toList,.text ['d']),("protocol".toList,.text "jlreq.conformance.document/1".toList),
    ("spec".toList,.text "jlreq-2020-08-11+unicode-17.0.0".toList),
    ("request".toList,notedDocument)])).toUTF8.data.toList ++ [10]

/-- A cut before the end of the note preserves all calls and the final status. -/
private theorem registration_calls_witness :
    registrationRun .haskell [] (fun _ => none) (fun _ => false) exampleBreaks examplePlacement
      reportMarker [noteMessages.take (noteMessages.length - 4),noteMessages.drop (noteMessages.length - 4)] =
    registrationRun .spec [] (fun _ => none) (fun _ => false) exampleBreaks examplePlacement
      reportMarker [noteMessages] :=
  registration_calls .haskell [] (by decide) _ _ _ _ _ _ (by intros; rfl) (by intros; rfl)
    _ _ (by intros; rfl) _ _ (by simp)

/-- Common preparation, line placement and placement of the registered notes suffice for equal complete transcripts. -/
theorem registration_run (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (prepare : LinePreparation)
    (place : LinePlacement) (pages : RegisteredContent)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    registrationRun reader rows width ideograph prepare place pages chunks =
      registrationRun .spec rows width (fun _ => false) prepare place pages parts := by
  exact registration_calls reader rows checked _ _ _ _ _ _ (by intros; rfl) (by intros; rfl)
    _ _ (by intros; rfl) chunks parts bytes

/-- An empty leading chunk leaves the final result intact. -/
private theorem registration_run_witness :
    registrationRun .ocaml [] (fun _ => none) (fun _ => true) exampleBreaks examplePlacement
      reportMarker [[],noteMessages] =
    registrationRun .spec [] (fun _ => none) (fun _ => false) exampleBreaks examplePlacement
      reportMarker [noteMessages] :=
  registration_run .ocaml [] (by decide) _ _ _ _ _ _ _ (by simp)

/-- All six pairs preserve the terminal outcome and earlier records with common line inputs, placement and remaining page computation. -/
theorem registration_pairs (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool)
    (prepare : LinePreparation) (place : LinePlacement) (next : RegisteredContent) (r h o k : List (List UInt8))
    (hsBytes : r.flatten = h.flatten) (mlBytes : r.flatten = o.flatten) (rkBytes : r.flatten = k.flatten) :
    sixTranscripts (registrationRun .rust rows width ideograph prepare place next r)
      (registrationRun .haskell rows width ideograph prepare place next h)
      (registrationRun .ocaml rows width ideograph prepare place next o)
      (registrationRun .racket rows width ideograph prepare place next k) := by
  rw [registration_run .rust rows checked _ _ _ _ _ r r rfl,registration_run .haskell rows checked _ _ _ _ _ h r hsBytes.symm,
    registration_run .ocaml rows checked _ _ _ _ _ o r mlBytes.symm,registration_run .racket rows checked _ _ _ _ _ k r rkBytes.symm]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- Each reader receives the notes across different byte partitions. -/
private theorem registration_pairs_witness :
    sixTranscripts (registrationRun .rust [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement reportMarker [noteMessages])
      (registrationRun .haskell [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement reportMarker [noteMessages.take 17,noteMessages.drop 17])
      (registrationRun .ocaml [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement reportMarker [noteMessages,[]])
      (registrationRun .racket [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement reportMarker [[],noteMessages]) :=
  registration_pairs [] (by decide) (fun _ => some '=') (fun _ => false)
    exampleBreaks examplePlacement reportMarker [noteMessages] [noteMessages.take 17,noteMessages.drop 17]
    [noteMessages,[]] [[],noteMessages] (by simp) (by simp) (by simp)

end Jlreq.Wire
