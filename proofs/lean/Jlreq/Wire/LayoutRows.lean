-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Wire.Continuous

/-!
# Paragraph output

Each complete paragraph supplies the positions, attachments, trims and warnings in source order.
The output functions accept cluster origins, present warning ranges and the three paragraph warning codes.
The proof covers the coordinate conversions and both forms of unpaginated output.
The placement engine and paginated response remain explicit parameters.
-/

namespace Jlreq.Wire

/-- Sizes enter Racket already bounded.
OCaml narrows the depth at serialization time.
Rust stores every coordinate in a signed layout unit. -/
inductive OutputMeasure where
  /-- Inline and block offsets, advances, trim amounts and line widths. -/
  | coordinate
  /-- The block extent of a line. -/
  | depth
  /-- A dimension of a measured character. -/
  | size

/-- Convert a wide composition value to the nearest signed 32-bit unit. -/
def outputLimit (value : Int) : Int :=
  if value < -2147483648 then -2147483648 else if value > 2147483647 then 2147483647 else value

/-- The input contract of the output functions specifies which fields are already narrow. -/
def storedUnit (reader : SavedReader) (field : OutputMeasure) (value : Int) : Int :=
  match reader,field with
  | .rust,_ | .ocaml,.coordinate | .ocaml,.size | .racket,.size => outputLimit value
  | _,_ => value

/-- Read a coordinate from the native record and apply the conversions at the output call. -/
def writeUnit (reader : SavedReader) (field : OutputMeasure) (value : Int) : JsonDatum :=
  let raw := storedUnit reader field value
  .number (match reader,field with
    | .haskell,_ => max (-2147483648) (min 2147483647 raw)
    | .racket,.coordinate | .racket,.depth | .ocaml,.depth => outputLimit raw
    | .spec,_ => outputLimit value
    | _,_ => raw)

/-- Clamping intermediate units and clamping at output agree even outside the signed range. -/
theorem write_unit (reader : SavedReader) (field : OutputMeasure) (value : Int) :
    writeUnit reader field value = writeUnit .spec field value := by
  have bounds : max (-2147483648) (min 2147483647 value) = outputLimit value := by
    unfold outputLimit
    split
    · omega
    · split <;> omega
  cases reader <;> cases field <;> simp [writeUnit,storedUnit,bounds]

/-- A line can have greater depth than one measured character. -/
private theorem write_unit_witness : writeUnit .haskell .depth 2147483648 = writeUnit .spec .depth 2147483648 :=
  write_unit _ _ _

/-- The public frame domain has three variants. -/
inductive RowFrame where
  /-- A square frame. -/
  | full
  /-- A proportional frame. -/
  | proportional
  /-- A half-width frame. -/
  | half

/-- The coordinate transform used when drawing the item. -/
inductive RowTransform where
  /-- Preserve the native axes. -/
  | identity
  /-- Turn the axes clockwise. -/
  | clockwise
  /-- Set a horizontal group within a vertical line. -/
  | upright

/-- Racket falls back to the half-width label after the two explicit frames. -/
def frameLabel (reader : SavedReader) (frame : RowFrame) : JsonDatum :=
  .text (match reader,frame with
    | .racket,.full => "full-em"
    | .racket,.proportional => "proportional"
    | .racket,_ => "half-em"
    | _,.full => "full-em"
    | _,.proportional => "proportional"
    | _,.half => "half-em").toList

/-- The identity case is the default arm of the Racket transform writer. -/
def transformLabel (reader : SavedReader) (transform : RowTransform) : JsonDatum :=
  .text (match reader,transform with
    | .racket,.clockwise => "rotate-clockwise"
    | .racket,.upright => "tate-chu-yoko"
    | .racket,_ => "identity"
    | _,.identity => "identity"
    | _,.clockwise => "rotate-clockwise"
    | _,.upright => "tate-chu-yoko").toList

/-- Each item records the direction of its own axes. -/
def axisLabel (reader : SavedReader) (vertical : Bool) : JsonDatum :=
  .text (match reader with
    | .racket => if vertical then "vertical-rl" else "horizontal-tb"
    | _ => if !vertical then "horizontal-tb" else "vertical-rl").toList

