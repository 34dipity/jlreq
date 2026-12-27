-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Wire.Preflight

/-!
# Continuous document responses

A document returns either one refusal or every line and diagnostic in source order.
The proof relates forward and reversed accumulators, then compares the encoded envelopes.
The paragraph engine and the two remaining forms of layout are explicit arguments.
-/

namespace Jlreq.Wire

/-- A result identifies its source using the protocol's block identifier field. -/
def blockIdField : String := "block_id"

/-- Each line and diagnostic carries the exact identifier of its source paragraph. -/
def tagItem (id key : String) (value : JsonDatum) : JsonDatum :=
  .object [(blockIdField.toList,.text id.toList),(key.toList,value)]

/-- Recover both fields from a tagged item, even if the identifier looks like a field name. -/
theorem tag_item (id key : String) (value : JsonDatum) (different : key ≠ blockIdField) :
    noteField blockIdField (tagItem id key value) = .text id.toList ∧
    noteField key (tagItem id key value) = value := by
  have distinct : blockIdField.toList ≠ key.toList := by
    intro same
    apply different
    exact (String.toList_inj.mp same).symm
  simp [noteField,noteMember,tagItem,memberValue,distinct]

/-- The identifier can match the key naming its nested line. -/
private theorem tag_item_witness :
    noteField blockIdField (tagItem "line" "line" .null) = .text "line".toList ∧
    noteField "line" (tagItem "line" "line" .null) = .null :=
  tag_item _ _ _ (by decide)

/-- Rust extends a vector.
Haskell reverses a group and the other readers fold by prepending one item at a time. -/
def storeItems (reader : SavedReader) (id key : String) (prior items : List JsonDatum) : List JsonDatum :=
  let tag := tagItem id key
  match reader with
  | .rust | .spec => prior ++ items.map tag
  | .haskell => (items.map tag).reverse ++ prior
  | .ocaml | .racket => items.foldl (fun acc item => tag item :: acc) prior

/-- The final reversal acts on the whole accumulated list. -/
def restoreItems (reader : SavedReader) (items : List JsonDatum) : List JsonDatum :=
  match reader with
  | .rust | .spec => items
  | .haskell | .ocaml | .racket => items.reverse

/-- Appending another paragraph preserves the whole prefix and the order within the new group. -/
theorem store_items (reader : SavedReader) (id key : String) (prior items : List JsonDatum) :
    restoreItems reader (storeItems reader id key prior items) =
      restoreItems reader prior ++ items.map (tagItem id key) := by
  cases reader <;> simp [restoreItems,storeItems]

/-- Two further items follow an earlier group in source order. -/
private theorem store_items_witness :
    restoreItems .racket (storeItems .racket "p" "line" [.number 0] [.number 1,.number 2]) =
      restoreItems .racket [.number 0] ++ [JsonDatum.number 1,.number 2].map (tagItem "p" "line") :=
  store_items .racket _ _ _ _

/-- Lines and diagnostics are separate arrays with independent lengths. -/
abbrev ParagraphRows := List JsonDatum × List JsonDatum

/-- Keep the two lists apart even when one paragraph emits no lines. -/
def storeRows (reader : SavedReader) (id : String) (prior output : ParagraphRows) : ParagraphRows :=
  (storeItems reader id "line" prior.1 output.1,storeItems reader id "diagnostic" prior.2 output.2)

/-- Restore source order after the final paragraph. -/
def restoreRows (reader : SavedReader) (state : ParagraphRows) : ParagraphRows :=
  (restoreItems reader state.1,restoreItems reader state.2)

/-- Every line and every diagnostic has exactly one position in the result. -/
theorem store_rows (reader : SavedReader) (id : String) (prior output : ParagraphRows) :
    restoreRows reader (storeRows reader id prior output) = storeRows .spec id (restoreRows reader prior) output ∧
    (storeRows reader id prior output).1.length = prior.1.length + output.1.length ∧
    (storeRows reader id prior output).2.length = prior.2.length + output.2.length := by
  constructor
  · simp only [restoreRows,storeRows,store_items]
    rfl
  · cases reader <;> simp [storeRows,storeItems,Nat.add_comm]

/-- The second block contributes two rows and one diagnostic. -/
private theorem store_rows_witness :
    restoreRows .ocaml (storeRows .ocaml "q" ([.null],[]) ([.number 2,.number 3],[.truth true])) =
      storeRows .spec "q" (restoreRows .ocaml ([.null],[])) ([.number 2,.number 3],[.truth true]) ∧
    (storeRows .ocaml "q" ([.null],[]) ([.number 2,.number 3],[.truth true])).1.length = 1 + 2 ∧
    (storeRows .ocaml "q" ([.null],[]) ([.number 2,.number 3],[.truth true])).2.length = 0 + 1 :=
  store_rows .ocaml "q" ([.null],[]) ([.number 2,.number 3],[.truth true])

/-- A resource refusal and an implementation error use separate channels. -/
inductive ParagraphIssue where
  /-- Terminate the stream with a diagnostic. -/
  | fatal (message : String)
  /-- Preserve the line budget refusal as an ordinary reply. -/
  | exhausted

/-- The search budget covers both passes of one paragraph. -/
def transitionCode : String := "compose.transition-limit"

/-- Report the complete source range in bytes even for multibyte characters. -/
def transitionEnd (input : JsonDatum) : Nat :=
  (String.ofList (inputChars input)).utf8ByteSize

