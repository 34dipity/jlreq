-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Wire.NoteOrder

/-!
# Note capacity and refusal order

A parallel note occupies its own band.
The first line of a margin note needs a half-line gap rounded up and two units for the separator.
A rejected line carries the original note identifier and byte interval.
Only an accepted collection can reach the table check.
-/

namespace Jlreq.Wire

/-- Rust avoids adding one at the upper signed bound. -/
def depthGap (reader : SavedReader) (depth : Nat) : Nat :=
  match reader with
  | .rust => depth / 2 + depth % 2
  | .ocaml | .haskell => (depth + 1) / 2
  | .racket => depth.succ / 2
  | .spec => (depth + 1) / 2

/-- The reserved space is half a line rounded up, including the maximum signed depth. -/
theorem depth_gap (reader : SavedReader) (depth : Nat) :
    depthGap reader depth = (depth + 1) / 2 := by
  cases reader <;> simp [depthGap] <;> omega

/-- The numerator of a naive signed sum would exceed the input type. -/
private theorem depth_gap_witness : depthGap .rust 2147483647 = (2147483647 + 1) / 2 :=
  depth_gap .rust 2147483647

/-- Each Rust subtraction returns no value outside the signed unit range. -/
def subtractNote (room used : Int) : Option Int :=
  let left := room - used
  if -2147483648 ≤ left ∧ left ≤ 2147483647 then some left else none

/-- The separator precedes the first line only.
A negative remainder never becomes a position. -/
def reserveDepth (room depth : Nat) (first : Bool) : Option Int := do
  let available ← subtractNote room depth
  let remaining ← subtractNote available (depthGap .rust depth)
  let result ← if first then subtractNote remaining 2 else some remaining
  if result < 0 then none else some result

/-- The widened sum is an exact test for all three checked differences. -/
theorem reserve_depth (room depth : Nat) (first : Bool) (bound : room ≤ 2147483647) :
    reserveDepth room depth first =
      if depth + (depth + 1) / 2 + (if first then 2 else 0) ≤ room then
        some ((room : Int) - depth - ((depth + 1) / 2 : Nat) - (if first then 2 else 0))
      else none := by
  have step (x y value : Int) :
      subtractNote x y = some value ↔ value = x - y ∧ -2147483648 ≤ value ∧ value ≤ 2147483647 := by
    simp [subtractNote]
    omega
  apply Option.ext
  intro value
  cases first <;> simp [reserveDepth,depth_gap,bind,Option.bind_eq_some_iff,step,and_assoc]
  all_goals omega

/-- The third subtraction leaves exactly zero. -/
private theorem reserve_depth_witness : reserveDepth 136 89 true = some 0 :=
  reserve_depth 136 89 true (by decide)

/-- A whole cell and the first separator must both fit an empty column. -/
def noteFit (measure cell room depth : Nat) : Bool :=
  decide (cell ≤ measure) && (reserveDepth room depth true).isSome

/-- Losing a whole cell and exhausting the inline measure are equivalent ways to report excess width. -/
theorem note_fit (measure cell room depth : Nat) (positive : 0 < cell) (bound : room ≤ 2147483647) :
    noteFit measure cell room depth =
      !(decide (measure % cell ≥ measure) || decide (depth + (depth + 1) / 2 + 2 > room)) := by
  have inset : measure % cell ≥ measure ↔ measure < cell := by
    by_cases small : measure < cell
    · simp [Nat.mod_eq_of_lt small,small]
    · have := Nat.mod_lt measure positive
      omega
  simp only [noteFit,reserve_depth room depth true bound,↓reduceIte]
  rw [show decide (measure % cell ≥ measure) = decide (measure < cell) from decide_eq_decide.mpr inset]
  apply Bool.eq_iff_iff.mpr
  split <;> simp <;> omega

/-- The cell consumes the whole measure, and the rule occupies the last two units. -/
private theorem note_fit_witness :
    noteFit 6 6 136 89 = !(decide (6 % 6 ≥ 6) || decide (89 + (89 + 1) / 2 + 2 > 136)) :=
  note_fit 6 6 136 89 (by decide) (by decide)

/-- The block direction is horizontal on a vertical page and vertical on a horizontal page. -/
def bodyExtent (vertical : Bool) (size : GridSize) : Nat :=
  if vertical then size.1 else size.2.1

/-- A column begins at its first cell and ends after its final em. -/
def baselineDepth (em gap lines : Nat) : Nat :=
  (lines - 1) * (em + gap) + em

/-- Haskell and OCaml reach the same physical depth by advancing between baselines. -/
def columnRoom (reader : SavedReader) (body : JsonDatum) (vertical : Bool) (size : GridSize) : Nat :=
  let page := noteField "page" body
  let lines := noteNumber "lines_per_column" page
  let em := noteNumber "em" page
  let gap := noteNumber "line_gap" page
  match reader with
  | .haskell | .ocaml => baselineDepth em gap lines
  | .rust | .racket | .spec => bodyExtent vertical size

/-- Each positive metric reaches the check for the following field. -/
private theorem note_metric (page : JsonDatum) (key reason : String)
    (rest : List (Option Int × Bool × String)) (values : List Int)
    (ok : measuredMetrics .spec ((signedField page key,true,reason) :: rest) = .ok values) :
    0 < noteNumber key page ∧ ∃ tail, measuredMetrics .spec rest = .ok tail := by
  have : savedMeasure .spec .dimension (noteField key page) = true ∧
      ∃ tail, measuredMetrics .spec rest = .ok tail := by
    unfold signedField at ok
    cases h : noteField key page <;> simp [h,measuredMetrics,savedMeasure] at ok
    split at ok <;> try contradiction
    constructor
    · simp [savedMeasure]
      assumption
    · cases next : measuredMetrics .spec rest with
      | ok xs => exact ⟨xs,rfl⟩
      | error => rw [next] at ok; contradiction
  exact ⟨note_dimension _ _ this.1,this.2⟩

/-- Moving along the line leaves the depth of the column unchanged. -/
private theorem band_depth (page : JsonDatum) (vertical : Bool) (size expanded : GridSize)
    (accepted : parallelGrid .spec vertical size page = some expanded) :
    bodyExtent vertical expanded = bodyExtent vertical size := by
  obtain ⟨w,h,m⟩ := size
  cases vertical <;> simp [parallelGrid,bind,Option.bind,pure] at accepted
  all_goals repeat' split at accepted
  all_goals first | contradiction | (cases accepted; rfl)

