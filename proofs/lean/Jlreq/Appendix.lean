-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

/-!
# Character pairs in the six tables

These rules compute the printed tables from classes and their roles.
They take no input from a transcription or an engine.
Rules for individual occurrences apply after the class lookup.
-/

namespace Jlreq.Appendix

/-- The axes in the PDFs omit the formula classes of §3.7.4. -/
def classes : List Nat :=
  [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16,
   19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30]

/-- The line head on the left axis or the line end on the right axis is zero. -/
def axes (table : Nat) : List Nat :=
  if table == 2 || table == 6 then classes else 0 :: classes

/-- The ten classes in §3.1.7. -/
def cannotStart (c : Nat) : Bool :=
  [2, 3, 4, 5, 6, 7, 9, 10, 11, 29].contains c

/-- The two classes in §3.1.8. -/
def cannotEnd (c : Nat) : Bool :=
  c == 1 || c == 28

private def ruby (c : Nat) : Bool := c == 22 || c == 23

/-- The two sides of a warichu act as line edges for these adjacencies.
A reference mark stays with the preceding text and a prefix with its following unit. -/
def impossible (a b : Nat) : Bool :=
  ((a == 0 || a == 28) && (cannotStart b || b == 20 || b == 0)) ||
  ((b == 0 || b == 29) && (cannotEnd a || a == 12)) ||
  (a == 28 && (ruby b || b == 28)) || (b == 29 && (ruby a || a == 29))

/-- An impossible adjacency differs from an adjacency whose characters stay together. -/
inductive Break where
  /-- The adjacency is outside the printed convention. -/
  | impossible
  /-- The pair has no break opportunity. -/
  | joined
  /-- Occurrence rules can further restrict this pair. -/
  | opportunity
  deriving BEq, DecidableEq

/-- Table 2 before the exceptions in §C.2 or the relaxations in §C.3.
The blank cells for C.2 notes 5 through 8, 10, 11, and 13 defer to the occurrence. -/
def tableTwo (a b : Nat) : Break :=
  if impossible a b || (a == 28 && b == 26) then .impossible
  else if cannotEnd a || cannotStart b || a == 12 || b == 20 ||
      (a == 24 && (b == 13 || b == 24)) ||
      (a == 25 && (b == 25 || b == 27)) ||
      (a == 27 && (b == 24 || b == 25 || b == 27)) then .joined
  else .opportunity

/-- The complete columns comprise the ten line-start prohibitions and cl-20.
The eleventh column comes from the reference mark rule in §3.1.10. -/
theorem prohibited_columns :
    classes.filter (fun b => classes.all (fun a => tableTwo a b != .opportunity)) =
      [2, 3, 4, 5, 6, 7, 9, 10, 11, 20, 29] := by
  decide +kernel

/-- Table 2 blocks breaks after prefixed abbreviations and both opening classes. -/
theorem prohibited_rows :
    classes.filter (fun a => classes.all (fun b => tableTwo a b != .opportunity)) =
      [1, 12, 28] := by
  decide +kernel

/-- The column check includes the reference mark. -/
private theorem prohibited_columns_witness :
    classes.filter (fun b => classes.all (fun a => tableTwo a b != .opportunity)) =
      [2, 3, 4, 5, 6, 7, 9, 10, 11, 20, 29] :=
  prohibited_columns

/-- The row check includes the prefixed abbreviation. -/
private theorem prohibited_rows_witness :
    classes.filter (fun a => classes.all (fun b => tableTwo a b != .opportunity)) =
      [1, 12, 28] :=
  prohibited_rows

/-- Section 3.1.10 keeps a reference mark with its text and its own letters together.
Table 2 marks the position after an opening warichu bracket as impossible. -/
theorem reference_mark (before : Nat) (published : before ∈ classes) :
    tableTwo before 20 = if before = 28 then .impossible else .joined := by
  have nonzero : before ≠ 0 := by
    intro zero
    rw [zero] at published
    simp [classes] at published
  simp [tableTwo, impossible, nonzero, ruby]

/-- Two characters in the same reference mark stay together. -/
private theorem reference_mark_witness :
    tableTwo 20 20 = if 20 = 28 then .impossible else .joined :=
  reference_mark 20 (by decide)

/-- Section 3.1.10 keeps a prefix with the following numeral.
Table 2 joins the three classes used for full-width, grouped, and proportional numerals. -/
theorem prefixed_numeral (after : Nat) (numeric : after = 19 ∨ after = 24 ∨ after = 27) :
    tableTwo 12 after = .joined := by
  rcases numeric with rfl | rfl | rfl <;> decide +kernel

