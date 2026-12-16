-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Wire.PageFailure

/-!
# Shared headings in the page search

Rust first looks for the earliest run-in or cut-in heading without a following body.
The other readers check the next paragraph at the current position.
A search can move within a paragraph or advance by one paragraph.
The prefix invariant therefore restricts the comparison to positions the search can reach.
-/

namespace Jlreq.Wire

/-- Only a run-in or cut-in heading shares its line with the following body. -/
def sharesBody : RequestedRole → Bool
  | .shared .. => true
  | _ => false

/-- The writing direction comes from the measured paragraph. -/
def blockVertical (block : PreparedBlock) : Bool :=
  ruleString (noteField "writing_mode" block.text) == some "vertical-rl"

/-- A successful block read preserves the direction supplied by the document. -/
private theorem inherited_direction (frame : DocumentFrame) (item : JsonDatum) (block : PreparedBlock)
    (parsed : readBlock .spec (paragraphFields .spec (readStyle .spec) true) frame item = .ok block) :
    blockVertical block = frame.vertical := by
  simp only [readBlock,bind,Except.bind,pure,Except.pure] at parsed
  split at parsed <;> try contradiction
  rename_i prepared source
  split at parsed <;> try contradiction
  rename_i fields
  split at parsed <;> try contradiction
  cases parsed
  rw [(paragraph_coverage _ _ _ fields).1]
  unfold prepareBlock at source
  repeat' split at source
  all_goals first | contradiction | cases source; cases v : frame.vertical <;> simp [blockVertical,inheritedText,v,noteField,noteMember,memberValue,ruleString]

/-- No block can override the mode inherited by the previous heading. -/
theorem block_directions (frame : DocumentFrame) (items : List JsonDatum) (blocks : List PreparedBlock)
    (parsed : readBlocks .spec (paragraphFields .spec (readStyle .spec) true) frame items = .ok blocks) :
    ∀ block ∈ blocks, blockVertical block = frame.vertical := by
  induction items generalizing blocks with
  | nil => simp [readBlocks] at parsed; subst blocks; simp
  | cons x xs ih =>
    simp only [readBlocks,bind,Except.bind,pure,Except.pure] at parsed
    split at parsed <;> try contradiction
    rename_i a first
    split at parsed <;> try contradiction
    rename_i tail later
    cases parsed
    intro block member
    rcases List.mem_cons.mp member with rfl | next
    · exact inherited_direction _ _ _ first
    · exact ih _ later _ next

/-- The last heading inherits the vertical frame. -/
private theorem block_directions_witness :
    blockVertical unpairedBlock = unpairedFrame.vertical :=
  block_directions unpairedFrame unpairedFrame.blocks pageExample.blocks rfl unpairedBlock
    (by simp [pageExample])

/-- A heading is nonempty by admission.
The following paragraph may still be empty. -/
def pairReady (vertical : Bool) (block : PreparedBlock) : Prop :=
  blockReady block ∧ blockVertical block = vertical ∧
    (sharesBody block.role = true → sourceEmpty .spec block.text = false)

/-- Admission gives every block enough information to compare heading and body directions.
The offset list includes note entries only after the last block. -/
theorem admitted_pair (rows : ClassRows) (width : Char → Option Char) (compose : ParagraphEngine)
    (job : PageJob) (reports : List JsonDatum) (eligible : eligiblePage rows width compose job reports)
    (block : PreparedBlock) (used : block ∈ job.blocks) :
    pairReady job.frame.vertical block := by
  have ready := eligible_blocks rows width compose job reports eligible block used
  obtain ⟨points,line,notes,valid,_⟩ := eligible
  have parsed := valid.1.1.1.1.1.1.1.2.2
  have direction := block_directions job.frame job.frame.blocks job.blocks parsed block used
  have offsets := (page_offsets rows width job.size job.columns points job.assets line
    job.body job.frame job.blocks valid.1.1).1
  rw [← offsets] at used
  obtain ⟨⟨item,point⟩,member,same⟩ := List.mem_map.mp used
  change item = block at same
  subst item
  refine ⟨ready,direction,?_⟩
  intro sharing
  have title : requiresHeadingPage block.role = true := by
    cases role : block.role <;> simp_all only [sharesBody,requiresHeadingPage,Bool.false_eq_true]
  exact ((valid.1.2 (block,point) member).2.2 title).1

/-- An admitted page job may still end at a shared heading. -/
private theorem pair_example (compose : ParagraphEngine) :
    eligiblePage [] (fun _ => none) compose pageExample [] := by
  refine ⟨[none,none],1,[],unpaired_domain compose,?_,rfl,?_,?_⟩
  · simp [pageExample,orderNotes,allNoteLines]
  · simp [fittingNotes,pageExample]
  · simp [pageExample,emptyAssets]

/-- The shared heading is present but has no successor. -/
private theorem admitted_pair_witness :
    pairReady pageExample.frame.vertical unpairedBlock :=
  admitted_pair _ _ _ _ _ (pair_example (fun _ => .ok composedExample)) _ (by simp [pageExample])

/-- A missing cluster array entry gives no writing mode in the Rust page plan.
The same emptiness test on admitted input serves the Racket item count. -/
def headingMode (block : PreparedBlock) : Option Bool :=
  if vacantNote .racket block.text then none else some (blockVertical block)

/-- A mode is available exactly when the source has a nonempty measured cluster sequence. -/
theorem heading_mode (vertical : Bool) (block : PreparedBlock) (ready : pairReady vertical block) :
    headingMode block = if sourceEmpty .spec block.text then none else some vertical := by
  rw [headingMode,vacant_note _ _ ready.1.2,ready.2.1]
  simp [vacantNote,sourceEmpty,sourceEnd,String.utf8ByteSize_eq_zero_iff]

/-- The last shared heading has a nonempty vertical source. -/
private theorem heading_mode_witness :
    headingMode unpairedBlock = if sourceEmpty .spec unpairedBlock.text then none else some true :=
  heading_mode true unpairedBlock admitted_pair_witness

