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
theorem option_domain (value : JsonDatum) (valid : wireDomain value = true) : optionDomain value := by
  exact ⟨input_budget _ valid,lookup_domain "constructs" _ valid⟩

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
  "{\"protocol\":\"jlreq.conformance.paragraph/1\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"id\":\"p\",\"request\":{\"source\":\"\",\"size\":{\"inline\":1,\"block\":1},\"frame\":\"full-em\",\"clusters\":[],\"line_extent\":8,\"tab_stops\":[{\"alignment\":\"character\",\"position\":1}],\"style\":null}}\n".toUTF8.data.toList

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

/-- Questions in table order with their permitted strings and five profile answers. -/
def styleRows : List (String × List String × List String) :=
  [("kinsoku.level", ["very-loose", "loose", "strict", "very-strict"], ["strict", "strict", "strict", "loose", "very-loose"]),
   ("adjustment.reduction_table", ["table-3", "table-4", "table-5"], ["table-3", "table-4", "table-5", "table-3", "table-3"]),
   ("spacing.line_end_punctuation", ["half-em", "solid"], ["half-em", "solid", "half-em", "half-em", "half-em"]),
   ("spacing.line_end_full_stop_comma", ["preferred", "jis"], ["preferred", "jis", "preferred", "preferred", "preferred"]),
   ("spacing.line_head_opening_bracket", ["pattern-1", "pattern-2", "pattern-3"], ["pattern-1", "pattern-1", "pattern-3", "pattern-1", "pattern-1"]),
   ("ruby.overhang_kana", ["kana", "jis", "any", "none"], ["kana", "jis", "kana", "kana", "kana"]),
   ("ruby.overhang_indent", ["permitted", "prohibited"], ["permitted", "permitted", "permitted", "permitted", "permitted"]),
   ("ruby.alignment", ["nakatsuki", "katatsuki"], ["nakatsuki", "nakatsuki", "nakatsuki", "nakatsuki", "nakatsuki"]),
   ("ruby.group_distribution", ["jis", "flush"], ["jis", "jis", "jis", "jis", "jis"]),
   ("ruby.jukugo_layout", ["group", "phonetic"], ["group", "group", "group", "group", "group"]),
   ("kinsoku.iteration_mark_at_line_head", ["prohibited", "permitted", "replaced"], ["prohibited", "prohibited", "prohibited", "prohibited", "prohibited"]),
   ("adjustment.hanging_punctuation", ["none", "hanging"], ["none", "none", "hanging", "none", "none"]),
   ("kinsoku.grouped_numeral_before_western", ["breakable", "unbreakable"], ["breakable", "breakable", "breakable", "breakable", "breakable"]),
   ("spacing.sentence_medial_dividing_mark", ["solid", "quarter-em"], ["solid", "solid", "solid", "solid", "solid"]),
   ("adjustment.japanese_latin_expansion_ceiling", ["half-em", "third-em", "rigid"], ["half-em", "half-em", "half-em", "half-em", "half-em"]),
   ("spacing.inseparable_kind", ["mark-family", "member"], ["mark-family", "mark-family", "mark-family", "mark-family", "mark-family"]),
   ("adjustment.expansion_order", ["jis", "implementation"], ["jis", "jis", "jis", "jis", "jis"]),
   ("adjustment.preference", ["least-adjustment", "even-texture"], ["least-adjustment", "least-adjustment", "least-adjustment", "least-adjustment", "least-adjustment"]),
   ("adjustment.remainder", ["leading", "trailing"], ["leading", "leading", "leading", "leading", "leading"]),
   ("classification.unlisted_code_point", ["by-frame", "ideographic"], ["by-frame", "by-frame", "by-frame", "by-frame", "by-frame"]),
   ("classification.ambiguous_context", ["lowest-class", "highest-class"], ["lowest-class", "lowest-class", "lowest-class", "lowest-class", "lowest-class"]),
   ("classification.grouped_numeral_qualification", ["by-width", "by-role"], ["by-width", "by-width", "by-width", "by-width", "by-width"]),
   ("kinsoku.relaxation_mechanism", ["reclassify", "matrix"], ["reclassify", "reclassify", "reclassify", "reclassify", "reclassify"])]

/-- The profile indices follow the order of the columns in the question table. -/
def styleProfiles : List String :=
  ["jlreq-2020","jis-reading-2020","book-2020","magazine-2020","newspaper-2020"]

/-- Restrict a setting to the answer list of its own question. -/
def styleChoices (key : String) : List String :=
  if key == "profile" then styleProfiles
  else ((styleRows.lookup key).map Prod.fst).getD []

/-- An absent question has no permitted answers. -/
def styleEntry (entry : List Char × JsonDatum) : Bool :=
  savedChoice (styleChoices (String.ofList entry.1)) entry.2

/-- Only a selected string supplies an explicit answer. -/
def styleAnswer (fields : List (List Char × JsonDatum)) (key : String) : Option String :=
  (memberValue key fields).bind ruleString

/-- A selected override belongs to the row of the requested key. -/
theorem style_answer (fields : List (List Char × JsonDatum)) (key answer : String)
    (valid : fields.all styleEntry = true) (found : styleAnswer fields key = some answer) :
    answer ∈ styleChoices key := by
  unfold styleAnswer at found
  induction fields with
  | nil => simp [memberValue] at found
  | cons entry rest ih =>
    obtain ⟨label,value⟩ := entry
    simp only [List.all_cons,Bool.and_eq_true] at valid
    rw [memberValue] at found
    split at found
    · next same =>
      subst label
      cases value <;> simp [ruleString] at found
      subst answer
      simpa [styleEntry,savedChoice] using valid.1
    · exact ih valid.2 found

/-- An override for a later key cannot reuse the choices of the previous key. -/
private theorem style_answer_witness :
    "matrix" ∈ styleChoices "kinsoku.relaxation_mechanism" :=
  style_answer [("profile".toList,.text "book-2020".toList),
    ("kinsoku.relaxation_mechanism".toList,.text "matrix".toList)]
    _ _ (by decide +kernel) (by rfl)

/-- Each exclusion applies only to the permitted answers of the corresponding question. -/
def kinsokuInputs (fields : List (List Char × JsonDatum)) : Prop :=
  kinsokuDomain (styleAnswer fields "kinsoku.grouped_numeral_before_western")
                (styleAnswer fields "kinsoku.relaxation_mechanism")

/-- Closed fields establish both hypotheses of the exclusion calculation. -/
theorem style_inputs (fields : List (List Char × JsonDatum)) (valid : fields.all styleEntry = true) :
    kinsokuInputs fields := by
  constructor
  · cases found : styleAnswer fields "kinsoku.grouped_numeral_before_western" with
    | none => exact .inl rfl
    | some answer =>
      have member := style_answer fields _ _ valid found
      have choices : styleChoices "kinsoku.grouped_numeral_before_western" = ["breakable","unbreakable"] := by decide +kernel
      right
      simpa [choices] using member
  · cases found : styleAnswer fields "kinsoku.relaxation_mechanism" with
    | none => exact .inl rfl
    | some answer =>
      have member := style_answer fields _ _ valid found
      have choices : styleChoices "kinsoku.relaxation_mechanism" = ["reclassify","matrix"] := by decide +kernel
      right
      simpa [choices] using member

/-- The domain covers an omitted grouped numeral setting. -/
private theorem style_inputs_witness :
    kinsokuInputs [("kinsoku.relaxation_mechanism".toList,.text "matrix".toList)] :=
  style_inputs _ (by decide +kernel)

/-- Read a named answer from the profile column selected by the protocol. -/
def profileAnswer (profile key : String) : Option String :=
  (styleRows.lookup key).bind fun row => row.2[styleProfiles.idxOf profile]?

/-- Defaults projected onto the only questions involved in an exclusion. -/
def exclusionDefaults (profile : String) : Prop :=
  profileAnswer profile "kinsoku.level" ≠ some "very-strict" ∧
  profileAnswer profile "kinsoku.grouped_numeral_before_western" = some "breakable" ∧
  profileAnswer profile "kinsoku.relaxation_mechanism" = some "reclassify"

/-- Every published profile requires both overrides when switching to the strictest level. -/
theorem exclusion_defaults (profile : String) (known : profile ∈ styleProfiles) :
    exclusionDefaults profile := by
  simp [styleProfiles] at known
  rcases known with rfl | rfl | rfl | rfl | rfl <;> unfold exclusionDefaults <;> decide +kernel

/-- The JIS reading uses a different column with the same exclusion defaults. -/
private theorem exclusion_defaults_witness : exclusionDefaults "jis-reading-2020" :=
  exclusion_defaults _ (by decide +kernel)

/-- A fold uses the last assigned value, including an explicit value equal to the default. -/
def foldAnswer (key : String) (initial : Option String) (fields : List (List Char × JsonDatum)) : Option String :=
  fields.foldl (fun prior entry =>
    if entry.1 = key.toList then ruleString entry.2 else prior) initial

/-- Unrelated keys preserve the current assignment. -/
private theorem fold_absent (key : String) (initial : Option String) (fields : List (List Char × JsonDatum))
    (missing : key.toList ∉ fields.map Prod.fst) : foldAnswer key initial fields = initial := by
  induction fields with
  | nil => rfl
  | cons pair rest ih =>
    simp only [List.map_cons,List.mem_cons,not_or] at missing
    unfold foldAnswer at *
    rw [List.foldl_cons,ite_eq_right (Ne.symm missing.1)]
    exact ih missing.2