/-- A currency sign and a grouped number form one unit. -/
private theorem prefixed_numeral_witness : tableTwo 12 24 = .joined :=
  prefixed_numeral 24 (Or.inr (Or.inl rfl))

private def western (c : Nat) : Bool :=
  [21, 24, 25, 27].contains c

private def japanese (c : Nat) : Bool :=
  [9, 10, 11, 15, 16, 19, 30].contains c || ruby c

/-- Table 1 in eighths of each character's own em.
An overhang can cover either a character or a conditional space. -/
inductive Space where
  /-- An adjacency marked with a cross. -/
  | impossible
  /-- No space, with or without permission to extend ruby over the character. -/
  | solid (overCharacter : Bool)
  /-- A contribution from the preceding character. -/
  | preceding (amount : Nat) (overSpace : Bool)
  /-- A contribution from the following character. -/
  | following (amount : Nat) (overSpace : Bool)
  /-- A middle dot follows another dot, a full stop, or a comma. -/
  | pair (precedingAmount : Nat)
  deriving DecidableEq

/-- Table 1 before the occurrence and profile choices of §B.2. -/
def tableOne (a b : Nat) : Space :=
  if impossible a b then .impossible
  else if a == 5 then
    if b == 5 then .pair 2 else .preceding 2 (ruby b)
  else if [2, 6, 7].contains a then
    if b == 5 then (if a == 2 then .following 2 false else .pair 4)
    else if [2, 6, 7, 20].contains b || (a == 2 && (b == 14 || b == 29)) then .solid false
    else .preceding 4 (ruby b)
  else if b == 5 then .following 2 (ruby a)
  else if b == 1 && ![0, 1, 14, 28].contains a then .following 4 (ruby a)
  else if western b && (japanese a || a == 4) then .preceding 2 (ruby a)
  else if western a && japanese b then .following 2 (ruby b)
  else if a == 29 && western b then .following 2 false
  else if (western a && b == 28) || ((a == 24 || a == 27) && b == 25) ||
      (a == 25 && b == 24) then .preceding 2 false
  else .solid ((ruby b && [1, 8, 10, 11, 14, 15, 16].contains a) ||
    (ruby a && [2, 6, 7, 8, 10, 11, 14, 15, 16].contains b))

/-- Section B.2 assigns each component to its own character.
The arguments use layout units and the result counts eighths of a unit.
This representation keeps the specified fractions exact before integer placement. -/
def components (space : Space) (left right : Nat) : Nat × Nat :=
  match space with
  | .impossible | .solid _ => (0, 0)
  | .preceding n _ => (left * n, 0)
  | .following n _ => (0, right * n)
  | .pair n => (left * n, right * 2)

/-- B.2 note 3 keeps two independent quarters even at different sizes. -/
theorem consecutive_dots (left right : Nat) :
    components (tableOne 5 5) left right = (2 * left, 2 * right) := by
  change (left * 2, right * 2) = _
  congr 1 <;> omega

/-- B.2 note 5 keeps the preceding punctuation's half and the following dot's quarter. -/
theorem stop_dot (left right : Nat) :
    components (tableOne 6 5) left right = (4 * left, 2 * right) ∧
    components (tableOne 7 5) left right = (4 * left, 2 * right) := by
  have result : (left * 4, right * 2) = (4 * left, 2 * right) := by
    congr 1 <;> omega
  exact ⟨result, result⟩

/-- The two odd em sizes give different quarters. -/
private theorem consecutive_dots_witness :
    components (tableOne 5 5) 1001 503 = (2002, 1006) :=
  consecutive_dots 1001 503

/-- The full stop and comma use the same preceding size. -/
private theorem stop_dot_witness :
    components (tableOne 6 5) 1001 503 = (4004, 1006) ∧
    components (tableOne 7 5) 1001 503 = (4004, 1006) :=
  stop_dot 1001 503

/-- The project rounds each eighth-unit amount up independently. -/
def layoutUnits (eighths : Nat) : Nat := (eighths + 7) / 8

/-- Rounding up adds less than one unit. -/
theorem least_units (eighths : Nat) :
    eighths ≤ 8 * layoutUnits eighths ∧ 8 * layoutUnits eighths < eighths + 8 := by
  unfold layoutUnits
  omega

/-- A fraction of a unit rounds up. -/
private theorem least_units_witness :
    1006 ≤ 8 * layoutUnits 1006 ∧ 8 * layoutUnits 1006 < 1014 :=
  least_units 1006

/-- The three published reduction orders. -/
inductive Ladder where
  /-- Table 3 in JLReq. -/
  | jlreq
  /-- Table 4 follows `JIS X 4051`. -/
  | jis
  /-- Table 5 for the book convention. -/
  | book
  deriving BEq, DecidableEq

