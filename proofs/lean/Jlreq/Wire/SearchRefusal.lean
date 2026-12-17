-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Wire.SearchWork

/-!
# Paragraph search refusals and later messages

An admitted block with a construct or a tab charges each visited start.
The first exceeded budget replaces any earlier rows in the current reply.
A refusal consumes one message and preserves the remaining stream.
-/

namespace Jlreq.Wire

/-- The measurement step supplies one break problem and its original cluster boundaries. -/
abbrev WorkMeasurement := JsonDatum → BreakProblem × WorkInput

/-- Prepare a special paragraph only when both searches fit the shared budget. -/
def meteredBreaks (reader : SavedReader) (limit : Nat) (measure : WorkMeasurement) : LinePreparation :=
  fun input =>
    let (problem,work) := measure input
    match chargedLines reader limit problem work with
    | none => .error .exhausted
    | some _ => .ok problem

/-- A three-cluster example requires two passes to avoid a short final line. -/
def smallMeasurement : WorkMeasurement := fun _ => (widowChoice,exampleMeter)

/-- The limit includes the last unit of the retry. -/
theorem metered_breaks (reader : SavedReader) (limit : Nat) (measure : WorkMeasurement)
    (input : JsonDatum) (problem : BreakProblem) (work : WorkInput)
    (bound : limit ≤ 2^64 - 1) (measured : measure input = (problem,work)) :
    meteredBreaks reader limit measure input =
      if requiredWork problem work ≤ limit then .ok problem else .error .exhausted := by
  simp only [meteredBreaks,measured,charged_lines reader _ _ _ bound]
  obtain ⟨pair,done⟩ := Option.isSome_iff_exists.mp (line_passes .spec problem).2
  rw [done]
  by_cases fits : requiredWork problem work ≤ limit <;> simp [fits]

/-- A charge equal to the budget allows placement. -/
private theorem metered_breaks_witness :
    meteredBreaks .racket 44 smallMeasurement markedParagraph.text =
      if requiredWork widowChoice exampleMeter ≤ 44 then .ok widowChoice else .error .exhausted :=
  metered_breaks .racket _ _ _ _ _ (by decide) rfl

/-- Each implementation may compute a different representation before passing the measured problem to the search. -/
theorem metered_input (reader : SavedReader) (limit : Nat) (first second : WorkMeasurement)
    (input : JsonDatum) (bound : limit ≤ 2^64 - 1) (agree : first input = second input) :
    meteredBreaks reader limit first input = meteredBreaks .spec limit second input := by
  obtain ⟨problem,work,prepared⟩ : ∃ problem work, second input = (problem,work) :=
    ⟨(second input).1,(second input).2,rfl⟩
  rw [metered_breaks reader _ _ _ _ _ bound (agree.trans prepared),
    metered_breaks .spec _ _ _ _ _ bound prepared]

/-- The OCaml check and the reference fail on the second pass. -/
private theorem metered_input_witness :
    meteredBreaks .ocaml 43 smallMeasurement markedParagraph.text =
      meteredBreaks .spec 43 smallMeasurement markedParagraph.text :=
  metered_input _ _ _ _ _ (by decide) rfl

/-- Retain the existing placement call and its warning for every successful search. -/
def meteredParagraph (reader : SavedReader) (limit : Nat) (measure : WorkMeasurement)
    (place : LinePlacement) : ParagraphEngine :=
  searchedParagraph reader (meteredBreaks reader limit measure) place

/-- The preparation and placement stages use one selected path.
When the search reports exhaustion, the result does not depend on placement. -/
theorem metered_paragraph (reader : SavedReader) (limit : Nat) (measure : WorkMeasurement)
    (place : LinePlacement) (input : JsonDatum) (problem : BreakProblem) (meter : WorkInput)
    (bound : limit ≤ 2^64 - 1) (measured : measure input = (problem,meter)) :
    meteredParagraph reader limit measure place input =
      match chargedLines reader limit problem meter with
      | none => Except.error .exhausted
      | some (path,warning) => (place input path warning).mapError ParagraphIssue.fatal := by
  simp only [meteredParagraph,searchedParagraph,metered_breaks reader _ _ _ _ _ bound measured,
    charged_lines reader _ _ _ bound,bind,Except.bind]
  obtain ⟨⟨path,warning⟩,done⟩ := Option.isSome_iff_exists.mp (line_passes .spec problem).2
  by_cases fits : requiredWork problem meter ≤ limit <;>
    simp [fits,(line_passes reader problem).1,done]

/-- A successful second pass changes the break and omits the warning. -/
private theorem metered_paragraph_witness :
    meteredParagraph .rust 44 smallMeasurement examplePlacement markedParagraph.text =
      match chargedLines .rust 44 widowChoice exampleMeter with
      | none => Except.error .exhausted
      | some (path,warning) => (examplePlacement markedParagraph.text path warning).mapError ParagraphIssue.fatal :=
  metered_paragraph .rust 44 smallMeasurement examplePlacement markedParagraph.text widowChoice exampleMeter
    (by decide) rfl

/-- Only a strict excess produces the resource refusal.
A fatal placement error cannot satisfy the conclusion. -/
theorem metered_exhaustion (reader : SavedReader) (limit : Nat) (measure : WorkMeasurement)
    (place : LinePlacement) (input : JsonDatum) (problem : BreakProblem) (work : WorkInput)
    (bound : limit ≤ 2^64 - 1) (measured : measure input = (problem,work)) :
    meteredParagraph reader limit measure place input = .error .exhausted ↔
      limit < requiredWork problem work := by
  rw [metered_paragraph reader _ _ _ _ _ _ bound measured,charged_lines reader _ _ _ bound]
  obtain ⟨⟨path,warning⟩,done⟩ := Option.isSome_iff_exists.mp (line_passes .spec problem).2
  by_cases fits : requiredWork problem work ≤ limit
  · cases called : place input path warning <;> simp [fits,done,called,Except.mapError,Nat.not_lt.mpr fits]
  · simp [fits,Nat.lt_of_not_ge fits]