/-- Unique object keys make an assignment fold agree with the first matching field. -/
theorem fold_answer (key : String) (initial : Option String) (fields : List (List Char × JsonDatum))
    (distinct : (fields.map Prod.fst).Nodup) :
    foldAnswer key initial fields =
      match memberValue key fields with
      | none => initial
      | some value => ruleString value := by
  induction fields with
  | nil => rfl
  | cons pair rest ih =>
    obtain ⟨name,value⟩ := pair
    simp only [List.map_cons,List.nodup_cons] at distinct
    rw [memberValue]
    unfold foldAnswer
    rw [List.foldl_cons]
    by_cases same : name = key.toList
    · subst name
      simpa only [foldAnswer,ite_true] using fold_absent key (ruleString value) rest distinct.1
    · simpa only [foldAnswer,ite_eq_right same] using ih distinct.2

/-- A leading override survives a different setting for the same profile. -/
private theorem fold_answer_witness :
    foldAnswer "kinsoku.level" (some "loose")
      [("kinsoku.level".toList,.text "very-strict".toList),("profile".toList,.text "book-2020".toList)] =
        some "very-strict" :=
  fold_answer _ _ _ (by decide +kernel)

/-- The effective value of one setting after a single profile selection. -/
def applyAnswer (override initial : Option String) : Option String :=
  match override with
  | some value => some value
  | none => initial

/-- Validation rules out an explicit non-string being mistaken for a missing key. -/
theorem style_override (fields : List (List Char × JsonDatum)) (key : String) (initial : Option String)
    (valid : fields.all styleEntry = true) (distinct : (fields.map Prod.fst).Nodup) :
    foldAnswer key initial fields = applyAnswer (styleAnswer fields key) initial := by
  rw [fold_answer key _ _ distinct]
  unfold styleAnswer
  cases h : memberValue key fields with
  | none => rfl
  | some value =>
    have present := (member_exact key fields value distinct).mp h
    have ok := List.all_eq_true.mp valid _ present
    cases value <;> first | rfl | simp [styleEntry,savedChoice] at ok

/-- An explicit answer supersedes an incompatible default. -/
private theorem style_override_witness :
    foldAnswer "kinsoku.relaxation_mechanism" (some "reclassify")
      [("kinsoku.relaxation_mechanism".toList,.text "matrix".toList)] = some "matrix" :=
  style_override _ _ _ (by decide +kernel) (by decide +kernel)

/-- An omitted profile selects the same default in both protocols. -/
def selectedProfile (fields : List (List Char × JsonDatum)) : String :=
  (styleAnswer fields "profile").getD "jlreq-2020"

/-- A checked override list always has a profile column. -/
theorem style_profile (fields : List (List Char × JsonDatum)) (valid : fields.all styleEntry = true) :
    selectedProfile fields ∈ styleProfiles := by
  unfold selectedProfile
  cases h : styleAnswer fields "profile" with
  | none => decide +kernel
  | some answer => exact style_answer fields _ _ valid h

/-- The first column is the implicit selection. -/
private theorem style_profile_witness : selectedProfile [] ∈ styleProfiles :=
  style_profile [] rfl

/-- The exclusions are evaluated against a complete assignment. -/
def resolvedConflict (answer : String → Option String) : Bool :=
  (answer "kinsoku.level" == some "very-strict" &&
    answer "kinsoku.grouped_numeral_before_western" == some "breakable") ||
  (answer "kinsoku.level" == some "very-strict" &&
    answer "kinsoku.relaxation_mechanism" == some "reclassify")

/-- Some readers first install all defaults and then update them one by one. -/
def resolvedAnswer (fields : List (List Char × JsonDatum)) (key : String) : Option String :=
  foldAnswer key (profileAnswer (selectedProfile fields) key) fields

/-- A profile below the strictest level cannot trigger either exclusion by itself. -/
private theorem strict_answer (level initial : Option String) (other : initial ≠ some "very-strict") :
    (applyAnswer level initial == some "very-strict") = (level == some "very-strict") := by
  cases level <;> simp [applyAnswer,other]

/-- An omitted answer and an explicit default have the same effect on an exclusion. -/
private theorem default_answer (override : Option String) (initial : String) :
    (applyAnswer override (some initial) == some initial) = (override.getD initial == initial) := by
  cases override <;> simp [applyAnswer]

/-- The specification projects the same answers without building an intermediate table. -/
def overrideConflict (fields : List (List Char × JsonDatum)) : Bool :=
  styleConflict (styleAnswer fields "kinsoku.level") (styleAnswer fields "kinsoku.grouped_numeral_before_western")
    (styleAnswer fields "kinsoku.relaxation_mechanism")

/-- Installing all defaults and checking both exclusions gives the direct override result. -/
theorem resolved_exclusions (fields : List (List Char × JsonDatum))
    (valid : fields.all styleEntry = true) (distinct : (fields.map Prod.fst).Nodup) :
    resolvedConflict (resolvedAnswer fields) =
      overrideConflict fields := by
  obtain ⟨level,grouped,relax⟩ := exclusion_defaults _ (style_profile fields valid)
  simp only [resolvedConflict,resolvedAnswer,style_override fields _ _ valid distinct,overrideConflict,styleConflict,
    strict_answer _ _ level,grouped,relax,default_answer]

/-- The book profile still excludes a missing relaxation override. -/
private def conflictingAnswers : List (List Char × JsonDatum) :=
  [("profile".toList,.text "book-2020".toList),("kinsoku.level".toList,.text "very-strict".toList),
   ("kinsoku.grouped_numeral_before_western".toList,.text "unbreakable".toList)]

/-- Resolve the explicit answers and the remaining profile default. -/
private theorem resolved_exclusions_witness :
    resolvedConflict (resolvedAnswer conflictingAnswers) =
      styleConflict (some "very-strict") (some "unbreakable") none :=
  resolved_exclusions conflictingAnswers (by decide +kernel) (by decide +kernel)

/-- A profile string needs no explicit overrides. -/
def styleName (reader : SavedReader) (name : String) : Bool :=
  styleProfiles.contains name &&
    match reader with
    | .ocaml | .racket => !resolvedConflict (profileAnswer name)
    | .rust | .haskell | .spec => true

/-- Checking the default assignment adds no failure for a known profile. -/
theorem style_name (reader : SavedReader) (name : String) :
    styleName reader name = styleName .spec name := by
  by_cases known : name ∈ styleProfiles
  · obtain ⟨level,_,_⟩ := exclusion_defaults name known
    cases reader <;> simp [styleName,resolvedConflict,level]
  · simp [styleName,known]

/-- A profile name without an object still selects the newspaper column. -/
private theorem style_name_witness :
    styleName .racket "newspaper-2020" = styleName .spec "newspaper-2020" :=
  style_name _ _

/-- Duplicate keys have already stopped the stream before a style can be checked. -/
def styleObject (reader : SavedReader) (fields : List (List Char × JsonDatum)) : Bool :=
  if (fields.map Prod.fst).Nodup ∧ fields.all styleEntry = true then
    match reader with
    | .rust | .haskell =>
      compatibleKinsoku (styleAnswer fields "kinsoku.level")
        (styleAnswer fields "kinsoku.grouped_numeral_before_western")
        (styleAnswer fields "kinsoku.relaxation_mechanism")
    | .ocaml | .racket => !resolvedConflict (resolvedAnswer fields)
    | .spec => !overrideConflict fields
  else false

/-- Unknown keys and non-string answers fail before the resolved combination is observed. -/
theorem style_object (reader : SavedReader) (fields : List (List Char × JsonDatum)) :
    styleObject reader fields = styleObject .spec fields := by
  unfold styleObject
  split
  · next conditions =>
    obtain ⟨distinct,valid⟩ := conditions
    have inputs := style_inputs fields valid
    cases reader
    · rfl
    · exact style_exclusions _ _ _ inputs
    · exact style_exclusions _ _ _ inputs
    · rw [resolved_exclusions _ valid distinct]
    · rw [resolved_exclusions _ valid distinct]
  · rfl

/-- Agreement includes a setting that is permitted alone but not in the selected combination. -/
private theorem style_object_witness :
    styleObject .ocaml conflictingAnswers = styleObject .spec conflictingAnswers :=
  style_object _ _

/-- Hash traversal and sorted keys yield the same style admission for every object. -/
theorem style_order (reader : SavedReader) (fields reordered : List (List Char × JsonDatum))
    (same : fields.Perm reordered) :
    styleObject reader fields = styleObject .spec reordered := by
  rw [style_object reader]
  have order := (same.map Prod.fst).nodup_iff
  by_cases distinct : (fields.map Prod.fst).Nodup
  · have permuted := order.mp distinct
    have lookup (key : String) : memberValue key fields = memberValue key reordered := by
      apply Option.ext
      intro value
      rw [member_exact key fields value distinct,member_exact key reordered value permuted]
      exact same.mem_iff
    simp only [styleObject,distinct,permuted,overrideConflict,styleAnswer,lookup,same.all_eq]
  · have duplicate := mt order.mpr distinct
    simp [styleObject,distinct,duplicate]

/-- Visiting the conflicting entries in reverse order still yields a failure. -/
private theorem style_order_witness :
    styleObject .racket conflictingAnswers = styleObject .spec conflictingAnswers.reverse :=
  style_order _ _ _ (List.reverse_perm _).symm

/-- The setting is either a profile name or an object of named answers. -/
def readStyle (reader : SavedReader) : SavedCheck
  | .text chars => styleName reader (String.ofList chars)
  | .object fields => styleObject reader fields
  | _ => false

