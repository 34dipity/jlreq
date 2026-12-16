-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Wire

/-!
# Paragraph inputs in the conformance stream

Paragraphs inherit their direction and measure before any break or tab is checked.
-/

namespace Jlreq.Wire

/-- Signed offsets must fit the native reader before they can address an internal scalar. -/
def breakOffset (reader : SavedReader) (chars : List Char) : SavedCheck
  | .number n =>
    let size := (String.ofList chars).utf8ByteSize
    let atByte := n.toNat
    nativeBounds reader size 0 atByte && decide (0 < n ∧ atByte < size) && spanBoundary reader chars atByte
  | _ => false

/-- On a bounded source the strict interior condition implies every native offset bound. -/
theorem break_offset (reader : SavedReader) (chars : List Char) (item : JsonDatum)
    (bounded : (String.ofList chars).utf8ByteSize ≤ 4194304) :
    breakOffset reader chars item = breakOffset .spec chars item := by
  cases item <;> try rfl
  rename_i n
  simp only [breakOffset,span_boundary]
  by_cases inside : 0 < n ∧ n.toNat < (String.ofList chars).utf8ByteSize
  · rw [native_bounds reader _ _ _ bounded (by omega) (by omega)]
    rfl
  · simp [inside]

/-- A continuation byte is not available between an ASCII prefix and a supplementary scalar. -/
private theorem break_offset_witness :
    breakOffset .haskell ['a','𠮟'] (.number 2) = breakOffset .spec ['a','𠮟'] (.number 2) :=
  break_offset .haskell _ _ (by decide +kernel)

/-- Each explicit break has exactly one kind and one byte offset. -/
def breakFields (reader : SavedReader) (chars : List Char) (entry : JsonDatum) : Bool :=
  closedInput ["offset","kind"] entry &&
    savedChoice ["allowed","mandatory","discretionary"] (noteField "kind" entry) &&
    breakOffset reader chars (noteField "offset" entry)

/-- Duplicate positions are still individual valid entries until the paragraph builder sees them. -/
theorem break_fields (reader : SavedReader) (chars : List Char) (value : JsonDatum)
    (bounded : (String.ofList chars).utf8ByteSize ≤ 4194304) :
    breakFields reader chars value = breakFields .spec chars value := by
  unfold breakFields
  rw [break_offset reader chars _ bounded]

/-- The offset of the second character follows a three-byte scalar. -/
private def validBreak : JsonDatum :=
  .object [("offset".toList,.number 3),("kind".toList,.text "discretionary".toList)]

/-- A discretionary break counts as a stated break. -/
private theorem break_fields_witness :
    breakFields .racket ['月','a'] validBreak = breakFields .spec ['月','a'] validBreak :=
  break_fields .racket _ _ (by decide +kernel)

/-- Only a character stop has a required scalar.
An explicit null always fails. -/
def stopCharacter (reader : SavedReader) (alignment : Option String) (mark : Option JsonDatum) : Bool :=
  match reader with
  | .rust | .ocaml =>
    match alignment,mark with
    | some "character",some value => inputScalar reader value
    | some "character",none => false
    | _,some _ => false
    | _,none => true
  | .haskell | .racket | .spec =>
    if alignment == some "character" then mark.any (inputScalar reader) else mark.isNone

/-- Pattern selection and a presence check preserve the same set of permitted scalars. -/
theorem stop_character (reader : SavedReader) (alignment : Option String) (mark : Option JsonDatum) :
    stopCharacter reader alignment mark = stopCharacter .spec alignment mark := by
  have scalar : inputScalar reader = inputScalar .spec := by
    funext value
    rw [input_scalar,input_scalar]
  unfold stopCharacter
  rw [scalar]
  cases reader <;> try rfl
  all_goals cases mark <;> simp <;> split <;> simp_all

/-- A supplied mark cannot turn an absent alignment into a character stop. -/
private theorem stop_character_witness :
    stopCharacter .ocaml none (some (.text ['𠮟'])) = stopCharacter .spec none (some (.text ['𠮟'])) :=
  stop_character .ocaml _ _