/-- Only an ordinary paragraph may provide text for an inline heading. -/
def bodyRole : RequestedRole → Bool
  | .body => true
  | _ => false

/-- Each native reader looks at the immediate successor.
The Rust predicate compares modes in a separate lookup. -/
def pairedBody (reader : SavedReader) (blocks : List PreparedBlock) (index : Nat) : Bool :=
  match pageBlockAt reader blocks (index + 1) with
  | none => false
  | some block =>
    match reader with
    | .haskell => bodyRole block.role && decide (sourceEnd .haskell block.text > 0)
    | .ocaml => bodyRole block.role && decide (sourceEnd .ocaml block.text > 0)
    | .racket => !headingRole .racket block.role && !block.endnote && !vacantNote .racket block.text
    | .rust => bodyRole block.role && (headingMode block).isSome
    | .spec => bodyRole block.role && !sourceEmpty .spec block.text

/-- Byte length, the final covered byte, and the item test distinguish exactly the nonempty bodies. -/
theorem paired_body (reader : SavedReader) (vertical : Bool) (blocks : List PreparedBlock)
    (index : Nat) (ready : ∀ block ∈ blocks, pairReady vertical block) :
    pairedBody reader blocks index = pairedBody .spec blocks index := by
  simp only [pairedBody,page_block_at]
  cases found : blocks[index + 1]? with
  | none => rfl
  | some block =>
    have ok := ready block (List.mem_of_getElem? found)
    cases reader <;> simp only [heading_mode vertical block ok,vacant_note .racket block.text ok.1.2,
      source_end .haskell block.text ok.1.2,source_end .ocaml block.text ok.1.2]
    all_goals cases role : block.role <;> rw [Bool.eq_iff_iff] <;>
      simp [bodyRole,headingRole,PreparedBlock.endnote,role,sourceEmpty,sourceEnd,vacantNote,
        String.utf8ByteSize_eq_zero_iff,Nat.pos_iff_ne_zero]

/-- Reuse the checked example for block tests on either side of a boundary. -/
private theorem heading_pair_ready (block : PreparedBlock) (member : block ∈ pageExample.blocks) :
    pairReady true block :=
  admitted_pair _ _ _ _ _ (pair_example (fun _ => .ok composedExample)) _ member

/-- The heading cannot itself serve as a body. -/
private theorem paired_body_witness :
    pairedBody .racket pageExample.blocks 0 = pairedBody .spec pageExample.blocks 0 :=
  paired_body .racket true _ 0 heading_pair_ready

/-- The ordered keys of the inline heading map omit all other roles. -/
def sharedIndex (blocks : List PreparedBlock) (index : Nat) : Bool :=
  match blocks[index]? with
  | some block => sharesBody block.role
  | none => false

/-- A missing body always rejects the pair.
A present body needs the same writing direction as its heading. -/
def rustMissing (blocks : List PreparedBlock) (index : Nat) : Bool :=
  let source := blocks[index]?.bind headingMode
  let body := blocks[index + 1]?.bind fun next =>
    if bodyRole next.role then headingMode next else none
  body.isNone || source != body

/-- The public page plan also receives paragraphs measured in different writing directions.
It accepts exactly a pair with two present, matching directions and an ordinary successor. -/
theorem rust_pair_modes (blocks : List PreparedBlock) (index : Nat) :
    rustMissing blocks index = false ↔
      ∃ vertical, blocks[index]?.bind headingMode = some vertical ∧
        (blocks[index + 1]?.bind fun body => if bodyRole body.role then headingMode body else none) =
          some vertical := by
  have present (a b : Option Bool) :
      (b.isNone || a != b) = false ↔ ∃ v, a = some v ∧ b = some v := by
    cases a <;> cases b <;> simp <;> first | exact eq_comm | grind
  exact present _ _

/-- Both paragraphs in this order have nonempty vertical text. -/
private theorem rust_pair_modes_witness :
    rustMissing [unpairedBlock,overflowBody] 0 = false ↔
      ∃ vertical, headingMode unpairedBlock = some vertical ∧ headingMode overflowBody = some vertical :=
  rust_pair_modes [unpairedBlock,overflowBody] 0

/-- Search only the heading registrations in increasing order. -/
def firstUnpaired (blocks : List PreparedBlock) : Option Nat :=
  ((List.range blocks.length).filter (sharedIndex blocks)).find? (rustMissing blocks)

/-- Rust excludes one index.
The other implementations can test several different headings during the search. -/
def pairBarrier (reader : SavedReader) (blocks : List PreparedBlock) (index : Nat) : Bool :=
  match reader with
  | .rust => firstUnpaired blocks == some index
  | _ => sharedIndex blocks index && !pairedBody reader blocks index

/-- A member of the inline map has a matching direction exactly when it has a body.
The current heading cannot be empty after admission. -/
theorem rust_missing (vertical : Bool) (blocks : List PreparedBlock) (index : Nat)
    (ready : ∀ block ∈ blocks, pairReady vertical block) (shared : sharedIndex blocks index = true) :
    rustMissing blocks index = !pairedBody .spec blocks index := by
  unfold sharedIndex at shared
  cases current : blocks[index]? with
  | none => simp [current] at shared
  | some title =>
    have ok := ready title (List.mem_of_getElem? current)
    simp only [current] at shared
    simp only [rustMissing,current,Option.bind_some,heading_mode vertical title ok,ok.2.2 shared,
      pairedBody,page_block_at]
    cases next : blocks[index + 1]? with
    | none => rfl
    | some body =>
      have valid := ready body (List.mem_of_getElem? next)
      cases role : bodyRole body.role <;> cases empty : sourceEmpty .spec body.text <;>
        simp [heading_mode vertical body valid,empty,role]

/-- There is no following block after the terminal heading. -/
private theorem rust_missing_witness :
    rustMissing pageExample.blocks 1 = !pairedBody .spec pageExample.blocks 1 :=
  rust_missing true _ 1 heading_pair_ready rfl