/-- The style predicate agrees for every decoded value. -/
theorem read_style (reader : SavedReader) : readStyle reader = readStyle .spec := by
  funext value
  cases value <;> simp [readStyle,style_name reader,style_object reader]

/-- The object and string cases are both covered by equality of the predicates. -/
private theorem read_style_witness : readStyle .haskell = readStyle .spec :=
  read_style .haskell

/-- Each input stream now selects its native style validation before the remaining document operations. -/
def styleRun (reader : SavedReader) (next : BlockContent) : List (List UInt8) → Transcript :=
  optionRun reader (readStyle reader) next

/-- Input partitioning has no effect on the checked style or the original paragraph passed to the next stage. -/
theorem style_run (reader : SavedReader) (next : BlockContent)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    styleRun reader next chunks = styleRun .spec next parts := by
  unfold styleRun
  rw [read_style reader,option_run reader _ _ _ _ bytes]

/-- The missing numeral override conflicts with the strictest level. -/
private def badStyle : List UInt8 :=
  "{\"protocol\":\"jlreq.conformance.paragraph/1\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"id\":\"s\",\"request\":{\"source\":\"\",\"size\":{\"inline\":1,\"block\":1},\"frame\":\"full-em\",\"clusters\":[],\"line_extent\":8,\"style\":{\"kinsoku.level\":\"very-strict\",\"kinsoku.relaxation_mechanism\":\"matrix\"}}}\n".toUTF8.data.toList

/-- One extra empty chunk before the record does not shift the reported line. -/
private theorem style_run_witness :
    styleRun .ocaml blockMarker [[],badStyle] = styleRun .spec blockMarker [badStyle] :=
  style_run .ocaml _ _ _ (by simp)

/-- Evaluate the actual serialized request with the error on the first physical line. -/
private theorem bad_style_result :
    styleRun .spec blockMarker [badStyle] = ([],diagnostic "line 1: invalid style",2) := by
  decide +kernel

/-- All six pairs agree before a common continuation, including preceding successful requests. -/
theorem style_pairs (next : BlockContent) (r h o k : List (List UInt8))
    (hsBytes : r.flatten = h.flatten) (mlBytes : r.flatten = o.flatten) (rkBytes : r.flatten = k.flatten) :
    sixTranscripts (styleRun .rust next r) (styleRun .haskell next h)
      (styleRun .ocaml next o) (styleRun .racket next k) := by
  unfold styleRun
  rw [read_style .rust,read_style .haskell,read_style .ocaml,read_style .racket]
  exact option_pairs _ _ r h o k hsBytes mlBytes rkBytes

/-- A valid empty body precedes the conflicting fields. -/
private theorem style_pairs_witness :
    sixTranscripts (styleRun .rust blockMarker [badStyle])
      (styleRun .haskell blockMarker [[],badStyle])
      (styleRun .ocaml blockMarker [badStyle,[]])
      (styleRun .racket blockMarker [[],badStyle,[]]) :=
  style_pairs blockMarker [badStyle] [[],badStyle] [badStyle,[]] [[],badStyle,[]] (by simp) (by simp) (by simp)

/-- Failure before the first continuation gives unconditional agreement for every choice of later processing. -/
theorem style_error_pairs (next : SavedReader → BlockContent) (r h o k : List (List UInt8))
    (hsBytes : r.flatten = h.flatten) (mlBytes : r.flatten = o.flatten) (rkBytes : r.flatten = k.flatten)
    (early : (styleRun .spec blockMarker r).1 = []) :
    sixTranscripts (styleRun .rust (next .rust) r) (styleRun .haskell (next .haskell) h)
      (styleRun .ocaml (next .ocaml) o) (styleRun .racket (next .racket) k) := by
  unfold styleRun
  rw [read_style .rust,read_style .haskell,read_style .ocaml,read_style .racket]
  exact option_error_pairs _ _ r h o k hsBytes mlBytes rkBytes early

/-- The style diagnostic survives even a continuation that would refuse every document. -/
private theorem style_error_pairs_witness :
    sixTranscripts (styleRun .rust (fun _ id _ => .inl id) [badStyle])
      (styleRun .haskell (fun _ id _ => .inl id) [[],badStyle])
      (styleRun .ocaml (fun _ id _ => .inl id) [badStyle,[]])
      (styleRun .racket (fun _ id _ => .inl id) [[],badStyle,[]]) :=
  style_error_pairs (fun _ _ id _ => .inl id) [badStyle] [[],badStyle] [badStyle,[]] [[],badStyle,[]]
    (by simp) (by simp) (by simp) (by rw [bad_style_result])

/-- The public answers and the indexed style array have the same order. -/
def styleKeys : List String := styleRows.map Prod.fst

/-- Every profile column supplies exactly one permitted answer per question. -/
def completeRow (row : String × List String × List String) : Bool :=
  row.2.2.length == styleProfiles.length && row.2.2.all row.2.1.contains

/-- The profile selector is separate from the twenty-three questions. -/
def completeStyles : Prop :=
  styleKeys.length = 23 ∧ styleKeys.Nodup ∧ "profile" ∉ styleKeys ∧
    styleProfiles.Nodup ∧ styleRows.all completeRow = true

/-- Check the finite table before applying the lookup argument to arbitrary keys. -/
private theorem style_inventory : completeStyles := by
  unfold completeStyles
  decide +kernel

/-- No question doubles as the selector used to initialize a style. -/
private theorem distinct_selector (key : String) (known : key ∈ styleKeys) : key ≠ "profile" := by
  intro equal
  exact style_inventory.2.2.1 (equal ▸ known)

/-- An initialized slot has a permitted answer for every pair of a profile and a question. -/
theorem profile_value (profile key : String) (named : profile ∈ styleProfiles) (known : key ∈ styleKeys) :
    ∃ answer, profileAnswer profile key = some answer ∧ answer ∈ styleChoices key := by
  have other := distinct_selector key known
  unfold profileAnswer styleChoices
  cases found : styleRows.lookup key with
  | none =>
    obtain ⟨row,inRows,matched⟩ := List.mem_map.mp known
    have different := List.lookup_eq_none_iff.mp found row inRows
    simp [matched] at different
  | some row =>
    have member : (key,row) ∈ styleRows := by
      obtain ⟨before,after,equal,_⟩ := List.lookup_eq_some_iff.mp found
      rw [equal]
      simp
    have data := List.all_eq_true.mp style_inventory.2.2.2.2 _ member
    simp only [completeRow,Bool.and_eq_true,beq_iff_eq] at data
    have index : styleProfiles.idxOf profile < row.2.length := by
      rw [data.1]
      exact List.idxOf_lt_length_iff.mpr named
    refine ⟨row.2[styleProfiles.idxOf profile], ?_, ?_⟩
    · simp [List.getElem?_eq_getElem index]
    · have contained := List.all_eq_true.mp data.2 _ (List.getElem_mem index)
      simpa [other] using contained

/-- A nondefault column supplies a value to an unchanged question. -/
private theorem profile_value_witness :
    ∃ answer, profileAnswer "book-2020" "adjustment.reduction_table" = some answer ∧
      answer ∈ styleChoices "adjustment.reduction_table" :=
  profile_value _ _ (by decide +kernel) (by decide +kernel)

/-- A direct lookup uses the chosen profile only when the key was omitted. -/
def effectiveChoice (fields : List (List Char × JsonDatum)) (key : String) : Option String :=
  applyAnswer (styleAnswer fields key) (profileAnswer (selectedProfile fields) key)

/-- Resolving an arbitrary legal override list never drops or invents a question's answer. -/
theorem effective_choice (fields : List (List Char × JsonDatum)) (key : String)
    (valid : fields.all styleEntry = true) (known : key ∈ styleKeys) :
    ∃ answer, effectiveChoice fields key = some answer ∧ answer ∈ styleChoices key := by
  unfold effectiveChoice
  cases found : styleAnswer fields key with
  | none => exact profile_value _ _ (style_profile fields valid) known
  | some value => exact ⟨value,rfl,style_answer _ _ _ valid found⟩

/-- A selected relaxation replaces the profile answer. -/
private theorem effective_choice_witness :
    ∃ answer, effectiveChoice [("kinsoku.relaxation_mechanism".toList,.text "matrix".toList)]
      "kinsoku.relaxation_mechanism" = some answer ∧ answer ∈ styleChoices "kinsoku.relaxation_mechanism" :=
  effective_choice _ _ (by decide +kernel) (by decide +kernel)

/-- Updating an indexed array uses the first position of the supplied question. -/
def writeSlot (answers : List String) (entry : List Char × JsonDatum) : List String :=
  let key := String.ofList entry.1
  if key == "profile" then answers
  else answers.set (styleKeys.idxOf key) ((ruleString entry.2).getD "")

/-- Initialization and subsequent updates have the same domain. -/
private theorem slot_length (answers : List String) (entry : List Char × JsonDatum) :
    (writeSlot answers entry).length = answers.length := by
  simp only [writeSlot]
  split <;> simp

/-- A successful index search determines the key uniquely, including when the supplied name is absent. -/
private theorem slot_identity (key other : String) (known : key ∈ styleKeys) :
    styleKeys.idxOf other = styleKeys.idxOf key ↔ other = key := by
  constructor
  · intro same
    have bound := List.idxOf_lt_length_iff.mpr known
    have within : styleKeys.idxOf other < styleKeys.length := same.symm ▸ bound
    have equal := congrArg (fun i => styleKeys[i]?) same
    simpa only [List.getElem?_eq_getElem within,List.getElem?_eq_getElem bound,
      List.getElem_idxOf within,List.getElem_idxOf bound,Option.some.injEq] using equal
  · intro eq
    rw [eq]