/-- A blocked break identifies one byte and a search refusal covers the whole block. -/
inductive BlockStop where
  /-- A break splits an indivisible construct. -/
  | blocked (point : Nat)
  /-- The search budget applies to every source byte. -/
  | exhausted (size : Nat)

/-- Only a complete layout has two ordered lists. -/
abbrev ContinuousResult := (String × BlockStop) ⊕ ParagraphRows

/-- The paragraph engine supplies rows, a search refusal or a fatal error. -/
abbrev RowComposer := JsonDatum → Except ParagraphIssue ParagraphRows

/-- A job binds each validated block to its own refusal offset. -/
abbrev ContinuousJob := PreparedBlock × Option Nat

/-- The first refusal replaces every accumulated row.
An out-of-band error reaches the protocol handler instead. -/
def collectRows (reader : SavedReader) (compose : RowComposer) (prior : ParagraphRows) :
    List ContinuousJob → Except String ContinuousResult
  | [] => .ok (.inr (restoreRows reader prior))
  | (block,some point) :: _ => .ok (.inl (block.id,.blocked point))
  | (block,none) :: rest =>
    match compose block.text with
    | .error (.fatal message) => .error message
    | .error .exhausted => .ok (.inl (block.id,.exhausted (transitionEnd block.text)))
    | .ok output => collectRows reader compose (storeRows reader block.id prior output) rest

/-- Accumulation order is unobservable, including when the first refusal or error appears late. -/
theorem collect_rows (reader : SavedReader) (compose : RowComposer) (prior : ParagraphRows)
    (jobs : List ContinuousJob) :
    collectRows reader compose prior jobs = collectRows .spec compose (restoreRows reader prior) jobs := by
  induction jobs generalizing prior with
  | nil => rfl
  | cons job rest ih =>
    obtain ⟨block,point⟩ := job
    cases point with
    | some => rfl
    | none =>
      rw [collectRows,collectRows]
      cases result : compose block.text with
      | error issue => cases issue <;> rfl
      | ok rows =>
        simp only [ih,(store_rows reader block.id prior rows).1]

/-- A concrete output for tracing order without requiring the paragraph engine. -/
def exampleRows : RowComposer := fun value => .ok ([value,.number 2],[.number 3])

/-- An earlier pair of rows is retained before composition of a further paragraph. -/
private theorem collect_rows_witness :
    collectRows .haskell exampleRows ([.number 2,.number 1],[.null]) [(markedParagraph,none)] =
      collectRows .spec exampleRows (restoreRows .haskell ([.number 2,.number 1],[.null])) [(markedParagraph,none)] :=
  collect_rows .haskell _ _ _

/-- These jobs have no refusal and each paragraph supplies rows. -/
def composedPrefix (compose : RowComposer) (jobs : List ContinuousJob) : Bool :=
  jobs.all fun (block,point) => point.isNone && (compose block.text).isOk

/-- The first refusal ignores any number of earlier successful paragraphs and the unexamined tail. -/
theorem continuous_refusal (reader : SavedReader) (compose : RowComposer) (prior : ParagraphRows)
    (prefixJobs : List ContinuousJob) (block : PreparedBlock) (point : Nat) (tail : List ContinuousJob)
    (complete : composedPrefix compose prefixJobs = true) :
    collectRows reader compose prior (prefixJobs ++ (block,some point) :: tail) = .ok (.inl (block.id,.blocked point)) := by
  induction prefixJobs generalizing prior with
  | nil => rfl
  | cons first jobs ih =>
    obtain ⟨head,position⟩ := first
    simp only [composedPrefix,List.all_cons,Bool.and_eq_true] at complete
    have openHead : position = none := Option.isNone_iff_eq_none.mp complete.1.1
    subst position
    cases h : compose head.text with
    | error =>
      have good := complete.1.2
      rw [h] at good
      cases good
    | ok output =>
      simp only [List.cons_append,collectRows,h]
      exact ih _ complete.2

/-- The first paragraph succeeds and two later paragraphs would refuse at distinct byte offsets. -/
private theorem continuous_refusal_witness :
    collectRows .rust exampleRows ([],[]) ([(markedParagraph,none)] ++
      [(markedEnding,some 3),(markedParagraph,some 6)]) = .ok (.inl (markedEnding.id,.blocked 3)) :=
  continuous_refusal .rust exampleRows ([],[]) [(markedParagraph,none)] markedEnding 3 [(markedParagraph,some 6)] rfl

/-- An engine error is terminal even if a later paragraph has a blocked break. -/
theorem continuous_failure (reader : SavedReader) (compose : RowComposer) (prior : ParagraphRows)
    (block : PreparedBlock) (tail : List ContinuousJob) (reason : String) (failed : compose block.text = .error (.fatal reason)) :
    collectRows reader compose prior ((block,none) :: tail) = .error reason := by
  rw [collectRows,failed]

/-- A terminal engine error and a refusal travel through distinct branches. -/
private theorem continuous_failure_witness :
    collectRows .haskell (fun _ => .error (.fatal "layout")) ([],[]) [(markedParagraph,none),(markedEnding,some 3)] =
      .error "layout" :=
  continuous_failure .haskell (fun _ => .error (.fatal "layout")) _ _ _ _ rfl

/-- An ordinary layout is exactly its ordered groups, with no suppressed empty or multirow case. -/
def assembledGroups (outputs : List (String × ParagraphRows)) : ParagraphRows :=
  (outputs.flatMap fun output => output.2.1.map (tagItem output.1 "line"),
   outputs.flatMap fun output => output.2.2.map (tagItem output.1 "diagnostic"))