/-- No gap follows the last cell.
The product includes only the intervals between lines. -/
theorem baseline_room (em gap count : Nat) (nonempty : 0 < count) :
    baselineDepth em gap count = em * count + gap * (count - 1) := by
  cases count with
  | zero => contradiction
  | succ n => simp [baselineDepth,Nat.mul_add,Nat.mul_succ,Nat.mul_comm,Nat.add_assoc,Nat.add_comm]

/-- Three lines span two gaps. -/
private theorem baseline_room_witness :
    baselineDepth 8 2 3 = 8 * 3 + 2 * (3 - 1) :=
  baseline_room 8 2 3 (by decide)

/-- Valid page metrics keep the baseline span positive and within the signed coordinate range. -/
private theorem axes_room (page : JsonDatum) (vertical : Bool) (size : GridSize) (values : List Int)
    (fields : pageMetrics .spec page = .ok values) (axes : requestedAxes .spec vertical page = some size) :
    let count := noteNumber "lines_per_column" page
    let em := noteNumber "em" page
    let gap := noteNumber "line_gap" page
    baselineDepth em gap count = bodyExtent vertical size ∧
    0 < bodyExtent vertical size ∧ bodyExtent vertical size ≤ 2147483647 := by
  simp only [pageMetrics,pageInputs] at fields
  obtain ⟨cell,_,later⟩ := note_metric _ _ _ _ _ fields
  obtain ⟨_,_,tail⟩ := note_metric _ _ _ _ _ later
  have nonempty := (note_metric _ _ _ _ _ tail).1
  simp only [requestedAxes,page_span,Bool.and_eq_true,decide_eq_true_eq] at axes
  split at axes <;> try contradiction
  rename_i fits
  have positive := Nat.mul_pos cell nonempty
  dsimp only
  rw [baseline_room _ _ _ nonempty]
  cases vertical <;> cases axes <;> exact ⟨rfl,Nat.add_pos_left positive _,fits.2⟩

/-- On every accepted page, the grid and the note check use the same measure and signed depth. -/
theorem column_room (reader : SavedReader) (body : JsonDatum) (frame : DocumentFrame)
    (size : GridSize) (columns : Fin 2147483648) (fields : readFrame .spec body = .ok frame)
    (paged : frame.grid = .page size columns) :
    frame.measure = size.2.2 ∧
    columnRoom reader body frame.vertical size = bodyExtent frame.vertical size ∧
    0 < bodyExtent frame.vertical size ∧ bodyExtent frame.vertical size ≤ 2147483647 := by
  have built : pageDirection .spec body = .ok frame.vertical ∧
      documentMeasure .spec body frame.grid = .ok frame.measure := by
    simp only [readFrame,bind,Except.bind,pure,Except.pure] at fields
    repeat' split at fields
    all_goals try contradiction
    all_goals cases fields; constructor <;> assumption
  rw [paged] at built
  refine ⟨(Except.ok.inj built.2).symm,?_⟩
  have selected := (decoded_grid _ _ fields).1
  rw [paged] at selected
  unfold readGrid at selected
  split at selected <;> try contradiction
  split at selected
  · cases selected
  rename_i page member
  have eq : noteField "page" body = page := by simp [noteField,member]
  simp only [readPage,built.1,bind,Except.bind,pure,Except.pure] at selected
  repeat' split at selected
  all_goals try contradiction
  all_goals
    cases selected
    simp only [columnRoom,eq,band_depth _ _ _ _ (by assumption)]
    have facts := axes_room page frame.vertical _ _ (by assumption) (by assumption)
    cases reader <;> exact ⟨by first | rfl | exact facts.1,facts.2⟩

/-- The area changes the inline axis only. -/
private theorem column_room_witness :
    noteFrame.measure = 32 ∧ columnRoom .haskell noteDocument noteFrame.vertical (8,47,32) =
      bodyExtent noteFrame.vertical (8,47,32) ∧
    0 < bodyExtent noteFrame.vertical (8,47,32) ∧ bodyExtent noteFrame.vertical (8,47,32) ≤ 2147483647 :=
  column_room .haskell noteDocument noteFrame (8,47,32) ⟨1,by decide⟩ rfl rfl

/-- A note keeps the original cell after the paragraph inherits its measure. -/
def noteCell (note : PreparedNote) : Nat :=
  noteNumber "inline" (noteField "size" note.block.text)

/-- Only the two inherited fields precede the original size. -/
private theorem inherited_cell (frame : DocumentFrame) (value : JsonDatum) (block : PreparedBlock)
    (accepted : prepareBlock .spec frame (noteParagraph value) = .ok block) :
    noteField "size" block.text = noteDimensions value := by
  have original : noteField "text" (noteParagraph value) = noteField "text" value := by rfl
  unfold prepareBlock at accepted
  rw [original] at accepted
  repeat' split at accepted
  all_goals try contradiction
  all_goals
    simp only [pure,Except.pure] at accepted
    cases accepted
    rename_i fields h _
    rw [noteDimensions,h]
    rfl

/-- Decoding a marked paragraph preserves the position class, inset and inline cell. -/
private theorem kept_cell (frame : DocumentFrame) (item : JsonDatum) (mode : Bool ⊕ Nat)
    (measure inset : Nat) (note : PreparedNote)
    (valid : noteBody .spec frame item mode measure inset = .ok note) :
    note.mode = mode ∧ note.inset = inset ∧ noteCell note = noteNumber "inline" (noteDimensions item) := by
  simp only [noteBody,bind,Except.bind,pure,Except.pure] at valid
  split at valid <;> try contradiction
  rename_i base parsed
  split at valid <;> try contradiction
  rename_i text accepted
  split at valid <;> try contradiction
  cases valid
  refine ⟨rfl,rfl,?_⟩
  change noteNumber "inline" (noteField "size" text) = _
  rw [(paragraph_coverage _ _ _ accepted).1,inherited_cell _ _ _ parsed]

/-- The page decides the margin kind.
The unused whole-cell remainder is exactly the inset. -/
def marginCell (frame : DocumentFrame) (note : PreparedNote) : Prop :=
  0 < noteCell note ∧ ∀ side, note.mode = .inl side →
    frame.vertical = side ∧ note.inset = frame.measure % noteCell note