/-- A single write changes the observed slot exactly when the question matches. -/
theorem write_slot (key : String) (answers : List String) (entry : List Char × JsonDatum)
    (known : key ∈ styleKeys) (size : answers.length = styleKeys.length) (valid : styleEntry entry = true) :
    (writeSlot answers entry)[styleKeys.idxOf key]? =
      if entry.1 = key.toList then ruleString entry.2 else answers[styleKeys.idxOf key]? := by
  have bound : styleKeys.idxOf key < answers.length := by
    rw [size]
    exact List.idxOf_lt_length_iff.mpr known
  obtain ⟨name,value⟩ := entry
  by_cases same : name = key.toList
  · subst name
    have other := distinct_selector key known
    cases value <;> simp [styleEntry,savedChoice] at valid
    simp [writeSlot,other,bound,ruleString]
  · have other : String.ofList name ≠ key := by
      intro equal
      apply same
      rw [← equal,String.toList_ofList]
    have unequal := mt (slot_identity key _ known).mp other
    simp only [writeSlot,ite_eq_right same]
    split
    · rfl
    · rw [List.getElem?_set,ite_eq_right unequal]

/-- Updating the first question does not depend on the old answer. -/
private theorem write_slot_witness :
    (writeSlot (List.replicate styleKeys.length "strict") ("kinsoku.level".toList,.text "loose".toList))[styleKeys.idxOf "kinsoku.level"]? = some "loose" :=
  write_slot "kinsoku.level" _ _ (by decide +kernel) (by simp) (by decide +kernel)

/-- Projecting one slot through an arbitrary number of writes commutes with the override fold. -/
private theorem slot_fold (key : String) (answers : List String) (fields : List (List Char × JsonDatum))
    (known : key ∈ styleKeys) (size : answers.length = styleKeys.length) (valid : fields.all styleEntry = true) :
    (fields.foldl writeSlot answers)[styleKeys.idxOf key]? =
      foldAnswer key answers[styleKeys.idxOf key]? fields := by
  induction fields generalizing answers with
  | nil => rfl
  | cons first rest ih =>
    simp only [List.all_cons,Bool.and_eq_true] at valid
    rw [List.foldl_cons,ih _ ((slot_length _ _).trans size) valid.2,write_slot _ _ _ known size valid.1]
    rfl

/-- Fill the array from one column, then apply the overrides in traversal order. -/
def indexedAnswers (fields : List (List Char × JsonDatum)) : List String :=
  fields.foldl writeSlot (styleKeys.map fun key => (profileAnswer (selectedProfile fields) key).getD "")

/-- Array indexing retrieves the same answer as the name-based specification. -/
theorem indexed_answer (fields : List (List Char × JsonDatum)) (key : String) (known : key ∈ styleKeys)
    (valid : fields.all styleEntry = true) (distinct : (fields.map Prod.fst).Nodup) :
    (indexedAnswers fields)[styleKeys.idxOf key]? = effectiveChoice fields key := by
  obtain ⟨answer,found,_⟩ := profile_value _ _ (style_profile _ valid) known
  have index := List.idxOf_lt_length_iff.mpr known
  unfold indexedAnswers effectiveChoice
  rw [slot_fold _ _ _ known (List.length_map _) valid,style_override _ _ _ valid distinct]
  rw [List.getElem?_map,List.getElem?_eq_getElem index,List.getElem_idxOf index]
  simp [found]

/-- A named column supplies a question that is never overwritten. -/
private theorem indexed_answer_witness :
    (indexedAnswers [("profile".toList,.text "magazine-2020".toList)])[styleKeys.idxOf "kinsoku.level"]? =
      effectiveChoice [("profile".toList,.text "magazine-2020".toList)] "kinsoku.level" :=
  indexed_answer _ _ (by decide +kernel) (by decide +kernel) (by decide +kernel)

/-- Observe a typed field, a lazy map lookup, an indexed array or an updated hash by question. -/
def nativeChoice (reader : SavedReader) (fields : List (List Char × JsonDatum)) (key : String) : Option String :=
  match reader with
  | .spec => effectiveChoice fields key
  | .rust | .racket => resolvedAnswer fields key
  | .haskell => some ((styleAnswer fields key).getD ((profileAnswer (selectedProfile fields) key).getD ""))
  | .ocaml => (indexedAnswers fields)[styleKeys.idxOf key]?

/-- In the lazy lookup the fallback for an unknown question is never visible. -/
theorem native_choice (reader : SavedReader) (fields : List (List Char × JsonDatum)) (key : String)
    (known : key ∈ styleKeys) (valid : fields.all styleEntry = true) (distinct : (fields.map Prod.fst).Nodup) :
    nativeChoice reader fields key = effectiveChoice fields key := by
  have update : resolvedAnswer fields key = effectiveChoice fields key := style_override _ _ _ valid distinct
  cases reader
  · rfl
  · exact update
  · obtain ⟨answer,found,_⟩ := profile_value _ _ (style_profile _ valid) known
    unfold nativeChoice effectiveChoice
    rw [found]
    cases styleAnswer fields key <;> rfl
  · exact indexed_answer fields key known valid distinct
  · exact update

/-- A multi-field update changes only the addressed question. -/
private theorem native_choice_witness :
    nativeChoice .haskell conflictingAnswers "ruby.alignment" = effectiveChoice conflictingAnswers "ruby.alignment" :=
  native_choice _ _ _ (by decide +kernel) (by decide +kernel) (by decide +kernel)

/-- Project the complete style in the fixed order of the specification table. -/
def styleValues (reader : SavedReader) (fields : List (List Char × JsonDatum)) : List (String × String) :=
  styleKeys.map fun key => (key,(nativeChoice reader fields key).getD "")

/-- Even unordered input traversal gives the same full list of answers. -/
theorem style_values (reader : SavedReader) (fields reordered : List (List Char × JsonDatum))
    (valid : fields.all styleEntry = true) (distinct : (fields.map Prod.fst).Nodup)
    (same : fields.Perm reordered) :
    styleValues reader fields = styleValues .spec reordered := by
  have permuted := (same.map Prod.fst).nodup_iff.mp distinct
  have lookup (key : String) : memberValue key fields = memberValue key reordered := by
    apply Option.ext
    intro value
    rw [member_exact key fields value distinct,member_exact key reordered value permuted]
    exact same.mem_iff
  apply List.map_congr_left
  intro key known
  rw [native_choice _ _ key known valid distinct]
  simp only [nativeChoice,effectiveChoice,selectedProfile,styleAnswer,lookup]

/-- Reverse traversal preserves all values, including the selected profile column. -/
private theorem style_values_witness :
    styleValues .racket conflictingAnswers = styleValues .spec conflictingAnswers.reverse :=
  style_values _ _ _ (by decide +kernel) (by decide +kernel) (List.reverse_perm _).symm

/-- Every permitted style exports each question once, with a permitted value and no extra selector. -/
theorem style_values_total (reader : SavedReader) (fields : List (List Char × JsonDatum))
    (valid : fields.all styleEntry = true) (distinct : (fields.map Prod.fst).Nodup) :
    (styleValues reader fields).map Prod.fst = styleKeys ∧
    (styleValues reader fields).all (fun pair => (styleChoices pair.1).contains pair.2) = true := by
  constructor
  · simp [styleValues,Function.comp_def]
  · rw [List.all_eq_true]
    intro pair member
    rw [List.contains_iff_mem]
    obtain ⟨key,known,equal⟩ := List.mem_map.mp member
    obtain ⟨answer,found,allowed⟩ := effective_choice fields key valid known
    subst pair
    simpa only [native_choice reader fields key known valid distinct,found,Option.getD_some] using allowed

/-- The implicit profile has no missing question. -/
private theorem style_values_total_witness :
    (styleValues .rust []).map Prod.fst = styleKeys ∧
    (styleValues .rust []).all (fun pair => (styleChoices pair.1).contains pair.2) = true :=
  style_values_total .rust [] rfl (by decide +kernel)

/-- Absence selects the standard profile, while a present null remains invalid. -/
def suppliedStyle (reader : SavedReader) : Option JsonDatum → Option (List (String × String))
  | none => some (styleValues reader [])
  | some (.text chars) =>
    if styleName reader (String.ofList chars) then some (styleValues reader [("profile".toList,.text chars)]) else none
  | some (.object fields) => if styleObject reader fields then some (styleValues reader fields) else none
  | _ => none

/-- All admitted spellings have the same full assignment and all failures have the same absence of a result. -/
theorem supplied_style (reader : SavedReader) : suppliedStyle reader = suppliedStyle .spec := by
  funext item
  cases item with
  | none =>
    simp only [suppliedStyle,style_values reader [] [] rfl (by decide +kernel) (.refl _)]
  | some datum =>
    cases datum <;> try rfl
    · rename_i chars
      simp only [suppliedStyle,style_name reader]
      split
      · next admitted =>
        have valid : [("profile".toList,JsonDatum.text chars)].all styleEntry = true := by
          simpa [styleEntry,savedChoice,styleChoices,styleName] using admitted
        rw [style_values reader _ _ valid (by simp) (.refl _)]
      · rfl
    · rename_i fields
      simp only [suppliedStyle,style_object reader]
      split
      · next admitted =>
        unfold styleObject at admitted
        split at admitted
        · next condition =>
          rw [style_values reader _ _ condition.2 condition.1 (.refl _)]
        · contradiction
      · rfl

