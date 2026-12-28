-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Wire.Notes

/-!
# Reading illustrations and tables

The page supplies the default clearance for wrapping text around illustrations.
Table entries keep each data row and the total depth of each inseparable group.
The first malformed attachment stops the reader before name resolution.
-/

namespace Jlreq.Wire

/-- An identifier and its original target and byte are independent of the eventual placement. -/
structure AttachmentMark where
  /-- The identifier is unique only after the reference pass. -/
  id : String
  /-- The target must be a body paragraph. -/
  target : String
  /-- Offsets count bytes before text normalization. -/
  byte : Nat

/-- Both illustration and table readers validate the same closed mark. -/
def attachmentMark (reader : SavedReader) (value : JsonDatum) : Option AttachmentMark := do
  let id ← ruleString (noteField "id" value)
  guard (!id.isEmpty)
  let mark := noteField "anchor" value
  guard (savedMark reader mark)
  return ⟨id,noteName mark,noteNumber "offset" mark⟩

/-- Even a forward reference retains the original byte without consulting the body index. -/
theorem attachment_mark (reader : SavedReader) (value : JsonDatum) :
    attachmentMark reader value = attachmentMark .spec value := by
  simp only [attachmentMark,same_mark reader]

/-- The default illustration occupies a rectangle of nine by twelve units. -/
def anchoredPicture : JsonDatum :=
  .object [("id".toList,.text ['i']),("anchor".toList,.object
    [("block_id".toList,.text ['p']),("offset".toList,.number 3)]),
    ("size".toList,.object [("inline".toList,.number 9),("block".toList,.number 12)])]

/-- A nonzero target byte belongs to the reference. -/
private theorem attachment_mark_witness : attachmentMark .haskell anchoredPicture = attachmentMark .spec anchoredPicture :=
  attachment_mark .haskell anchoredPicture

/-- OCaml first reads a pair of nonnegative signed units and then requires a positive minimum. -/
def weightPair (reader : SavedReader) (a b : JsonDatum) : Bool :=
  match reader with
  | .ocaml =>
    savedMeasure .ocaml .extent a && savedMeasure .ocaml .extent b &&
    match a,b with
    | .number x,.number y => !decide (min x y ≤ 0)
    | _,_ => false
  | _ => savedMeasure reader .dimension a && savedMeasure reader .dimension b

/-- The two checks accept exactly the same positive ordered pair. -/
theorem weight_pair (reader : SavedReader) (a b : JsonDatum) :
    weightPair reader a b = weightPair .spec a b := by
  cases reader <;> simp only [weightPair,same_measure]
  rw [Bool.eq_iff_iff]
  simp only [Bool.and_eq_true,saved_units]
  cases a <;> cases b <;> simp [measureMinimum,Int.min_def] <;> split <;> omega

/-- A nonzero first weight does not make a zero second weight valid. -/
private theorem weight_pair_witness :
    weightPair .ocaml (.number 2) (.number 0) = weightPair .spec (.number 2) (.number 0) :=
  weight_pair .ocaml _ _

/-- Missing weights use the two-to-one threshold of Figures 276 through 279.
Any supplied value must be a pair. -/
def pictureWeights (reader : SavedReader) : Option JsonDatum → Option (Nat × Nat)
  | none => some (2,1)
  | some (.array [a,b]) => do
    guard (weightPair reader a b)
    return (← readOrdinal (some a),← readOrdinal (some b))
  | _ => none

/-- The ratio is not sorted or reduced during input. -/
theorem picture_weights (reader : SavedReader) (value : Option JsonDatum) :
    pictureWeights reader value = pictureWeights .spec value := by
  unfold pictureWeights
  simp only [weight_pair reader]

/-- The caller can require a different placement threshold. -/
private theorem picture_weights_witness :
    pictureWeights .rust (some (.array [.number 1,.number 3])) =
    pictureWeights .spec (some (.array [.number 1,.number 3])) :=
  picture_weights .rust _

/-- A wrap setting controls the edge, minimum clearance and remaining whole character cells. -/
structure WrapSettings where
  /-- The edge is logical, before vertical page projection. -/
  side : String
  /-- Use the body cell if the caller omits the gap. -/
  gap : Nat
  /-- Reserve at least the stated number of characters beside an illustration. -/
  least : Nat

