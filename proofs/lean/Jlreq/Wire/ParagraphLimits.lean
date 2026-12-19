-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Wire.LineSearch

/-!
# Paragraph refusals before line selection

An interior break takes priority over excess constructs and tab stops.
A count failure covers the full UTF-8 source and does not stop the stream.
The page continuation still owes a proof on nonempty documents with fitting illustrations.
The line recurrence takes prepared edges and placement as parameters.
-/

namespace Jlreq.Wire

/-- Count refusals have distinct codes even when both limits are exceeded. -/
def constructsCode : String := "compose.construct-limit"

/-- This limit applies to the declared stops, including those not reached by a line. -/
def stopsCode : String := "compose.tab-stop-limit"

/-- Apply the two strict comparisons in declaration order.
The specification describes the accepted intervals directly. -/
def countLimit (reader : SavedReader) (constructs stops : Nat) : Option String :=
  match reader with
  | .spec =>
    if constructs ≤ 4096 then if stops ≤ 4096 then none else some stopsCode
    else some constructsCode
  | .rust =>
    if constructs > 4096 then some constructsCode
    else if stops > 4096 then some stopsCode else none
  | .haskell | .ocaml | .racket =>
    if decide (4096 < constructs) then some constructsCode
    else if decide (4096 < stops) then some stopsCode else none

/-- Both endpoints are inclusive and simultaneous excess reports the construct count. -/
theorem count_limit (reader : SavedReader) (constructs stops : Nat) :
    countLimit reader constructs stops = countLimit .spec constructs stops ∧
    (countLimit reader constructs stops = none ↔ constructs ≤ 4096 ∧ stops ≤ 4096) ∧
    (countLimit reader constructs stops = some constructsCode ↔ 4096 < constructs) ∧
    (countLimit reader constructs stops = some stopsCode ↔ constructs ≤ 4096 ∧ 4096 < stops) := by
  have distinct : constructsCode ≠ stopsCode := by decide
  cases reader <;> by_cases a : 4096 < constructs <;> by_cases b : 4096 < stops <;>
    simp [countLimit,a,b,← Nat.not_lt,distinct,Ne.symm distinct]

/-- The last construct is admitted while the next stop fails. -/
private theorem count_limit_witness :
    countLimit .rust 4096 4097 = countLimit .spec 4096 4097 ∧
    (countLimit .rust 4096 4097 = none ↔ 4096 ≤ 4096 ∧ 4097 ≤ 4096) ∧
    (countLimit .rust 4096 4097 = some constructsCode ↔ 4096 < 4096) ∧
    (countLimit .rust 4096 4097 = some stopsCode ↔ 4096 ≤ 4096 ∧ 4096 < 4097) :=
  count_limit _ _ _

/-- The reported endpoint uses the final covered span in Haskell and the byte buffer elsewhere. -/
def sourceEnd (reader : SavedReader) (input : JsonDatum) : Nat :=
  match reader with
  | .haskell => coveredEnd 0 (inputSpans input)
  | .ocaml | .racket => (String.ofList (inputChars input)).toByteArray.size
  | .rust | .spec => (String.ofList (inputChars input)).utf8ByteSize

/-- The cluster fold and byte lengths agree even on the empty source. -/
theorem source_end (reader : SavedReader) (input : JsonDatum) (valid : completeClusters input = true) :
    sourceEnd reader input = sourceEnd .spec input := by
  have bound := (input_spans input valid).1
  cases reader <;> simp only [sourceEnd,String.size_toByteArray]
  exact covered_end .spec _ _ bound

/-- The final range ends on the third byte, beyond the single scalar. -/
private theorem source_end_witness : sourceEnd .haskell noteExampleText = sourceEnd .spec noteExampleText :=
  source_end .haskell _ (by decide +kernel)

/-- Select the actual collections retained by the builder.
OCaml stores the two lists as arrays. -/
def inputLimit (reader : SavedReader) (input : JsonDatum) : Option String :=
  let stops := inputItems input "tab_stops"
  match reader with
  | .ocaml => countLimit reader (constructItems input).toArray.size stops.toArray.size
  | _ => countLimit reader (constructItems input).length stops.length