/-- Stop positions must be positive and the field set is closed for every alignment. -/
def stopFields (reader : SavedReader) (item : JsonDatum) : Bool :=
  closedInput ["position","alignment","character"] item &&
    savedMeasure reader .dimension (noteField "position" item) &&
    savedChoice ["start","center","end","character"] (noteField "alignment" item) &&
    stopCharacter reader (ruleString (noteField "alignment" item)) (noteMember "character" item)

/-- Position narrowing and scalar count agree for every possible stop object. -/
theorem stop_fields (reader : SavedReader) (value : JsonDatum) :
    stopFields reader value = stopFields .spec value := by
  unfold stopFields
  have position : savedMeasure reader .dimension = savedMeasure .spec .dimension := by
    funext datum
    rw [Bool.eq_iff_iff,saved_units,saved_units]
  rw [position,stop_character reader]

/-- The largest positive position is checked against the line only during paragraph validation. -/
private def largeStop : JsonDatum :=
  .object [("position".toList,.number 2147483647),("alignment".toList,.text "character".toList),
           ("character".toList,.text ['𠮟'])]

/-- A character stop with a supplementary scalar reaches the layout checks. -/
private theorem stop_fields_witness :
    stopFields .ocaml largeStop = stopFields .spec largeStop :=
  stop_fields .ocaml _

/-- A scalar boundary, a continuation byte and an endpoint exercise all three break outcomes. -/
private theorem option_examples :
    breakFields .spec ['月','a'] validBreak = true ∧
    breakFields .spec ['a','月'] validBreak = false ∧
    breakFields .spec ['月'] validBreak = false ∧
    stopFields .ocaml largeStop = true ∧ stopCharacter .rust (some "start") (some .null) = false := by
  decide +kernel

/-- The indentation is nonnegative and strictly smaller than the positive measure. -/
def indentField (reader : SavedReader) (width : Nat) : SavedCheck
  | .number n =>
    match reader with
    | .racket => savedMeasure reader .coordinate (.number n) && decide (0 ≤ n ∧ n ≤ (width : Int) - 1)
    | _ => savedMeasure reader .extent (.number n) && decide (n < (width : Int))
  | _ => false

/-- Subtracting one in the inclusive bound admits exactly the same indentations. -/
theorem indent_field (reader : SavedReader) (width : Nat) (item : JsonDatum) :
    indentField reader width item = indentField .spec width item := by
  cases item <;> try rfl
  apply Bool.eq_iff_iff.mpr
  cases reader <;> simp [indentField,saved_units,measureMinimum] <;> omega

/-- The inclusive last admissible indentation is one unit below the line measure. -/
private theorem indent_field_witness :
    indentField .racket 8 (.number 7) = indentField .spec 8 (.number 7) :=
  indent_field .racket _ _

/-- A scalar style name and a settings object are the only candidates for profile validation. -/
def styleField (accepts : SavedCheck) : SavedCheck
  | value@(.text _) | value@(.object _) => accepts value
  | _ => false

/-- The first failing field supplies the diagnostic.
An invalid mode name has already passed the string check. -/
def optionMessage (value : JsonDatum) : Nat → String
  | 0 => "invalid breaks"
  | 1 => "invalid constructs"
  | 2 => "invalid tab_stops"
  | 3 => "invalid first_line_indent"
  | 4 => "invalid alignment"
  | 5 => "invalid widow_minimum_clusters"
  | 6 => if (ruleString (noteField "writing_mode" value)).isSome then "invalid writing_mode"
         else "writing_mode must be a string"
  | _ => "invalid style"

/-- Apply each decoder only when the field is present and keep all eight settings in order. -/
def optionChecks (reader : SavedReader) (document : Bool) (style : SavedCheck) (value : JsonDatum) : List Bool :=
  let chars := inputChars value
  [inputOverride (savedItems (breakFields reader chars)) value "breaks",
   inputOverride (constructArray reader document chars) value "constructs",
   inputOverride (savedItems (stopFields reader)) value "tab_stops",
   inputOverride (indentField reader (noteNumber "line_extent" value)) value "first_line_indent",
   inputOverride (savedChoice ["start","center","end","justify"]) value "alignment",
   inputOverride (constructCount reader) value "widow_minimum_clusters",
   inputOverride (savedChoice ["horizontal-tb","vertical-rl"]) value "writing_mode",
   inputOverride (styleField style) value "style"]