/-- The result includes the unnamed default and the two explicit spellings. -/
private theorem supplied_style_witness : suppliedStyle .ocaml = suppliedStyle .spec :=
  supplied_style .ocaml

/-- A single paragraph carries an optional style member. -/
def paragraphStyle (reader : SavedReader) (value : JsonDatum) : Option (List (String × String)) :=
  suppliedStyle reader (noteMember "style" value)

/-- Absence and an admitted value are the two successful cases. -/
def styleAdmitted (reader : SavedReader) (value : JsonDatum) : Bool :=
  inputOverride (styleField (readStyle reader)) value "style"

/-- The settings used by composition exist exactly when the paragraph reader admits the style. -/
theorem supplied_admission (reader : SavedReader) (value : JsonDatum) :
    (paragraphStyle reader value).isSome = styleAdmitted reader value := by
  unfold paragraphStyle styleAdmitted inputOverride
  cases noteMember "style" value with
  | none => rfl
  | some item =>
    cases item <;> try rfl
    all_goals simp only [suppliedStyle,styleField,readStyle]; split <;> simp_all

/-- An explicit null fails in both representations. -/
private theorem supplied_admission_witness :
    (paragraphStyle .rust (.object [("style".toList,.null)])).isSome =
      styleAdmitted .rust (.object [("style".toList,.null)]) :=
  supplied_admission .rust _

/-- One assignment per paragraph in input order, retaining each original block alongside it. -/
def blockStyles (reader : SavedReader) (request : BlockRequest) : List (Option (List (String × String))) :=
  let select := paragraphStyle reader
  match request with
  | .paragraph value => [select value]
  | .document _ _ blocks => blocks.map fun block => select block.text

/-- Selection is independent of representation for documents and continuous input. -/
theorem block_styles (reader : SavedReader) : blockStyles reader = blockStyles .spec := by
  funext request
  unfold blockStyles paragraphStyle
  rw [supplied_style reader]

/-- The result preserves differences between adjacent paragraphs. -/
private theorem block_styles_witness : blockStyles .haskell = blockStyles .spec :=
  block_styles .haskell

/-- Keep all paragraph choices available while checking the remaining document arrays. -/
abbrev StyledContent := List (Option (List (String × String))) → BlockContent

/-- Thread the decoded settings into the remaining document processing. -/
def assignedRun (reader : SavedReader) (next : StyledContent) : List (List UInt8) → Transcript :=
  styleRun reader fun line id request => next (blockStyles reader request) line id request

/-- Every finite stream reaches the same ordered styles or the same earlier failure. -/
theorem assigned_run (reader : SavedReader) (next : StyledContent)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    assignedRun reader next chunks = assignedRun .spec next parts := by
  unfold assignedRun
  rw [block_styles reader,style_run reader _ _ _ bytes]

/-- An invalid combination produces no assignment for the continuation. -/
private theorem assigned_run_witness :
    assignedRun .ocaml (fun _ => blockMarker) [[],badStyle] = assignedRun .spec (fun _ => blockMarker) [badStyle] :=
  assigned_run _ _ _ _ (by simp)

/-- The six comparisons now include all settings consumed by the shared continuation. -/
theorem assigned_pairs (next : StyledContent) (r h o k : List (List UInt8))
    (hsBytes : r.flatten = h.flatten) (mlBytes : r.flatten = o.flatten) (rkBytes : r.flatten = k.flatten) :
    sixTranscripts (assignedRun .rust next r) (assignedRun .haskell next h)
      (assignedRun .ocaml next o) (assignedRun .racket next k) := by
  unfold assignedRun
  rw [block_styles .rust,block_styles .haskell,block_styles .ocaml,block_styles .racket]
  exact style_pairs _ r h o k hsBytes mlBytes rkBytes

/-- The same physical line reaches the exclusion check after four different chunkings. -/
private theorem assigned_pairs_witness :
    sixTranscripts (assignedRun .rust (fun _ => blockMarker) [badStyle])
      (assignedRun .haskell (fun _ => blockMarker) [[],badStyle])
      (assignedRun .ocaml (fun _ => blockMarker) [badStyle,[]])
      (assignedRun .racket (fun _ => blockMarker) [[],badStyle,[]]) :=
  assigned_pairs (fun _ => blockMarker) [badStyle] [[],badStyle] [badStyle,[]] [[],badStyle,[]] (by simp) (by simp) (by simp)

/-- Decode exactly the half-open byte interval supplied by a measured cluster. -/
def clusterPiece (chars : List Char) (span : Nat × Nat) : List Char :=
  (decode ((String.ofList chars).toByteArray.extract span.1 span.2)).getD []

/-- Neither replacement characters nor changes of normalization occur at legal boundaries. -/
theorem cluster_piece (chars : List Char) (a b : Nat) (ordered : a < b)
    (left : a ∈ haskellEdges chars) (right : b ∈ haskellEdges chars) :
    (clusterPiece chars (a,b)).utf8Encode = chars.utf8Encode.extract a b ∧
      clusterPiece chars (a,b) ≠ [] := by
  have valid : ∀ i ∈ haskellEdges chars, String.Pos.Raw.IsValid (String.ofList chars) ⟨i⟩ := by
    intro i h
    apply String.Pos.Raw.isValid_eq_true_iff.mp
    rw [← rustBoundary,← haskell_boundary]
    exact List.contains_iff_mem.mpr h
  have last := valid b right
  have bound : b ≤ (String.ofList chars).utf8ByteSize := last.le_utf8ByteSize
  have encoded := (String.Pos.Raw.isValidUTF8_extract_iff (s := String.ofList chars) ⟨a⟩ ⟨b⟩
    (String.Pos.Raw.le_iff.mpr (Nat.le_of_lt ordered)) (String.Pos.Raw.le_iff.mpr bound)).mpr (.inr ⟨valid a left,last⟩)
  rw [String.toByteArray_ofList] at encoded
  obtain ⟨cs,e⟩ := encoded
  have h := e.symm
  have ok := (decode_exact (chars.utf8Encode.extract a b) cs).mpr h
  change cs.utf8Encode = chars.utf8Encode.extract a b at h
  simp only [clusterPiece,String.toByteArray_ofList,ok,Option.getD_some]
  refine ⟨h,?_⟩
  rintro rfl
  rw [List.utf8Encode_nil,eq_comm,ByteArray.extract_eq_empty_iff] at h
  rw [← String.size_toByteArray,String.toByteArray_ofList] at bound
  omega

/-- A supplementary scalar next to a two-byte scalar occupies exactly four bytes. -/
private theorem cluster_piece_witness :
    (clusterPiece ['Ā','𠮟'] (2,6)).utf8Encode = ['Ā','𠮟'].utf8Encode.extract 2 6 ∧
      clusterPiece ['Ā','𠮟'] (2,6) ≠ [] :=
  cluster_piece _ _ _ (by decide) (by decide +kernel) (by decide +kernel)

/-- Joining the remaining slices yields precisely the bytes from the cursor onwards. -/
private theorem joined_pieces (chars : List Char) (cursor : Nat) (spans : List (Nat × Nat))
    (ok : clusterCoverage (haskellEdges chars) chars.utf8Encode.size cursor spans = true) :
    (spans.flatMap (clusterPiece chars)).utf8Encode =
      chars.utf8Encode.extract cursor chars.utf8Encode.size := by
  induction spans generalizing cursor with
  | nil =>
    simp only [clusterCoverage,beq_iff_eq] at ok
    simp [ok]
  | cons span rest ih =>
    rcases span with ⟨a,b⟩
    simp only [clusterCoverage] at ok
    split at ok
    · contradiction
    split at ok
    · contradiction
    split at ok
    · contradiction
    rename_i ab limits edges
    simp at edges limits
    obtain ⟨rfl,bound⟩ := limits
    have ordered : a < b := by omega
    rw [List.flatMap_cons,List.utf8Encode_append,(cluster_piece chars a b ordered edges.1 edges.2).1,
      ih b ok,ByteArray.extract_append_extract,Nat.min_eq_left (Nat.le_of_lt ordered),Nat.max_eq_right bound]

/-- Keep each cluster in source order, even if it contains more than one scalar. -/
def keyPieces (chars : List Char) (spans : List (Nat × Nat)) : List (List Char) :=
  spans.map (clusterPiece chars)

/-- Accepted partitions preserve the complete scalar sequence and contain no empty pieces. -/
theorem key_pieces (reader : SavedReader) (chars : List Char) (spans : List (Nat × Nat))
    (covered : sourceCoverage reader chars spans = true) :
    (keyPieces chars spans).flatten = chars ∧
      (keyPieces chars spans).all (fun piece => !piece.isEmpty) = true := by
  rw [source_coverage reader] at covered
  change clusterCoverage (haskellEdges chars) (String.ofList chars).utf8ByteSize 0 spans = true at covered
  rw [← String.size_toByteArray,String.toByteArray_ofList] at covered
  constructor
  · apply String.ofList_inj.mp
    apply String.toByteArray_inj.mp
    rw [String.toByteArray_ofList,String.toByteArray_ofList]
    change (spans.flatMap (clusterPiece chars)).utf8Encode = _
    rw [joined_pieces chars 0 spans covered,ByteArray.extract_zero_size]
  · apply List.all_eq_true.mpr
    intro piece h
    obtain ⟨⟨a,b⟩,mem,rfl⟩ := List.mem_map.mp h
    have all := (cluster_partition _ _ _ _ covered).2
    have info := of_decide_eq_true (List.all_eq_true.mp all _ mem)
    have ne := (cluster_piece chars a b info.2.1 info.2.2.2.1 info.2.2.2.2).2
    simpa using ne

