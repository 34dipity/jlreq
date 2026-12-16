-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Wire.ParagraphLimits

/-!
# Body admission on a page grid

The body scan preserves the earliest paragraph refusal and checks each heading before the next block.
The grid bounds rule out overflow in the second measurement during plan insertion.
Each note retains the builder offset after the last body block.
The model takes paragraph refusal decisions from the earlier checks.
It leaves the success of preliminary line searches, line preparation, placement and the remaining page stages open.
-/

namespace Jlreq.Wire

/-- The product for the full page includes internal gaps only. -/
def headingGrid (measure columns gap : Nat) : Prop :=
  0 < measure ∧ measure * columns + gap * (columns - 1) ≤ 2147483647

/-- Consume a positive grid field in the same list that produced the decoded metrics. -/
private theorem positive_field (page : JsonDatum) (key why : String)
    (rest : List (Option Int × Bool × String)) (values : List Int)
    (ok : measuredMetrics .spec ((signedField page key,true,why) :: rest) = .ok values) :
    0 < noteNumber key page ∧ ∃ tail, measuredMetrics .spec rest = .ok tail := by
  unfold signedField noteField at ok
  cases h : noteMember key page with
  | none => simp [h,measuredMetrics] at ok
  | some item =>
    cases item <;> simp [h,measuredMetrics,savedMeasure,measureMinimum] at ok
    rename_i n
    split at ok <;> try contradiction
    constructor
    · simp only [noteNumber,h,readOrdinal]
      split <;> simp <;> omega
    · cases tail : measuredMetrics .spec rest with
      | ok xs => exact ⟨xs,rfl⟩
      | error => rw [tail] at ok; contradiction

/-- Page construction establishes the same line extent in both writing modes. -/
private theorem axes_fit (page : JsonDatum) (vertical : Bool) (size : GridSize) (values : List Int)
    (fields : pageMetrics .spec page = .ok values)
    (axes : requestedAxes .spec vertical page = some size) :
    headingGrid size.2.2 (noteNumber "columns" page) (noteNumber "column_gap" page) := by
  simp only [pageMetrics,pageInputs] at fields
  obtain ⟨cell,_,later⟩ := positive_field _ _ _ _ _ fields
  have characters := (positive_field _ _ _ _ _ later).1
  simp only [requestedAxes,page_span,Bool.and_eq_true,decide_eq_true_eq] at axes
  split at axes <;> try contradiction
  rename_i fits
  cases vertical <;> cases axes <;> exact ⟨Nat.mul_pos cell characters,fits.1.2⟩

/-- An added parallel note area leaves the available body measure unchanged. -/
private theorem band_keeps_body_width (page : JsonDatum) (vertical : Bool) (size expanded : GridSize)
    (valid : parallelGrid .spec vertical size page = some expanded) :
    expanded.2.2 = size.2.2 := by
  obtain ⟨w,h,m⟩ := size
  simp only [parallelGrid,bind,Option.bind,pure] at valid
  repeat' split at valid
  all_goals first | contradiction | (cases valid; rfl)

/-- Recover the grid bound at each paginated request, before checking heading spans. -/
def blockGap (body : JsonDatum) : Nat :=
  noteNumber "column_gap" (noteField "page" body)

/-- Page columns and the measure derive from the same accepted description. -/
theorem heading_grid (body : JsonDatum) (frame : DocumentFrame) (size : GridSize)
    (columns : Fin 2147483648) (fields : readFrame .spec body = .ok frame)
    (paged : frame.grid = .page size columns) :
    headingGrid size.2.2 columns.val (blockGap body) := by
  have selected := (decoded_grid _ _ fields).1
  rw [paged] at selected
  unfold readGrid at selected
  split at selected <;> try contradiction
  split at selected
  · cases selected
  rename_i page member
  have eq : noteField "page" body = page := by simp [noteField,member]
  rw [blockGap,eq]
  simp only [readPage,bind,Except.bind,pure,Except.pure] at selected
  repeat' split at selected
  all_goals try contradiction
  all_goals
    cases selected
    rw [band_keeps_body_width _ _ _ _ (by assumption)]
    exact axes_fit _ _ _ _ (by assumption) (by assumption)

/-- The parallel area increases one page axis without enlarging the line measure. -/
private theorem heading_grid_witness :
    headingGrid 32 1 (blockGap noteDocument) :=
  heading_grid noteDocument noteFrame (8,47,32) ⟨1,by decide⟩ rfl rfl

