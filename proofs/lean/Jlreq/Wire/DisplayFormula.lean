-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Wire.EdgeCosts

/-!
# Break charges in independent formula lines

The note in §3.7.4 ranks a break before a math symbol ahead of a break before a math operator.
The cost decision sets the rates.
The entire paragraph must form a display for the preference to apply.
-/

namespace Jlreq.Wire

/-- The scalar keys of the two math classes are disjoint.
Unrelated classes can share either key. -/
def disjointMath (rows : ClassRows) : Prop :=
  ∀ key, 17 ∈ classNumbers rows key → 18 ∉ classNumbers rows key

/-- The first class of interest is cl-17, followed by cl-18. -/
def classPriority (numbers : List Nat) : Option Nat :=
  if 17 ∈ numbers then some 17 else if 18 ∈ numbers then some 18 else none

/-- Both a sorted head and a first match agree with the priority order on disjoint classes. -/
theorem class_priority (numbers : List Nat) (selected : Option Nat)
    (separate : 17 ∈ numbers → 18 ∉ numbers)
    (any : selected.isSome = numbers.any formulaClass)
    (listed : ∀ n, selected = some n → n ∈ numbers ∧ formulaClass n = true) :
    selected = classPriority numbers := by
  cases selected with
  | none =>
    have absent := List.any_eq_false.mp any.symm
    have no17 : 17 ∉ numbers := fun h => absent 17 h (by decide)
    have no18 : 18 ∉ numbers := fun h => absent 18 h (by decide)
    simp [classPriority,no17,no18]
  | some n =>
    obtain ⟨member,math⟩ := listed n rfl
    simp only [formulaClass,Bool.or_eq_true,beq_iff_eq] at math
    rcases math with rfl | rfl
    · simp [classPriority,member]
    · have no17 : 17 ∉ numbers := fun h => separate h member
      simp [classPriority,no17,member]

/-- The operator can follow a nonmath class under the same key. -/
private theorem class_priority_witness : some 18 = classPriority [27,18] :=
  class_priority [27,18] (some 18) (by decide) (by decide)
    (by intro n eq; cases eq; decide)

/-- Appendix A assigns just one math class to the operator in the example. -/
private theorem example_rows : disjointMath [(['='],17),(['+'],18),(['+'],27)] := by
  intro key equal plus
  simp [classNumbers] at equal plus
  grind

/-- A sorted first element belongs to the original filtered list. -/
private theorem sorted_math (ns : List Nat) (n : Nat)
    (hit : (sortedOffsets (ns.filter formulaClass)).head? = some n) :
    n ∈ ns ∧ formulaClass n = true := by
  have perm : (sortedOffsets (ns.filter formulaClass)).Perm (ns.filter formulaClass) :=
    List.mergeSort_perm _ _
  apply List.mem_filter.mp
  apply perm.mem_iff.mp
  obtain ⟨rest,eq⟩ := List.head?_eq_some_iff.mp hit
  rw [eq]
  exact List.mem_cons_self

/-- Sorting all matching listings and taking the head preserves the chosen class. -/
theorem display_selection (rows : ClassRows) (separate : disjointMath rows)
    (width : Char → Option Char) (key : List Char) :
    selectedMathClass rows width key = classPriority (classNumbers rows (listedKey rows width key)) := by
  apply class_priority _ _ (separate _) (selected_math_class _ _ _)
  exact fun n found => sorted_math _ n found

/-- The folded key has an operator and a Western character listing. -/
private theorem display_selection_witness :
    selectedMathClass [(['='],17),(['+'],18),(['+'],27)] (fun _ => some '+') ['＋'] =
      classPriority (classNumbers [(['='],17),(['+'],18),(['+'],27)]
        (listedKey [(['='],17),(['+'],18),(['+'],27)] (fun _ => some '+') ['＋'])) :=
  display_selection _ example_rows _ _

/-- An implicit ideograph is never the first matching math class. -/
private theorem racket_first (rows : ClassRows) (ideograph : Char → Bool) (piece : List Char) :
    (racketListings rows ideograph piece).find? formulaClass = (classNumbers rows piece).find? formulaClass := by
  match piece with
  | [] => rfl
  | _ :: _ :: _ => rfl
  | [_] =>
    simp only [racketListings]
    split
    · rw [List.find?_append,show [19].find? formulaClass = none by decide]
      cases (classNumbers rows _).find? formulaClass <;> rfl
    · rfl