/-- Search of a filtered range returns its first matching registration.
Any earlier matching registration excludes a later one, even with many nonheading blocks between them. -/
private theorem first_in_range (n index : Nat) (p q : Nat → Bool) :
    ((List.range n).filter p).find? q = some index ↔
      index < n ∧ (p index && q index) = true ∧
      ∀ j < index, (p j && q j) = false := by
  simp only [List.find?_filter,List.find?_eq_some_iff_getElem,List.length_range,List.getElem_range,
    decide_eq_true_eq,Bool.not_eq_true',Bool.and_eq_true]
  grind

/-- Every result of the Rust scan is an actual paragraph index. -/
theorem unpaired_bound (blocks : List PreparedBlock) (index : Nat)
    (found : firstUnpaired blocks = some index) :
    index < blocks.length ∧ sharedIndex blocks index = true := by
  have hit := (first_in_range _ _ _ _).mp found
  simp only [Bool.and_eq_true] at hit
  exact ⟨hit.1,hit.2.1.1⟩

/-- Index one is the first and only heading in the vertical document. -/
private theorem unpaired_bound_witness :
    1 < pageExample.blocks.length ∧ sharedIndex pageExample.blocks 1 = true :=
  unpaired_bound pageExample.blocks 1 rfl

/-- A local rejection needs a block.
The end of the document is never itself a bad heading. -/
private theorem barrier_bound (blocks : List PreparedBlock) (index : Nat)
    (blocked : pairBarrier .spec blocks index = true) : index < blocks.length := by
  by_cases inside : index < blocks.length
  · exact inside
  · simp [pairBarrier,sharedIndex,List.getElem?_eq_none (Nat.le_of_not_gt inside)] at blocked

/-- The local predicate agrees at every key in the heading map. -/
private theorem pair_key (vertical : Bool) (blocks : List PreparedBlock) (index : Nat)
    (ready : ∀ block ∈ blocks, pairReady vertical block) :
    (sharedIndex blocks index && rustMissing blocks index) = pairBarrier .spec blocks index := by
  cases h : sharedIndex blocks index
  · simp [pairBarrier,h]
  · simp [pairBarrier,h,rust_missing vertical blocks index ready h]

/-- The ordered scan finds exactly the first shared heading with no immediate nonempty body.
It cannot skip over a second heading or an endnote to find a later body. -/
theorem first_unpaired (vertical : Bool) (blocks : List PreparedBlock) (index : Nat)
    (ready : ∀ block ∈ blocks, pairReady vertical block) :
    firstUnpaired blocks = some index ↔
      pairBarrier .spec blocks index = true ∧
      (List.range index).all (fun j => !pairBarrier .spec blocks j) = true := by
  unfold firstUnpaired
  rw [first_in_range]
  simp only [pair_key vertical blocks _ ready,List.all_eq_true,List.mem_range,Bool.not_eq_true']
  exact ⟨And.right,fun h => ⟨barrier_bound blocks index h.1,h⟩⟩

/-- The first of two consecutive titles is already blocked. -/
private theorem first_unpaired_witness :
    firstUnpaired [unpairedBlock,unpairedBlock] = some 0 ↔
      pairBarrier .spec [unpairedBlock,unpairedBlock] 0 = true ∧
      (List.range 0).all (fun j => !pairBarrier .spec [unpairedBlock,unpairedBlock] j) = true :=
  first_unpaired true _ _ (by simp; exact admitted_pair_witness)

/-- Reachability with respect to the heading rule alone.
Pagination can eliminate more paths by the geometric constraints. -/
def pairPrefix (reader : SavedReader) (blocks : List PreparedBlock) : Nat → Bool
  | 0 => true
  | n + 1 => pairPrefix reader blocks n && !pairBarrier reader blocks n

/-- Every earlier index must permit the passage to the next paragraph. -/
theorem pair_prefix (reader : SavedReader) (blocks : List PreparedBlock) (index : Nat) :
    pairPrefix reader blocks index = true ↔
      (List.range index).all (fun j => !pairBarrier reader blocks j) = true := by
  simp only [List.all_eq_true,List.mem_range,Bool.not_eq_true']
  induction index with
  | zero => simp [pairPrefix]
  | succ n ih =>
    simp only [pairPrefix,Bool.and_eq_true,Bool.not_eq_true',ih]
    exact ⟨fun h j bound => (Nat.lt_or_eq_of_le (Nat.le_of_lt_succ bound)).elim
      (h.1 j) (fun e => e.symm ▸ h.2),
      fun h => ⟨fun j bound => h j (Nat.lt_succ_of_lt bound),h n (Nat.lt_succ_self n)⟩⟩

/-- The heading can be reached even though the search cannot leave it. -/
private theorem pair_prefix_witness :
    pairPrefix .haskell pageExample.blocks 1 = true ↔
      (List.range 1).all (fun j => !pairBarrier .haskell pageExample.blocks j) = true :=
  pair_prefix .haskell _ _

/-- At any position that the earlier headings permit, a local test and the first failed index agree.
No equality is needed beyond a blocked heading. -/
theorem pair_barrier (reader : SavedReader) (vertical : Bool) (blocks : List PreparedBlock) (index : Nat)
    (ready : ∀ block ∈ blocks, pairReady vertical block)
    (prior : pairPrefix .spec blocks index = true) :
    pairBarrier reader blocks index = pairBarrier .spec blocks index := by
  cases reader
  case rust =>
    change ((firstUnpaired blocks) == some index) = _
    rw [Bool.eq_iff_iff,beq_iff_eq,first_unpaired vertical blocks index ready]
    exact ⟨And.left,fun h => ⟨h,(pair_prefix _ _ _).mp prior⟩⟩
  all_goals simp only [pairBarrier,paired_body _ vertical blocks index ready]

/-- The earlier body is valid, so the final heading is tested. -/
private theorem pair_barrier_witness :
    pairBarrier .rust pageExample.blocks 1 = pairBarrier .spec pageExample.blocks 1 :=
  pair_barrier .rust true _ 1 heading_pair_ready rfl

/-- Reaching any paragraph under one heading rule implies reachability under all four rules.
This induction includes all prefixes, including a final position after the last paragraph. -/
theorem pair_reach (reader : SavedReader) (vertical : Bool) (blocks : List PreparedBlock) (index : Nat)
    (ready : ∀ block ∈ blocks, pairReady vertical block) :
    pairPrefix reader blocks index = pairPrefix .spec blocks index := by
  induction index with
  | zero => rfl
  | succ n ih =>
    rw [pairPrefix,pairPrefix,ih]
    cases prior : pairPrefix .spec blocks n
    · rfl
    · rw [pair_barrier reader vertical blocks n ready prior]

/-- There is no passage beyond the last heading of the example. -/
private theorem pair_reach_witness :
    pairPrefix .rust pageExample.blocks 2 = pairPrefix .spec pageExample.blocks 2 :=
  pair_reach .rust true _ 2 heading_pair_ready

/-- A search edge can advance its line start within the current paragraph or begin the next paragraph.
The heading check precedes both alternatives. -/
def headingStep (reader : SavedReader) (blocks : List PreparedBlock) (fromPos toPos : PageAddress) : Bool :=
  !pairBarrier reader blocks fromPos.1 &&
    ((fromPos.1 == toPos.1 && decide (fromPos.2 < toPos.2)) ||
      (toPos.1 == fromPos.1 + 1 && toPos.2 == 0))

/-- A finite list of page positions, starting from an explicit point. -/
def headingWalk (reader : SavedReader) (blocks : List PreparedBlock) :
    PageAddress → List PageAddress → Bool
  | _, [] => true
  | current, next :: rest => headingStep reader blocks current next && headingWalk reader blocks next rest

/-- No transition crosses an earlier failed registration. -/
theorem heading_step (reader : SavedReader) (vertical : Bool) (blocks : List PreparedBlock)
    (current next : PageAddress) (ready : ∀ block ∈ blocks, pairReady vertical block)
    (prior : pairPrefix .spec blocks current.1 = true) :
    headingStep reader blocks current next = headingStep .spec blocks current next := by
  simp only [headingStep,pair_barrier reader vertical _ _ ready prior]

/-- A real transition from the last line of the body reaches the title at start zero. -/
private theorem heading_step_witness :
    headingStep .ocaml pageExample.blocks (0,3) (1,0) = headingStep .spec pageExample.blocks (0,3) (1,0) :=
  heading_step .ocaml true _ _ _ heading_pair_ready rfl

/-- Every permitted transition preserves the prefix invariant. -/
theorem heading_advance (reader : SavedReader) (vertical : Bool) (blocks : List PreparedBlock)
    (current next : PageAddress) (ready : ∀ block ∈ blocks, pairReady vertical block)
    (prior : pairPrefix .spec blocks current.1 = true)
    (step : headingStep reader blocks current next = true) :
    pairPrefix .spec blocks next.1 = true := by
  rw [heading_step reader vertical blocks current next ready prior] at step
  simp only [headingStep,Bool.and_eq_true,Bool.not_eq_true',Bool.or_eq_true,beq_iff_eq] at step
  rcases step with ⟨clear, ⟨same,_⟩ | ⟨later,_⟩⟩
  · rw [← same]
    exact prior
  · simp [later,pairPrefix,prior,clear]

/-- The body allows the next paragraph to start at byte zero. -/
private theorem heading_advance_witness :
    pairPrefix .spec pageExample.blocks 1 = true :=
  heading_advance .ocaml true _ (0,3) (1,0) heading_pair_ready rfl rfl

/-- Agreement holds on every proposed path, including paths that would skip the first bad heading. -/
theorem heading_walk (reader : SavedReader) (vertical : Bool) (blocks : List PreparedBlock)
    (current : PageAddress) (path : List PageAddress) (ready : ∀ block ∈ blocks, pairReady vertical block)
    (prior : pairPrefix .spec blocks current.1 = true) :
    headingWalk reader blocks current path = headingWalk .spec blocks current path := by
  induction path generalizing current with
  | nil => rfl
  | cons next path ih =>
    have step := heading_step reader vertical blocks current next ready prior
    rw [headingWalk,headingWalk,← step]
    cases possible : headingStep reader blocks current next
    · rfl
    · rw [ih next (heading_advance reader vertical blocks current next ready prior possible)]

/-- A path that tries to continue into the missing body is rejected. -/
private theorem heading_walk_witness :
    headingWalk .rust pageExample.blocks (0,0) [(0,3),(1,0),(1,3),(2,0)] =
      headingWalk .spec pageExample.blocks (0,0) [(0,3),(1,0),(1,3),(2,0)] :=
  heading_walk .rust true _ _ _ heading_pair_ready rfl

/-- An address at a rejected heading may enter only at byte zero.
The index test also excludes positions beyond the first rejection. -/
def beforeHeading (blocks : List PreparedBlock) (point : PageAddress) : Prop :=
  pairPrefix .spec blocks point.1 = true ∧ (pairBarrier .spec blocks point.1 = true → point.2 = 0)

/-- The initial address is always a legal point to visit. -/
private theorem at_origin (blocks : List PreparedBlock) : beforeHeading blocks (0,0) :=
  ⟨rfl,fun _ => rfl⟩

/-- An admitted heading transition reaches the next paragraph only at byte zero. -/
theorem before_heading (reader : SavedReader) (vertical : Bool) (blocks : List PreparedBlock)
    (current next : PageAddress) (ready : ∀ block ∈ blocks, pairReady vertical block)
    (valid : beforeHeading blocks current) (step : headingStep reader blocks current next = true) :
    beforeHeading blocks next := by
  have same := heading_step reader vertical blocks current next ready valid.1
  refine ⟨heading_advance reader vertical blocks current next ready valid.1 step,?_⟩
  rw [same] at step
  simp only [headingStep,Bool.and_eq_true,Bool.not_eq_true',Bool.or_eq_true,beq_iff_eq] at step
  intro bad
  rcases step with ⟨clear,⟨eq,_⟩ | ⟨_,newStart⟩⟩
  · rw [eq,bad] at clear
    contradiction
  · exact newStart

/-- A legal transition from a body to an unpaired heading reaches its first byte. -/
private theorem before_heading_witness : beforeHeading pageExample.blocks (1,0) :=
  before_heading .rust true _ (0,3) _ heading_pair_ready ⟨rfl,by decide +kernel⟩ rfl

/-- Every visit is backed by a path whose last transition permits the address. -/
def visitedHeading (reader : SavedReader) (blocks : List PreparedBlock) (point : PageAddress) : Prop :=
  ∃ path, headingWalk reader blocks (0,0) path = true ∧ point ∈ (0,0) :: path

/-- Positions along a walk meet the prefix condition, regardless of the number of within-block transitions. -/
private theorem inside_walk (reader : SavedReader) (vertical : Bool) (blocks : List PreparedBlock)
    (ready : ∀ block ∈ blocks, pairReady vertical block) (current : PageAddress)
    (valid : beforeHeading blocks current) (path : List PageAddress)
    (walk : headingWalk reader blocks current path = true) :
    ∀ point ∈ current :: path, beforeHeading blocks point := by
  induction path generalizing current with
  | nil => simpa using valid
  | cons next path ih =>
    simp only [headingWalk,Bool.and_eq_true] at walk
    intro point visited
    rcases List.mem_cons.mp visited with rfl | later
    · exact valid
    · exact ih next (before_heading reader vertical blocks current next ready valid walk.1)
        walk.2 point later

/-- The first missing body forbids all visits to later paragraphs.
The search cannot have started a line in that heading either. -/
theorem heading_bound (reader : SavedReader) (vertical : Bool) (blocks : List PreparedBlock)
    (point : PageAddress) (index : Nat) (ready : ∀ block ∈ blocks, pairReady vertical block)
    (bad : firstUnpaired blocks = some index) (visited : visitedHeading reader blocks point) :
    point.1 < index ∨ point = (index,0) := by
  obtain ⟨path,walk,member⟩ := visited
  have within := inside_walk reader vertical blocks ready _ (at_origin blocks) path walk point member
  have stopped := ((first_unpaired vertical blocks index ready).mp bad).1
  have noLater := (pair_prefix .spec blocks point.1).mp within.1
  simp only [List.all_eq_true,List.mem_range,Bool.not_eq_true'] at noLater
  rcases Nat.lt_trichotomy point.1 index with earlier | eq | later
  · exact Or.inl earlier
  · exact Or.inr (Prod.ext eq (within.2 (eq.symm ▸ stopped)))
  · rw [noLater index later] at stopped
    contradiction

/-- The current address reaches the bad heading through a real line of the previous block. -/
private theorem heading_bound_witness :
    (1,0).1 < 1 ∨ ((1,0) : PageAddress) = (1,0) :=
  heading_bound .ocaml true pageExample.blocks (1,0) 1 heading_pair_ready rfl
    ⟨[(0,3),(1,0)],rfl,by simp⟩

/-- A blocked search lists the addresses that it actually visited.
Table attempts require permission to start a line.
A completed search has visited the terminal address. -/
def followsHeadings {Step : Type} (reader : SavedReader) (job : PageJob) (attempt : PageAttempt Step job) :
    Prop :=
  match attempt with
  | .inl blocked =>
    (∀ point ∈ (0,0) :: blocked.visits, visitedHeading reader job.blocks point) ∧
    (∀ point, blocked.failure point ≠ none → pairBarrier reader job.blocks point.1 = false)
  | .inr _ => visitedHeading reader job.blocks (job.blocks.length,0)

/-- A blocked attempt reaches the start of this paragraph.
Every complete path passes the start of each input paragraph. -/
def enteredBlock {Step : Type} (job : PageJob) (attempt : PageAttempt Step job) (index : Nat) : Prop :=
  match attempt with
  | .inl blocked => (index,0) ∈ (0,0) :: blocked.visits
  | .inr _ => index < job.blocks.length

/-- A complete path cannot include an unpaired heading. -/
theorem no_complete_pair {Step : Type} (reader : SavedReader) (job : PageJob) (groups : List (List Step))
    (index : Nat) (ready : ∀ block ∈ job.blocks, pairReady job.frame.vertical block)
    (bad : firstUnpaired job.blocks = some index) :
    ¬ followsHeadings reader job (.inr groups) := by
  intro path
  have bound := (unpaired_bound _ _ bad).1
  have result := heading_bound reader job.frame.vertical job.blocks (job.blocks.length,0) index ready bad path
  simp only [Prod.mk.injEq] at result
  omega

/-- A completed path through the last heading contradicts the prefix invariant. -/
private theorem no_complete_pair_witness :
    ¬ followsHeadings .rust pageExample (.inr [[0],[1]] : PageAttempt Nat pageExample) :=
  no_complete_pair .rust pageExample _ 1 heading_pair_ready rfl

/-- The first blocked title wins only once the search reaches it.
No table can displace it because the search never attempted a line there. -/
theorem reached_heading (reader : SavedReader) (job : PageJob)
    (blocked : PageBlockage job.blocks job.assets.tables) (index : Nat)
    (ready : ∀ block ∈ job.blocks, pairReady job.frame.vertical block)
    (bad : firstUnpaired job.blocks = some index)
    (traced : followsHeadings reader job (.inl blocked : PageAttempt Unit job))
    (hit : (index,0) ∈ (0,0) :: blocked.visits) :
    reachedPage .spec blocked.visits = (index,0) ∧ blocked.failure (index,0) = none := by
  have finalAddress := traced.1 _ (reached_member .spec blocked.visits)
  have bound := heading_bound reader job.frame.vertical _ _ index ready bad finalAddress
  have latest := reached_maximum .spec _ _ hit
  have atTitle : reachedPage .spec blocked.visits = (index,0) := by
    unfold reachedBy at latest
    rcases bound with early | atTitle
    · omega
    · exact atTitle
  refine ⟨atTitle,?_⟩
  by_cases clear : blocked.failure (index,0) = none
  · exact clear
  · have allowed := traced.2 (index,0) clear
    have denied := (first_unpaired _ _ _ ready).mp bad
    have same := pair_barrier reader job.frame.vertical job.blocks index ready
      ((pair_prefix _ _ _).mpr denied.2)
    exact False.elim (by rw [same,denied.1] at allowed; contradiction)

/-- The two visited transitions pass the heading rule and no table was attempted. -/
private theorem title_follows (reader : SavedReader) :
    followsHeadings reader pageExample (.inl titleStop : PageAttempt Unit pageExample) := by
  constructor
  · intro point mem
    exact ⟨[(0,3),(1,0)],(heading_walk reader true _ _ _ heading_pair_ready rfl).trans rfl,mem⟩
  · intro point attempted
    exact (attempted rfl).elim

/-- The last reached source is the title, with no table rejection at its start. -/
private theorem reached_heading_witness :
    reachedPage .spec titleStop.visits = (1,0) ∧ titleStop.failure (1,0) = none :=
  reached_heading .rust pageExample titleStop 1 heading_pair_ready rfl (title_follows .rust)
    (by simp [titleStop])

/-- Two blocked searches need no relation between earlier line layouts once both reach the missing body. -/
theorem same_heading {Step : Type} (reader : SavedReader) (job : PageJob)
    (left right : PageAttempt Step job) (index : Nat)
    (ready : ∀ block ∈ job.blocks, pairReady job.frame.vertical block)
    (bad : firstUnpaired job.blocks = some index)
    (before : followsHeadings reader job left) (after : followsHeadings .spec job right)
    (one : enteredBlock job left index) (two : enteredBlock job right index) :
    samePageAttempt left right := by
  cases left with
  | inr groups => exact (no_complete_pair _ _ groups index ready bad before).elim
  | inl a =>
    cases right with
    | inr groups => exact (no_complete_pair _ _ groups index ready bad after).elim
    | inl b =>
      have x := reached_heading reader job a index ready bad before one
      have y := reached_heading .spec job b index ready bad after two
      simp only [samePageAttempt,sameBlockage,x.1,y.1,x.2,y.2,and_self]

/-- A single extra visit to the preceding paragraph changes no failure. -/
private theorem same_heading_witness :
    samePageAttempt (job := pageExample) (.inl titleStop : PageAttempt Unit pageExample)
      (.inl ⟨[(0,3),(0,3),(1,0)],by simp [pageExample],fun _ => none⟩) := by
  apply same_heading .racket pageExample _ _ 1 heading_pair_ready rfl (title_follows .racket)
  · constructor
    · intro point member
      apply (title_follows .spec).1 point
      simpa [titleStop] using member
    · intro point failed
      exact (failed rfl).elim
  · simp [enteredBlock,titleStop]
  · simp [enteredBlock]

/-- A rejected inline heading owns the full interval of its own measured source. -/
theorem heading_response (reader : SavedReader) (job : PageJob)
    (blocked : PageBlockage job.blocks job.assets.tables) (index : Nat) (title : PreparedBlock)
    (ready : ∀ block ∈ job.blocks, pairReady job.frame.vertical block)
    (bad : firstUnpaired job.blocks = some index) (found : job.blocks[index]? = some title)
    (traced : followsHeadings reader job (.inl blocked : PageAttempt Unit job))
    (hit : (index,0) ∈ (0,0) :: blocked.visits) :
    pageProblem reader job.blocks job.assets.tables blocked =
      some (title.id,headingFailure,0,(String.ofList (inputChars title.text)).utf8ByteSize) := by
  have last := reached_heading reader job blocked index ready bad traced hit
  have shared := (unpaired_bound _ _ bad).2
  simp only [sharedIndex,found] at shared
  have role : requiresHeadingPage title.role = true := by
    cases role : title.role <;> simp_all only [sharesBody,requiresHeadingPage,Bool.false_eq_true]
  have valid := (ready title (List.mem_of_getElem? found)).1
  simp only [pageProblem,reached_page reader,last.1,page_block_at,found,bind,Option.bind,pure,
    last.2,Option.map_none,blocked_paragraph reader title valid,role,ite_true]

/-- The title has one character and three bytes. -/
private theorem heading_response_witness :
    pageProblem .ocaml pageExample.blocks pageExample.assets.tables titleStop =
      some ("h",headingFailure,0,3) :=
  heading_response .ocaml pageExample titleStop 1 unpairedBlock heading_pair_ready rfl rfl
    (title_follows .ocaml) (by simp [titleStop])

/-- A renderer has no opportunity to return a partial document when the search reaches the heading. -/
theorem heading_refusal {Step : Type} (reader : SavedReader) (job : PageJob)
    (reports : List JsonDatum) (id : String) (render : PageRendering Step)
    (blocked : PageBlockage job.blocks job.assets.tables) (index : Nat) (title : PreparedBlock)
    (ready : ∀ block ∈ job.blocks, pairReady job.frame.vertical block)
    (bad : firstUnpaired job.blocks = some index) (found : job.blocks[index]? = some title)
    (traced : followsHeadings reader job (.inl blocked : PageAttempt Unit job))
    (hit : (index,0) ∈ (0,0) :: blocked.visits) :
    finishPage reader job reports id render (.inl blocked) =
      .inr (documentFailure .spec id title.id
        (headingFailure,0,(String.ofList (inputChars title.text)).utf8ByteSize)) := by
  simp only [finishPage,heading_response reader job blocked index title ready bad found traced hit,
    (limit_record reader id title.id (headingFailure,0,(String.ofList (inputChars title.text)).utf8ByteSize)).2]

/-- The response carries both the request identifier and the heading identifier. -/
private theorem heading_refusal_witness :
    finishPage .haskell pageExample [] "n" pageExampleRendering (.inl titleStop) =
      .inr (documentFailure .spec "n" "h" (headingFailure,0,3)) :=
  heading_refusal .haskell pageExample [] "n" pageExampleRendering titleStop 1 unpairedBlock
    heading_pair_ready rfl rfl (title_follows .haskell) (by simp [titleStop])

/-- The search may ask whether any finite sequence of source positions respects the heading rule. -/
abbrev PairedSearch (Step : Type) :=
  (job : PageJob) → (List PageAddress → Bool) → PageAttempt Step job

/-- Supply the implementation's own rule at the initial position. -/
def pairSearch {Step : Type} (reader : SavedReader) (search : PairedSearch Step) : PageSearch Step :=
  fun job => search job (headingWalk reader job.blocks (0,0))

/-- Even a search that adaptively chooses which paths to test sees the same predicate. -/
theorem pair_search {Step : Type} (reader : SavedReader) (job : PageJob)
    (search : PairedSearch Step) (ready : ∀ block ∈ job.blocks, pairReady job.frame.vertical block) :
    pairSearch reader search job = pairSearch .spec search job := by
  have same : headingWalk reader job.blocks (0,0) = headingWalk .spec job.blocks (0,0) := by
    funext path
    exact heading_walk reader _ _ _ _ ready rfl
  simp only [pairSearch,same]

/-- A two-block example asks to visit the title only after a line in the body. -/
def pairTrial : PairedSearch Nat :=
  fun job allow =>
    if one : 0 < job.blocks.length then
      if two : 1 < job.blocks.length ∧ allow [(0,3),(1,0)] = true then
        .inl ⟨[(0,3),(1,0)],by simp; omega,fun _ => none⟩
      else .inl ⟨[],by simp [one],fun _ => none⟩
    else .inr []

/-- The checked path stops at the unpaired heading. -/
private theorem pair_search_witness :
    pairSearch .rust pairTrial pageExample = .inl titleStop :=
  pair_search .rust pageExample pairTrial heading_pair_ready

/-- On a shared, admitted heading predicate, each search must justify the addresses it used.
The searches must agree on entry to the first blocked title.
Other search results need comparison only when the title never intervenes. -/
def headingComparison {Step : Type} (job : PageJob) (left right : PageAttempt Step job) : Prop :=
  followsHeadings .spec job left ∧ followsHeadings .spec job right ∧
    (∀ i, firstUnpaired job.blocks = some i → (enteredBlock job left i ↔ enteredBlock job right i)) ∧
    ((∀ i, firstUnpaired job.blocks = some i → ¬ enteredBlock job right i) → samePageAttempt left right)

/-- A common title rejection discharges the remaining comparison without equating table histories. -/
theorem heading_attempt {Step : Type} (job : PageJob) (left right : PageAttempt Step job)
    (ready : ∀ block ∈ job.blocks, pairReady job.frame.vertical block)
    (comparison : headingComparison job left right) :
    samePageAttempt left right := by
  obtain ⟨before,after,reaches,other⟩ := comparison
  by_cases seen : ∃ i, firstUnpaired job.blocks = some i ∧ enteredBlock job right i
  · obtain ⟨index,bad,hit⟩ := seen
    exact same_heading .spec job left right index ready bad before after ((reaches _ bad).mpr hit) hit
  · exact other fun i bad hit => seen ⟨i,bad,hit⟩

/-- For this pair the remaining comparison is vacuous because the blocked title is reached. -/
private theorem heading_attempt_witness :
    samePageAttempt (job := pageExample) (Step := Unit) (.inl titleStop) (.inl titleStop) :=
  heading_attempt pageExample _ _ heading_pair_ready
    ⟨title_follows .spec,title_follows .spec,by intros; rfl,
     fun miss => (miss 1 rfl (by simp [enteredBlock,titleStop])).elim⟩

/-- The example can only visit the origin or the short path accepted by the heading rule. -/
private theorem trial_respects (job : PageJob) :
    followsHeadings .spec job (pairSearch .spec pairTrial job) := by
  unfold pairSearch pairTrial
  split
  · split
    · rename_i two
      exact ⟨fun _ member => ⟨_,two.2,member⟩,fun _ attempted => (attempted rfl).elim⟩
    · exact ⟨fun _ member => ⟨[],rfl,member⟩,fun _ attempted => (attempted rfl).elim⟩
  · rename_i empty
    exact ⟨[],rfl,by simp [Nat.eq_zero_of_not_pos empty]⟩

/-- All candidate queries in the example have an explicit path. -/
private theorem trial_comparison (job : PageJob) :
    headingComparison job (pairSearch .spec pairTrial job) (pairSearch .spec pairTrial job) :=
  ⟨trial_respects job,trial_respects job,by intros; rfl,fun _ => same_attempt job _⟩

/-- Apply the heading rule inside each admitted page search. -/
def pairedRun {Step : Type} (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (prepare : LinePreparation) (place : LinePlacement)
    (search : PairedSearch Step) (render : PageRendering Step) : List (List UInt8) → Transcript :=
  pageRun reader rows width ideograph prepare place (pairSearch reader search) render

/-- The search now compares the remaining work only when the heading rule does not settle the result. -/
theorem paired_calls {Step : Type} (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (first second : LinePreparation)
    (left right : LinePlacement)
    (inputs : ∀ value, registrationInput rows width value → first value = second value)
    (placed : ∀ value path warning, registrationInput rows width value → chosenLines second value path warning →
      left value path warning = right value path warning)
    (depths : placedHeights (searchedParagraph .spec second right) rows width)
    (before after : PairedSearch Step) (draw output : PageRendering Step)
    (chosen : ∀ job reports, eligiblePage rows width (searchedParagraph .spec second right) job reports →
      headingComparison job (pairSearch .spec before job) (pairSearch .spec after job))
    (rendered : ∀ job reports groups id, eligiblePage rows width (searchedParagraph .spec second right) job reports →
      pairSearch .spec after job = .inr groups → draw job groups reports id = output job groups reports id)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    pairedRun reader rows width ideograph first left before draw chunks =
      pairedRun .spec rows width (fun _ => false) second right after output parts := by
  apply page_calls reader rows checked _ _ _ _ _ _ inputs placed depths _ _ _ _ _ rendered chunks parts bytes
  intro job reports eligible
  have ready := admitted_pair rows width _ job _ eligible
  rw [pair_search reader job before ready]
  exact heading_attempt job _ _ ready (chosen job _ eligible)

/-- The sample layout is nonempty and has a positive bounded depth. -/
private theorem paired_example_depth (width : Char → Option Char) :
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

/-- Even a two-message stream may be partitioned in the middle of a field. -/
private theorem paired_calls_witness :
    pairedRun .haskell [] (fun _ => none) (fun _ => true) exampleBreaks examplePlacement
      pairTrial pageExampleRendering [pageMessages.take 8,pageMessages.drop 8] =
    pairedRun .spec [] (fun _ => none) (fun _ => false) exampleBreaks examplePlacement
      pairTrial pageExampleRendering [pageMessages] :=
  paired_calls .haskell [] (by decide) _ _ _ _ _ _ (by intros; rfl) (by intros; rfl)
    (paired_example_depth _) _ _ _ _ (by intros; apply trial_comparison) (by intros; rfl) _ _ (by simp)

/-- The calls can share line preparation and placement while using different page searches. -/
theorem paired_run {Step : Type} (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (prepare : LinePreparation)
    (place : LinePlacement) (depths : placedHeights (searchedParagraph .spec prepare place) rows width)
    (before after : PairedSearch Step) (draw output : PageRendering Step)
    (chosen : ∀ job reports, eligiblePage rows width (searchedParagraph .spec prepare place) job reports →
      headingComparison job (pairSearch .spec before job) (pairSearch .spec after job))
    (rendered : ∀ job reports groups id, eligiblePage rows width (searchedParagraph .spec prepare place) job reports →
      pairSearch .spec after job = .inr groups → draw job groups reports id = output job groups reports id)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    pairedRun reader rows width ideograph prepare place before draw chunks =
      pairedRun .spec rows width (fun _ => false) prepare place after output parts := by
  exact paired_calls reader rows checked _ _ _ _ _ _ (by intros; rfl) (by intros; rfl)
    depths _ _ _ _ chosen rendered chunks parts bytes

/-- A leading empty chunk preserves both responses. -/
private theorem paired_run_witness :
    pairedRun .ocaml [] (fun _ => none) (fun _ => true) exampleBreaks examplePlacement
      pairTrial pageExampleRendering [[],pageMessages] =
    pairedRun .spec [] (fun _ => none) (fun _ => false) exampleBreaks examplePlacement
      pairTrial pageExampleRendering [pageMessages] :=
  paired_run .ocaml [] (by decide) _ _ _ _ (paired_example_depth _) _ _ _ _
    (by intros; apply trial_comparison) (by intros; rfl) _ _ (by simp)

/-- Each reader can supply a separate search and renderer.
All six pairs agree if those computations satisfy the local obligations on admitted jobs. -/
theorem paired_pairs {Step : Type} (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool)
    (prepare : LinePreparation) (place : LinePlacement)
    (depths : placedHeights (searchedParagraph .spec prepare place) rows width)
    (search : SavedReader → PairedSearch Step) (render : SavedReader → PageRendering Step)
    (chosen : ∀ reader job reports, eligiblePage rows width (searchedParagraph .spec prepare place) job reports →
      headingComparison job (pairSearch .spec (search reader) job) (pairSearch .spec (search .spec) job))
    (rendered : ∀ reader job reports groups id, eligiblePage rows width (searchedParagraph .spec prepare place) job reports →
      pairSearch .spec (search .spec) job = .inr groups → render reader job groups reports id = render .spec job groups reports id)
    (r h o k : List (List UInt8)) (hsBytes : r.flatten = h.flatten)
    (mlBytes : r.flatten = o.flatten) (rkBytes : r.flatten = k.flatten) :
    sixTranscripts (pairedRun .rust rows width ideograph prepare place (search .rust) (render .rust) r)
      (pairedRun .haskell rows width ideograph prepare place (search .haskell) (render .haskell) h)
      (pairedRun .ocaml rows width ideograph prepare place (search .ocaml) (render .ocaml) o)
      (pairedRun .racket rows width ideograph prepare place (search .racket) (render .racket) k) := by
  have all (reader : SavedReader) (parts : List (List UInt8)) (eq : parts.flatten = r.flatten) :=
    paired_run reader rows checked width ideograph prepare place depths _ _ _ _ (chosen reader) (rendered reader)
      parts r eq
  rw [all .rust r rfl,all .haskell h hsBytes.symm,all .ocaml o mlBytes.symm,all .racket k rkBytes.symm]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- The four partitions include empty chunks and a division inside a field. -/
private theorem paired_pairs_witness :
    sixTranscripts (pairedRun .rust [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement pairTrial pageExampleRendering [pageMessages])
      (pairedRun .haskell [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement pairTrial pageExampleRendering [pageMessages.take 17,pageMessages.drop 17])
      (pairedRun .ocaml [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement pairTrial pageExampleRendering [pageMessages,[]])
      (pairedRun .racket [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement pairTrial pageExampleRendering [[],pageMessages]) :=
  paired_pairs [] (by decide) (fun _ => some '=') (fun _ => false)
    exampleBreaks examplePlacement (paired_example_depth _) (fun _ => pairTrial) (fun _ => pageExampleRendering)
    (by intros; apply trial_comparison) (by intros; rfl)
    [pageMessages] [pageMessages.take 17,pageMessages.drop 17] [pageMessages,[]] [[],pageMessages]
    (by simp) (by simp) (by simp)

end Jlreq.Wire