/-- Both the maximum-width test and the refusal code use the geometry read from the same note. -/
theorem margin_cell (request : JsonDatum) (frame : DocumentFrame) (item : JsonDatum) (note : PreparedNote)
    (valid : readNote .spec request frame item = .ok note) :
    marginCell frame note := by
  have direction := read_note_orientation _ _ _ _ valid
  simp only [readNote,bind,Except.bind] at valid
  cases h : noteGeometry .spec request frame item with
  | error => rw [h] at valid; contradiction
  | ok triple =>
    obtain ⟨mode,measure,inset⟩ := triple
    rw [h] at valid
    obtain ⟨keeps,offset,cell⟩ := kept_cell _ _ _ _ _ _ valid
    simp only [noteGeometry] at h
    split at h <;> try contradiction
    split at h <;> try contradiction
    rename_i fields
    unfold marginCell
    rw [cell]
    refine ⟨note_dimension _ _ (Bool.and_eq_true_iff.mp fields).2,?_⟩
    intro side selected
    refine ⟨direction side selected,?_⟩
    rw [keeps] at selected
    change mode = .inl side at selected
    subst mode
    split at h <;> cases h
    exact offset

/-- Six-unit cells leave two units in the 32-unit column. -/
private theorem margin_cell_witness : marginCell noteFrame preparedSide :=
  margin_cell noteRequest noteFrame markedNote preparedSide rfl

/-- Each prepared note uses the frame shared by all entries of the input array. -/
theorem margin_cells (body : JsonDatum) (frame : DocumentFrame) (notes : List PreparedNote)
    (accepted : measuredNotes .spec body frame = .ok notes) :
    ∀ note ∈ notes, marginCell frame note := by
  simp only [measuredNotes,bind,Except.bind] at accepted
  split at accepted <;> try contradiction
  rename_i items input
  clear input
  induction items generalizing notes with
  | nil => simp [readAttachments] at accepted; subst notes; simp
  | cons item rest ih =>
    simp only [readAttachments,bind,Except.bind,pure,Except.pure] at accepted
    split at accepted <;> try contradiction
    rename_i first good
    split at accepted <;> try contradiction
    rename_i later done
    cases accepted
    intro note used
    rcases List.mem_cons.mp used with rfl | more
    · exact margin_cell _ _ _ _ good
    · exact ih _ done _ more

/-- A nonempty note array on the vertical page. -/
private theorem margin_cells_witness : marginCell notedFrame placedSide :=
  margin_cells notedDocument notedFrame [placedSide] rfl placedSide (by simp)

/-- Two entries with the same identifier in a resolved document must be the same block. -/
private theorem one_target (blocks : List PreparedBlock) (one other : PreparedBlock)
    (unique : (blocks.map (·.id)).Nodup) (left : one ∈ blocks) (right : other ∈ blocks)
    (same : one.id = other.id) : one = other := by
  induction blocks with
  | nil => contradiction
  | cons first rest ih =>
    simp only [List.map_cons,List.nodup_cons] at unique
    rcases List.mem_cons.mp left with rfl | tail
    · rcases List.mem_cons.mp right with rfl | later
      · rfl
      · exact False.elim (unique.1 (List.mem_map.mpr ⟨_,later,same.symm⟩))
    · rcases List.mem_cons.mp right with rfl | later
      · exact False.elim (unique.1 (List.mem_map.mpr ⟨_,tail,same⟩))
      · exact ih unique.2 tail later

/-- An entry appears in the title set only if its role differs from ordinary body text. -/
def noteOnTitle (blocks : List PreparedBlock) (row : NoteLine) : Bool :=
  blocks.any fun block =>
    block.id == row.1.target && match block.role with
      | .body => false
      | _ => true

/-- A title with a matching name is impossible after reference resolution and the uniqueness check. -/
theorem note_on_title (blocks : List PreparedBlock) (row : NoteLine)
    (unique : (blocks.map (·.id)).Nodup)
    (known : ∃ block ∈ blocks, block.id = row.1.target ∧ block.role = .body) :
    noteOnTitle blocks row = false := by
  obtain ⟨body,present,target,role⟩ := known
  apply Bool.eq_false_iff.mpr
  intro found
  obtain ⟨other,used,hit⟩ := List.any_eq_true.mp found
  obtain ⟨key,bad⟩ := Bool.and_eq_true_iff.mp hit
  have eq := one_target blocks body other unique present used (target.trans (eq_of_beq key).symm)
  subst other
  rw [role] at bad
  contradiction

/-- The mark actually points to the accepted body. -/
private theorem note_on_title_witness : noteOnTitle [notedBody] (placedSide,outputLineExample) = false :=
  note_on_title _ _ (by simp) ⟨notedBody,by simp,rfl,rfl⟩

/-- The Rust note constructor requires a positive signed line depth.
The restriction concerns placed lines, including every continuation. -/
def noteHeight (line : OutputLine) : Prop :=
  0 < line.extent.2 ∧ line.extent.2 ≤ 2147483647

/-- The checked constructor, the page reader and reference resolution supply separate facts. -/
def capacityRow (frame : DocumentFrame) (blocks : List PreparedBlock) (row : NoteLine) : Prop :=
  noteHeight row.2 ∧ marginCell frame row.1 ∧ noteOnTitle blocks row = false

/-- Record the shape of the successful calls to the line placement function. -/
def placedHeights (compose : ParagraphEngine) (rows : ClassRows) (width : Char → Option Char) : Prop :=
  ∀ entry, composedBy rows width compose entry → ∀ line ∈ entry.2.lines, noteHeight line

/-- The entire note registration supplies the assumptions used at the overflow check. -/
theorem capacity_rows (rows : ClassRows) (width : Char → Option Char) (compose : ParagraphEngine)
    (size : GridSize) (columns : Fin 2147483648) (points : List (Option Nat)) (assets : Attachments)
    (line : Nat) (body : JsonDatum) (frame : DocumentFrame) (blocks : List PreparedBlock)
    (notes : List ComposedNote)
    (valid : registeredDomain rows width compose size columns points assets line (.document body frame blocks) notes)
    (heights : placedHeights compose rows width) :
    ∀ row ∈ allNoteLines notes, capacityRow frame blocks row := by
  intro row used
  obtain ⟨entry,member,exactNote,found⟩ := note_line_origin notes row used
  have stored : row.1 ∈ assets.notes := by
    rw [← valid.2.1,exactNote]
    exact List.mem_map_of_mem member
  have cells := margin_cells body frame assets.notes valid.1.1.1.1.1.1.2
  have unique := registered_names _ _ _ _ _ _ _ _ _ _ _ _ valid
  have anchor := registered_anchor _ _ _ _ _ _ _ _ _ _ _ _ _ valid used
  exact ⟨heights _ (valid.2.2 entry member) _ found,cells _ stored,note_on_title blocks row unique anchor⟩

/-- The concrete placement has one positive line and a nonempty diagnostics list. -/
private theorem example_heights : placedHeights (fun _ => .ok composedExample) [] (fun _ => none) := by
  intro entry valid line used
  have eq : composedExample = entry.2 := Except.ok.inj valid.2
  rw [← eq] at used
  simp only [composedExample,List.mem_singleton] at used
  subst line
  unfold noteHeight
  decide