/-- All frame, transform and mode combinations retain their labels. -/
theorem output_labels (reader : SavedReader) (frame : RowFrame) (turn : RowTransform) (vertical : Bool) :
    frameLabel reader frame = frameLabel .spec frame ∧ transformLabel reader turn = transformLabel .spec turn ∧
    axisLabel reader vertical = axisLabel .spec vertical := by
  refine ⟨?_,?_,?_⟩
  · cases reader <;> cases frame <;> rfl
  · cases reader <;> cases turn <;> rfl
  · cases reader <;> cases vertical <;> rfl

/-- The item has its own horizontal writing mode inside the surrounding vertical line. -/
private theorem output_labels_witness :
    frameLabel .racket .half = frameLabel .spec .half ∧
    transformLabel .racket .upright = transformLabel .spec .upright ∧
    axisLabel .racket false = axisLabel .spec false :=
  output_labels _ _ _ _

/-- The coordinates shared by a positioned cluster and a construct attachment. -/
structure RowBox where
  /-- The byte endpoints of the covered text. -/
  range : Nat × Nat
  /-- The distance along the line. -/
  along : Int
  /-- The distance along the block axis. -/
  across : Int
  /-- The advance used by the next item. -/
  advance : Int
  /-- The inline and block extents of the measured cell. -/
  size : Int × Int
  /-- The item's own writing mode. -/
  vertical : Bool
  /-- The coordinate transformation applied to the item. -/
  turn : RowTransform

/-- Cluster placements use the source ordinal.
Construct decorations use a separate attachment array. -/
structure OutputCluster where
  /-- The cluster index in the input paragraph. -/
  ordinal : Nat
  /-- The per-cluster measurements. -/
  box : RowBox
  /-- The source character frame. -/
  frame : RowFrame

/-- A positioned item linked to a construct. -/
structure OutputAttachment where
  /-- The input construct index. -/
  construct : Nat
  /-- The per-attachment measurements. -/
  box : RowBox
  /-- The optional emphasis symbol. -/
  symbol : Option Char

/-- One removal from a character frame. -/
structure OutputTrim where
  /-- The input cluster index. -/
  ordinal : Nat
  /-- The signed amount of space removed. -/
  amount : Int
  /-- The side from which the space was removed. -/
  before : Bool
  /-- The governing clause identifier. -/
  rule : String

/-- A rectangular character on the second base cluster. -/
def rowBoxExample : RowBox := ⟨(3,6),8,-1,4,(4,8),false,.upright⟩

/-- The direction of the dimensions is independent of the writing mode. -/
def outputDimensions (reader : SavedReader) (size : Int × Int) : JsonDatum :=
  .object [("inline".toList,writeUnit reader .size size.1),("block".toList,writeUnit reader .size size.2)]

/-- Every item reports the size actually supplied to the positioning step. -/
theorem output_dimensions (reader : SavedReader) (size : Int × Int) :
    outputDimensions reader size = outputDimensions .spec size := by
  simp only [outputDimensions,write_unit reader]

/-- Unequal extents make an axis swap observable. -/
private theorem output_dimensions_witness :
    outputDimensions .rust (4,8) = outputDimensions .spec (4,8) :=
  output_dimensions _ _

/-- A placement or attachment shares the same first five geometric fields. -/
def boxFields (reader : SavedReader) (box : RowBox) : List (List Char × JsonDatum) :=
  [("range".toList,rangeReply box.range),("inline".toList,writeUnit reader .coordinate box.along),
   ("block".toList,writeUnit reader .coordinate box.across),("advance".toList,writeUnit reader .coordinate box.advance),
   ("size".toList,outputDimensions reader box.size)]

/-- The item determines both labels. -/
def axisFields (reader : SavedReader) (box : RowBox) : List (List Char × JsonDatum) :=
  [("writing_mode".toList,axisLabel reader box.vertical),("transform".toList,transformLabel reader box.turn)]

/-- The same range, offsets, advance, dimensions and orientation are written for each item. -/
theorem output_box (reader : SavedReader) (box : RowBox) :
    boxFields reader box = boxFields .spec box ∧ axisFields reader box = axisFields .spec box := by
  obtain ⟨_,turn,axis⟩ := output_labels reader .full box.turn box.vertical
  simp only [boxFields,axisFields,write_unit reader,output_dimensions reader,turn,axis,and_self]