/-- The builder keeps each declaration once in each collection. -/
theorem input_limit (reader : SavedReader) (input : JsonDatum) :
    inputLimit reader input = inputLimit .spec input := by
  cases reader <;> simp only [inputLimit,List.size_toArray] <;> exact (count_limit _ _ _).1

/-- The empty paragraph needs neither collection. -/
private theorem input_limit_witness : inputLimit .ocaml blankNote = inputLimit .spec blankNote :=
  input_limit _ _

/-- The reason and both endpoints travel together until the appropriate writer runs. -/
abbrev ParagraphFailure := String × Nat × Nat

/-- Validate the paragraph first, preserve the earliest refused break and check counts before rendering. -/
def paragraphFailure (reader : SavedReader) (input : JsonDatum) (offset : Option Nat) : Option ParagraphFailure :=
  match offset with
  | some point => some (refusedCode,point,point)
  | none => (inputLimit reader input).map fun code => (code,0,sourceEnd reader input)

/-- A blocked split has priority, and a count failure covers the entire measured source. -/
theorem paragraph_failure (reader : SavedReader) (input : JsonDatum) (offset : Option Nat)
    (valid : completeClusters input = true) :
    paragraphFailure reader input offset =
      match offset with
      | some n => some (refusedCode,n,n)
      | none => (inputLimit .spec input).map fun reason => (reason,0,sourceEnd .spec input) := by
  cases offset <;> simp only [paragraphFailure,input_limit reader,source_end reader input valid]

/-- The refusal still points to the interior of the expression. -/
private theorem paragraph_failure_witness :
    paragraphFailure .racket pageFormula (some 1) = some (refusedCode,1,1) :=
  paragraph_failure .racket pageFormula (some 1) (by decide +kernel)

/-- Use coverage to rewrite only the limit checks on the reached inputs. -/
private theorem same_failure (reader : SavedReader) (input : JsonDatum) (offset : Option Nat)
    (valid : completeClusters input = true) :
    paragraphFailure reader input offset = paragraphFailure .spec input offset := by
  rw [paragraph_failure reader input offset valid,paragraph_failure .spec input offset valid]

/-- A standalone paragraph omits the document key. -/
def paragraphResponse (reader : SavedReader) (id : String) (failure : ParagraphFailure) : String :=
  compactJson reader (replyEnvelope reader paragraphProtocol id (refusalBody failure.1 (rangeReply failure.2)))

/-- The document variant preserves the block identifier independently of the request identifier. -/
def documentFailure (reader : SavedReader) (id block : String) (failure : ParagraphFailure) : String :=
  let fields := [(blockIdField.toList,JsonDatum.text block.toList),
    ("code".toList,.text failure.1.toList),("range".toList,rangeReply failure.2)]
  documentRecord reader id (.object [("refusal".toList,.object fields)])

/-- Both refusal writers encode the selected code and both endpoints without recomputing them. -/
theorem limit_record (reader : SavedReader) (id block : String) (reason : ParagraphFailure) :
    paragraphResponse reader id reason = paragraphResponse .spec id reason ∧
    documentFailure reader id block reason = documentFailure .spec id block reason := by
  constructor
  · unfold paragraphResponse
    rw [reply_envelope reader _ _ _ (.inl rfl),compact_json reader]
  · dsimp only [documentFailure,documentRecord]
    rw [reply_envelope reader _ _ _ (.inr rfl),compact_json reader]

/-- A note identifier and a two-byte interval must survive the writer. -/
private theorem limit_record_witness :
    paragraphResponse .ocaml "p" (stopsCode,0,2) = paragraphResponse .spec "p" (stopsCode,0,2) ∧
    documentFailure .ocaml "p" "n" (stopsCode,0,2) = documentFailure .spec "p" "n" (stopsCode,0,2) :=
  limit_record _ _ _ _