/-- Only the original source and its constructs require a budget for comparing the field decoders. -/
def optionDomain (value : JsonDatum) : Prop :=
  (String.ofList (inputChars value)).utf8ByteSize ≤ 4194304 ∧ wireDomain (noteField "constructs" value) = true

/-- Native conversions preserve every check, including those following a malformed entry. -/
theorem option_checks (reader : SavedReader) (document : Bool) (style : SavedCheck) (value : JsonDatum)
    (valid : optionDomain value) :
    optionChecks reader document style value = optionChecks .spec document style value := by
  have items : inputOverride (constructArray reader document (inputChars value)) value "constructs" =
      inputOverride (constructArray .spec document (inputChars value)) value "constructs" := by
    have domain := valid.2
    unfold noteField at domain
    unfold inputOverride
    cases h : noteMember "constructs" value with
    | none => rfl
    | some item =>
      rw [h] at domain
      exact construct_array reader document _ item valid.1 domain
  simp only [optionChecks,items,funext (fun x => break_fields reader _ x valid.1),funext (stop_fields reader),
    funext (indent_field reader (noteNumber "line_extent" value)),funext (construct_count reader)]

/-- A stop error must precede both a mode type error and an invalid style. -/
private def failedOptions : JsonDatum :=
  .object [("tab_stops".toList,.array [largeStop,.null]),("writing_mode".toList,.number 1),
           ("style".toList,.number 0)]

/-- This object has no source or construct list. -/
private theorem failed_option_domain : optionDomain failedOptions := by
  constructor
  · decide +kernel
  · change wireDomain .null = true
    simp [wireDomain,boundedDatum,uniqueKeys,integerValues]

/-- The stop memberships and mode failure both survive the translation. -/
private theorem option_checks_witness :
    optionChecks .rust false savedScalar failedOptions = optionChecks .spec false savedScalar failedOptions :=
  option_checks .rust _ _ _ failed_option_domain

/-- Return the original paragraph so a later step can recover all defaults and explicitly supplied values. -/
def optionResult (reader : SavedReader) (style : SavedCheck) (document : Bool) (value : JsonDatum) :
    Except String JsonDatum :=
  match earliest (optionChecks reader document style value) with
  | none => .ok value
  | some index => .error (optionMessage value index)

/-- All engines report the same first optional field or keep the whole paragraph. -/
theorem option_result (reader : SavedReader) (style : SavedCheck) (document : Bool) (value : JsonDatum)
    (valid : optionDomain value) :
    optionResult reader style document value = optionResult .spec style document value := by
  unfold optionResult
  rw [option_checks reader document style _ valid]

/-- The malformed stop even takes precedence over a style predicate that rejects all objects. -/
private theorem option_result_witness :
    optionResult .haskell (fun _ => false) true failedOptions =
      optionResult .spec (fun _ => false) true failedOptions :=
  option_result .haskell _ _ _ failed_option_domain

/-- The stop cannot be masked by an earlier valid item in the same array. -/
private theorem option_priority_example :
    optionResult .spec (fun _ => false) true failedOptions = .error "invalid tab_stops" := by rfl

/-- Projection from an original request carries both bounds. -/
private theorem option_domain (value : JsonDatum) (valid : wireDomain value = true) : optionDomain value :=
  ⟨input_budget _ valid,lookup_domain "constructs" _ valid⟩

/-- Inherited fields do not change either the original source or the construct array. -/
private theorem inherited_options (frame : DocumentFrame) (item : JsonDatum) (block : PreparedBlock)
    (valid : wireDomain item = true) (success : prepareBlock .spec frame item = .ok block) :
    optionDomain block.text := by
  have domain := option_domain _ (lookup_domain "text" item valid)
  unfold prepareBlock at success
  repeat' split at success
  all_goals try contradiction
  all_goals
    simp only [pure,Except.pure] at success
    cases success
    rename_i fields h _
    rw [h] at domain
    exact domain