/-- The page em is the fallback when the illustration does not supply a gap. -/
def wrapClearance (reader : SavedReader) (em : Nat) (gap : Option Nat) : Nat :=
  match reader with
  | .rust => gap.getD em
  | _ => match gap with | some width => width | none => em

/-- The Rust reader resolves the default clearance at input.
Other readers defer the same substitution until they have the page. -/
def wrapSettings (reader : SavedReader) (em : Nat) (value : JsonDatum) : Option WrapSettings := do
  guard (closedInput ["side","gap","minimum_cells"] value)
  let side ← ruleString (noteField "side" value)
  guard (["inline-start","inline-end"].contains side)
  let gap ← optionalUnit reader .extent value "gap"
  let least ← optionalUnit reader .dimension value "minimum_cells"
  let distance := wrapClearance reader em gap
  return ⟨side,distance,least.getD 9⟩

/-- Optional signed dimensions preserve absence and the full nonnegative extent range. -/
theorem attachment_unit (reader : SavedReader) (kind : SavedMeasure) (value : JsonDatum) (key : String) :
    optionalUnit reader kind value key = optionalUnit .spec kind value key := by
  simp only [optionalUnit,same_measure reader]

/-- The default edge accepts an explicit zero clearance. -/
def zeroClearance : JsonDatum :=
  .object [("side".toList,.text "inline-end".toList),("gap".toList,.number 0)]

/-- Zero is a valid explicit gap. -/
private theorem attachment_unit_witness :
    optionalUnit .ocaml .extent zeroClearance "gap" = optionalUnit .spec .extent zeroClearance "gap" :=
  attachment_unit .ocaml _ _ _

/-- Resolved clearances use the page em only for an omitted gap. -/
theorem wrap_settings (reader : SavedReader) (em : Nat) (value : JsonDatum) :
    wrapSettings reader em value = wrapSettings .spec em value := by
  have distance : wrapClearance reader em = wrapClearance .spec em := by
    funext gap
    cases reader <;> cases gap <;> rfl
  simp only [wrapSettings,attachment_unit reader,distance]

/-- A zero gap cannot be silently replaced by an em. -/
private theorem wrap_settings_witness : wrapSettings .rust 8 zeroClearance = wrapSettings .spec 8 zeroClearance :=
  wrap_settings .rust 8 zeroClearance

/-- A measured illustration keeps its dimensions before any attempt to fit it into a column. -/
structure PreparedPicture where
  /-- A body mark is checked only after the table array. -/
  mark : AttachmentMark
  /-- The extent follows the direction of the line. -/
  inline : Nat
  /-- The block extent is perpendicular to the line. -/
  depth : Nat
  /-- The first and second weights govern the inside and outside parts respectively. -/
  weights : Nat × Nat
  /-- An absent setting places the figure between lines. -/
  wrap : Option WrapSettings

/-- Check the optional wrapping object only when the key is present. -/
def pictureWrap (reader : SavedReader) (em : Nat) (value : JsonDatum) : Option (Option WrapSettings) :=
  match noteMember "wrap" value with
  | none => some none
  | some settings => (wrapSettings reader em settings).map some

/-- A weight or clearance error invalidates the whole illustration.
The wrapper gives it a single diagnostic. -/
def readPicture (reader : SavedReader) (em : Nat) (value : JsonDatum) : Option PreparedPicture := do
  guard (closedInput ["id","anchor","size","weight","wrap"] value)
  let mark ← attachmentMark reader value
  let size := noteField "size" value
  guard (savedSize reader size)
  let weights ← pictureWeights reader (noteMember "weight" value)
  let wrap ← pictureWrap reader em value
  return ⟨mark,noteNumber "inline" size,noteNumber "block" size,weights,wrap⟩

/-- All measurements and defaults belong to the same attachment. -/
theorem read_picture (reader : SavedReader) (em : Nat) (value : JsonDatum) :
    readPicture reader em value = readPicture .spec em value := by
  have dimensions : savedSize reader = savedSize .spec := by
    unfold savedSize
    rw [same_measure reader]
    funext input
    exact saved_fields _ _ _ (by decide)
  simp only [readPicture,attachment_mark reader,dimensions,picture_weights reader,pictureWrap,wrap_settings reader]