/-- The builder already handled any refused offset on the standalone path. -/
def limitedParagraph (reader : SavedReader) (engine : ParagraphEngine) (id : String) (input : JsonDatum) :
    String ⊕ String :=
  match paragraphFailure reader input none with
  | some failure => .inr (paragraphResponse reader id failure)
  | none => standaloneAnswer reader engine id input

/-- A limit result prevents a composition call and returns through the normal response channel. -/
theorem limited_paragraph (reader : SavedReader) (first second : ParagraphEngine) (id : String) (input : JsonDatum)
    (covered : completeClusters input = true)
    (agree : inputLimit .spec input = none → first input = second input) :
    limitedParagraph reader first id input =
      match inputLimit .spec input with
      | some code => .inr (paragraphResponse .spec id (code,0,sourceEnd .spec input))
      | none => standaloneAnswer .spec second id input := by
  rw [limitedParagraph,paragraph_failure reader input none covered]
  cases h : inputLimit .spec input with
  | none => exact standalone_answer _ _ _ _ _ (agree h)
  | some code => exact congrArg Sum.inr (limit_record reader id id (code,0,sourceEnd .spec input)).1

/-- A single cluster with no tab stops still reaches the layout engine. -/
private theorem limited_paragraph_witness :
    limitedParagraph .haskell (fun _ => .ok composedExample) "p" noteExampleText =
      standaloneAnswer .spec (fun _ => .ok composedExample) "p" noteExampleText :=
  limited_paragraph .haskell _ (fun _ => .ok composedExample) _ _ (by decide +kernel) (by intros; rfl)

/-- A refusal names a block, a reason and both endpoints.
Only success carries accumulated rows. -/
abbrev LimitedResult := (String × ParagraphFailure) ⊕ ParagraphRows

/-- Iterate in document order.
A fatal error prevents any subsequent block from deciding the outcome. -/
def limitedRows (reader : SavedReader) (compose : RowComposer) (prior : ParagraphRows) :
    List ContinuousJob → Except String LimitedResult
  | [] => .ok (.inr (restoreRows reader prior))
  | (block,offset) :: rest =>
    match paragraphFailure reader block.text offset with
    | some reason => .ok (.inl (block.id,reason))
    | none =>
      match compose block.text with
      | .error (.fatal message) => .error message
      | .error .exhausted => .ok (.inl (block.id,transitionCode,0,sourceEnd reader block.text))
      | .ok output => limitedRows reader compose (storeRows reader block.id prior output) rest

/-- A refusal discards any number of preceding lines and diagnostics without examining the suffix. -/
theorem discard_rows (reader : SavedReader) (compose : RowComposer) (prior : ParagraphRows)
    (block : PreparedBlock) (offset : Option Nat) (rest : List ContinuousJob) (failure : ParagraphFailure)
    (stop : paragraphFailure reader block.text offset = some failure) :
    limitedRows reader compose prior ((block,offset) :: rest) = .ok (.inl (block.id,failure)) := by
  simp only [limitedRows,stop]

/-- The accumulated diagnostics disappear too. -/
private theorem discard_rows_witness :
    limitedRows .ocaml exampleRows ([.null],[.null]) [(preparedSide.block,some 2),(preparedSide.block,none)] =
      .ok (.inl (preparedSide.block.id,refusedCode,2,2)) :=
  discard_rows _ _ _ _ _ _ _ rfl

/-- Reversal and append produce identical records, with composition required only below both limits. -/
theorem limited_rows (reader : SavedReader) (left right : RowComposer) (prior : ParagraphRows)
    (jobs : List ContinuousJob)
    (covered : ∀ block, (block,none) ∈ jobs → completeClusters block.text = true)
    (agree : ∀ block, (block,none) ∈ jobs → inputLimit .spec block.text = none → left block.text = right block.text) :
    limitedRows reader left prior jobs = limitedRows .spec right (restoreRows reader prior) jobs := by
  induction jobs generalizing prior with
  | nil => rfl
  | cons job rest ih =>
    obtain ⟨block,offset⟩ := job
    cases offset with
    | some => rfl
    | none =>
      have head := List.mem_cons_self (a := (block,none)) (l := rest)
      rw [limitedRows,limitedRows,same_failure reader block.text none (covered block head)]
      cases failed : paragraphFailure .spec block.text none with
      | some => rfl
      | none =>
        simp [paragraphFailure] at failed
        rw [agree _ head failed]
        cases right block.text with
        | error issue =>
          cases issue with
          | fatal => rfl
          | exhausted => simp only [source_end reader _ (covered block head)]
        | ok output =>
          simp only [ih _ (fun b h => covered b (List.mem_cons_of_mem _ h))
            (fun b h => agree b (List.mem_cons_of_mem _ h)),(store_rows _ _ _ _).1]

