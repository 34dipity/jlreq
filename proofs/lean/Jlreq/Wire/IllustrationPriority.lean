-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Wire.LayoutRows

/-!
# Illustration refusal order

Every reference identifies a unique body paragraph before any page work starts.
The implementations reject the first oversized illustration in the input array.
The remaining page computation receives only nonempty documents whose pictures fit an empty column.
-/

namespace Jlreq.Wire

/-- Haskell and OCaml index nonbody blocks while Racket indexes heading keys. -/
def pictureBlocked (reader : SavedReader) (blocks : List PreparedBlock) (name : String) : Bool :=
  blocks.any fun b => b.id == name &&
    match reader with
    | .haskell | .ocaml => match b.role with | .body => false | _ => true
    | .racket => requiresHeadingPage b.role
    | .rust | .spec => false

/-- The cluster index preserves the name of the body paragraph. -/
private theorem indexed_block (block : PreparedBlock) (mark : AttachmentMark)
    (found : markPair mark ∈ markBlock (referenceEntry block)) :
    block.id = mark.target ∧ block.role = .body := by
  rw [reference_entry] at found
  cases kind : block.role <;> simp [kind] at found
  unfold savedClusterStarts at found
  split at found <;> simp [markPair] at found
  obtain ⟨_,_,key,_⟩ := found
  exact ⟨key,rfl⟩

/-- A resolved mark names a block in the same document. -/
private theorem present_block (blocks : List PreparedBlock) (mark : AttachmentMark)
    (found : markPair mark ∈ bodyIndex blocks) : mark.target ∈ blocks.map (·.id) := by
  obtain ⟨entry,member,ref⟩ := List.mem_flatMap.mp found
  obtain ⟨block,inside,rfl⟩ := List.mem_map.mp member
  exact List.mem_map.mpr ⟨block,inside,(indexed_block block mark ref).1⟩

/-- A unique resolved target cannot also name a heading or an endnote. -/
theorem picture_target (reader : SavedReader) (blocks : List PreparedBlock) (mark : AttachmentMark)
    (unique : (blocks.map (·.id)).Nodup)
    (found : markPair mark ∈ bodyIndex blocks) :
    pictureBlocked reader blocks mark.target = false := by
  induction blocks with
  | nil => rfl
  | cons first rest ih =>
    rw [List.map_cons,List.nodup_cons] at unique
    simp only [bodyIndex,List.map_cons,List.flatMap_cons,List.mem_append] at found
    rcases found with head | tail
    · obtain ⟨key,role⟩ := indexed_block first mark head
      have absent : ∀ b ∈ rest, b.id ≠ mark.target := by
        intro b member same
        exact unique.1 (List.mem_map.mpr ⟨b,member,same.trans key.symm⟩)
      have clear : pictureBlocked reader rest mark.target = false := by
        simp only [pictureBlocked,List.any_eq_false]
        intro b member
        simp [absent b member]
      unfold pictureBlocked at clear ⊢
      rw [List.any_cons,clear,role]
      cases reader <;> simp [requiresHeadingPage]
    · have other : first.id ≠ mark.target := by
        intro eq
        exact unique.1 (eq.symm ▸ present_block rest mark tail)
      have later := ih unique.2 tail
      unfold pictureBlocked at later ⊢
      simp [other,later]

/-- The title precedes the body and an endnote follows the body. -/
private theorem picture_target_witness :
    pictureBlocked .ocaml [markedTitle,markedParagraph,markedEnding] "p" = false :=
  picture_target .ocaml [markedTitle,markedParagraph,markedEnding] ⟨"fig","p",3⟩
    (by decide) (by decide)

/-- Rust counts cells and intervening gaps.
The other implementations add the last cell to the distance between the first and last lines. -/
def pictureDepth (reader : SavedReader) (em gap lines : Nat) : Nat :=
  match reader with
  | .rust | .spec => em * lines + gap * (lines - 1)
  | .haskell | .ocaml | .racket => (((lines : Int) - 1) * (em + (gap : Int)) + em).toNat

/-- Both counts give the usable depth without the separate area for parallel notes. -/
theorem picture_depth (reader : SavedReader) (em gap lines : Nat) :
    pictureDepth reader em gap lines = em * lines + gap * (lines - 1) := by
  have eq : (((lines : Int) - 1) * (em + (gap : Int)) + em).toNat =
      em * lines + gap * (lines - 1) := by
    cases lines with
    | zero => simp [Int.neg_mul]; omega
    | succ n =>
      simp only [Int.natCast_succ,Int.add_sub_cancel,Nat.succ_sub_one,Nat.mul_succ]
      rw [Int.mul_add,Int.mul_comm (n : Int) (em : Int),Int.mul_comm (n : Int) (gap : Int)]
      simp only [← Int.natCast_mul]
      omega
  cases reader <;> first | rfl | exact eq