/-- A shifted cell with its own axes exercises both groups of fields. -/
private theorem output_box_witness :
    boxFields .ocaml rowBoxExample = boxFields .spec rowBoxExample ∧
    axisFields .ocaml rowBoxExample = axisFields .spec rowBoxExample :=
  output_box _ _

/-- The origin is a cluster ordinal for every placement in the paragraph output domain. -/
def outputCluster (reader : SavedReader) (item : OutputCluster) : JsonDatum :=
  let origin := JsonDatum.object [("cluster".toList,.number item.ordinal)]
  .object ([("origin".toList,origin)] ++ boxFields reader item.box ++
    [("frame".toList,frameLabel reader item.frame)] ++ axisFields reader item.box)

/-- Every cluster retains its origin, measurements, frame and orientation. -/
theorem output_cluster (reader : SavedReader) (item : OutputCluster) :
    outputCluster reader item = outputCluster .spec item := by
  obtain ⟨box,axes⟩ := output_box reader item.box
  have frame := (output_labels reader item.frame item.box.turn item.box.vertical).1
  rw [outputCluster,box,frame,axes]
  rfl

/-- A half-width cluster follows the first base. -/
private theorem output_cluster_witness :
    outputCluster .haskell ⟨1,rowBoxExample,.half⟩ = outputCluster .spec ⟨1,rowBoxExample,.half⟩ :=
  output_cluster _ _

/-- The symbol is either absent or a string containing exactly one scalar. -/
def outputSymbol (reader : SavedReader) (symbol : Option Char) : JsonDatum :=
  match reader,symbol with
  | .haskell,some value => .text (value :: [])
  | .racket,some value | .ocaml,some value | .rust,some value => .text (String.singleton value).toList
  | .spec,some value => .text [value]
  | _,none => .null

/-- Missing symbols stay null even when a zero scalar can occur as a real symbol. -/
theorem output_symbol (reader : SavedReader) (symbol : Option Char) :
    outputSymbol reader symbol = outputSymbol .spec symbol := by
  cases reader <;> cases symbol <;> simp [outputSymbol]

/-- A scalar occupying four UTF-8 bytes is still a single symbol. -/
private theorem output_symbol_witness :
    outputSymbol .racket (some '𠮷') = outputSymbol .spec (some '𠮷') :=
  output_symbol _ _

/-- The construct index precedes the measured fields of an attachment. -/
def outputAttachment (reader : SavedReader) (item : OutputAttachment) : JsonDatum :=
  .object ([("construct".toList,.number item.construct)] ++ boxFields reader item.box ++
    axisFields reader item.box ++ [("symbol".toList,outputSymbol reader item.symbol)])

/-- A transformed annotation retains its source construct and symbol. -/
theorem output_attachment (reader : SavedReader) (item : OutputAttachment) :
    outputAttachment reader item = outputAttachment .spec item := by
  obtain ⟨box,axes⟩ := output_box reader item.box
  rw [outputAttachment,box,axes,output_symbol reader]
  rfl

/-- A visible emphasis mark belongs to the first construct. -/
private theorem output_attachment_witness :
    outputAttachment .rust ⟨0,rowBoxExample,some '﹅'⟩ = outputAttachment .spec ⟨0,rowBoxExample,some '﹅'⟩ :=
  output_attachment _ _

/-- A trim identifies the cluster, the amount, the affected side and its source rule. -/
def outputTrim (reader : SavedReader) (trim : OutputTrim) : JsonDatum :=
  let side := if trim.before then "before" else "after"
  .object [("cluster".toList,.number trim.ordinal),("amount".toList,writeUnit reader .coordinate trim.amount),
    ("side".toList,.text side.toList),("rule".toList,.text trim.rule.toList)]

/-- Both sides use the same signed unit convention and retain the original rule name. -/
theorem output_trim (reader : SavedReader) (trim : OutputTrim) :
    outputTrim reader trim = outputTrim .spec trim := by
  simp only [outputTrim,write_unit reader]