/-- The ordinary gap inside a line, before any reduction.
For Table 4 the project follows B.2 note 5 and the priorities of D.2 note 3.
The English parenthesis of D.2 note 3 also mentions a half em after the comma.
B.2 assigns that half only to the default reading of this pair. -/
def interiorSpace (order : Ladder) (a b : Nat) : Space :=
  if order = .jis ∧ a = 7 ∧ b = 5 then .following 2 false else tableOne a b

/-- The change applies to this ordered pair alone, including at mixed sizes. -/
theorem table_four_exception (order : Ladder) (a b : Nat) :
    interiorSpace order a b ≠ tableOne a b ↔ order = .jis ∧ a = 7 ∧ b = 5 := by
  unfold interiorSpace
  split
  · rename_i hit
    obtain ⟨rfl, rfl, rfl⟩ := hit
    decide
  · simp_all

/-- A comma before a middle dot has a different gap under Table 4. -/
private theorem table_four_exception_witness :
    interiorSpace .jis 7 5 ≠ tableOne 7 5 ↔ Ladder.jis = .jis ∧ 7 = 7 ∧ 5 = 5 :=
  table_four_exception .jis 7 5

/-- Unadjusted trailing space for punctuation at a line end in a half-em frame.
D.1 supplies the middle-dot convention of Table 4.
The project leaves the separate B.2 notes 2 and 6 switches independent. -/
def unadjustedEnd (order : Ladder) (solidBracket jisComma : Bool) (c em : Nat) : Nat :=
  if (c == 5 && decide (order = .jis)) || (c == 2 && solidBracket) || (c == 7 && jisComma)
    then 0
    else layoutUnits (components (tableOne c 0) em em).1

/-- The alternative from B.2 note 4 applies to Table 4 alone.
Neither of the other line-end choices can turn it on or off. -/
theorem middle_dot_end (order : Ladder) (bracket comma : Bool) (em : Nat) :
    unadjustedEnd order bracket comma 5 em =
      if order = .jis then 0 else (em + 3) / 4 := by
  cases order <;> simp [unadjustedEnd, tableOne, impossible, cannotEnd, components, layoutUnits] <;> omega

/-- B.2 note 6 leaves a half em after a full stop under either choice.
`JIS X 4051` keeps the half em for full stops and removes it for commas. -/
theorem stop_and_comma_end (order : Ladder) (bracket comma : Bool) (em : Nat) :
    unadjustedEnd order bracket comma 6 em = (em + 1) / 2 ∧
    unadjustedEnd order bracket comma 7 em = (if comma then 0 else (em + 1) / 2) := by
  cases comma <;> simp [unadjustedEnd, tableOne, impossible, cannotEnd, components, layoutUnits, ruby] <;> omega

/-- A mixed profile selects Table 4 and retains the other preferred settings. -/
private theorem middle_dot_end_witness :
    unadjustedEnd .jis false false 5 1001 = (if Ladder.jis = .jis then 0 else (1001 + 3) / 4) :=
  middle_dot_end .jis false false 1001

/-- The two punctuation marks differ by a rounded half em. -/
private theorem stop_and_comma_end_witness :
    unadjustedEnd .jis true true 6 1001 = (1001 + 1) / 2 ∧
    unadjustedEnd .jis true true 7 1001 = (if true then 0 else (1001 + 1) / 2) :=
  stop_and_comma_end .jis true true 1001

/-- An Appendix D or E cell in eighths of an em. -/
inductive Adjustment where
  /-- The adjacency is impossible. -/
  | impossible
  /-- The space stays fixed. -/
  | blank
  /-- The specified amount stays fixed. -/
  | fixed (amount : Nat)
  /-- The initial value and limit are the only choices for a discrete step. -/
  | move (initial limit stage : Nat) (discrete : Bool)
  /-- The last expansion step has no finite upper limit. -/
  | residual
  deriving DecidableEq

private def bracket (order : Ladder) : Adjustment :=
  match order with
  | .jlreq => .move 4 0 5 false
  | .jis => .move 4 0 3 false
  | .book => .move 4 2 3 false

private def mixed (order : Ladder) : Adjustment :=
  match order with
  | .jlreq => .move 2 1 6 false
  | .jis => .move 2 1 4 false
  | .book => .fixed 2

private def interiorDot (order : Ladder) (amount floor : Nat) : Adjustment :=
  match order with
  | .jlreq => .move amount floor 4 false
  | .jis => .move amount floor 2 false
  | .book => if amount == 2 then .fixed 2 else .blank