/-- The nonempty list tests both constructor bounds and body reference resolution. -/
private theorem capacity_rows_witness : capacityRow notedFrame [notedBody] (placedSide,outputLineExample) :=
  capacity_rows _ _ _ _ _ _ _ _ _ _ _ _ (placed_domain composedExample) example_heights
    (placedSide,outputLineExample) (by simp [allNoteLines,linesOfNote,composedExample])

/-- A held line can be read through either the Rust signed unit or a wider native integer. -/
def nativeDepth (reader : SavedReader) (row : NoteLine) : Nat :=
  (storedUnit reader .depth row.2.extent.2).toNat

/-- A valid line never changes depth when converted to the Rust representation. -/
theorem native_depth (reader : SavedReader) (row : NoteLine) (ok : noteHeight row.2) :
    nativeDepth reader row = row.2.extent.2.toNat ∧ 0 < nativeDepth reader row ∧
      nativeDepth reader row ≤ 2147483647 := by
  unfold noteHeight at ok
  have exactSize : outputLimit row.2.extent.2 = row.2.extent.2 := by
    unfold outputLimit
    split
    · omega
    · split <;> omega
  cases reader <;> simp [nativeDepth,storedUnit,exactSize] <;> omega

/-- The serialization path uses eight block units. -/
private theorem native_depth_witness :
    nativeDepth .rust (placedSide,outputLineExample) = outputLineExample.extent.2.toNat ∧
      0 < nativeDepth .rust (placedSide,outputLineExample) ∧
      nativeDepth .rust (placedSide,outputLineExample) ≤ 2147483647 :=
  native_depth .rust (placedSide,outputLineExample) (by unfold noteHeight; decide)

/-- A band has no footnote separator and can occupy the whole column. -/
def bandBlocked (reader : SavedReader) (body : JsonDatum) (frame : DocumentFrame)
    (size : GridSize) (row : NoteLine) : Bool :=
  let room := columnRoom reader body frame.vertical size
  let depth := nativeDepth reader row
  match reader with
  | .rust => decide (depth > room)
  | .haskell | .ocaml | .racket => decide (room < depth)
  | .spec => !(decide (depth ≤ room))

/-- The margin check always asks whether the line could begin a new group. -/
def marginBlocked (reader : SavedReader) (body : JsonDatum) (frame : DocumentFrame)
    (size : GridSize) (row : NoteLine) : Bool :=
  let room := columnRoom reader body frame.vertical size
  let depth := nativeDepth reader row
  match reader with
  | .rust => !(noteFit size.2.2 (noteCell row.1) room depth)
  | .ocaml | .haskell | .racket =>
    decide (row.1.inset ≥ size.2.2) || decide (depth + depthGap reader depth + 2 > room)
  | .spec => decide (size.2.2 ≤ row.1.inset) ||
      decide (room < depth + (depth + 1) / 2 + 2)

/-- Both placement classes use the same physical depth in either writing mode. -/
theorem band_blocked (reader : SavedReader) (body : JsonDatum) (frame : DocumentFrame)
    (size : GridSize) (columns : Fin 2147483648) (row : NoteLine)
    (fields : readFrame .spec body = .ok frame) (paged : frame.grid = .page size columns)
    (good : noteHeight row.2) :
    bandBlocked reader body frame size row = bandBlocked .spec body frame size row := by
  have room := (column_room reader _ _ _ _ fields paged).2.1
  unfold bandBlocked
  simp only [room,(native_depth reader row good).1,(native_depth .spec row good).1]
  apply Bool.eq_iff_iff.mpr
  cases reader <;> simp [columnRoom]

/-- The vertical band is exactly as deep as the line. -/
private theorem band_blocked_witness :
    bandBlocked .rust noteDocument noteFrame (8,47,32) (sampleBand,outputLineExample) =
      bandBlocked .spec noteDocument noteFrame (8,47,32) (sampleBand,outputLineExample) :=
  band_blocked .rust noteDocument noteFrame _ ⟨1,by decide⟩ (sampleBand,outputLineExample)
    rfl rfl (by unfold noteHeight; decide)

/-- Checking the stored cell or the inset rejects precisely the same first lines. -/
theorem margin_blocked (reader : SavedReader) (body : JsonDatum) (frame : DocumentFrame)
    (size : GridSize) (columns : Fin 2147483648) (row : NoteLine)
    (fields : readFrame .spec body = .ok frame) (paged : frame.grid = .page size columns)
    (good : noteHeight row.2) (cell : marginCell frame row.1) (ordinary : bandLine row = false) :
    marginBlocked reader body frame size row = marginBlocked .spec body frame size row := by
  obtain ⟨measure,room,_,bound⟩ := column_room reader _ _ _ _ fields paged
  have inset : row.1.inset = size.2.2 % noteCell row.1 := by
    unfold bandLine at ordinary
    split at ordinary <;> try contradiction
    rename_i side selected
    exact (cell.2 side selected).2.trans (by rw [measure])
  unfold marginBlocked
  simp only [room,(native_depth reader row good).1,(native_depth .spec row good).1]
  cases reader <;> simp [columnRoom,depth_gap,inset,note_fit _ _ _ _ cell.1 bound] <;> rfl

/-- A single sidenote fits the vertical page. -/
private theorem margin_blocked_witness :
    marginBlocked .rust notedDocument notedFrame (30,60,30) (placedSide,outputLineExample) =
      marginBlocked .spec notedDocument notedFrame (30,60,30) (placedSide,outputLineExample) :=
  margin_blocked .rust notedDocument notedFrame _ ⟨2,by decide⟩ (placedSide,outputLineExample)
    rfl rfl (by unfold noteHeight; decide) (margin_cell _ _ _ _ (by rfl : readNote .spec notedDocument
      notedFrame markedNote = .ok placedSide)) rfl

/-- A parallel overflow uses the same code as an oversize body line. -/
def bandOverflow : String := "layout.line-does-not-fit"

/-- The ordinary code on a horizontal page. -/
def footOverflow : String := "layout.footnote-does-not-fit"

/-- The ordinary code on a vertical page. -/
def sideOverflow : String := "layout.sidenote-does-not-fit"

/-- Rust uses the stored note class while the other implementations consult the page. -/
def marginReason (reader : SavedReader) (vertical : Bool) (row : NoteLine) : String :=
  match reader,row.1.mode with
  | .rust,.inl side => if side then sideOverflow else footOverflow
  | .racket,.inr _ => bandOverflow
  | _,_ => if vertical then sideOverflow else footOverflow