/-- A trim before the second character is distinct from a trim after the first. -/
private theorem output_trim_witness :
    outputTrim .ocaml ⟨1,4,true,"3.1.5"⟩ = outputTrim .spec ⟨1,4,true,"3.1.5"⟩ :=
  output_trim _ _

/-- Paragraph composition has three warnings.
Region warnings are emitted by a separate layout operation. -/
inductive RowWarning where
  /-- The frame and the cluster advance are incompatible. -/
  | frame
  /-- The line exceeds its measure. -/
  | overfull
  /-- The paragraph ends with too few clusters. -/
  | widow

/-- A paragraph warning reports both endpoints of the affected text. -/
structure RowDiagnostic where
  /-- The condition detected by composition. -/
  kind : RowWarning
  /-- The original byte endpoints. -/
  range : Nat × Nat

/-- The warning code and the source clause are associated at the composition boundary. -/
def warningFields : RowWarning → String × String
  | .overfull => ("layout.overfull","3.8.1")
  | .widow => ("layout.widow","3.5.4")
  | .frame => ("layout.frame-contradicts-advance","3.1.2")

/-- The Racket writer selects its label and clause directly from the three diagnostic variants. -/
def reportLabels (reader : SavedReader) (kind : RowWarning) : String × String :=
  match reader,kind with
  | .racket,.frame => ("layout.frame-contradicts-advance","3.1.2")
  | .racket,.overfull => ("layout.overfull","3.8.1")
  | .racket,_ => ("layout.widow","3.5.4")
  | _,_ => warningFields kind

/-- The paragraph domain supplies a warning with a present range and rule. -/
def outputDiagnostic (reader : SavedReader) (item : RowDiagnostic) : JsonDatum :=
  let labels := reportLabels reader item.kind
  let range := match reader with
    | .rust | .ocaml | .haskell => (some item.range).map rangeReply |>.getD .null
    | _ => rangeReply item.range
  .object [("code".toList,.text labels.1.toList),("severity".toList,.text "warning".toList),
    ("range".toList,range),("jlreq".toList,.text labels.2.toList)]

/-- The writer retains the code, the warning level, the original endpoints and the clause. -/
theorem output_diagnostic (reader : SavedReader) (item : RowDiagnostic) :
    outputDiagnostic reader item = outputDiagnostic .spec item := by
  obtain ⟨kind,range⟩ := item
  cases reader <;> cases kind <;> rfl

/-- A short final line has its own range. -/
private theorem output_diagnostic_witness :
    outputDiagnostic .racket ⟨.widow,(6,9)⟩ = outputDiagnostic .spec ⟨.widow,(6,9)⟩ :=
  output_diagnostic _ _

/-- Reconstruct the expanded list fold in Racket and the ordered maps in the other writers. -/
def outputArray {α : Type} (reader : SavedReader) (write : α → JsonDatum) (items : List α) : List JsonDatum :=
  match reader with
  | .racket => (items.foldl (fun acc item => write item :: acc) []).reverse
  | _ => items.map write

/-- The expanded fold preserves the supplied order and writes exactly one value per input. -/
theorem output_array (α : Type) (reader : SavedReader) (write : α → JsonDatum) (items : List α) :
    outputArray reader write items = items.map write := by
  cases reader <;> simp [outputArray]

/-- Equal values may occur more than once at distinct positions. -/
private theorem output_array_witness :
    outputArray .racket JsonDatum.number [4,-8,4,1] = [4,-8,4,1].map JsonDatum.number :=
  output_array _ _ _ _

/-- One composed line, including the three different kinds of child rows. -/
structure OutputLine where
  /-- The first and past-the-end bytes in the paragraph. -/
  range : Nat × Nat
  /-- The inline and block offsets. -/
  origin : Int × Int
  /-- The inline and block extents. -/
  extent : Int × Int
  /-- Placed source clusters. -/
  clusters : List OutputCluster
  /-- Items linked to constructs. -/
  attachments : List OutputAttachment
  /-- Amounts withdrawn at the sides of frames. -/
  trims : List OutputTrim

/-- A row carrying a placed cluster, an emphasis mark and a trim. -/
def outputLineExample : OutputLine :=
  ⟨(3,6),(8,-1),(4,8),[⟨1,rowBoxExample,.half⟩],[⟨0,rowBoxExample,some '﹅'⟩],[⟨1,4,true,"3.1.5"⟩]⟩