/-- The induction invariant relates both concrete accumulators to the flattened suffix. -/
private theorem assembled_suffix (reader : SavedReader) (compose : RowComposer)
    (groups : List (PreparedBlock × ParagraphRows))
    (success : ∀ group ∈ groups, compose group.1.text = .ok group.2) (prior : ParagraphRows) :
    collectRows reader compose prior (groups.map fun group => (group.1,none)) =
    let rows := assembledGroups (groups.map fun group => (group.1.id,group.2))
    .ok (.inr ((restoreRows reader prior).1 ++ rows.1,(restoreRows reader prior).2 ++ rows.2)) := by
  induction groups generalizing prior with
  | nil => simp [collectRows,assembledGroups]
  | cons first rest ih =>
    have before := success first (by simp)
    have later := fun item member => success item (List.mem_cons_of_mem first member)
    simp only [List.map_cons,collectRows,before,ih later,(store_rows reader _ _ _).1]
    simp [assembledGroups,storeRows,storeItems,List.append_assoc]

/-- Every successfully composed group appears in the result in its original position. -/
theorem assembled_groups (reader : SavedReader) (compose : RowComposer)
    (groups : List (PreparedBlock × ParagraphRows))
    (success : ∀ group ∈ groups, compose group.1.text = .ok group.2) :
    collectRows reader compose ([],[]) (groups.map fun group => (group.1,none)) =
      .ok (.inr (assembledGroups (groups.map fun group => (group.1.id,group.2)))) := by
  have empty : restoreRows reader ([],[]) = ([],[]) := by cases reader <;> rfl
  rw [assembled_suffix reader compose groups success,empty]
  rfl

/-- The two groups contain four line records and two diagnostics. -/
def pairedGroups : List (PreparedBlock × ParagraphRows) :=
  [ (markedParagraph,([markedParagraph.text,.number 2],[.number 3])),
    (markedEnding,([markedEnding.text,.number 2],[.number 3])) ]

/-- Neither the second group nor its diagnostic can precede the first. -/
private theorem assembled_groups_witness :
    collectRows .ocaml exampleRows ([],[]) (pairedGroups.map fun group => (group.1,none)) =
      .ok (.inr (assembledGroups (pairedGroups.map fun group => (group.1.id,group.2)))) :=
  assembled_groups .ocaml exampleRows pairedGroups (by
    intro group h
    simp only [pairedGroups,List.mem_cons,List.not_mem_nil,or_false] at h
    rcases h with rfl | rfl <;> rfl)

/-- An unpaginated document cannot supply a note of any kind. -/
private theorem continuous_notes (body : JsonDatum) (frame : DocumentFrame) (notes : List PreparedNote)
    (grid : frame.grid = .continuous) (valid : measuredNotes .spec body frame = .ok notes) : notes = [] := by
  simp only [measuredNotes,bind,Except.bind] at valid
  split at valid <;> try contradiction
  rename_i items _
  cases items with
  | nil => simp [readAttachments] at valid; exact valid
  | cons item tail =>
    simp only [readAttachments,readNote,noteGeometry,measuredKind,notePage,grid,noteKind,bind,Except.bind] at valid
    by_cases p : ((ruleString (noteField "kind" item)).getD "" == "parallel") = true
    all_goals simp [p] at valid

/-- Any item in an illustration or table array requires a page. -/
private theorem continuous_array {α : Type} (items : List JsonDatum) (read : JsonDatum → Option α)
    (missing invalid : String) (values : List α)
    (valid : pagedList .spec false missing invalid read items = .ok values) : values = [] := by
  cases items with
  | nil => cases valid; rfl
  | cons => contradiction

/-- A successful document with no page cannot contain a note, picture or table. -/
private theorem continuous_assets (body : JsonDatum) (frame : DocumentFrame) (assets : Attachments)
    (grid : frame.grid = .continuous) (notes : measuredNotes .spec body frame = .ok assets.notes)
    (valid : readAttachmentsAfterNotes .spec assets.notes body frame = .ok assets) : assets = emptyAssets := by
  have noNotes := continuous_notes body frame assets.notes grid notes
  rw [noNotes] at valid
  simp only [readAttachmentsAfterNotes,documentPictures,documentTables,notePage,grid,Option.isSome_none,
    bind,Except.bind,pure,Except.pure] at valid
  repeat' split at valid
  all_goals try contradiction
  all_goals
    rename_i ps first _ ts later
    split at first <;> try contradiction
    split at later <;> try contradiction
    have pictures := continuous_array _ _ _ _ ps first
    have tables := continuous_array _ _ _ _ ts later
    cases valid
    rw [pictures,tables]
    rfl

/-- Without a body, no typed reference can name a real source byte. -/
private theorem empty_references (line : Nat) (frame : DocumentFrame) (assets : Attachments)
    (valid : resolvedReferences line frame [] assets) : assets = emptyAssets := by
  have targets := valid.2.2.2
  simp [bodyIndex] at targets
  obtain ⟨notes,pictures,tables⟩ := assets
  simp only at targets
  obtain ⟨rfl,rfl,rfl⟩ := targets
  rfl