/-- Check the entire paragraph in order, with a separate style predicate. -/
def paragraphFields (reader : SavedReader) (style : SavedCheck) (document : Bool) : TextCheck :=
  measuredCheck reader (optionResult reader style document)

/-- An invalid size takes precedence over every optional setting. -/
theorem paragraph_fields (reader : SavedReader) (style : SavedCheck) (document : Bool) (value : JsonDatum)
    (domain : optionDomain value) :
    paragraphFields reader style document value = paragraphFields .spec style document value := by
  unfold paragraphFields
  rw [measured_check reader _ value domain.1]
  simp only [measuredCheck,option_result reader style document value domain]

/-- An absent source fails before any of the optional fields. -/
private theorem paragraph_fields_witness :
    paragraphFields .haskell savedScalar false failedOptions = paragraphFields .spec savedScalar false failedOptions :=
  paragraph_fields .haskell _ _ _ failed_option_domain

/-- Lift the field check through all body paragraphs, including endnotes and later malformed blocks. -/
theorem paragraph_blocks (reader : SavedReader) (style : SavedCheck) (frame : DocumentFrame)
    (items : List JsonDatum) (good : ∀ item ∈ items, wireDomain item = true) :
    readBlocks .spec (paragraphFields reader style true) frame items =
      readBlocks .spec (paragraphFields .spec style true) frame items := by
  induction items with
  | nil => rfl
  | cons item tail ih =>
    have suffix := ih (fun entry member => good _ (List.mem_cons_of_mem _ member))
    simp only [readBlocks,readBlock,suffix]
    cases h : prepareBlock .spec frame item with
    | error => rfl
    | ok block =>
      have domain := inherited_options frame item block (good _ (by simp)) h
      simp only [bind,Except.bind,paragraph_fields reader style true block.text domain]

/-- A prepared body block reaches its measured fields. -/
private theorem paragraph_blocks_witness :
    readBlocks .spec (paragraphFields .ocaml savedScalar true) sampleFrame [bodyInput] =
      readBlocks .spec (paragraphFields .spec savedScalar true) sampleFrame [bodyInput] :=
  paragraph_blocks .ocaml _ _ _ (by
    intro item member
    simp at member
    subst item
    simp [bodyInput,wireDomain,boundedDatum,integerValues,uniqueKeys,keyCount] <;> decide +kernel)

/-- Pass only checked paragraphs to document attachments and paragraph layout. -/
def optionAnswer (reader : SavedReader) (style : SavedCheck) (next : BlockContent) : FrameContent :=
  blockAnswer reader (paragraphFields reader style true)
    (paragraphChecker (paragraphFields reader style false) next)

/-- The original line number survives the selected document or paragraph decoder. -/
def optionRun (reader : SavedReader) (style : SavedCheck) (next : BlockContent) : List (List UInt8) → Transcript :=
  frameRun reader (optionAnswer reader style next)

/-- All settings of every reached paragraph agree if the style check and remaining processing agree. -/
theorem option_run (reader : SavedReader) (style : SavedCheck) (next : BlockContent)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    optionRun reader style next chunks = optionRun .spec style next parts := by
  unfold optionRun optionAnswer frameRun
  apply recorded_domain reader _ _ _ chunks parts bytes
  intro line version name fields valid
  unfold frameAnswer
  by_cases doc : (version == documentProtocol) = true
  · rw [ite_eq_left doc,ite_eq_left doc,document_frame reader]
    cases h : readFrame .spec (.object fields) with
    | error => rfl
    | ok frame =>
      have domain := block_domain _ _ valid h
      have ok := fun item member => item_domain frame.blocks item domain member
      simp only [blockAnswer,input_blocks reader,paragraph_blocks reader _ frame frame.blocks ok]
      cases readBlocks .spec (paragraphFields .spec style true) frame frame.blocks <;> rfl
  · rw [ite_eq_right doc,ite_eq_right doc]
    simp only [blockAnswer,paragraphChecker,paragraph_fields reader _ _ _ (option_domain _ valid)]