/-- A line includes its own offsets, dimensions and ordered child arrays. -/
def outputLine (reader : SavedReader) (line : OutputLine) : JsonDatum :=
  .object [("range".toList,rangeReply line.range),
    ("inline_origin".toList,writeUnit reader .coordinate line.origin.1),
    ("block_origin".toList,writeUnit reader .coordinate line.origin.2),
    ("inline_extent".toList,writeUnit reader .coordinate line.extent.1),
    ("block_extent".toList,writeUnit reader .depth line.extent.2),
    ("clusters".toList,.array (outputArray reader (outputCluster reader) line.clusters)),
    ("attachments".toList,.array (outputArray reader (outputAttachment reader) line.attachments)),
    ("trims".toList,.array (outputArray reader (outputTrim reader) line.trims))]

/-- Successful line output agrees for all finite arrays and every signed coordinate. -/
theorem output_line (reader : SavedReader) (line : OutputLine) :
    outputLine reader line = outputLine .spec line := by
  have c : outputCluster reader = outputCluster .spec := funext (output_cluster reader)
  have a : outputAttachment reader = outputAttachment .spec := funext (output_attachment reader)
  have t : outputTrim reader = outputTrim .spec := funext (output_trim reader)
  simp only [outputLine,write_unit reader,output_array,c,a,t]

/-- The nonempty child lists survive the reversal in each list fold. -/
private theorem output_line_witness :
    outputLine .racket outputLineExample = outputLine .spec outputLineExample :=
  output_line _ _

/-- Rows produced by a paragraph after all positioning and diagnostic decisions. -/
structure ComposedParagraph where
  /-- Final line order. -/
  lines : List OutputLine
  /-- Warnings in reporting order. -/
  reports : List RowDiagnostic

/-- A paragraph may emit several warnings even when it has one line. -/
def composedExample : ComposedParagraph := ⟨[outputLineExample],[⟨.overfull,(3,6)⟩,⟨.frame,(3,6)⟩]⟩

/-- The two independent maps supply both paragraph and continuous document responses. -/
def paragraphRows (reader : SavedReader) (result : ComposedParagraph) : ParagraphRows :=
  (outputArray reader (outputLine reader) result.lines,outputArray reader (outputDiagnostic reader) result.reports)

/-- Neither parallel list can reorder, replace or drop an item of the other one. -/
theorem paragraph_rows (reader : SavedReader) (result : ComposedParagraph) :
    paragraphRows reader result = paragraphRows .spec result := by
  have lines := funext (output_line reader)
  have reports := funext (output_diagnostic reader)
  simp only [paragraphRows,output_array,lines,reports]

/-- A single line and two distinct warnings produce the expected pair of arrays. -/
private theorem paragraph_rows_witness : paragraphRows .ocaml composedExample = paragraphRows .spec composedExample :=
  paragraph_rows _ _

/-- Empty arrays and repeated rows have exactly the supplied cardinalities. -/
theorem paragraph_counts (reader : SavedReader) (result : ComposedParagraph) :
    (paragraphRows reader result).1.length = result.lines.length ∧
    (paragraphRows reader result).2.length = result.reports.length := by
  simp [paragraphRows,output_array]

/-- A warning list can be longer than the line list. -/
private theorem paragraph_counts_witness :
    (paragraphRows .rust composedExample).1.length = composedExample.lines.length ∧
    (paragraphRows .rust composedExample).2.length = composedExample.reports.length :=
  paragraph_counts _ _

/-- Standalone replies carry two arrays without block identifiers. -/
def standaloneBody (reader : SavedReader) (result : ComposedParagraph) : JsonDatum :=
  let rows := paragraphRows reader result
  .object [("lines".toList,.array rows.1),("diagnostics".toList,.array rows.2)]

/-- The complete encoded paragraph response before the record separator. -/
def standaloneRecord (reader : SavedReader) (id : String) (result : ComposedParagraph) : String :=
  compactJson reader (replyEnvelope reader paragraphProtocol id (standaloneBody reader result))