/-- A multi-scalar piece can precede a distinct final cluster. -/
private theorem key_pieces_witness :
    (keyPieces ['a','b','z'] [(0,2),(2,3)]).flatten = ['a','b','z'] ∧
      (keyPieces ['a','b','z'] [(0,2),(2,3)]).all (fun piece => !piece.isEmpty) = true :=
  key_pieces .haskell _ _ (by decide +kernel)

/-- Rust converts a present override to a string before consulting the enclosing frame. -/
def effectiveFrame (reader : SavedReader) (paragraph cluster : JsonDatum) : Option String :=
  let fallback := ruleString (noteField "frame" paragraph)
  let own := noteMember "frame" cluster
  match reader with
  | .rust => (own >>= ruleString).orElse fun _ => fallback
  | .haskell => ruleString (own.getD (noteField "frame" paragraph))
  | .ocaml | .racket | .spec =>
    match own with
    | some frame => ruleString frame
    | none => fallback

/-- An explicit override must name one of the three supported frames. -/
def frameOverride (item : JsonDatum) : Bool :=
  inputOverride (savedFrame .spec) item "frame"

/-- Malformed overrides cannot trigger fallback once the measured fields have passed. -/
theorem effective_frame (reader : SavedReader) (value item : JsonDatum)
    (valid : frameOverride item = true) :
    effectiveFrame reader value item = effectiveFrame .spec value item := by
  unfold effectiveFrame
  unfold frameOverride inputOverride at valid
  cases h : noteMember "frame" item with
  | none => cases reader <;> rfl
  | some frame =>
    rw [h] at valid
    cases frame <;> try contradiction
    cases reader <;> rfl

/-- A proportional override wins over the full-em default. -/
private theorem effective_frame_witness :
    effectiveFrame .rust emptyAnnotation (.object [("frame".toList,.text "proportional".toList)]) =
      effectiveFrame .spec emptyAnnotation (.object [("frame".toList,.text "proportional".toList)]) :=
  effective_frame .rust _ _ (by decide +kernel)

/-- The table lookup uses scalar order and consumes the entire candidate key. -/
def listedPair (keys : List (Nat × Nat)) : List Char → Bool
  | [a,b] => keys.contains (a.toNat,b.toNat)
  | _ => false

/-- Distinguish a third iterator result from a failed pair lookup and a missing second scalar. -/
def keyPermitted (reader : SavedReader) (keys : List (Nat × Nat)) (flexible : Bool)
    (piece : List Char) : Bool :=
  match reader with
  | .rust =>
    match piece with
    | first :: second :: rest => !(!flexible && (!rest.isEmpty || !keys.contains (first.toNat,second.toNat)))
    | _ => true
  | .haskell => flexible || piece.length == 1 || piece.length == 2 && listedPair keys piece
  | .ocaml =>
    match piece with
    | [] | [_] => true
    | [first,second] => (!flexible && keys.contains (first.toNat,second.toNat)) || flexible
    | _ => flexible
  | .racket =>
    let codes := piece.map Char.toNat
    !(!flexible && codes.length > 1 && !(codes.length == 2 && listedPair keys piece))
  | .spec => flexible || piece.length == 1 || listedPair keys piece

/-- The readers agree on every nonempty slice, including arbitrary proportional ligatures. -/
theorem key_permitted (reader : SavedReader) (keys : List (Nat × Nat)) (flexible : Bool)
    (piece : List Char) (nonempty : piece ≠ []) :
    keyPermitted reader keys flexible piece = keyPermitted .spec keys flexible piece := by
  rcases piece with _|⟨a,_|⟨b,_|⟨c,rest⟩⟩⟩
  · contradiction
  all_goals cases reader <;> cases flexible <;> simp [keyPermitted,listedPair]

/-- The first two scalars being listed cannot license a third scalar in a fixed frame. -/
private theorem key_permitted_witness :
    keyPermitted .rust [(741,745)] false ['˥','˩','a'] = keyPermitted .spec [(741,745)] false ['˥','˩','a'] :=
  key_permitted _ _ _ _ (by decide)

/-- Keep only array members and preserve their original order. -/
def inputItems (value : JsonDatum) (name : String) : List JsonDatum :=
  match noteField name value with
  | .array items => items
  | _ => []

/-- The engine receives an already checked ordered sequence of cluster records. -/
def measuredSlices (value : JsonDatum) : Bool :=
  inputClusters .spec (inputChars value) (noteField "clusters" value)

/-- Project the original array without sorting its entries. -/
def measuredItems (value : JsonDatum) : List JsonDatum :=
  inputItems value "clusters"

/-- Reuse the exact offsets of the validated records for cluster and annotation checks. -/
def inputSpans (value : JsonDatum) : List (Nat × Nat) :=
  (measuredItems value).map noteInterval

/-- The size and both endpoints derive from the same input. -/
theorem input_spans (value : JsonDatum) (ok : measuredSlices value = true) :
    sourceCoverage .spec (inputChars value) (inputSpans value) = true ∧
      (measuredItems value).all (clusterFields .spec (String.ofList (inputChars value)).utf8ByteSize) = true := by
  unfold measuredSlices at ok
  unfold inputSpans measuredItems inputItems
  cases h : noteField "clusters" value <;> rw [h] at ok <;> try contradiction
  exact Bool.and_eq_true_iff.mp ok

/-- Empty annotations have no intervals. -/
private theorem input_spans_witness :
    sourceCoverage .spec (inputChars emptyAnnotation) (inputSpans emptyAnnotation) = true ∧
      (measuredItems emptyAnnotation).all
        (clusterFields .spec (String.ofList (inputChars emptyAnnotation)).utf8ByteSize) = true :=
  input_spans _ (by decide +kernel)

/-- Check a single measured item while retaining its actual enclosing paragraph or annotation. -/
def measuredKey (reader : SavedReader) (keys : List (Nat × Nat)) (value item : JsonDatum) : Bool :=
  keyPermitted reader keys (effectiveFrame reader value item == some "proportional")
    (clusterPiece (inputChars value) (noteInterval item))

/-- Both the override check and the nonempty slice premise follow from measurement alone. -/
theorem measured_key (reader : SavedReader) (keys : List (Nat × Nat)) (value item : JsonDatum)
    (ok : measuredSlices value = true) (member : item ∈ measuredItems value) :
    measuredKey reader keys value item = measuredKey .spec keys value item := by
  obtain ⟨coverage,fields⟩ := input_spans value ok
  have checked := List.all_eq_true.mp fields item member
  simp only [clusterFields,Bool.and_eq_true] at checked
  have valid : frameOverride item = true := checked.1.2
  have pieces := (key_pieces .spec _ _ coverage).2
  have h : noteInterval item ∈ inputSpans value := List.mem_map_of_mem member
  have nonempty : clusterPiece (inputChars value) (noteInterval item) ≠ [] := by
    simpa using List.all_eq_true.mp pieces _ (List.mem_map_of_mem h)
  unfold measuredKey
  rw [effective_frame reader _ _ valid,key_permitted reader _ _ _ nonempty]

/-- Two separately measured tones may form a single key across their shared endpoint. -/
private def toneInput : JsonDatum :=
  .object [("source".toList,.text ['˥','˩']),("frame".toList,.text "full-em".toList),
    ("clusters".toList,.array [
      .object [("range".toList,.array [.number 0,.number 2]),("advance".toList,.number 4)],
      .object [("range".toList,.array [.number 2,.number 4]),("advance".toList,.number 4)]])]

/-- Read the second tone from its own nonzero byte position. -/
private theorem measured_key_witness :
    measuredKey .racket [(741,745)] toneInput
        (.object [("range".toList,.array [.number 2,.number 4]),("advance".toList,.number 4)]) =
      measuredKey .spec [(741,745)] toneInput
        (.object [("range".toList,.array [.number 2,.number 4]),("advance".toList,.number 4)]) :=
  measured_key .racket _ _ _ (by decide +kernel) (.tail _ (.head _))

/-- An invalid cluster ends the stream with the same diagnostic for every offending interval. -/
def keyIssue (reader : SavedReader) (keys : List (Nat × Nat)) (value : JsonDatum) : Option String :=
  if (measuredItems value).all (measuredKey reader keys value) then none
  else some "input.cluster-covers-multiple-keys: a non-proportional shaped cluster may cover only one Appendix A key"

/-- Validate every item in the supplied order, including all the annotation clusters. -/
theorem key_issue (reader : SavedReader) (keys : List (Nat × Nat)) (value : JsonDatum)
    (ok : measuredSlices value = true) :
    keyIssue reader keys value = keyIssue .spec keys value := by
  have equal : (measuredItems value).all (measuredKey reader keys value) =
      (measuredItems value).all (measuredKey .spec keys value) := by
    apply Bool.eq_iff_iff.mpr
    simp only [List.all_eq_true]
    constructor <;> intro all item h <;> specialize all item h
    · rwa [← measured_key reader _ _ _ ok h]
    · rwa [measured_key reader _ _ _ ok h]
  unfold keyIssue
  rw [equal]

/-- Each tone passes the singleton test. -/
private theorem key_issue_witness :
    keyIssue .ocaml [(741,745)] toneInput = keyIssue .spec [(741,745)] toneInput :=
  key_issue .ocaml _ _ (by decide +kernel)