private def lineEnd (order : Ladder) (a : Nat) : Adjustment :=
  if a == 5 then if order == .jlreq then .move 2 0 3 true else .blank
  else if order == .jis then if a == 6 then .fixed 4 else .blank
  else if [2, 6, 7].contains a then .move 4 0 2 true else .blank

/-- Tables 3 through 5 take the initial terms from Table 1.
D.2 note 3 gives the comma and dot separate priorities in Table 3.
The cell records their cumulative floor at the later stage.
An empty range next to a word space stays blank in Tables 4 and 5. -/
def reduction (order : Ladder) (a b : Nat) : Adjustment :=
  if impossible a b then .impossible
  else if b == 0 then lineEnd order a
  else if (a == 26 || b == 26) && (order != .jlreq || a == 6) then .blank
  else match interiorSpace order a b with
    | .impossible => .impossible
    | .solid _ => .blank
    | .pair 2 => interiorDot order 4 0
    | .pair _ =>
      if a == 7 && order == .jlreq then .move 6 0 5 false
      else if a == 7 && order == .book then bracket order
      else interiorDot order 6 4
    | .preceding 4 _ => if a == 6 then .fixed 4 else bracket order
    | .following 4 _ => bracket order
    | .preceding _ _ | .following _ _ =>
      if a == 5 || b == 5 then interiorDot order 2 0
      else if a == 24 && b == 25 then .fixed 2
      else mixed order

/-- The quarter belongs to the dot.
Only the full stop keeps its half.
Both gaps can give up exactly the dot's quarter at step 2. -/
theorem jis_comma_dot (left right : Nat) :
    components (interiorSpace .jis 7 5) left right = (0, right * 2) ∧
    components (interiorSpace .jis 6 5) left right = (left * 4, right * 2) ∧
    reduction .jis 7 5 = .move 2 0 2 false ∧
    reduction .jis 6 5 = .move 6 4 2 false := by
  exact ⟨rfl, rfl, rfl, rfl⟩

/-- The dot is half the size of the preceding punctuation. -/
private theorem jis_comma_dot_witness :
    components (interiorSpace .jis 7 5) 1000 500 = (0, 1000) ∧
    components (interiorSpace .jis 6 5) 1000 500 = (4000, 1000) ∧
    reduction .jis 7 5 = .move 2 0 2 false ∧
    reduction .jis 6 5 = .move 6 4 2 false :=
  jis_comma_dot 1000 500

/-- Each entry gives the reduction step, the governing em, and the capacity in layout units for D.2 notes 1 through 3.
The last step printed in a cell need not be the first step at the boundary. -/
def dotSteps (order : Ladder) (a left right : Nat) : List (Nat × Nat × Nat) :=
  let (p, q) := components (interiorSpace order a 5) left right
  match reduction order a 5 with
  | .move _ limit stage _ =>
    if a == 5 then [(stage, left, layoutUnits p), (stage, right, layoutUnits q)]
    else if a == 7 && order == .jlreq then
      [(stage, left, layoutUnits p), (4, right, layoutUnits q)]
    else if a == 7 && order == .book then [(stage, left, layoutUnits p - layoutUnits (limit * left))]
    else [(stage, right, layoutUnits q)]
  | _ => []

/-- Two consecutive dots can give up both quarters in Tables 3 and 4. -/
theorem consecutive_dot_steps (left right : Nat) :
    dotSteps .jlreq 5 left right = [(4, left, layoutUnits (left * 2)), (4, right, layoutUnits (right * 2))] ∧
    dotSteps .jis 5 left right = [(2, left, layoutUnits (left * 2)), (2, right, layoutUnits (right * 2))] ∧
    dotSteps .book 5 left right = [] :=
  ⟨rfl, rfl, rfl⟩

/-- A full stop keeps its half at every stage. -/
theorem stop_dot_steps (left right : Nat) :
    dotSteps .jlreq 6 left right = [(4, right, layoutUnits (right * 2))] ∧
    dotSteps .jis 6 left right = [(2, right, layoutUnits (right * 2))] ∧
    dotSteps .book 6 left right = [] :=
  ⟨rfl, rfl, rfl⟩

/-- Table 3 gives the dot priority over the comma.
In Table 5 the comma can shrink only to its own quarter, and the dot stays fixed. -/
theorem comma_dot_steps (left right : Nat) :
    dotSteps .jlreq 7 left right = [(5, left, layoutUnits (left * 4)), (4, right, layoutUnits (right * 2))] ∧
    dotSteps .jis 7 left right = [(2, right, layoutUnits (right * 2))] ∧
    dotSteps .book 7 left right = [(3, left, layoutUnits (left * 4) - layoutUnits (2 * left))] :=
  ⟨rfl, rfl, rfl⟩