/-- Every reported interval is the range of the failing line in the original note. -/
def noteProblem (code : String) (row : NoteLine) : String × ParagraphFailure :=
  (row.1.block.id,code,row.2.range)

/-- The direction check during decoding supplies the refusal code for the original note. -/
theorem margin_reason (reader : SavedReader) (frame : DocumentFrame) (row : NoteLine)
    (size : marginCell frame row.1) (ordinary : bandLine row = false) :
    noteProblem (marginReason reader frame.vertical row) row =
      (row.1.block.id,(if frame.vertical then sideOverflow else footOverflow),row.2.range) := by
  cases h : row.1.mode with
  | inl side =>
    have selected := (size.2 side h).1
    cases reader <;> simp only [noteProblem,marginReason,h,selected]
  | inr => simp [bandLine,h] at ordinary

/-- The page and the stored kind agree for a saved sidenote. -/
private theorem margin_reason_witness :
    noteProblem (marginReason .rust noteFrame.vertical (preparedSide,outputLineExample))
        (preparedSide,outputLineExample) =
      (preparedSide.block.id,(if noteFrame.vertical then sideOverflow else footOverflow),outputLineExample.range) :=
  margin_reason .rust noteFrame (preparedSide,outputLineExample) margin_cell_witness rfl

/-- No assumptions are needed about unselected rows or unplaced notes. -/
def validAreas (body : JsonDatum) (frame : DocumentFrame) (size : GridSize)
    (columns : Fin 2147483648) (blocks : List PreparedBlock) (areas : OrderedNotes) : Prop :=
  readFrame .spec body = .ok frame ∧ frame.grid = .page size columns ∧
  (∀ row ∈ areas.1, capacityRow frame blocks row ∧ bandLine row = false) ∧
  (∀ row ∈ areas.2, capacityRow frame blocks row ∧ bandLine row = true)

/-- Membership and the two tags follow from the actual output of stable ordering. -/
theorem valid_areas (rows : ClassRows) (width : Char → Option Char) (compose : ParagraphEngine)
    (size : GridSize) (columns : Fin 2147483648) (points : List (Option Nat)) (assets : Attachments)
    (line : Nat) (body : JsonDatum) (frame : DocumentFrame) (blocks : List PreparedBlock)
    (notes : List ComposedNote)
    (valid : registeredDomain rows width compose size columns points assets line (.document body frame blocks) notes)
    (heights : placedHeights compose rows width) :
    validAreas body frame size columns blocks (orderNotes .spec (blocks.map (·.id)) notes) := by
  have checked := capacity_rows _ _ _ _ _ _ _ _ _ _ _ _ valid heights
  refine ⟨valid.1.1.1.1.1.1.1.2.1,valid.1.1.2.1,?_,?_⟩
  · intro row member
    obtain ⟨used,tag⟩ := (ordered_line _ _ row).1.mp member
    exact ⟨checked row used,tag⟩
  · intro row member
    obtain ⟨used,tag⟩ := (ordered_line _ _ row).2.mp member
    exact ⟨checked row used,tag⟩

/-- The original example contains a margin note and reaches the capacity check. -/
private theorem valid_areas_witness :
    validAreas notedDocument notedFrame (30,60,30) ⟨2,by decide⟩ [notedBody]
      (orderNotes .spec ([notedBody].map (·.id)) [(placedSide,composedExample)]) :=
  valid_areas _ _ _ _ _ _ _ _ _ _ _ _ (placed_domain composedExample) example_heights

/-- A rejected note contributes an identifier, a code and both ends of its original range. -/
abbrev NoteIssue := String × ParagraphFailure

/-- Haskell builds the list of failures.
The other readers need only its first entry. -/
def noteIssues (reader : SavedReader) (items : List NoteLine) (test : NoteLine → Bool)
    (emit : NoteLine → NoteIssue) : List NoteIssue :=
  match reader with
  | .haskell => (items.filter test).map emit
  | _ => ((items.find? test).map emit).toList

/-- Every reader selects the leftmost failing occurrence. -/
theorem note_issues (reader : SavedReader) (items : List NoteLine) (test : NoteLine → Bool)
    (emit : NoteLine → NoteIssue) :
    (noteIssues reader items test emit).head? = (items.find? test).map emit := by
  cases reader <;> simp [noteIssues,List.head?_filter]

/-- Two failing lines leave the first interval in the response. -/
private theorem note_issues_witness :
    (noteIssues .haskell [(placedSide,outputLineExample),(sampleBand,outputLineExample)]
      (fun _ => true) (noteProblem bandOverflow)).head? =
    ([(placedSide,outputLineExample),(sampleBand,outputLineExample)].find? (fun _ => true)).map
      (noteProblem bandOverflow) :=
  note_issues .haskell _ _ _

/-- The returned identifier and interval must belong to an actual row after a passing prefix. -/
theorem first_note_issue (reader : SavedReader) (items : List NoteLine) (test : NoteLine → Bool)
    (emit : NoteLine → NoteIssue) (failure : NoteIssue) :
    (noteIssues reader items test emit).head? = some failure ↔
      ∃ before row after, items = before ++ row :: after ∧
        before.all (fun prior => !test prior) = true ∧ test row = true ∧ emit row = failure := by
  rw [note_issues]
  constructor
  · intro selected
    obtain ⟨row,hit,eq⟩ := Option.map_eq_some_iff.mp selected
    obtain ⟨bad,prior,later,split,ok⟩ := List.find?_eq_some_iff_append.mp hit
    exact ⟨prior,row,later,split,List.all_eq_true.mpr ok,bad,eq⟩
  · rintro ⟨prior,row,later,split,ok,bad,eq⟩
    exact Option.map_eq_some_iff.mpr ⟨row,
      List.find?_eq_some_iff_append.mpr ⟨bad,prior,later,split,List.all_eq_true.mp ok⟩,eq⟩

/-- A passing prefix excludes the earlier row even when both ranges are equal. -/
private theorem first_note_issue_witness :
    let items : List NoteLine := [(placedSide,outputLineExample),(sampleBand,outputLineExample)]
    let emit := noteProblem bandOverflow
    let failure := emit (sampleBand,outputLineExample)
    (noteIssues .ocaml items bandLine emit).head? = some failure ↔
      ∃ before row after, items = before ++ row :: after ∧
        before.all (fun prior => !bandLine prior) = true ∧ bandLine row = true ∧ emit row = failure :=
  first_note_issue .ocaml _ _ _ _