/-- Arbitrary identifiers and every pair of output arrays yield the same canonical record. -/
theorem standalone_record (reader : SavedReader) (id : String) (result : ComposedParagraph) :
    standaloneRecord reader id result = standaloneRecord .spec id result := by
  unfold standaloneRecord standaloneBody
  rw [paragraph_rows reader,reply_envelope reader _ _ _ (Or.inl rfl),compact_json reader]

/-- The encoder must preserve control characters in the identifier. -/
private theorem standalone_record_witness :
    standaloneRecord .rust "字\n" composedExample = standaloneRecord .spec "字\n" composedExample :=
  standalone_record _ _ _

/-- Each paragraph returns a layout, a resource refusal or a fatal error. -/
abbrev ParagraphEngine := JsonDatum → Except ParagraphIssue ComposedParagraph

/-- Convert the paragraph result into the two arrays used by a continuous document. -/
def composeRows (reader : SavedReader) (engine : ParagraphEngine) : RowComposer := fun value =>
  match engine value with
  | .error message => .error message
  | .ok result => .ok (paragraphRows reader result)

/-- Agreement on an actual composition call suffices to obtain the same ordered document rows. -/
theorem compose_rows (reader : SavedReader) (first second : ParagraphEngine) (value : JsonDatum)
    (same : first value = second value) :
    composeRows reader first value = composeRows .spec second value := by
  unfold composeRows
  rw [same]
  cases second value with
  | error => rfl
  | ok result => exact congrArg Except.ok (paragraph_rows reader result)

/-- A real paragraph supplies the call argument even when the result is an example layout. -/
private theorem compose_rows_witness :
    composeRows .ocaml (fun _ => .ok composedExample) noteExampleText =
    composeRows .spec (fun _ => .ok composedExample) noteExampleText :=
  compose_rows _ _ _ _ rfl

/-- A search refusal returns a normal standalone response with the original identifier. -/
def standaloneAnswer (reader : SavedReader) (engine : ParagraphEngine) (id : String) (value : JsonDatum) :
    String ⊕ String :=
  match engine value with
  | .error (.fatal message) => .inl message
  | .error .exhausted =>
    .inr (compactJson reader (replyEnvelope reader paragraphProtocol id
      (refusalBody transitionCode (rangeReply (0,transitionEnd value)))))
  | .ok result => .inr (standaloneRecord reader id result)

/-- The standalone path preserves both the reply channel and the fatal error channel. -/
theorem standalone_answer (reader : SavedReader) (first second : ParagraphEngine) (id : String) (value : JsonDatum)
    (same : first value = second value) :
    standaloneAnswer reader first id value = standaloneAnswer .spec second id value := by
  unfold standaloneAnswer
  rw [same]
  cases second value with
  | error issue =>
    cases issue with
    | fatal => rfl
    | exhausted =>
      simp only [reply_envelope reader _ _ _ (.inl rfl),compact_json reader]
  | ok result => exact congrArg Sum.inr (standalone_record reader id result)

/-- A failed placement reaches the terminal channel. -/
private theorem standalone_answer_witness :
    standaloneAnswer .haskell (fun _ => .error (.fatal "layout")) "id" noteExampleText =
    standaloneAnswer .spec (fun _ => .error (.fatal "layout")) "id" noteExampleText :=
  standalone_answer _ _ _ _ _ rfl

/-- The output functions receive only validated standalone or continuous paragraphs. -/
def compositionDomain (rows : ClassRows) (width : Char → Option Char) (value : JsonDatum) : Prop :=
  (assignedDomain (.paragraph value) ∧ standaloneReady rows width (.paragraph value)) ∨
    continuousDomain rows width value

/-- On the reached standalone path the original paragraph passed both its decoder and builder. -/
theorem composition_domain (rows : ClassRows) (width : Char → Option Char) (points : List (Option Nat))
    (assets : Attachments) (line : Nat) (value : JsonDatum)
    (valid : layoutDomain rows width .paragraph points assets line (.paragraph value)) :
    compositionDomain rows width value := by
  exact Or.inl ⟨valid.1.1.1.1,valid.2.1⟩