/-- Returning the first path after an unaffordable retry would violate the equivalence. -/
private theorem metered_exhaustion_witness :
    meteredParagraph .haskell 43 smallMeasurement examplePlacement markedParagraph.text = .error .exhausted ↔
      43 < requiredWork widowChoice exampleMeter :=
  metered_exhaustion _ _ _ _ _ _ _ (by decide) rfl

/-- The measured budget tests use three-byte clusters and omit two optional offsets. -/
def boundaryMeasurement (count formulas left right : Nat) : BreakProblem × WorkInput :=
  let available := fun k => k % 3 == 0 && k != left && k != right
  let problem : BreakProblem := ⟨3 * count,(fun _ => false),available,(fun _ _ _ => (0,0)),
    (fun a b => (b - a) / 3),none⟩
  (problem,⟨formulas,available,(fun k => k % 3 == 0),(fun _ => false)⟩)

/-- Supply the first path's retry decision separately from the price of its edges. -/
def boundaryCharge (count formulas left right : Nat) (retry : Bool) : Nat :=
  let (problem,work) := boundaryMeasurement count formulas left right
  bothPasses retry (countedWork formulas (workVisits problem work))

/-- The measured cases straddle the one-pass budget by one unit.
The retry doubles the excess in the second pair. -/
theorem boundary_charge :
    boundaryCharge 69 3487 45 96 false = searchLimit ∧
    boundaryCharge 69 3487 57 69 false = searchLimit + 1 ∧
    boundaryCharge 55 2775 51 63 true = searchLimit ∧
    boundaryCharge 55 2775 45 78 true = searchLimit + 2 := by
  decide +kernel

/-- Exercise all four measured boundaries together. -/
private theorem boundary_charge_witness :
    boundaryCharge 69 3487 45 96 false = searchLimit ∧
    boundaryCharge 69 3487 57 69 false = searchLimit + 1 ∧
    boundaryCharge 55 2775 51 63 true = searchLimit ∧
    boundaryCharge 55 2775 45 78 true = searchLimit + 2 :=
  boundary_charge

/-- The 69-cluster input from the conformance test has a three-byte formula at its head.
The omitted optional breaks have offsets 57 and 69. -/
def excessText : JsonDatum :=
  let cluster := fun k : Nat => JsonDatum.object [
    ("range".toList,rangeReply (3 * k,3 * (k + 1))),("advance".toList,.number 8)]
  let gap := fun k : Nat => JsonDatum.object [
    ("offset".toList,.number (3 * k)),("kind".toList,.text "allowed".toList)]
  let formula := JsonDatum.object [("kind".toList,.text "formula".toList),("range".toList,rangeReply (0,3))]
  .object [("source".toList,.text (List.replicate 69 '日')),
    ("size".toList,.object [("inline".toList,.number 8),("block".toList,.number 8)]),
    ("frame".toList,.text "full-em".toList),("writing_mode".toList,.text "horizontal-tb".toList),
    ("line_extent".toList,.number 32),("alignment".toList,.text "justify".toList),
    ("clusters".toList,.array ((List.range 69).map cluster)),
    ("breaks".toList,.array (((List.range 69).filter fun k => k != 0 && k != 19 && k != 23).map gap)),
    ("constructs".toList,.array (List.replicate 3487 formula))]

/-- Coverage reaches the byte after the last ideograph and the count checks pass. -/
theorem excess_text :
    transitionEnd excessText = 207 ∧ completeClusters excessText = true ∧
    (inputSpans excessText).length = 69 ∧ (constructItems excessText).length = 3487 ∧
    (statedOffsets excessText).length = 66 ∧ paragraphFailure .spec excessText none = none := by
  decide +kernel

/-- The exact positions and counts come from one paragraph. -/
private theorem excess_text_witness :
    transitionEnd excessText = 207 ∧ completeClusters excessText = true ∧
    (inputSpans excessText).length = 69 ∧ (constructItems excessText).length = 3487 ∧
    (statedOffsets excessText).length = 66 ∧ paragraphFailure .spec excessText none = none :=
  excess_text

/-- Count original clusters and parent-line tabs even when the search groups several clusters into one item. -/
def measuredWork (reader : SavedReader) (value : JsonDatum) (starts : Nat → Bool) : WorkInput :=
  let count := match reader with
    | .ocaml => (constructItems value).toArray.size
    | _ => (constructItems value).length
  let positions := inputSpans value
  let signs := (positions.filter (inputTab reader value)).map Prod.snd
  ⟨count,starts,(fun p => (positions.map Prod.snd).contains p),signs.contains⟩

/-- The order and membership of parent-line tabs follow from the checked measurements and construct ranges. -/
theorem measured_work (reader : SavedReader) (keys : List (Nat × Nat)) (value : JsonDatum)
    (starts : Nat → Bool) (ok : measuredSlices value = true) (checked : constructIssue .spec keys value = none) :
    measuredWork reader value starts = measuredWork .spec value starts := by
  have same : (inputSpans value).filter (inputTab reader value) =
      (inputSpans value).filter (inputTab .spec value) := by
    apply List.filter_congr
    intro span member
    exact input_tab reader keys value span ok checked member
  simp only [measuredWork,same]
  cases reader <;> simp

/-- A single measured note has no tab outside a lane. -/
private theorem measured_work_witness :
    measuredWork .ocaml noteExampleText (fun _ => false) = measuredWork .spec noteExampleText (fun _ => false) :=
  measured_work .ocaml [] _ _ (by decide +kernel) (by decide +kernel)

/-- Each stated break in the repeated-ideograph example is permitted.
The price has no bearing on its one-pass budget. -/
def excessMeasurement : WorkMeasurement := fun value =>
  let allowed := (statedOffsets value).contains
  let problem : BreakProblem := ⟨transitionEnd value,(mandatoryPoints value).contains,allowed,
    (fun _ _ _ => (0,0)),(fun a b => (b - a) / 3),none⟩
  (problem,measuredWork .spec value allowed)