/-- D.2 note 3 leaves the trailing quarter untouched in Table 5.
Only the reading of the first component supplies capacity at this boundary. -/
def bookCommaGap (left right shortage : Nat) : Nat :=
  let (p, q) := components (interiorSpace .book 7 5) left right
  let capacity := (dotSteps .book 7 left right).foldl (fun acc step => acc + step.2.2) 0
  layoutUnits p - min shortage capacity + layoutUnits q

/-- The two independently rounded quarters are a lower bound for all shortages.
The gap reaches the bound exactly when the comma exhausts its capacity. -/
theorem book_comma_floor (left right shortage : Nat) :
    layoutUnits (left * 2) + layoutUnits (right * 2) ≤ bookCommaGap left right shortage ∧
    (bookCommaGap left right shortage = layoutUnits (left * 2) + layoutUnits (right * 2) ↔
      layoutUnits (left * 4) - layoutUnits (left * 2) ≤ shortage) := by
  unfold bookCommaGap
  rw [(comma_dot_steps left right).2.2]
  have start : components (interiorSpace .book 7 5) left right = (left * 4, right * 2) := rfl
  simp only [start, List.foldl, Nat.zero_add, Nat.mul_comm 2 left]
  have halves : layoutUnits (left * 2) ≤ layoutUnits (left * 4) := by
    unfold layoutUnits
    omega
  omega

/-- A shortage of 251 exhausts the comma and still leaves 375 units between the marks. -/
private theorem book_comma_floor_witness :
    375 ≤ bookCommaGap 1000 500 251 ∧
    (bookCommaGap 1000 500 251 = 375 ↔ 250 ≤ 251) :=
  book_comma_floor 1000 500 251

/-- Unequal em sizes give unequal capacities. -/
private theorem consecutive_dot_steps_witness :
    dotSteps .jlreq 5 1001 503 = [(4, 1001, 251), (4, 503, 126)] ∧
    dotSteps .jis 5 1001 503 = [(2, 1001, 251), (2, 503, 126)] ∧
    dotSteps .book 5 1001 503 = [] :=
  consecutive_dot_steps 1001 503

/-- Only the smaller em gives up space. -/
private theorem stop_dot_steps_witness :
    dotSteps .jlreq 6 1001 503 = [(4, 503, 126)] ∧
    dotSteps .jis 6 1001 503 = [(2, 503, 126)] ∧
    dotSteps .book 6 1001 503 = [] :=
  stop_dot_steps 1001 503

/-- The comma keeps 251 of its 501 units in Table 5. -/
private theorem comma_dot_steps_witness :
    dotSteps .jlreq 7 1001 503 = [(5, 1001, 501), (4, 503, 126)] ∧
    dotSteps .jis 7 1001 503 = [(2, 503, 126)] ∧
    dotSteps .book 7 1001 503 = [(3, 1001, 250)] :=
  comma_dot_steps 1001 503

/-- Section 3.1.9 permits no intermediate amount after these final punctuation marks. -/
theorem final_punctuation :
    [2, 6, 7].map (fun a => reduction .jlreq a 0) = List.replicate 3 (.move 4 0 2 true) ∧
    reduction .jlreq 5 0 = .move 2 0 3 true := by
  decide

/-- Section D.1 leaves no reduction at the line head in any of the three tables. -/
theorem no_head_reduction :
    [Ladder.jlreq, .jis, .book].all (fun order => classes.all (fun b =>
      match reduction order 0 b with
      | .impossible | .blank => true
      | _ => false)) = true := by
  decide +kernel

/-- D.1 gives only the full stop a fixed half em at the line end in Table 4. -/
theorem jis_end :
    classes.all (fun a => decide (reduction .jis a 0 =
      if [1, 12, 28].contains a then .impossible else if a == 6 then .fixed 4 else .blank)) = true := by
  decide +kernel

/-- The last dot uses a different stage from the other marks. -/
private theorem final_punctuation_witness :
    [2, 6, 7].map (fun a => reduction .jlreq a 0) = List.replicate 3 (.move 4 0 2 true) ∧
    reduction .jlreq 5 0 = .move 2 0 3 true :=
  final_punctuation

/-- These are all the two-valued reductions, across all three orders.
Only a line-end cell can start a discrete step. -/
theorem discrete_scope :
    [Ladder.jlreq, .jis, .book].flatMap (fun order => (axes 3).flatMap (fun a =>
      ((axes 3).filter (fun b => match reduction order a b with
        | .move _ _ _ true => true
        | _ => false)).map (fun b => (order, a, b)))) =
      [(.jlreq, 2, 0), (.jlreq, 5, 0), (.jlreq, 6, 0), (.jlreq, 7, 0),
       (.book, 2, 0), (.book, 6, 0), (.book, 7, 0)] := by
  decide +kernel