/-- Only members of the inspected area can contribute a selected row. -/
private theorem common_issues (reader : SavedReader) (items : List NoteLine) (p q : NoteLine → Bool)
    (left right : NoteLine → NoteIssue) (same : ∀ row ∈ items, p row = q row ∧ left row = right row) :
    (noteIssues reader items p left).head? = (items.find? q).map right := by
  rw [note_issues]
  induction items with
  | nil => rfl
  | cons first rest ih =>
    obtain ⟨test,emit⟩ := same first (by simp)
    have tail := ih (fun row used => same row (List.mem_cons_of_mem _ used))
    cases result : q first <;> simp [List.find?,test,result,emit,tail]

/-- The Racket response inspects the selected row again to choose the diagnostic. -/
def bandProblem (reader : SavedReader) (vertical : Bool) (row : NoteLine) : NoteIssue :=
  match reader with
  | .racket => noteProblem (if bandLine row then bandOverflow else marginReason reader vertical row) row
  | _ => noteProblem bandOverflow row

/-- Rust tests the band before the ordinary rows.
The two functional searches and the Racket disjunction retain the same priority. -/
def noteOverflow (reader : SavedReader) (body : JsonDatum) (frame : DocumentFrame)
    (size : GridSize) (blocks : List PreparedBlock) (areas : OrderedNotes) : Option NoteIssue :=
  let margin := fun row => noteProblem (marginReason reader frame.vertical row) row
  let bands := noteIssues reader areas.2 (bandBlocked reader body frame size) (bandProblem reader frame.vertical)
  let margins := noteIssues reader areas.1 (marginBlocked reader body frame size) margin
  let targets := match reader with
    | .rust | .ocaml => areas.1
    | _ => areas.1 ++ areas.2
  let titles := noteIssues reader targets (noteOnTitle blocks) margin
  let bandFailure := bands.head?
  let marginFailure := margins.head?
  match reader with
  | .rust => match bandFailure with
    | some issue => some issue
    | none => marginFailure.orElse (fun _ => titles.head?)
  | .haskell => (bands ++ margins ++ titles).head?
  | .ocaml =>
    match bandFailure,marginFailure.orElse (fun _ => titles.head?) with
    | some issue,_ => some issue
    | none,other => other
  | .racket => bandFailure.orElse fun _ => marginFailure.orElse fun _ => titles.head?
  | .spec => bandFailure.orElse fun _ => marginFailure

/-- The first failing band row takes priority over every margin refusal.
The title fallback has no witnesses on a validated page. -/
theorem note_overflow (reader : SavedReader) (body : JsonDatum) (frame : DocumentFrame)
    (size : GridSize) (columns : Fin 2147483648) (blocks : List PreparedBlock) (areas : OrderedNotes)
    (valid : validAreas body frame size columns blocks areas) :
    noteOverflow reader body frame size blocks areas = noteOverflow .spec body frame size blocks areas := by
  obtain ⟨fields,paged,ordinary,parallel⟩ := valid
  let band := areas.2.find? (bandBlocked .spec body frame size)
  let margin := areas.1.find? (marginBlocked .spec body frame size)
  let report := fun row => noteProblem (if frame.vertical then sideOverflow else footOverflow) row
  let emit := fun r row => noteProblem (marginReason r frame.vertical row) row
  have bands (r : SavedReader) :
      (noteIssues r areas.2 (bandBlocked r body frame size) (bandProblem r frame.vertical)).head? =
        band.map (noteProblem bandOverflow) := by
    apply common_issues
    intro row used
    have checked := parallel row used
    refine ⟨band_blocked _ _ _ _ _ _ fields paged checked.1.1,?_⟩
    cases r <;> simp [bandProblem,checked.2]
  have margins (r : SavedReader) :
      (noteIssues r areas.1 (marginBlocked r body frame size) (emit r)).head? = margin.map report := by
    apply common_issues
    intro row used
    have checked := ordinary row used
    exact ⟨margin_blocked _ _ _ _ _ _ fields paged checked.1.1 checked.1.2.1 checked.2,
      margin_reason r frame row checked.1.2.1 checked.2⟩
  have titles (r : SavedReader) :
      (noteIssues r (areas.1 ++ areas.2) (noteOnTitle blocks) (emit r)).head? = none ∧
      (noteIssues r areas.1 (noteOnTitle blocks) (emit r)).head? = none := by
    have left : areas.1.find? (noteOnTitle blocks) = none := by
      apply List.find?_eq_none.mpr
      intro row used
      simp [(ordinary row used).1.2.2]
    have right : areas.2.find? (noteOnTitle blocks) = none := by
      apply List.find?_eq_none.mpr
      intro row used
      simp [(parallel row used).1.2.2]
    simp [note_issues,List.find?_append,left,right]
  unfold noteOverflow
  dsimp only
  unfold emit at margins titles
  cases reader <;> simp only [List.head?_append,bands,margins,titles]
  all_goals cases band <;> cases margin <;> rfl

/-- One marked band line is a unit deeper than the vertical column. -/
def tallBand : JsonDatum :=
  .object [("id".toList,.text ['b']),("kind".toList,.text "parallel".toList),
    ("anchor".toList,.object [("block_id".toList,.text ['p']),("offset".toList,.number 0)]),
    ("text".toList,.object [("source".toList,.text ['注']),("frame".toList,.text "full-em".toList),
      ("size".toList,.object [("inline".toList,.number 5),("block".toList,.number 9)]),
      ("clusters".toList,.array [.object [("range".toList,.array [.number 0,.number 3]),
        ("advance".toList,.number 5)]])])]

/-- Both notes refer to a body paragraph on the page with a parallel area. -/
def overflowPage : JsonDatum :=
  .object [("writing_mode".toList,.text "vertical-rl".toList),("page".toList,noteField "page" noteDocument),
    ("blocks".toList,.array [notedBlock]),("notes".toList,.array [markedNote,tallBand])]

/-- The reserved area leaves the eight-unit body depth intact. -/
def overflowFrame : DocumentFrame := {noteFrame with blocks := [notedBlock]}

/-- The referenced paragraph inherits all 32 units of the page measure. -/
def overflowBody : PreparedBlock :=
  let fields := match noteField "text" markedNote with | .object fields => fields | _ => []
  { notedBody with text := inheritedText overflowFrame fields }

/-- The body paragraph reaches the comparison with the measured page settings. -/
private theorem overflow_body_ready :
    readBlock .spec (paragraphFields .spec (readStyle .spec) true) overflowFrame notedBlock =
      .ok overflowBody := by rfl