/-- A late refusal follows an accepted block. -/
private theorem limited_rows_witness :
    limitedRows .haskell exampleRows ([],[]) [(preparedSide.block,none),(preparedSide.block,some 1)] =
      limitedRows .spec exampleRows (restoreRows .haskell ([],[])) [(preparedSide.block,none),(preparedSide.block,some 1)] := by
  apply limited_rows
  · intro block listed
    simp at listed
    subst block
    decide +kernel
  · intros
    rfl

/-- Only an error that escaped the builder and the two count guards can stop composition here. -/
def limitedOutput (reader : SavedReader) (id : String) (geometry : Option GridSize) :
    Except String LimitedResult → String ⊕ String
  | .error message => .inl message
  | .ok (.inl (key,reason)) => .inr (documentFailure reader id key reason)
  | .ok (.inr rows) => .inr (documentRecord reader id (continuousBody reader geometry (.inr rows)))

/-- Errors remain fatal while the other two cases return the matching canonical bytes. -/
theorem limited_output (reader : SavedReader) (id : String) (geometry : Option GridSize)
    (result : Except String LimitedResult) (message : String) :
    limitedOutput reader id geometry result = limitedOutput .spec id geometry result ∧
    limitedOutput reader id geometry (.error message) = .inl message := by
  constructor
  · cases result with
    | error => rfl
    | ok response =>
      cases response with
      | inr rows => exact congrArg Sum.inr (continuous_record reader id geometry (.inr rows))
      | inl pair =>
        obtain ⟨key,reason⟩ := pair
        exact congrArg Sum.inr (limit_record reader id key reason).2
  · rfl

/-- No partial reply precedes the error. -/
private theorem limited_output_witness :
    limitedOutput .racket "id" none (.error "failed") = limitedOutput .spec "id" none (.error "failed") ∧
    limitedOutput .racket "id" none (.error "failed") = .inl "failed" :=
  limited_output _ _ _ _ _

/-- Only admitted paragraphs can reach preparation and placement. -/
def admittedDomain (rows : ClassRows) (width : Char → Option Char) (input : JsonDatum) : Prop :=
  compositionDomain rows width input ∧ inputLimit .spec input = none

/-- For every body item not rejected at a break, the block fields provide complete coverage. -/
private theorem continuous_coverage (rows : ClassRows) (width : Char → Option Char) (input : JsonDatum)
    (valid : continuousDomain rows width input) :
    completeClusters input = true := by
  obtain ⟨⟨frame,item,block,_,checked,rfl⟩,_⟩ := valid
  simp only [readBlock,bind,Except.bind,pure,Except.pure] at checked
  split at checked <;> try contradiction
  split at checked <;> try contradiction
  rename_i fields
  split at checked <;> try contradiction
  cases checked
  exact (paragraph_coverage _ _ _ fields).2

/-- A completed document includes all rows, even when the source is empty.
The page continuation is called only on a separate route. -/
def limitAnswer (reader : SavedReader) (engine : ParagraphEngine) (pages : LayoutContent) : LayoutContent :=
  fun route points assets styles line id request =>
    match route,request with
    | _,.paragraph value => limitedParagraph reader engine id value
    | .continuous geometry,.document _ _ blocks =>
      limitedOutput reader id geometry (limitedRows reader (composeRows reader engine) ([],[]) (blocks.zip points))
    | _,.document .. => illustrationAnswer reader pages route points assets styles line id request