/-- The search reads the input's 69 spans and 3,487 constructs.
The resulting charge exceeds the default limit by one. -/
theorem excess_measurement (reader : SavedReader) (place : LinePlacement) :
    meteredParagraph reader searchLimit excessMeasurement place excessText = .error .exhausted := by
  apply (metered_exhaustion reader _ _ _ _ (excessMeasurement excessText).1
    (excessMeasurement excessText).2 (by decide) rfl).2
  have cost : requiredWork (excessMeasurement excessText).1 (excessMeasurement excessText).2 =
      searchLimit + 1 := by decide +kernel
  omega

/-- The implementation never calls placement for the rejected search. -/
private theorem excess_measurement_witness :
    meteredParagraph .ocaml searchLimit excessMeasurement examplePlacement excessText = .error .exhausted :=
  excess_measurement _ _

/-- A search refusal covers the full source of the current paragraph. -/
def searchFailure (input : JsonDatum) : ParagraphFailure := (transitionCode,0,transitionEnd input)

/-- A complete input lets each reader recover the same endpoint from its own representation. -/
theorem search_failure (reader : SavedReader) (value : JsonDatum) (valid : completeClusters value = true) :
    (transitionCode,0,sourceEnd reader value) = searchFailure value := by
  rw [source_end reader value valid]
  rfl

/-- The final span ends after all 207 bytes. -/
private theorem search_failure_witness :
    (transitionCode,0,sourceEnd .haskell excessText) = searchFailure excessText :=
  search_failure _ _ excess_text.2.1

/-- Input count guards take priority over search refusals.
A reached search refusal produces the canonical standalone record. -/
theorem standalone_exhaustion (reader : SavedReader) (engine : ParagraphEngine) (id : String) (value : JsonDatum)
    (clear : paragraphFailure reader value none = none) (stop : engine value = .error .exhausted) :
    limitedParagraph reader engine id value = .inr (paragraphResponse .spec id (searchFailure value)) := by
  simp only [limitedParagraph,clear,standaloneAnswer,stop]
  exact congrArg Sum.inr (limit_record reader id id (searchFailure value)).1

/-- A concrete excess paragraph has passed the two earlier count limits. -/
private theorem excess_clear (reader : SavedReader) : paragraphFailure reader excessText none = none := by
  simp only [paragraphFailure,input_limit reader,source_end reader _ excess_text.2.1]
  exact excess_text.2.2.2.2.2

/-- The paragraph protocol has no block identifier. -/
private theorem standalone_exhaustion_witness :
    limitedParagraph .rust (meteredParagraph .rust searchLimit excessMeasurement examplePlacement) "p" excessText =
      .inr (paragraphResponse .spec "p" (searchFailure excessText)) :=
  standalone_exhaustion _ _ _ _ (excess_clear _) (excess_measurement _ _)

/-- A reached paragraph follows successful count checks and complete layout results. -/
def readyRows (reader : SavedReader) (engine : ParagraphEngine) (jobs : List ContinuousJob) : Prop :=
  ∀ job ∈ jobs, paragraphFailure reader job.1.text job.2 = none ∧ ∃ output, engine job.1.text = .ok output

/-- Deliver complete continuous rows or the first refusal, with the request identifier outside the body. -/
def measuredResponse (reader : SavedReader) (engine : ParagraphEngine) (id : String) (geometry : Option GridSize)
    (jobs : List ContinuousJob) : String ⊕ String :=
  limitedOutput reader id geometry (limitedRows reader (composeRows reader engine) ([],[]) jobs)

/-- Every earlier paragraph is discarded on the first exhausted search.
The suffix may contain other refusals or terminal errors. -/
theorem continuous_exhaustion (reader : SavedReader) (engine : ParagraphEngine)
    (id : String) (geometry : Option GridSize) (jobs : List ContinuousJob) (block : PreparedBlock)
    (rest : List ContinuousJob) (reached : readyRows reader engine jobs)
    (covered : completeClusters block.text = true) (clear : paragraphFailure reader block.text none = none)
    (stop : engine block.text = .error .exhausted) :
    measuredResponse reader engine id geometry (jobs ++ (block,none) :: rest) =
      .inr (documentFailure .spec id block.id (searchFailure block.text)) := by
  have drop (prior : ParagraphRows) :
      limitedRows reader (composeRows reader engine) prior (jobs ++ (block,none) :: rest) =
        .ok (.inl (block.id,searchFailure block.text)) := by
    induction jobs generalizing prior with
    | nil =>
      simp only [List.nil_append,limitedRows,clear,composeRows,stop,search_failure reader _ covered]
    | cons job jobs ih =>
      obtain ⟨ready,result,done⟩ := reached job List.mem_cons_self
      obtain ⟨earlier,offset⟩ := job
      simp only at ready done
      simp only [List.cons_append,limitedRows,ready,composeRows,done]
      exact ih (fun item used => reached item (List.mem_cons_of_mem _ used)) _
  rw [measuredResponse,drop,limitedOutput]
  exact congrArg Sum.inr (limit_record reader id block.id _).2

/-- The current block and its enclosing request have different identifiers. -/
def excessBlock : PreparedBlock := ⟨"over",.body,excessText⟩

/-- The first paragraph succeeds and the third would fail on a blocked break. -/
private theorem continuous_exhaustion_witness :
    measuredResponse .racket (meteredParagraph .racket searchLimit excessMeasurement examplePlacement) "flow" none
      ([(notedBody,none)] ++ [(excessBlock,none),(markedParagraph,some 3)]) =
      .inr (documentFailure .spec "flow" excessBlock.id (searchFailure excessBlock.text)) := by
  refine continuous_exhaustion .racket (meteredParagraph .racket searchLimit excessMeasurement examplePlacement)
    "flow" none [(notedBody,none)] excessBlock [(markedParagraph,some 3)] ?_
    excess_text.2.1 (excess_clear .racket) (excess_measurement .racket examplePlacement)
  intro job member
  obtain rfl := List.mem_singleton.mp member
  exact ⟨rfl,⟨_,rfl⟩⟩