/-- Each of the three cells in the reserved measure is five units wide. -/
def overflowBand : PreparedNote :=
  let text := inheritedText {overflowFrame with measure := 15}
    (match noteField "text" tallBand with | .object fields => fields | _ => [])
  ⟨⟨"b",.body,text⟩,"p",0,.inr 15,0,paragraphStyle .spec text⟩

/-- Both rows cover exactly one three-byte character in their respective notes. -/
def overflowingAreas : OrderedNotes :=
  ([(preparedSide,⟨(0,3),(0,0),(6,6),[],[],[]⟩)],[(overflowBand,⟨(0,3),(0,0),(5,9),[],[],[]⟩)])

/-- The two measured notes have the target and cell sizes supplied by the page. -/
private theorem overflowing_areas_valid :
    validAreas overflowPage overflowFrame (8,47,32) ⟨1,by decide⟩ [overflowBody] overflowingAreas := by
  have parsed : measuredNotes .spec overflowPage overflowFrame = .ok [preparedSide,overflowBand] := by rfl
  have cells := margin_cells _ _ _ parsed
  refine ⟨rfl,rfl,?_,?_⟩
  · intro row used
    simp only [overflowingAreas,List.mem_singleton] at used
    subst row
    exact ⟨⟨by unfold noteHeight; decide,cells preparedSide (by simp),rfl⟩,rfl⟩
  · intro row used
    simp only [overflowingAreas,List.mem_singleton] at used
    subst row
    exact ⟨⟨by unfold noteHeight; decide,cells overflowBand (by simp),rfl⟩,rfl⟩

/-- A real band failure takes priority over an earlier declaration of an oversize margin note. -/
private theorem note_overflow_witness :
    noteOverflow .haskell overflowPage overflowFrame (8,47,32) [overflowBody] overflowingAreas =
      noteOverflow .spec overflowPage overflowFrame (8,47,32) [overflowBody] overflowingAreas :=
  note_overflow .haskell _ _ _ _ _ _ overflowing_areas_valid

/-- The selected message can be identified even when both searches succeed. -/
private theorem refused_band_example (reader : SavedReader) :
    marginBlocked .spec overflowPage overflowFrame (8,47,32) (preparedSide,⟨(0,3),(0,0),(6,6),[],[],[]⟩) =
      true ∧ noteOverflow reader overflowPage overflowFrame (8,47,32) [overflowBody] overflowingAreas =
        some ("b",bandOverflow,0,3) := by
  rw [note_overflow reader _ _ _ _ _ _ overflowing_areas_valid]
  exact ⟨rfl,rfl⟩

/-- The table check can use every selected line without testing note capacity again. -/
def fittingNotes (body : JsonDatum) (frame : DocumentFrame) (size : GridSize) (areas : OrderedNotes) : Prop :=
  (∀ row ∈ areas.1, marginBlocked .spec body frame size row = false) ∧
  (∀ row ∈ areas.2, bandBlocked .spec body frame size row = false)

/-- A missing refusal means every individual row fits an empty column in its own area. -/
theorem overflow_clear (body : JsonDatum) (frame : DocumentFrame) (size : GridSize)
    (blocks : List PreparedBlock) (areas : OrderedNotes) :
    noteOverflow .spec body frame size blocks areas = none ↔ fittingNotes body frame size areas := by
  simp only [noteOverflow,note_issues,fittingNotes]
  cases first : areas.2.find? (bandBlocked .spec body frame size) with
  | some row =>
    have used := List.mem_of_find?_eq_some first
    have bad := List.find?_some first
    simp only [Option.map_some,Option.orElse,reduceCtorEq,false_iff]
    intro ready
    rw [ready.2 row used] at bad
    contradiction
  | none =>
    have good := List.find?_eq_none.mp first
    have allGood : ∀ row ∈ areas.2, bandBlocked .spec body frame size row = false := by
      intro row used
      exact Bool.eq_false_iff.mpr (good row used)
    rw [and_iff_left allGood]
    simp [Option.orElse,List.find?_eq_none]

/-- The transition can also succeed with a nonempty margin. -/
private theorem overflow_clear_witness :
    noteOverflow .spec notedDocument notedFrame (30,60,30) [notedBody]
        (orderNotes .spec ([notedBody].map (·.id)) [(placedSide,composedExample)]) = none ↔
    fittingNotes notedDocument notedFrame (30,60,30)
        (orderNotes .spec ([notedBody].map (·.id)) [(placedSide,composedExample)]) :=
  overflow_clear _ _ _ _ _

/-- When a note overflows, replace the entire response with the refusal.
All other page preparation steps receive the two ordered collections and the original reports. -/
def overflowAnswer (reader : SavedReader) (next : OrderedContent) : OrderedContent :=
  fun areas reports route points assets styles line id input =>
    let proceed := fun (_ : Unit) => next areas reports route points assets styles line id input
    match route,input with
    | .paginated size _,.document body frame blocks =>
      match noteOverflow reader body frame size blocks areas with
      | some (key,problem) => .inr (documentFailure reader id key problem)
      | none => proceed ()
    | _,_ => proceed ()

/-- A refused line produces the same bytes, even when later page computations differ. -/
theorem overflow_answer (reader : SavedReader) (body : JsonDatum) (frame : DocumentFrame)
    (size : GridSize) (columns : Fin 2147483648) (blocks : List PreparedBlock) (areas : OrderedNotes)
    (reports : List JsonDatum) (points : List (Option Nat)) (assets : Attachments) (line : Nat)
    (id : String) (before after : OrderedContent) (valid : validAreas body frame size columns blocks areas)
    (pages : fittingNotes body frame size areas →
      before areas reports (.paginated size columns) points assets
        (blockStyles .spec (.document body frame blocks)) line id (.document body frame blocks) =
      after areas reports (.paginated size columns) points assets
        (blockStyles .spec (.document body frame blocks)) line id (.document body frame blocks)) :
    overflowAnswer reader before areas reports (.paginated size columns) points assets
        (blockStyles .spec (.document body frame blocks)) line id (.document body frame blocks) =
    overflowAnswer .spec after areas reports (.paginated size columns) points assets
        (blockStyles .spec (.document body frame blocks)) line id (.document body frame blocks) := by
  simp only [overflowAnswer,note_overflow reader _ _ _ _ _ _ valid]
  cases h : noteOverflow .spec body frame size blocks areas with
  | none => exact pages ((overflow_clear _ _ _ _ _).mp h)
  | some issue =>
    obtain ⟨block,failure⟩ := issue
    exact congrArg Sum.inr (limit_record reader id block failure).2