/-- The unpaginated function needs no separate traversal for attachments.
If a grid was supplied, the body is empty and the exact size is retained. -/
theorem continuous_inputs (assets : Attachments) (line : Nat) (body : JsonDatum) (frame : DocumentFrame)
    (blocks : List PreparedBlock) (geometry : Option GridSize)
    (valid : referenceDomain assets line (.document body frame blocks))
    (selected : routeLayout .spec frame.grid blocks = .continuous geometry) :
    assets = emptyAssets ∧
      ((frame.grid = .continuous ∧ geometry = none) ∨
        (blocks = [] ∧ ∃ size count, frame.grid = .page size count ∧ geometry = some size)) := by
  have decoded := decoded_grid body frame valid.1.1.1.2.1
  cases grid : frame.grid with
  | invalid => exact False.elim (decoded.2 grid)
  | continuous =>
    rw [grid] at selected
    cases selected
    exact ⟨continuous_assets body frame assets grid valid.1.1.2 valid.1.2,Or.inl ⟨rfl,rfl⟩⟩
  | page size count =>
    rw [grid] at selected
    cases blocks with
    | nil =>
      cases selected
      exact ⟨empty_references line frame assets valid.2,Or.inr ⟨rfl,size,count,rfl,rfl⟩⟩
    | cons => contradiction

/-- The empty page used for dispatch is an accepted document. -/
private theorem empty_reference_domain : referenceDomain emptyAssets 1 (.document noteDocument noteFrame []) := by
  have well : wireDomain noteDocument = true := by
    simp [noteDocument,adjacentBand,wireDomain,boundedDatum,uniqueKeys,integerValues,keyCount] <;> decide +kernel
  refine ⟨⟨⟨⟨well,rfl,rfl⟩,rfl⟩,rfl⟩,?_⟩
  exact (resolved_references .spec 1 noteFrame [] emptyAssets (by simp [emptyAssets])).mp rfl

/-- The width and height include the reserved parallel area even without text. -/
private theorem continuous_inputs_witness :
    emptyAssets = emptyAssets ∧
      ((noteFrame.grid = .continuous ∧ some (8,47,32) = none) ∨
        (([] : List PreparedBlock) = [] ∧ ∃ size count, noteFrame.grid = .page size count ∧ some (8,47,32) = some size)) :=
  continuous_inputs emptyAssets 1 noteDocument noteFrame [] (some (8,47,32)) empty_reference_domain rfl

/-- A document reaching continuous layout has exactly one offset decision per block.
Zipping these lists cannot truncate the input. -/
theorem continuous_jobs (rows : ClassRows) (width : Char → Option Char) (geometry : Option GridSize)
    (points : List (Option Nat)) (assets : Attachments) (line : Nat) (body : JsonDatum)
    (frame : DocumentFrame) (blocks : List PreparedBlock)
    (valid : layoutDomain rows width (.continuous geometry) points assets line (.document body frame blocks)) :
    assets = emptyAssets ∧ points.length = blocks.length ∧
      (blocks.zip points).map Prod.fst = blocks ∧ (blocks.zip points).map Prod.snd = points ∧
      points = blocks.map (fun block => callerOffset .spec rows width (fun _ => false) block.text) := by
  have selected := valid.2.2
  simp only [selectLayout,bind,Except.bind,pure,Except.pure] at selected
  split at selected <;> try contradiction
  rename_i result built
  have equality := Prod.mk.inj (Except.ok.inj selected)
  have clear := (continuous_inputs assets line body frame blocks geometry valid.1 equality.1).1
  have scan := successful_scan .spec rows width (fun _ => false) _ _ result built
  rw [clear,show emptyAssets.notes = [] from rfl,List.map_nil,List.append_nil,equality.2] at scan
  have length : points.length = blocks.length := by simpa using scan.2.2
  refine ⟨clear,length,?_,?_,?_⟩
  · exact List.map_fst_zip (by omega)
  · exact List.map_snd_zip (by omega)
  · simpa [List.map_map,Function.comp_def] using scan.2.1

/-- The input has a vertical body with a single measured scalar. -/
def continuousExample : JsonDatum :=
  .object [("writing_mode".toList,.text "vertical-rl".toList),("line_extent".toList,.number 30),
    ("blocks".toList,.array [noteParagraph markedNote])]

/-- The inherited measure and the original paragraph are still available. -/
def continuousFrame : DocumentFrame := ⟨true,.continuous,30,[noteParagraph markedNote]⟩

/-- The real builder reaches the continuous branch without a refusal. -/
private theorem continuous_example :
    layoutDomain [] (fun _ => none) (.continuous none) [none] emptyAssets 1
      (.document continuousExample continuousFrame [preparedSide.block]) := by
  have well : wireDomain continuousExample = true := by
    simp [continuousExample,noteParagraph,markedNote,noteField,noteMember,memberValue,
      wireDomain,boundedDatum,integerValues,uniqueKeys,keyCount] <;> decide +kernel
  refine ⟨⟨⟨⟨⟨well,rfl,rfl⟩,rfl⟩,rfl⟩,?_⟩,trivial,?_⟩
  · exact (resolved_references .spec 1 continuousFrame [preparedSide.block] emptyAssets (by simp [emptyAssets])).mp rfl
  · have validated : pagePreflight .spec [] noteExampleText = none := by decide +kernel
    have openPoint : callerOffset .spec [] (fun _ => none) (fun _ => false) noteExampleText = none := by decide +kernel
    simp only [selectLayout,document_build_order,deferred_builders,preparedSide,emptyAssets,List.map_cons,List.map_nil,
      List.append_nil,List.findSome?,show appendixPairs [] = [] from rfl,validated,openPoint,bind,Except.bind,pure,Except.pure]
    rfl