/-- The accepted default picture contains a nonempty identifier and two positive dimensions. -/
private theorem read_picture_witness : readPicture .racket 8 anchoredPicture = readPicture .spec 8 anchoredPicture :=
  read_picture .racket 8 anchoredPicture

/-- Keep the inside weight first and preserve both default and explicit wrap clearances. -/
private theorem picture_defaults :
    readPicture .spec 8 anchoredPicture = some ⟨⟨"i","p",3⟩,9,12,(2,1),none⟩ ∧
    pictureWeights .ocaml (some (.array [.number 2,.number 0])) = none ∧
    pictureWeights .haskell (some (.array [.number 1,.number 2])) = some (1,2) ∧
    wrapSettings .rust 8 zeroClearance = some ⟨"inline-end",0,9⟩ ∧
    wrapSettings .spec 8 (.object [("side".toList,.text "inline-start".toList)]) = some ⟨"inline-start",8,9⟩ := by
  exact ⟨rfl,rfl,rfl,rfl,rfl⟩

/-- Read one signed positive row extent without converting invalid signs to zero. -/
def rowDepth (reader : SavedReader) (value : JsonDatum) : Option Nat := do
  guard (savedMeasure reader .dimension value)
  readOrdinal (some value)

/-- Admitted depths are positive and fit a signed 32-bit unit. -/
theorem row_depth (reader : SavedReader) (value : JsonDatum) (depth : Nat) :
    rowDepth reader value = some depth ↔
      value = .number depth ∧ 0 < depth ∧ depth ≤ 2147483647 := by
  simp only [rowDepth,bind,Option.bind_eq_some_iff]
  cases value <;> simp [guard,readOrdinal]
  rw [saved_units]
  simp [measureMinimum]
  omega

/-- A one-unit table row is legal. -/
private theorem row_depth_witness :
    rowDepth .haskell (.number 1) = some 1 ↔
      JsonDatum.number 1 = .number (1 : Nat) ∧ 0 < (1 : Nat) ∧ (1 : Nat) ≤ 2147483647 :=
  row_depth .haskell (.number 1) 1

/-- Missing groups supply an empty list, while a present group must be a typed array. -/
def tableGroup (reader : SavedReader) : Option JsonDatum → Option (List Nat)
  | none => some []
  | some (.array values) => values.mapM (rowDepth reader)
  | _ => none

/-- Preserve every positive depth, including two consecutive rows of equal size. -/
theorem table_group (reader : SavedReader) (value : Option JsonDatum) :
    tableGroup reader value = tableGroup .spec value := by
  have depths : rowDepth reader = rowDepth .spec := by
    funext item
    simp only [rowDepth,same_measure reader]
  simp only [tableGroup,depths]

/-- The rows remain separate even at the same depth. -/
private theorem table_group_witness :
    tableGroup .racket (some (.array [.number 7,.number 7])) =
    tableGroup .spec (some (.array [.number 7,.number 7])) :=
  table_group .racket _

/-- Haskell requires the data field before checking that its list is nonempty. -/
def dataRows (reader : SavedReader) (value : Option JsonDatum) : Option (List Nat) := do
  if (reader matches .haskell) && value.isNone then return ← none
  let rows ← tableGroup reader value
  guard (!rows.isEmpty)
  return rows

/-- Absence and an empty list both fail for data, independently of optional caption and header groups. -/
theorem data_rows (reader : SavedReader) (value : Option JsonDatum) :
    dataRows reader value = dataRows .spec value := by
  cases value with
  | none => cases reader <;> rfl
  | some values => simp [dataRows,table_group reader]

/-- The data list is required. -/
private theorem data_rows_witness : dataRows .haskell none = dataRows .spec none :=
  data_rows .haskell none