/-- A note has its own budget and its own source range regardless of the paragraph containing its mark. -/
theorem note_exhaustion (reader : SavedReader) (engine : ParagraphEngine) (prior : List ComposedNote)
    (jobs : List NoteJob) (note : PreparedNote) (rest : List NoteJob) (reached : notePrefix reader engine jobs)
    (covered : completeClusters note.block.text = true) (clear : paragraphFailure reader note.block.text none = none)
    (stop : engine note.block.text = .error .exhausted) :
    registerNotes reader engine prior (jobs ++ (note,none) :: rest) =
      .ok (.inl (note.block.id,searchFailure note.block.text)) := by
  induction jobs generalizing prior with
  | nil =>
    simp only [List.nil_append,registerNotes,clear,stop,search_failure reader _ covered]
  | cons job jobs ih =>
    obtain ⟨ready,result,done⟩ := reached job List.mem_cons_self
    simp only [List.cons_append,registerNotes,ready,done,(note_row_count reader result).1,
      Bool.false_eq_true,↓reduceIte]
    exact ih _ (fun item used => reached item (List.mem_cons_of_mem _ used))

/-- The mark and its note have different identifiers. -/
def excessNote : PreparedNote := { placedSide with block := excessBlock }

/-- A previous note succeeds before a second note exceeds its budget. -/
private theorem note_exhaustion_witness :
    registerNotes .haskell (meteredParagraph .haskell searchLimit excessMeasurement examplePlacement) []
      ([(placedSide,none)] ++ [(excessNote,none)]) =
        .ok (.inl (excessNote.block.id,searchFailure excessNote.block.text)) := by
  refine note_exhaustion .haskell (meteredParagraph .haskell searchLimit excessMeasurement examplePlacement)
    [] [(placedSide,none)] excessNote [] ?_ excess_text.2.1 (excess_clear .haskell)
    (excess_measurement .haskell examplePlacement)
  intro job member
  obtain rfl := List.mem_singleton.mp member
  exact ⟨rfl,⟨_,rfl⟩⟩

/-- Message processing keeps the output prefix separate from the partial input line. -/
def keepReplies (past : List (List UInt8)) (s : Reader) : Reader :=
  { s with replies := s.replies ++ past }

/-- The handler sees the line number and input bytes, independently of the earlier replies. -/
private theorem dispatch_keep (answer : Handler) (past : List (List UInt8)) (s : Reader) :
    dispatch answer (keepReplies past s) = keepReplies past (dispatch answer s) := by
  cases decoded : decode ⟨s.bytes.reverse.toArray⟩ with
  | none => simp [dispatch,keepReplies,decoded,stop]
  | some chars =>
    by_cases skipped : blank s.bytes.reverse = true
    · simp [dispatch,keepReplies,decoded,skipped]
    by_cases full : s.messages = 0
    · simp [dispatch,keepReplies,decoded,skipped,full,stop]
    cases h : answer s.number chars <;> simp [dispatch,keepReplies,decoded,skipped,full,h]

/-- Charges, protocol failures and incomplete input bytes do not inspect the response history. -/
private theorem step_keep (answer : Handler) (past : List (List UInt8)) (state : Reader) (b : UInt8) :
    byteStep answer (keepReplies past state) b = keepReplies past (byteStep answer state b) := by
  by_cases failed : state.error.isSome = true
  · simp only [byteStep,keepReplies,failed,ite_true]
  by_cases full : state.stream = 0
  · simp [byteStep,keepReplies,failed,full,stop]
  by_cases endLine : b = 10
  · simp only [byteStep,keepReplies,failed,full,endLine,ite_true,ite_false]
    exact dispatch_keep answer past { state with stream := state.stream - 1 }
  by_cases oversize : state.bytes.length = 1048576 <;>
    simp [byteStep,keepReplies,failed,full,endLine,oversize,stop]

/-- Feeding an arbitrary suffix preserves earlier output without charging any of it to the input. -/
theorem feed_keep (answer : Handler) (past : List (List UInt8)) (s : Reader) (bytes : List UInt8) :
    feed answer (keepReplies past s) bytes = keepReplies past (feed answer s bytes) := by
  induction bytes generalizing s with
  | nil => rfl
  | cons b bs ih =>
    simp only [feed,List.foldl_cons,step_keep]
    exact ih _

/-- One complete answer and a partial next input line. -/
private theorem feed_keep_witness :
    feed (send (fun _ _ => .inr transitionCode)) (keepReplies [[10]] ⟨5,2,1,[49],[],none⟩) [10,123] =
      keepReplies [[10]] (feed (send (fun _ _ => .inr transitionCode)) ⟨5,2,1,[49],[],none⟩ [10,123]) :=
  feed_keep _ _ _ _

/-- Retain every earlier response in order and preserve the exact suffix diagnostic and exit code. -/
def withOutput (past : List (List UInt8)) (result : Transcript) : Transcript :=
  (past ++ result.1,result.2)

/-- The last line can fail even when no further line feed arrives. -/
theorem close_keep (answer : Handler) (past : List (List UInt8)) (s : Reader) :
    close answer (keepReplies past s) = withOutput past.reverse (close answer s) := by
  let last := if s.error.isSome || s.bytes.isEmpty then s else dispatch answer s
  have finalState : (if (keepReplies past s).error.isSome || (keepReplies past s).bytes.isEmpty then
      keepReplies past s else dispatch answer (keepReplies past s)) = keepReplies past last := by
    rw [dispatch_keep]
    by_cases pending : (s.error.isSome || s.bytes.isEmpty) = true <;>
      simp only [last,keepReplies,pending,Bool.false_eq_true,ite_true,ite_false]
  unfold close
  rw [finalState]
  change (match (keepReplies past last).error with
      | none => ((keepReplies past last).replies.reverse,[],0)
      | some failure => ((keepReplies past last).replies.reverse,failure,2)) =
    withOutput past.reverse (match last.error with
      | none => (last.replies.reverse,[],0)
      | some failure => (last.replies.reverse,failure,2))
  cases h : last.error <;> simp [keepReplies,withOutput,h]