/-- The single vertical character passes the same checks as a complete standalone request. -/
private theorem standalone_example :
    layoutDomain [] (fun _ => none) .paragraph [] emptyAssets 1 (.paragraph noteExampleText) := by
  have well : wireDomain noteExampleText = true := by
    simp [noteExampleText,noteFrame,inheritedText,markedNote,noteField,noteMember,memberValue,
      wireDomain,boundedDatum,integerValues,uniqueKeys,keyCount] <;> decide +kernel
  refine ⟨⟨⟨⟨⟨noteExampleText,well,?_⟩,rfl⟩,rfl,rfl⟩,trivial⟩,⟨?_,?_⟩,rfl⟩
  · rfl
  · decide +kernel
  · decide +kernel

/-- The measured item is admitted without using the document branch. -/
private theorem composition_domain_witness : compositionDomain [] (fun _ => none) noteExampleText :=
  composition_domain [] (fun _ => none) [] emptyAssets 1 noteExampleText standalone_example

/-- Keep the page continuation available only after the standalone and continuous cases have been handled. -/
def paragraphAnswer (reader : SavedReader) (engine : ParagraphEngine) (pages : LayoutContent) : LayoutContent :=
  fun route points assets styles line id request =>
    match request with
    | .paragraph value => standaloneAnswer reader engine id value
    | .document .. => pages route points assets styles line id request

/-- A finite stream with all unpaginated outputs written by the resolved writers. -/
def paragraphRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (engine : ParagraphEngine) (pages : LayoutContent) : List (List UInt8) → Transcript :=
  continuousRun reader rows width ideograph (composeRows reader engine) (paragraphAnswer reader engine pages)

/-- A document cannot select the standalone response encoder, including when its body is empty. -/
private theorem separate_document (rows : ClassRows) (width : Char → Option Char)
    (points : List (Option Nat)) (assets : Attachments) (line : Nat)
    (body : JsonDatum) (frame : DocumentFrame) (blocks : List PreparedBlock)
    (valid : layoutDomain rows width .paragraph points assets line (.document body frame blocks)) : False := by
  have selected := valid.2.2
  unfold selectLayout at selected
  cases prepared : documentBuild .spec rows width (fun _ => false)
      (blocks.map (·.text)) (assets.notes.map (·.block.text)) with
  | error => simp [prepared,bind,Except.bind] at selected
  | ok =>
    simp only [prepared,bind,Except.bind,pure,Except.pure] at selected
    cases kind : frame.grid <;> cases blocks <;> simp [routeLayout,kind] at selected