/-- Filter the actual byte endpoints using their immediately adjacent slices. -/
def textEdge (reader : SavedReader) (keys : List (Nat × Nat)) (value : JsonDatum) : Nat → Bool :=
  let chars := inputChars value
  let spans := inputSpans value
  layoutEdge reader keys (keyPieces chars spans) spans (String.ofList chars).utf8ByteSize

/-- No external list of pieces or precomputed edge flags is required. -/
theorem text_edge (reader : SavedReader) (keys : List (Nat × Nat)) (value : JsonDatum)
    (ok : measuredSlices value = true) :
    textEdge reader keys value = textEdge .spec keys value := by
  funext offset
  exact layout_edge reader keys _ (haskellEdges (inputChars value)) _ _ offset (input_spans _ ok).1
    (by simp [keyPieces])

/-- A measured endpoint may still be internal to a key. -/
private theorem text_edge_witness :
    textEdge .haskell [(741,745)] toneInput = textEdge .spec [(741,745)] toneInput :=
  text_edge .haskell _ _ (by decide +kernel)

/-- Removing the ordered pair restores the byte position between the two measured tones. -/
private theorem tone_edge :
    textEdge .spec [(741,745)] toneInput 2 = false ∧ textEdge .spec [(745,741)] toneInput 2 = true := by
  decide +kernel

/-- A run carries absolute base offsets and local reading offsets, in that order. -/
def runIntervals (construct : JsonDatum) : List ((Nat × Nat) × (Nat × Nat)) :=
  (inputItems construct "runs").map fun run =>
    ((notePair (noteField "base" run)).getD (0,0),(notePair (noteField "annotation" run)).getD (0,0))

/-- Use each annotation's own extent and cluster edges after successful measurement. -/
def readingIssue (reader : SavedReader) (keys : List (Nat × Nat)) (item : JsonDatum) : Option String :=
  let base := noteInterval item
  let annotation := noteField "annotation" item
  let grouped := ruleString (noteField "ruby_kind" item) == some "group"
  let extent := (String.ofList (inputChars annotation)).utf8ByteSize
  rubyAssociations reader grouped base.1 base.2 extent (textEdge reader keys annotation) (runIntervals item)

/-- The selected ruby fields supply the run list and the two distinct terminal offsets. -/
theorem reading_issue (reader : SavedReader) (keys : List (Nat × Nat)) (source : List Char)
    (item : JsonDatum) (ok : rubyFields .spec source item = true) :
    readingIssue reader keys item = readingIssue .spec keys item := by
  simp only [rubyFields,annotationFields,Bool.and_eq_true] at ok
  simp only [readingIssue,text_edge reader keys _ ok.1.2.2,ruby_associations reader]

/-- Two base bytes follow an unannotated prefix and share a single reading byte. -/
private def sharedRuby : JsonDatum :=
  .object [("kind".toList,.text "ruby".toList),("range".toList,.array [.number 1,.number 3]),
    ("ruby_kind".toList,.text "mono".toList),("annotation".toList,.object [
      ("source".toList,.text ['x']),("size".toList,.object [("inline".toList,.number 4),("block".toList,.number 4)]),
      ("frame".toList,.text "full-em".toList),("clusters".toList,.array [
        .object [("range".toList,.array [.number 0,.number 1]),("advance".toList,.number 4)]])]),
    ("runs".toList,.array [.object [("base".toList,.array [.number 1,.number 3]),
      ("annotation".toList,.array [.number 0,.number 1])]])]

/-- The reading partition is complete even when the mono rule will fail later. -/
private theorem reading_issue_witness :
    readingIssue .ocaml [] sharedRuby = readingIssue .spec [] sharedRuby :=
  reading_issue .ocaml _ ['a','b','c'] _ (by decide +kernel)

/-- Scripts and reference marks need measured keys but no ruby runs. -/
def annotationIssue (reader : SavedReader) (keys : List (Nat × Nat)) (item : JsonDatum) : Option String :=
  let measured := keyIssue reader keys (noteField "annotation" item)
  match ruleString (noteField "kind" item) with
  | some "ruby" => measured.orElse fun _ => readingIssue reader keys item
  | some "script" | some "reference-mark" => measured
  | _ => none

/-- Field checks determine exactly which auxiliary text is measured for a construct. -/
theorem annotation_issue (reader : SavedReader) (keys : List (Nat × Nat)) (document : Bool)
    (source : List Char) (item : JsonDatum) (ok : constructFields .spec document source item = true) :
    annotationIssue reader keys item = annotationIssue .spec keys item := by
  have fields := (Bool.and_eq_true_iff.mp ok).2
  unfold annotationIssue
  split
  · rename_i ruby
    rw [ruby] at fields
    change rubyFields .spec source item = true at fields
    rw [reading_issue reader keys source item fields]
    simp only [rubyFields,annotationFields,Bool.and_eq_true] at fields
    rw [key_issue reader keys _ fields.1.2.2]
  all_goals try rfl
  all_goals
    rename_i kind
    rw [kind] at fields
    simp only [constructPayload,annotationFields,Bool.and_eq_true] at fields
    exact key_issue reader keys _ fields.2.2

/-- A complete reading may cover a base beginning after the first scalar. -/
private theorem annotation_issue_witness :
    annotationIssue .haskell [] sharedRuby = annotationIssue .spec [] sharedRuby :=
  annotation_issue .haskell _ true ['a','b','c'] _ (by decide +kernel)

/-- Check construct endpoints and then the shape of each ruby base. -/
def baseIssue (reader : SavedReader) (keys : List (Nat × Nat)) (value item : JsonDatum) : Option String :=
  let edges := textEdge reader keys value
  let span := noteInterval item
  let mono := ruleString (noteField "ruby_kind" item) == some "mono"
  let size := (String.ofList (inputChars value)).utf8ByteSize
  if !(edges span.1 && edges span.2) then
    some "input.construct-splits-cluster: construct endpoints must be shaped-cluster boundaries"
  else if ruleString (noteField "kind" item) == some "ruby" then
    (runIntervals item).findSome? (rubyBaseError reader mono edges (inputSpans value) size)
  else none

/-- Use the measured paragraph partition for every run, including a mono run spanning two clusters. -/
theorem base_issue (reader : SavedReader) (keys : List (Nat × Nat)) (value item : JsonDatum)
    (ok : measuredSlices value = true) :
    baseIssue reader keys value item = baseIssue .spec keys value item := by
  simp only [baseIssue,text_edge reader _ _ ok,ruby_bases reader _ _ (haskellEdges (inputChars value)) _ _ _ (input_spans _ ok).1]

/-- Three separate measured clusters make the two-byte base invalid for mono ruby. -/
private def threeClusters (items : List JsonDatum) : JsonDatum :=
  .object [("source".toList,.text ['a','b','c']),("frame".toList,.text "full-em".toList),
    ("size".toList,.object [("inline".toList,.number 8),("block".toList,.number 8)]),
    ("clusters".toList,.array [
      .object [("range".toList,.array [.number 0,.number 1]),("advance".toList,.number 8)],
      .object [("range".toList,.array [.number 1,.number 2]),("advance".toList,.number 8)],
      .object [("range".toList,.array [.number 2,.number 3]),("advance".toList,.number 8)]]),
    ("line_extent".toList,.number 24),("constructs".toList,.array items)]

/-- The Rust ordinal test gives the same answer as exact interval membership. -/
private theorem base_issue_witness :
    baseIssue .rust [] (threeClusters [sharedRuby]) sharedRuby =
      baseIssue .spec [] (threeClusters [sharedRuby]) sharedRuby :=
  base_issue .rust _ _ _ (by decide +kernel)

/-- Recover the original list supplied to the paragraph builder. -/
def constructItems (value : JsonDatum) : List JsonDatum :=
  inputItems value "constructs"

/-- The paragraph and each construct have passed their separate field checks. -/
def constructDomain (document : Bool) (value : JsonDatum) : Bool :=
  measuredSlices value && (constructItems value).all (constructFields .spec document (inputChars value))

/-- A successful scan supplies each premise at its actual position in the check list. -/
private theorem checked_position (checks : List Bool) (valid : earliest checks = none)
    (test : Bool) (member : test ∈ checks) : test = true := by
  induction checks with
  | nil => contradiction
  | cons h tail ih =>
    cases h
    · contradiction
    rw [List.mem_cons] at member
    exact member.elim id (ih (by simpa [earliest] using valid))

/-- Optional arrays are either absent or entirely valid, including their last element. -/
private theorem checked_items (key : String) (value : JsonDatum) (test : SavedCheck)
    (ok : inputOverride (savedItems test) value key = true) :
    (inputItems value key).all test = true := by
  unfold inputOverride at ok
  unfold inputItems noteField
  cases h : noteMember key value with
  | none => rfl
  | some item =>
    rw [h] at ok
    cases item <;> try contradiction
    exact ok

/-- A successful paragraph decoder suffices for both ordered construct passes. -/
theorem construct_domain (style : SavedCheck) (document : Bool) (value kept : JsonDatum)
    (ok : paragraphFields .spec style document value = .ok kept) :
    constructDomain document kept = true := by
  unfold paragraphFields measuredCheck optionResult at ok
  split at ok
  · rename_i measured
    split at ok
    · rename_i optional
      cases ok
      simp only [measuredIssue,measured_priority] at measured
      apply Bool.and_eq_true_iff.mpr
      constructor
      · apply checked_position _ measured
        simp [measuredSlices]
      · have valid := checked_position _ optional
          (inputOverride (constructArray .spec document (inputChars value)) value "constructs")
          (by simp [optionChecks])
        have same : constructArray .spec document (inputChars value) =
            savedItems (constructFields .spec document (inputChars value)) := by
          funext item
          cases item <;> rfl
        rw [same] at valid
        exact checked_items _ _ _ valid
    · contradiction
  · contradiction

