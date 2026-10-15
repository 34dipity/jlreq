-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

/-!
# Reordering a line for display

`visual_order` in `crates/jlreq/src/engine/result.rs` is the order the facade walks a line's cells in, which is the order their glyphs are drawn in.
It groups the cells into units, a maximal run of consecutive cells that carry one construct being one unit and every other cell a unit of its own.
The construct a cell carries is the innermost one that covers it, so a construct nested inside another splits the outer one's cells into several units.
Each unit takes the level of its first cell, `unicode-bidi` reorders the units by rule L2 of UAX #9, and each unit is expanded into its own cells in logical order.
ADR 0031 says why the reordering runs over units rather than over cells: a warichu or furiwake lane restarts behind its predecessor, and the cursor can take that step back only while the two cells are next to each other in the walk.
The section of `docs/design/geometry.md` on the order a line is drawn in states the order these definitions encode, with the text of rule L2 and the revision of UAX #9 it is quoted from, and every theorem about them cites it.

This module states that order as definitions that run, so the oracle can evaluate them.
`reorder` is rule L2 as UAX #9 words it: "From the highest level found in the text to the lowest odd level on each line, including intermediate levels not actually present in the text, reverse any contiguous sequence of characters that are at that level or higher."
Its characters carry their levels as they move, so each pass reads the level of each character where the earlier passes left it.
`units` groups a line's cells into units, `visualCells` expands the units in any order it is given, `unitLevels` gives each unit its level, and `visualOrder` puts them together as `visual_order` does.

`THEOREMS.toml` freezes what the theorems state and not the bodies of these definitions, so the theorems are stated to determine the definitions: `reorder`, `units`, `unitLevels` and `visualOrder` on every input, and `visualCells` on every order that is a permutation of the units, which is every order `visualOrder` gives it.
A body that answered otherwise on one of those inputs would falsify one of the theorems.
`reorder` is a permutation under which a later character precedes an earlier one exactly when the lowest level from the one to the other is odd.
`units` laid end to end are the line's cells in logical order, two neighboring cells share a unit exactly when they carry one construct, and no unit is empty.
`visualCells` is a permutation of the cells in which each unit is one stretch in logical order and two cells of different units come in the order their units do, for every permutation of the units, whatever the crate answers, so `unicode-bidi` appears only as that hypothesis and never as an axiom.
`unitLevels` holds at the index of each unit the level of that unit's first cell, and nothing at an index past the last unit.
`visualOrder` gives `visualCells` only a permutation of the units, because `unitLevels` holds one level for each unit and `reorder` is a permutation of the indices of the levels it is given; what `visualCells` answers for another order is fixed by no theorem, and nothing reads it.
`visualOrder` is a permutation of the cells that keeps a construct's neighboring cells together, under which a cell of a later unit precedes a cell of an earlier one exactly when the lowest level the units from the one to the other take is odd.
`reorder` is rule L2 written from the text of UAX #9 rather than from the crate, and the vectors are what compare the two.

Levels are natural numbers without a bound.
UAX #9 resolves no level above 126, and `unicode-bidi` refuses to make a level above it, so `visual_order` gives level 0 to a unit whose first cell has one; `unitLevels` does the same, so the model follows the function at every level a cell's `u8` can hold.
`reorder` is rule L2 at every level, and a line with no construct is reordered by it at the levels UAX #9 resolves.

`reorder_swaps` is proved by induction on the number of passes, the lowest pass last.
On a stretch of the line whose characters are all at the lowest level or higher, the lowest pass reverses what the passes above it made of the stretch; a character below the lowest level stays where it stands, and every pass treats the stretches on either side of it apart.
The theorems about `units` go by induction on the line, through the first unit of the cells after its first, and those about `visualCells` and `visualOrder` rest on them and on the two theorems about `reorder`.
`visualCells_follows` is proved of every order, so its hypothesis that the order is a permutation of the units is one the frozen statement keeps and the proof does not use.
The private theorems at the end of this module apply each theorem to one input its hypotheses hold of together, so none of them is vacuous.
-/

namespace Jlreq.Bidi

/-- One pass of rule L2 at level `k` over `line`, where `run` is the part of a run at level `k` or higher that ends right before `line`, already reversed.
A character is its logical index and its resolved level, in that order. -/
def reverseRunsAfter (k : Nat) : List (Nat × Nat) → List (Nat × Nat) → List (Nat × Nat)
  | run, [] => run
  | run, character :: rest =>
    if k ≤ character.2 then reverseRunsAfter k (character :: run) rest
    else run ++ character :: reverseRunsAfter k [] rest

/-- One pass of rule L2 at level `k`: every maximal run of characters in `line` whose level is `k` or higher, reversed, and every other character where it stands. -/
def reverseRuns (k : Nat) (line : List (Nat × Nat)) : List (Nat × Nat) :=
  reverseRunsAfter k [] line

/-- The passes of rule L2 over `line` at the `count` levels from `lowest + count - 1` down to `lowest`, the highest first. -/
def reverseDownTo (lowest : Nat) : Nat → List (Nat × Nat) → List (Nat × Nat)
  | 0, line => line
  | count + 1, line => reverseDownTo lowest count (reverseRuns (lowest + count) line)

/-- The lowest odd level at or above `level`. -/
def lowestOddFrom (level : Nat) : Nat :=
  if level % 2 = 1 then level else level + 1

/-- Rule L2 of UAX #9 over a line whose characters, in logical order, have the resolved levels `levels`: the logical index of each character, in visual order.
The passes run from the highest level of the line down to the lowest odd level at or above its lowest level, one pass at every level between, whether a character has it or not.
A line at one even level takes no pass and keeps its logical order. -/
def reorder (levels : List Nat) : List Nat :=
  let highest := levels.max?.getD 0
  let lowest := lowestOddFrom (levels.min?.getD 0)
  (reverseDownTo lowest (highest + 1 - lowest) ((List.range levels.length).zip levels)).map Prod.fst

/-- Whether two cells next to each other on a line are in one unit: both carry a construct, and the same one. -/
def joins : Option Nat → Option Nat → Bool
  | some first, some second => first == second
  | _, _ => false

/-- The units of a stretch of cells that carry the constructs `constructs`, the first of which is cell `start` of the line: each unit the indices of its cells in logical order, and the units in logical order.
The last case is never reached, because a stretch that holds a cell has at least one unit. -/
def unitsFrom : Nat → List (Option Nat) → List (List Nat)
  | _, [] => []
  | start, [_] => [[start]]
  | start, first :: second :: rest =>
    match unitsFrom (start + 1) (second :: rest) with
    | unit :: after => if joins first second then (start :: unit) :: after else [start] :: unit :: after
    | [] => [[start]]

/-- The units of a line whose cells, in logical order, carry the constructs `constructs`, where `none` is a cell of plain text.
A maximal run of consecutive cells that carry one construct is one unit, and every other cell is a unit of its own.
A cell carries only the innermost construct that covers it, so a unit is a run of one innermost construct, and a construct nested inside another splits the outer one's cells into several units.
Each unit is the indices of its cells in logical order, and the units are in logical order. -/
def units (constructs : List (Option Nat)) : List (List Nat) :=
  unitsFrom 0 constructs

/-- The cells of a line whose cells carry the constructs `constructs`, with its units in the order `order` lists them by index, and each unit expanded into its own cells in logical order.
An index that names no unit adds no cell, which no theorem states, because `visualOrder` gives this definition only orders that list each unit once. -/
def visualCells (constructs : List (Option Nat)) (order : List Nat) : List Nat :=
  (order.filterMap fun unit => (units constructs)[unit]?).flatten

/-- A cell of a line, as the reordering reads it. -/
structure Cell where
  /-- The innermost construct that covers the cell, by its ordinal in the document, or `none` for a cell of plain text. -/
  construct : Option Nat
  /-- The cell's resolved bidi level. -/
  level : Nat

/-- The level each unit of the line `cells` takes, the units in logical order: the level of the unit's first cell, or 0 when that level is above 126, the highest UAX #9 resolves, because `unicode-bidi` refuses a level above it and `visual_order` falls back to a left-to-right one.
Taking the first cell's level is the facade's choice and not UAX #9's, which treats an inline object as U+FFFC OBJECT REPLACEMENT CHARACTER, a neutral whose level the text around it resolves; the two differ where a construct's cells have different levels. -/
def unitLevels (cells : List Cell) : List Nat :=
  (units (cells.map Cell.construct)).map fun unit =>
    ((unit.head?.bind fun index => cells[index]?).map fun cell =>
      if cell.level ≤ 126 then cell.level else 0).getD 0