/-- A first matching listing has the same class as the sorted head. -/
theorem display_first (rows : ClassRows) (separate : disjointMath rows)
    (ideograph : Char → Bool) (piece : List Char) :
    (racketListings rows ideograph piece).find? formulaClass = classPriority (classNumbers rows piece) := by
  rw [racket_first]
  apply class_priority _ _ (separate _)
  · exact Bool.eq_iff_iff.mpr (List.find?_isSome.trans List.any_eq_true.symm)
  · exact fun _ h => ⟨List.mem_of_find?_eq_some h,List.find?_some h⟩

/-- The implicit ideograph leaves the operator class in place. -/
private theorem display_first_witness :
    (racketListings [(['='],17),(['+'],18),(['+'],27)] (fun _ => true) ['+']).find? formulaClass =
      classPriority (classNumbers [(['='],17),(['+'],18),(['+'],27)] ['+']) :=
  display_first _ example_rows _ _

/-- Rust and OCaml test the symbol class before the operator class. -/
def scalarMathClass (rows : ClassRows) (width : Char → Option Char) (ideograph : Char → Bool)
    (c : Char) : Option Nat :=
  if scalarListed rows width ideograph c 17 then some 17
  else if scalarListed rows width ideograph c 18 then some 18 else none

/-- Literal precedence and the width mapping identify the scalars in each of the two classes. -/
theorem scalar_math_class (rows : ClassRows) (width : Char → Option Char) (ideograph : Char → Bool)
    (c : Char) :
    scalarMathClass rows width ideograph c = classPriority (classNumbers rows (mathKey rows width c)) := by
  cases literal : classNumbers rows [c] with
  | nil =>
    cases h : width c <;> simp [scalarMathClass,scalarListed,literal,h,mathKey,classPriority]
  | cons n rest =>
    simp [scalarMathClass,scalarListed,literal,mathKey,classPriority]
    grind

/-- The literal Western character listing blocks the fallback to the operator. -/
private theorem scalar_math_class_witness :
    scalarMathClass [(['＋'],27),(['+'],18)] (fun _ => some '+') (fun _ => true) '＋' =
      classPriority (classNumbers [(['＋'],27),(['+'],18)]
        (mathKey [(['＋'],27),(['+'],18)] (fun _ => some '+') '＋')) :=
  scalar_math_class _ _ _ _