/-- A well-formed mono run reaches the builder even though its base spans two clusters. -/
private theorem construct_domain_witness : constructDomain true (threeClusters [sharedRuby]) = true :=
  construct_domain (readStyle .spec) true (threeClusters [sharedRuby]) _ (by rfl)

/-- The first failure is invariant under replacement by a check agreeing on all visited items. -/
private theorem first_issue (items : List JsonDatum) (left right : JsonDatum → Option String)
    (agree : ∀ item ∈ items, left item = right item) :
    items.findSome? left = items.findSome? right := by
  induction items with
  | nil => rfl
  | cons item tail ih =>
    have same := agree item (by simp)
    have later := ih (fun value h => agree value (List.mem_cons_of_mem _ h))
    simp only [List.findSome?_cons,same,later]

/-- Check keys first, all annotations second, and all bases last. -/
def constructIssue (reader : SavedReader) (keys : List (Nat × Nat)) (value : JsonDatum) : Option String :=
  let items := constructItems value
  (keyIssue reader keys value).orElse fun _ =>
    (items.findSome? (annotationIssue reader keys)).orElse fun _ =>
      items.findSome? (baseIssue reader keys value)

/-- A later annotation error precedes even the first invalid base in each implementation. -/
theorem construct_issue (reader : SavedReader) (keys : List (Nat × Nat)) (document : Bool) (value : JsonDatum)
    (valid : constructDomain document value = true) :
    constructIssue reader keys value = constructIssue .spec keys value := by
  obtain ⟨measured,fields⟩ := Bool.and_eq_true_iff.mp valid
  have annotations := first_issue (constructItems value) (annotationIssue reader keys) (annotationIssue .spec keys)
    (fun item h => annotation_issue reader keys document _ item (List.all_eq_true.mp fields item h))
  have bases := funext (fun item => base_issue reader keys value item measured)
  simp only [constructIssue,key_issue reader _ _ measured,annotations,bases]

/-- A single run passes the association checks and fails the mono check. -/
private theorem construct_issue_witness :
    constructIssue .racket [] (threeClusters [sharedRuby]) = constructIssue .spec [] (threeClusters [sharedRuby]) :=
  construct_issue .racket _ true _ (by decide +kernel)

/-- The second annotation is valid measured text with an empty run list. -/
private def noRuns : JsonDatum :=
  .object [("kind".toList,.text "ruby".toList),("range".toList,.array [.number 0,.number 1]),
    ("ruby_kind".toList,.text "group".toList),("annotation".toList,emptyAnnotation),("runs".toList,.array [])]

/-- Checking each base immediately after its reading would reverse the second diagnostic. -/
private theorem annotation_before_base :
    constructDomain true (threeClusters [sharedRuby,noRuns]) = true ∧
    constructIssue .spec [] (threeClusters [sharedRuby]) = some (rubyMessage 6) ∧
    constructIssue .spec [] (threeClusters [sharedRuby,noRuns]) = some (rubyMessage 0) := by
  decide +kernel

/-- The continuation sees the original decoded request and the successful field results. -/
def assignedDomain : BlockRequest → Prop
  | .paragraph value => ∃ source, wireDomain source = true ∧
    paragraphFields .spec (readStyle .spec) false source = .ok value
  | .document request frame blocks => wireDomain request = true ∧ readFrame .spec request = .ok frame ∧
    readBlocks .spec (paragraphFields .spec (readStyle .spec) true) frame frame.blocks = .ok blocks

/-- Subsequent stages need only agree on requests reached after field validation and style selection. -/
theorem assigned_domain (reader : SavedReader) (left right : StyledContent)
    (agree : ∀ n id request, assignedDomain request →
      left (blockStyles .spec request) n id request = right (blockStyles .spec request) n id request)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    assignedRun reader left chunks = assignedRun .spec right parts := by
  rw [assigned_run reader left chunks parts bytes]
  unfold assignedRun styleRun optionRun frameRun
  apply recorded_domain .spec _ _ _ parts parts rfl
  intro line version name fields valid
  unfold frameAnswer optionAnswer
  by_cases doc : (version == documentProtocol) = true
  · rw [ite_eq_left doc,ite_eq_left doc]
    cases h : readFrame .spec (.object fields) with
    | error => rfl
    | ok frame =>
      simp only [blockAnswer]
      cases input : readBlocks .spec (paragraphFields .spec (readStyle .spec) true) frame frame.blocks with
      | error => rfl
      | ok items => exact agree line name (.document _ frame items) ⟨valid,h,input⟩
  · rw [ite_eq_right doc,ite_eq_right doc]
    simp only [blockAnswer,paragraphChecker]
    cases input : paragraphFields .spec (readStyle .spec) false (.object fields) with
    | error => rfl
    | ok item => exact agree line name (.paragraph item) ⟨_,valid,input⟩

/-- A style error prevents entry into either continuation. -/
private theorem assigned_domain_witness :
    assignedRun .rust (fun _ => blockMarker) [badStyle] =
      assignedRun .spec (fun _ => blockMarker) [badStyle,[]] :=
  assigned_domain .rust _ _ (by intros; rfl) _ _ (by simp)

/-- A standalone paragraph reaches its construct checks immediately.
Documents must resolve the remaining references before checking the first base. -/
def standaloneChecks (reader : SavedReader) (keys : List (Nat × Nat)) (next : StyledContent) : StyledContent :=
  fun settings line id request =>
    match request with
    | .document .. => next settings line id request
    | .paragraph value =>
      match constructIssue reader keys value with
      | some reason => .inl reason
      | none => next settings line id request

/-- Keep key and association diagnostics separate from field errors with a line number. -/
def constructRun (reader : SavedReader) (keys : List (Nat × Nat)) (next : StyledContent) :
    List (List UInt8) → Transcript :=
  assignedRun reader (standaloneChecks reader keys next)

/-- The measurement hypotheses are consequences of actual input processing on every finite byte stream. -/
theorem construct_run (reader : SavedReader) (keys : List (Nat × Nat)) (next : StyledContent)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    constructRun reader keys next chunks = constructRun .spec keys next parts := by
  apply assigned_domain reader _ _ _ chunks parts bytes
  intro n id request ok
  cases request with
  | document => rfl
  | paragraph value =>
    obtain ⟨source,_,fields⟩ := ok
    simp only [standaloneChecks,construct_issue reader keys false value (construct_domain _ _ _ _ fields)]

/-- A two-character fixed-width measurement is not an Appendix A pair. -/
private def twoKeys : List UInt8 :=
  "{\"id\":\"p\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"protocol\":\"jlreq.conformance.paragraph/1\",\"request\":{\"source\":\"ab\",\"frame\":\"full-em\",\"size\":{\"inline\":8,\"block\":8},\"clusters\":[{\"range\":[0,2],\"advance\":8}],\"line_extent\":32,\"constructs\":[]}}\n".toUTF8.data.toList

/-- No placement answer follows the invalid fixed-frame cluster. -/
private theorem construct_run_witness :
    constructRun .ocaml [] (fun _ => blockMarker) [twoKeys,[]] =
      constructRun .spec [] (fun _ => blockMarker) [twoKeys] :=
  construct_run .ocaml _ _ _ _ (by simp)

/-- Six comparisons include standalone construct checks while document references use the continuation. -/
theorem construct_pairs (keys : List (Nat × Nat)) (next : StyledContent) (r h o k : List (List UInt8))
    (hsBytes : r.flatten = h.flatten) (mlBytes : r.flatten = o.flatten) (rkBytes : r.flatten = k.flatten) :
    sixTranscripts (constructRun .rust keys next r) (constructRun .haskell keys next h)
      (constructRun .ocaml keys next o) (constructRun .racket keys next k) := by
  rw [construct_run .rust _ _ r r rfl,construct_run .haskell _ _ h r hsBytes.symm,
    construct_run .ocaml _ _ o r mlBytes.symm,construct_run .racket _ _ k r rkBytes.symm]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- Empty chunks may surround the failed measurement. -/
private theorem construct_pairs_witness :
    sixTranscripts (constructRun .rust [] (fun _ => blockMarker) [twoKeys])
      (constructRun .haskell [] (fun _ => blockMarker) [[],twoKeys])
      (constructRun .ocaml [] (fun _ => blockMarker) [twoKeys,[]])
      (constructRun .racket [] (fun _ => blockMarker) [[],twoKeys,[]]) :=
  construct_pairs [] (fun _ => blockMarker) [twoKeys] [[],twoKeys] [twoKeys,[]] [[],twoKeys,[]]
    (by simp) (by simp) (by simp)

/-- The first invalid measurement ends the stream before a later malformed style is read. -/
private theorem key_diagnostic :
    constructRun .spec [] (fun _ => blockMarker) [twoKeys,badStyle] =
      ([],diagnostic "input.cluster-covers-multiple-keys: a non-proportional shaped cluster may cover only one Appendix A key",2) := by
  decide +kernel

/-- The decoded empty object carries a bounded source and a missing construct array. -/
private theorem option_domain_witness : optionDomain (.object []) :=
  option_domain (.object []) (by simp [wireDomain,boundedDatum,integerValues,uniqueKeys,keyCount])

end Jlreq.Wire