/-- A caption or header stays indivisible.
The OCaml parser folds left and the Rust adapter retains the constituent rows until placement. -/
def groupDepth (reader : SavedReader) (rows : List Nat) : Nat :=
  match reader with
  | .ocaml => rows.foldl Nat.add 0
  | .rust => rows.foldr Nat.add 0
  | _ => rows.sum

/-- Keeping positive rows together and summing their heights gives the same total in either direction. -/
theorem group_depth (reader : SavedReader) (rows : List Nat) :
    groupDepth reader rows = groupDepth .spec rows := by
  have left : ∀ n, rows.foldl Nat.add n = n + rows.sum := by
    induction rows with
    | nil => intro n; simp
    | cons d rest ih => intro n; simp [ih,Nat.add_assoc]
  have right : rows.foldr Nat.add 0 = rows.sum := by
    clear left
    induction rows <;> simp_all
  cases reader <;> simp [groupDepth,left,right]

/-- A header group may contain unequal depths. -/
private theorem group_depth_witness : groupDepth .ocaml [3,2] = groupDepth .spec [3,2] :=
  group_depth .ocaml [3,2]

/-- The native caption fold never needs more than a signed 63-bit integer on a single protocol line. -/
theorem group_sum_bound (reader : SavedReader) (values : List JsonDatum) (depths : List Nat)
    (read : tableGroup reader (some (.array values)) = some depths) (count : values.length ≤ 1048576) :
    groupDepth reader depths ≤ 2251799812636672 := by
  rw [group_depth]
  change depths.sum ≤ _
  have bound : ∀ (items : List JsonDatum) (rows : List Nat),
      items.mapM (rowDepth reader) = some rows → rows.sum ≤ items.length * 2147483647 := by
    intro items
    induction items with
    | nil =>
      intro rows parsed
      simp [List.mapM_nil,pure] at parsed
      subst rows
      simp
    | cons item rest ih =>
      intro rows parsed
      simp only [List.mapM_cons,bind,Option.bind_eq_some_iff,pure,Option.some.injEq] at parsed
      obtain ⟨value,h,tail,t,rfl⟩ := parsed
      have one := ((row_depth reader item value).mp h).2.2
      have later := ih _ t
      simp only [List.sum_cons,List.length_cons]
      omega
  have limit := bound values depths read
  omega

/-- The upper signed unit remains valid in the last row. -/
private theorem group_sum_bound_witness :
    groupDepth .ocaml [1,2147483647] ≤ 2251799812636672 :=
  group_sum_bound .ocaml [.number 1,.number 2147483647] _ rfl (by decide)

/-- Only the second literal in a table policy activates the override. -/
def tableChoice (reader : SavedReader) (value : JsonDatum) (key normal extra : String) : Option Bool :=
  match noteMember key value with
  | none => some false
  | some field => do
    let selected ← ruleString field
    match reader with
    | .ocaml | .haskell =>
      if selected == normal then return false
      if selected == extra then return true
      none
    | _ =>
      guard (selected == normal || selected == extra)
      return selected == extra

/-- Two distinct alternatives exclude a third string and keep the default false. -/
theorem table_choice (reader : SavedReader) (value : JsonDatum) (key normal extra : String)
    (distinct : normal ≠ extra) :
    tableChoice reader value key normal extra = tableChoice .spec value key normal extra := by
  unfold tableChoice
  cases noteMember key value with
  | none => rfl
  | some field =>
    simp only [bind,Option.bind]
    cases ruleString field with
    | none => rfl
    | some name =>
      by_cases d : name = normal
      · subst name
        cases reader <;> simp [distinct,guard,pure]
      · by_cases e : name = extra <;> cases reader <;> simp [d,e,guard,pure] <;>
          first | exact Ne.symm distinct | rfl

/-- A small table requests repeated headers and a rule at both edges of each split. -/
def anchoredTable : JsonDatum :=
  .object [("id".toList,.text ['t']),("anchor".toList,.object
    [("block_id".toList,.text ['p']),("offset".toList,.number 0)]),
    ("inline".toList,.number 8),("rows".toList,.array [.number 9,.number 7]),
    ("caption".toList,.array [.number 5,.number 1]),("header".toList,.array [.number 2,.number 3]),
    ("gap".toList,.number 0),("repeat_header".toList,.text "every".toList),("split_rule".toList,.text "both".toList)]