/-- The line end occurs once per eligible row. -/
private theorem discrete_scope_witness :
    [Ladder.jlreq, .jis, .book].flatMap (fun order => (axes 3).flatMap (fun a =>
      ((axes 3).filter (fun b => match reduction order a b with
        | .move _ _ _ true => true
        | _ => false)).map (fun b => (order, a, b)))) =
      [(.jlreq, 2, 0), (.jlreq, 5, 0), (.jlreq, 6, 0), (.jlreq, 7, 0),
       (.book, 2, 0), (.book, 6, 0), (.book, 7, 0)] :=
  discrete_scope

/-- B.2 note 13 and D.2 note 4 apply at both edges of the line and the warichu.
The word space has zero width at each edge. -/
theorem word_space_edges :
    [(0, 26), (28, 26), (26, 0), (26, 29)].all (fun (a, b) =>
      decide (tableOne a b = .solid false) && [Ladder.jlreq, .jis, .book].all
        (fun order => decide (reduction order a b = .blank))) = true := by
  decide

/-- Each edge has an explicit entry in each of the four spacing tables. -/
private theorem word_space_edges_witness :
    [(0, 26), (28, 26), (26, 0), (26, 29)].all (fun (a, b) =>
      decide (tableOne a b = .solid false) && [Ladder.jlreq, .jis, .book].all
        (fun order => decide (reduction order a b = .blank))) = true :=
  word_space_edges

/-- Every published column meets the line head in each order. -/
private theorem no_head_reduction_witness :
    [Ladder.jlreq, .jis, .book].all (fun order => classes.all (fun b =>
      match reduction order 0 b with
      | .impossible | .blank => true
      | _ => false)) = true :=
  no_head_reduction

/-- The test covers all Table 4 rows. -/
private theorem jis_end_witness :
    classes.all (fun a => decide (reduction .jis a 0 =
      if [1, 12, 28].contains a then .impossible else if a == 6 then .fixed 4 else .blank)) = true :=
  jis_end

/-- Table 6 before the exceptions in §E.2.
The stages distinguish expansion at a mixed boundary, in solid text, and at residual sites. -/
def expansion (a b : Nat) : Adjustment :=
  let second := Adjustment.move 2 4 2 false
  let third := Adjustment.move 0 2 3 false
  if tableTwo a b == .impossible then .impossible
  else if cannotEnd a || b == 2 || b == 29 then .blank
  else if a == 26 || b == 26 then .residual
  else if [3, 4, 5, 6, 7, 20].contains b then .blank
  else if [2, 3, 4, 5, 6, 7, 14].contains a then
    if [9, 10, 11].contains b then .blank
    else if a == 4 && western b then second else .residual
  else if a == 12 then
    if [1, 14, 24].contains b then .blank else third
  else if b == 1 || b == 14 then .residual
  else if (a == 24 && [13, 24, 27].contains b) ||
      ((a == 25 || a == 27) && (b == 25 || b == 27)) ||
      (a == 27 && b == 24) then .blank
  else if (a == 8 && (b == 24 || b == 25)) || ([9, 10, 11].contains a && b == 8) ||
      (a == 24 && b == 25) || (a == 25 && b == 24) then .residual
  else if ((japanese a || a == 29) && western b) ||
      (western a && (japanese b || (b == 28 && a != 21))) then second
  else third

/-- Only a grouped numeral before Western text pairs a blank expansion cell with a possible break.
C.2 note 10 and E.2 note 9 offer alternatives. -/
theorem blank_expansion :
    classes.flatMap (fun a => (classes.filter (fun b =>
      decide (expansion a b = .blank) && tableTwo a b == .opportunity)).map (fun b => (a, b))) =
      [(24, 27)] := by
  decide +kernel

/-- The exceptional pair has a fixed order. -/
private theorem blank_expansion_witness :
    classes.flatMap (fun a => (classes.filter (fun b =>
      decide (expansion a b = .blank) && tableTwo a b == .opportunity)).map (fun b => (a, b))) =
      [(24, 27)] :=
  blank_expansion

/-- The six tables disagree on a cross only for a word space after a warichu opening bracket.
Tables 2 and 6 have no rows or columns for ordinary line edges. -/
theorem prohibition_difference :
    classes.flatMap (fun a => (classes.filter (fun b =>
      let cross := decide (tableOne a b = .impossible)
      (tableTwo a b == .impossible) != cross ||
      decide (expansion a b = .impossible) != cross ||
      [Ladder.jlreq, .jis, .book].any (fun t => decide (reduction t a b = .impossible) != cross)
    )).map (fun b => (a, b))) = [(28, 26)] := by
  decide +kernel