/-- A single paragraph keeps its own place and its decision to allow composition. -/
private theorem continuous_jobs_witness :
    emptyAssets = emptyAssets ∧ ([none] : List (Option Nat)).length = [preparedSide.block].length ∧
      ([preparedSide.block].zip ([none] : List (Option Nat))).map Prod.fst = [preparedSide.block] ∧
      ([preparedSide.block].zip ([none] : List (Option Nat))).map Prod.snd = [none] ∧
      [none] = [preparedSide.block].map (fun block => callerOffset .spec [] (fun _ => none) (fun _ => false) block.text) :=
  continuous_jobs [] (fun _ => none) none [none] emptyAssets 1 continuousExample continuousFrame [preparedSide.block]
    continuous_example

/-- The two physical dimensions and the column measure survive even if the body is empty. -/
def replyGrid : Option GridSize → JsonDatum
  | none => .null
  | some (width,height,extent) => .object [("width".toList,.number width),
    ("height".toList,.number height),("line_extent".toList,.number extent)]

/-- Reading the displayed dimensions recovers all three natural numbers. -/
theorem reply_grid (geometry : GridSize) : shownSize (replyGrid (some geometry)) = geometry := by
  obtain ⟨width,height,extent⟩ := geometry
  simp [shownSize,replyGrid,noteNumber,readOrdinal,noteMember,memberValue]

/-- The two-column example has a shorter line measure than the physical width. -/
private theorem reply_grid_witness :
    shownSize (replyGrid (some (320,476,152))) = (320,476,152) :=
  reply_grid _

/-- Only the order of insertion differs.
Continuous layout returns an empty spread array even with a grid. -/
def continuousFields (reader : SavedReader) (geometry : Option GridSize) (rows : ParagraphRows) :
    List (List Char × JsonDatum) :=
  let grid := ("grid".toList,replyGrid geometry)
  let lines := ("lines".toList,JsonDatum.array rows.1)
  let spreads := ("spreads".toList,JsonDatum.array [])
  let reports := ("diagnostics".toList,JsonDatum.array rows.2)
  match reader with
  | .ocaml | .racket => [grid,reports,lines,spreads]
  | _ => [grid,lines,spreads,reports]

/-- The order of insertion cannot change a key, omit a member or introduce a duplicate. -/
theorem continuous_fields (reader : SavedReader) (geometry : Option GridSize) (rows : ParagraphRows) :
    (continuousFields .spec geometry rows).Perm (continuousFields reader geometry rows) ∧
      ((continuousFields .spec geometry rows).map Prod.fst).Nodup := by
  constructor
  · cases reader <;> try exact List.Perm.refl _
    all_goals
      apply List.Perm.cons
      exact (List.Perm.cons _ (List.Perm.swap _ _ [])).trans (List.Perm.swap _ _ [_])
  · simp only [continuousFields,List.map_cons,List.map_nil]
    decide

/-- The diagnostic list may be nonempty even when the line list is empty. -/
private theorem continuous_fields_witness :
    (continuousFields .spec none ([],[.null])).Perm (continuousFields .ocaml none ([],[.null])) ∧
      ((continuousFields .spec none ([],[.null])).map Prod.fst).Nodup :=
  continuous_fields _ _ _

/-- Apply the byte-ordering theorem to objects whose values have already been composed. -/
theorem compact_members (reader : SavedReader) (fields other : List (List Char × JsonDatum))
    (keys : (fields.map Prod.fst).Nodup) (perm : fields.Perm other) :
    compactChars reader (.object other) = compactChars .spec (.object fields) := by
  rw [compact_chars reader,compactChars,compactChars]
  apply rendered_object .spec _ _ _ (perm.map (fun p => (p.1,compactChars .spec p.2)))
  simpa [List.map_map,Function.comp_def] using keys

/-- The integer precedes the array in only one traversal. -/
private theorem compact_members_witness :
    compactChars .racket (.object [(['l'],.array []),(['n'],.number 2)]) =
      compactChars .spec (.object [(['n'],.number 2),(['l'],.array [])]) :=
  compact_members _ _ _ (by decide) (List.Perm.swap _ _ _)

/-- The envelope preserves byte equality of the nested response even for different object traversals. -/
theorem document_envelope_bytes (reader : SavedReader) (id : String) (body expected : JsonDatum)
    (same : compactChars reader body = compactChars .spec expected) :
    compactJson reader (replyEnvelope reader documentProtocol id body) =
      compactJson .spec (replyEnvelope .spec documentProtocol id expected) := by
  rw [reply_envelope reader documentProtocol id body (Or.inr rfl),compact_json reader]
  rw [compact_chars reader] at same
  simp only [compactJson,replyEnvelope,compactChars,List.map_cons,List.map_nil,same]

/-- Two enumerations of a single object's members give the same wrapped message. -/
private theorem document_envelope_bytes_witness :
    compactJson .haskell (replyEnvelope .haskell documentProtocol "頁" (.object [(['n'],.number 2),(['l'],.array [])])) =
      compactJson .spec (replyEnvelope .spec documentProtocol "頁" (.object [(['l'],.array []),(['n'],.number 2)])) :=
  document_envelope_bytes .haskell _ _ _ (compact_members _ _ _ (by decide) (List.Perm.swap _ _ _))