/-- It suffices to compare placement on decoded paragraphs and page output on paginated documents. -/
theorem paragraph_calls (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (first second : ParagraphEngine)
    (agree : ∀ value, compositionDomain rows width value → first value = second value)
    (left right : LayoutContent)
    (pages : ∀ geometry columns points assets line id request,
      layoutDomain rows width (.paginated geometry columns) points assets line request →
      left (.paginated geometry columns) points assets (blockStyles .spec request) line id request =
        right (.paginated geometry columns) points assets (blockStyles .spec request) line id request)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    paragraphRun reader rows width ideograph first left chunks =
      paragraphRun .spec rows width (fun _ => false) second right parts := by
  apply continuous_calls reader rows checked _ _ _ _ _ _ _ _ chunks parts bytes
  · intro value valid
    exact compose_rows reader first second value (agree value (Or.inr valid))
  intro route points assets line id input reached
  have valid := reached.1
  cases input with
  | paragraph value =>
    have selected := valid.2.2
    simp only [selectLayout,Except.ok.injEq,Prod.mk.injEq] at selected
    obtain ⟨rfl,rfl⟩ := selected
    exact standalone_answer reader first second id value
      (agree value (composition_domain rows width _ _ _ _ valid))
  | document body frame blocks =>
    cases route with
    | paragraph => exact (separate_document rows width _ _ _ body frame blocks valid).elim
    | continuous => exact reached.2.elim
    | paginated geometry columns => exact pages geometry columns _ _ _ _ _ valid

/-- A single vertical paragraph followed by a continuous document. -/
def paragraphMessages : List UInt8 :=
  ("{\"id\":\"段\",\"protocol\":\"jlreq.conformance.paragraph/1\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"request\":{\"writing_mode\":\"vertical-rl\",\"line_extent\":30," ++
   "\"source\":\"注\",\"frame\":\"full-em\",\"size\":{\"inline\":6,\"block\":6},\"clusters\":[{\"range\":[0,3],\"advance\":6}]}}\n").toUTF8.data.toList ++ continuousMessage

/-- A cut across the identifier preserves both responses. -/
private theorem paragraph_calls_witness :
    paragraphRun .haskell [] (fun _ => none) (fun _ => true) (fun _ => .ok composedExample) (fun _ _ _ _ => blockMarker)
      [paragraphMessages.take 8,paragraphMessages.drop 8] =
    paragraphRun .spec [] (fun _ => none) (fun _ => false) (fun _ => .ok composedExample) (fun _ _ _ _ => blockMarker)
      [paragraphMessages] :=
  paragraph_calls .haskell [] (by decide) _ _ _ _ (by intros; rfl) _ _ (by intros; rfl) _ _ (by simp)

/-- When the remaining functions agree, the complete replies agree for every finite input. -/
theorem paragraph_run (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (compose : ParagraphEngine) (next : LayoutContent)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    paragraphRun reader rows width ideograph compose next chunks =
      paragraphRun .spec rows width (fun _ => false) compose next parts := by
  exact paragraph_calls reader rows checked _ _ _ _ (by intros; rfl) _ _ (by intros; rfl) chunks parts bytes

/-- The empty suffix has no effect on the result of the final paragraph. -/
private theorem paragraph_run_witness :
    paragraphRun .ocaml [] (fun _ => none) (fun _ => true) (fun _ => .ok composedExample) (fun _ _ _ _ => blockMarker)
      [paragraphMessages,[]] =
    paragraphRun .spec [] (fun _ => none) (fun _ => false) (fun _ => .ok composedExample) (fun _ _ _ _ => blockMarker)
      [paragraphMessages] :=
  paragraph_run .ocaml [] (by decide) _ _ _ _ _ _ (by simp)

/-- All six pairs preserve the terminal outcome and earlier records with a common placement engine and page function. -/
theorem paragraph_pairs (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool)
    (compose : ParagraphEngine) (next : LayoutContent) (r h o k : List (List UInt8))
    (hsBytes : r.flatten = h.flatten) (mlBytes : r.flatten = o.flatten) (rkBytes : r.flatten = k.flatten) :
    sixTranscripts (paragraphRun .rust rows width ideograph compose next r)
      (paragraphRun .haskell rows width ideograph compose next h)
      (paragraphRun .ocaml rows width ideograph compose next o)
      (paragraphRun .racket rows width ideograph compose next k) := by
  rw [paragraph_run .rust rows checked _ _ _ _ r r rfl,paragraph_run .haskell rows checked _ _ _ _ h r hsBytes.symm,
    paragraph_run .ocaml rows checked _ _ _ _ o r mlBytes.symm,paragraph_run .racket rows checked _ _ _ _ k r rkBytes.symm]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- Each reader receives the paragraph and document across different byte partitions. -/
private theorem paragraph_pairs_witness :
    sixTranscripts (paragraphRun .rust [] (fun _ => some '=') (fun _ => false)
      (fun _ => .ok composedExample) (fun _ _ _ _ => blockMarker) [paragraphMessages])
      (paragraphRun .haskell [] (fun _ => some '=') (fun _ => false)
      (fun _ => .ok composedExample) (fun _ _ _ _ => blockMarker) [paragraphMessages.take 17,paragraphMessages.drop 17])
      (paragraphRun .ocaml [] (fun _ => some '=') (fun _ => false)
      (fun _ => .ok composedExample) (fun _ _ _ _ => blockMarker) [paragraphMessages,[]])
      (paragraphRun .racket [] (fun _ => some '=') (fun _ => false)
      (fun _ => .ok composedExample) (fun _ _ _ _ => blockMarker) [[],paragraphMessages]) :=
  paragraph_pairs [] (by decide) (fun _ => some '=') (fun _ => false)
    (fun _ => .ok composedExample) (fun _ _ _ _ => blockMarker) [paragraphMessages] [paragraphMessages.take 17,paragraphMessages.drop 17]
    [paragraphMessages,[]] [[],paragraphMessages] (by simp) (by simp) (by simp)

end Jlreq.Wire