/-- A nonempty record reaches the tab stop after successful measurements and empty earlier arrays. -/
private def badStop : List UInt8 :=
  "{\"protocol\":\"jlreq.conformance/1\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"id\":\"p\",\"request\":{\"source\":\"\",\"size\":{\"inline\":1,\"block\":1},\"frame\":\"full-em\",\"clusters\":[],\"line_extent\":8,\"tab_stops\":[{\"alignment\":\"character\",\"position\":1}],\"style\":null}}\n".toUTF8.data.toList

/-- Splitting off an empty final buffer preserves the settings diagnostic. -/
private theorem option_run_witness :
    optionRun .rust savedScalar blockMarker [badStop,[]] = optionRun .spec savedScalar blockMarker [badStop] :=
  option_run .rust _ _ _ _ (by simp)

/-- The message is not allowed to continue to the invalid style or the layout callback. -/
private theorem bad_stop_result :
    optionRun .spec savedScalar blockMarker [badStop] = ([],diagnostic "line 1: invalid tab_stops",2) := by
  decide +kernel

/-- Four independently partitioned streams have identical results given common style and placement semantics. -/
theorem option_pairs (style : SavedCheck) (next : BlockContent) (r h o k : List (List UInt8))
    (hsBytes : r.flatten = h.flatten) (mlBytes : r.flatten = o.flatten) (rkBytes : r.flatten = k.flatten) :
    sixTranscripts (optionRun .rust style next r) (optionRun .haskell style next h)
      (optionRun .ocaml style next o) (optionRun .racket style next k) := by
  rw [option_run .rust _ _ r r rfl,option_run .haskell _ _ h r hsBytes.symm,
    option_run .ocaml _ _ o r mlBytes.symm,option_run .racket _ _ k r rkBytes.symm]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- Four chunk schedules describe the same request. -/
private theorem option_pairs_witness :
    sixTranscripts (optionRun .rust savedScalar blockMarker [badStop])
      (optionRun .haskell savedScalar blockMarker [[],badStop])
      (optionRun .ocaml savedScalar blockMarker [badStop,[]])
      (optionRun .racket savedScalar blockMarker [[],badStop,[]]) :=
  option_pairs savedScalar blockMarker [badStop] [[],badStop] [badStop,[]] [[],badStop,[]]
    (by simp) (by simp) (by simp)

/-- A successful paragraph or complete block list produces a marker before the later document readers. -/
def optionProbe (style : SavedCheck) : FrameContent :=
  optionAnswer .spec style (fun _ name _ => .inr name)

/-- A failure at any block keeps its reason even if all the remaining code changes. -/
private theorem option_failure (style : SavedCheck) (next : BlockContent) (n : Nat) (id : String)
    (input : FramedRequest) (error : String) (failed : optionProbe style n id input = .inl error) :
    optionAnswer .spec style next n id input = .inl error := by
  cases input with
  | paragraph value =>
    simp only [optionProbe,optionAnswer,blockAnswer,paragraphChecker] at failed ⊢
    cases h : paragraphFields .spec style false value with
    | ok =>
      rw [h] at failed
      contradiction
    | error =>
      rw [h] at failed
      exact failed
  | document value frame =>
    simp only [optionProbe,optionAnswer,blockAnswer] at failed ⊢
    cases h : readBlocks .spec (paragraphFields .spec style true) frame frame.blocks with
    | ok =>
      rw [h] at failed
      contradiction
    | error =>
      rw [h] at failed
      exact failed

/-- A first record failing at any paragraph cannot reach attachment validation or layout. -/
theorem option_independence (reader : SavedReader) (style : SavedCheck) (next : BlockContent)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten)
    (early : (frameRun .spec (optionProbe style) parts).1 = []) :
    optionRun reader style next chunks = frameRun .spec (optionProbe style) parts := by
  rw [option_run reader _ _ _ _ bytes]
  exact frame_preserves _ _ (option_failure style next) parts early