/-- Include the reported byte twice and identify the responsible block.
A refusal has no grid, lines, spreads or diagnostics. -/
def blockRefusal (reader : SavedReader) (id : String) (point : Nat) : JsonDatum :=
  let bounds := match reader with
    | .rust | .haskell => rangeReply (point,point)
    | .ocaml | .racket | .spec => JsonDatum.array [.number point,.number point]
  .object [("refusal".toList,.object [(blockIdField.toList,.text id.toList),
    ("code".toList,.text refusedCode.toList),("range".toList,bounds)])]

/-- All refusal encodings preserve the source byte and the supplied name. -/
theorem block_refusal (reader : SavedReader) (id : String) (point : Nat) :
    blockRefusal reader id point = blockRefusal .spec id point := by
  cases reader <;> rfl

/-- An identifier that includes a line feed remains one string. -/
private theorem block_refusal_witness :
    blockRefusal .rust "p\n" 3 = blockRefusal .spec "p\n" 3 :=
  block_refusal _ _ _

/-- Select the refusal or the complete arrays for an unpaginated document. -/
def continuousBody (reader : SavedReader) (geometry : Option GridSize) : ContinuousResult → JsonDatum
  | .inl (id,.blocked point) => blockRefusal reader id point
  | .inl (id,.exhausted size) =>
    .object [("refusal".toList,.object [(blockIdField.toList,.text id.toList),
      ("code".toList,.text transitionCode.toList),("range".toList,rangeReply (0,size))])]
  | .inr rows => .object (continuousFields reader geometry rows)

/-- The caller supplies the envelope identifier independently of the block identifier. -/
def documentRecord (reader : SavedReader) (id : String) (response : JsonDatum) : String :=
  compactJson reader (replyEnvelope reader documentProtocol id response)

/-- Different object traversals yield identical output for both forms of reply. -/
theorem continuous_record (reader : SavedReader) (id : String) (geometry : Option GridSize) (result : ContinuousResult) :
    documentRecord reader id (continuousBody reader geometry result) =
      documentRecord .spec id (continuousBody .spec geometry result) := by
  apply document_envelope_bytes
  cases result with
  | inl point =>
    obtain ⟨key,stop⟩ := point
    cases stop with
    | blocked =>
      rw [continuousBody,block_refusal]
      exact compact_chars reader _
    | exhausted => exact compact_chars reader _
  | inr rows =>
    obtain ⟨order,keys⟩ := continuous_fields reader geometry rows
    exact compact_members reader _ _ keys order

/-- The empty paged reply displays geometry and still emits no spreads. -/
private theorem continuous_record_witness :
    documentRecord .ocaml "d" (continuousBody .ocaml (some (320,476,152)) (.inr ([],[]))) =
      documentRecord .spec "d" (continuousBody .spec (some (320,476,152)) (.inr ([],[]))) :=
  continuous_record .ocaml _ _ _

/-- The two traversals establish an exact link from each cached decision to the original measured fields. -/
private theorem linked_blocks (rows : ClassRows) (width : Char → Option Char) (frame : DocumentFrame)
    (items : List JsonDatum) (blocks : List PreparedBlock) (points : List (Option Nat))
    (fields : readBlocks .spec (paragraphFields .spec (readStyle .spec) true) frame items = .ok blocks)
    (scan : scanBuilders (pageBuild .spec rows width (fun _ => false)) (blocks.map (·.text)) = .ok points)
    (job : ContinuousJob) (used : job ∈ blocks.zip points) :
    (∃ item ∈ items, readBlock .spec (paragraphFields .spec (readStyle .spec) true) frame item = .ok job.1) ∧
      pageBuild .spec rows width (fun _ => false) job.1.text = .ok job.2 := by
  induction items generalizing blocks points with
  | nil =>
    simp [readBlocks] at fields
    subst blocks
    simp at used
  | cons x xs ih =>
    simp only [readBlocks,bind,Except.bind,pure,Except.pure] at fields
    split at fields <;> try contradiction
    rename_i block first
    split at fields <;> try contradiction
    rename_i later remaining
    cases fields
    simp only [List.map_cons,scanBuilders,bind,Except.bind,pure,Except.pure] at scan
    split at scan <;> try contradiction
    rename_i point checked
    split at scan <;> try contradiction
    rename_i rest done
    cases scan
    rw [List.zip_cons_cons,List.mem_cons] at used
    rcases used with rfl | member
    · exact ⟨⟨x,by simp,first⟩,checked⟩
    · obtain ⟨⟨item,inside,valid⟩,built⟩ := ih later rest remaining done member
      exact ⟨⟨item,List.mem_cons_of_mem _ inside,valid⟩,built⟩

/-- An invocation of the paragraph engine must have passed the field and refusal checks. -/
def continuousDomain (rows : ClassRows) (width : Char → Option Char) (value : JsonDatum) : Prop :=
  (∃ frame item block, frame.grid = RequestedGrid.continuous ∧
    readBlock .spec (paragraphFields .spec (readStyle .spec) true) frame item = .ok block ∧
    block.text = value) ∧ pageBuild .spec rows width (fun _ => false) value = .ok none