/-- Rust first subtracts the span and then checks the physical width.
The three other engines compare the far edge with the column count. -/
def spanFitsGrid (reader : SavedReader) (measure columns gap count first : Nat) : Bool :=
  match reader with
  | .rust => decide (count ≤ columns ∧ first ≤ columns - count) &&
      decide (0 < measure ∧ 0 < count) && spanAllowed .rust measure count gap
  | .haskell => decide (first + count ≤ columns)
  | .ocaml => decide (count + first ≤ columns)
  | .racket => !(decide (columns < first + count))
  | .spec => decide (columns ≥ first + count)

/-- A subspan of a representable grid cannot overflow the products or their sum. -/
theorem span_fits_grid (reader : SavedReader) (measure columns gap count first : Nat)
    (grid : headingGrid measure columns gap) (positive : 0 < count) :
    spanFitsGrid reader measure columns gap count first = decide (columns ≥ first + count) := by
  obtain ⟨width,bound⟩ := grid
  have narrower (inside : count ≤ columns) :
      measure * count + gap * (count - 1) ≤ 2147483647 := by
    apply Nat.le_trans _ bound
    exact Nat.add_le_add (Nat.mul_le_mul_left _ inside) (Nat.mul_le_mul_left _ (Nat.sub_le_sub_right inside 1))
  cases reader <;> simp only [spanFitsGrid,page_span] <;> try rfl
  all_goals
    apply Bool.eq_iff_iff.mpr
    simp only [Bool.and_eq_true,decide_eq_true_eq,Bool.not_eq_true',decide_eq_false_iff_not]
    omega

/-- A two-column title may occupy the last two columns of a grid with internal gaps. -/
private theorem span_fits_grid_witness :
    spanFitsGrid .rust 152 3 16 2 1 = decide (3 ≥ 1 + 2) :=
  span_fits_grid .rust 152 3 16 2 1 (by unfold headingGrid; decide) (by decide)

/-- At the last starting column the check succeeds.
The immediate successor fails even if the total measure still fits a signed unit. -/
theorem span_last_start (reader : SavedReader) (measure columns gap count : Nat)
    (grid : headingGrid measure columns gap) (positive : 0 < count) (within : count ≤ columns) :
    spanFitsGrid reader measure columns gap count (columns - count) = true ∧
    spanFitsGrid reader measure columns gap count (columns - count + 1) = false := by
  simp only [span_fits_grid reader measure columns gap count _ grid positive,decide_eq_true_eq,decide_eq_false_iff_not]
  omega

/-- A full-width span has only one possible start. -/
private theorem span_last_start_witness :
    spanFitsGrid .racket 152 2 16 2 0 = true ∧ spanFitsGrid .racket 152 2 16 2 1 = false :=
  span_last_start .racket 152 2 16 2 (by unfold headingGrid; decide) (by decide) (by decide)

/-- The decoder requires at least two columns for an explicit span. -/
def declaredSpan : RequestedRole → Prop
  | .heading _ _ _ (some count) _ => 2 ≤ count
  | _ => True

/-- The role decoder rejects a nonpositive span before the page test. -/
private theorem checked_title (item : JsonDatum) (role : RequestedRole)
    (parsed : inputHeading .spec item = some role) : declaredSpan role := by
  simp only [inputHeading,bind,Option.bind_eq_some_iff,pure] at parsed
  obtain ⟨_,_,_,_,_,_,_,_,columns,_,first,_,answer⟩ := parsed
  split at answer <;> try contradiction
  rename_i accepted
  cases answer
  cases columns <;> simp [validBlockSpan,declaredSpan] at accepted ⊢
  exact accepted

/-- Compact and ordinary shared titles carry no independent span. -/
private theorem checked_shared_title (item : JsonDatum) (cut : Bool) (role : RequestedRole)
    (parsed : inputShared .spec cut item = some role) : declaredSpan role := by
  simp only [inputShared,bind,Option.bind_eq_some_iff,pure] at parsed
  obtain ⟨_,_,_,_,_,_,answer⟩ := parsed
  split at answer <;> simp at answer
  all_goals subst role; trivial

/-- Ordinary text, shared headings and endnotes have no independent spanning request. -/
private theorem span_role (item : JsonDatum) (role : RequestedRole)
    (parsed : inputRole .spec item = some role) : declaredSpan role := by
  unfold inputRole at parsed
  split at parsed
  · split at parsed <;> first | contradiction | cases parsed; trivial
  · exact checked_shared_title _ _ _ parsed
  · exact checked_shared_title _ _ _ parsed
  · exact checked_title _ _ parsed
  · simp only [inputEndnote,bind,Option.bind_eq_some_iff,pure,Option.some.injEq] at parsed
    obtain ⟨_,_,_,_,_,_,_,_,_,_,_,_,_,_,rfl⟩ := parsed
    trivial
  · contradiction

/-- A source that reaches layout has valid cluster coverage and valid span fields. -/
def blockReady (block : PreparedBlock) : Prop :=
  declaredSpan block.role ∧ completeClusters block.text = true

/-- The block reader never substitutes an unchecked role or an unchecked source. -/
private theorem declared_block (frame : DocumentFrame) (item : JsonDatum) (block : PreparedBlock)
    (valid : readBlock .spec (paragraphFields .spec (readStyle .spec) true) frame item = .ok block) :
    blockReady block := by
  simp only [readBlock,bind,Except.bind,pure,Except.pure] at valid
  split at valid <;> try contradiction
  rename_i prepared source
  split at valid <;> try contradiction
  rename_i fields
  split at valid <;> try contradiction
  cases valid
  refine ⟨?_,(paragraph_coverage _ _ _ fields).2⟩
  unfold prepareBlock at source
  split at source <;> try contradiction
  rename_i role found
  have span := span_role _ role found
  repeat' split at source
  all_goals first | contradiction | cases source; exact span

/-- Decode all body roles before folding over the decisions on individual blocks. -/
theorem declared_blocks (frame : DocumentFrame) (items : List JsonDatum) (blocks : List PreparedBlock)
    (parsed : readBlocks .spec (paragraphFields .spec (readStyle .spec) true) frame items = .ok blocks) :
    ∀ block ∈ blocks, blockReady block := by
  induction items generalizing blocks with
  | nil => simp [readBlocks] at parsed; subst blocks; simp
  | cons x xs ih =>
    simp only [readBlocks,bind,Except.bind,pure,Except.pure] at parsed
    split at parsed <;> try contradiction
    rename_i a first
    split at parsed <;> try contradiction
    rename_i tail later
    cases parsed
    intro block member
    rcases List.mem_cons.mp member with rfl | next
    · exact declared_block _ _ _ first
    · exact ih _ later _ next

/-- Two columns starting at index one. -/
def spanRequest : JsonDatum :=
  .object [("kind".toList,.text "heading".toList),("id".toList,.text ['h']),
    ("line_span".toList,.number 1),("column_span".toList,.number 2),
    ("first_column".toList,.number 1),("text".toList,noteField "text" markedNote)]

/-- The decoded title retains all role fields and the same measured text. -/
def spanExample : PreparedBlock :=
  ⟨"h",.heading 1 false "auto" (some 2) (some 1),noteExampleText⟩

/-- The field decoder accepts the span before comparing it with the page width. -/
private theorem declared_blocks_witness : blockReady spanExample :=
  declared_blocks continuousFrame [spanRequest] [spanExample] rfl _ (by simp)

/-- Endnotes have a separate role and cannot fail the heading check. -/
def headingRole (reader : SavedReader) (role : RequestedRole) : Bool :=
  match reader with
  | .spec => requiresHeadingPage role
  | .rust | .haskell | .ocaml | .racket =>
    match role with
    | .heading .. | .shared .. => true
    | _ => false

/-- A default starting column is zero. -/
def outsideGrid (reader : SavedReader) (measure columns gap : Nat) : RequestedRole → Bool
  | .heading _ _ _ (some count) start => !(spanFitsGrid reader measure columns gap count (start.getD 0))
  | _ => false

/-- All role encodings give the same heading guard after the earlier field checks. -/
theorem heading_guard (reader : SavedReader) (measure columns gap : Nat) (role : RequestedRole)
    (grid : headingGrid measure columns gap) (declared : declaredSpan role) :
    headingRole reader role = requiresHeadingPage role ∧
      outsideGrid reader measure columns gap role = outsideGrid .spec measure columns gap role := by
  constructor
  · cases role <;> cases reader <;> rfl
  · cases role with
    | heading _ _ _ count first =>
      cases count with
      | none => rfl
      | some width =>
        have positive : 0 < width := Nat.lt_of_lt_of_le (by decide : 0 < 2) declared
        simp only [outsideGrid,span_fits_grid _ measure columns gap width _ grid positive]
    | _ => rfl

/-- The span cannot fit a grid with two columns when it starts at column one. -/
private theorem heading_guard_witness :
    headingRole .haskell spanExample.role = requiresHeadingPage spanExample.role ∧
      outsideGrid .haskell 152 2 16 spanExample.role = outsideGrid .spec 152 2 16 spanExample.role :=
  heading_guard .haskell _ _ _ _ (by unfold headingGrid; decide) (by exact Nat.le_refl 2)

/-- Rust checks for an empty string.
The other readers use the final byte offset. -/
def sourceEmpty (reader : SavedReader) (input : JsonDatum) : Bool :=
  match reader with
  | .rust => (inputChars input).isEmpty
  | _ => sourceEnd reader input == 0

/-- Nonempty clusters cannot masquerade as an empty heading after decoding. -/
private theorem empty_agrees (reader : SavedReader) (input : JsonDatum)
    (covered : completeClusters input = true) :
    sourceEmpty reader input = sourceEmpty .spec input := by
  cases reader <;> simp only [sourceEmpty,source_end _ input covered]
  apply Bool.eq_iff_iff.mpr
  simp [sourceEnd,String.utf8ByteSize_eq_zero_iff]

/-- A heading with no text or no available column range has a single refusal code. -/
def headingFailure : String := "layout.heading-does-not-fit"

/-- A break refusal or a count limit on the same block precedes the heading test. -/
def pageBlockIssue (reader : SavedReader) (measure columns gap : Nat)
    (block : PreparedBlock) (offset : Option Nat) : Option ParagraphFailure :=
  match paragraphFailure reader block.text offset with
  | some refused => some refused
  | none =>
    if headingRole reader block.role then
      let outside := outsideGrid reader measure columns gap block.role
      let empty := sourceEmpty reader block.text
      if outside || empty then some (headingFailure,0,sourceEnd reader block.text) else none
    else none

/-- The specification keeps the first error and uses the complete byte range for a size refusal. -/
def requestedIssue (measure columns gap : Nat) (block : PreparedBlock)
    (offset : Option Nat) : Option ParagraphFailure :=
  let title := requiresHeadingPage block.role
  let wrong := sourceEmpty .spec block.text || outsideGrid .spec measure columns gap block.role
  (paragraphFailure .spec block.text offset).orElse fun _ =>
    if title && wrong then some (headingFailure,0,sourceEnd .spec block.text) else none

/-- The block's role, measured source and own offset determine its result. -/
theorem page_block_issue (reader : SavedReader) (measure columns gap : Nat)
    (block : PreparedBlock) (offset : Option Nat) (grid : headingGrid measure columns gap)
    (ready : blockReady block) :
    pageBlockIssue reader measure columns gap block offset = requestedIssue measure columns gap block offset := by
  obtain ⟨role,outside⟩ := heading_guard reader _ _ _ _ grid ready.1
  simp only [pageBlockIssue,requestedIssue,paragraph_failure reader _ _ ready.2,paragraph_failure .spec _ _ ready.2,
    empty_agrees reader _ ready.2,source_end reader _ ready.2,role,outside]
  cases offset with
  | some => rfl
  | none =>
    cases inputLimit .spec block.text with
    | some => rfl
    | none =>
      cases requiresHeadingPage block.role <;> cases sourceEmpty .spec block.text <;>
        cases outsideGrid .spec measure columns gap block.role <;> rfl

/-- The failed heading has a three-byte source and a normal decoded span. -/
private theorem page_block_issue_witness :
    pageBlockIssue .ocaml 152 2 16 spanExample none = requestedIssue 152 2 16 spanExample none :=
  page_block_issue .ocaml 152 2 16 _ _ (by unfold headingGrid; decide) declared_blocks_witness

/-- A shared heading and an endnote are distinguished even on empty source text. -/
private theorem empty_titles :
    let shared : PreparedBlock := ⟨"h",.shared true none none false,blankNote⟩
    let ending : PreparedBlock := ⟨"e",.endnote "p" 0 none 2 none,blankNote⟩
    pageBlockIssue .racket 152 2 16 shared none = some (headingFailure,0,0) ∧
    pageBlockIssue .rust 152 2 16 ending none = none := by
  decide +kernel

/-- The page plan tracks the indexes of headings and endnotes.
The protocol gives each paragraph at most one of those roles. -/
def roleIndexes (index : Nat) (prior : List Nat) : RequestedRole → List Nat
  | .body => prior
  | _ => index :: prior

/-- A duplicate map key or a failed second measurement would be a fatal error. -/
def reservationFailed (reader : SavedReader) (measure columns gap index : Nat)
    (prior : List Nat) (role : RequestedRole) : Bool :=
  match reader,role with
  | .rust,.body => false
  | .rust,_ => prior.contains index || outsideGrid .rust measure columns gap role
  | _,_ => false

/-- A successful heading check implies both preconditions of the plan insertion. -/
private theorem fresh_role (reader : SavedReader) (measure columns gap index : Nat)
    (prior : List Nat) (block : PreparedBlock) (offset : Option Nat)
    (before : ∀ i ∈ prior, i < index)
    (accepted : pageBlockIssue reader measure columns gap block offset = none) :
    reservationFailed reader measure columns gap index prior block.role = false ∧
      ∀ i ∈ roleIndexes index prior block.role, i < index + 1 := by
  have missing : index ∉ prior := fun found => Nat.lt_irrefl index (before index found)
  obtain ⟨id,role,input⟩ := block
  constructor
  · cases reader <;> try rfl
    cases role with
    | heading lines move boundary span first =>
      simp [reservationFailed,missing]
      simp [pageBlockIssue,headingRole] at accepted
      split at accepted <;> try contradiction
      split at accepted <;> simp_all
    | _ => simp [reservationFailed,missing,outsideGrid]
  · intro i used
    have next := fun h => Nat.lt_succ_of_lt (before i h)
    cases role <;> simp [roleIndexes] at used <;> first
      | exact next used
      | rcases used with rfl | found <;> first | exact Nat.lt_succ_self _ | exact next found

/-- Body admission either identifies a refusal or reaches the notes. -/
abbrev Admission := (String × ParagraphFailure) ⊕ Unit

/-- Traverse the body in order, keeping the original index for every reservation. -/
def admitBlocks (reader : SavedReader) (measure columns gap : Nat) :
    Nat → List Nat → List ContinuousJob → Except String Admission
  | _,_,[] => .ok (.inr ())
  | index,prior,(block,offset) :: rest =>
    match pageBlockIssue reader measure columns gap block offset with
    | some problem => .ok (.inl (block.id,problem))
    | none =>
      if reservationFailed reader measure columns gap index prior block.role then .error "invalid reservation"
      else admitBlocks reader measure columns gap (index + 1) (roleIndexes index prior block.role) rest

/-- The first offending body block alone determines the reply. -/
def firstBlockIssue (measure columns gap : Nat) (jobs : List ContinuousJob) :
    Option (String × ParagraphFailure) :=
  jobs.findSome? fun job =>
    (requestedIssue measure columns gap job.1 job.2).map fun reason => (job.1.id,reason)

/-- No reservation can mask a later refusal, even after an arbitrary accepted prefix. -/
theorem admit_blocks (reader : SavedReader) (measure columns gap index : Nat)
    (prior : List Nat) (jobs : List ContinuousJob) (grid : headingGrid measure columns gap)
    (before : ∀ i ∈ prior, i < index) (ready : ∀ job ∈ jobs, blockReady job.1) :
    admitBlocks reader measure columns gap index prior jobs =
      .ok (match firstBlockIssue measure columns gap jobs with
           | some failure => .inl failure
           | none => .inr ()) := by
  induction jobs generalizing index prior with
  | nil => rfl
  | cons job rest ih =>
    obtain ⟨block,offset⟩ := job
    have head := ready (block,offset) List.mem_cons_self
    have tail : ∀ job ∈ rest, blockReady job.1 := fun job listed => ready job (List.mem_cons_of_mem _ listed)
    have check := page_block_issue reader _ _ _ block offset grid head
    unfold firstBlockIssue
    rw [admitBlocks,check]
    cases issue : requestedIssue measure columns gap block offset with
    | some reason => simp [List.findSome?,issue]
    | none =>
      have safe := fresh_role reader _ _ _ index prior block offset before (check.trans issue)
      simp only [List.findSome?,issue,Option.map_none,safe.1,Bool.false_eq_true,↓reduceIte]
      exact ih _ _ safe.2 tail

/-- The first heading loses its column at the right edge.
A later paragraph has an independent break error. -/
private theorem admit_blocks_witness :
    admitBlocks .rust 152 2 16 1 [0] [(spanExample,none),(spanExample,some 2)] =
      .ok (.inl ("h",headingFailure,0,3)) :=
  admit_blocks .rust 152 2 16 1 [0] [(spanExample,none),(spanExample,some 2)]
    (by unfold headingGrid; decide) (by simp) (by simp [declared_blocks_witness])

/-- Associate the offsets of the body and the notes with the exact texts passed to the builder. -/
def cachedIssue (rows : ClassRows) (width : Char → Option Char) (block : PreparedBlock) : Option Nat :=
  callerOffset .spec rows width (fun _ => false) block.text

/-- Pairing a complete body with its offsets never consumes the following entries. -/
private theorem body_points (blocks : List PreparedBlock) (point : PreparedBlock → Option Nat)
    (tail : List (Option Nat)) :
    (blocks.zip (blocks.map point ++ tail)).map Prod.snd = blocks.map point := by
  induction blocks <;> simp_all

/-- The last body entry and the first note never share an offset slot. -/
theorem page_offsets (rows : ClassRows) (width : Char → Option Char) (size : GridSize)
    (columns : Fin 2147483648) (points : List (Option Nat)) (assets : Attachments)
    (line : Nat) (body : JsonDatum) (frame : DocumentFrame) (blocks : List PreparedBlock)
    (valid : fittingDomain rows width size columns points assets line (.document body frame blocks)) :
    (blocks.zip points).map Prod.fst = blocks ∧
      (blocks.zip points).map Prod.snd = blocks.map (cachedIssue rows width) ∧
      points.drop blocks.length = assets.notes.map (fun note => cachedIssue rows width note.block) := by
  have selected := valid.1.2.2
  simp only [selectLayout,bind,Except.bind,pure,Except.pure] at selected
  split at selected <;> try contradiction
  rename_i result built
  have parts := (successful_scan .spec rows width (fun _ => false) _ _ result built).2.1
  rw [(Prod.mk.inj (Except.ok.inj selected)).2,List.map_append,List.map_map,List.map_map] at parts
  rw [parts]
  simp [List.map_fst_zip,body_points,Function.comp_def]
  constructor <;> intros <;> rfl

/-- Two thirty-unit columns leave no third column for this span. -/
def spanDocument : JsonDatum :=
  .object [("writing_mode".toList,.text "vertical-rl".toList),
    ("page".toList,.object [("em".toList,.number 10),("characters_per_line".toList,.number 3),
      ("lines_per_column".toList,.number 1),("columns".toList,.number 2),
      ("line_gap".toList,.number 0),("column_gap".toList,.number 0)]),
    ("blocks".toList,.array [spanRequest])]

/-- A valid title that only fails after the column range is checked. -/
def spanFrame : DocumentFrame := ⟨true,.page (10,60,30) ⟨2,by decide⟩,30,[spanRequest]⟩

/-- The example reaches pagination through actual decoding, reference resolution and preflight. -/
private theorem span_domain :
    fittingDomain [] (fun _ => none) (10,60,30) ⟨2,by decide⟩ [none] emptyAssets 1
      (.document spanDocument spanFrame [spanExample]) := by
  have well : wireDomain spanDocument = true := by
    simp [spanDocument,spanRequest,markedNote,noteField,noteMember,memberValue,
      wireDomain,boundedDatum,integerValues,uniqueKeys,keyCount] <;> decide +kernel
  refine ⟨⟨⟨⟨⟨⟨well,rfl,rfl⟩,rfl⟩,rfl⟩,?_⟩,trivial,?_⟩,rfl,by simp,rfl⟩
  · exact (resolved_references .spec 1 spanFrame [spanExample] emptyAssets (by simp [emptyAssets])).mp rfl
  · have validated : pagePreflight .spec [] noteExampleText = none := by decide +kernel
    have point : callerOffset .spec [] (fun _ => none) (fun _ => false) noteExampleText = none := by decide +kernel
    simp only [selectLayout,document_build_order,deferred_builders,spanExample,emptyAssets,List.map_cons,List.map_nil,
      List.append_nil,List.findSome?,show appendixPairs [] = [] from rfl,validated,point,bind,Except.bind,pure,Except.pure]
    rfl

/-- No note offset appears after the single heading. -/
private theorem page_offsets_witness :
    ([spanExample].zip [(none : Option Nat)]).map Prod.fst = [spanExample] ∧
      ([spanExample].zip [(none : Option Nat)]).map Prod.snd = [spanExample].map (cachedIssue [] (fun _ => none)) ∧
      ([none] : List (Option Nat)).drop 1 = emptyAssets.notes.map (fun note => cachedIssue [] (fun _ => none) note.block) :=
  page_offsets _ _ _ _ _ _ _ _ _ _ span_domain

/-- Every block that reaches placement has an admitted source and fits the declared column range. -/
def pagePermit (measure columns gap : Nat) (job : ContinuousJob) : Prop :=
  job.2 = none ∧ inputLimit .spec job.1.text = none ∧
    (requiresHeadingPage job.1.role = true →
      sourceEmpty .spec job.1.text = false ∧ outsideGrid .spec measure columns gap job.1.role = false)

/-- Each successful admission discharges all the local tests on its own block. -/
private theorem requested_clear (measure columns gap : Nat) (block : PreparedBlock) (point : Option Nat) :
    requestedIssue measure columns gap block point = none ↔ pagePermit measure columns gap (block,point) := by
  cases point with
  | some => simp [requestedIssue,paragraphFailure,pagePermit,Option.orElse]
  | none =>
    cases bound : inputLimit .spec block.text <;>
      cases title : requiresHeadingPage block.role <;>
        simp [requestedIssue,paragraphFailure,pagePermit,bound,title,Option.orElse]

/-- Successful admission certifies all body jobs, including the last one. -/
private theorem all_admitted (measure columns gap : Nat) (jobs : List ContinuousJob) :
    firstBlockIssue measure columns gap jobs = none ↔ ∀ job ∈ jobs, pagePermit measure columns gap job := by
  induction jobs with
  | nil => simp [firstBlockIssue]
  | cons job rest ih =>
    obtain ⟨block,point⟩ := job
    simp only [List.forall_mem_cons,← ih,← requested_clear]
    unfold firstBlockIssue
    cases issue : requestedIssue measure columns gap block point <;> simp [List.findSome?,issue]

/-- Every job in an accepted body satisfies the local size and paragraph checks. -/
theorem admitted_jobs (measure columns gap : Nat) (jobs : List ContinuousJob) (job : ContinuousJob)
    (clear : firstBlockIssue measure columns gap jobs = none) (used : job ∈ jobs) :
    pagePermit measure columns gap job := by
  exact (all_admitted _ _ _ _).mp clear job used

/-- The same title fits exactly on a three-column grid. -/
private theorem admitted_jobs_witness :
    pagePermit 152 3 16 (spanExample,none) :=
  admitted_jobs _ _ _ [(spanExample,none)] _ rfl List.mem_cons_self

/-- Restrict remaining page proofs to the blocks and notes that reach them. -/
def headingDomain (rows : ClassRows) (width : Char → Option Char) (size : GridSize)
    (columns : Fin 2147483648) (points : List (Option Nat)) (assets : Attachments) (line : Nat)
    (input : BlockRequest) : Prop :=
  fittingDomain rows width size columns points assets line input ∧
  match input with
  | .paragraph _ => False
  | .document body _ blocks =>
    ∀ job ∈ blocks.zip points, pagePermit size.2.2 columns.val (blockGap body) job

/-- Return the earliest refusal before any placement.
Only nonempty paginated documents can enter this stage. -/
def headingAnswer (reader : SavedReader) (pages : LayoutContent) : LayoutContent :=
  fun route points assets styles line id request =>
    match route,request with
    | .paginated geometry columns,.document body _ blocks =>
      match admitBlocks reader geometry.2.2 columns.val (blockGap body) 0 [] (blocks.zip points) with
      | .error message => .inl message
      | .ok (.inl (key,issue)) => .inr (documentFailure reader id key issue)
      | .ok (.inr ()) => pages route points assets styles line id request
    | _,_ => pages route points assets styles line id request

/-- The selected block, failure interval, and continuation all come from the original request. -/
theorem heading_answer (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (geometry : GridSize) (columns : Fin 2147483648) (points : List (Option Nat)) (assets : Attachments)
    (line : Nat) (id : String) (input : BlockRequest) (before after : LayoutContent)
    (valid : fittingDomain rows width geometry columns points assets line input)
    (pages : headingDomain rows width geometry columns points assets line input →
      before (.paginated geometry columns) points assets (blockStyles .spec input) line id input =
        after (.paginated geometry columns) points assets (blockStyles .spec input) line id input) :
    headingAnswer reader before (.paginated geometry columns) points assets (blockStyles .spec input) line id input =
      headingAnswer .spec after (.paginated geometry columns) points assets (blockStyles .spec input) line id input := by
  cases input with
  | paragraph value => exact False.elim valid.2
  | document body frame blocks =>
    have grid := heading_grid body frame _ _ valid.1.1.1.1.1.2.1 valid.2.1
    have decoded := declared_blocks frame frame.blocks blocks valid.1.1.1.1.1.2.2
    have cover := (page_offsets _ _ _ _ _ _ _ _ _ _ valid).1
    have ready : ∀ job ∈ blocks.zip points, blockReady job.1 := by
      intro job used
      exact decoded _ (cover ▸ List.mem_map_of_mem used)
    have agree := fun r => admit_blocks r _ _ _ 0 [] _ grid (by simp) ready
    simp only [headingAnswer,agree]
    cases problem : firstBlockIssue geometry.2.2 columns.val (blockGap body) (blocks.zip points) with
    | none => exact pages ⟨valid,fun job => admitted_jobs _ _ _ _ job problem⟩
    | some pair =>
      obtain ⟨key,issue⟩ := pair
      exact congrArg Sum.inr (limit_record reader id key issue).2

/-- The byte count in the refusal comes from the full source of the failed heading. -/
private theorem heading_answer_witness :
    let request := BlockRequest.document spanDocument spanFrame [spanExample]
    let route := LayoutRoute.paginated (10,60,30) ⟨2,by decide⟩
    let pages : LayoutContent := fun _ _ _ _ => blockMarker
    headingAnswer .rust pages route [none] emptyAssets (blockStyles .spec request) 1 "d" request =
      .inr (documentFailure .spec "d" "h" (headingFailure,0,3)) :=
  heading_answer .rust _ _ _ _ _ _ _ "d" _ (fun _ _ _ _ => blockMarker) (fun _ _ _ _ => blockMarker)
    span_domain (by intros; rfl)

/-- Run complete streams with drawing, body and heading admission in document order. -/
def headingRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (prepare : LinePreparation) (place : LinePlacement)
    (pages : LayoutContent) : List (List UInt8) → Transcript :=
  limitRun reader rows width ideograph prepare place (headingAnswer reader pages)

/-- Only admitted body blocks can generate obligations for the remaining page computations. -/
theorem heading_calls (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (first second : LinePreparation)
    (left right : LinePlacement)
    (inputs : ∀ value, admittedDomain rows width value → first value = second value)
    (placed : ∀ value path warning, admittedDomain rows width value → chosenLines second value path warning →
      left value path warning = right value path warning)
    (before after : LayoutContent)
    (pages : ∀ geometry columns points assets line id request,
      headingDomain rows width geometry columns points assets line request →
      before (.paginated geometry columns) points assets (blockStyles .spec request) line id request =
        after (.paginated geometry columns) points assets (blockStyles .spec request) line id request)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    headingRun reader rows width ideograph first left before chunks =
      headingRun .spec rows width (fun _ => false) second right after parts := by
  apply limit_calls reader rows checked _ _ _ _ _ _ inputs placed _ _ _ chunks parts bytes
  intro geometry columns points assets line id input valid
  exact heading_answer reader _ _ _ _ _ _ _ _ _ before after valid (pages geometry columns points assets line id input)

/-- The first record spans two input chunks. -/
private theorem heading_calls_witness :
    headingRun .haskell [] (fun _ => none) (fun _ => false) exampleBreaks examplePlacement
      (fun _ _ _ _ => blockMarker) [paragraphMessages.take 5,paragraphMessages.drop 5] =
    headingRun .spec [] (fun _ => none) (fun _ => false) exampleBreaks examplePlacement
      (fun _ _ _ _ => blockMarker) [paragraphMessages] :=
  heading_calls .haskell [] (by decide) _ _ _ _ _ _ (by intros; rfl) (by intros; rfl)
    _ _ (by intros; rfl) _ _ (by simp)

/-- Common preparation, line placement and placement of admitted pages suffice for equal complete transcripts. -/
theorem heading_run (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (prepare : LinePreparation)
    (place : LinePlacement) (pages : LayoutContent)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    headingRun reader rows width ideograph prepare place pages chunks =
      headingRun .spec rows width (fun _ => false) prepare place pages parts := by
  exact heading_calls reader rows checked _ _ _ _ _ _ (by intros; rfl) (by intros; rfl)
    _ _ (by intros; rfl) chunks parts bytes

/-- An empty leading chunk leaves the final result intact. -/
private theorem heading_run_witness :
    headingRun .ocaml [] (fun _ => none) (fun _ => true) exampleBreaks examplePlacement
      (fun _ _ _ _ => blockMarker) [[],paragraphMessages] =
    headingRun .spec [] (fun _ => none) (fun _ => false) exampleBreaks examplePlacement
      (fun _ _ _ _ => blockMarker) [paragraphMessages] :=
  heading_run .ocaml [] (by decide) _ _ _ _ _ _ _ (by simp)

/-- All six pairs preserve the terminal outcome and earlier records with common line inputs, placement and remaining page computation. -/
theorem heading_pairs (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool)
    (prepare : LinePreparation) (place : LinePlacement) (next : LayoutContent) (r h o k : List (List UInt8))
    (hsBytes : r.flatten = h.flatten) (mlBytes : r.flatten = o.flatten) (rkBytes : r.flatten = k.flatten) :
    sixTranscripts (headingRun .rust rows width ideograph prepare place next r)
      (headingRun .haskell rows width ideograph prepare place next h)
      (headingRun .ocaml rows width ideograph prepare place next o)
      (headingRun .racket rows width ideograph prepare place next k) := by
  rw [heading_run .rust rows checked _ _ _ _ _ r r rfl,heading_run .haskell rows checked _ _ _ _ _ h r hsBytes.symm,
    heading_run .ocaml rows checked _ _ _ _ _ o r mlBytes.symm,heading_run .racket rows checked _ _ _ _ _ k r rkBytes.symm]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- Each reader receives the paragraph and document across different byte partitions. -/
private theorem heading_pairs_witness :
    sixTranscripts (headingRun .rust [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement (fun _ _ _ _ => blockMarker) [paragraphMessages])
      (headingRun .haskell [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement (fun _ _ _ _ => blockMarker) [paragraphMessages.take 17,paragraphMessages.drop 17])
      (headingRun .ocaml [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement (fun _ _ _ _ => blockMarker) [paragraphMessages,[]])
      (headingRun .racket [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement (fun _ _ _ _ => blockMarker) [[],paragraphMessages]) :=
  heading_pairs [] (by decide) (fun _ => some '=') (fun _ => false)
    exampleBreaks examplePlacement (fun _ _ _ _ => blockMarker) [paragraphMessages] [paragraphMessages.take 17,paragraphMessages.drop 17]
    [paragraphMessages,[]] [[],paragraphMessages] (by simp) (by simp) (by simp)

end Jlreq.Wire