/-- The order the facade walks the cells of the line `cells` in: its units reordered by rule L2 at the levels they take, each expanded into its own cells in logical order. -/
def visualOrder (cells : List Cell) : List Nat :=
  visualCells (cells.map Cell.construct) (reorder (unitLevels cells))

/-- A pass of rule L2 moves characters and neither adds nor drops one: what it gives is the run it holds and the line after it, in some order. -/
private theorem reverseRunsAfter_perm (k : Nat) (run line : List (Nat × Nat)) :
    (reverseRunsAfter k run line).Perm (run ++ line) := by
  induction line generalizing run with
  | nil =>
    rw [reverseRunsAfter, List.append_nil]
  | cons character rest ih =>
    rw [reverseRunsAfter]
    split
    · exact (ih (character :: run)).trans List.perm_middle.symm
    · have moved := ((ih []).cons character).append_left run
      rw [List.nil_append] at moved
      exact moved

/-- A pass of rule L2 at level `k` over characters that are all at `k` or higher reverses them, and puts the run it holds after them. -/
private theorem reverseRunsAfter_high (k : Nat) (run line : List (Nat × Nat))
    (high : ∀ character ∈ line, k ≤ character.2) :
    reverseRunsAfter k run line = line.reverse ++ run := by
  induction line generalizing run with
  | nil =>
    rw [reverseRunsAfter, List.reverse_nil, List.nil_append]
  | cons character rest ih =>
    rw [reverseRunsAfter, ite_eq_left (high character List.mem_cons_self),
      ih (character :: run) (fun other member => high other (List.mem_cons_of_mem character member)),
      List.reverse_cons, List.append_assoc, List.singleton_append]

/-- A pass of rule L2 at level `k` leaves a character below `k` where it stands, and passes over the characters on either side of it apart. -/
private theorem reverseRunsAfter_split (k : Nat) (run before after : List (Nat × Nat))
    (character : Nat × Nat) (low : character.2 < k) :
    reverseRunsAfter k run (before ++ character :: after) =
      reverseRunsAfter k run before ++ character :: reverseRunsAfter k [] after := by
  induction before generalizing run with
  | nil =>
    simp only [List.nil_append, reverseRunsAfter, Nat.not_le.mpr low, ↓reduceIte]
  | cons first rest ih =>
    by_cases high : k ≤ first.2
    · simp only [List.cons_append, reverseRunsAfter, high, ↓reduceIte]
      exact ih (first :: run)
    · simp only [List.cons_append, reverseRunsAfter, high, ↓reduceIte, ih [], List.append_assoc]

/-- The passes of rule L2 move characters and neither add nor drop one. -/
private theorem reverseDownTo_perm (lowest count : Nat) (line : List (Nat × Nat)) :
    (reverseDownTo lowest count line).Perm line := by
  induction count generalizing line with
  | zero => exact List.Perm.refl line
  | succ count ih =>
    rw [reverseDownTo]
    have pass := reverseRunsAfter_perm (lowest + count) [] line
    rw [List.nil_append] at pass
    exact (ih _).trans pass

/-- The passes of rule L2 at levels above a character's leave it where it stands, and pass over the characters on either side of it apart. -/
private theorem reverseDownTo_split (lowest count : Nat) (before after : List (Nat × Nat))
    (character : Nat × Nat) (low : character.2 < lowest) :
    reverseDownTo lowest count (before ++ character :: after) =
      reverseDownTo lowest count before ++ character :: reverseDownTo lowest count after := by
  induction count generalizing before after with
  | zero => rfl
  | succ count ih =>
    simp only [reverseDownTo, reverseRuns]
    rw [reverseRunsAfter_split (lowest + count) [] before after character (by omega)]
    exact ih _ _

/-- The passes of rule L2 at the `count + 1` levels from `lowest` up are the passes at the `count` levels above `lowest`, then the pass at `lowest`. -/
private theorem reverseDownTo_last (lowest count : Nat) (line : List (Nat × Nat)) :
    reverseDownTo lowest (count + 1) line = reverseRuns lowest (reverseDownTo (lowest + 1) count line) := by
  induction count generalizing line with
  | zero => rfl
  | succ count ih =>
    rw [reverseDownTo.eq_2 lowest line (count + 1), ih, reverseDownTo.eq_2 (lowest + 1) line count,
      show lowest + (count + 1) = lowest + 1 + count by omega]