/-- A trailing invalid byte leaves the earlier response intact. -/
private theorem close_keep_witness :
    close (send (fun _ _ => .inr transitionCode)) (keepReplies [[10]] ⟨4,1,2,[255],[],none⟩) =
      withOutput [[10]] (close (send (fun _ _ => .inr transitionCode)) ⟨4,1,2,[255],[],none⟩) :=
  close_keep _ [[10]] _

/-- A framed response consumes the current line feed and exactly one message slot. -/
def afterOutput (s : Reader) : Reader :=
  ⟨s.stream - 1,s.messages - 1,s.number + 1,[],[],none⟩

/-- An empty input buffer follows a successfully answered nonblank line. -/
def canReply (s : Reader) (chars : List Char) : Prop :=
  s.error = none ∧ s.stream ≠ 0 ∧ s.messages ≠ 0 ∧ blank s.bytes.reverse = false ∧
    decode ⟨s.bytes.reverse.toArray⟩ = some chars

/-- Complete the reader on any partition of the remaining bytes. -/
def finishInput (answer : Content) (s : Reader) (chunks : List (List UInt8)) : Transcript :=
  close (send answer) (chunks.foldl (feed (send answer)) s)

/-- Preserve all earlier records and append one compact response with a line feed. -/
def deliveredOutput (s : Reader) (output : String) : List (List UInt8) :=
  s.replies.reverse ++ [output.toUTF8.data.toList ++ [10]]

/-- A refusal has the same stream effect as a layout.
Even a later decoding failure leaves every earlier response in place. -/
theorem continued_reply (answer : Content) (s : Reader) (chars : List Char) (output : String)
    (chunks : List (List UInt8)) (openLine : canReply s chars)
    (served : answer s.number chars = .inr output) :
    finishInput answer s ([10] :: chunks) =
      withOutput (deliveredOutput s output) (finishInput answer (afterOutput s) chunks) := by
  obtain ⟨clear,room,slots,content,valid⟩ := openLine
  have step : byteStep (send answer) s 10 =
      keepReplies (deliveredOutput s output).reverse (afterOutput s) := by
    simp [byteStep,clear,room,dispatch,valid,content,slots,send,served,afterOutput,keepReplies,deliveredOutput]
  simp only [finishInput,List.foldl_cons]
  change close (send answer) (chunks.foldl (feed (send answer)) (byteStep (send answer) s 10)) = _
  rw [step,read_chunks,feed_keep,close_keep,List.reverse_reverse,read_chunks]

/-- A second line fails UTF-8 decoding after a complete reply on line two. -/
private theorem continued_reply_witness :
    finishInput (fun _ _ => .inr transitionCode) ⟨3,2,2,[49],[[48,10]],none⟩ [[10],[255],[]] =
      withOutput (deliveredOutput ⟨3,2,2,[49],[[48,10]],none⟩ transitionCode)
        (finishInput (fun _ _ => .inr transitionCode) ⟨2,1,3,[],[],none⟩ [[255],[]]) :=
  continued_reply (fun _ _ => .inr transitionCode) _ ['1'] _ _ ⟨rfl,by decide,by decide,rfl,rfl⟩ rfl

/-- A successful page builder has no pending construct or tab failure. -/
private theorem page_checks (rows : ClassRows) (width : Char → Option Char) (value : JsonDatum)
    (good : pageBuild .spec rows width (fun _ => false) value = .ok none) :
    builderIssue .spec (appendixPairs rows) value = none := by
  unfold pageBuild at good
  cases checked : pagePreflight .spec (appendixPairs rows) value with
  | some issue => simp [checked] at good
  | none => exact checked

/-- Each actual preparation call has complete clusters, checked construct endpoints and no count refusal. -/
theorem registration_checks (rows : ClassRows) (width : Char → Option Char) (value : JsonDatum)
    (valid : registrationInput rows width value) :
    measuredSlices value = true ∧ constructIssue .spec (appendixPairs rows) value = none ∧
    inputLimit .spec value = none := by
  have all : completeClusters value = true ∧ builderIssue .spec (appendixPairs rows) value = none ∧
      inputLimit .spec value = none := by
    rcases valid with ⟨(alone | flow),count⟩ | ⟨note,⟨ready,count⟩,rfl⟩
    · obtain ⟨⟨source,_,fields⟩,builder⟩ := alone
      exact ⟨(paragraph_coverage false source value fields).2,builder.1,count⟩
    · obtain ⟨⟨frame,item,block,_,checked,rfl⟩,built⟩ := flow
      refine ⟨?_,page_checks _ _ _ built,count⟩
      simp only [readBlock,bind,Except.bind,pure,Except.pure] at checked
      split at checked <;> try contradiction
      split at checked <;> try contradiction
      rename_i fields
      split at checked <;> try contradiction
      cases checked
      exact (paragraph_coverage _ _ _ fields).2
    · exact ⟨ready.2.1,page_checks _ _ _ ready.2.2,count⟩
  refine ⟨all.1,?_,all.2.2⟩
  cases result : constructIssue .spec (appendixPairs rows) value with
  | none => rfl
  | some issue =>
    have good := all.2.1
    simp [builderIssue,breakIssue,result] at good

/-- A registered side note reaches measurement after the body. -/
private theorem reached_side : registrationInput [] (fun _ => none) preparedSide.block.text := by
  refine Or.inr ⟨preparedSide,⟨⟨⟨noteRequest,noteFrame,markedNote,rfl⟩,?_,?_⟩,rfl⟩,rfl⟩
  · decide +kernel
  · have check : pagePreflight .spec [] preparedSide.block.text = none := by decide +kernel
    have clear : callerOffset .spec [] (fun _ => none) (fun _ => false) preparedSide.block.text = none :=
      by decide +kernel
    simp only [pageBuild,show appendixPairs [] = [] from rfl,check,clear]

/-- The note supplies both the measured spans and the validated tab lanes. -/
private theorem registration_checks_witness :
    measuredSlices preparedSide.block.text = true ∧ constructIssue .spec (appendixPairs []) preparedSide.block.text = none ∧
    inputLimit .spec preparedSide.block.text = none :=
  registration_checks [] (fun _ => none) preparedSide.block.text reached_side

