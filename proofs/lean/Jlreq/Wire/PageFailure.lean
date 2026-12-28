-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Wire.TableAdmission

/-!
# A refusal at the last reachable page position

The search may reach a paragraph without finding an admissible outgoing edge.
A table that failed at an earlier line start cannot displace a later failure.
A blocked table has an empty interval, while a paragraph or heading keeps its full source interval.
The result is an ordinary response, so the stream may continue after the refusal.
-/

namespace Jlreq.Wire

/-- The tree traversals take a maximum.
The Racket fold retains its previous address when the next key is no larger. -/
def reachedBound (reader : SavedReader) (first : Nat) (values : List Nat) : Nat :=
  match reader with
  | .rust => values.foldl max first
  | .racket => values.foldl (fun best key => if key > best then key else best) first
  | .haskell | .ocaml | .spec => ((first :: values).max?).getD first

/-- The largest key is found independently of the traversal order and repeated visits. -/
theorem reached_bound (reader : SavedReader) (first : Nat) (values : List Nat) :
    (first :: values).max? = some (reachedBound reader first values) := by
  have update : (fun best key : Nat => if key > best then key else best) = max := by
    funext best key
    split <;> omega
  cases reader <;> simp only [reachedBound,update,List.max?_cons',Option.getD_some]

/-- An earlier visit may be larger than the final insertion. -/
private theorem reached_bound_witness :
    [0,4,4,1].max? = some (reachedBound .racket 0 [4,4,1]) :=
  reached_bound .racket 0 [4,4,1]

/-- The first coordinate identifies the paragraph.
The second coordinate orders the line starts within that paragraph. -/
abbrev PageAddress := Nat × Nat

/-- The initial address belongs to the graph before any insertion.
Take the largest start only among visits to the last paragraph. -/
def reachedPage (reader : SavedReader) (visits : List PageAddress) : PageAddress :=
  let source := reachedBound reader 0 (visits.map Prod.fst)
  let row := visits.filter (fun atKey => atKey.1 == source)
  (source,reachedBound reader 0 (row.map Prod.snd))

/-- Each lookup returns the same paragraph and line start as the specification. -/
theorem reached_page (reader : SavedReader) (visits : List PageAddress) :
    reachedPage reader visits = reachedPage .spec visits := by
  have same (xs : List Nat) : reachedBound reader 0 xs = reachedBound .spec 0 xs :=
    Option.some.inj ((reached_bound reader 0 xs).symm.trans (reached_bound .spec 0 xs))
  simp only [reachedPage,same]

/-- The largest byte offset by itself would point into the wrong block. -/
private theorem reached_page_witness :
    reachedPage .ocaml [(0,20),(2,0),(1,10)] = reachedPage .spec [(0,20),(2,0),(1,10)] :=
  reached_page .ocaml _

/-- A positive selected paragraph has a visit with its own start.
The origin covers the empty search. -/
private theorem bound_at (reader : SavedReader) (xs : List Nat) :
    reachedBound reader 0 xs ∈ 0 :: xs ∧ ∀ n ∈ 0 :: xs, n ≤ reachedBound reader 0 xs :=
  List.max?_eq_some_iff.mp (reached_bound reader 0 xs)

/-- The last reachable position belongs to the graph even when no line fits. -/
theorem reached_member (reader : SavedReader) (visits : List PageAddress) :
    reachedPage reader visits ∈ (0,0) :: visits := by
  let source := reachedBound reader 0 (visits.map Prod.fst)
  let row := visits.filter (fun p => p.1 == source)
  let offset := reachedBound reader 0 (row.map Prod.snd)
  change (source,offset) ∈ (0,0) :: visits
  have hit : offset ∈ 0 :: row.map Prod.snd := (bound_at reader _).1
  rcases List.mem_cons.mp hit with zero | chosen
  · have used : source ∈ 0 :: visits.map Prod.fst := (bound_at reader _).1
    rcases List.mem_cons.mp used with start | present
    · exact List.mem_cons.mpr (.inl (Prod.ext start zero))
    obtain ⟨p,mem,first⟩ := List.mem_map.mp present
    have selected : p ∈ row := List.mem_filter.mpr ⟨mem,beq_iff_eq.mpr first⟩
    have le : p.2 ≤ offset := (bound_at reader (row.map Prod.snd)).2 _
      (List.mem_cons_of_mem _ (List.mem_map_of_mem selected))
    have same : p = (source,offset) := Prod.ext first (by omega)
    exact List.mem_cons_of_mem _ (same ▸ mem)
  · obtain ⟨p,mem,second⟩ := List.mem_map.mp chosen
    obtain ⟨visit,first⟩ := List.mem_filter.mp mem
    have same : p = (source,offset) := Prod.ext (eq_of_beq first) second
    exact List.mem_cons_of_mem _ (same ▸ visit)

/-- The initial node is present even if no line fits. -/
private theorem reached_member_witness : reachedPage .rust [] ∈ [(0,0)] :=
  reached_member .rust []

/-- A later paragraph takes priority over every start in an earlier paragraph. -/
def reachedBy (point last : PageAddress) : Prop :=
  point.1 < last.1 ∨ point.1 = last.1 ∧ point.2 ≤ last.2

/-- Every reachable position is at or before the one selected for a refusal. -/
theorem reached_maximum (reader : SavedReader) (visits : List PageAddress)
    (point : PageAddress) (used : point ∈ (0,0) :: visits) :
    reachedBy point (reachedPage reader visits) := by
  let source := reachedBound reader 0 (visits.map Prod.fst)
  have first : point.1 ≤ source := (bound_at reader (visits.map Prod.fst)).2 _
    (List.mem_map_of_mem (f := Prod.fst) used)
  rcases Nat.lt_or_eq_of_le first with earlier | same
  · exact Or.inl earlier
  refine Or.inr ⟨same,?_⟩
  apply (bound_at reader ((visits.filter (fun p => p.1 == source)).map Prod.snd)).2
  rcases List.mem_cons.mp used with rfl | visited
  · exact List.mem_cons_self
  · exact List.mem_cons_of_mem _ (List.mem_map_of_mem (List.mem_filter.mpr
      ⟨visited,beq_iff_eq.mpr same⟩))

/-- A stale start in the same paragraph is strictly earlier. -/
private theorem reached_maximum_witness :
    reachedBy (2,3) (reachedPage .haskell [(2,3),(1,15),(2,9)]) :=
  reached_maximum .haskell _ _ (by decide)

/-- Insertions or duplicates that preserve the set of addresses cannot change the result. -/
theorem reached_set (left right : SavedReader) (xs ys : List PageAddress)
    (same : ∀ p, p ∈ (0,0) :: xs ↔ p ∈ (0,0) :: ys) :
    reachedPage left xs = reachedPage right ys := by
  have le := reached_maximum right ys _ ((same _).mp (reached_member left xs))
  have ge := reached_maximum left xs _ ((same _).mpr (reached_member right ys))
  unfold reachedBy at le ge
  exact Prod.ext (by omega) (by omega)

/-- Returning to the same candidate on a cheaper path records the same location. -/
private theorem reached_set_witness :
    reachedPage .rust [(2,3),(0,9),(2,3)] = reachedPage .racket [(0,9),(2,3)] :=
  reached_set _ _ _ _ (by intro p; simp; grind)

/-- All indices in a failed graph precede the terminal address. -/
theorem reached_index (reader : SavedReader) (visits : List PageAddress) (count : Nat)
    (bounded : ∀ p ∈ (0,0) :: visits, p.1 < count) :
    (reachedPage reader visits).1 < count := by
  exact bounded _ (reached_member reader visits)

/-- The failure occurs at the last block of a three-block document. -/
private theorem reached_index_witness :
    (reachedPage .ocaml [(1,0),(2,0)]).1 < 3 :=
  reached_index _ _ _ (by simp)

/-- Haskell drops a prefix.
OCaml and Racket index the array made from the original list. -/
def pageBlockAt (reader : SavedReader) (blocks : List PreparedBlock) (index : Nat) : Option PreparedBlock :=
  match reader with
  | .haskell => (blocks.drop index).head?
  | .ocaml | .racket => blocks.toArray[index]?
  | .spec | .rust => blocks[index]?

/-- Every lookup returns the original block at the selected position. -/
theorem page_block_at (reader : SavedReader) (blocks : List PreparedBlock) (index : Nat) :
    pageBlockAt reader blocks index = blocks[index]? := by
  cases reader <;> simp only [pageBlockAt,List.head?_drop,List.getElem?_toArray]

/-- The leading body does not mask a failed second block. -/
private theorem page_block_at_witness :
    pageBlockAt .haskell [overflowBody,spanExample] 1 = some spanExample :=
  page_block_at .haskell [overflowBody,spanExample] 1

/-- A failed line on an endnote or a body paragraph uses the ordinary line refusal. -/
def lineFailure : String := "layout.line-does-not-fit"

/-- A blocked table supersedes the paragraph at the same start.
Otherwise the role and source of the selected block determine the refusal. -/
def blockedIssue (reader : SavedReader) (block : PreparedBlock) (failed : Option PreparedTable) :
    String × ParagraphFailure :=
  match failed with
  | some table => tableProblem reader table
  | none =>
    let code := if headingRole reader block.role then headingFailure else lineFailure
    (block.id,code,0,sourceEnd reader block.text)

/-- A blocked table retains its own identifier and has no text interval. -/
theorem blocked_table (reader : SavedReader) (block : PreparedBlock) (table : PreparedTable) :
    blockedIssue reader block (some table) = (table.mark.id,tableCode,0,0) := by
  exact table_problem reader table

/-- The failed table and its target have different identifiers. -/
private theorem blocked_table_witness :
    blockedIssue .racket overflowBody (some measuredTable) = (measuredTable.mark.id,tableCode,0,0) :=
  blocked_table .racket overflowBody measuredTable

/-- The complete byte range includes every cluster, even on a line starting after byte zero. -/
theorem blocked_paragraph (reader : SavedReader) (block : PreparedBlock) (ready : blockReady block) :
    blockedIssue reader block none =
      (block.id,if requiresHeadingPage block.role then headingFailure else lineFailure,
        0,(String.ofList (inputChars block.text)).utf8ByteSize) := by
  have role : headingRole reader block.role = requiresHeadingPage block.role := by
    cases block.role <;> cases reader <;> rfl
  simp only [blockedIssue,role,source_end reader _ ready.2]
  rfl

/-- A multibyte heading occupies more bytes than characters. -/
private theorem blocked_paragraph_witness :
    blockedIssue .haskell spanExample none = (spanExample.id,headingFailure,0,3) := by
  exact blocked_paragraph .haskell spanExample ⟨Nat.le_refl 2,by decide +kernel⟩

/-- Each reported table registration belongs to the original table list.
A failed search has a nonterminal origin and cannot have reached the end of the document. -/
structure PageBlockage (blocks : List PreparedBlock) (tables : List PreparedTable) where
  /-- The origin is implicit in the search map. -/
  visits : List PageAddress
  /-- A completed paragraph list would have produced a page layout. -/
  private bounded : ∀ p ∈ (0,0) :: visits, p.1 < blocks.length
  /-- The registration selected among unsuccessful table attempts at one line start. -/
  failure : PageAddress → Option (Fin tables.length)

/-- Resolve the failed registration only at the selected address. -/
def pageProblem (reader : SavedReader) (blocks : List PreparedBlock) (tables : List PreparedTable)
    (blocked : PageBlockage blocks tables) : Option (String × ParagraphFailure) := do
  let point := reachedPage reader blocked.visits
  let block ← pageBlockAt reader blocks point.1
  let failed := (blocked.failure point).map fun index => tables[index.val]
  return blockedIssue reader block failed

/-- An earlier table attempt cannot displace the blocked heading. -/
def staleTable : PageBlockage [overflowBody,spanExample] [measuredTable] :=
  ⟨[(0,3),(1,0)],by simp,fun point => if point == (0,0) then some ⟨0,by decide⟩ else none⟩

/-- The paragraph selected by any reader belongs to the original block list. -/
theorem blocked_bound (reader : SavedReader) (blocks : List PreparedBlock) (tables : List PreparedTable)
    (blocked : PageBlockage blocks tables) :
    (reachedPage reader blocked.visits).1 < blocks.length := by
  exact reached_index reader _ _ blocked.bounded

/-- The only failed table belongs to an earlier paragraph. -/
private theorem blocked_bound_witness :
    (reachedPage .rust staleTable.visits).1 < [overflowBody,spanExample].length :=
  blocked_bound .rust _ _ staleTable

/-- The final address is always in bounds.
The response preserves the complete interval of the reached block or the empty interval of its table. -/
theorem page_problem (reader : SavedReader) (blocks : List PreparedBlock) (tables : List PreparedTable)
    (blocked : PageBlockage blocks tables) (valid : ∀ block ∈ blocks, blockReady block) :
    pageProblem reader blocks tables blocked =
      some (blockedIssue .spec (getElem blocks (reachedPage .spec blocked.visits).1 (blocked_bound .spec _ _ blocked))
        ((blocked.failure (reachedPage .spec blocked.visits)).map fun i => tables[i.val])) := by
  have bound := reached_index .spec _ _ blocked.bounded
  have ready := valid _ (List.getElem_mem bound)
  simp only [pageProblem,reached_page reader,page_block_at,List.getElem?_eq_getElem bound,
    bind,Option.bind,pure]
  cases h : blocked.failure (reachedPage .spec blocked.visits) with
  | none =>
    simp only [Option.map_none,blocked_paragraph reader _ ready,blocked_paragraph .spec _ ready]
  | some index => simp only [Option.map_some,blocked_table]

/-- Both blocks have valid source coverage. -/
private theorem ready_example (entry : PreparedBlock) (used : entry ∈ [overflowBody,spanExample]) :
    blockReady entry := by
  simp only [List.mem_cons,List.not_mem_nil,or_false] at used
  rcases used with rfl | rfl
  · exact ⟨True.intro,by decide +kernel⟩
  · exact ⟨Nat.le_refl 2,by decide +kernel⟩

/-- The first paragraph had a failed table, but a different path reached the second paragraph. -/
private theorem page_problem_witness :
    pageProblem .rust [overflowBody,spanExample] [measuredTable] staleTable =
      some (spanExample.id,headingFailure,0,3) := by
  exact page_problem .rust _ _ staleTable ready_example

/-- A failed graph selects an actual refusal for every engine. -/
theorem page_problem_present (reader : SavedReader) (blocks : List PreparedBlock) (tables : List PreparedTable)
    (blocked : PageBlockage blocks tables) :
    (pageProblem reader blocks tables blocked).isSome = true := by
  have bound := reached_index reader _ _ blocked.bounded
  simp only [pageProblem,page_block_at,List.getElem?_eq_getElem bound]
  rfl

/-- The earlier table is not needed to obtain a refusal. -/
private theorem page_problem_present_witness :
    (pageProblem .ocaml [overflowBody,spanExample] [measuredTable] staleTable).isSome = true :=
  page_problem_present .ocaml _ _ staleTable

/-- The common prepared document at the entrance to the joint page and line search. -/
structure PageJob where
  /-- The request carries the page settings and original block data. -/
  body : JsonDatum
  /-- Inherited writing direction and extent. -/
  frame : DocumentFrame
  /-- The original document order includes empty paragraphs. -/
  blocks : List PreparedBlock
  /-- The checked grid size. -/
  size : GridSize
  /-- The requested column count. -/
  columns : Fin 2147483648
  /-- Figures, tables and notes remain in registration order. -/
  assets : Attachments
  /-- Measured note lines in the two placement areas. -/
  areas : OrderedNotes

/-- Paths are partitioned by paragraph before the renderer receives them. -/
abbrev PageAttempt (Step : Type) (job : PageJob) :=
  PageBlockage job.blocks job.assets.tables ⊕ List (List Step)

/-- A page search either runs out of admissible steps or selects one complete path. -/
abbrev PageSearch (Step : Type) := (job : PageJob) → PageAttempt Step job

/-- The renderer receives only a completed path and the original note diagnostics. -/
abbrev PageRendering (Step : Type) := PageJob → List (List Step) → List JsonDatum → String → String ⊕ String

/-- The search result, including a failure, determines the only response for this document. -/
def finishPage {Step : Type} (reader : SavedReader) (job : PageJob) (reports : List JsonDatum)
    (id : String) (render : PageRendering Step) (answer : PageAttempt Step job) : String ⊕ String :=
  match answer with
  | .inl blocked =>
    match pageProblem reader job.blocks job.assets.tables blocked with
    | some error => .inr (documentFailure reader id error.1 error.2)
    | none => .inl "missing paragraph"
  | .inr groups => render job groups reports id

/-- A failed search cannot become a protocol error or leak an incomplete page.
Its refusal is independent of the renderer and the note diagnostics. -/
theorem finish_blocked {Step : Type} (reader : SavedReader) (job : PageJob) (reports : List JsonDatum)
    (id : String) (render : PageRendering Step) (blocked : PageBlockage job.blocks job.assets.tables)
    (valid : ∀ block ∈ job.blocks, blockReady block) :
    ∃ error, pageProblem .spec job.blocks job.assets.tables blocked = some error ∧
      finishPage reader job reports id render (.inl blocked) =
        .inr (documentFailure .spec id error.1 error.2) := by
  have agrees := (page_problem reader _ _ blocked valid).trans (page_problem .spec _ _ blocked valid).symm
  cases result : pageProblem .spec job.blocks job.assets.tables blocked with
  | none =>
    have found := page_problem_present .spec _ _ blocked
    simp [result] at found
  | some error =>
    exact ⟨error,rfl,by simp only [finishPage,agrees,result,(limit_record reader id error.1 error.2).2]⟩

/-- A nonempty title at the end of the document has no following body. -/
def unpairedTitle : JsonDatum :=
  .object [("kind".toList,.text "run-in-heading".toList),("id".toList,.text ['h']),
    ("text".toList,noteField "text" markedNote)]

/-- The preceding ordinary paragraph can fit the first column. -/
def unpairedDocument : JsonDatum :=
  .object [("writing_mode".toList,.text "vertical-rl".toList),("page".toList,noteField "page" noteDocument),
    ("blocks".toList,.array [notedBlock,unpairedTitle])]

/-- The frame retains the same two input blocks. -/
def unpairedFrame : DocumentFrame := {noteFrame with blocks := [notedBlock,unpairedTitle]}

/-- The title and the body share the same measured text. -/
def unpairedBlock : PreparedBlock := ⟨"h",.shared false none none false,overflowBody.text⟩

/-- The prepared input reaches the first line of the title. -/
def pageExample : PageJob :=
  ⟨unpairedDocument,unpairedFrame,[overflowBody,unpairedBlock],(8,47,32),⟨1,by decide⟩,emptyAssets,([],[])⟩

/-- The first paragraph has one complete line.
There are no table registrations. -/
def titleStop : PageBlockage pageExample.blocks pageExample.assets.tables :=
  ⟨[(0,3),(1,0)],by simp [pageExample],fun _ => none⟩

/-- Both blocks in the request pass the role and text checks. -/
private theorem title_ready (entry : PreparedBlock) (used : entry ∈ pageExample.blocks) :
    blockReady entry :=
  declared_blocks unpairedFrame unpairedFrame.blocks pageExample.blocks rfl entry used

/-- A visible rendering of the selected line count distinguishes a successful page from a refusal. -/
def pageExampleRendering : PageRendering Nat :=
  fun _ groups _ _ => .inr (toString groups.flatten.length)

/-- The renderer would return a number.
The refusal bypasses it. -/
private theorem finish_blocked_witness :
    ∃ error, pageProblem .spec pageExample.blocks pageExample.assets.tables titleStop = some error ∧
      finishPage .ocaml pageExample [] unpairedBlock.id pageExampleRendering (.inl titleStop) =
        .inr (documentFailure .spec unpairedBlock.id error.1 error.2) :=
  finish_blocked .ocaml pageExample [] unpairedBlock.id pageExampleRendering titleStop title_ready

/-- A complete search forwards every selected group and note report in order. -/
theorem finish_selected {Step : Type} (reader : SavedReader) (job : PageJob) (reports : List JsonDatum)
    (id : String) (render : PageRendering Step) (selected : List (List Step)) :
    finishPage reader job reports id render (.inr selected) = render job selected reports id := by
  rfl

/-- An empty paragraph consumes a group without adding a line. -/
private theorem finish_selected_witness :
    finishPage .rust pageExample [] measuredTable.mark.id pageExampleRendering (.inr [[],[3,6]]) =
      pageExampleRendering pageExample [[],[3,6]] [] measuredTable.mark.id :=
  finish_selected .rust pageExample [] _ pageExampleRendering _

/-- Neither source validation nor page admission blocks the example. -/
theorem unpaired_domain (compose : ParagraphEngine) :
    registeredDomain [] (fun _ => none) compose (8,47,32) ⟨1,by decide⟩ [none,none]
      emptyAssets 1 (.document unpairedDocument unpairedFrame [overflowBody,unpairedBlock]) [] := by
  have well : wireDomain unpairedDocument = true := by
    simp [unpairedDocument,unpairedTitle,noteDocument,adjacentBand,notedBlock,markedNote,noteField,noteMember,
      memberValue,wireDomain,boundedDatum,integerValues,uniqueKeys,keyCount] <;> decide +kernel
  refine ⟨⟨⟨⟨⟨⟨⟨⟨well,rfl,rfl⟩,rfl⟩,rfl⟩,?_⟩,trivial,?_⟩,rfl,by simp,rfl⟩,?_⟩,rfl,by simp⟩
  · exact (resolved_references .spec 1 unpairedFrame [overflowBody,unpairedBlock] emptyAssets
      (by simp [emptyAssets])).mp rfl
  · have validated : pagePreflight .spec [] overflowBody.text = none := by decide +kernel
    have point : callerOffset .spec [] (fun _ => none) (fun _ => false) overflowBody.text = none := by decide +kernel
    simp only [selectLayout,document_build_order,deferred_builders,unpairedBlock,emptyAssets,
      List.map_cons,List.map_nil,List.cons_append,List.nil_append,List.findSome?,show appendixPairs [] = [] from rfl,
      validated,point,bind,Except.bind,pure,Except.pure]
    rfl
  · intro job used
    simp only [List.zip_cons_cons,List.zip_nil_left,List.mem_cons,List.not_mem_nil,or_false] at used
    rcases used with rfl | rfl
    · exact ⟨rfl,rfl,by intro h; contradiction⟩
    · exact ⟨rfl,rfl,by intro; exact ⟨rfl,rfl⟩⟩

/-- A successful paragraph engine still has a page placement to decide. -/
private theorem unpaired_domain_witness :
    registeredDomain [] (fun _ => none) (fun _ => .ok composedExample) (8,47,32) ⟨1,by decide⟩ [none,none]
      emptyAssets 1 (.document unpairedDocument unpairedFrame [overflowBody,unpairedBlock]) [] :=
  unpaired_domain _

/-- A failed search has a single possible response.
On success only the selected path needs a rendering agreement. -/
theorem finish_page {Step : Type} (reader : SavedReader) (job : PageJob) (reports : List JsonDatum)
    (id : String) (left right : PageRendering Step) (answer : PageAttempt Step job)
    (valid : ∀ block ∈ job.blocks, blockReady block)
    (rendered : ∀ groups, answer = .inr groups →
      left job groups reports id = right job groups reports id) :
    finishPage reader job reports id left answer = finishPage .spec job reports id right answer := by
  cases answer with
  | inl blocked =>
    obtain ⟨error,problem,first⟩ := finish_blocked reader job reports id left blocked valid
    obtain ⟨other,issue,second⟩ := finish_blocked .spec job reports id right blocked valid
    have same := Option.some.inj (problem.symm.trans issue)
    rw [first,second,same]
  | inr groups =>
    rw [finish_selected,finish_selected]
    exact rendered _ rfl

/-- No agreement on successful pages is needed for the failed title. -/
private theorem finish_page_witness :
    finishPage .haskell pageExample [] "n" pageExampleRendering (.inl titleStop) =
      finishPage .spec pageExample [] "n" (fun _ _ _ _ => .inl "unused") (Step := Nat) (.inl titleStop) :=
  finish_page .haskell pageExample [] "n" pageExampleRendering (fun _ _ _ _ => .inl "unused")
    (.inl titleStop) title_ready (by intros; contradiction)

/-- Distinct paths can reach the same final position.
Only the latest position and its failed registration affect the refusal. -/
def sameBlockage {blocks : List PreparedBlock} {tables : List PreparedTable}
    (left right : PageBlockage blocks tables) : Prop :=
  reachedPage .spec left.visits = reachedPage .spec right.visits ∧
    left.failure (reachedPage .spec left.visits) = right.failure (reachedPage .spec right.visits)

/-- Equal sets of addresses and agreement on the final attempted table suffice.
Nothing is required of table attempts at earlier starts. -/
theorem same_blockage (blocks : List PreparedBlock) (tables : List PreparedTable)
    (left right : PageBlockage blocks tables)
    (same : ∀ p, p ∈ (0,0) :: left.visits ↔ p ∈ (0,0) :: right.visits)
    (table : left.failure (reachedPage .spec left.visits) = right.failure (reachedPage .spec left.visits)) :
    sameBlockage left right := by
  have finalPosition := reached_set .spec .spec _ _ same
  exact ⟨finalPosition,by rw [← finalPosition,table]⟩

/-- Repeated visits to an earlier key and an old table failure are irrelevant. -/
private theorem same_blockage_witness :
    sameBlockage staleTable ⟨[(1,0),(0,3),(0,3)],by simp,fun _ => none⟩ := by
  apply same_blockage
  · intro p
    simp only [staleTable,List.mem_cons,List.not_mem_nil]
    grind
  · rfl

/-- Selecting the same failure yields the same answer for any two traversal orders. -/
theorem page_problem_equal (reader : SavedReader) (blocks : List PreparedBlock) (tables : List PreparedTable)
    (left right : PageBlockage blocks tables) (valid : ∀ block ∈ blocks, blockReady block)
    (same : sameBlockage left right) :
    pageProblem reader blocks tables left = pageProblem .spec blocks tables right := by
  rw [page_problem reader _ _ _ valid,page_problem .spec _ _ _ valid,same.2]
  have index := congrArg Prod.fst same.1
  simp only [index]

/-- The graph may omit a failed candidate at a start earlier than the final one. -/
private theorem page_problem_equal_witness :
    pageProblem .racket [overflowBody,spanExample] [measuredTable] staleTable =
      pageProblem .spec [overflowBody,spanExample] [measuredTable]
        ⟨[(1,0)],by simp,fun _ => none⟩ :=
  page_problem_equal .racket _ _ _ _ ready_example ⟨rfl,rfl⟩

/-- Successful alternatives agree on their selected groups.
Failed alternatives need only agree on the reported location and table. -/
def samePageAttempt {Step : Type} {job : PageJob} (left right : PageAttempt Step job) : Prop :=
  match left,right with
  | .inl first,.inl second => sameBlockage first second
  | .inr chosen,.inr other => chosen = other
  | _,_ => False

/-- Any given page execution is comparable with itself. -/
theorem same_attempt {Step : Type} (job : PageJob) (answer : PageAttempt Step job) :
    samePageAttempt answer answer := by
  cases answer
  · exact ⟨rfl,rfl⟩
  · exact rfl

/-- This failed execution has a nonempty prefix. -/
private theorem same_attempt_witness :
    samePageAttempt (job := pageExample) (Step := Nat) (.inl titleStop) (.inl titleStop) :=
  same_attempt pageExample (.inl titleStop)

/-- Successful paths carry their own rendering obligation.
A failure needs only the same selected address and table. -/
theorem comparable_pages {Step : Type} (reader : SavedReader) (job : PageJob) (reports : List JsonDatum)
    (id : String) (left right : PageRendering Step) (first second : PageAttempt Step job)
    (valid : ∀ block ∈ job.blocks, blockReady block) (same : samePageAttempt first second)
    (rendered : ∀ groups, second = .inr groups →
      left job groups reports id = right job groups reports id) :
    finishPage reader job reports id left first = finishPage .spec job reports id right second := by
  cases first with
  | inl a =>
    cases second with
    | inr groups => exact False.elim same
    | inl b =>
      have equal := page_problem_equal reader _ _ a b valid same
      obtain ⟨error,issue,result⟩ := finish_blocked .spec job reports id right b valid
      rw [result]
      simp only [finishPage,equal,issue,(limit_record reader id error.1 error.2).2]
  | inr groups =>
    cases second with
    | inl b => exact False.elim same
    | inr chosen =>
      have eq : groups = chosen := same
      rw [eq]
      exact finish_page reader job reports id left right _ valid rendered

/-- Two different traversals may return the same refusal. -/
private theorem comparable_pages_witness :
    finishPage .rust pageExample [] "n" pageExampleRendering (.inl titleStop) =
      finishPage .spec pageExample [] "n" pageExampleRendering (.inl ⟨[(1,0)],by simp [pageExample],fun _ => none⟩) :=
  comparable_pages .rust pageExample [] "n" pageExampleRendering pageExampleRendering
    (.inl titleStop) (.inl ⟨[(1,0)],by simp [pageExample],fun _ => none⟩)
    title_ready ⟨rfl,rfl⟩ (by intros; rfl)

/-- Successful admission supplies every input to the joint page and line search. -/
def pageAnswer {Step : Type} (reader : SavedReader) (search : PageSearch Step)
    (render : PageRendering Step) : OrderedContent :=
  fun areas reports route _ assets _ _ id input =>
    match route,input with
    | .paginated size columns,.document body frame blocks =>
      let job : PageJob := ⟨body,frame,blocks,size,columns,assets,areas⟩
      finishPage reader job reports id render (search job)
    | _,_ => .inl "missing page grid"

/-- The original body, asset registrations and ordered notes go into the same search.
The chosen path is the only input to rendering. -/
theorem page_answer {Step : Type} (reader : SavedReader) (job : PageJob) (reports : List JsonDatum)
    (points : List (Option Nat)) (line : Nat) (id : String) (before after : PageSearch Step)
    (left right : PageRendering Step) (valid : ∀ block ∈ job.blocks, blockReady block)
    (chosen : samePageAttempt (before job) (after job))
    (rendered : ∀ groups, after job = .inr groups →
      left job groups reports id = right job groups reports id) :
    pageAnswer reader before left job.areas reports (LayoutRoute.paginated job.size job.columns)
      points job.assets
      (blockStyles .spec (BlockRequest.document job.body job.frame job.blocks)) line id
      (BlockRequest.document job.body job.frame job.blocks) =
    pageAnswer .spec after right job.areas reports (LayoutRoute.paginated job.size job.columns)
      points job.assets
      (blockStyles .spec (BlockRequest.document job.body job.frame job.blocks)) line id
      (BlockRequest.document job.body job.frame job.blocks) := by
  change finishPage reader job reports id left (before job) = finishPage .spec job reports id right (after job)
  exact comparable_pages reader job reports id left right _ _ valid chosen rendered

/-- Supply the two visited addresses of the example to test the reporting boundary.
The empty result for shorter inputs is unused. -/
def titleTrace : PageSearch Nat :=
  fun job =>
    if bounded : 1 < job.blocks.length then
      .inl ⟨[(0,3),(1,0)],by simp; omega,fun _ => none⟩
    else .inr []

/-- The paginated request selects the second block without invoking the renderer. -/
private theorem page_answer_witness :
    let request := BlockRequest.document unpairedDocument unpairedFrame [overflowBody,unpairedBlock]
    let route := LayoutRoute.paginated (8,47,32) ⟨1,by decide⟩
    pageAnswer .rust titleTrace pageExampleRendering ([],[]) [] route [none,none] emptyAssets
      (blockStyles .spec request) 1 "n" request =
    .inr (documentFailure .spec "n" "h" (headingFailure,0,3)) := by
  exact page_answer .rust pageExample [] [none,none] 1 "n" titleTrace titleTrace
    pageExampleRendering pageExampleRendering title_ready (same_attempt _ _) (by intros; rfl)

/-- The first message reaches a failed title.
The second fails table admission before any placement. -/
def pageMessages : List UInt8 :=
  (compactJson .spec (.object [
    ("id".toList,.text ['n']),("protocol".toList,.text "jlreq.conformance.document/1".toList),
    ("spec".toList,.text "jlreq-2020-08-11+unicode-17.0.0".toList),
    ("request".toList,unpairedDocument)])).toUTF8.data.toList ++ (10 :: tableMessages)

/-- A refusal from the page search passes through the same byte stream as a successful result. -/
def pageRun {Step : Type} (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (prepare : LinePreparation) (place : LinePlacement)
    (search : PageSearch Step) (render : PageRendering Step) : List (List UInt8) → Transcript :=
  tableRun reader rows width ideograph prepare place (pageAnswer reader search render)

/-- A job is eligible only after decoding, validation, line composition and all admission checks.
The note lines and reports must come from the same registrations. -/
def eligiblePage (rows : ClassRows) (width : Char → Option Char) (compose : ParagraphEngine)
    (job : PageJob) (reports : List JsonDatum) : Prop :=
  ∃ points line notes, registeredDomain rows width compose job.size job.columns points job.assets line
    (.document job.body job.frame job.blocks) notes ∧
    job.areas = orderNotes .spec (job.blocks.map (·.id)) notes ∧ reports = noteReports .spec notes ∧
    fittingNotes job.body job.frame job.size job.areas ∧
    ∀ table ∈ job.assets.tables, tableFits job.size.2.2 (bodyExtent job.frame.vertical job.size) table

/-- The inherited source of each eligible block is covered by a complete cluster sequence. -/
theorem eligible_blocks (rows : ClassRows) (width : Char → Option Char) (compose : ParagraphEngine)
    (job : PageJob) (reports : List JsonDatum) (eligible : eligiblePage rows width compose job reports)
    (block : PreparedBlock) (used : block ∈ job.blocks) : blockReady block := by
  obtain ⟨_,_,_,ready,_⟩ := eligible
  exact declared_blocks job.frame job.frame.blocks job.blocks ready.1.1.1.1.1.1.1.2.2 block used

/-- The concrete example contains no notes or tables that could intercept the response. -/
private theorem title_eligible (compose : ParagraphEngine) :
    eligiblePage [] (fun _ => none) compose pageExample [] := by
  refine ⟨[none,none],1,[],unpaired_domain compose,?_,rfl,?_,?_⟩
  · simp [pageExample,orderNotes,allNoteLines]
  · simp [fittingNotes,pageExample]
  · simp [pageExample,emptyAssets]

/-- The second source is a nonempty shared heading. -/
private theorem eligible_blocks_witness : blockReady unpairedBlock :=
  eligible_blocks _ _ _ _ _ (title_eligible (fun _ => .ok composedExample)) _ (by simp [pageExample])

/-- Agreement is required only on the eligible search inputs.
Rendering needs to agree only on selected groups. -/
theorem page_calls {Step : Type} (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (first second : LinePreparation)
    (left right : LinePlacement)
    (inputs : ∀ value, registrationInput rows width value → first value = second value)
    (placed : ∀ value path warning, registrationInput rows width value → chosenLines second value path warning →
      left value path warning = right value path warning)
    (depths : placedHeights (searchedParagraph .spec second right) rows width)
    (before after : PageSearch Step) (draw output : PageRendering Step)
    (chosen : ∀ job reports, eligiblePage rows width (searchedParagraph .spec second right) job reports →
      samePageAttempt (before job) (after job))
    (rendered : ∀ job reports groups id, eligiblePage rows width (searchedParagraph .spec second right) job reports →
      after job = .inr groups → draw job groups reports id = output job groups reports id)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    pageRun reader rows width ideograph first left before draw chunks =
      pageRun .spec rows width (fun _ => false) second right after output parts := by
  apply table_calls reader rows checked _ _ _ _ _ _ inputs placed depths _ _ _ chunks parts bytes
  intro size columns points assets line id body frame blocks notes valid fits tables
  let areas := orderNotes .spec (blocks.map (·.id)) notes
  let job : PageJob := ⟨body,frame,blocks,size,columns,assets,areas⟩
  have eligible : eligiblePage rows width (searchedParagraph .spec second right) job (noteReports .spec notes) :=
    ⟨points,line,notes,valid,rfl,rfl,fits,tables⟩
  exact page_answer reader job _ points line id before after draw output
    (eligible_blocks rows width _ job _ eligible) (chosen job _ eligible)
    (fun groups success => rendered job _ groups _ eligible success)

/-- The sample layout is nonempty and has a positive bounded depth. -/
private theorem page_example_depth (width : Char → Option Char) :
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
private theorem page_calls_witness :
    pageRun .haskell [] (fun _ => none) (fun _ => true) exampleBreaks examplePlacement
      titleTrace pageExampleRendering [pageMessages.take 8,pageMessages.drop 8] =
    pageRun .spec [] (fun _ => none) (fun _ => false) exampleBreaks examplePlacement
      titleTrace pageExampleRendering [pageMessages] :=
  page_calls .haskell [] (by decide) _ _ _ _ _ _ (by intros; rfl) (by intros; rfl)
    (page_example_depth _) _ _ _ _ (by intros; apply same_attempt) (by intros; rfl) _ _ (by simp)

/-- Independent searches can revisit different addresses.
Only the reported blockage or the selected complete groups must agree. -/
theorem page_run {Step : Type} (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (prepare : LinePreparation)
    (place : LinePlacement) (depths : placedHeights (searchedParagraph .spec prepare place) rows width)
    (before after : PageSearch Step) (draw output : PageRendering Step)
    (chosen : ∀ job reports, eligiblePage rows width (searchedParagraph .spec prepare place) job reports →
      samePageAttempt (before job) (after job))
    (rendered : ∀ job reports groups id, eligiblePage rows width (searchedParagraph .spec prepare place) job reports →
      after job = .inr groups → draw job groups reports id = output job groups reports id)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    pageRun reader rows width ideograph prepare place before draw chunks =
      pageRun .spec rows width (fun _ => false) prepare place after output parts := by
  exact page_calls reader rows checked _ _ _ _ _ _ (by intros; rfl) (by intros; rfl)
    depths _ _ _ _ chosen rendered chunks parts bytes

/-- A leading empty chunk preserves both responses. -/
private theorem page_run_witness :
    pageRun .ocaml [] (fun _ => none) (fun _ => true) exampleBreaks examplePlacement
      titleTrace pageExampleRendering [[],pageMessages] =
    pageRun .spec [] (fun _ => none) (fun _ => false) exampleBreaks examplePlacement
      titleTrace pageExampleRendering [pageMessages] :=
  page_run .ocaml [] (by decide) _ _ _ _ (page_example_depth _) _ _ _ _
    (by intros; apply same_attempt) (by intros; rfl) _ _ (by simp)

/-- Each reader can supply a separate search and renderer.
All six pairs agree if those computations satisfy the local obligations on admitted jobs. -/
theorem page_pairs {Step : Type} (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool)
    (prepare : LinePreparation) (place : LinePlacement)
    (depths : placedHeights (searchedParagraph .spec prepare place) rows width)
    (search : SavedReader → PageSearch Step) (render : SavedReader → PageRendering Step)
    (chosen : ∀ reader job reports, eligiblePage rows width (searchedParagraph .spec prepare place) job reports →
      samePageAttempt (search reader job) (search .spec job))
    (rendered : ∀ reader job reports groups id, eligiblePage rows width (searchedParagraph .spec prepare place) job reports →
      search .spec job = .inr groups → render reader job groups reports id = render .spec job groups reports id)
    (r h o k : List (List UInt8)) (hsBytes : r.flatten = h.flatten)
    (mlBytes : r.flatten = o.flatten) (rkBytes : r.flatten = k.flatten) :
    sixTranscripts (pageRun .rust rows width ideograph prepare place (search .rust) (render .rust) r)
      (pageRun .haskell rows width ideograph prepare place (search .haskell) (render .haskell) h)
      (pageRun .ocaml rows width ideograph prepare place (search .ocaml) (render .ocaml) o)
      (pageRun .racket rows width ideograph prepare place (search .racket) (render .racket) k) := by
  have all (reader : SavedReader) (parts : List (List UInt8)) (eq : parts.flatten = r.flatten) :=
    page_run reader rows checked width ideograph prepare place depths _ _ _ _ (chosen reader) (rendered reader)
      parts r eq
  rw [all .rust r rfl,all .haskell h hsBytes.symm,all .ocaml o mlBytes.symm,all .racket k rkBytes.symm]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- A failed title precedes the table refusal under four different byte partitions. -/
private theorem page_pairs_witness :
    sixTranscripts (pageRun .rust [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement titleTrace pageExampleRendering [pageMessages])
      (pageRun .haskell [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement titleTrace pageExampleRendering [pageMessages.take 17,pageMessages.drop 17])
      (pageRun .ocaml [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement titleTrace pageExampleRendering [pageMessages,[]])
      (pageRun .racket [] (fun _ => some '=') (fun _ => false)
      exampleBreaks examplePlacement titleTrace pageExampleRendering [[],pageMessages]) :=
  page_pairs [] (by decide) (fun _ => some '=') (fun _ => false)
    exampleBreaks examplePlacement (page_example_depth _) (fun _ => titleTrace) (fun _ => pageExampleRendering)
    (by intros; apply same_attempt) (by intros; rfl)
    [pageMessages] [pageMessages.take 17,pageMessages.drop 17] [pageMessages,[]] [[],pageMessages]
    (by simp) (by simp) (by simp)

end Jlreq.Wire