/-- The reversed warichu edge has no such discrepancy. -/
private theorem prohibition_difference_witness :
    classes.flatMap (fun a => (classes.filter (fun b =>
      let cross := decide (tableOne a b = .impossible)
      (tableTwo a b == .impossible) != cross ||
      decide (expansion a b = .impossible) != cross ||
      [Ladder.jlreq, .jis, .book].any (fun t => decide (reduction t a b = .impossible) != cross)
    )).map (fun b => (a, b))) = [(28, 26)] :=
  prohibition_difference

private def wordSpaceAtEdge (a b : Nat) : Bool :=
  ((a == 0 || a == 28) && b == 26) || (a == 26 && (b == 0 || b == 29))

private def spacingNote (a b : Nat) : Nat :=
  if a == 1 && ruby b then 1
  else if a == 2 && b == 0 then 2
  else if a == 5 && b == 5 then 3
  else if a == 5 && b == 0 then 4
  else if (a == 6 || a == 7) && b == 5 then 5
  else if (a == 6 || a == 7) && b == 0 then 6
  else if (ruby a && [10, 11, 16].contains b) || (ruby b && [10, 11, 16].contains a) then 7
  else if (ruby a && b == 14) || (ruby b && a == 14) then 8
  else if a == b && [21, 22, 23].contains a then a - 12
  else if a == 25 && b == 5 then 12
  else if wordSpaceAtEdge a b then 13
  else if (a == 0 || a == 28) && [9, 10, 11].contains b then b + 5
  else if a == 0 && b == 1 then 17
  else 0

private def breakNote (a b : Nat) : Nat :=
  match a, b with
  | 4, 14 => 4
  | 8, 8 => 5
  | 21, 21 => 6
  | 22, 22 => 7
  | 23, 23 => 8
  | 24, 13 => 9
  | 24, 27 => 10
  | 27, 13 => 11
  | 27, 27 => 12
  | 30, 30 => 13
  | _, _ => 0

/-- The note governing a class pair, or zero when the table gives no marker. -/
def note (table a b : Nat) : Nat :=
  if table == 1 then spacingNote a b
  else if table == 2 then breakNote a b
  else if table == 6 then
    if breakNote a b ≥ 5 then breakNote a b - 1 else 0
  else if b == 5 && [5, 6, 7].contains a then a - 4
  else if wordSpaceAtEdge a b then 4
  else if table == 3 && a == 5 && b == 0 then 5
  else 0

/-- D.2 note 5 has a single coordinate and a single reduction order.
The note leaves interior dots and both alternative tables unchanged. -/
theorem note_five_scope :
    [3, 4, 5].flatMap (fun t => (axes t).flatMap (fun a =>
      ((axes t).filter (fun b => note t a b == 5)).map (fun b => (t, a, b)))) =
        [(3, 5, 0)] := by
  decide +kernel

/-- The line end is column zero. -/
private theorem note_five_scope_witness :
    [3, 4, 5].flatMap (fun t => (axes t).flatMap (fun a =>
      ((axes t).filter (fun b => note t a b == 5)).map (fun b => (t, a, b)))) =
        [(3, 5, 0)] :=
  note_five_scope

/-- Tables 3 and 4 distinguish the two orders of a grouped numeral and a unit symbol.
Only a unit symbol followed by a grouped numeral can shrink to an eighth here. -/
theorem unit_symbol_order :
    reduction .jlreq 24 25 = .fixed 2 ∧ reduction .jis 24 25 = .fixed 2 ∧
    reduction .jlreq 25 24 = .move 2 1 6 false ∧ reduction .jis 25 24 = .move 2 1 4 false := by
  decide

/-- The mixed boundary has a different stage in each order. -/
private theorem unit_symbol_order_witness :
    reduction .jlreq 24 25 = .fixed 2 ∧ reduction .jis 24 25 = .fixed 2 ∧
    reduction .jlreq 25 24 = .move 2 1 6 false ∧ reduction .jis 25 24 = .move 2 1 4 false :=
  unit_symbol_order

/-- Only rows with two scalars contribute to the pair lookup. -/
def pairedKeys (rows : List (Nat × Nat × Nat)) : List (Nat × Nat) :=
  rows.filterMap fun row => if row.1 = 2 then some row.2 else none

/-- A break inside a two-scalar key separates the two code points in its row. -/
theorem pair_membership (rows : List (Nat × Nat × Nat)) (a b : Nat) :
    (a, b) ∈ pairedKeys rows ↔ (2, a, b) ∈ rows := by
  simp [pairedKeys, List.mem_filterMap]