/-- The explicit override is distinct from the page-dependent default. -/
private theorem table_choice_witness :
    tableChoice .ocaml anchoredTable "repeat_header" "page" "every" =
      tableChoice .spec anchoredTable "repeat_header" "page" "every" :=
  table_choice .ocaml anchoredTable "repeat_header" "page" "every" (by decide)

/-- A measured table retains the two indivisible groups and the individual rows of the data body. -/
structure PreparedTable where
  /-- The table uses the byte offset of the original reference. -/
  mark : AttachmentMark
  /-- The inline extent must fit the page at layout time. -/
  inline : Nat
  /-- Sum of the caption lines on the first fragment. -/
  caption : Nat
  /-- Sum of header rows when the fragment needs a header. -/
  header : Nat
  /-- Rows can be split only at their boundaries. -/
  rows : List Nat
  /-- An omitted gap inherits the page setting at placement. -/
  gap : Option Nat
  /-- Repeat the header even on an odd vertical continuation page. -/
  every : Bool
  /-- Show both rules on an internal split. -/
  both : Bool

/-- The Rust adapter reads the optional groups after the data rows.
All of the fields share the same table diagnostic. -/
def tableParts (reader : SavedReader) (value : JsonDatum) : Option (Nat × Nat × List Nat) :=
  let rows := dataRows reader (noteMember "rows" value)
  let caption := tableGroup reader (noteMember "caption" value)
  let header := tableGroup reader (noteMember "header" value)
  let total := groupDepth reader
  match reader with
  | .rust | .racket => do
    let body ← rows
    let title ← caption
    let heads ← header
    return (total title,total heads,body)
  | _ => do
    let title ← caption
    let heads ← header
    let body ← rows
    return (total title,total heads,body)

/-- Different orders of reading groups cannot change the returned dimensions or admit an incomplete table. -/
theorem table_parts (reader : SavedReader) (value : JsonDatum) :
    tableParts reader value = tableParts .spec value := by
  have depth := funext (group_depth reader)
  simp only [tableParts,depth,data_rows reader,table_group reader]
  cases dataRows .spec (noteMember "rows" value) <;>
    cases tableGroup .spec (noteMember "caption" value) <;>
    cases tableGroup .spec (noteMember "header" value) <;> cases reader <;> rfl

/-- Both caption and header are present. -/
private theorem table_parts_witness : tableParts .rust anchoredTable = tableParts .spec anchoredTable :=
  table_parts .rust anchoredTable

/-- Keep the explicit split policy and the gap with the measured groups. -/
def readTable (reader : SavedReader) (value : JsonDatum) : Option PreparedTable := do
  guard (closedInput ["id","anchor","inline","rows","caption","header","gap","repeat_header","split_rule"] value)
  let mark ← attachmentMark reader value
  let width ← rowDepth reader (noteField "inline" value)
  let (caption,header,rows) ← tableParts reader value
  let gap ← optionalUnit reader .extent value "gap"
  let every ← tableChoice reader value "repeat_header" "page" "every"
  let both ← tableChoice reader value "split_rule" "continuation" "both"
  return ⟨mark,width,caption,header,rows,gap,every,both⟩

/-- All four input paths preserve every row and both independent choices. -/
theorem read_table (reader : SavedReader) (value : JsonDatum) :
    readTable reader value = readTable .spec value := by
  simp only [readTable,attachment_mark reader,rowDepth,same_measure reader,table_parts reader,attachment_unit reader,
    table_choice reader _ _ "page" "every" (by decide),
    table_choice reader _ _ "continuation" "both" (by decide)]

/-- Both independent overrides can be active together. -/
private theorem read_table_witness : readTable .ocaml anchoredTable = readTable .spec anchoredTable :=
  read_table .ocaml anchoredTable

/-- The distinct groups and their explicit policy settings have fixed observed values. -/
private theorem table_settings_example :
    readTable .spec anchoredTable = some ⟨⟨"t","p",0⟩,8,6,5,[9,7],some 0,true,true⟩ ∧
    dataRows .rust (some (.array [])) = none ∧ tableGroup .racket none = some [] ∧
    tableGroup .spec (some (.array [.number 2147483648])) = none := by
  exact ⟨rfl,rfl,rfl,rfl⟩

