-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Wire.References

/-!
# Paragraph validation before document layout

Every paragraph and note must pass the builder checks before placement.
A blocked split leaves later checks active.
A page grid survives an empty body even though the engine skips pagination.
-/

namespace Jlreq.Wire

/-- Every text passed the checks on clusters, constructs and break declarations. -/
def pageFields (value : JsonDatum) : Bool :=
  constructDomain true value && offsetDomain value

/-- The block decoder retains the exact text returned by the field checks. -/
private theorem body_fields (frame : DocumentFrame) (item : JsonDatum) (block : PreparedBlock)
    (valid : readBlock .spec (paragraphFields .spec (readStyle .spec) true) frame item = .ok block) :
    pageFields block.text = true := by
  simp only [readBlock,bind,Except.bind,pure,Except.pure] at valid
  split at valid <;> try contradiction
  split at valid <;> try contradiction
  rename_i fields
  split at valid <;> try contradiction
  cases valid
  exact Bool.and_eq_true_iff.mpr ⟨construct_domain _ _ _ _ fields,offset_domain _ _ _ _ fields⟩

/-- Induction on the original array supplies every later paragraph check. -/
theorem body_page_fields (frame : DocumentFrame) (items : List JsonDatum) (blocks : List PreparedBlock)
    (valid : readBlocks .spec (paragraphFields .spec (readStyle .spec) true) frame items = .ok blocks) :
    (blocks.all fun block => pageFields block.text) = true := by
  induction items generalizing blocks with
  | nil => simp [readBlocks] at valid; subst blocks; rfl
  | cons item rest ih =>
    simp only [readBlocks,bind,Except.bind,pure,Except.pure] at valid
    split at valid <;> try contradiction
    rename_i first good
    split at valid <;> try contradiction
    rename_i later done
    cases valid
    exact Bool.and_eq_true_iff.mpr ⟨body_fields frame item first good,ih later done⟩

/-- The sample measured paragraph uses the same measure as the adjacent note. -/
private theorem body_page_fields_witness :
    ([preparedSide.block].all fun block => pageFields block.text) = true :=
  body_page_fields {noteFrame with measure := 30} [noteParagraph markedNote] [preparedSide.block] rfl

/-- A successful note reader has also checked the text using the adjusted measure. -/
private theorem attached_fields (request : JsonDatum) (frame : DocumentFrame) (item : JsonDatum) (note : PreparedNote)
    (valid : readNote .spec request frame item = .ok note) : pageFields note.block.text = true := by
  simp only [readNote,bind,Except.bind] at valid
  cases h : noteGeometry .spec request frame item with
  | error => rw [h] at valid; contradiction
  | ok triple =>
    obtain ⟨mode,measure,inset⟩ := triple
    rw [h] at valid
    simp only [noteBody,bind,Except.bind,pure,Except.pure] at valid
    split at valid <;> try contradiction
    split at valid <;> try contradiction
    rename_i fields
    split at valid <;> try contradiction
    cases valid
    exact Bool.and_eq_true_iff.mpr ⟨construct_domain _ _ _ _ fields,offset_domain _ _ _ _ fields⟩

/-- Every note must pass the same checks as body text before composition. -/
theorem note_page_fields (request : JsonDatum) (frame : DocumentFrame) (notes : List PreparedNote)
    (valid : measuredNotes .spec request frame = .ok notes) :
    (notes.all fun note => pageFields note.block.text) = true := by
  simp only [measuredNotes,bind,Except.bind] at valid
  split at valid <;> try contradiction
  rename_i items input
  clear input
  induction items generalizing notes with
  | nil => simp [readAttachments] at valid; subst notes; rfl
  | cons item rest ih =>
    simp only [readAttachments,bind,Except.bind,pure,Except.pure] at valid
    split at valid <;> try contradiction
    rename_i first good
    split at valid <;> try contradiction
    rename_i later done
    cases valid
    exact Bool.and_eq_true_iff.mpr ⟨attached_fields request frame item first good,ih later done⟩

/-- The checked note contains a real three-byte cluster. -/
private theorem note_page_fields_witness :
    ([preparedSide].all fun note => pageFields note.block.text) = true :=
  note_page_fields noteRequest noteFrame [preparedSide] rfl