/-- Eight cells with four units of leading leave ninety-two units for an illustration. -/
private theorem picture_depth_witness :
    pictureDepth .haskell 8 4 8 = 8 * 8 + 4 * ((8 : Nat) - 1) :=
  picture_depth .haskell 8 4 8

/-- Test placement with the entire column still available.
When remaining depth equals capacity, a successful Rust placement has no overflow. -/
def pictureFlag (reader : SavedReader) (blocks : List PreparedBlock)
    (width depth : Nat) (p : PreparedPicture) : Bool :=
  match reader with
  | .rust => if p.depth > depth ∨ p.inline > width then true else !(decide (p.depth ≤ depth))
  | .haskell | .ocaml | .racket =>
    decide (p.inline > width) || decide (p.depth > depth) ||
      (p.wrap.isSome && pictureBlocked reader blocks p.mark.target)
  | .spec => decide (p.inline > width ∨ p.depth > depth)

/-- The dimensions alone decide whether the whole illustration can fit on a fresh column. -/
theorem picture_flag (reader : SavedReader) (blocks : List PreparedBlock)
    (width depth : Nat) (p : PreparedPicture)
    (unique : (blocks.map (·.id)).Nodup) (found : markPair p.mark ∈ bodyIndex blocks) :
    pictureFlag reader blocks width depth p = decide (p.inline > width ∨ p.depth > depth) := by
  have clear := picture_target reader blocks p.mark unique found
  cases reader <;> simp [pictureFlag,clear]
  by_cases d : depth < p.depth <;> simp [d,show p.depth ≤ depth ↔ ¬depth < p.depth by omega]

/-- A wrapped illustration touches both outer limits. -/
def touchingPicture : PreparedPicture :=
  ⟨⟨"fit","p",3⟩,32,92,(2,1),some ⟨"inline-start",4,1⟩⟩

/-- Changing either strict comparison to an inclusive one rejects the illustration. -/
private theorem picture_flag_witness :
    pictureFlag .racket [markedTitle,markedParagraph] 32 92 touchingPicture =
      decide (touchingPicture.inline > 32 ∨ touchingPicture.depth > 92) :=
  picture_flag .racket [markedTitle,markedParagraph] 32 92 touchingPicture (by decide) (by decide)

/-- Preserve the actual lookup order and the error for an empty Haskell selection. -/
def pictureScan (reader : SavedReader) (flag : PreparedPicture → Bool)
    (pictures : List PreparedPicture) : Except String (Option String) :=
  match reader with
  | .rust => .ok (pictures.findSome? fun p => if flag p then some p.mark.id else none)
  | .haskell =>
    if pictures.any flag then
      match pictures.filter flag with
      | p :: _ => .ok (some p.mark.id)
      | [] => .error "missing illustration"
    else .ok none
  | .ocaml | .racket | .spec => .ok ((pictures.find? flag).map (·.mark.id))

/-- Filtering after the existence test always returns a first element on success. -/
theorem picture_scan (reader : SavedReader) (flag : PreparedPicture → Bool)
    (pictures : List PreparedPicture) :
    pictureScan reader flag pictures = .ok ((pictures.find? flag).map (·.mark.id)) := by
  induction pictures with
  | nil => cases reader <;> rfl
  | cons p rest ih =>
    cases reader <;> cases h : flag p <;>
      simp [pictureScan,h,List.findSome?,List.find?] at ih ⊢ <;> exact ih

/-- A second failing picture must not replace the first failing name. -/
def boundaryPictures : List PreparedPicture :=
  [touchingPicture,⟨⟨"wide","p",0⟩,33,92,(2,1),none⟩,⟨⟨"deep","p",3⟩,32,93,(2,1),none⟩]

/-- A fitting prefix precedes two failing pictures. -/
private theorem picture_scan_witness :
    pictureScan .haskell (fun p => p.mark.id != "fit") boundaryPictures =
      .ok ((boundaryPictures.find? fun p => p.mark.id != "fit").map (·.mark.id)) :=
  picture_scan .haskell (fun p => p.mark.id != "fit") boundaryPictures

/-- The first violation depends on the body column, regardless of page rotation. -/
def firstPicture (reader : SavedReader) (blocks : List PreparedBlock) (width em gap lines : Nat)
    (pictures : List PreparedPicture) : Except String (Option String) :=
  pictureScan reader (pictureFlag reader blocks width (pictureDepth reader em gap lines)) pictures