/-- A continuation that always fails cannot replace the earlier tab diagnostic. -/
private theorem option_independence_witness :
    optionRun .racket savedScalar (fun _ name _ => .inl name) [[],badStop] =
      frameRun .spec (optionProbe savedScalar) [badStop] :=
  option_independence .racket _ _ _ _ (by simp) (by
    change (optionRun .spec savedScalar blockMarker [badStop]).1 = []
    rw [bad_stop_result])

/-- The six comparisons allow distinct continuations when all processing ends inside the checked prefix. -/
theorem option_error_pairs (style : SavedCheck) (next : SavedReader → BlockContent) (r h o k : List (List UInt8))
    (hsBytes : r.flatten = h.flatten) (mlBytes : r.flatten = o.flatten) (rkBytes : r.flatten = k.flatten)
    (early : (frameRun .spec (optionProbe style) r).1 = []) :
    sixTranscripts (optionRun .rust style (next .rust) r) (optionRun .haskell style (next .haskell) h)
      (optionRun .ocaml style (next .ocaml) o) (optionRun .racket style (next .racket) k) := by
  rw [option_independence .rust _ _ r r rfl early,option_independence .haskell _ _ h r hsBytes.symm early,
    option_independence .ocaml _ _ o r mlBytes.symm early,option_independence .racket _ _ k r rkBytes.symm early]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- The first malformed stop prevents every layout continuation from running. -/
private theorem option_error_pairs_witness :
    sixTranscripts (optionRun .rust savedScalar blockMarker [badStop])
      (optionRun .haskell savedScalar blockMarker [[],badStop])
      (optionRun .ocaml savedScalar blockMarker [badStop,[]])
      (optionRun .racket savedScalar blockMarker [[],badStop,[]]) :=
  option_error_pairs savedScalar (fun _ => blockMarker) [badStop] [[],badStop] [badStop,[]] [[],badStop,[]]
    (by simp) (by simp) (by simp) (by
      change (optionRun .spec savedScalar blockMarker [badStop]).1 = []
      rw [bad_stop_result])

/-- The two questions have the same defaults in all five named profiles. -/
def kinsokuDomain (numeral relaxation : Option String) : Prop :=
  (numeral = none ∨ numeral = some "breakable" ∨ numeral = some "unbreakable") ∧
  (relaxation = none ∨ relaxation = some "reclassify" ∨ relaxation = some "matrix")

/-- The validator reads all overrides before admitting a combination. -/
def compatibleKinsoku (level numeral relaxation : Option String) : Bool :=
  level != some "very-strict" || (numeral == some "unbreakable" && relaxation == some "matrix")

/-- Evaluate both exclusion rows against the answers left after applying the profile. -/
def styleConflict (level numeral relaxation : Option String) : Bool :=
  (level == some "very-strict" && numeral.getD "breakable" == "breakable") ||
  (level == some "very-strict" && relaxation.getD "reclassify" == "reclassify")

/-- Omitting either override uses the corresponding profile default at every level. -/
theorem style_exclusions (level numeral relaxation : Option String)
    (valid : kinsokuDomain numeral relaxation) :
    compatibleKinsoku level numeral relaxation = !styleConflict level numeral relaxation := by
  rcases valid with ⟨rfl|rfl|rfl,rfl|rfl|rfl⟩ <;>
    simp [compatibleKinsoku,styleConflict,bne]

/-- Overriding only the grouped numeral setting leaves the profile's reclassification in force. -/
private theorem style_exclusions_witness :
    compatibleKinsoku (some "very-strict") (some "unbreakable") none =
      !styleConflict (some "very-strict") (some "unbreakable") none :=
  style_exclusions _ _ _ ⟨.inr (.inr rfl),.inl rfl⟩

/-- The two exclusions apply independently and the strict level permits both defaults. -/
private theorem compatible_examples :
    compatibleKinsoku (some "very-strict") none (some "matrix") = false ∧
    compatibleKinsoku (some "very-strict") (some "unbreakable") none = false ∧
    compatibleKinsoku (some "very-strict") (some "unbreakable") (some "matrix") = true ∧
    compatibleKinsoku (some "strict") none none = true := by
  decide +kernel

end Jlreq.Wire