/-- Check the page requirement before a nonempty array in Haskell and at the first element elsewhere. -/
def pagedList {α : Type} (reader : SavedReader) (page : Bool) (missing invalid : String)
    (read : JsonDatum → Option α) (items : List JsonDatum) : Except String (List α) :=
  let parse := fun value => match read value with
    | none => Except.error invalid
    | some result => Except.ok result
  match reader with
  | .haskell =>
    if items.isEmpty || page then readAttachments parse items else .error missing
  | _ => readAttachments (fun value => if page then parse value else .error missing) items

/-- Missing pages are errors only for nonempty arrays.
Neither the first item nor later fields can mask that error. -/
theorem paged_list {α : Type} (reader : SavedReader) (page : Bool) (missing invalid : String)
    (read : JsonDatum → Option α) (items : List JsonDatum) :
    pagedList reader page missing invalid read items = pagedList .spec page missing invalid read items := by
  cases reader <;> cases items <;> cases page <;> rfl

/-- A nonempty array cannot be attached to a continuous document. -/
private theorem paged_list_witness :
    pagedList .haskell false "page" "fields" (readTable .haskell) [anchoredTable] =
      pagedList .spec false "page" "fields" (readTable .haskell) [anchoredTable] :=
  paged_list .haskell _ _ _ _ _

/-- The type of the illustration array is checked before the page requirement. -/
def documentPictures (reader : SavedReader) (request : JsonDatum) (frame : DocumentFrame) :
    Except String (List PreparedPicture) := do
  let items ← documentItems "illustrations" request
  let em := gridBodyCell (noteField "page" request)
  pagedList reader (notePage frame).isSome "an illustration requires a page" "invalid illustration"
    (readPicture reader em) items

/-- The same rule applies independently to the later table array. -/
def documentTables (reader : SavedReader) (request : JsonDatum) (frame : DocumentFrame) :
    Except String (List PreparedTable) := do
  let items ← documentItems "tables" request
  pagedList reader (notePage frame).isSome "a table requires a page" "invalid table" (readTable reader) items

/-- The complete set of measured attachments is available before reference checks. -/
structure Attachments where
  /-- The order of marks within each array is significant. -/
  notes : List PreparedNote
  /-- The request may interleave the target positions of these pictures. -/
  pictures : List PreparedPicture
  /-- The sizes of all tables are known before validating body references. -/
  tables : List PreparedTable

/-- Preserve all notes, then read illustrations and finally tables. -/
def readAttachmentsAfterNotes (reader : SavedReader) (notes : List PreparedNote) (request : JsonDatum)
    (frame : DocumentFrame) : Except String Attachments := do
  let pictures ← documentPictures reader request frame
  let tables ← documentTables reader request frame
  return ⟨notes,pictures,tables⟩

/-- Order and error priority are independent of the evaluation order within one attachment. -/
theorem attachments_after_notes (reader : SavedReader) (notes : List PreparedNote) (request : JsonDatum)
    (frame : DocumentFrame) :
    readAttachmentsAfterNotes reader notes request frame = readAttachmentsAfterNotes .spec notes request frame := by
  have pictures : readPicture reader = readPicture .spec := funext fun em => funext (read_picture reader em)
  have tables : readTable reader = readTable .spec := funext (read_table reader)
  simp only [readAttachmentsAfterNotes,documentPictures,documentTables,paged_list reader,pictures,tables]

/-- Both arrays are populated in the witness. -/
def attachedRequest : JsonDatum :=
  .object [("illustrations".toList,.array [anchoredPicture]),("tables".toList,.array [anchoredTable])]

/-- Different attachments may name the same body block. -/
private theorem attachments_after_notes_witness :
    readAttachmentsAfterNotes .ocaml [] attachedRequest noteFrame =
      readAttachmentsAfterNotes .spec [] attachedRequest noteFrame :=
  attachments_after_notes .ocaml [] _ _