/-- Classify the complete cluster following the break.
A cluster with two or more scalars belongs to neither math class. -/
def followingClass (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (piece : List Char) : Option Nat :=
  match reader with
  | .rust =>
    match piece with
    | [c] => scalarMathClass rows width ideograph c
    | _ => none
  | .ocaml => (ocamlSingle piece).bind (scalarMathClass rows width ideograph)
  | .haskell => selectedMathClass rows width piece
  | .racket =>
    let key := racketMathKey rows width piece
    if piece.length == 1 then (racketListings rows ideograph key).find? formulaClass else none
  | .spec =>
    match piece with
    | [c] => classPriority (classNumbers rows (mathKey rows width c))
    | _ => none

/-- Both searches reject an empty key or a key with two or more scalars. -/
private theorem not_one (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (piece : List Char) (many : piece.length ≠ 1) :
    selectedMathClass rows width piece = none ∧ ocamlSingle piece = none := by
  constructor
  · cases selected : selectedMathClass rows width piece with
    | none => rfl
    | some n =>
      exact False.elim (many (selected_singleton rows checked width piece (by rw [selected]; rfl)))
  · cases selected : ocamlSingle piece with
    | none => rfl
    | some c =>
      rw [(ocaml_single_scalar _ _).mp selected] at many
      contradiction

/-- All four classification paths use the same scalar and the same class at a measured break. -/
theorem following_class (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (separate : disjointMath rows) (width : Char → Option Char) (ideograph : Char → Bool) (piece : List Char) :
    followingClass reader rows width ideograph piece =
      followingClass .spec rows width (fun _ => false) piece := by
  match piece with
  | [] =>
    obtain ⟨hs,ml⟩ := not_one rows checked width [] (by decide)
    cases reader <;> simp [followingClass,hs,ml]
  | x :: y :: rest =>
    obtain ⟨hs,ml⟩ := not_one rows checked width (x :: y :: rest) (by simp)
    cases reader <;> simp [followingClass,hs,ml]
  | [c] =>
    have literal : listedKey rows width [c] = mathKey rows width c := by
      cases h : width c <;> cases l : (classNumbers rows [c]).isEmpty <;>
        simp [listedKey,mathKey,widthEntry,h,l]
    have ml : ocamlSingle [c] = some c := (ocaml_single_scalar _ _).mpr rfl
    cases reader <;>
      simp [followingClass,ml,scalar_math_class,racket_math_key,display_first _ separate,
        display_selection _ separate,literal]

/-- The whole measured key includes a combining overlay after an equal sign. -/
private theorem following_class_witness :
    followingClass .haskell [(['='],17),(['+'],18),(['+'],27)] (fun _ => none) (fun _ => true) ['=','̸'] =
      followingClass .spec [(['='],17),(['+'],18),(['+'],27)] (fun _ => none) (fun _ => false) ['=','̸'] :=
  following_class .haskell _ (by decide) example_rows _ _ _

/-- A formula qualifies only if it fills the paragraph and the break lies in its interior. -/
def insideDisplay (reader : SavedReader) (ranges : List (Nat × Nat)) (stop offset prior : Nat) : Bool :=
  match reader with
  | .rust =>
    prior != 0 && ranges.any (fun r =>
      r.1 == 0 && r.2 == stop && r.1 < offset && offset < r.2)
  | .haskell => decide (0 < offset ∧ offset < stop) && ranges.contains (0,stop)
  | .ocaml | .racket =>
    ranges.any (fun range =>
      range.1 == 0 && range.2 == stop && range.1 < offset && offset < range.2)
  | .spec => decide (((0,stop) ∈ ranges ∧ 0 < offset) ∧ offset < stop)

/-- A full range qualifies once regardless of its position or multiplicity in the list. -/
theorem inside_display (reader : SavedReader) (ranges : List (Nat × Nat)) (stop offset prior : Nat)
    (previous : 0 < offset → 0 < prior) :
    insideDisplay reader ranges stop offset prior = insideDisplay .spec ranges stop offset prior := by
  have existsFull :
      ranges.any (fun r => r.1 == 0 && r.2 == stop && r.1 < offset && offset < r.2) =
        decide (((0,stop) ∈ ranges ∧ 0 < offset) ∧ offset < stop) := by
    apply Bool.eq_iff_iff.mpr
    rw [List.any_eq_true,decide_eq_true_eq]
    constructor
    · rintro ⟨⟨a,b⟩,member,active⟩
      simp only [Bool.and_eq_true,beq_iff_eq,decide_eq_true_eq] at active
      grind
    · rintro ⟨⟨present,positive⟩,before⟩
      exact ⟨(0,stop),present,by simp [positive,before]⟩
  cases reader <;> simp only [insideDisplay,existsFull] <;> try rfl
  · apply Bool.eq_iff_iff.mpr
    simp only [Bool.and_eq_true,bne_iff_ne,decide_eq_true_eq]
    grind
  · apply Bool.eq_iff_iff.mpr
    simp
    grind

/-- Two full ranges and one shorter formula share a start. -/
private theorem inside_display_witness :
    insideDisplay .rust [(0,3),(0,2),(0,3)] 3 2 2 = insideDisplay .spec [(0,3),(0,2),(0,3)] 3 2 2 :=
  inside_display .rust [(0,3),(0,2),(0,3)] 3 2 2 (by decide)

/-- The project assigns distinct rates in the priority order of §3.7.4. -/
def tokenFee (number : Option Nat) : Nat :=
  match number with
  | some 17 => 0
  | some 18 => 5184000000
  | _ => 10368000000

/-- The three rates apply only to an interior break in an independent formula line. -/
def displayFee (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (ranges : List (Nat × Nat)) (stop offset prior : Nat) (piece : List Char) : Nat :=
  if insideDisplay reader ranges stop offset prior
  then tokenFee (followingClass reader rows width ideograph piece)
  else 0

/-- The first cluster after the break determines a single charge for the display. -/
theorem display_fee (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (separate : disjointMath rows) (width : Char → Option Char) (ideograph : Char → Bool)
    (ranges : List (Nat × Nat)) (stop offset prior : Nat) (piece : List Char)
    (previous : 0 < offset → 0 < prior) :
    displayFee reader rows width ideograph ranges stop offset prior piece =
      displayFee .spec rows width (fun _ => false) ranges stop offset prior piece := by
  rw [displayFee,inside_display _ _ _ _ _ previous,following_class _ _ checked separate]
  rfl

/-- A repeated declaration and a folded operator reach the charge. -/
private theorem display_fee_witness :
    displayFee .haskell [(['='],17),(['+'],18),(['+'],27)] (fun _ => some '+')
      (fun _ => true) [(0,5),(0,5)] 5 2 2 ['＋'] =
    displayFee .spec [(['='],17),(['+'],18),(['+'],27)] (fun _ => some '+')
      (fun _ => false) [(0,5),(0,5)] 5 2 2 ['＋'] :=
  display_fee .haskell _ (by decide) example_rows _ _ _ _ _ _ _ (by decide)

/-- A formula that covers only part of the paragraph adds no display charge. -/
theorem inline_fee (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (ranges : List (Nat × Nat)) (stop offset prior : Nat) (piece : List Char)
    (partialOnly : (0,stop) ∉ ranges) (previous : 0 < offset → 0 < prior) :
    displayFee reader rows width ideograph ranges stop offset prior piece = 0 := by
  rw [displayFee,inside_display _ _ _ _ _ previous]
  simp [insideDisplay,partialOnly]

/-- The operator occurs inside a formula that starts after the paragraph origin. -/
private theorem inline_fee_witness :
    displayFee .rust [(['+'],18)] (fun _ => none) (fun _ => false) [(1,5)] 5 2 2 ['+'] = 0 :=
  inline_fee .rust _ _ _ [(1,5)] 5 2 2 _ (by decide) (by decide)

/-- The scoped display test ignores a repeated declaration at any list position. -/
theorem display_duplicate (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (front back : List (Nat × Nat)) (stop offset prior : Nat) (piece : List Char)
    (previous : 0 < offset → 0 < prior) :
    displayFee reader rows width ideograph (front ++ (0,stop) :: back) stop offset prior piece =
      displayFee reader rows width ideograph [(0,stop)] stop offset prior piece := by
  simp only [displayFee,inside_display reader _ _ _ _ previous]
  simp [insideDisplay]

/-- A second declaration leaves the operator charge unchanged. -/
private theorem display_duplicate_witness :
    displayFee .haskell [(['+'],18)] (fun _ => none) (fun _ => false) ([(0,3)] ++ (0,3) :: []) 3 2 2 ['+'] =
      displayFee .haskell [(['+'],18)] (fun _ => none) (fun _ => false) [(0,3)] 3 2 2 ['+'] :=
  display_duplicate .haskell _ _ _ [(0,3)] [] 3 2 2 _ (by decide)

/-- The note in §3.7.4 prefers a break before a math symbol to a break before a math operator.
Both options outrank breaking before any other token on the display charge alone. -/
theorem display_priority (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (separate : disjointMath rows) (width : Char → Option Char) (ideograph : Char → Bool)
    (ranges : List (Nat × Nat)) (stop offset prior : Nat) (symbol operator other : List Char)
    (full : (0,stop) ∈ ranges) (interior : 0 < offset) (before : offset < stop) (existsPrior : 0 < prior)
    (equal : followingClass .spec rows width (fun _ => false) symbol = some 17)
    (plus : followingClass .spec rows width (fun _ => false) operator = some 18)
    (neither : followingClass .spec rows width (fun _ => false) other = none) :
    displayFee reader rows width ideograph ranges stop offset prior symbol = 0 ∧
      displayFee reader rows width ideograph ranges stop offset prior symbol <
        displayFee reader rows width ideograph ranges stop offset prior operator ∧
      displayFee reader rows width ideograph ranges stop offset prior operator <
        displayFee reader rows width ideograph ranges stop offset prior other := by
  have same := display_fee reader rows checked separate width ideograph ranges stop offset prior
  have charge (piece : List Char) := same piece (fun _ => existsPrior)
  simp only [charge]
  simp [displayFee,insideDisplay,full,interior,before,equal,plus,neither]
  decide

/-- The measured examples distinguish both priorities from a break before a letter. -/
private theorem display_priority_witness :
    displayFee .racket [(['='],17),(['+'],18),(['+'],27)] (fun _ => none) (fun _ => true)
      [(0,3)] 3 1 1 ['='] = 0 ∧
    displayFee .racket [(['='],17),(['+'],18),(['+'],27)] (fun _ => none) (fun _ => true)
      [(0,3)] 3 1 1 ['='] <
      displayFee .racket [(['='],17),(['+'],18),(['+'],27)] (fun _ => none) (fun _ => true)
        [(0,3)] 3 1 1 ['+'] ∧
    displayFee .racket [(['='],17),(['+'],18),(['+'],27)] (fun _ => none) (fun _ => true)
      [(0,3)] 3 1 1 ['+'] <
      displayFee .racket [(['='],17),(['+'],18),(['+'],27)] (fun _ => none) (fun _ => true)
        [(0,3)] 3 1 1 ['a'] :=
  display_priority .racket _ (by decide) example_rows (fun _ => none) (fun _ => true)
    [(0,3)] 3 1 1 ['='] ['+'] ['a'] (by decide) (by decide) (by decide) (by decide)
    (by decide +kernel) (by decide +kernel) (by decide +kernel)

/-- Compare equal overruns using the other four charges on each side.
A lower display charge can offset a larger shortfall until the component ceiling absorbs the difference. -/
theorem display_saving (reader : SavedReader) (first second disc war widow : Nat) (lhs rhs : Option Nat) :
    feeTotal reader first disc war (tokenFee lhs) widow <
        feeTotal reader second disc war (tokenFee rhs) widow ↔
      first + tokenFee lhs < second + tokenFee rhs ∧
        first + disc + war + tokenFee lhs + widow < lineCeiling := by
  rw [fee_total,fee_total]
  unfold exactFee
  omega

/-- A one-unit saving just below the operator charge breaks a tie in the remaining charges. -/
private theorem display_saving_witness :
    feeTotal .rust 5183999999 0 0 (tokenFee (some 17)) 0 <
        feeTotal .rust 0 0 0 (tokenFee (some 18)) 0 ↔
      5183999999 + tokenFee (some 17) < 0 + tokenFee (some 18) ∧
        5183999999 + 0 + 0 + tokenFee (some 17) + 0 < lineCeiling :=
  display_saving .rust 5183999999 0 0 0 0 (some 17) (some 18)

/-- A second declaration leaves the operator fee at one charge.
The final line counts its shortfall once. -/
def threeTokenCosts (reader : SavedReader) (symbolWidth : Nat) (ranges : List (Nat × Nat)) : Nat × Nat :=
  let available := symbolWidth + 8
  let rows : ClassRows := [(['='],17),(['+'],18),(['+'],27)]
  let fee := displayFee reader rows (fun _ => none) (fun _ => false) ranges 3
  let first := fun w f => (edgeCost reader available (some w) 8 false false 0 0 f 0).2
  let last := fun w => (edgeCost reader available (some w) 8 true false 0 0 0 0).2
  (lineSum reader (first 8 (fee 1 1 ['='])) (last available),
   lineSum reader (first available (fee 2 2 ['+'])) (last 8))

/-- With the measured widths of the three-token regression, increasing the middle advance by one unit changes the cheaper path even for duplicate displays. -/
theorem three_token_costs (reader : SavedReader) :
    (threeTokenCosts reader 80 [(0,3),(0,3)]).1 < (threeTokenCosts reader 80 [(0,3),(0,3)]).2 ∧
    (threeTokenCosts reader 81 [(0,3),(0,3)]).2 < (threeTokenCosts reader 81 [(0,3),(0,3)]).1 := by
  cases reader <;> decide +kernel

/-- Haskell uses the same single operator fee for both widths. -/
private theorem three_token_costs_witness :
    (threeTokenCosts .haskell 80 [(0,3),(0,3)]).1 < (threeTokenCosts .haskell 80 [(0,3),(0,3)]).2 ∧
    (threeTokenCosts .haskell 81 [(0,3),(0,3)]).2 < (threeTokenCosts .haskell 81 [(0,3),(0,3)]).1 :=
  three_token_costs .haskell

end Jlreq.Wire