/-- In a list without repeats, two different members never come in both orders. -/
private theorem pair_asymm {α : Type} (line : List α) (first second : α) (unique : line.Nodup)
    (distinct : first ≠ second) (forward : [first, second].Sublist line) :
    ¬[second, first].Sublist line := by
  induction line with
  | nil =>
    rw [List.sublist_nil] at forward
    cases forward
  | cons head rest ih =>
    rw [List.nodup_cons] at unique
    intro backward
    rw [List.sublist_cons_iff] at forward backward
    rcases forward with forward | ⟨_, same, _⟩
    · rcases backward with backward | ⟨_, same', _⟩
      · exact ih unique.2 forward backward
      · rw [List.cons.injEq] at same'
        exact unique.1 (same'.1 ▸ forward.subset (List.mem_cons_of_mem first List.mem_cons_self))
    · rw [List.cons.injEq] at same
      rcases backward with backward | ⟨_, same', _⟩
      · exact unique.1 (same.1 ▸ backward.subset (List.mem_cons_of_mem second List.mem_cons_self))
      · rw [List.cons.injEq] at same'
        exact distinct (same.1.trans same'.1.symm)

/-- Two different members of a list come in one order or the other. -/
private theorem pair_total {α : Type} (line : List α) (first second : α) (distinct : first ≠ second)
    (hasFirst : first ∈ line) (hasSecond : second ∈ line) :
    [first, second].Sublist line ∨ [second, first].Sublist line := by
  induction line with
  | nil => cases hasFirst
  | cons head rest ih =>
    rcases List.mem_cons.mp hasFirst with firstHead | firstLater
    · rcases List.mem_cons.mp hasSecond with secondHead | secondLater
      · exact absurd (firstHead.trans secondHead.symm) distinct
      · rw [firstHead]
        exact Or.inl (List.Sublist.cons_cons head (List.singleton_sublist.mpr secondLater))
    · rcases List.mem_cons.mp hasSecond with secondHead | secondLater
      · rw [secondHead]
        exact Or.inr (List.Sublist.cons_cons head (List.singleton_sublist.mpr firstLater))
      · exact (ih firstLater secondLater).imp (List.Sublist.cons head) (List.Sublist.cons head)

/-- In a list without repeats, of two different members the second comes before the first exactly when the first does not come before the second. -/
private theorem pair_flip {α : Type} (line : List α) (first second : α) (distinct : first ≠ second)
    (unique : line.Nodup) (hasFirst : first ∈ line) (hasSecond : second ∈ line) :
    [second, first].Sublist line ↔ ¬[first, second].Sublist line := by
  constructor
  · intro backward forward
    exact pair_asymm line first second unique distinct forward backward
  · intro notForward
    exact (pair_total line first second distinct hasFirst hasSecond).resolve_left notForward

/-- Two members of a list come in order in it when they both lie in its first part in that order, lie one in each part, or both lie in its second part in that order, and only then. -/
private theorem pair_append {α : Type} (left right : List α) (x y : α) :
    [x, y].Sublist (left ++ right) ↔
      [x, y].Sublist left ∨ (x ∈ left ∧ y ∈ right) ∨ [x, y].Sublist right := by
  constructor
  · intro sub
    obtain ⟨first, second, parts, inLeft, inRight⟩ := List.sublist_append_iff.mp sub
    rcases first with _ | ⟨a, _ | ⟨b, _ | ⟨c, rest⟩⟩⟩
    · rw [List.nil_append] at parts
      subst parts
      exact Or.inr (Or.inr inRight)
    · simp only [List.cons_append, List.nil_append, List.cons.injEq] at parts
      obtain ⟨rfl, rfl⟩ := parts
      exact Or.inr (Or.inl ⟨List.singleton_sublist.mp inLeft, List.singleton_sublist.mp inRight⟩)
    · simp only [List.cons_append, List.nil_append, List.cons.injEq] at parts
      obtain ⟨rfl, rfl, -⟩ := parts
      exact Or.inl inLeft
    · simp at parts
  · rintro (inLeft | ⟨xLeft, yRight⟩ | inRight)
    · exact List.sublist_append_of_sublist_left inLeft
    · exact (List.singleton_sublist.mpr xLeft).append (List.singleton_sublist.mpr yRight)
    · exact List.sublist_append_of_sublist_right inRight

/-- In a list without repeats, two members of its first part come in order in it exactly when they do in that part. -/
private theorem pair_left {α : Type} (left right : List α) (x y : α) (unique : (left ++ right).Nodup)
    (xLeft : x ∈ left) (yLeft : y ∈ left) :
    [x, y].Sublist (left ++ right) ↔ [x, y].Sublist left := by
  have apart := (List.nodup_append.mp unique).2.2
  rw [pair_append]
  constructor
  · rintro (inLeft | ⟨_, yRight⟩ | inRight)
    · exact inLeft
    · exact absurd rfl (apart y yLeft y yRight)
    · exact absurd rfl (apart x xLeft x (inRight.subset List.mem_cons_self))
  · exact Or.inl

/-- In a list without repeats, two members of its second part come in order in it exactly when they do in that part. -/
private theorem pair_right {α : Type} (left right : List α) (x y : α) (unique : (left ++ right).Nodup)
    (xRight : x ∈ right) :
    [x, y].Sublist (left ++ right) ↔ [x, y].Sublist right := by
  have apart := (List.nodup_append.mp unique).2.2
  rw [pair_append]
  constructor
  · rintro (inLeft | ⟨xLeft, _⟩ | inRight)
    · exact absurd rfl (apart x (inLeft.subset List.mem_cons_self) x xRight)
    · exact absurd rfl (apart x xLeft x xRight)
    · exact inRight
  · exact fun inRight => Or.inr (Or.inr inRight)

/-- The characters of a line with the logical indices from `start` on, `width` of them, each at the level `level` gives its index. -/
private def stretch (level : Nat → Nat) (start width : Nat) : List (Nat × Nat) :=
  (List.range' start width).map fun index => (index, level index)

/-- A stretch holds its characters in logical order. -/
private theorem stretch_ascending (level : Nat → Nat) (start width : Nat) :
    (stretch level start width).Pairwise fun a b => a.1 < b.1 :=
  List.pairwise_map.mpr List.pairwise_lt_range'

/-- A stretch holds no character twice. -/
private theorem stretch_nodup (level : Nat → Nat) (start width : Nat) :
    (stretch level start width).Nodup :=
  (stretch_ascending level start width).imp fun ordered same => by
    rw [same] at ordered
    exact Nat.lt_irrefl _ ordered

/-- A character of a stretch has an index in the stretch's range, and the level `level` gives that index. -/
private theorem stretch_mem (level : Nat → Nat) (start width : Nat) (character : Nat × Nat)
    (member : character ∈ stretch level start width) :
    start ≤ character.1 ∧ character.1 < start + width ∧ character = (character.1, level character.1) := by
  obtain ⟨index, inRange, rfl⟩ := List.mem_map.mp member
  exact ⟨(List.mem_range'_1.mp inRange).1, (List.mem_range'_1.mp inRange).2, rfl⟩

/-- Every index in a stretch's range is in it, at the level `level` gives it. -/
private theorem mem_stretch (level : Nat → Nat) (start width index : Nat) (low : start ≤ index)
    (high : index < start + width) : (index, level index) ∈ stretch level start width :=
  List.mem_map.mpr ⟨index, List.mem_range'_1.mpr ⟨low, high⟩, rfl⟩

/-- A stretch cut at one of its characters: the stretch before it, the character, and the stretch after it. -/
private theorem stretch_cut (level : Nat → Nat) (start width index : Nat) (low : start ≤ index)
    (high : index < start + width) :
    stretch level start width =
      stretch level start (index - start) ++
        (index, level index) :: stretch level (index + 1) (start + width - (index + 1)) := by
  have whole : (index - start) + (start + width - (index + 1) + 1) = width := by omega
  have middle : start + (index - start) = index := by omega
  have cut := List.range'_append_1 (s := start) (m := index - start) (n := start + width - (index + 1) + 1)
  rw [middle, whole, List.range'_succ] at cut
  unfold stretch
  rw [← cut, List.map_append, List.map_cons]

/-- The step of `reverseDownTo_order` from `count` passes to `count + 1`, over every stretch no wider than `bound`, by induction on `bound`. -/
private theorem reverseDownTo_order_step (level : Nat → Nat) (i j m : Nat) (before : i < j)
    (lower : ∀ t, i ≤ t → t ≤ j → m ≤ level t) (attained : ∃ t, i ≤ t ∧ t ≤ j ∧ level t = m)
    (count lowest : Nat)
    (previous : ∀ start width, start ≤ i → j < start + width →
      ([(j, level j), (i, level i)].Sublist (reverseDownTo (lowest + 1) count (stretch level start width)) ↔
        lowest + 1 ≤ m ∧ min count (m + 1 - (lowest + 1)) % 2 = 1))
    (bound : Nat) :
    ∀ start width, width ≤ bound → start ≤ i → j < start + width →
      ([(j, level j), (i, level i)].Sublist (reverseDownTo lowest (count + 1) (stretch level start width)) ↔
        lowest ≤ m ∧ min (count + 1) (m + 1 - lowest) % 2 = 1) := by
  induction bound with
  | zero =>
    intro start width narrow inside within
    omega
  | succ bound ih =>
    intro start width narrow inside within
    have distinct : (j, level j) ≠ (i, level i) := fun same => Nat.ne_of_gt before (congrArg Prod.fst same)
    by_cases low : ∃ t, start ≤ t ∧ t < start + width ∧ level t < lowest
    · obtain ⟨t, atLeast, below, tLow⟩ := low
      have unique := (reverseDownTo_perm lowest (count + 1) (stretch level start width)).nodup_iff.mpr
        (stretch_nodup level start width)
      rw [stretch_cut level start width t atLeast below,
        reverseDownTo_split lowest (count + 1) _ _ (t, level t) tLow] at unique ⊢
      have hasBefore : ∀ index, start ≤ index → index < t →
          (index, level index) ∈ reverseDownTo lowest (count + 1) (stretch level start (t - start)) :=
        fun index low high => (reverseDownTo_perm _ _ _).mem_iff.mpr
          (mem_stretch level start (t - start) index low (by omega))
      have hasAfter : ∀ index, t < index → index < start + width →
          (index, level index) ∈
            reverseDownTo lowest (count + 1) (stretch level (t + 1) (start + width - (t + 1))) :=
        fun index low high => (reverseDownTo_perm _ _ _).mem_iff.mpr
          (mem_stretch level (t + 1) (start + width - (t + 1)) index (by omega) (by omega))
      by_cases early : j < t
      · rw [pair_left _ _ _ _ unique (hasBefore j (by omega) early) (hasBefore i inside (by omega))]
        exact ih start (t - start) (by omega) inside (by omega)
      · by_cases late : t < i
        · have regroup : ∀ left right : List (Nat × Nat),
              left ++ (t, level t) :: right = (left ++ [(t, level t)]) ++ right := fun left right => by
            rw [List.append_assoc, List.singleton_append]
          rw [regroup] at unique ⊢
          rw [pair_right _ _ _ _ unique (hasAfter j (by omega) within)]
          exact ih (t + 1) (start + width - (t + 1)) (by omega) (by omega) (by omega)
        · have tooLow : m < lowest := Nat.lt_of_le_of_lt (lower t (by omega) (by omega)) tLow
          have forward : [(i, level i), (j, level j)].Sublist
              (reverseDownTo lowest (count + 1) (stretch level start (t - start)) ++
                (t, level t) :: reverseDownTo lowest (count + 1)
                  (stretch level (t + 1) (start + width - (t + 1)))) := by
            rw [pair_append]
            by_cases atCut : i = t
            · right
              right
              rw [atCut]
              exact List.Sublist.cons_cons _ (List.singleton_sublist.mpr (hasAfter j (by omega) within))
            · right
              left
              refine ⟨hasBefore i inside (by omega), ?_⟩
              by_cases endsAtCut : j = t
              · rw [endsAtCut]
                exact List.mem_cons_self
              · exact List.mem_cons_of_mem _ (hasAfter j (by omega) within)
          constructor
          · intro backward
            exact absurd backward (pair_asymm _ _ _ unique (Ne.symm distinct) forward)
          · intro claim
            omega
    · have high : ∀ t, start ≤ t → t < start + width → lowest ≤ level t :=
        fun t atLeast below => Nat.not_lt.mp fun tLow => low ⟨t, atLeast, below, tLow⟩
      have perm := reverseDownTo_perm (lowest + 1) count (stretch level start width)
      have allHigh : ∀ character ∈ reverseDownTo (lowest + 1) count (stretch level start width),
          lowest ≤ character.2 := by
        intro character member
        obtain ⟨atLeast, below, same⟩ := stretch_mem level start width character (perm.mem_iff.mp member)
        rw [same]
        exact high character.1 atLeast below
      have hasJ := perm.mem_iff.mpr (mem_stretch level start width j (by omega) within)
      have hasI := perm.mem_iff.mpr (mem_stretch level start width i inside (by omega))
      rw [reverseDownTo_last, reverseRuns, reverseRunsAfter_high lowest [] _ allHigh, List.append_nil,
        List.sublist_reverse_iff]
      show [(i, level i), (j, level j)].Sublist _ ↔ _
      rw [pair_flip _ _ _ distinct (perm.nodup_iff.mpr (stretch_nodup level start width)) hasJ hasI,
        previous start width inside within]
      obtain ⟨t, atLeast, atMost, reached⟩ := attained
      have : lowest ≤ m := reached ▸ high t (by omega) (by omega)
      omega

/-- The passes of rule L2 at the `count` levels from `lowest` up put a later character of a stretch before an earlier one exactly when an odd number of those levels are at or below `m`, the lowest level from the one to the other. -/
private theorem reverseDownTo_order (level : Nat → Nat) (i j m : Nat) (before : i < j)
    (lower : ∀ t, i ≤ t → t ≤ j → m ≤ level t) (attained : ∃ t, i ≤ t ∧ t ≤ j ∧ level t = m)
    (count : Nat) :
    ∀ lowest start width, start ≤ i → j < start + width →
      ([(j, level j), (i, level i)].Sublist (reverseDownTo lowest count (stretch level start width)) ↔
        lowest ≤ m ∧ min count (m + 1 - lowest) % 2 = 1) := by
  induction count with
  | zero =>
    intro lowest start width _ _
    show [(j, level j), (i, level i)].Sublist (stretch level start width) ↔ _
    constructor
    · intro backward
      have ordered := (stretch_ascending level start width).sublist backward
      have wrong : j < i := List.rel_of_pairwise_cons ordered List.mem_cons_self
      omega
    · intro odd
      omega
  | succ count ih =>
    intro lowest start width inside within
    exact reverseDownTo_order_step level i j m before lower attained count lowest (ih (lowest + 1))
      width start width (Nat.le_refl width) inside within

/-- The line `reorder` reorders, in logical order: the stretch from index 0 of the levels, as a function of the index. -/
private theorem zip_range_stretch (levels : List Nat) :
    (List.range levels.length).zip levels = stretch (fun index => levels.getD index 0) 0 levels.length := by
  apply List.ext_getElem
  · simp [stretch]
  · intro t inZip inStretch
    have bound : t < levels.length := by simpa using inZip
    simp [stretch, List.getElem_zip, List.getD_eq_getElem?_getD, List.getElem?_eq_getElem bound]

/-- Two indices come in order among the indices of a line that is a stretch in some order exactly when their characters do in the line. -/
private theorem pair_map_fst (level : Nat → Nat) (line : List (Nat × Nat)) (start width : Nat)
    (perm : line.Perm (stretch level start width)) (a b : Nat) :
    [a, b].Sublist (line.map Prod.fst) ↔ [(a, level a), (b, level b)].Sublist line := by
  constructor
  · intro sub
    obtain ⟨pair, inLine, same⟩ := List.sublist_map_iff.mp sub
    rcases pair with _ | ⟨first, _ | ⟨second, _ | ⟨third, rest⟩⟩⟩
    · simp at same
    · simp at same
    · simp only [List.map_cons, List.map_nil, List.cons.injEq, and_true] at same
      obtain ⟨rfl, rfl⟩ := same
      have firstIs := (stretch_mem level start width first
        (perm.mem_iff.mp (inLine.subset List.mem_cons_self))).2.2
      have secondIs := (stretch_mem level start width second
        (perm.mem_iff.mp (inLine.subset (List.mem_cons_of_mem _ List.mem_cons_self)))).2.2
      rw [← firstIs, ← secondIs]
      exact inLine
    · simp at same
  · intro sub
    exact sub.map Prod.fst

/-- The levels from index `i` to index `j` of a line, the part `reorder_swaps` takes the lowest of, as a function of the index. -/
private theorem extract_range (levels : List Nat) (i j : Nat) (within : j < levels.length) :
    levels.extract i (j + 1) = (List.range' i (j + 1 - i)).map fun index => levels.getD index 0 := by
  apply List.ext_getElem
  · simp only [List.extract_eq_take_drop, List.length_take, List.length_drop, List.length_map,
      List.length_range']
    omega
  · intro t inExtract inRange
    have bound : i + t < levels.length := by
      simp only [List.extract_eq_take_drop, List.length_take, List.length_drop] at inExtract
      omega
    simp [List.getD_eq_getElem?_getD, List.getElem?_eq_getElem bound]

/-- Rule L2 moves the characters of a line and neither adds nor drops one: what `reorder` gives is a permutation of the logical indices of the line. -/
theorem reorder_perm (levels : List Nat) : (reorder levels).Perm (List.range levels.length) := by
  have moved := (reverseDownTo_perm (lowestOddFrom (levels.min?.getD 0))
    (levels.max?.getD 0 + 1 - lowestOddFrom (levels.min?.getD 0))
    ((List.range levels.length).zip levels)).map Prod.fst
  rw [zip_range_stretch] at moved
  unfold stretch at moved
  rw [List.map_map] at moved
  simp only [reorder]
  rw [zip_range_stretch]
  unfold stretch
  exact moved.trans (by simp [Function.comp_def, List.range_eq_range'])

/-- Rule L2 puts a later character of a line before an earlier one exactly when the lowest level from the one to the other, both included, is odd. -/
theorem reorder_swaps (levels : List Nat) (i j : Nat) (before : i < j) (within : j < levels.length) :
    [j, i].Sublist (reorder levels) ↔ (levels.extract i (j + 1)).min?.getD 0 % 2 = 1 := by
  have lower : ∀ t, i ≤ t → t ≤ j → (levels.extract i (j + 1)).min?.getD 0 ≤ levels.getD t 0 := by
    intro t atLeast atMost
    apply List.min?_getD_le_of_mem
    rw [extract_range levels i j within]
    exact List.mem_map.mpr ⟨t, List.mem_range'_1.mpr ⟨atLeast, by omega⟩, rfl⟩
  have attained : ∃ t, i ≤ t ∧ t ≤ j ∧ levels.getD t 0 = (levels.extract i (j + 1)).min?.getD 0 := by
    rw [extract_range levels i j within]
    cases found : ((List.range' i (j + 1 - i)).map fun index => levels.getD index 0).min? with
    | none =>
      simp at found
      omega
    | some least =>
      obtain ⟨t, inRange, reached⟩ := List.mem_map.mp (List.min?_mem found)
      have bounds := List.mem_range'_1.mp inRange
      exact ⟨t, bounds.1, by omega, by rw [reached]; rfl⟩
  have member : ∀ t, t < levels.length → levels.getD t 0 ∈ levels := by
    intro t bound
    rw [List.getD_eq_getElem?_getD, List.getElem?_eq_getElem bound]
    exact List.getElem_mem bound
  obtain ⟨t, atLeast, atMost, reached⟩ := attained
  have aboveLowest : levels.min?.getD 0 ≤ (levels.extract i (j + 1)).min?.getD 0 :=
    reached ▸ List.min?_getD_le_of_mem (member t (by omega))
  have belowHighest : (levels.extract i (j + 1)).min?.getD 0 ≤ levels.max?.getD 0 :=
    reached ▸ List.le_max?_getD_of_mem (member t (by omega))
  simp only [reorder]
  rw [zip_range_stretch, pair_map_fst _ _ 0 levels.length (reverseDownTo_perm _ _ _),
    reverseDownTo_order (fun index => levels.getD index 0) i j _ before lower ⟨t, atLeast, atMost, reached⟩
      _ _ 0 levels.length (Nat.zero_le i) (by omega)]
  unfold lowestOddFrom
  split <;> omega

/-- Two neighboring cells are in one unit when both carry a construct, and the same one. -/
private theorem joins_iff (first second : Option Nat) :
    joins first second = true ↔ ∃ c, first = some c ∧ second = some c := by
  cases first <;> cases second <;> simp [joins]
  exact eq_comm

/-- The units of a stretch of two cells or more: the first cell joins the first unit of the cells after it, or is a unit of its own before it. -/
private theorem unitsFrom_step (start : Nat) (first second : Option Nat) (rest : List (Option Nat))
    (unit : List Nat) (after : List (List Nat))
    (next : unitsFrom (start + 1) (second :: rest) = unit :: after) :
    unitsFrom start (first :: second :: rest) =
      if joins first second then (start :: unit) :: after else [start] :: unit :: after := by
  rw [unitsFrom, next]

/-- The units of a stretch that holds a cell open with a unit that opens with the stretch's first cell. -/
private theorem unitsFrom_head (start : Nat) (first : Option Nat) (rest : List (Option Nat)) :
    ∃ unit after, unitsFrom start (first :: rest) = (start :: unit) :: after := by
  induction rest generalizing start first with
  | nil => exact ⟨[], [], rfl⟩
  | cons second rest ih =>
    obtain ⟨unit, after, opening⟩ := ih (start + 1) second
    rw [unitsFrom_step start first second rest _ after opening]
    split
    · exact ⟨(start + 1) :: unit, after, rfl⟩
    · exact ⟨[], ((start + 1) :: unit) :: after, rfl⟩

/-- The units of a stretch laid end to end are its cells in logical order. -/
private theorem unitsFrom_flatten (start : Nat) (constructs : List (Option Nat)) :
    (unitsFrom start constructs).flatten = List.range' start constructs.length := by
  induction constructs generalizing start with
  | nil => rfl
  | cons first rest ih =>
    cases rest with
    | nil => rfl
    | cons second rest =>
      obtain ⟨unit, after, opening⟩ := unitsFrom_head (start + 1) second rest
      have tail := ih (start + 1)
      rw [opening] at tail
      rw [unitsFrom_step start first second rest _ after opening, List.length_cons, List.range'_succ, ← tail]
      split <;> rfl

/-- No unit of a stretch is empty. -/
private theorem unitsFrom_nonempty (start : Nat) (constructs : List (Option Nat)) :
    [] ∉ unitsFrom start constructs := by
  induction constructs generalizing start with
  | nil => simp [unitsFrom]
  | cons first rest ih =>
    cases rest with
    | nil => simp [unitsFrom]
    | cons second rest =>
      obtain ⟨unit, after, opening⟩ := unitsFrom_head (start + 1) second rest
      have tail := ih (start + 1)
      rw [opening] at tail
      rw [unitsFrom_step start first second rest _ after opening]
      split <;> simp_all

/-- Every cell of every unit of a stretch is the stretch's first cell or a later one. -/
private theorem unitsFrom_bound (start : Nat) (constructs : List (Option Nat)) (unit : List Nat)
    (member : unit ∈ unitsFrom start constructs) (index : Nat) (inUnit : index ∈ unit) : start ≤ index := by
  have inAll := List.mem_flatten_of_mem member inUnit
  rw [unitsFrom_flatten, List.mem_range'_1] at inAll
  exact inAll.1

/-- What holds of two cells of a stretch's cells after its first, said of the stretch. -/
private theorem joined_shift (start : Nat) (first : Option Nat) (rest : List (Option Nat)) (i : Nat)
    (shifted : start + 1 ≤ i ∧ ∃ c, rest[i - (start + 1)]? = some (some c) ∧
      rest[i + 1 - (start + 1)]? = some (some c)) :
    start ≤ i ∧ ∃ c, (first :: rest)[i - start]? = some (some c) ∧
      (first :: rest)[i + 1 - start]? = some (some c) := by
  obtain ⟨later, c, here, next⟩ := shifted
  refine ⟨by omega, c, ?_, ?_⟩
  · rw [show i - start = i - (start + 1) + 1 by omega, List.getElem?_cons_succ]
    exact here
  · rw [show i + 1 - start = i + 1 - (start + 1) + 1 by omega, List.getElem?_cons_succ]
    exact next

/-- Two neighboring cells of one unit of a stretch both carry a construct, and the same one. -/
private theorem unitsFrom_joined_of_mem (start : Nat) (constructs : List (Option Nat)) (i : Nat)
    (unit : List Nat) (member : unit ∈ unitsFrom start constructs) (here : i ∈ unit) (next : i + 1 ∈ unit) :
    start ≤ i ∧ ∃ c, constructs[i - start]? = some (some c) ∧
      constructs[i + 1 - start]? = some (some c) := by
  induction constructs generalizing start unit with
  | nil => simp [unitsFrom] at member
  | cons first rest ih =>
    cases rest with
    | nil =>
      simp only [unitsFrom, List.mem_singleton] at member
      subst member
      simp only [List.mem_singleton] at here next
      omega
    | cons second rest =>
      obtain ⟨u, after, opening⟩ := unitsFrom_head (start + 1) second rest
      have firstUnit : (start + 1) :: u ∈ unitsFrom (start + 1) (second :: rest) := by
        rw [opening]
        exact List.mem_cons_self
      rw [unitsFrom_step start first second rest _ after opening] at member
      by_cases joined : joins first second = true
      · rw [ite_eq_left joined] at member
        rcases List.mem_cons.mp member with isFirst | inAfter
        · subst isFirst
          by_cases atStart : i = start
          · obtain ⟨c, isFirst, isSecond⟩ := (joins_iff first second).mp joined
            refine ⟨Nat.le_of_eq atStart.symm, c, ?_, ?_⟩
            · rw [atStart, Nat.sub_self, List.getElem?_cons_zero, isFirst]
            · rw [atStart, Nat.add_sub_cancel_left, List.getElem?_cons_succ, List.getElem?_cons_zero, isSecond]
          · have hereLater : i ∈ (start + 1) :: u := (List.mem_cons.mp here).resolve_left atStart
            have later := unitsFrom_bound (start + 1) (second :: rest) _ firstUnit i hereLater
            have nextLater : i + 1 ∈ (start + 1) :: u := (List.mem_cons.mp next).resolve_left (by omega)
            exact joined_shift start first (second :: rest) i (ih (start + 1) _ firstUnit hereLater nextLater)
        · have inRest : unit ∈ unitsFrom (start + 1) (second :: rest) := by
            rw [opening]
            exact List.mem_cons_of_mem _ inAfter
          exact joined_shift start first (second :: rest) i (ih (start + 1) unit inRest here next)
      · rw [ite_eq_right joined] at member
        rcases List.mem_cons.mp member with isFirst | inRest
        · subst isFirst
          simp only [List.mem_singleton] at here next
          omega
        · rw [← opening] at inRest
          exact joined_shift start first (second :: rest) i (ih (start + 1) unit inRest here next)

/-- Two neighboring cells of a stretch that carry one construct are next to each other in one of its units. -/
private theorem unitsFrom_joined_contains (start : Nat) (constructs : List (Option Nat)) (i c : Nat)
    (inside : start ≤ i) (here : constructs[i - start]? = some (some c))
    (next : constructs[i + 1 - start]? = some (some c)) :
    ∃ unit ∈ unitsFrom start constructs, [i, i + 1] <:+: unit := by
  induction constructs generalizing start with
  | nil => simp at here
  | cons first rest ih =>
    cases rest with
    | nil =>
      rw [show i + 1 - start = i - start + 1 by omega, List.getElem?_cons_succ] at next
      simp at next
    | cons second rest =>
      obtain ⟨u, after, opening⟩ := unitsFrom_head (start + 1) second rest
      rw [unitsFrom_step start first second rest _ after opening]
      by_cases atStart : i = start
      · rw [atStart, Nat.sub_self, List.getElem?_cons_zero, Option.some.injEq] at here
        rw [atStart, Nat.add_sub_cancel_left, List.getElem?_cons_succ, List.getElem?_cons_zero,
          Option.some.injEq] at next
        rw [ite_eq_left ((joins_iff first second).mpr ⟨c, here, next⟩)]
        refine ⟨start :: (start + 1) :: u, List.mem_cons_self, ?_⟩
        rw [atStart]
        exact (List.prefix_append [start, start + 1] u).isInfix
      · rw [show i - start = i - (start + 1) + 1 by omega, List.getElem?_cons_succ] at here
        rw [show i + 1 - start = i + 1 - (start + 1) + 1 by omega, List.getElem?_cons_succ] at next
        obtain ⟨unit, member, contains⟩ := ih (start + 1) (by omega) here next
        rw [opening] at member
        split
        · rcases List.mem_cons.mp member with isFirst | inAfter
          · subst isFirst
            exact ⟨start :: (start + 1) :: u, List.mem_cons_self, List.infix_cons contains⟩
          · exact ⟨unit, List.mem_cons_of_mem _ inAfter, contains⟩
        · exact ⟨unit, List.mem_cons_of_mem _ member, contains⟩

/-- The units of a line laid end to end are its cells in logical order: each cell is in exactly one unit, and the units are in logical order. -/
theorem units_flatten (constructs : List (Option Nat)) :
    (units constructs).flatten = List.range constructs.length := by
  rw [units, unitsFrom_flatten, List.range_eq_range']

/-- Two neighboring cells of a line are in one unit exactly when both carry a construct, and the same one. -/
theorem units_joined (constructs : List (Option Nat)) (i : Nat) :
    (∃ unit ∈ units constructs, i ∈ unit ∧ i + 1 ∈ unit) ↔
      ∃ c, constructs[i]? = some (some c) ∧ constructs[i + 1]? = some (some c) := by
  constructor
  · rintro ⟨unit, member, here, next⟩
    have joined := (unitsFrom_joined_of_mem 0 constructs i unit member here next).2
    simp only [Nat.sub_zero] at joined
    exact joined
  · rintro ⟨c, here, next⟩
    obtain ⟨unit, member, contains⟩ := unitsFrom_joined_contains 0 constructs i c (Nat.zero_le i)
      (by rw [Nat.sub_zero]; exact here) (by rw [Nat.sub_zero]; exact next)
    exact ⟨unit, member, contains.subset List.mem_cons_self,
      contains.subset (List.mem_cons_of_mem _ List.mem_cons_self)⟩

/-- No unit of a line is empty. -/
theorem units_nonempty (constructs : List (Option Nat)) : [] ∉ units constructs :=
  unitsFrom_nonempty 0 constructs

/-- The units of a list, each named by its index in order, are the list. -/
private theorem filterMap_range_getElem? (line : List (List Nat)) :
    (List.range line.length).filterMap (fun index => line[index]?) = line := by
  induction line with
  | nil => rfl
  | cons first rest ih =>
    simp only [List.length_cons, List.range_succ_eq_map, List.filterMap_cons, List.getElem?_cons_zero,
      List.filterMap_map, Function.comp_def, Nat.succ_eq_add_one, List.getElem?_cons_succ, ih]

/-- A member of a list of lists is one stretch of the lists laid end to end. -/
private theorem flatten_contains {α : Type} (part : List α) (parts : List (List α)) (member : part ∈ parts) :
    part <:+: parts.flatten := by
  obtain ⟨before, after, rfl⟩ := List.append_of_mem member
  rw [List.flatten_append, List.flatten_cons]
  exact List.infix_append' _ _ _

/-- The units an order names, laid end to end: the unit its first index names, if any, then those the rest name. -/
private theorem flatten_filterMap_cons (name : Nat → Option (List Nat)) (first : Nat) (rest : List Nat) :
    ((first :: rest).filterMap name).flatten = (name first).getD [] ++ (rest.filterMap name).flatten := by
  rw [List.filterMap_cons]
  cases name first <;> rfl

/-- A cell is among the units an order names exactly when it is in the unit of one index of the order. -/
private theorem mem_flatten_filterMap (name : Nat → Option (List Nat)) (order : List Nat) (cell : Nat) :
    cell ∈ (order.filterMap name).flatten ↔ ∃ index ∈ order, cell ∈ (name index).getD [] := by
  rw [List.mem_flatten]
  constructor
  · rintro ⟨part, named, inPart⟩
    obtain ⟨index, inOrder, isPart⟩ := List.mem_filterMap.mp named
    exact ⟨index, inOrder, by rw [isPart]; exact inPart⟩
  · rintro ⟨index, inOrder, inPart⟩
    cases found : name index with
    | none =>
      rw [found] at inPart
      cases inPart
    | some part =>
      rw [found] at inPart
      exact ⟨part, List.mem_filterMap.mpr ⟨index, inOrder, found⟩, inPart⟩

/-- Two cells, one only in the unit `a` names and the other only in the unit `b` names, come in order among the units an order names exactly when `a` comes before `b` in the order, whatever the order. -/
private theorem follows_named (name : Nat → Option (List Nat)) (a b x y : Nat) (distinct : a ≠ b)
    (onlyX : ∀ index, x ∈ (name index).getD [] ↔ index = a)
    (onlyY : ∀ index, y ∈ (name index).getD [] ↔ index = b) (order : List Nat) :
    [x, y].Sublist (order.filterMap name).flatten ↔ [a, b].Sublist order := by
  induction order with
  | nil => simp
  | cons first rest ih =>
    have yLater : y ∈ (rest.filterMap name).flatten ↔ b ∈ rest := by
      rw [mem_flatten_filterMap]
      constructor
      · rintro ⟨index, inRest, inPart⟩
        rw [(onlyY index).mp inPart] at inRest
        exact inRest
      · exact fun inRest => ⟨b, inRest, (onlyY b).mpr rfl⟩
    rw [flatten_filterMap_cons, pair_append, ih, List.sublist_cons_iff, yLater, onlyX]
    constructor
    · rintro (both | ⟨isA, inRest⟩ | inRest)
      · have atA := (onlyX first).mp (both.subset List.mem_cons_self)
        have atB := (onlyY first).mp (both.subset (List.mem_cons_of_mem _ List.mem_cons_self))
        exact absurd (atA.symm.trans atB) distinct
      · exact Or.inr ⟨[b], by rw [isA], List.singleton_sublist.mpr inRest⟩
      · exact Or.inl inRest
    · rintro (inRest | ⟨tail, same, inRest⟩)
      · exact Or.inr (Or.inr inRest)
      · rw [List.cons.injEq] at same
        obtain ⟨isA, rfl⟩ := same
        exact Or.inr (Or.inl ⟨isA.symm, List.singleton_sublist.mp inRest⟩)

/-- A cell of a list of lists whose concatenation has no repeats is in one of them only. -/
private theorem flatten_apart (parts : List (List Nat)) (unique : parts.flatten.Nodup) (cell c a : Nat)
    (inC : cell ∈ parts[c]?.getD []) (inA : cell ∈ parts[a]?.getD []) : c = a := by
  induction parts generalizing c a with
  | nil => simp at inC
  | cons first rest ih =>
    rw [List.flatten_cons, List.nodup_append] at unique
    have later : ∀ index : Nat, cell ∈ rest[index]?.getD [] → cell ∈ rest.flatten := by
      intro index inPart
      cases found : rest[index]? with
      | none =>
        rw [found] at inPart
        cases inPart
      | some part =>
        rw [found] at inPart
        exact List.mem_flatten_of_mem (List.mem_of_getElem? found) inPart
    cases c with
    | zero =>
      cases a with
      | zero => rfl
      | succ a =>
        simp only [List.getElem?_cons_zero, List.getElem?_cons_succ, Option.getD_some] at inC inA
        exact absurd rfl (unique.2.2 cell inC cell (later a inA))
    | succ c =>
      cases a with
      | zero =>
        simp only [List.getElem?_cons_zero, List.getElem?_cons_succ, Option.getD_some] at inC inA
        exact absurd rfl (unique.2.2 cell inA cell (later c inC))
      | succ a =>
        simp only [List.getElem?_cons_succ] at inC inA
        rw [ih unique.2.1 c a inC inA]

/-- For every permutation of a line's units, the cells they hold, laid end to end, are a permutation of the line's cells. -/
theorem visualCells_perm (constructs : List (Option Nat)) (order : List Nat)
    (permutation : order.Perm (List.range (units constructs).length)) :
    (visualCells constructs order).Perm (List.range constructs.length) := by
  have moved := (permutation.filterMap fun (unit : Nat) => (units constructs)[unit]?).flatten
  rw [filterMap_range_getElem?, units_flatten] at moved
  exact moved

/-- For every permutation of a line's units, each unit is one stretch of the cells they hold, laid end to end, in its own logical order. -/
theorem visualCells_unit (constructs : List (Option Nat)) (order : List Nat)
    (permutation : order.Perm (List.range (units constructs).length)) (unit : List Nat)
    (member : unit ∈ units constructs) : unit <:+: visualCells constructs order := by
  obtain ⟨index, found⟩ := List.mem_iff_getElem?.mp member
  obtain ⟨bound, _⟩ := List.getElem?_eq_some_iff.mp found
  have inOrder : index ∈ order := permutation.mem_iff.mpr (List.mem_range.mpr bound)
  exact flatten_contains unit _ (List.mem_filterMap.mpr ⟨index, inOrder, found⟩)

/-- For every permutation of a line's units, two neighboring cells that carry one construct are next to each other, in logical order, among the cells they hold. -/
theorem visualCells_together (constructs : List (Option Nat)) (order : List Nat)
    (permutation : order.Perm (List.range (units constructs).length)) (i c : Nat)
    (here : constructs[i]? = some (some c)) (next : constructs[i + 1]? = some (some c)) :
    [i, i + 1] <:+: visualCells constructs order := by
  obtain ⟨unit, member, contains⟩ := unitsFrom_joined_contains 0 constructs i c (Nat.zero_le i)
    (by rw [Nat.sub_zero]; exact here) (by rw [Nat.sub_zero]; exact next)
  exact contains.trans (visualCells_unit constructs order permutation unit member)

/-- For every permutation of a line's units, two cells of different units come among the cells they hold in the order their units do in it.
The proof names `permutation` and uses it in nothing else: `follows_named` holds of every order, so the conclusion holds of an order that is not a permutation of the units as well. -/
theorem visualCells_follows (constructs : List (Option Nat)) (order : List Nat)
    (permutation : order.Perm (List.range (units constructs).length)) (a b x y : Nat) (distinct : a ≠ b)
    (xIn : x ∈ (units constructs)[a]?.getD []) (yIn : y ∈ (units constructs)[b]?.getD []) :
    [x, y].Sublist (visualCells constructs order) ↔ [a, b].Sublist order := by
  have _ := permutation
  have unique : (units constructs).flatten.Nodup := by
    rw [units_flatten]
    exact List.nodup_range
  exact follows_named (fun unit => (units constructs)[unit]?) a b x y distinct
    (fun index => ⟨fun inIndex => flatten_apart _ unique x index a inIndex xIn, fun isA => isA ▸ xIn⟩)
    (fun index => ⟨fun inIndex => flatten_apart _ unique y index b inIndex yIn, fun isB => isB ▸ yIn⟩)
    order

/-- `unitLevels` holds one level for each unit. -/
private theorem unitLevels_length (cells : List Cell) :
    (unitLevels cells).length = (units (cells.map Cell.construct)).length :=
  List.length_map ..

/-- `unitLevels` holds at the index of each unit the level of that unit's first cell, or 0 where that level is above 126, and nothing at an index past the last unit. -/
theorem unitLevels_first (cells : List Cell) (a : Nat) :
    (unitLevels cells)[a]? =
      (((units (cells.map Cell.construct))[a]?.bind List.head?).bind fun i => cells[i]?).map
        fun cell => if cell.level ≤ 126 then cell.level else 0 := by
  unfold unitLevels
  rw [List.getElem?_map]
  cases found : (units (cells.map Cell.construct))[a]? with
  | none => rfl
  | some unit =>
    have member := List.mem_of_getElem? found
    have nonempty : unit ≠ [] := fun empty => units_nonempty _ (empty ▸ member)
    obtain ⟨first, rest, rfl⟩ := List.exists_cons_of_ne_nil nonempty
    have bound : first < cells.length := by
      have inAll := List.mem_flatten_of_mem member List.mem_cons_self
      rw [units_flatten, List.mem_range, List.length_map] at inAll
      exact inAll
    simp [List.getElem?_eq_getElem bound]

/-- The levels `visualOrder` reorders are a permutation of the units' indices, because `unitLevels` holds one level for each unit. -/
private theorem reorder_units (cells : List Cell) :
    (reorder (unitLevels cells)).Perm (List.range (units (cells.map Cell.construct)).length) := by
  rw [← unitLevels_length]
  exact reorder_perm (unitLevels cells)

/-- `visualOrder` is a permutation of the cells of the line. -/
theorem visualOrder_perm (cells : List Cell) : (visualOrder cells).Perm (List.range cells.length) := by
  have moved := visualCells_perm (cells.map Cell.construct) (reorder (unitLevels cells)) (reorder_units cells)
  rw [List.length_map] at moved
  exact moved

/-- `visualOrder` keeps two neighboring cells that carry one construct next to each other, in logical order. -/
theorem visualOrder_together (cells : List Cell) (i c : Nat)
    (here : (cells.map Cell.construct)[i]? = some (some c))
    (next : (cells.map Cell.construct)[i + 1]? = some (some c)) :
    [i, i + 1] <:+: visualOrder cells :=
  visualCells_together (cells.map Cell.construct) (reorder (unitLevels cells)) (reorder_units cells) i c here next

/-- `visualOrder` puts a cell of a later unit before a cell of an earlier one exactly when the lowest level the units from the one to the other take is odd. -/
theorem visualOrder_swaps (cells : List Cell) (a b x y : Nat) (before : a < b)
    (xIn : x ∈ (units (cells.map Cell.construct))[a]?.getD [])
    (yIn : y ∈ (units (cells.map Cell.construct))[b]?.getD []) :
    [y, x].Sublist (visualOrder cells) ↔ ((unitLevels cells).extract a (b + 1)).min?.getD 0 % 2 = 1 := by
  have within : b < (unitLevels cells).length := by
    rw [unitLevels_length]
    cases found : (units (cells.map Cell.construct))[b]? with
    | none =>
      rw [found] at yIn
      cases yIn
    | some unit => exact (List.getElem?_eq_some_iff.mp found).1
  unfold visualOrder
  rw [visualCells_follows (cells.map Cell.construct) (reorder (unitLevels cells)) (reorder_units cells) b a y x
    (by omega) yIn xIn]
  exact reorder_swaps (unitLevels cells) a b before within

/-- The cells of a line with no construct carry none. -/
private theorem plain_constructs (levels : List Nat) :
    (levels.map (Cell.mk none)).map Cell.construct = List.replicate levels.length none := by
  induction levels with
  | nil => rfl
  | cons level rest ih =>
    rw [List.map_cons, List.map_cons, ih]
    rfl

/-- Each cell of a stretch that carries no construct is a unit of its own. -/
private theorem unitsFrom_plain (start count : Nat) :
    unitsFrom start (List.replicate count none) = (List.range' start count).map fun index => [index] := by
  induction count generalizing start with
  | zero => rfl
  | succ count ih =>
    cases count with
    | zero => rfl
    | succ count =>
      have tail := ih (start + 1)
      rw [List.replicate_succ, List.range'_succ, List.map_cons] at tail
      rw [List.replicate_succ, List.replicate_succ, unitsFrom_step start none none _ _ _ tail]
      rfl

/-- The units of a line with no construct take the levels of its cells, where UAX #9 can resolve them. -/
private theorem plain_levels (levels : List Nat) (resolved : ∀ level ∈ levels, level ≤ 126) :
    unitLevels (levels.map (Cell.mk none)) = levels := by
  unfold unitLevels
  rw [plain_constructs, units, unitsFrom_plain, List.map_map]
  apply List.ext_getElem
  · simp
  · intro t inUnits inLevels
    simp [List.getElem?_eq_getElem inLevels, resolved _ (List.getElem_mem inLevels)]

/-- An order of indices below `count`, each made a unit of its own and laid end to end, is the order. -/
private theorem flatten_filterMap_singletons (count : Nat) (order : List Nat)
    (bounded : ∀ index ∈ order, index < count) :
    (order.filterMap fun index => ((List.range' 0 count).map fun cell => [cell])[index]?).flatten = order := by
  induction order with
  | nil => rfl
  | cons first rest ih =>
    rw [flatten_filterMap_cons, ih (fun index member => bounded index (List.mem_cons_of_mem first member))]
    have bound := bounded first List.mem_cons_self
    simp [bound]

/-- On a line with no construct, whose levels UAX #9 can resolve, `visualOrder` is rule L2 over the cells. -/
theorem visualOrder_plain (levels : List Nat) (resolved : ∀ level ∈ levels, level ≤ 126) :
    visualOrder (levels.map (Cell.mk none)) = reorder levels := by
  unfold visualOrder visualCells
  rw [plain_levels levels resolved, plain_constructs, units, unitsFrom_plain]
  exact flatten_filterMap_singletons levels.length (reorder levels)
    (fun index member => List.mem_range.mp ((reorder_perm levels).mem_iff.mp member))

/-- A line of left-to-right text holding a run of right-to-left text: the run is reversed and the text around it keeps its place. -/
private theorem reorder_embedded_run :
    reorder [0, 0, 1, 1, 0] = [0, 1, 3, 2, 4] := by
  decide

/-- A right-to-left line holding a run of left-to-right text: the line is reversed and the run inside it keeps its own order. -/
private theorem reorder_nested_run :
    reorder [1, 2, 2, 1] = [3, 1, 2, 0] := by
  decide

/-- A right-to-left line of four cells, the middle two a construct's: the line is reversed and the construct's two cells stay together in logical order. -/
private theorem visualOrder_construct_in_a_reversed_line :
    visualOrder [⟨none, 1⟩, ⟨some 7, 1⟩, ⟨some 7, 1⟩, ⟨none, 1⟩] = [3, 1, 2, 0] := by
  decide

/-- A construct whose first cell is left-to-right and whose second is right-to-left, before a right-to-left run: the construct takes its first cell's level, stays where it is and keeps its order, and the run after it is reversed. -/
private theorem visualOrder_first_cell_level :
    visualOrder [⟨some 7, 0⟩, ⟨some 7, 1⟩, ⟨none, 1⟩, ⟨none, 1⟩] = [0, 1, 3, 2] := by
  decide

/-- A line at a level above 126, which UAX #9 never resolves: each unit takes level 0, as `visual_order` gives it, and the line keeps its logical order where rule L2 alone would reverse it. -/
private theorem visualOrder_above_the_highest_level :
    visualOrder [⟨none, 127⟩, ⟨none, 127⟩] = [0, 1] ∧ reorder [127, 127] = [1, 0] := by
  decide

/-- `reorder_perm` applied to the line of `reorder_embedded_run`, so the theorem is not vacuous. -/
private theorem reorder_perm_witness :
    (reorder [0, 0, 1, 1, 0]).Perm (List.range [0, 0, 1, 1, 0].length) :=
  reorder_perm [0, 0, 1, 1, 0]

/-- `reorder_swaps` applied to two characters in logical order on a line that has both, so the theorem is not vacuous. -/
private theorem reorder_swaps_witness :
    [2, 1].Sublist (reorder [0, 1, 1]) ↔ ([0, 1, 1].extract 1 (2 + 1)).min?.getD 0 % 2 = 1 :=
  reorder_swaps [0, 1, 1] 1 2 (by decide) (by decide)

/-- `units_flatten` applied to a line of a construct's two cells and a plain cell, so the theorem is not vacuous. -/
private theorem units_flatten_witness :
    (units [some 7, some 7, none]).flatten = List.range [some 7, some 7, none].length :=
  units_flatten [some 7, some 7, none]

/-- `units_joined` applied to the construct's two cells on that line, so the theorem is not vacuous. -/
private theorem units_joined_witness :
    (∃ unit ∈ units [some 7, some 7, none], 0 ∈ unit ∧ 0 + 1 ∈ unit) ↔
      ∃ c, [some 7, some 7, none][0]? = some (some c) ∧ [some 7, some 7, none][0 + 1]? = some (some c) :=
  units_joined [some 7, some 7, none] 0

/-- `units_nonempty` applied to that line, so the theorem is not vacuous. -/
private theorem units_nonempty_witness :
    [] ∉ units [some 7, some 7, none] :=
  units_nonempty [some 7, some 7, none]

/-- `visualCells_perm` applied to the units of that line in the reverse of their logical order, so the theorem is not vacuous. -/
private theorem visualCells_perm_witness :
    (visualCells [some 7, some 7, none] [1, 0]).Perm (List.range [some 7, some 7, none].length) :=
  visualCells_perm [some 7, some 7, none] [1, 0] (by decide)

/-- `visualCells_unit` applied to that order and the construct's unit, so the theorem is not vacuous. -/
private theorem visualCells_unit_witness :
    [0, 1] <:+: visualCells [some 7, some 7, none] [1, 0] :=
  visualCells_unit [some 7, some 7, none] [1, 0] (by decide) [0, 1] (by decide)

/-- `visualCells_together` applied to that order and the construct's two cells, so the theorem is not vacuous. -/
private theorem visualCells_together_witness :
    [0, 0 + 1] <:+: visualCells [some 7, some 7, none] [1, 0] :=
  visualCells_together [some 7, some 7, none] [1, 0] (by decide) 0 7 (by decide) (by decide)

/-- `visualCells_follows` applied to that order, the plain cell's unit before the construct's, and a cell of each, so the theorem is not vacuous. -/
private theorem visualCells_follows_witness :
    [2, 1].Sublist (visualCells [some 7, some 7, none] [1, 0]) ↔ [1, 0].Sublist [1, 0] :=
  visualCells_follows [some 7, some 7, none] [1, 0] (by decide) 1 0 2 1 (by decide) (by decide) (by decide)

/-- `unitLevels_first` applied to the first unit of a right-to-left line whose construct's cells have different levels, so the theorem is not vacuous. -/
private theorem unitLevels_first_witness :
    (unitLevels [⟨some 7, 1⟩, ⟨some 7, 2⟩, ⟨none, 1⟩])[0]? =
      (((units (([⟨some 7, 1⟩, ⟨some 7, 2⟩, ⟨none, 1⟩] : List Cell).map Cell.construct))[0]?.bind
        List.head?).bind fun i => ([⟨some 7, 1⟩, ⟨some 7, 2⟩, ⟨none, 1⟩] : List Cell)[i]?).map
          fun cell => if cell.level ≤ 126 then cell.level else 0 :=
  unitLevels_first [⟨some 7, 1⟩, ⟨some 7, 2⟩, ⟨none, 1⟩] 0

/-- `visualOrder_perm` applied to the line of `visualOrder_construct_in_a_reversed_line`, so the theorem is not vacuous. -/
private theorem visualOrder_perm_witness :
    (visualOrder [⟨none, 1⟩, ⟨some 7, 1⟩, ⟨some 7, 1⟩, ⟨none, 1⟩]).Perm
      (List.range ([⟨none, 1⟩, ⟨some 7, 1⟩, ⟨some 7, 1⟩, ⟨none, 1⟩] : List Cell).length) :=
  visualOrder_perm [⟨none, 1⟩, ⟨some 7, 1⟩, ⟨some 7, 1⟩, ⟨none, 1⟩]

/-- `visualOrder_together` applied to two cells next to each other that belong to one construct, on a right-to-left line, so the theorem is not vacuous. -/
private theorem visualOrder_together_witness :
    [0, 0 + 1] <:+: visualOrder [⟨some 7, 1⟩, ⟨some 7, 1⟩, ⟨none, 1⟩] :=
  visualOrder_together [⟨some 7, 1⟩, ⟨some 7, 1⟩, ⟨none, 1⟩] 0 7 (by decide) (by decide)

/-- `visualOrder_swaps` applied, on that line, to the construct's unit before the plain cell's and a cell of each, so the theorem is not vacuous. -/
private theorem visualOrder_swaps_witness :
    [2, 1].Sublist (visualOrder [⟨some 7, 1⟩, ⟨some 7, 1⟩, ⟨none, 1⟩]) ↔
      ((unitLevels [⟨some 7, 1⟩, ⟨some 7, 1⟩, ⟨none, 1⟩]).extract 0 (1 + 1)).min?.getD 0 % 2 = 1 :=
  visualOrder_swaps [⟨some 7, 1⟩, ⟨some 7, 1⟩, ⟨none, 1⟩] 0 1 1 2 (by decide) (by decide) (by decide)

/-- `visualOrder_plain` applied to a line with no construct, one run of it left-to-right inside right-to-left text, so the theorem is not vacuous. -/
private theorem visualOrder_plain_witness :
    visualOrder ([1, 2, 2, 1].map (Cell.mk none)) = reorder [1, 2, 2, 1] :=
  visualOrder_plain [1, 2, 2, 1] (by decide)

end Jlreq.Bidi