/-- The same refusal replaces both computations for the page with two rejected rows. -/
private theorem overflow_answer_witness :
    let input := BlockRequest.document overflowPage overflowFrame [overflowBody]
    let route := LayoutRoute.paginated (8,47,32) ⟨1,by decide⟩
    let assets : Attachments := ⟨[preparedSide,overflowBand],[],[]⟩
    overflowAnswer .racket areaMarker overflowingAreas [] route [none,none,none] assets
        (blockStyles .spec input) 1 "n" input =
    overflowAnswer .spec areaMarker overflowingAreas [] route [none,none,none] assets
        (blockStyles .spec input) 1 "n" input :=
  overflow_answer .racket _ _ _ _ _ _ [] _ _ _ _ areaMarker areaMarker overflowing_areas_valid
    (by intros; rfl)

/-- Check note capacity before the remaining table and page operations. -/
def overflowRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (prepare : LinePreparation) (place : LinePlacement)
    (pages : OrderedContent) : List (List UInt8) → Transcript :=
  orderedRun reader rows width ideograph prepare place (overflowAnswer reader pages)

/-- The continuation is needed only when every note fits.
The assumptions on line placement apply only to successful compositions. -/
theorem overflow_calls (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (first second : LinePreparation)
    (left right : LinePlacement)
    (inputs : ∀ value, registrationInput rows width value → first value = second value)
    (placed : ∀ value path warning, registrationInput rows width value → chosenLines second value path warning →
      left value path warning = right value path warning)
    (depths : placedHeights (searchedParagraph .spec second right) rows width)
    (before after : OrderedContent)
    (pages : ∀ size columns points assets line id body frame blocks notes,
      registeredDomain rows width (searchedParagraph .spec second right) size columns points assets line
        (.document body frame blocks) notes →
      fittingNotes body frame size (orderNotes .spec (blocks.map (·.id)) notes) →
      before (orderNotes .spec (blocks.map (·.id)) notes) (noteReports .spec notes)
        (.paginated size columns) points assets (blockStyles .spec (.document body frame blocks))
        line id (.document body frame blocks) =
      after (orderNotes .spec (blocks.map (·.id)) notes) (noteReports .spec notes)
        (.paginated size columns) points assets (blockStyles .spec (.document body frame blocks))
        line id (.document body frame blocks))
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    overflowRun reader rows width ideograph first left before chunks =
      overflowRun .spec rows width (fun _ => false) second right after parts := by
  apply ordered_calls reader rows checked _ _ _ _ _ _ inputs placed _ _ _ chunks parts bytes
  intro size columns points assets line id body frame blocks notes valid
  exact overflow_answer reader body frame size columns blocks _ _ points assets line id before after
    (valid_areas _ _ _ _ _ _ _ _ _ _ _ _ valid depths)
    (pages size columns points assets line id body frame blocks notes valid)

/-- The sample layout is nonempty and has a positive bounded depth. -/
private theorem example_search_depth (width : Char → Option Char) :
    placedHeights (searchedParagraph .spec exampleBreaks examplePlacement) [] width := by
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

/-- The byte stream can be split inside an identifier. -/
private theorem overflow_calls_witness :
    overflowRun .haskell [] (fun _ => none) (fun _ => false) exampleBreaks examplePlacement
      areaMarker [noteMessages.take 8,noteMessages.drop 8] =
    overflowRun .spec [] (fun _ => none) (fun _ => false) exampleBreaks examplePlacement
      areaMarker [noteMessages] :=
  overflow_calls .haskell [] (by decide) _ _ _ _ _ _ (by intros; rfl) (by intros; rfl)
    (example_search_depth _) _ _ (by intros; rfl) _ _ (by simp)

/-- The shared placement has positive bounded depths for the note lines it produces. -/
theorem overflow_run (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (prepare : LinePreparation)
    (place : LinePlacement)
    (depths : placedHeights (searchedParagraph .spec prepare place) rows width)
    (pages : OrderedContent)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    overflowRun reader rows width ideograph prepare place pages chunks =
      overflowRun .spec rows width (fun _ => false) prepare place pages parts := by
  exact overflow_calls reader rows checked _ _ _ _ _ _ (by intros; rfl) (by intros; rfl)
    depths _ _ (by intros; rfl) chunks parts bytes

/-- An empty leading chunk leaves the final result intact. -/
private theorem overflow_run_witness :
    overflowRun .ocaml [] (fun _ => none) (fun _ => true) exampleBreaks examplePlacement
      areaMarker [[],noteMessages] =
    overflowRun .spec [] (fun _ => none) (fun _ => false) exampleBreaks examplePlacement
      areaMarker [noteMessages] :=
  overflow_run .ocaml [] (by decide) _ _ _ _ (example_search_depth _) _ _ _ (by simp)

/-- The six comparisons use common line preparation, placement and page search after note admission. -/
theorem overflow_pairs (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool)
    (prepare : LinePreparation) (place : LinePlacement)
    (depths : placedHeights (searchedParagraph .spec prepare place) rows width)
    (next : OrderedContent) (r h o k : List (List UInt8))
    (hsBytes : r.flatten = h.flatten) (mlBytes : r.flatten = o.flatten) (rkBytes : r.flatten = k.flatten) :
    sixTranscripts (overflowRun .rust rows width ideograph prepare place next r)
      (overflowRun .haskell rows width ideograph prepare place next h)
      (overflowRun .ocaml rows width ideograph prepare place next o)
      (overflowRun .racket rows width ideograph prepare place next k) := by
  rw [overflow_run .rust rows checked _ _ _ _ depths _ r r rfl,overflow_run .haskell rows checked _ _ _ _ depths _ h r hsBytes.symm,
    overflow_run .ocaml rows checked _ _ _ _ depths _ o r mlBytes.symm,overflow_run .racket rows checked _ _ _ _ depths _ k r rkBytes.symm]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- Each reader receives the notes across different byte partitions. -/
private theorem overflow_pairs_witness :
    sixTranscripts (overflowRun .rust [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement areaMarker [noteMessages])
      (overflowRun .haskell [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement areaMarker [noteMessages.take 17,noteMessages.drop 17])
      (overflowRun .ocaml [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement areaMarker [noteMessages,[]])
      (overflowRun .racket [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement areaMarker [[],noteMessages]) :=
  overflow_pairs [] (by decide) (fun _ => some '=') (fun _ => false)
    exampleBreaks examplePlacement (example_search_depth _) areaMarker [noteMessages] [noteMessages.take 17,noteMessages.drop 17]
    [noteMessages,[]] [[],noteMessages] (by simp) (by simp) (by simp)

end Jlreq.Wire
