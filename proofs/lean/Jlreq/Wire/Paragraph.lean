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
  "{\"protocol\":\"jlreq.conformance/1\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"id\":\"s\",\"request\":{\"source\":\"\",\"size\":{\"inline\":1,\"block\":1},\"frame\":\"full-em\",\"clusters\":[],\"line_extent\":8,\"style\":{\"kinsoku.level\":\"very-strict\",\"kinsoku.relaxation_mechanism\":\"matrix\"}}}\n".toUTF8.data.toList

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

end Jlreq.Wire