/-- Predicate equality is needed only for members of the supplied list. -/
private theorem first_selected (left right : PreparedPicture → Bool) (pictures : List PreparedPicture)
    (same : ∀ p ∈ pictures, left p = right p) : pictures.find? left = pictures.find? right := by
  induction pictures with
  | nil => rfl
  | cons p rest ih =>
    simp only [List.find?_cons,same p List.mem_cons_self,
      ih (fun q mem => same q (List.mem_cons_of_mem _ mem))]

/-- Every reader selects the first oversize illustration in the original attachment order. -/
theorem first_picture (reader : SavedReader) (line : Nat) (frame : DocumentFrame)
    (blocks : List PreparedBlock) (assets : Attachments) (width em gap lines : Nat)
    (valid : resolvedReferences line frame blocks assets) :
    firstPicture reader blocks width em gap lines assets.pictures =
      .ok ((assets.pictures.find? fun p =>
        decide (p.inline > width ∨ p.depth > em * lines + gap * (lines - 1))).map (·.mark.id)) := by
  unfold firstPicture
  rw [picture_scan,picture_depth]
  have unique := List.nodup_append.mp valid.2.1
  congr 2
  apply first_selected
  intro p mem
  exact picture_flag reader blocks _ _ p unique.1 (valid.2.2.2.1 (List.mem_map.mpr ⟨p,mem,rfl⟩))

/-- The later picture exceeds the depth by one, after an earlier failure on width. -/
def boundaryAssets : Attachments := ⟨[],boundaryPictures,[]⟩

/-- Each illustration points at a cluster boundary of the same paragraph. -/
private theorem first_picture_witness :
    firstPicture .rust [markedParagraph] 32 8 4 8 boundaryAssets.pictures =
      .ok ((boundaryAssets.pictures.find? fun p =>
        decide (p.inline > 32 ∨ p.depth > 8 * 8 + 4 * ((8 : Nat) - 1))).map (·.mark.id)) :=
  first_picture .rust 1 sampleFrame [markedParagraph] boundaryAssets 32 8 4 8 (by
    unfold resolvedReferences
    decide)

/-- The byte range in every illustration refusal is empty at byte zero. -/
def pictureRefusal (reader : SavedReader) (name : String) : JsonDatum :=
  let bounds := match reader with
    | .haskell => rangeReply (0,0)
    | .rust | .ocaml | .racket | .spec => JsonDatum.array [.number 0,.number 0]
  .object [("refusal".toList,.object [(blockIdField.toList,.text name.toList),
    ("code".toList,.text "layout.illustration-does-not-fit".toList),("range".toList,bounds)])]

/-- A rejected illustration yields the same complete protocol reply, including any escaped identifier. -/
theorem picture_refusal (reader : SavedReader) (id name : String) :
    documentRecord reader id (pictureRefusal reader name) =
      documentRecord .spec id (pictureRefusal .spec name) := by
  apply document_envelope_bytes
  have e : pictureRefusal reader name = pictureRefusal .spec name := by cases reader <;> rfl
  rw [e]
  exact compact_chars reader _

/-- Both identifiers require escaping. -/
private theorem picture_refusal_witness :
    documentRecord .haskell "\n" (pictureRefusal .haskell "図\"") =
      documentRecord .spec "\n" (pictureRefusal .spec "図\"") :=
  picture_refusal .haskell "\n" "図\""

/-- OCaml and Racket have a fallback to the first picture when the body is empty. -/
def pictureChoice (reader : SavedReader) (blocks : List PreparedBlock)
    (pictures : List PreparedPicture) (issue : Except String (Option String)) : Except String (Option String) :=
  match reader,blocks,issue with
  | .ocaml,[],.ok none | .racket,[],.ok none =>
    match pictures with
    | [] => .error "missing illustration"
    | p :: _ => .ok (some p.mark.id)
  | _,_,_ => issue

/-- The pagination dispatcher excludes the fallback before any body work begins. -/
theorem picture_choice (reader : SavedReader) (blocks : List PreparedBlock)
    (pictures : List PreparedPicture) (issue : Except String (Option String)) (body : blocks ≠ []) :
    pictureChoice reader blocks pictures issue = issue := by
  cases blocks with
  | nil => contradiction
  | cons => cases reader <;> rfl

/-- An illustration that fits cannot force a refusal from the empty body branch. -/
private theorem picture_choice_witness :
    pictureChoice .ocaml [markedParagraph] [touchingPicture] (.ok none) = .ok none :=
  picture_choice .ocaml [markedParagraph] [touchingPicture] (.ok none) (by decide)