/-- No malformed paragraph or blocked split reaches a continuous composition call. -/
theorem continuous_domain (rows : ClassRows) (width : Char → Option Char) (geometry : Option GridSize)
    (points : List (Option Nat)) (assets : Attachments) (line : Nat) (body : JsonDatum)
    (frame : DocumentFrame) (blocks : List PreparedBlock) (block : PreparedBlock)
    (valid : layoutDomain rows width (.continuous geometry) points assets line (.document body frame blocks))
    (listed : (block,none) ∈ blocks.zip points) : continuousDomain rows width block.text := by
  have selected := valid.2.2
  simp only [selectLayout,bind,Except.bind,pure,Except.pure] at selected
  split at selected <;> try contradiction
  rename_i result built
  have equality := Prod.mk.inj (Except.ok.inj selected)
  obtain ⟨empty,source⟩ := continuous_inputs assets line body frame blocks geometry valid.1 equality.1
  rw [empty,show emptyAssets.notes = [] from rfl,List.map_nil,document_build_order,List.append_nil,equality.2] at built
  obtain ⟨⟨item,_,input⟩,ready⟩ := linked_blocks rows width frame frame.blocks blocks points valid.1.1.1.1.2.2
    built (block,none) listed
  rcases source with ⟨grid,_⟩ | ⟨rfl,_⟩
  · exact ⟨⟨frame,item,block,grid,input,rfl⟩,ready⟩
  · simp at listed

/-- A single measured Japanese character reaches the paragraph engine. -/
private theorem continuous_domain_witness :
    continuousDomain [] (fun _ => none) preparedSide.block.text :=
  continuous_domain [] (fun _ => none) none [none] emptyAssets 1 continuousExample continuousFrame
    [preparedSide.block] preparedSide.block continuous_example (by simp)

/-- Changing the composer away from the calls made on this input cannot change the result. -/
private theorem collect_agree (left right : RowComposer) (prior : ParagraphRows) (jobs : List ContinuousJob)
    (agree : ∀ block, (block,none) ∈ jobs → left block.text = right block.text) :
    collectRows .spec left prior jobs = collectRows .spec right prior jobs := by
  induction jobs generalizing prior with
  | nil => rfl
  | cons first rest ih =>
    obtain ⟨block,point⟩ := first
    cases point with
    | some => rfl
    | none =>
      rw [collectRows,collectRows,agree block (List.mem_cons_self ..)]
      cases right block.text with
      | error issue => cases issue <;> rfl
      | ok output => exact ih _ (fun item h => agree item (List.mem_cons_of_mem _ h))

/-- Assemble the response only after the full walk or the first refusal. -/
def continuousOutput (reader : SavedReader) (compose : RowComposer) (id : String) (geometry : Option GridSize)
    (jobs : List ContinuousJob) : String ⊕ String :=
  match collectRows reader compose ([],[]) jobs with
  | .error reason => .inl reason
  | .ok result => .inr (documentRecord reader id (continuousBody reader geometry result))