/-- A refusal carries a byte offset and still allows the next validation to run. -/
def pageBuild (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (value : JsonDatum) : Except String (Option Nat) :=
  match pagePreflight reader (appendixPairs rows) value with
  | some reason => .error reason
  | none => .ok (callerOffset reader rows width ideograph value)

/-- Every accepted call returns the same diagnostic, first blocked byte or permission to compose. -/
theorem page_build (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (value : JsonDatum) (fields : pageFields value = true) :
    pageBuild reader rows width ideograph value = pageBuild .spec rows width (fun _ => false) value := by
  obtain ⟨valid,points⟩ := Bool.and_eq_true_iff.mp fields
  have same : mathToken reader rows width ideograph = mathToken .spec rows width (fun _ => false) :=
    funext (fun key => math_token reader rows checked width ideograph key)
  simp only [pageBuild,page_preflight reader (appendixPairs rows) value valid points,
    page_preflight .spec (appendixPairs rows) value valid points,caller_offset reader rows width ideograph value true valid,
    caller_offset .spec rows width (fun _ => false) value true valid,same]
  cases prior : builderIssue .spec (appendixPairs rows) value with
  | some => rfl
  | none =>
    simp only [builderIssue,breakIssue] at prior
    cases shapes : constructIssue .spec (appendixPairs rows) value with
    | some => rw [shapes] at prior; contradiction
    | none =>
      rw [shapes] at prior
      simp only [Option.orElse_none] at prior
      split at prior
      · contradiction
      · cases declared : offsetIssue .spec (appendixPairs rows) value with
        | some => rw [declared] at prior; contradiction
        | none =>
          rw [refused_offset reader (appendixPairs rows) _ value (Bool.and_eq_true_iff.mp valid).1 points shapes declared]

/-- A two-byte formula has no allowed internal division without a math class. -/
def pageFormula : JsonDatum :=
  let span (n : Int) := JsonDatum.object [("range".toList,.array [.number n,.number (n+1)]),
    ("advance".toList,.number 8)]
  .object [("source".toList,.text ['a','+']),("clusters".toList,.array [span 0,span 1]),
    ("constructs".toList,.array [.object [("kind".toList,.text "formula".toList),
      ("range".toList,.array [.number 0,.number 2])]]),
    ("breaks".toList,.array [.object
      [("offset".toList,.number 1),("kind".toList,.text "mandatory".toList)]])]

/-- The blocked byte is a successful result of validation. -/
private theorem page_build_witness :
    pageBuild .ocaml [] (fun _ => none) (fun _ => true) pageFormula =
      pageBuild .spec [] (fun _ => none) (fun _ => false) pageFormula :=
  page_build .ocaml [] (by decide) _ _ _ (by decide +kernel)

/-- Validation stops at an error and preserves a successful refusal at its own position. -/
def scanBuilders (build : JsonDatum → Except String (Option Nat)) :
    List JsonDatum → Except String (List (Option Nat))
  | [] => .ok []
  | value :: tail => do
    let point ← build value
    let rest ← scanBuilders build tail
    return point :: rest

/-- Splitting a scan at the boundary between the body and notes preserves the first error. -/
theorem scan_builders_append (build : JsonDatum → Except String (Option Nat)) (body notes : List JsonDatum) :
    scanBuilders build (body ++ notes) = (do
      let paragraphs ← scanBuilders build body
      let attached ← scanBuilders build notes
      return paragraphs ++ attached : Except String (List (Option Nat))) := by
  induction body with
  | nil =>
    simp only [List.nil_append,scanBuilders,bind,Except.bind,pure,Except.pure]
    cases scanBuilders build notes <;> rfl
  | cons value tail ih =>
    rw [List.cons_append,scanBuilders,scanBuilders,ih]
    cases build value <;> cases scanBuilders build tail <;> cases scanBuilders build notes <;> rfl

/-- A refusal in the body does not end the validation of notes. -/
private theorem scan_builders_append_witness :
    scanBuilders (pageBuild .ocaml [] (fun _ => none) (fun _ => false)) ([pageFormula] ++ [noteExampleText]) = (do
      let paragraphs ← scanBuilders (pageBuild .ocaml [] (fun _ => none) (fun _ => false)) [pageFormula]
      let attached ← scanBuilders (pageBuild .ocaml [] (fun _ => none) (fun _ => false)) [noteExampleText]
      return paragraphs ++ attached : Except String (List (Option Nat))) :=
  scan_builders_append _ _ _

/-- Rust performs a single scan, while Haskell and Racket call the body and note validators separately. -/
def validationIssue (reader : SavedReader) (check : JsonDatum → Option String)
    (body notes : List JsonDatum) : Option String :=
  match reader with
  | .haskell | .racket => (body.findSome? check).orElse fun _ => notes.findSome? check
  | _ => (body ++ notes).findSome? check

/-- A failure anywhere in the body takes precedence over every note failure. -/
theorem validation_issue (reader : SavedReader) (check : JsonDatum → Option String) (body notes : List JsonDatum) :
    validationIssue reader check body notes = (body ++ notes).findSome? check := by
  have join : (body ++ notes).findSome? check =
      (body.findSome? check).orElse fun _ => notes.findSome? check := by
    induction body with
    | nil => rfl
    | cons x xs ih => cases test : check x <;> simp [List.findSome?,test,ih]
  cases reader <;> first | rfl | exact join.symm

/-- The two lists are both nonempty and the note has a distinct error. -/
private theorem validation_issue_witness :
    validationIssue .racket ruleString [.text ['p']] [.text ['n']] =
      ([JsonDatum.text ['p']] ++ [JsonDatum.text ['n']]).findSome? ruleString :=
  validation_issue .racket ruleString _ _

/-- Computing refusal offsets on demand has the same result as keeping them during validation. -/
theorem deferred_builders (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (items : List JsonDatum) :
    scanBuilders (pageBuild reader rows width ideograph) items =
      match items.findSome? (pagePreflight reader (appendixPairs rows)) with
      | some reason => .error reason
      | none => .ok (items.map (callerOffset reader rows width ideograph)) := by
  induction items with
  | nil => rfl
  | cons x xs ih =>
    rw [scanBuilders,ih]
    cases test : pagePreflight reader (appendixPairs rows) x <;>
      cases tail : xs.findSome? (pagePreflight reader (appendixPairs rows)) <;>
      simp [List.findSome?,pageBuild,test,tail,bind,Except.bind,pure,Except.pure]

/-- The refusal is retained next to a paragraph that permits composition. -/
private theorem deferred_builders_witness :
    scanBuilders (pageBuild .rust [] (fun _ => none) (fun _ => true)) [pageFormula,noteExampleText] =
      match [pageFormula,noteExampleText].findSome? (pagePreflight .rust (appendixPairs [])) with
      | some reason => .error reason
      | none => .ok ([pageFormula,noteExampleText].map (callerOffset .rust [] (fun _ => none) (fun _ => true))) :=
  deferred_builders .rust [] _ _ _

/-- OCaml keeps each successful result as it builds the lists.
The other readers defer the offsets used by composition. -/
def documentBuild (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (body notes : List JsonDatum) : Except String (List (Option Nat)) :=
  let build := pageBuild reader rows width ideograph
  match reader with
  | .spec => scanBuilders build (body ++ notes)
  | .ocaml => do
    let paragraphs ← scanBuilders build body
    let attached ← scanBuilders build notes
    return paragraphs ++ attached
  | _ =>
    match validationIssue reader (pagePreflight reader (appendixPairs rows)) body notes with
    | some reason => .error reason
    | none => .ok ((body ++ notes).map (callerOffset reader rows width ideograph))

/-- Each reader uses every body paragraph and every note in the same order. -/
theorem document_build_order (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (body notes : List JsonDatum) :
    documentBuild reader rows width ideograph body notes =
      scanBuilders (pageBuild reader rows width ideograph) (body ++ notes) := by
  cases reader
  case spec => rfl
  case ocaml => exact (scan_builders_append _ body notes).symm
  all_goals simp only [documentBuild,validation_issue,deferred_builders]

/-- A note can refuse composition independently of the body. -/
private theorem document_build_order_witness :
    documentBuild .haskell [] (fun _ => none) (fun _ => true) [noteExampleText] [pageFormula] =
      scanBuilders (pageBuild .haskell [] (fun _ => none) (fun _ => true)) ([noteExampleText] ++ [pageFormula]) :=
  document_build_order .haskell [] _ _ _ _

/-- No invalid entry can be hidden by an earlier refusal. -/
theorem document_build (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (body notes : List JsonDatum)
    (valid : (body ++ notes).all pageFields = true) :
    documentBuild reader rows width ideograph body notes =
      documentBuild .spec rows width (fun _ => false) body notes := by
  rw [document_build_order,document_build_order]
  generalize body ++ notes = items at *
  induction items with
  | nil => rfl
  | cons x xs ih =>
    have fields := Bool.and_eq_true_iff.mp valid
    rw [scanBuilders,scanBuilders,page_build reader rows checked width ideograph x fields.1,ih fields.2]

/-- A tab in a separate note has no declared stop. -/
def unstoppedTab : JsonDatum :=
  .object [("source".toList,.text ['\t']),("clusters".toList,.array [
    .object [("range".toList,.array [.number 0,.number 1]),("advance".toList,.number 8)]])]

/-- Read both constructors to check successful offsets and the exact error text by reduction. -/
private def observeBuild : Except String (List (Option Nat)) → String ⊕ List (Option Nat)
  | .error message => .inl message
  | .ok offsets => .inr offsets

/-- An earlier blocked split is retained on success and suppressed by a later diagnostic. -/
private theorem preflight_examples :
    observeBuild (documentBuild .rust [] (fun _ => none) (fun _ => false) [pageFormula] [noteExampleText]) =
      .inr [some 1,none] ∧
    observeBuild (documentBuild .ocaml [] (fun _ => none) (fun _ => false) [pageFormula] [unstoppedTab]) =
      .inl "input.insufficient-tab-stops: each tab character needs a declared stop on its mandatory-delimited line" := by
  constructor <;> decide +kernel

/-- The error after a refused paragraph exercises the note validator. -/
private theorem document_build_witness :
    documentBuild .racket [] (fun _ => none) (fun _ => true) [pageFormula] [unstoppedTab] =
      documentBuild .spec [] (fun _ => none) (fun _ => false) [pageFormula] [unstoppedTab] :=
  document_build .racket [] (by decide) _ _ _ _ (by decide +kernel)

/-- A successful page read cannot leave the sentinel used for invalid recorded grids. -/
private theorem decoded_page (request page : JsonDatum) (grid : RequestedGrid)
    (valid : readPage .spec request page = .ok grid) : grid ≠ .invalid := by
  simp only [readPage,bind,Except.bind,pure,Except.pure] at valid
  repeat' split at valid
  all_goals try contradiction
  all_goals cases valid; intro eq; contradiction

/-- Successful document decoding gives the precise geometry used by later dispatch. -/
theorem decoded_grid (request : JsonDatum) (frame : DocumentFrame) (valid : readFrame .spec request = .ok frame) :
    readGrid .spec request = .ok frame.grid ∧ frame.grid ≠ .invalid := by
  have found : readGrid .spec request = .ok frame.grid := by
    simp only [readFrame,bind,Except.bind,pure,Except.pure] at valid
    repeat' split at valid
    all_goals try contradiction
    all_goals cases valid; assumption
  refine ⟨found,?_⟩
  unfold readGrid at found
  split at found <;> try contradiction
  split at found
  · have eq := Except.ok.inj found
    rw [← eq]
    intro impossible
    contradiction
  · exact decoded_page _ _ _ found

/-- A page with no body keeps its computed height and width. -/
private theorem decoded_grid_witness :
    readGrid .spec noteDocument = .ok noteFrame.grid ∧ noteFrame.grid ≠ .invalid :=
  decoded_grid noteDocument noteFrame rfl

/-- A completed scan contains exactly one entry per text.
None allows composition and a number gives the byte at which to refuse it. -/
theorem successful_scan (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (body notes : List JsonDatum) (points : List (Option Nat))
    (accepted : documentBuild reader rows width ideograph body notes = .ok points) :
    (body ++ notes).findSome? (pagePreflight reader (appendixPairs rows)) = none ∧
      points = (body ++ notes).map (callerOffset reader rows width ideograph) ∧
      points.length = body.length + notes.length := by
  rw [document_build_order,deferred_builders] at accepted
  split at accepted <;> try contradiction
  cases accepted
  exact ⟨by assumption,rfl,by simp⟩

/-- Reading the success arm is sufficient to recover all cached offsets. -/
private theorem observed_points (result : Except String (List (Option Nat))) (points : List (Option Nat))
    (seen : observeBuild result = .inr points) : result = .ok points := by
  cases result <;> simp_all [observeBuild]

/-- One accepted body and the same accepted text in a note give two entries. -/
private theorem successful_scan_witness :
    ([noteExampleText] ++ [noteExampleText]).findSome? (pagePreflight .spec (appendixPairs [])) = none ∧
      [none,none] = ([noteExampleText] ++ [noteExampleText]).map
        (callerOffset .spec [] (fun _ => none) (fun _ => false)) ∧
      ([none,none] : List (Option Nat)).length = [noteExampleText].length + [noteExampleText].length :=
  successful_scan .spec [] (fun _ => none) (fun _ => false) [noteExampleText] [noteExampleText] [none,none]
    (observed_points _ _ (by decide +kernel))

/-- Standalone text has its own envelope.
An empty body can retain a page size without starting pagination. -/
inductive LayoutRoute where
  /-- A standalone request uses the paragraph reply fields. -/
  | paragraph
  /-- The grid is present for an empty paged document. -/
  | continuous (geometry : Option GridSize)
  /-- A page with body blocks uses the requested column count. -/
  | paginated (geometry : GridSize) (columns : Fin 2147483648)

/-- The paginated path requires both settings and a nonempty body. -/
def routeLayout (reader : SavedReader) (grid : RequestedGrid) (blocks : List PreparedBlock) : LayoutRoute :=
  match grid with
  | .page geometry columns =>
    let active := match reader with
      | .racket => match blocks with | _ :: _ => true | [] => false
      | .rust | .haskell | .ocaml => !blocks.isEmpty
      | .spec => decide (0 < blocks.length)
    if active then .paginated geometry columns else .continuous (some geometry)
  | _ => .continuous none

/-- Presence, column count, dimensions and the empty body guard agree. -/
theorem route_layout (reader : SavedReader) (grid : RequestedGrid) (blocks : List PreparedBlock) :
    routeLayout reader grid blocks = routeLayout .spec grid blocks := by
  cases grid <;> cases blocks <;> cases reader <;> rfl

/-- A single block and an empty array select different paths for the same geometry. -/
theorem body_routes (reader : SavedReader) (size : GridSize) (columns : Fin 2147483648)
    (head : PreparedBlock) (tail : List PreparedBlock) :
    routeLayout reader (.page size columns) [] = .continuous (some size) ∧
    routeLayout reader (.page size columns) (head :: tail) = .paginated size columns ∧
    routeLayout reader .continuous (head :: tail) = .continuous none ∧
    routeLayout reader .continuous [] = .continuous none := by
  cases reader <;> exact ⟨rfl,rfl,rfl,rfl⟩

/-- The empty array takes the nonpaginated path even on a vertical page. -/
private theorem route_layout_witness :
    routeLayout .racket noteFrame.grid [] = routeLayout .spec noteFrame.grid [] :=
  route_layout .racket _ _

/-- The two physical axes are unequal in the horizontal two-column example. -/
private theorem body_routes_witness :
    routeLayout .rust (.page (320,476,152) ⟨2,by decide⟩) [] = .continuous (some (320,476,152)) ∧
    routeLayout .rust (.page (320,476,152) ⟨2,by decide⟩) [markedParagraph] =
      .paginated (320,476,152) ⟨2,by decide⟩ ∧
    routeLayout .rust .continuous [markedParagraph] = .continuous none ∧
    routeLayout .rust .continuous [] = .continuous none :=
  body_routes .rust (320,476,152) ⟨2,by decide⟩ markedParagraph []

/-- Validate the request before dispatch.
The standalone path has already handled refusal, so it has no document offsets. -/
def selectLayout (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (assets : Attachments) :
    BlockRequest → Except String (LayoutRoute × List (Option Nat))
  | .paragraph _ => .ok (.paragraph,[])
  | .document _ frame blocks => do
    let points ← documentBuild reader rows width ideograph (blocks.map (·.text)) (assets.notes.map (·.block.text))
    return (routeLayout reader frame.grid blocks,points)

/-- Validation and dispatch agree on every decoded request, including all fatal diagnostics. -/
theorem select_layout (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (assets : Attachments) (line : Nat) (input : BlockRequest)
    (valid : referenceDomain assets line input) :
    selectLayout reader rows width ideograph assets input =
      selectLayout .spec rows width (fun _ => false) assets input := by
  cases input with
  | paragraph => rfl
  | document body frame blocks =>
    have first := body_page_fields frame frame.blocks blocks valid.1.1.1.2.2
    have later := note_page_fields body frame assets.notes valid.1.1.2
    have fields : ((blocks.map (·.text)) ++ (assets.notes.map (·.block.text))).all pageFields = true := by
      simp only [List.all_append,List.all_map,Function.comp_def,first,later,Bool.and_self]
    simp only [selectLayout,document_build reader rows checked width ideograph _ _ fields,route_layout reader]

/-- No body or note is required for a complete page description. -/
def emptyPage : BlockRequest := .document noteDocument noteFrame []

/-- No notes, illustrations or tables are attached. -/
def emptyAssets : Attachments := ⟨[],[],[]⟩

/-- The document with no body satisfies the decoded input and reference checks. -/
private theorem empty_page_input : referenceDomain emptyAssets 1 emptyPage := by
  have well : wireDomain noteDocument = true := by
    simp [noteDocument,adjacentBand,wireDomain,boundedDatum,uniqueKeys,integerValues,keyCount] <;> decide +kernel
  refine ⟨⟨⟨⟨well,rfl,rfl⟩,rfl⟩,rfl⟩,?_⟩
  exact (resolved_references .spec 1 noteFrame [] emptyAssets (by simp [emptyAssets])).mp rfl

/-- The nonempty page option does not make the empty document paginated. -/
private theorem select_layout_witness :
    selectLayout .haskell [] (fun _ => none) (fun _ => true) emptyAssets emptyPage =
      selectLayout .spec [] (fun _ => none) (fun _ => false) emptyAssets emptyPage :=
  select_layout .haskell [] (by decide) _ _ _ 1 _ empty_page_input

/-- A later proof needs only the calls actually reached after standalone refusal. -/
def standaloneReady (rows : ClassRows) (width : Char → Option Char) : BlockRequest → Prop
  | .paragraph value => builderIssue .spec (appendixPairs rows) value = none ∧
      callerOffset .spec rows width (fun _ => false) value = none
  | .document .. => True

/-- Restrict both continuations to real calls.
The first equality changes the document path and the second changes standalone calls. -/
private theorem accepted_references (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (left right : AttachmentContent)
    (agree : ∀ assets line id request, referenceDomain assets line request → standaloneReady rows width request →
      left assets (blockStyles .spec request) line id request = right assets (blockStyles .spec request) line id request)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    referenceRun reader rows width ideograph left chunks =
      referenceRun .spec rows width (fun _ => false) right parts := by
  let mixed : AttachmentContent := fun assets styles line id request =>
    match request with
    | .paragraph _ => left assets styles line id request
    | .document .. => right assets styles line id request
  refine Eq.trans (b := referenceRun .spec rows width (fun _ => false) mixed parts) ?_ ?_
  · apply reference_domain reader rows checked _ _ _ _ _ chunks parts bytes
    intro assets line id request valid
    cases request with
    | paragraph => rfl
    | document => exact agree _ _ _ _ valid trivial
  · unfold referenceRun attachmentRun noteRun compactRun replyRun callerRun builderRun
    apply assigned_domain .spec _ _ _ parts parts rfl
    intro line id request valid
    cases request with
    | document body frame blocks =>
      simp only [checkedBuilder,callerSelection,noteAnswer,attachmentAnswer,referenceAnswer,mixed]
    | paragraph value =>
      simp only [checkedBuilder,callerSelection]
      cases passed : builderIssue .spec (appendixPairs rows) value with
      | some => rfl
      | none =>
        cases point : callerOffset .spec rows width (fun _ => false) value with
        | some => rfl
        | none =>
          exact agree emptyAssets line id (.paragraph value) ⟨⟨⟨valid,rfl⟩,rfl,rfl⟩,trivial⟩ ⟨passed,point⟩

/-- The next stage receives the branch, blocked offsets, attachments, styles and complete input. -/
abbrev LayoutContent := LayoutRoute → List (Option Nat) → AttachmentContent

/-- A builder diagnostic escapes immediately.
The layout function runs only when every text passes validation. -/
def preflightAnswer (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (next : LayoutContent) : AttachmentContent :=
  fun assets styles line id input =>
    match selectLayout reader rows width ideograph assets input with
    | .error message => .inl message
    | .ok (route,points) => next route points assets styles line id input

/-- Read any finite stream through all builder checks and the pagination decision. -/
def preflightRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (next : LayoutContent) : List (List UInt8) → Transcript :=
  referenceRun reader rows width ideograph (preflightAnswer reader rows width ideograph next)

/-- Only a real layout call needs a downstream proof.
The successful result records the exact arguments of the call. -/
def layoutDomain (rows : ClassRows) (width : Char → Option Char) (route : LayoutRoute)
    (points : List (Option Nat)) (assets : Attachments) (line : Nat) (input : BlockRequest) : Prop :=
  referenceDomain assets line input ∧ standaloneReady rows width input ∧
  selectLayout .spec rows width (fun _ => false) assets input = .ok (route,points)

/-- Downstream implementations may differ away from the domain reached by the decoders. -/
theorem preflight_domain (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (left right : LayoutContent)
    (agree : ∀ route points assets line id request, layoutDomain rows width route points assets line request →
      left route points assets (blockStyles .spec request) line id request =
        right route points assets (blockStyles .spec request) line id request)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    preflightRun reader rows width ideograph left chunks =
      preflightRun .spec rows width (fun _ => false) right parts := by
  apply accepted_references reader rows checked _ _ _ _ _ chunks parts bytes
  intro assets line id request valid ready
  simp only [preflightAnswer,select_layout reader rows checked width ideograph assets line request valid]
  cases stage : selectLayout .spec rows width (fun _ => false) assets request with
  | error => rfl
  | ok result =>
    obtain ⟨route,points⟩ := result
    exact agree route points assets line id request ⟨valid,ready,stage⟩

/-- A cut before the page specification cannot change the later call. -/
private theorem preflight_domain_witness :
    preflightRun .haskell [] (fun _ => none) (fun _ => true) (fun _ _ _ _ => blockMarker)
      [markedMessage.take 71,markedMessage.drop 71] =
    preflightRun .spec [] (fun _ => none) (fun _ => false) (fun _ _ _ _ => blockMarker) [markedMessage] :=
  preflight_domain .haskell [] (by decide) _ _ _ _ (by intros; rfl) _ _ (by simp)

/-- A common layout continuation yields identical transcripts under all partitions. -/
theorem preflight_run (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (next : LayoutContent)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    preflightRun reader rows width ideograph next chunks =
      preflightRun .spec rows width (fun _ => false) next parts := by
  exact preflight_domain reader rows checked _ _ _ _ (by intros; rfl) chunks parts bytes

/-- An empty chunk preceding the request leaves validation unchanged. -/
private theorem preflight_run_witness :
    preflightRun .ocaml [] (fun _ => none) (fun _ => true) (fun _ _ _ _ => blockMarker) [[],markedMessage] =
    preflightRun .spec [] (fun _ => none) (fun _ => false) (fun _ _ _ _ => blockMarker) [markedMessage] :=
  preflight_run .ocaml [] (by decide) _ _ _ _ _ (by simp)

/-- All six pairs preserve the terminal outcome and earlier records through layout selection. -/
theorem preflight_pairs (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool)
    (next : LayoutContent) (r h o k : List (List UInt8))
    (hsBytes : r.flatten = h.flatten) (mlBytes : r.flatten = o.flatten) (rkBytes : r.flatten = k.flatten) :
    sixTranscripts (preflightRun .rust rows width ideograph next r)
      (preflightRun .haskell rows width ideograph next h)
      (preflightRun .ocaml rows width ideograph next o)
      (preflightRun .racket rows width ideograph next k) := by
  rw [preflight_run .rust rows checked _ _ _ r r rfl,preflight_run .haskell rows checked _ _ _ h r hsBytes.symm,
    preflight_run .ocaml rows checked _ _ _ o r mlBytes.symm,preflight_run .racket rows checked _ _ _ k r rkBytes.symm]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- A page, figure and table are split at different positions in the four readers. -/
private theorem preflight_pairs_witness :
    sixTranscripts (preflightRun .rust [] (fun _ => some '=') (fun _ => false)
      (fun _ _ _ _ => blockMarker) [attachmentMessage])
      (preflightRun .haskell [] (fun _ => some '=') (fun _ => false)
      (fun _ _ _ _ => blockMarker) [attachmentMessage.take 17,attachmentMessage.drop 17])
      (preflightRun .ocaml [] (fun _ => some '=') (fun _ => false)
      (fun _ _ _ _ => blockMarker) [attachmentMessage,[]])
      (preflightRun .racket [] (fun _ => some '=') (fun _ => false)
      (fun _ _ _ _ => blockMarker) [[],attachmentMessage]) :=
  preflight_pairs [] (by decide) (fun _ => some '=') (fun _ => false)
    (fun _ _ _ _ => blockMarker) [attachmentMessage] [attachmentMessage.take 17,attachmentMessage.drop 17]
    [attachmentMessage,[]] [[],attachmentMessage] (by simp) (by simp) (by simp)

end Jlreq.Wire