/-- A regular paragraph has neither a construct nor a line tab. -/
def regularInput (reader : SavedReader) (value : JsonDatum) : Bool :=
  (constructItems value).isEmpty && !((inputSpans value).any (inputTab reader value))

/-- The four readers choose the same algorithm after validating the original spans. -/
theorem regular_input (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char) (value : JsonDatum)
    (valid : registrationInput rows width value) :
    regularInput reader value = regularInput .spec value := by
  obtain ⟨ok,checked,_⟩ := registration_checks _ _ _ valid
  have test : (inputSpans value).any (inputTab reader value) =
      (inputSpans value).any (inputTab .spec value) := by
    apply Bool.eq_iff_iff.mpr
    simp only [List.any_eq_true]
    constructor
    · rintro ⟨item,mem,sign⟩
      exact ⟨item,mem,(input_tab reader _ _ item ok checked mem).symm.trans sign⟩
    · rintro ⟨item,mem,sign⟩
      exact ⟨item,mem,(input_tab reader _ _ item ok checked mem).trans sign⟩
  simp only [regularInput,test]

/-- The admitted side note uses the regular search. -/
private theorem regular_input_witness :
    regularInput .rust preparedSide.block.text = regularInput .spec preparedSide.block.text :=
  regular_input _ _ _ _ reached_side

/-- The edge prices and visible raw candidates come from the line rules.
The measurement pass obtains all remaining counts from the input. -/
abbrev SpecialPlan := JsonDatum → BreakProblem × (Nat → Bool)

/-- The plan names all raw starts, including forbidden ones. -/
def searchMeasurement (reader : SavedReader) (plan : SpecialPlan) : WorkMeasurement :=
  fun value => ((plan value).1,measuredWork reader value (plan value).2)

/-- Partition admitted paragraphs between the regular search and the unpruned search. -/
def registrationBreaks (reader : SavedReader) (regular : LinePreparation) (plan : SpecialPlan) : LinePreparation :=
  fun value =>
    if regularInput reader value then regular value
    else meteredBreaks reader searchLimit (searchMeasurement reader plan) value

/-- A plan for the repeated ideographs uses every submitted break. -/
def excessPlan : SpecialPlan :=
  fun value => ((excessMeasurement value).1,(statedOffsets value).contains)