/-- Seek a strictly oversized dimension on the logical axes. -/
def pageViolation (width : Nat) (body : JsonDatum) (assets : Attachments) : Option PreparedPicture :=
  let page := noteField "page" body
  let em := noteNumber "em" page
  let gap := noteNumber "line_gap" page
  let lines := noteNumber "lines_per_column" page
  assets.pictures.find? fun p => decide (p.inline > width ∨ p.depth > em * lines + gap * (lines - 1))

/-- The remaining page computation receives a nonempty body with a grid and no oversized picture. -/
def fittingDomain (rows : ClassRows) (width : Char → Option Char) (geometry : GridSize)
    (columns : Fin 2147483648) (points : List (Option Nat)) (assets : Attachments) (line : Nat)
    (input : BlockRequest) : Prop :=
  layoutDomain rows width (.paginated geometry columns) points assets line input ∧
  match input with
  | .paragraph _ => False
  | .document body frame blocks =>
    frame.grid = .page geometry columns ∧ blocks ≠ [] ∧ pageViolation geometry.2.2 body assets = none

/-- A successful route has both the requested grid and at least one block. -/
private theorem page_selected (rows : ClassRows) (width : Char → Option Char)
    (geometry : GridSize) (columns : Fin 2147483648)
    (points : List (Option Nat)) (assets : Attachments) (line : Nat)
    (body : JsonDatum) (frame : DocumentFrame) (blocks : List PreparedBlock)
    (valid : layoutDomain rows width (.paginated geometry columns) points assets line (.document body frame blocks)) :
    frame.grid = .page geometry columns ∧ blocks ≠ [] := by
  have selected := valid.2.2
  unfold selectLayout at selected
  cases prepared : documentBuild .spec rows width (fun _ => false)
      (blocks.map (·.text)) (assets.notes.map (·.block.text)) with
  | error => simp [prepared,bind,Except.bind] at selected
  | ok =>
    simp only [prepared,bind,Except.bind,pure,Except.pure] at selected
    cases kind : frame.grid <;> cases blocks <;> simp [routeLayout,kind] at selected ⊢
    exact selected.1

/-- Dispatch to body preparation only after testing the entire figure array. -/
def illustrationAnswer (reader : SavedReader) (next : LayoutContent) : LayoutContent :=
  fun route points assets styles line id input =>
    match route,input with
    | .paginated geometry _,.document body _ blocks =>
      let page := noteField "page" body
      let issue := firstPicture reader blocks geometry.2.2 (noteNumber "em" page)
        (noteNumber "line_gap" page) (noteNumber "lines_per_column" page) assets.pictures
      match pictureChoice reader blocks assets.pictures issue with
      | .error message => .inl message
      | .ok (some key) => .inr (documentRecord reader id (pictureRefusal reader key))
      | .ok none => next route points assets styles line id input
    | _,_ => next route points assets styles line id input

/-- Evaluate the stream through the first page layout refusal. -/
def illustrationRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (engine : ParagraphEngine) (pages : LayoutContent) : List (List UInt8) → Transcript :=
  paragraphRun reader rows width ideograph engine (illustrationAnswer reader pages)