/-- Preserve the original ordering of all validation, drawing admission and content checks. -/
def limitRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (prepare : LinePreparation) (place : LinePlacement)
    (pages : LayoutContent) : List (List UInt8) → Transcript :=
  preflightRun reader rows width ideograph (limitAnswer reader (searchedParagraph reader prepare place) pages)

/-- Standalone and continuous calls depend only on admitted text.
Page calls still use the earlier illustration test before any paragraph result. -/
theorem limit_calls (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (first second : LinePreparation)
    (left right : LinePlacement)
    (inputs : ∀ value, admittedDomain rows width value → first value = second value)
    (placed : ∀ value path warning, admittedDomain rows width value → chosenLines second value path warning →
      left value path warning = right value path warning)
    (before after : LayoutContent)
    (pages : ∀ geometry columns points assets line id request,
      fittingDomain rows width geometry columns points assets line request →
      before (.paginated geometry columns) points assets (blockStyles .spec request) line id request =
        after (.paginated geometry columns) points assets (blockStyles .spec request) line id request)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    limitRun reader rows width ideograph first left before chunks =
      limitRun .spec rows width (fun _ => false) second right after parts := by
  apply preflight_domain reader rows checked _ _ _ _ _ chunks parts bytes
  intro route points assets line id input valid
  have same (value : JsonDatum) (ready : admittedDomain rows width value) :
      searchedParagraph reader first left value = searchedParagraph .spec second right value :=
    searched_paragraph reader first second left right value (inputs value ready)
      (fun path warning => placed value path warning ready)
  cases input with
  | paragraph value =>
    have selected := valid.2.2
    simp only [selectLayout,Except.ok.injEq,Prod.mk.injEq] at selected
    obtain ⟨rfl,rfl⟩ := selected
    have ordinary := composition_domain rows width _ _ _ _ valid
    obtain ⟨source,_,fields⟩ := valid.1.1.1.1
    have covered := (paragraph_coverage _ source _ fields).2
    have agree := fun pass => same value ⟨ordinary,pass⟩
    simp only [limitAnswer]
    rw [limited_paragraph reader _ _ _ _ covered agree,limited_paragraph .spec _ _ _ _ covered (fun _ => rfl)]
  | document body frame blocks =>
    cases route with
    | paragraph =>
      have selected := valid.2.2
      simp only [selectLayout,bind,Except.bind,pure,Except.pure] at selected
      split at selected <;> try contradiction
      have route := (Prod.mk.inj (Except.ok.inj selected)).1
      cases kind : frame.grid <;> cases blocks <;> simp [routeLayout,kind] at route
    | continuous geometry =>
      have available := fun block listed =>
        continuous_domain rows width geometry points assets line body frame blocks block valid listed
      have complete := fun block listed => continuous_coverage _ _ _ (available block listed)
      have agree := fun block listed pass => compose_rows reader _ _ _
        (same block.text ⟨Or.inr (available block listed),pass⟩)
      have empty : restoreRows reader ([],[]) = ([],[]) := by cases reader <;> rfl
      simp only [limitAnswer]
      rw [limited_rows reader _ _ _ _ complete agree,empty]
      exact (limited_output reader _ _ _ "").1
    | paginated geometry columns =>
      have selected := valid.2.2
      simp only [selectLayout,bind,Except.bind,pure,Except.pure] at selected
      split at selected <;> try contradiction
      have route := (Prod.mk.inj (Except.ok.inj selected)).1
      have ready : frame.grid = .page geometry columns ∧ blocks ≠ [] := by
        cases kind : frame.grid <;> cases blocks <;> simp [routeLayout,kind] at route ⊢
        exact route
      have select : ∀ r, firstPicture r blocks geometry.2.2 (noteNumber "em" (noteField "page" body))
          (noteNumber "line_gap" (noteField "page" body)) (noteNumber "lines_per_column" (noteField "page" body))
          assets.pictures = .ok ((pageViolation geometry.2.2 body assets).map (·.mark.id)) :=
        fun r => first_picture r line frame blocks assets _ _ _ _ valid.1.2
      simp only [limitAnswer,illustrationAnswer,picture_choice _ _ _ _ ready.2,select]
      cases picked : pageViolation geometry.2.2 body assets with
      | none => exact pages _ _ _ _ _ _ _ ⟨valid,ready.1,ready.2,picked⟩
      | some p => exact congrArg Sum.inr (picture_refusal reader id p.mark.id)

/-- The first record spans two input chunks. -/
private theorem limit_calls_witness :
    limitRun .haskell [] (fun _ => none) (fun _ => false) exampleBreaks examplePlacement
      (fun _ _ _ _ => blockMarker) [paragraphMessages.take 5,paragraphMessages.drop 5] =
    limitRun .spec [] (fun _ => none) (fun _ => false) exampleBreaks examplePlacement
      (fun _ _ _ _ => blockMarker) [paragraphMessages] :=
  limit_calls .haskell [] (by decide) _ _ _ _ _ _ (by intros; rfl) (by intros; rfl)
    _ _ (by intros; rfl) _ _ (by simp)

/-- Common preparation, placement and remaining page functions suffice for equal complete transcripts. -/
theorem limit_run (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (prepare : LinePreparation)
    (place : LinePlacement) (pages : LayoutContent)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    limitRun reader rows width ideograph prepare place pages chunks =
      limitRun .spec rows width (fun _ => false) prepare place pages parts := by
  exact limit_calls reader rows checked _ _ _ _ _ _ (by intros; rfl) (by intros; rfl)
    _ _ (by intros; rfl) chunks parts bytes

/-- An empty leading chunk leaves the final result intact. -/
private theorem limit_run_witness :
    limitRun .ocaml [] (fun _ => none) (fun _ => true) exampleBreaks examplePlacement
      (fun _ _ _ _ => blockMarker) [[],paragraphMessages] =
    limitRun .spec [] (fun _ => none) (fun _ => false) exampleBreaks examplePlacement
      (fun _ _ _ _ => blockMarker) [paragraphMessages] :=
  limit_run .ocaml [] (by decide) _ _ _ _ _ _ _ (by simp)

/-- All six pairs preserve the terminal outcome and earlier records with common line inputs, placement and remaining page computation. -/
theorem limit_pairs (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool)
    (prepare : LinePreparation) (place : LinePlacement) (next : LayoutContent) (r h o k : List (List UInt8))
    (hsBytes : r.flatten = h.flatten) (mlBytes : r.flatten = o.flatten) (rkBytes : r.flatten = k.flatten) :
    sixTranscripts (limitRun .rust rows width ideograph prepare place next r)
      (limitRun .haskell rows width ideograph prepare place next h)
      (limitRun .ocaml rows width ideograph prepare place next o)
      (limitRun .racket rows width ideograph prepare place next k) := by
  rw [limit_run .rust rows checked _ _ _ _ _ r r rfl,limit_run .haskell rows checked _ _ _ _ _ h r hsBytes.symm,
    limit_run .ocaml rows checked _ _ _ _ _ o r mlBytes.symm,limit_run .racket rows checked _ _ _ _ _ k r rkBytes.symm]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- Each reader receives the paragraph and document across different byte partitions. -/
private theorem limit_pairs_witness :
    sixTranscripts (limitRun .rust [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement (fun _ _ _ _ => blockMarker) [paragraphMessages])
      (limitRun .haskell [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement (fun _ _ _ _ => blockMarker) [paragraphMessages.take 17,paragraphMessages.drop 17])
      (limitRun .ocaml [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement (fun _ _ _ _ => blockMarker) [paragraphMessages,[]])
      (limitRun .racket [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement (fun _ _ _ _ => blockMarker) [[],paragraphMessages]) :=
  limit_pairs [] (by decide) (fun _ => some '=') (fun _ => false)
    exampleBreaks examplePlacement (fun _ _ _ _ => blockMarker) [paragraphMessages] [paragraphMessages.take 17,paragraphMessages.drop 17]
    [paragraphMessages,[]] [[],paragraphMessages] (by simp) (by simp) (by simp)

end Jlreq.Wire