/-- The field order determines the diagnostic on a continuous document. -/
private theorem attachment_order :
    documentPictures .haskell (.object [("illustrations".toList,.null)]) sampleFrame = .error "invalid illustrations" ∧
    documentPictures .ocaml attachedRequest sampleFrame = .error "an illustration requires a page" ∧
    documentTables .racket attachedRequest sampleFrame = .error "a table requires a page" ∧
    readAttachmentsAfterNotes .rust []
      (.object [("illustrations".toList,.array [.null]),("tables".toList,.null)]) noteFrame =
      .error "invalid illustration" := by
  exact ⟨rfl,rfl,rfl,rfl⟩

/-- All measured attachments are available to the reference checker. -/
abbrev AttachmentContent := Attachments → StyledContent

/-- Standalone paragraphs carry no attachments.
The document path checks both arrays before resolving references. -/
def attachmentAnswer (reader : SavedReader) (next : AttachmentContent) : NoteContent :=
  fun notes styles line id input =>
    match input with
    | .paragraph _ => next ⟨notes,[],[]⟩ styles line id input
    | .document request frame _ =>
      match readAttachmentsAfterNotes reader notes request frame with
      | .error reason => .inl (lineReason line reason)
      | .ok assets => next assets styles line id input

/-- Read a finite stream up to the first reference check. -/
def attachmentRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (next : AttachmentContent) : List (List UInt8) → Transcript :=
  noteRun reader rows width ideograph (attachmentAnswer reader next)

/-- A horizontal page with a wrapped figure and a split policy at the same body mark. -/
def attachmentMessage : List UInt8 :=
  ("{\"id\":\"d\",\"protocol\":\"jlreq.conformance.document/1\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"request\":{\"writing_mode\":\"horizontal-tb\",\"page\":{\"em\":8,\"characters_per_line\":4,\"lines_per_column\":12,\"columns\":1,\"line_gap\":3,\"column_gap\":0}," ++
   "\"blocks\":[{\"kind\":\"paragraph\",\"id\":\"p\"," ++
   "\"text\":{\"source\":\"日\",\"size\":{\"inline\":8,\"block\":8},\"frame\":\"full-em\",\"clusters\":[{\"range\":[0,3],\"advance\":8}]}}],\"notes\":[]," ++
   "\"illustrations\":[{\"id\":\"i\",\"size\":{\"inline\":9,\"block\":12}," ++
   "\"anchor\":{\"block_id\":\"p\",\"offset\":0},\"wrap\":{\"side\":\"inline-end\"}}]," ++
   "\"tables\":[{\"id\":\"t\",\"inline\":8,\"rows\":[9,7]," ++
   "\"anchor\":{\"block_id\":\"p\",\"offset\":0},\"header\":[2,3],\"caption\":[5,1],\"gap\":0,\"repeat_header\":\"every\",\"split_rule\":\"both\"}]}}\n").toUTF8.data.toList