/-- Further page comparisons require only nonempty documents whose illustrations fit. -/
theorem illustration_calls (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (first second : ParagraphEngine)
    (agree : ∀ value, compositionDomain rows width value → first value = second value)
    (left right : LayoutContent)
    (pages : ∀ geometry columns points assets line id request,
      fittingDomain rows width geometry columns points assets line request →
      left (.paginated geometry columns) points assets (blockStyles .spec request) line id request =
        right (.paginated geometry columns) points assets (blockStyles .spec request) line id request)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    illustrationRun reader rows width ideograph first left chunks =
      illustrationRun .spec rows width (fun _ => false) second right parts := by
  apply paragraph_calls reader rows checked _ _ _ _ agree _ _ _ chunks parts bytes
  intro geometry columns points assets line id input valid
  cases input with
  | paragraph value =>
    have route := valid.2.2
    simp [selectLayout] at route
  | document body frame blocks =>
    obtain ⟨grid,nonempty⟩ := page_selected _ _ _ _ _ _ _ _ _ _ valid
    have refs : resolvedReferences line frame blocks assets := valid.1.2
    have select : ∀ r, firstPicture r blocks geometry.2.2 (noteNumber "em" (noteField "page" body))
        (noteNumber "line_gap" (noteField "page" body)) (noteNumber "lines_per_column" (noteField "page" body))
        assets.pictures = .ok ((pageViolation geometry.2.2 body assets).map (·.mark.id)) :=
      fun r => first_picture r line frame blocks assets _ _ _ _ refs
    simp only [illustrationAnswer,picture_choice _ _ _ _ nonempty,select]
    cases picked : pageViolation geometry.2.2 body assets with
    | none => exact pages _ _ _ _ _ _ _ ⟨valid,grid,nonempty,picked⟩
    | some p => exact congrArg Sum.inr (picture_refusal reader id p.mark.id)

/-- The earlier request crosses a byte boundary. -/
private theorem illustration_calls_witness :
    illustrationRun .haskell [] (fun _ => none) (fun _ => true) (fun _ => .ok composedExample) (fun _ _ _ _ => blockMarker)
      [paragraphMessages.take 8,paragraphMessages.drop 8] =
    illustrationRun .spec [] (fun _ => none) (fun _ => false) (fun _ => .ok composedExample) (fun _ _ _ _ => blockMarker)
      [paragraphMessages] :=
  illustration_calls .haskell [] (by decide) _ _ _ _ (by intros; rfl) _ _ (by intros; rfl) _ _ (by simp)

/-- When the remaining functions agree, the complete replies agree for every finite input. -/
theorem illustration_run (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (compose : ParagraphEngine) (next : LayoutContent)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    illustrationRun reader rows width ideograph compose next chunks =
      illustrationRun .spec rows width (fun _ => false) compose next parts := by
  exact illustration_calls reader rows checked _ _ _ _ (by intros; rfl) _ _ (by intros; rfl) chunks parts bytes

/-- The empty suffix has no effect on the result of the final paragraph. -/
private theorem illustration_run_witness :
    illustrationRun .ocaml [] (fun _ => none) (fun _ => true) (fun _ => .ok composedExample) (fun _ _ _ _ => blockMarker)
      [paragraphMessages,[]] =
    illustrationRun .spec [] (fun _ => none) (fun _ => false) (fun _ => .ok composedExample) (fun _ _ _ _ => blockMarker)
      [paragraphMessages] :=
  illustration_run .ocaml [] (by decide) _ _ _ _ _ _ (by simp)

/-- All six pairs preserve the terminal outcome and earlier records with common paragraph placement and remaining page computation. -/
theorem illustration_pairs (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool)
    (compose : ParagraphEngine) (next : LayoutContent) (r h o k : List (List UInt8))
    (hsBytes : r.flatten = h.flatten) (mlBytes : r.flatten = o.flatten) (rkBytes : r.flatten = k.flatten) :
    sixTranscripts (illustrationRun .rust rows width ideograph compose next r)
      (illustrationRun .haskell rows width ideograph compose next h)
      (illustrationRun .ocaml rows width ideograph compose next o)
      (illustrationRun .racket rows width ideograph compose next k) := by
  rw [illustration_run .rust rows checked _ _ _ _ r r rfl,illustration_run .haskell rows checked _ _ _ _ h r hsBytes.symm,
    illustration_run .ocaml rows checked _ _ _ _ o r mlBytes.symm,illustration_run .racket rows checked _ _ _ _ k r rkBytes.symm]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- Each reader receives the paragraph and document across different byte partitions. -/
private theorem illustration_pairs_witness :
    sixTranscripts (illustrationRun .rust [] (fun _ => some '=') (fun _ => false)
      (fun _ => .ok composedExample) (fun _ _ _ _ => blockMarker) [paragraphMessages])
      (illustrationRun .haskell [] (fun _ => some '=') (fun _ => false)
      (fun _ => .ok composedExample) (fun _ _ _ _ => blockMarker) [paragraphMessages.take 17,paragraphMessages.drop 17])
      (illustrationRun .ocaml [] (fun _ => some '=') (fun _ => false)
      (fun _ => .ok composedExample) (fun _ _ _ _ => blockMarker) [paragraphMessages,[]])
      (illustrationRun .racket [] (fun _ => some '=') (fun _ => false)
      (fun _ => .ok composedExample) (fun _ _ _ _ => blockMarker) [[],paragraphMessages]) :=
  illustration_pairs [] (by decide) (fun _ => some '=') (fun _ => false)
    (fun _ => .ok composedExample) (fun _ _ _ _ => blockMarker) [paragraphMessages] [paragraphMessages.take 17,paragraphMessages.drop 17]
    [paragraphMessages,[]] [[],paragraphMessages] (by simp) (by simp) (by simp)

end Jlreq.Wire