/-- The emitted line depends only on the rows of paragraphs that can reach composition. -/
theorem continuous_output (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (left right : RowComposer) (id : String) (geometry : Option GridSize)
    (points : List (Option Nat)) (assets : Attachments) (line : Nat) (body : JsonDatum)
    (frame : DocumentFrame) (blocks : List PreparedBlock)
    (valid : layoutDomain rows width (.continuous geometry) points assets line (.document body frame blocks))
    (agree : ∀ value, continuousDomain rows width value → left value = right value) :
    continuousOutput reader left id geometry (blocks.zip points) =
      continuousOutput .spec right id geometry (blocks.zip points) := by
  have same (block : PreparedBlock) (member : (block,none) ∈ blocks.zip points) : left block.text = right block.text :=
    agree _ (continuous_domain rows width geometry points assets line body frame blocks block valid member)
  have empty : restoreRows reader ([],[]) = ([],[]) := by cases reader <;> rfl
  rw [continuousOutput,collect_rows,empty,collect_agree left right _ _ same,continuousOutput]
  cases collectRows .spec right ([],[]) (blocks.zip points) with
  | error => rfl
  | ok result => simp only [continuous_record reader]

/-- The nonempty paragraph returns an encoded response with both output arrays. -/
private theorem continuous_output_witness :
    continuousOutput .rust exampleRows "d" none ([preparedSide.block].zip [none]) =
      continuousOutput .spec exampleRows "d" none ([preparedSide.block].zip [none]) :=
  continuous_output .rust [] (fun _ => none) exampleRows exampleRows "d" none [none] emptyAssets 1 continuousExample
    continuousFrame [preparedSide.block] continuous_example (by intros; rfl)

/-- Only standalone paragraphs and paginated documents still need a separate handler. -/
def remainingLayout (rows : ClassRows) (width : Char → Option Char) (route : LayoutRoute)
    (points : List (Option Nat)) (assets : Attachments) (line : Nat) (input : BlockRequest) : Prop :=
  layoutDomain rows width route points assets line input ∧
    match route with
    | .continuous _ => False
    | _ => True

/-- Dispatch continuous documents directly.
The other two cases go to their own layout and response functions. -/
def continuousAnswer (reader : SavedReader) (compose : RowComposer) (next : LayoutContent) : LayoutContent :=
  fun route points assets styles line id input =>
    match route,input with
    | .continuous geometry,.document _ _ blocks => continuousOutput reader compose id geometry (blocks.zip points)
    | _,_ => next route points assets styles line id input

/-- Process the entire stream through unpaginated layout and response construction. -/
def continuousRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (compose : RowComposer) (next : LayoutContent) : List (List UInt8) → Transcript :=
  preflightRun reader rows width ideograph (continuousAnswer reader compose next)

/-- Agreement on only the reached paragraph calls and the two remaining routes suffices. -/
theorem continuous_calls (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (first second : RowComposer)
    (agree : ∀ value, continuousDomain rows width value → first value = second value)
    (left right : LayoutContent)
    (rest : ∀ route points assets line id request, remainingLayout rows width route points assets line request →
      left route points assets (blockStyles .spec request) line id request =
        right route points assets (blockStyles .spec request) line id request)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    continuousRun reader rows width ideograph first left chunks =
      continuousRun .spec rows width (fun _ => false) second right parts := by
  apply preflight_domain reader rows checked _ _ _ _ _ chunks parts bytes
  intro route points assets line id request valid
  cases route with
  | paragraph => exact rest _ _ _ _ _ _ ⟨valid,trivial⟩
  | paginated => exact rest _ _ _ _ _ _ ⟨valid,trivial⟩
  | continuous geometry =>
    cases request with
    | paragraph =>
      have impossible := valid.2.2
      simp [selectLayout] at impossible
    | document body frame blocks =>
      exact continuous_output reader rows width first second id geometry points assets line body frame blocks valid agree

/-- A continuous message carries a non-ASCII name and the measured block above. -/
def continuousMessage : List UInt8 :=
  ("{\"id\":\"文\",\"protocol\":\"jlreq.conformance.document/1\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"request\":{\"writing_mode\":\"vertical-rl\",\"line_extent\":30," ++
   "\"blocks\":[{\"kind\":\"paragraph\",\"id\":\"n\",\"text\":{\"source\":\"注\",\"frame\":\"full-em\",\"size\":{\"inline\":6,\"block\":6},\"clusters\":[{\"range\":[0,3],\"advance\":6}]}}]}}\n").toUTF8.data.toList

/-- A cut through the name leaves the two replies equal. -/
private theorem continuous_calls_witness :
    continuousRun .haskell [] (fun _ => none) (fun _ => true) exampleRows (fun _ _ _ _ => blockMarker)
      [continuousMessage.take 8,continuousMessage.drop 8] =
    continuousRun .spec [] (fun _ => none) (fun _ => false) exampleRows (fun _ _ _ _ => blockMarker)
      [continuousMessage] :=
  continuous_calls .haskell [] (by decide) _ _ _ _ (by intros; rfl) _ _ (by intros; rfl) _ _ (by simp)

/-- When the remaining functions agree, unpaginated replies agree for every finite input. -/
theorem continuous_run (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (compose : RowComposer) (next : LayoutContent)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    continuousRun reader rows width ideograph compose next chunks =
      continuousRun .spec rows width (fun _ => false) compose next parts := by
  exact continuous_calls reader rows checked _ _ _ _ (by intros; rfl) _ _ (by intros; rfl) chunks parts bytes

/-- The empty suffix has no effect on the result of the final paragraph. -/
private theorem continuous_run_witness :
    continuousRun .ocaml [] (fun _ => none) (fun _ => true) exampleRows (fun _ _ _ _ => blockMarker)
      [continuousMessage,[]] =
    continuousRun .spec [] (fun _ => none) (fun _ => false) exampleRows (fun _ _ _ _ => blockMarker)
      [continuousMessage] :=
  continuous_run .ocaml [] (by decide) _ _ _ _ _ _ (by simp)

/-- All six pairs preserve the terminal outcome and earlier records through continuous layout with a common paragraph engine. -/
theorem continuous_pairs (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool)
    (compose : RowComposer) (next : LayoutContent) (r h o k : List (List UInt8))
    (hsBytes : r.flatten = h.flatten) (mlBytes : r.flatten = o.flatten) (rkBytes : r.flatten = k.flatten) :
    sixTranscripts (continuousRun .rust rows width ideograph compose next r)
      (continuousRun .haskell rows width ideograph compose next h)
      (continuousRun .ocaml rows width ideograph compose next o)
      (continuousRun .racket rows width ideograph compose next k) := by
  rw [continuous_run .rust rows checked _ _ _ _ r r rfl,continuous_run .haskell rows checked _ _ _ _ h r hsBytes.symm,
    continuous_run .ocaml rows checked _ _ _ _ o r mlBytes.symm,continuous_run .racket rows checked _ _ _ _ k r rkBytes.symm]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- Each reader receives the measured block across different byte partitions. -/
private theorem continuous_pairs_witness :
    sixTranscripts (continuousRun .rust [] (fun _ => some '=') (fun _ => false)
      exampleRows (fun _ _ _ _ => blockMarker) [continuousMessage])
      (continuousRun .haskell [] (fun _ => some '=') (fun _ => false)
      exampleRows (fun _ _ _ _ => blockMarker) [continuousMessage.take 17,continuousMessage.drop 17])
      (continuousRun .ocaml [] (fun _ => some '=') (fun _ => false)
      exampleRows (fun _ _ _ _ => blockMarker) [continuousMessage,[]])
      (continuousRun .racket [] (fun _ => some '=') (fun _ => false)
      exampleRows (fun _ _ _ _ => blockMarker) [[],continuousMessage]) :=
  continuous_pairs [] (by decide) (fun _ => some '=') (fun _ => false)
    exampleRows (fun _ _ _ _ => blockMarker) [continuousMessage] [continuousMessage.take 17,continuousMessage.drop 17]
    [continuousMessage,[]] [[],continuousMessage] (by simp) (by simp) (by simp)

end Jlreq.Wire