/-- Appendix A.27 includes the high tone bar alone and at the start of a falling tone. -/
private theorem pair_membership_witness :
    (741, 745) ∈ pairedKeys [(1, 741, 0), (2, 741, 745)] ↔
      (2, 741, 745) ∈ [(1, 741, 0), (2, 741, 745)] :=
  pair_membership [(1, 741, 0), (2, 741, 745)] 741 745

/-- Zero padding on one-scalar rows cannot consume a literal NUL in the input. -/
theorem literal_nul (rows : List (Nat × Nat × Nat)) (a : Nat)
    (padding : rows.all (fun row => decide (row.1 = 1 ↔ row.2.2 = 0)) = true) :
    (a, 0) ∉ pairedKeys rows := by
  intro found
  have row := (pair_membership rows a 0).mp found
  have invalid := List.all_eq_true.mp padding (2, a, 0) row
  simp at invalid

/-- The single Latin letter has padding in its stored key. -/
private theorem literal_nul_witness : (97, 0) ∉ pairedKeys [(1, 97, 0), (2, 741, 745)] :=
  literal_nul [(1, 97, 0), (2, 741, 745)] 97 (by decide)

/-- A missing second scalar contributes table padding.
A literal NUL cannot be encoded by the table. -/
def occurrenceKey (first : Nat) (second : Option Nat) : Option (Nat × Nat) :=
  if second = some 0 then none else some (first, second.getD 0)

/-- A table lookup with a zero in its second slot must come from a single scalar. -/
theorem occurrence_padding (first a b : Nat) (second : Option Nat) :
    occurrenceKey first second = some (a, b) ↔
      first = a ∧ second = (if b = 0 then none else some b) := by
  cases second with
  | none => cases b <;> simp [occurrenceKey]
  | some s => cases s <;> cases b <;> simp [occurrenceKey]

/-- A high tone bar on its own selects the padded row. -/
private theorem occurrence_padding_witness :
    occurrenceKey 741 none = some (741, 0) ↔
      741 = 741 ∧ none = (if 0 = 0 then none else some 0) :=
  occurrence_padding 741 741 0 none

/-- The fallback is needed exactly when a second scalar is present and is NUL. -/
theorem occurrence_missing (first : Nat) (second : Option Nat) :
    occurrenceKey first second = none ↔ second = some 0 := by
  simp [occurrenceKey]

/-- A Latin letter followed by U+0000 needs the fallback. -/
private theorem occurrence_missing_witness :
    occurrenceKey 97 (some 0) = none ↔ some 0 = some 0 :=
  occurrence_missing 97 (some 0)

/-- The project selects cl-27 only when proportional frames control the fallback. -/
def unlistedClass (proportional ideographic : Bool) : Nat :=
  if ideographic || !proportional then 19 else 27

/-- Resolve a nonempty occurrence through the supplied contextual table lookup. -/
def resolveOccurrence (lookup : Nat × Nat → Option Nat) (proportional ideographic : Bool)
    (first : Nat) (tail : List Nat) : Nat :=
  let key := if tail.length > 1 then none else occurrenceKey first tail.head?
  (key.bind lookup).getD (unlistedClass proportional ideographic)

/-- Every occurrence longer than two scalars uses the declared fallback. -/
theorem long_occurrence (lookup : Nat × Nat → Option Nat) (p i : Bool) (a b c : Nat)
    (rest : List Nat) :
    resolveOccurrence lookup p i a (b :: c :: rest) = (if p && !i then 27 else 19) := by
  cases p <;> cases i <;> simp [resolveOccurrence, unlistedClass]

/-- A three-letter proportional cluster with the explicit ideographic policy. -/
private theorem long_occurrence_witness :
    resolveOccurrence (fun _ => some 27) true true 97 [98, 99] = 19 :=
  long_occurrence (fun _ => some 27) true true 97 98 99 []

/-- A literal trailing NUL and a longer unlisted occurrence have the same class. -/
theorem nul_fallback (lookup : Nat × Nat → Option Nat) (p i : Bool) (a : Nat) :
    resolveOccurrence lookup p i a [0] = (if p && !i then 27 else 19) := by
  cases p <;> cases i <;> simp [resolveOccurrence, occurrenceKey, unlistedClass]

/-- The padded single-key row is a comma, while the cluster follows its frame. -/
private theorem nul_fallback_witness :
    resolveOccurrence (fun _ => some 7) true false 12289 [0] = 27 :=
  nul_fallback (fun _ => some 7) true false 12289

end Jlreq.Appendix