/-- Only the selected algorithm must provide matching inputs.
The special case needs costs and starts but no assumption about its resource check. -/
theorem registration_breaks (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (regular plain : LinePreparation) (first second : SpecialPlan) (value : JsonDatum)
    (valid : registrationInput rows width value)
    (ordinary : regularInput .spec value = true → regular value = plain value)
    (special : regularInput .spec value = false → first value = second value) :
    registrationBreaks reader regular first value = registrationBreaks .spec plain second value := by
  simp only [registrationBreaks,regular_input reader rows width value valid]
  cases branch : regularInput .spec value with
  | true => exact ordinary branch
  | false =>
    obtain ⟨ok,shapes,_⟩ := registration_checks _ _ _ valid
    simp only [Bool.false_eq_true,ite_false]
    apply metered_input reader searchLimit _ _ _ (by decide)
    simp only [searchMeasurement,special branch,measured_work reader _ _ _ ok shapes]

/-- The note has no inline construct and no tab. -/
private theorem registration_breaks_witness :
    registrationBreaks .racket exampleBreaks excessPlan preparedSide.block.text =
      registrationBreaks .spec exampleBreaks excessPlan preparedSide.block.text :=
  registration_breaks .racket [] (fun _ => none) _ _ _ _ _ reached_side (fun _ => rfl) (fun _ => rfl)

/-- The measured formula paragraph reaches the limit check and produces the complete refusal. -/
theorem recorded_excess (reader : SavedReader) (regular : LinePreparation) (place : LinePlacement) (id : String) :
    limitedParagraph reader (searchedParagraph reader (registrationBreaks reader regular excessPlan) place)
      id excessText = .inr (paragraphResponse .spec id (transitionCode,0,207)) := by
  have special : regularInput reader excessText = false := by
    have attached : (constructItems excessText).isEmpty = false := by decide +kernel
    simp only [regularInput,attached,Bool.false_and]
  have works : measuredWork reader excessText (statedOffsets excessText).contains =
      measuredWork .spec excessText (statedOffsets excessText).contains := by
    have plain : ∀ r, ((inputSpans excessText).filter (inputTab r excessText)) = [] := by
      intro r
      cases r <;> decide +kernel
    simp only [measuredWork,plain]
    cases reader <;> simp
  have answer : searchedParagraph reader (registrationBreaks reader regular excessPlan) place excessText =
      .error .exhausted := by
    have assembled : searchMeasurement reader excessPlan excessText = excessMeasurement excessText := by
      simp only [searchMeasurement,excessPlan,works]
      rfl
    have prepared : registrationBreaks reader regular excessPlan excessText =
        meteredBreaks reader searchLimit excessMeasurement excessText := by
      simp only [registrationBreaks,special,Bool.false_eq_true,ite_false,meteredBreaks,assembled]
    rw [searchedParagraph,prepared]
    exact excess_measurement reader place
  have done := standalone_exhaustion reader _ id excessText (excess_clear reader) answer
  simpa only [searchFailure,excess_text.1] using done

/-- Even an arbitrary regular implementation cannot affect the refusal for a formula. -/
private theorem recorded_excess_witness :
    limitedParagraph .ocaml (searchedParagraph .ocaml (registrationBreaks .ocaml exampleBreaks excessPlan)
      examplePlacement) "p" excessText = .inr (paragraphResponse .spec "p" (transitionCode,0,207)) :=
  recorded_excess _ _ _ _

/-- On a reached paragraph the refusal consumes the current request.
Every later reply, diagnostic and status is determined by the untouched suffix and the remaining quotas. -/
theorem continued_exhaustion (reader : SavedReader) (answer : Content) (s : Reader)
    (chars : List Char) (id : String) (value : JsonDatum) (engine : ParagraphEngine)
    (chunks : List (List UInt8)) (openLine : canReply s chars)
    (routed : answer s.number chars = limitedParagraph reader engine id value)
    (clear : paragraphFailure reader value none = none) (stop : engine value = .error .exhausted) :
    finishInput answer s ([10] :: chunks) =
      withOutput (deliveredOutput s (paragraphResponse .spec id (searchFailure value)))
        (finishInput answer (afterOutput s) chunks) := by
  exact continued_reply _ _ _ _ _ openLine (routed.trans (standalone_exhaustion _ _ _ _ clear stop))

/-- A reached paragraph has a real excess and a later failure.
A compact input line stands for the already routed request in the stream test. -/
private theorem continued_exhaustion_witness :
    finishInput (fun _ _ => limitedParagraph .rust
      (meteredParagraph .rust searchLimit excessMeasurement examplePlacement) "p" excessText)
        ⟨3,2,2,[49],[[48,10]],none⟩ [[10],[255],[]] =
      withOutput (deliveredOutput ⟨3,2,2,[49],[[48,10]],none⟩
        (paragraphResponse .spec "p" (searchFailure excessText)))
        (finishInput (fun _ _ => limitedParagraph .rust
          (meteredParagraph .rust searchLimit excessMeasurement examplePlacement) "p" excessText)
          ⟨2,1,3,[],[],none⟩ [[255],[]]) :=
  continued_exhaustion .rust _ ⟨3,2,2,[49],[[48,10]],none⟩ ['1'] "p" excessText
    (meteredParagraph .rust searchLimit excessMeasurement examplePlacement) [[255],[]]
    ⟨rfl,by decide,by decide,rfl,rfl⟩ rfl (excess_clear _) (excess_measurement _ _)

/-- Run each independent reader with the special search and its original page history. -/
def budgetRun {Step : Type} (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (regular : LinePreparation) (plan : SpecialPlan) (place : LinePlacement)
    (search : HistorySearch Step) (render : PageRendering Step) : List (List UInt8) → Transcript :=
  historyRun reader rows width ideograph (registrationBreaks reader regular plan) place search render

/-- Count only the work of reached candidates and place only a selected path.
Regular preparation, the special candidates and prices, placement and the page stages remain explicit arguments. -/
theorem budget_calls {Step : Type} (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool)
    (regular plain : LinePreparation) (first second : SpecialPlan) (left right : LinePlacement)
    (ordinary : ∀ value, registrationInput rows width value → regularInput .spec value = true →
      regular value = plain value)
    (special : ∀ value, registrationInput rows width value → regularInput .spec value = false →
      first value = second value)
    (placed : ∀ value path warning, registrationInput rows width value →
      chosenLines (registrationBreaks .spec plain second) value path warning →
      left value path warning = right value path warning)
    (depths : placedHeights (searchedParagraph .spec (registrationBreaks .spec plain second) right) rows width)
    (before after : HistorySearch Step) (draw output : PageRendering Step)
    (chosen : ∀ job reports,
      eligiblePage rows width (searchedParagraph .spec (registrationBreaks .spec plain second) right) job reports →
      comparableHistories reader job (historySearch .spec before job) (historySearch .spec after job))
    (rendered : ∀ job reports groups id,
      eligiblePage rows width (searchedParagraph .spec (registrationBreaks .spec plain second) right) job reports →
      historySearch .spec after job = .inr groups → draw job groups reports id = output job groups reports id)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    budgetRun reader rows width ideograph regular first left before draw chunks =
      budgetRun .spec rows width (fun _ => false) plain second right after output parts := by
  apply history_calls reader rows checked width ideograph _ _ _ _ _ placed depths _ _ _ _ chosen rendered _ _ bytes
  exact fun value valid =>
    registration_breaks reader _ _ _ _ _ _ _ valid (ordinary value valid) (special value valid)

/-- The example placement respects the height bound for either possible warning. -/
private theorem budget_depth :
    placedHeights (searchedParagraph .spec (registrationBreaks .spec exampleBreaks excessPlan) examplePlacement)
      [] (fun _ => none) := by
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

/-- The original page history and a split byte stream exercise the reached calls. -/
private theorem budget_calls_witness :
    budgetRun .racket [] (fun _ => none) (fun _ => true) exampleBreaks excessPlan examplePlacement
      historyTrial pageExampleRendering [pageMessages.take 17,pageMessages.drop 17] =
    budgetRun .spec [] (fun _ => none) (fun _ => false) exampleBreaks excessPlan examplePlacement
      historyTrial pageExampleRendering [pageMessages] := by
  refine budget_calls .racket [] (by decide) (fun _ => none) (fun _ => true)
    exampleBreaks exampleBreaks excessPlan excessPlan examplePlacement examplePlacement
    (by intros; rfl) (by intros; rfl) (by intros; rfl) budget_depth historyTrial historyTrial
    pageExampleRendering pageExampleRendering ?_ (by intros; rfl) _ _ (by simp)
  intro job reports eligible
  apply Or.inr
  cases historySearch .spec historyTrial job
  · exact ⟨fun _ => Iff.rfl,fun _ => Iff.rfl⟩
  · exact rfl

/-- Registration stops before pagination and returns the note identifier in the document envelope. -/
theorem registered_exhaustion (reader : SavedReader) (engine : ParagraphEngine) (next : RegisteredContent)
    (size : GridSize) (columns : Fin 2147483648) (points : List (Option Nat)) (assets : Attachments)
    (line : Nat) (id : String) (body : JsonDatum) (frame : DocumentFrame) (blocks : List PreparedBlock)
    (jobs : List NoteJob) (note : PreparedNote) (rest : List NoteJob)
    (submitted : noteJobs points blocks assets = jobs ++ (note,none) :: rest)
    (reached : notePrefix reader engine jobs) (covered : completeClusters note.block.text = true)
    (clear : paragraphFailure reader note.block.text none = none)
    (stop : engine note.block.text = .error .exhausted) :
    registrationAnswer reader engine next (.paginated size columns) points assets
      (blockStyles .spec (.document body frame blocks)) line id (.document body frame blocks) =
        .inr (documentFailure .spec id note.block.id (searchFailure note.block.text)) := by
  simp only [registrationAnswer,submitted,note_exhaustion reader engine [] _ _ _ reached covered clear stop]
  exact congrArg Sum.inr (limit_record reader id note.block.id _).2

/-- The mark is in the body and the over-budget note comes after the first note. -/
private theorem registered_exhaustion_witness :
    registrationAnswer .haskell (meteredParagraph .haskell searchLimit excessMeasurement examplePlacement)
      reportMarker (.paginated (30,60,30) ⟨2,by decide⟩) [none,none,none] ⟨[placedSide,excessNote],[],[]⟩
      (blockStyles .spec (.document notedDocument notedFrame [notedBody])) 1 "d"
      (.document notedDocument notedFrame [notedBody]) =
        .inr (documentFailure .spec "d" excessNote.block.id (searchFailure excessNote.block.text)) := by
  refine registered_exhaustion .haskell (meteredParagraph .haskell searchLimit excessMeasurement examplePlacement)
    reportMarker (30,60,30) ⟨2,by decide⟩ [none,none,none] ⟨[placedSide,excessNote],[],[]⟩
    1 "d" notedDocument notedFrame [notedBody] [(placedSide,none)] excessNote [] rfl ?_
    excess_text.2.1 (excess_clear .haskell) (excess_measurement .haskell examplePlacement)
  intro job member
  obtain rfl := List.mem_singleton.mp member
  exact ⟨rfl,⟨_,rfl⟩⟩

/-- All six comparisons include the refusal channel and the effect of any stream partition.
The premises cover the remaining calls on their actual domains. -/
theorem budget_pairs {Step : Type} (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool)
    (regular : SavedReader → LinePreparation) (plan : SavedReader → SpecialPlan)
    (place : SavedReader → LinePlacement)
    (ordinary : ∀ reader value, registrationInput rows width value → regularInput .spec value = true →
      regular reader value = regular .spec value)
    (special : ∀ reader value, registrationInput rows width value → regularInput .spec value = false →
      plan reader value = plan .spec value)
    (placed : ∀ reader value path warning, registrationInput rows width value →
      chosenLines (registrationBreaks .spec (regular .spec) (plan .spec)) value path warning →
      place reader value path warning = place .spec value path warning)
    (depths : placedHeights (searchedParagraph .spec
      (registrationBreaks .spec (regular .spec) (plan .spec)) (place .spec)) rows width)
    (search : SavedReader → HistorySearch Step) (render : SavedReader → PageRendering Step)
    (chosen : ∀ reader job reports, eligiblePage rows width
      (searchedParagraph .spec (registrationBreaks .spec (regular .spec) (plan .spec)) (place .spec)) job reports →
      comparableHistories reader job (historySearch .spec (search reader) job) (historySearch .spec (search .spec) job))
    (rendered : ∀ reader job reports groups id, eligiblePage rows width
      (searchedParagraph .spec (registrationBreaks .spec (regular .spec) (plan .spec)) (place .spec)) job reports →
      historySearch .spec (search .spec) job = .inr groups → render reader job groups reports id = render .spec job groups reports id)
    (r h o k : List (List UInt8)) (hsBytes : r.flatten = h.flatten)
    (mlBytes : r.flatten = o.flatten) (rkBytes : r.flatten = k.flatten) :
    sixTranscripts
      (budgetRun .rust rows width ideograph (regular .rust) (plan .rust) (place .rust) (search .rust) (render .rust) r)
      (budgetRun .haskell rows width ideograph (regular .haskell) (plan .haskell) (place .haskell) (search .haskell) (render .haskell) h)
      (budgetRun .ocaml rows width ideograph (regular .ocaml) (plan .ocaml) (place .ocaml) (search .ocaml) (render .ocaml) o)
      (budgetRun .racket rows width ideograph (regular .racket) (plan .racket) (place .racket) (search .racket) (render .racket) k) := by
  have all (reader : SavedReader) (parts : List (List UInt8)) (eq : parts.flatten = r.flatten) :=
    budget_calls reader rows checked width ideograph _ _ _ _ _ _
      (ordinary reader) (special reader) (placed reader) depths _ _ _ _ (chosen reader) (rendered reader) _ _ eq
  rw [all .rust r rfl,all .haskell h hsBytes.symm,all .ocaml o mlBytes.symm,all .racket k rkBytes.symm]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- Two chunks can meet inside a field and may include an empty chunk. -/
private theorem budget_pairs_witness :
    sixTranscripts
      (budgetRun .rust [] (fun _ => none) (fun _ => false) exampleBreaks excessPlan examplePlacement
        historyTrial pageExampleRendering [pageMessages])
      (budgetRun .haskell [] (fun _ => none) (fun _ => false) exampleBreaks excessPlan examplePlacement
        historyTrial pageExampleRendering [pageMessages.take 17,pageMessages.drop 17])
      (budgetRun .ocaml [] (fun _ => none) (fun _ => false) exampleBreaks excessPlan examplePlacement
        historyTrial pageExampleRendering [pageMessages,[]])
      (budgetRun .racket [] (fun _ => none) (fun _ => false) exampleBreaks excessPlan examplePlacement
        historyTrial pageExampleRendering [[],pageMessages]) := by
  refine budget_pairs [] (by decide) (fun _ => none) (fun _ => false)
    (fun _ => exampleBreaks) (fun _ => excessPlan) (fun _ => examplePlacement)
    (by intros; rfl) (by intros; rfl) (by intros; rfl) budget_depth (fun _ => historyTrial) (fun _ => pageExampleRendering)
    ?_ (by intros; rfl) [pageMessages] [pageMessages.take 17,pageMessages.drop 17] [pageMessages,[]] [[],pageMessages]
    (by simp) (by simp) (by simp)
  intro reader job reports eligible
  apply Or.inr
  cases historySearch .spec historyTrial job
  · exact ⟨fun _ => Iff.rfl,fun _ => Iff.rfl⟩
  · exact rfl

end Jlreq.Wire