/-- Arbitrary input splits yield the same attachments or the same first diagnostic. -/
theorem attachment_run (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (next : AttachmentContent)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    attachmentRun reader rows width ideograph next chunks =
      attachmentRun .spec rows width (fun _ => false) next parts := by
  apply note_domain reader rows checked _ _ _ _ _ chunks parts bytes
  intro notes line id request valid
  cases request with
  | paragraph => rfl
  | document body frame blocks =>
    simp only [attachmentAnswer,attachments_after_notes reader]

/-- A split in the middle of the page settings leaves both attachments intact. -/
private theorem attachment_run_witness :
    attachmentRun .racket [] (fun _ => none) (fun _ => false) (fun _ _ => blockMarker)
      [attachmentMessage.take 117,attachmentMessage.drop 117] =
    attachmentRun .spec [] (fun _ => none) (fun _ => false) (fun _ _ => blockMarker) [attachmentMessage] :=
  attachment_run .racket [] (by decide) _ _ _ _ _ (by simp)

/-- All six pairs preserve the terminal outcome and earlier records through the last table. -/
theorem attachment_pairs (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool)
    (next : AttachmentContent) (r h o k : List (List UInt8))
    (hsBytes : r.flatten = h.flatten) (mlBytes : r.flatten = o.flatten) (rkBytes : r.flatten = k.flatten) :
    sixTranscripts (attachmentRun .rust rows width ideograph next r)
      (attachmentRun .haskell rows width ideograph next h)
      (attachmentRun .ocaml rows width ideograph next o)
      (attachmentRun .racket rows width ideograph next k) := by
  rw [attachment_run .rust rows checked _ _ _ r r rfl,attachment_run .haskell rows checked _ _ _ h r hsBytes.symm,
    attachment_run .ocaml rows checked _ _ _ o r mlBytes.symm,attachment_run .racket rows checked _ _ _ k r rkBytes.symm]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- The picture and table span different chunks in the four readers. -/
private theorem attachment_pairs_witness :
    sixTranscripts (attachmentRun .rust [] (fun _ => some '=') (fun _ => false)
      (fun _ _ => blockMarker) [attachmentMessage])
      (attachmentRun .haskell [] (fun _ => some '=') (fun _ => false)
      (fun _ _ => blockMarker) [attachmentMessage.take 17,attachmentMessage.drop 17])
      (attachmentRun .ocaml [] (fun _ => some '=') (fun _ => false)
      (fun _ _ => blockMarker) [attachmentMessage,[]])
      (attachmentRun .racket [] (fun _ => some '=') (fun _ => false)
      (fun _ _ => blockMarker) [[],attachmentMessage]) :=
  attachment_pairs [] (by decide) (fun _ => some '=') (fun _ => false)
    (fun _ _ => blockMarker) [attachmentMessage] [attachmentMessage.take 17,attachmentMessage.drop 17]
    [attachmentMessage,[]] [[],attachmentMessage] (by simp) (by simp) (by simp)

/-- Every accepted attachment comes from a checked request. -/
def attachmentDomain (assets : Attachments) (request : BlockRequest) : Prop :=
  noteDomain assets.notes request ∧ match request with
  | .paragraph _ => assets.pictures = [] ∧ assets.tables = []
  | .document body frame _ => readAttachmentsAfterNotes .spec assets.notes body frame = .ok assets

/-- Restrict later reasoning to the input returned after all three arrays have passed validation. -/
theorem attachment_domain (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (left right : AttachmentContent)
    (agree : ∀ assets line id request, attachmentDomain assets request →
      left assets (blockStyles .spec request) line id request = right assets (blockStyles .spec request) line id request)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    attachmentRun reader rows width ideograph left chunks =
      attachmentRun .spec rows width (fun _ => false) right parts := by
  apply note_domain reader rows checked _ _ _ _ _ chunks parts bytes
  intro notes line id request valid
  cases request with
  | paragraph value => exact agree ⟨notes,[],[]⟩ line id (.paragraph value) ⟨valid,rfl,rfl⟩
  | document body frame blocks =>
    simp only [attachmentAnswer,attachments_after_notes reader]
    simp only [readAttachmentsAfterNotes,bind,Except.bind]
    cases h : documentPictures .spec body frame with
    | error => rfl
    | ok pictures =>
      cases t : documentTables .spec body frame with
      | error => rfl
      | ok tables =>
        apply agree ⟨notes,pictures,tables⟩ line id (.document body frame blocks)
        exact ⟨valid,by simp only [readAttachmentsAfterNotes,bind,Except.bind,h,t,pure,Except.pure]⟩

/-- An empty input chunk can move across the attachment message. -/
private theorem attachment_domain_witness :
    attachmentRun .ocaml [] (fun _ => none) (fun _ => true) (fun _ _ => blockMarker) [[],attachmentMessage] =
      attachmentRun .spec [] (fun _ => none) (fun _ => false) (fun _ _ => blockMarker) [attachmentMessage,[]] :=
  attachment_domain .ocaml [] (by decide) _ _ _ _ (by intros; rfl) _ _ (by simp)

/-- An invalid table supplies the line diagnostic before reference resolution. -/
private theorem attachment_line_diagnostic :
    attachmentAnswer .rust (fun _ _ => blockMarker) [] [] 5 "d"
      (.document (.object [("tables".toList,.null)]) noteFrame []) = .inl "line 5: invalid tables" := by
  rfl

end Jlreq.Wire
